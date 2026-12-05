//! One LLM exchange over a caller-owned plaintext stream.
//!
//! Use uncapped output queues and drain [`resume`] while
//! [`Client::has_work`] holds. `Next` demands one data event; terminal faults
//! need no demand. On `Close`, close the real stream and acknowledge its
//! settlement with [`closed`]. The caller owns deadlines and retry policy.
//! The client keeps its measured request, bounded response and observed status;
//! it knows no socket, credential store or reason to retry. Admission and
//! receiving failures retain their configured cap (llm/vocabulary.md, section 1.5).

use self::State::{Closed, Closing, Draining, ErrorBody, Head, Idle, Prepared, Streaming};

use alloc::boxed::Box;
use core::mem;

use skein_http::{Header, Method, client as http, header, sse};
use skein_json::{Document, collector, tokenizer};
use skein_lib::stream::{Down, Read, Up};
use skein_lib::{Decimal, Env, List, Queue, Token, Writer, bytes, usize_of};

use crate::{
    Block, Call, Completion, Credential, Delta, Encoding, Endpoint, Error, Failure, Invalid, Prompt, Provider, Report,
    Scheme, anthropic, dialect, filter, openai, translate,
};

/// Maximum retained bytes of each provider report value (llm/wire.md, section 1.2).
pub const REPORT_BYTES: u32 = 128;

/// Startup bounds, unchanged for a client's lifetime and reuse.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Limits {
    pub http: http::Limits,
    pub sse: sse::Limits,
    /// Bytes of one encoded request.
    pub request: u32,
    /// Model-written bytes in one completion, excluding opaque reasoning.
    pub answer: u32,
    /// Argument bytes of one call; larger inputs become oversize blocks.
    pub input: u32,
    /// Bytes of one provider reasoning item.
    pub reasoning: u32,
    /// Bytes of other replay metadata belonging to one block.
    pub metadata: u32,
    /// Blocks and content indexes in one completion.
    pub output_items: u32,
    /// Longest retained decoded string.
    pub strings: u32,
    /// Retained tokens of one event.
    pub tokens: u32,
    /// Retained decoded text of one event.
    pub retained: u32,
    /// Answer reservation beside the measured request in the owner's pool.
    pub receiving: u32,
    /// Scanned wire bytes of one event, never buffered as a whole.
    pub skip: u32,
    /// Tools in one request.
    pub tools: u32,
    /// Messages and blocks in one request.
    pub history_items: u32,
    pub depth: u32,
    pub detail_bytes: u32,
    /// A non-success response body. At its cap the connection is closed.
    pub error_bytes: u32,
    /// Drop Responses reasoning past its cap; Anthropic thinking still fails.
    /// Default for direct prepare; explicit per-call preparation overrides it.
    pub drop_reasoning: bool,
    /// The endpoint model's declared completion ceiling, in tokens.
    pub declared_output_tokens: u32,
    /// Tool calls the caller accepts in one completion.
    pub calls_per_response: u32,
}

impl Limits {
    /// The native codec's independent limits for this endpoint's dialect.
    #[must_use]
    pub const fn native(&self) -> openai::Limits {
        openai::Limits {
            calls_per_response: self.calls_per_response,
            request: self.request,
            answer: self.answer,
            input: self.input,
            reasoning: self.reasoning,
            metadata: self.metadata,
            output_items: self.output_items,
            strings: self.strings,
            tokens: self.tokens,
            retained: self.retained,
            receiving: self.receiving,
            skip: self.skip,
            tools: self.tools,
            history_items: self.history_items,
            depth: self.depth,
            detail_bytes: self.detail_bytes,
        }
    }
}

/// The owner's byte bounds on credential values at one endpoint.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CredentialLimits {
    pub value: u32,
}

/// Check credential bytes before constructing the bounded request head.
pub fn check_credential(credential: &Credential, limits: &CredentialLimits) -> Result<(), Error> {
    if credential.value.len() > usize_of(limits.value) {
        return Err(Error::limit(crate::Cap::Value, limits.value));
    }
    Ok(())
}

/// Largest collector demand the endpoint's SSE data face must admit.
#[must_use]
pub fn largest_event_demand(limits: &Limits) -> u32 {
    tokenizer::largest_demand(&filter::collector(limits).tokenizer)
}

/// Measure the largest request head from endpoint configuration and owner bounds
/// (llm/connection.md, section 3), without copying a credential or body.
pub fn request_head(endpoint: &Endpoint, credential: &CredentialLimits, limits: &Limits) -> Result<u32, Error> {
    // The native Messages grammar admits nonzero u32 max_tokens; Responses does
    // not send this route field (llm/wire.md, sections 1.3 and 1.5).
    match endpoint.provider {
        Provider::OpenAi => {}
        Provider::Anthropic => {
            if limits.declared_output_tokens == 0 {
                return Err(Error::limit(crate::Cap::Output, limits.declared_output_tokens));
            }
        }
    }
    if credential.value == 0 {
        return Err(Error::limit(crate::Cap::Value, credential.value));
    }
    let scheme = match endpoint.provider {
        Provider::OpenAi => Scheme::Bearer,
        Provider::Anthropic => Scheme::Key,
    };
    // Every Responses call may carry its affinity's session field (llm/wire.md, 1.8).
    let session = [b'-'; 36];
    let fields = route_fields(endpoint, (endpoint.provider == Provider::OpenAi).then_some(&session));
    let fixed = match endpoint.encoding {
        Encoding::Identity => 5,
        Encoding::Gzip => 6,
    };
    let mut count = endpoint
        .headers
        .len()
        .checked_add(fixed)
        .ok_or(Error::limit(crate::Cap::ResponseFields, limits.http.headers))?;
    for field in &fields {
        if field.is_some() {
            count = count.checked_add(1).ok_or(Error::limit(crate::Cap::ResponseFields, limits.http.headers))?;
        }
    }
    if count > usize_of(limits.http.headers) {
        return Err(Error::limit(crate::Cap::ResponseFields, limits.http.headers));
    }
    let measured = head_length(
        endpoint,
        usize_of(credential.value),
        // A compressed body's length stays below the request bound and a
        // body sent as rendered within it, so the bound fixes the digits.
        endpoint.encoding,
        u64::from(limits.request),
        Some(scheme),
        &fields,
    )?;
    match u32::try_from(measured) {
        Ok(measured) => Ok(measured),
        Err(_) => Err(Error::Limit { which: crate::Cap::RequestHead, bound: u64::from(u32::MAX) }),
    }
}

const ROUTES: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Request {
    Start,
    /// One delta, block or completion. A duplicate outstanding demand is inert.
    Next,
    Cancel,
    /// An unfinished call is cancelled; an idle/terminal one is just closed.
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Evidence {
    Unsent,
    Unknown,
    /// The peer sent this HTTP status before the failure.
    Response {
        status: u16,
    },
}

const SUMMARY_PARAM: &[u8] = b"reasoning.summary";

/// Whether a pre-stream Responses error named the reasoning summary option
/// (`skein/docs/design/llm/wire.md`, 1.8). The owner decides what to do with it.
#[must_use]
pub fn is_summary_refusal(provider: Provider, evidence: Evidence, report: &Report) -> bool {
    let client_error = match evidence {
        Evidence::Response { status: 400..=499 } => true,
        Evidence::Response { .. } | Evidence::Unsent | Evidence::Unknown => false,
    };
    provider == Provider::OpenAi && client_error && report.field.as_ref() == SUMMARY_PARAM
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Event {
    Delta {
        owner: Token,
        delta: Delta,
    },
    Block {
        owner: Token,
        block: Block,
    },
    Completed {
        owner: Token,
        completion: Completion,
    },
    Failed {
        owner: Token,
        failure: Failure,
        evidence: Evidence,
        report: Report,
        detail: Box<[u8]>,
    },
    Cancelled {
        owner: Token,
    },
    /// The HTTP body has drained. Only now may the binding be reused.
    Reusable,
    /// The owner must close the actual stream and later call `closed`.
    Close,
    Closed,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Waiting {
    Start,
    /// Local routing work must run before external input is accepted.
    Ready,
    /// Upload room or a response head, as the HTTP machine describes.
    Http(http::Waiting),
    Next,
    Response,
    Draining,
    Idle,
    Closing,
    Nothing,
}

// The prepared HTTP call owns the credential header (llm/README.md, section 3).
enum State {
    Prepared { call: http::Call, receiving: Receiving },
    Head { receiving: Receiving },
    Streaming { answer: Answer, receiving: Receiving },
    ErrorBody { answer: Answer, error: List<u8> },
    Draining,
    Idle,
    Closing,
    Closed,
}

struct Receiving {
    decoder: dialect::Decoder,
    content: List<Block>,
    content_bytes: u64,
    asked: bool,
}

struct Answer {
    status: u16,
    request: Box<[u8]>,
    rate: openai::RateLimit,
}

enum Upload {
    Sending { body: Box<[u8]>, offset: usize },
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Outcome {
    Pending,
    Terminal,
    Cancelled,
}

#[derive(Debug)]
enum EventData {
    Idle,
    First,
    Json,
    Sentinel(u32),
    SentinelEnd,
    Collected(Document),
}

/// A single bound call; no socket, TLS object or OAuth refresh state.
#[expect(missing_debug_implementations, reason = "the HTTP machine retains bearer credentials in its request head")]
pub struct Client {
    owner: Token,
    provider: Provider,
    authority: Box<[u8]>,
    limits: Limits,
    state: State,
    outcome: Outcome,
    http: http::Client,
    sse: sse::Reader,
    upload: Upload,
    kept_body: Option<Box<[u8]>>,
    /// The end of the bytes sent within `upload`: the compressed member
    /// fills the front of the room its bound set aside.
    upload_end: usize,
    http_events: Queue<http::Event>,
    sse_events: Queue<sse::Event>,
    outputs: Queue<dialect::Output>,
    requests: Queue<http::Request>,
    sse_below: Queue<Down>,
    collector: collector::Collector,
    collector_events: Queue<collector::Event>,
    collector_below: Queue<Down>,
    event_data: EventData,
    evidence: Evidence,
    activity: u64,
    measured: Measured,
}

/// One admitted request's wire lengths, before its encoded body exists.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Measured {
    /// Encoded HTTP request head bytes; for a compressed body, the most its
    /// head takes, with the compressed body's bound as `Content-Length`.
    pub head: u32,
    /// Encoded JSON request body bytes.
    pub body: u32,
    /// The room the compressed copy of the body takes on a gzip endpoint,
    /// held beside the rendered body while it is compressed; zero when the
    /// body is sent as rendered.
    pub compressed: u32,
}

/// An owned request and the exact configuration under which it was admitted.
/// Only owned measurement constructs it; preparation consumes it without
/// accepting replacement input, endpoint, limits or reasoning policy.
#[expect(missing_debug_implementations, reason = "the measured request owns bearer credentials")]
pub struct MeasuredRequest {
    input: Call,
    limits: Limits,
    drop_reasoning: bool,
    reasoning_summary: bool,
    measured: Measured,
    keep_body: bool,
}

impl MeasuredRequest {
    /// Keeps the rendered body until taken (skein/docs/design/llm/README.status.md).
    pub fn keep_body(&mut self) {
        self.keep_body = true;
    }

    /// The lengths reserved before the body is encoded.
    #[must_use]
    pub const fn measured(&self) -> Measured {
        self.measured
    }
}

/// Checks and measures an owned request, asking Responses for summaries with effort.
pub fn measure_request(input: Call, limits: &Limits, drop_reasoning: bool) -> Result<MeasuredRequest, Error> {
    measure_request_with_summary(input, limits, drop_reasoning, true)
}

/// Checks and measures an owned request once, retaining the chosen summary option.
pub fn measure_request_with_summary(
    input: Call,
    limits: &Limits,
    drop_reasoning: bool,
    reasoning_summary: bool,
) -> Result<MeasuredRequest, Error> {
    let measured =
        measure_with_summary(&input.prompt, input.credential.as_ref(), &input.endpoint, limits, reasoning_summary)?;
    Ok(MeasuredRequest { input, limits: *limits, drop_reasoning, reasoning_summary, measured, keep_body: false })
}

/// Validate exactly the preparation entrance, without allocating its body.
/// The borrowed prompt and credential remain the owner's while it waits.
pub fn measure(
    prompt: &Prompt,
    credential: Option<&Credential>,
    endpoint: &Endpoint,
    limits: &Limits,
) -> Result<Measured, Error> {
    measure_with_summary(prompt, credential, endpoint, limits, true)
}

/// Measures the exact request for this summary option, without allocating its body.
pub fn measure_with_summary(
    prompt: &Prompt,
    credential: Option<&Credential>,
    endpoint: &Endpoint,
    limits: &Limits,
    reasoning_summary: bool,
) -> Result<Measured, Error> {
    check_preparation(limits)?;
    let body = match endpoint.provider {
        Provider::OpenAi => translate::measure_request(endpoint.provider, prompt, &limits.native(), reasoning_summary)?,
        Provider::Anthropic => anthropic::measure_request(prompt, limits.declared_output_tokens, &limits.native())?,
    };
    let compressed = compressed(endpoint, body, limits);
    let session = session_id(endpoint, prompt);
    let head = measure_headers(
        endpoint,
        credential,
        session.as_ref(),
        limits,
        coding(compressed),
        content_length(body, compressed),
    )?;
    Ok(Measured { head, body, compressed })
}

/// Bytes one call holds from the grant until its terminal (llm/connection.md, 7).
#[must_use]
pub fn reservation(measured: Measured, limits: &Limits) -> Option<u64> {
    u64::from(measured.head)
        .checked_add(u64::from(measured.body))?
        .checked_add(u64::from(measured.compressed))?
        .checked_add(u64::from(limits.receiving))
}

/// The pool must hold one request at its endpoint's largest declared bounds.
/// A gzip endpoint compresses a body only while the body and its compressed
/// copy's room together stay within `request` (llm/wire.md, section 1.8), so no
/// call's body and room pass `request`, whatever the endpoint's encoding.
#[must_use]
pub fn largest_reservation(limits: &Limits) -> Option<u64> {
    reservation(Measured { head: limits.http.request, body: limits.request, compressed: 0 }, limits)
}

/// The room the endpoint's compressed copy of a body takes beside it: on a
/// gzip endpoint the body's bound while the two fit within `request`, and
/// zero otherwise, when the body is sent as rendered (llm/wire.md, section 1.8).
fn compressed(endpoint: &Endpoint, body: u32, limits: &Limits) -> u32 {
    let room = match endpoint.encoding {
        Encoding::Identity => return 0,
        Encoding::Gzip => match skein_deflate::gzip::bound(usize_of(body)) {
            Some(room) => u64::try_from(room).expect("usize fits u64"),
            None => return 0,
        },
    };
    match u64::from(body).checked_add(room) {
        Some(both) if both <= u64::from(limits.request) => u32::try_from(room).expect("within a u32 bound"),
        Some(_) | None => 0,
    }
}

/// The coding a body measured so is sent with.
fn coding(compressed: u32) -> Encoding {
    if compressed == 0 { Encoding::Identity } else { Encoding::Gzip }
}

/// The most the `Content-Length` of a body measured so can say.
fn content_length(body: u32, compressed: u32) -> u64 {
    if compressed == 0 { u64::from(body) } else { u64::from(compressed) }
}

/// The head and body bytes sent for a request measured so whose body, as
/// encoded, is `sent` long: a gzip head was measured with the bound's
/// `Content-Length` digits, so the sent length's digits replace them.
fn sent_bytes(measured: Measured, sent: u64) -> u64 {
    let digits = |length: u64| skein_lib::len_u64(Decimal::of(length).as_bytes().len());
    let bytes = || {
        let head = u64::from(measured.head).checked_sub(digits(content_length(measured.body, measured.compressed)))?;
        head.checked_add(digits(sent))?.checked_add(sent)
    };
    bytes().expect("a measured head counts its Content-Length digits")
}

fn check_preparation(limits: &Limits) -> Result<(), Error> {
    if limits.http.headers < 6 {
        return Err(Error::limit(crate::Cap::ResponseFields, limits.http.headers));
    }
    for (which, bound) in [
        (crate::Cap::ErrorBody, limits.error_bytes),
        (crate::Cap::OutputItems, limits.output_items),
        (crate::Cap::Depth, limits.depth),
        (crate::Cap::Tokens, limits.tokens),
    ] {
        if bound == 0 {
            return Err(Error::limit(which, bound));
        }
    }
    if !valid(limits) {
        return Err(Error::Invalid { cause: Invalid::Limits });
    }
    Ok(())
}

impl Client {
    fn stopped(&self) -> bool {
        match &self.state {
            Closing | Closed => true,
            Prepared { .. } | Head { .. } | Streaming { .. } | ErrorBody { .. } | Draining | Idle => false,
        }
    }

    fn asked(&self) -> bool {
        match &self.state {
            Prepared { receiving, .. } | Head { receiving } | Streaming { receiving, .. } => receiving.asked,
            ErrorBody { .. } | Draining | Idle | Closing | Closed => false,
        }
    }

    /// Takes the body before compression, once (skein/docs/design/llm/README.status.md).
    pub fn take_kept_body(&mut self) -> Option<Box<[u8]>> {
        self.kept_body.take()
    }

    /// Validates and measures before touching a connection or holding the
    /// final encoded body. The caller binds its transport to this endpoint.
    pub fn prepare(input: Call, limits: &Limits) -> Result<Client, Error> {
        Self::prepare_with_reasoning_drop(input, limits, limits.drop_reasoning)
    }

    /// Prepares one call with an explicit Responses reasoning policy. False keeps
    /// the typed limit failure even when the endpoint default permits dropping.
    /// Stored endpoint bounds remain unchanged for connection reuse.
    pub fn prepare_with_reasoning_drop(input: Call, limits: &Limits, enabled: bool) -> Result<Client, Error> {
        let request = measure_request(input, limits, enabled)?;
        Self::prepare_measured(request)
    }

    /// Consumes the checked request, retaining its input and configuration.
    /// The encoder finishes only when its writer filled exactly the measured
    /// body; the resulting lengths come from those bytes and a fresh head check.
    pub fn prepare_measured(request: MeasuredRequest) -> Result<Client, Error> {
        let MeasuredRequest { input, limits, drop_reasoning: enabled, reasoning_summary, measured, keep_body } =
            request;
        let limits = &limits;
        let provider = input.endpoint.provider;
        let rendered = match provider {
            Provider::OpenAi => {
                translate::encode_measured_request(&input.prompt, &limits.native(), measured.body, reasoning_summary)?
            }
            Provider::Anthropic => anthropic::encode_measured_request(
                &input.prompt,
                limits.declared_output_tokens,
                &limits.native(),
                measured.body,
            )?,
        };
        let kept_body = if keep_body { Some(rendered.clone()) } else { None };
        let length = u32::try_from(rendered.len()).expect("an encoded request fits its measured bound");
        let compressed = compressed(&input.endpoint, length, limits);
        let session = session_id(&input.endpoint, &input.prompt);
        let head = measure_headers(
            &input.endpoint,
            input.credential.as_ref(),
            session.as_ref(),
            limits,
            coding(compressed),
            content_length(length, compressed),
        )?;
        let measured = Measured { head, body: length, compressed };
        // The compressed copy takes the room its bound reserved beside the
        // rendered body, which is dropped once it is compressed.
        let (body, end) = match coding(compressed) {
            Encoding::Identity => {
                let end = rendered.len();
                (rendered, end)
            }
            Encoding::Gzip => {
                let mut room = bytes::zeroed(usize_of(compressed));
                let end = skein_deflate::gzip::encode(&rendered, &mut room).expect("the room holds the body's bound");
                drop(rendered);
                (room, end)
            }
        };
        let headers = headers(
            &input.endpoint,
            input.credential.as_ref(),
            session.as_ref(),
            limits,
            coding(compressed),
            u64::try_from(end).expect("a body length fits u64"),
        )?;
        let call = http::Call {
            method: Method::Post,
            target: input.endpoint.target,
            headers,
            body: http::Body::Length(u64::try_from(end).expect("a body length fits u64")),
            close: false,
        };
        let mut collector = collector::Collector::new(
            dialect::event_filter(provider),
            &dialect::collector_limits(provider, limits),
            &filter::caps(limits),
        )
        .expect("the dialect's static filter is unambiguous");
        if provider == Provider::OpenAi
            && let Some(credential) = input.credential.as_ref()
        {
            let room = openai::response::summary::match_room(&limits.native());
            collector.exclude_supplement(&credential.value, room);
        }
        Ok(Client {
            owner: input.owner,
            provider: input.endpoint.provider,
            authority: input.endpoint.authority,
            limits: *limits,
            state: Prepared {
                call,
                receiving: Receiving {
                    decoder: dialect::Decoder::new(provider, &limits.native(), enabled),
                    content: List::with_capacity(limits.output_items),
                    content_bytes: 0,
                    asked: false,
                },
            },
            outcome: Outcome::Pending,
            http: http::Client::new(&limits.http),
            sse: sse::Reader::new(&event_stream(limits)),
            upload: Upload::Sending { body, offset: 0 },
            kept_body,
            upload_end: end,
            http_events: Queue::uncapped(),
            sse_events: Queue::uncapped(),
            outputs: Queue::uncapped(),
            requests: Queue::uncapped(),
            sse_below: Queue::uncapped(),
            collector,
            collector_events: Queue::uncapped(),
            collector_below: Queue::uncapped(),
            event_data: EventData::Idle,
            evidence: Evidence::Unsent,
            activity: 0,
            measured,
        })
    }

    /// The request lengths admitted and encoded by this client: exact, but
    /// for a gzip endpoint's head, which is measured at the body's bound.
    #[must_use]
    pub const fn measured(&self) -> Measured {
        self.measured
    }

    /// The bytes this request takes on the wire: its head and its body as
    /// encoded, compressed on a gzip endpoint (llm/connection.md, section 4).
    #[must_use]
    pub fn request_bytes(&self) -> u64 {
        sent_bytes(self.measured, u64::try_from(self.upload_end).expect("a body length fits u64"))
    }

    #[must_use]
    pub const fn owner(&self) -> Token {
        self.owner
    }

    /// The number of complete SSE messages decoded into model output: parts,
    /// deltas or a terminal, counted at dispatch before `Next` drains them.
    /// Pings and other messages yielding only progress or no output do not count.
    #[must_use]
    pub const fn activity(&self) -> u64 {
        self.activity
    }

    /// The response head has arrived, whether or not the caller demanded its
    /// first output. The connection owner clears its head deadline here.
    #[must_use]
    pub fn response_received(&self) -> bool {
        match self.evidence {
            Evidence::Response { .. } => true,
            Evidence::Unsent | Evidence::Unknown => false,
        }
    }

    /// True only for runnable work, never for output blocked on `Next`.
    #[must_use]
    pub fn has_work(&self) -> bool {
        if self.stopped() {
            return false;
        }
        if !self.outputs.is_empty() {
            return self.asked();
        }
        if !self.http_events.is_empty() || !self.sse_events.is_empty() || !self.requests.is_empty() {
            return true;
        }
        match &self.state {
            Streaming { receiving, .. } => {
                receiving.asked
                    && (receiving.decoder.has_ready()
                        || self.sse.waiting() == sse::Waiting::Next
                        || self.sse.waiting() == sse::Waiting::Above)
            }
            Prepared { .. } | Head { .. } | ErrorBody { .. } | Draining | Idle | Closing | Closed => false,
        }
    }

    #[must_use]
    pub fn waiting(&self) -> Waiting {
        if self.has_work() {
            return Waiting::Ready;
        }
        match &self.state {
            Prepared { .. } => Waiting::Start,
            Head { .. } => Waiting::Http(self.http.waiting()),
            Streaming { receiving, .. } if receiving.asked => Waiting::Response,
            Streaming { .. } => Waiting::Next,
            ErrorBody { .. } => Waiting::Response,
            Draining => Waiting::Draining,
            Idle => Waiting::Idle,
            Closing => Waiting::Closing,
            Closed => Waiting::Nothing,
        }
    }

    /// Reuses the HTTP machine and its carry-over, on the same authority and
    /// provider, only after `Reusable`. Refusal returns the prepared owner.
    #[expect(clippy::result_large_err, reason = "the owned admitted call is returned intact on refusal")]
    pub fn next_call(&mut self, mut prepared: Client) -> Result<(), Client> {
        match &self.state {
            Idle => {}
            Prepared { .. } | Head { .. } | Streaming { .. } | ErrorBody { .. } | Draining | Closing | Closed => {
                return Err(prepared);
            }
        }
        match &prepared.state {
            Prepared { .. } => {}
            Head { .. } | Streaming { .. } | ErrorBody { .. } | Draining | Idle | Closing | Closed => {
                return Err(prepared);
            }
        }
        if self.has_work()
            || self.http.waiting() != http::Waiting::Call
            || self.provider != prepared.provider
            || self.authority != prepared.authority
            || self.limits != prepared.limits
        {
            return Err(prepared);
        }
        mem::swap(&mut self.http, &mut prepared.http);
        *self = prepared;
        Ok(())
    }
}

pub fn down(
    client: &mut Client,
    env: &Env<Limits>,
    request: Request,
    above: &mut Queue<Event>,
    below: &mut Queue<Down>,
) {
    check_env(client, env);
    match request {
        Request::Start => {
            client.state = match mem::replace(&mut client.state, Closed) {
                Prepared { call, receiving } => {
                    http_down(client, env, http::Request::Call(call), below);
                    client
                        .requests
                        .push(http::Request::Upload(Down::Demand { read: Read::Nothing, room: env.limits.http.send }));
                    Head { receiving }
                }
                state @ (Head { .. } | Streaming { .. } | ErrorBody { .. } | Draining | Idle | Closing | Closed) => {
                    state
                }
            };
        }
        Request::Next => match &mut client.state {
            Prepared { receiving, .. } | Head { receiving } | Streaming { receiving, .. } => {
                receiving.asked = true;
            }
            ErrorBody { .. } | Draining | Idle | Closing | Closed => {}
        },
        Request::Cancel | Request::Close => {
            if client.outcome == Outcome::Pending {
                client.outcome = Outcome::Cancelled;
            }
            closing(client, env, above, below);
        }
    }
    resume(client, env, above, below);
}

pub fn up(client: &mut Client, env: &Env<Limits>, event: Up, above: &mut Queue<Event>, below: &mut Queue<Down>) {
    check_env(client, env);
    match client.state {
        Prepared { .. } | Closing | Closed => return,
        Head { .. } | Streaming { .. } | ErrorBody { .. } | Draining | Idle => {}
    }
    let transport_failed = match &event {
        Up::Failed(_) => true,
        Up::Bytes(_) | Up::End | Up::Room => false,
    };
    let child = env.with(env.limits.http);
    let before = below.len();
    http::up(&mut client.http, &child, event, &mut client.http_events, below);
    sent_evidence(client, below, before);
    // A peer failure ends the accepted attempt even when ordered provider
    // output is parked on an undemanded Next. Data backpressure must not
    // postpone faults or settlement of the actual lower binding.
    let queued = queued_http_failure(client);
    // A failed stream is `Unavailable` whatever the HTTP machine made of it;
    // the queued error, if any, says how far the exchange had gone.
    let failure = if transport_failed {
        let detail = match queued {
            Some((_, detail)) => detail,
            None => bytes::copy_of(b"connection failed"),
        };
        Some((Failure::Unavailable, detail))
    } else {
        queued
    };
    if let Some((failure, detail)) = failure {
        fail_closing(client, env, failure, detail, above, below);
        return;
    }
    resume(client, env, above, below);
    match client.state {
        Idle => {
            if client.http.waiting() == http::Waiting::Close {
                closing(client, env, above, below);
            }
        }
        Prepared { .. } | Head { .. } | Streaming { .. } | ErrorBody { .. } | Draining | Closing | Closed => {}
    }
}

/// At most eight routing operations. The owner schedules another turn when
/// `has_work` is true; an undemanded output stays bounded in the client.
pub fn resume(client: &mut Client, env: &Env<Limits>, above: &mut Queue<Event>, below: &mut Queue<Down>) {
    check_env(client, env);
    for _route in 0..ROUTES {
        if client.stopped() {
            break;
        }
        if !client.outputs.is_empty() {
            if !client.asked() {
                break;
            }
            let event = client.outputs.pop().expect("the output queue is nonempty");
            output(client, event, env, above, below);
        } else if let Some(event) = client.sse_events.pop() {
            sse_event(client, event, env, above, below);
        } else if let Some(event) = client.http_events.pop() {
            http_event(client, event, env, above, below);
        } else if let Some(request) = client.requests.pop() {
            http_down(client, env, request, below);
        } else {
            let receiving = match &mut client.state {
                Streaming { receiving, .. } => receiving,
                Prepared { .. } | Head { .. } | ErrorBody { .. } | Draining | Idle | Closing | Closed => break,
            };
            if !receiving.asked {
                break;
            }
            if receiving.decoder.has_ready() {
                receiving.decoder.ready(&env.limits.native(), &mut client.outputs);
            } else if client.sse.waiting() == sse::Waiting::Next {
                sse_down(client, env, sse::Request::Next);
            } else if client.sse.waiting() == sse::Waiting::Above {
                let demand = match &client.event_data {
                    EventData::Json => client.collector_below.pop().expect("a collecting event has its next read"),
                    EventData::First | EventData::Sentinel(_) => Down::Demand { read: Read::Fill(1), room: 0 },
                    EventData::Idle | EventData::SentinelEnd | EventData::Collected(_) => break,
                };
                sse_down(client, env, sse::Request::Data(demand));
            } else {
                break;
            }
        }
    }
}

/// Report a caller-owned deadline or transport failure. One failure is
/// emitted before closing; already terminal/cancelled calls keep their result.
pub fn abort(
    client: &mut Client,
    env: &Env<Limits>,
    failure: Failure,
    above: &mut Queue<Event>,
    below: &mut Queue<Down>,
) {
    check_env(client, env);
    let detail = match failure {
        Failure::TimedOut { .. } => Box::new([]),
        Failure::Unauthorized
        | Failure::Refused
        | Failure::Unsupported
        | Failure::Exhausted { .. }
        | Failure::RateLimited { .. }
        | Failure::Overloaded
        | Failure::Unavailable
        | Failure::ContextTooLong
        | Failure::Invalid
        | Failure::Limit { .. }
        | Failure::Protocol
        | Failure::Cancelled => bytes::copy_of(b"call aborted by its owner"),
    };
    fail_closing(client, env, failure, detail, above, below);
}

/// Actual lower settlement, not merely the HTTP/SSE machines saying closed.
pub fn closed(client: &mut Client, env: &Env<Limits>, above: &mut Queue<Event>, below: &mut Queue<Down>) {
    check_env(client, env);
    match client.state {
        Closed => return,
        Prepared { .. } | Head { .. } | Streaming { .. } | ErrorBody { .. } | Draining | Idle | Closing => {}
    }
    if client.outcome == Outcome::Pending {
        fail(client, Failure::Unavailable, bytes::copy_of(b"stream closed before completion"), above);
    }
    close_machines(client, env, below);
    if client.outcome == Outcome::Cancelled {
        above.push(Event::Cancelled { owner: client.owner });
        client.outcome = Outcome::Terminal;
    }
    client.state = Closed;
    above.push(Event::Closed);
}

fn check_env(client: &Client, env: &Env<Limits>) {
    assert!(client.limits == env.limits, "limits are fixed for the client's lifetime");
}

fn http_down(client: &mut Client, env: &Env<Limits>, request: http::Request, below: &mut Queue<Down>) {
    let child = env.with(env.limits.http);
    let before = below.len();
    http::down(&mut client.http, &child, request, &mut client.http_events, below);
    sent_evidence(client, below, before);
}

fn sent_evidence(client: &mut Client, below: &Queue<Down>, before: u32) {
    if client.evidence == Evidence::Unsent {
        for down in below.iter().skip(usize_of(before)) {
            match down {
                Down::Send(_) => client.evidence = Evidence::Unknown,
                Down::Demand { .. } | Down::Finish => {}
            }
        }
    }
}

fn sse_down(client: &mut Client, env: &Env<Limits>, request: sse::Request) {
    let child = env.with(event_stream(&env.limits));
    sse::down(&mut client.sse, &child, request, &mut client.sse_events, &mut client.sse_below);
    route_sse_down(client);
}

fn route_sse_down(client: &mut Client) {
    if let Some(request) = client.sse_below.pop() {
        client.requests.push(http::Request::Body(request));
    }
}

fn http_event(
    client: &mut Client,
    event: http::Event,
    env: &Env<Limits>,
    above: &mut Queue<Event>,
    below: &mut Queue<Down>,
) {
    match event {
        http::Event::Response(response) => response_head(client, response, env, above, below),
        http::Event::Upload(Up::Room) => match &mut client.upload {
            Upload::Sending { body, offset } => {
                let end = offset.saturating_add(usize_of(env.limits.http.send)).min(client.upload_end);
                let piece = body.get(*offset..end).expect("the upload offset stays within the measured body");
                client.requests.push(http::Request::Upload(Down::Send(bytes::copy_of(piece))));
                *offset = end;
                if end == client.upload_end {
                    client.upload = Upload::Done;
                    client.requests.push(http::Request::Upload(Down::Finish));
                } else {
                    client
                        .requests
                        .push(http::Request::Upload(Down::Demand { read: Read::Nothing, room: env.limits.http.send }));
                }
            }
            Upload::Done => {}
        },
        http::Event::Upload(Up::Failed(_)) => client.upload = Upload::Done,
        http::Event::Upload(Up::Bytes(_) | Up::End) => {
            fail_closing(client, env, Failure::Protocol, bytes::copy_of(b"invalid upload event"), above, below);
        }
        http::Event::Body(event) => body_event(client, event, env, above, below),
        http::Event::Done(reuse) => {
            if client.outcome == Outcome::Pending {
                match client.state {
                    ErrorBody { .. } => error_end(client, env, above),
                    Prepared { .. } | Head { .. } | Streaming { .. } | Draining | Idle | Closing | Closed => {
                        fail(client, Failure::Protocol, bytes::copy_of(b"provider stream has no terminal"), above);
                    }
                }
            }
            match client.state {
                Draining => {
                    if reuse == http::Reuse::Keep && client.http.waiting() == http::Waiting::Call {
                        client.state = Idle;
                        above.push(Event::Reusable);
                        return;
                    }
                }
                Prepared { .. } | Head { .. } | Streaming { .. } | ErrorBody { .. } | Idle | Closing | Closed => {}
            }
            closing(client, env, above, below);
        }
        http::Event::Failed(error) => {
            let failure = http_failure(error, &env.limits);
            fail_closing(client, env, failure, bytes::copy_of(http_detail(error)), above, below);
        }
        http::Event::Closed => {}
    }
}

fn queued_http_failure(client: &Client) -> Option<(Failure, Box<[u8]>)> {
    for event in &client.http_events {
        match event {
            http::Event::Failed(error) => {
                return Some((http_failure(*error, &client.limits), bytes::copy_of(http_detail(*error))));
            }
            http::Event::Response(_)
            | http::Event::Upload(_)
            | http::Event::Body(_)
            | http::Event::Done(_)
            | http::Event::Closed => {}
        }
    }
    None
}

fn http_failure(error: http::Error, limits: &Limits) -> Failure {
    match error {
        http::Error::Refused(_) => Failure::Invalid,
        // A cut exchange is no answer of the provider's (llm/vocabulary.md, section 1.5).
        http::Error::Closed(_) | http::Error::Truncated { .. } | http::Error::Stream(_) => Failure::Unavailable,
        http::Error::Status
        | http::Error::Version
        | http::Error::Header
        | http::Error::Framing
        | http::Error::ChunkSize
        | http::Error::Chunk
        | http::Error::Trailer
        | http::Error::Upgrade => Failure::Protocol,
        http::Error::HeadTooLong => {
            Failure::Limit { which: crate::Cap::ResponseHead, bound: u64::from(limits.http.head) }
        }
        http::Error::TooManyHeaders => {
            Failure::Limit { which: crate::Cap::ResponseFields, bound: u64::from(limits.http.headers) }
        }
    }
}

/// What happened to the exchange, for the failure's detail. The limits' own
/// details replace these when the failure is reported.
const fn http_detail(error: http::Error) -> &'static [u8] {
    match error {
        http::Error::Refused(_) => b"request refused by the HTTP layer",
        http::Error::Closed(_) => b"connection closed before the request was sent",
        http::Error::Truncated { answered: false } => b"connection closed before a response",
        http::Error::Truncated { answered: true } => b"connection closed within the response",
        http::Error::Stream(_) => b"connection failed",
        http::Error::Status => b"malformed HTTP response: status line",
        http::Error::Version => b"malformed HTTP response: version",
        http::Error::Header => b"malformed HTTP response: header",
        http::Error::Framing => b"malformed HTTP response: framing",
        http::Error::ChunkSize => b"malformed HTTP response: chunk size",
        http::Error::Chunk => b"malformed HTTP response: chunk",
        http::Error::Trailer => b"malformed HTTP response: trailer",
        http::Error::Upgrade => b"malformed HTTP response: upgrade",
        http::Error::HeadTooLong => b"HTTP response head too long",
        http::Error::TooManyHeaders => b"HTTP response has too many headers",
    }
}

fn response_head(
    client: &mut Client,
    response: http::Response,
    env: &Env<Limits>,
    above: &mut Queue<Event>,
    below: &mut Queue<Down>,
) {
    client.evidence = Evidence::Response { status: response.status };
    let mut answer = Answer {
        status: response.status,
        request: request_id(client.provider, &response.headers),
        rate: openai::RateLimit { retry_after: None, reset: None, exhausted: false },
    };
    for header in &response.headers {
        answer.rate.observe(&header.name, &header.value);
    }
    let success = (200..300).contains(&answer.status);
    let detail = if !identity_encoding(&response.headers) {
        Some(bytes::copy_of(b"unsupported content encoding"))
    } else if success {
        // Public Responses can omit Content-Type on valid SSE.
        // The event decoder still requires a terminal event (llm/wire.md, 1.8).
        let media = media_type(&response.headers);
        let accepted = match media {
            Ok(Some(value)) => value.eq_ignore_ascii_case(b"text/event-stream"),
            Ok(None) => match client.provider {
                Provider::OpenAi => true,
                Provider::Anthropic => false,
            },
            Err(()) => false,
        };
        if accepted { None } else { Some(stream_type_detail(media)) }
    } else {
        None
    };
    if let Some(detail) = detail {
        let report = Report { request: answer.request, ..Report::none() };
        fail_report(client, Failure::Protocol, report, detail, above);
        closing(client, env, above, below);
        return;
    }
    client.state = match mem::replace(&mut client.state, Closed) {
        Head { receiving } if success => Streaming { answer, receiving },
        Head { .. } => ErrorBody { answer, error: List::with_capacity(env.limits.error_bytes) },
        Prepared { .. } | Streaming { .. } | ErrorBody { .. } | Draining | Idle | Closing | Closed => {
            unreachable!("a response answers the pending head")
        }
    };
    if !success {
        client.requests.push(http::Request::Body(Down::Demand {
            read: Read::Arrived { max: env.limits.error_bytes.saturating_add(1) },
            room: 0,
        }));
    }
}

const OPENAI_REQUEST_HEADER: &[u8] = b"x-request-id";

fn request_id(provider: Provider, headers: &[Header]) -> Box<[u8]> {
    let name: &[u8] = match provider {
        Provider::OpenAi => OPENAI_REQUEST_HEADER,
        Provider::Anthropic => b"request-id",
    };
    for header in headers {
        if header.name.eq_ignore_ascii_case(name) {
            return dialect::report_value(&header.value);
        }
    }
    Box::new([])
}

fn body_event(client: &mut Client, event: Up, env: &Env<Limits>, above: &mut Queue<Event>, below: &mut Queue<Down>) {
    match &mut client.state {
        Streaming { .. } => {
            let child = env.with(event_stream(&env.limits));
            sse::up(&mut client.sse, &child, event, &mut client.sse_events, &mut client.sse_below);
            route_sse_down(client);
        }
        ErrorBody { answer, error } => match event {
            Up::Bytes(data) => {
                let room = usize_of(error.room());
                for &byte in data.iter().take(room) {
                    error.push(byte).expect("error bytes are within their cap");
                }
                if data.len() > room {
                    let failure = openai::classify(client.provider, answer.status, None, answer.rate, env.wall);
                    let detail = error_cut(error.as_slice(), env.limits.detail_bytes);
                    fail_closing(client, env, failure, detail, above, below);
                } else {
                    client.requests.push(http::Request::Body(Down::Demand {
                        read: Read::Arrived { max: error.room().saturating_add(1) },
                        room: 0,
                    }));
                }
            }
            Up::End => error_end(client, env, above),
            Up::Failed(_) | Up::Room => {
                fail_closing(client, env, Failure::Unavailable, bytes::copy_of(b"error body failed"), above, below);
            }
        },
        Prepared { .. } | Head { .. } | Draining | Idle | Closing | Closed => {}
    }
}

fn event_stream(limits: &Limits) -> sse::Limits {
    sse::Limits { line: limits.skip, event: limits.skip, field: limits.sse.field, chunk: limits.sse.chunk }
}

fn sse_event(
    client: &mut Client,
    event: sse::Event,
    env: &Env<Limits>,
    above: &mut Queue<Event>,
    below: &mut Queue<Down>,
) {
    let (answer, receiving) = match &mut client.state {
        Streaming { answer, receiving } => (answer, receiving),
        Prepared { .. } | Head { .. } | ErrorBody { .. } | Draining | Idle | Closing | Closed => return,
    };
    match event {
        sse::Event::Opened => {
            client.event_data = EventData::First;
        }
        sse::Event::Data(event) => {
            event_data(client, event, env, above, below);
        }
        sse::Event::Dispatched(dispatch) => {
            let before = usize_of(client.outputs.len());
            let data = mem::replace(&mut client.event_data, EventData::Idle);
            let decoder = &mut receiving.decoder;
            let parsed = match data {
                EventData::Collected(document) => decoder.event(
                    &dispatch.name,
                    document,
                    client.collector.take_supplement(),
                    &env.limits.native(),
                    env.wall,
                    answer.status,
                    answer.rate,
                    &mut client.outputs,
                ),
                EventData::SentinelEnd => {
                    decoder.end(&env.limits.native(), &mut client.outputs);
                    Ok(())
                }
                EventData::Idle | EventData::First | EventData::Json | EventData::Sentinel(_) => {
                    Err(openai::DecodeError::Malformed)
                }
            };
            if let Err(error) = parsed {
                let failure = match error {
                    openai::DecodeError::TooLarge { which, bound } => Failure::Limit { which, bound },
                    openai::DecodeError::Malformed | openai::DecodeError::Missing | openai::DecodeError::WrongType => {
                        Failure::Protocol
                    }
                };
                fail_closing(client, env, failure, bytes::copy_of(b"malformed provider event"), above, below);
            } else {
                for output in client.outputs.iter().skip(before) {
                    match output {
                        dialect::Output::Progress => {}
                        dialect::Output::Part(_)
                        | dialect::Output::TextDelta { .. }
                        | dialect::Output::ToolStart { .. }
                        | dialect::Output::ArgumentsDelta { .. }
                        | dialect::Output::ReasoningDelta { .. }
                        | dialect::Output::Completed { .. }
                        | dialect::Output::Failed { .. } => {
                            client.activity = client.activity.checked_add(1).expect("an SSE message count fits u64");
                            break;
                        }
                    }
                }
            }
        }
        sse::Event::Ended => receiving.decoder.end(&env.limits.native(), &mut client.outputs),
        sse::Event::Failed(error) => {
            let failure = match error {
                sse::Error::LineTooLong | sse::Error::EventTooLong => {
                    Failure::Limit { which: crate::Cap::Skip, bound: u64::from(env.limits.skip) }
                }
                sse::Error::FieldTooLong => {
                    Failure::Limit { which: crate::Cap::Field, bound: u64::from(env.limits.sse.field) }
                }
                sse::Error::Stream(_) => Failure::Unavailable,
            };
            fail_closing(client, env, failure, bytes::copy_of(b"event stream failed"), above, below);
        }
        sse::Event::Closed => {}
    }
}

/// Route one data delivery; the first byte chooses JSON or the fixed sentinel.
fn event_data(client: &mut Client, event: Up, env: &Env<Limits>, above: &mut Queue<Event>, below: &mut Queue<Down>) {
    let state = mem::replace(&mut client.event_data, EventData::Idle);
    match state {
        EventData::First => match event {
            Up::Bytes(bytes) => {
                assert_eq!(bytes.len(), 1, "the first data demand is one byte");
                if bytes.first() == Some(&b'[') {
                    client.event_data = EventData::Sentinel(1);
                } else {
                    if client.collector.waiting() == collector::Waiting::Close {
                        client.collector.restart();
                    }
                    let child = env.with(dialect::collector_limits(client.provider, &env.limits));
                    collector::down(
                        &mut client.collector,
                        &child,
                        collector::Request::Collect,
                        &mut client.collector_events,
                        &mut client.collector_below,
                    );
                    let first = client.collector_below.pop().expect("the collector reads its first byte");
                    assert_eq!(
                        first,
                        Down::Demand { read: Read::Fill(1), room: 0 },
                        "the collector starts with one byte"
                    );
                    client.event_data = EventData::Json;
                    collected_data(client, Up::Bytes(bytes), env, above, below);
                }
            }
            Up::End => {
                fail_closing(client, env, Failure::Protocol, bytes::copy_of(b"empty provider event"), above, below);
            }
            Up::Failed(_) => {}
            Up::Room => unreachable!("SSE data is read only"),
        },
        EventData::Json => {
            client.event_data = EventData::Json;
            match event {
                Up::Failed(_) => {}
                Up::Bytes(_) | Up::End | Up::Room => collected_data(client, event, env, above, below),
            }
        }
        EventData::Sentinel(at) => match event {
            Up::Bytes(bytes) => {
                let mut at = at;
                for &byte in &bytes {
                    if b"[DONE]".get(usize_of(at)) != Some(&byte) {
                        let detail = bytes::copy_of(b"invalid provider sentinel");
                        fail_closing(client, env, Failure::Protocol, detail, above, below);
                        return;
                    }
                    at = at.checked_add(1).expect("fixed sentinel length");
                }
                client.event_data = EventData::Sentinel(at);
            }
            Up::End => {
                if at == 6 {
                    client.event_data = EventData::SentinelEnd;
                } else {
                    let detail = bytes::copy_of(b"truncated provider sentinel");
                    fail_closing(client, env, Failure::Protocol, detail, above, below);
                }
            }
            Up::Failed(_) => {}
            Up::Room => unreachable!("SSE data is read only"),
        },
        EventData::Idle | EventData::SentinelEnd | EventData::Collected(_) => {
            unreachable!("data answers an outstanding read")
        }
    }
}

fn collected_data(
    client: &mut Client,
    event: Up,
    env: &Env<Limits>,
    above: &mut Queue<Event>,
    below: &mut Queue<Down>,
) {
    let child = env.with(dialect::collector_limits(client.provider, &env.limits));
    collector::up(&mut client.collector, &child, event, &mut client.collector_events, &mut client.collector_below);
    match client.collector_events.pop() {
        Some(collector::Event::Collected(document)) => client.event_data = EventData::Collected(document),
        Some(collector::Event::Failed(error)) => {
            let detail = bytes::copy_of(b"provider JSON failed");
            fail_closing(client, env, dialect::failure(error, &env.limits), detail, above, below);
        }
        Some(collector::Event::Closed) => unreachable!("the active collector was not closed"),
        None => {}
    }
}

fn output(
    client: &mut Client,
    event: dialect::Output,
    env: &Env<Limits>,
    above: &mut Queue<Event>,
    below: &mut Queue<Down>,
) {
    let receiving = match &mut client.state {
        Streaming { receiving, .. } => receiving,
        Prepared { .. } | Head { .. } | ErrorBody { .. } | Draining | Idle | Closing | Closed => return,
    };
    match event {
        dialect::Output::Part(part) => match part {
            Ok(block) => {
                let size = block_size(&block);
                let next = receiving.content_bytes.checked_add(size);
                match next {
                    Some(next) if next <= u64::from(env.limits.receiving) => receiving.content_bytes = next,
                    Some(_) | None => {
                        let failure =
                            Failure::Limit { which: crate::Cap::Answer, bound: u64::from(env.limits.receiving) };
                        fail_closing(client, env, failure, Box::new([]), above, below);
                        return;
                    }
                }
                if receiving.content.push(block.clone()).is_err() {
                    let failure =
                        Failure::Limit { which: crate::Cap::OutputItems, bound: u64::from(env.limits.output_items) };
                    fail_closing(client, env, failure, Box::new([]), above, below);
                } else {
                    receiving.asked = false;
                    above.push(Event::Block { owner: client.owner, block });
                }
            }
            Err(error) => {
                let failure = match error {
                    Error::Limit { which, bound } => Failure::Limit { which, bound },
                    Error::Invalid { .. } | Error::Unsupported { .. } => Failure::Protocol,
                };
                fail_closing(client, env, failure, bytes::copy_of(b"completion translation failed"), above, below);
            }
        },
        dialect::Output::TextDelta { index, content_index, text } => {
            receiving.asked = false;
            above.push(Event::Delta { owner: client.owner, delta: Delta::Text { index, content_index, text } });
        }
        dialect::Output::ToolStart { index, id, name } => {
            receiving.asked = false;
            above.push(Event::Delta { owner: client.owner, delta: Delta::ToolStart { index, id, name } });
        }
        dialect::Output::ArgumentsDelta { index, delta } => {
            receiving.asked = false;
            above.push(Event::Delta { owner: client.owner, delta: Delta::ToolArguments { index, delta } });
        }
        dialect::Output::ReasoningDelta { index, summary_index, text } => {
            receiving.asked = false;
            above.push(Event::Delta { owner: client.owner, delta: Delta::Reasoning { index, summary_index, text } });
        }
        dialect::Output::Completed { stop, usage, served } => {
            let content = mem::replace(&mut receiving.content, List::with_capacity(0));
            let mut content = content.into_boxed();
            // Give the terminal its optional patch scratch back before it
            // augments the mandatory replay.
            if client.collector.disable_supplement() {
                receiving.decoder.complete_summaries(&mut content, receiving.content_bytes, &env.limits.native());
            }
            client.outcome = Outcome::Terminal;
            above.push(Event::Completed {
                owner: client.owner,
                completion: Completion { content, stop, usage, served },
            });
            close_sse(client, env);
            client.state = Draining;
            client.requests.clear();
            client.requests.push(http::Request::Discard);
        }
        dialect::Output::Failed { failure, report, detail } => {
            fail_report(client, failure, report, detail, above);
            closing(client, env, above, below);
        }
        dialect::Output::Progress => {}
    }
}

fn fail_closing(
    client: &mut Client,
    env: &Env<Limits>,
    failure: Failure,
    detail: Box<[u8]>,
    above: &mut Queue<Event>,
    below: &mut Queue<Down>,
) {
    fail(client, failure, detail, above);
    closing(client, env, above, below);
}

fn fail(client: &mut Client, failure: Failure, detail: Box<[u8]>, above: &mut Queue<Event>) {
    fail_report(client, failure, Report::none(), detail, above);
}

fn fail_report(client: &mut Client, failure: Failure, mut report: Report, detail: Box<[u8]>, above: &mut Queue<Event>) {
    if client.outcome != Outcome::Pending {
        return;
    }
    match &mut client.state {
        Streaming { answer, .. } | ErrorBody { answer, .. } => {
            report.request = mem::replace(&mut answer.request, Box::new([]));
        }
        Prepared { .. } | Head { .. } | Draining | Idle | Closing | Closed => {}
    }
    // A decoded head can be queued when an unsolicited lower failure wins
    // over undemanded provider output. Its status is still observed evidence.
    for event in &client.http_events {
        match event {
            http::Event::Response(response) => {
                report.request = request_id(client.provider, &response.headers);
                client.evidence = Evidence::Response { status: response.status };
            }
            http::Event::Upload(_)
            | http::Event::Body(_)
            | http::Event::Done(_)
            | http::Event::Failed(_)
            | http::Event::Closed => {}
        }
    }
    client.outcome = Outcome::Terminal;
    let detail = match failure {
        Failure::Limit { which, bound } => openai::limit_detail(which, bound),
        Failure::TimedOut { phase } => openai::clip_detail(timeout_detail(phase), client.limits.detail_bytes),
        Failure::Unauthorized
        | Failure::Refused
        | Failure::Unsupported
        | Failure::Exhausted { .. }
        | Failure::RateLimited { .. }
        | Failure::Overloaded
        | Failure::Unavailable
        | Failure::ContextTooLong
        | Failure::Invalid
        | Failure::Protocol
        | Failure::Cancelled => detail,
    };
    let detail = openai::clip_detail(&detail, client.limits.detail_bytes);
    above.push(Event::Failed { owner: client.owner, failure, evidence: client.evidence, report, detail });
}

/// The deadline's name survives owner aborts, within the configured detail cap.
fn timeout_detail(phase: crate::Phase) -> &'static [u8] {
    match phase {
        crate::Phase::Connect => b"timed out connecting the socket",
        crate::Phase::Handshake => b"timed out completing the TLS handshake",
        crate::Phase::Head => b"timed out waiting for the response head",
        crate::Phase::Idle => b"timed out waiting for a response event",
        crate::Phase::Whole => b"timed out waiting for the whole call",
    }
}

fn error_end(client: &mut Client, env: &Env<Limits>, above: &mut Queue<Event>) {
    let (answer, body) = match &mut client.state {
        ErrorBody { answer, error } => (answer, error),
        Prepared { .. } | Head { .. } | Streaming { .. } | Draining | Idle | Closing | Closed => return,
    };
    let limits = env.limits.native();
    let document = crate::DocumentLimits {
        bytes: env.limits.error_bytes,
        strings: env.limits.error_bytes,
        tokens: env.limits.error_bytes,
        depth: env.limits.depth,
    };
    let decoded = match openai::Json::from_bytes(body.as_slice(), &document) {
        Ok(json) => {
            let decoded = openai::decode_error(&json, &limits);
            match decoded {
                Ok(mut error) => {
                    // A bare error still classifies a failure, but cannot supply
                    // summary-refusal evidence: only error.param does.
                    if client.provider == Provider::OpenAi
                        && (400..500).contains(&answer.status)
                        && error.param.as_ref() == SUMMARY_PARAM
                        && openai::json::field(json.view(), b"error") == Ok(None)
                    {
                        error.param = Box::new([]);
                    }
                    Ok(error)
                }
                Err(error) => Err(error),
            }
        }
        Err(error) => Err(error),
    };
    let error = decoded.ok();
    let failure = openai::classify(client.provider, answer.status, error.as_ref(), answer.rate, env.wall);
    let report = match &error {
        Some(error) => dialect::error_report(client.provider, error),
        None => Report::none(),
    };
    let detail = match error {
        Some(error) => error.message,
        None => openai::clip_detail(body.as_slice(), env.limits.detail_bytes),
    };
    fail_report(client, failure, report, detail, above);
}

// An oversized body contributes bounded, unparsed detail. Status and head
// classify it; closing immediately leaves the remaining proxy page unread.
fn error_cut(body: &[u8], detail_bytes: u32) -> Box<[u8]> {
    let marker = b"error body cut: ";
    let maximum = marker
        .len()
        .checked_add(body.len())
        .expect("marker and u32-bounded body fit usize")
        .min(usize_of(detail_bytes));
    let mut detail = Writer::new(maximum);
    let label = marker.get(..marker.len().min(maximum)).expect("bounded marker prefix");
    detail.put(label).expect("marker within measured detail");
    let room = maximum.checked_sub(label.len()).expect("marker fits detail");
    let prefix = body.get(..body.len().min(room)).expect("bounded unparsed body prefix");
    detail.put(prefix).expect("prefix within measured detail");
    detail.finish()
}

fn close_sse(client: &mut Client, env: &Env<Limits>) {
    match client.state {
        Draining | Idle | Closing | Closed => return,
        Prepared { .. } | Head { .. } | Streaming { .. } | ErrorBody { .. } => {}
    }
    client.sse_events.clear();
    client.requests.clear();
    let child = env.with(dialect::collector_limits(client.provider, &env.limits));
    drop(client.collector_below.pop());
    drop(client.collector_events.pop());
    collector::down(
        &mut client.collector,
        &child,
        collector::Request::Close,
        &mut client.collector_events,
        &mut client.collector_below,
    );
    drop(client.collector_events.pop());
    drop(client.collector_below.pop());
    client.event_data = EventData::Idle;
    sse_down(client, env, sse::Request::Close);
}

fn close_machines(client: &mut Client, env: &Env<Limits>, below: &mut Queue<Down>) {
    if client.stopped() {
        return;
    }
    close_sse(client, env);
    client.requests.clear();
    client.http_events.clear();
    client.outputs.clear();
    client.upload = Upload::Done;
    client.state = Closing;
    http_down(client, env, http::Request::Close, below);
    client.http_events.clear();
}

fn closing(client: &mut Client, env: &Env<Limits>, above: &mut Queue<Event>, below: &mut Queue<Down>) {
    if client.stopped() {
        return;
    }
    close_machines(client, env, below);
    above.push(Event::Close);
}

#[must_use]
pub fn largest_read(limits: &Limits) -> u32 {
    http::largest_read(&limits.http)
}

#[must_use]
pub fn largest_room(limits: &Limits) -> u32 {
    http::largest_room(&limits.http)
}

/// Whether these limits are representable: every edge bound they size
/// is finite and every capacity they derive fits (programming-model.md, 6.3).
/// HTTP, SSE and JSON demands fit their lower streams; tagged projections,
/// error documents and tokenizer lengths have representable capacities.
#[must_use]
pub fn valid(limits: &Limits) -> bool {
    limits.error_bytes > 0
        && limits.error_bytes < u32::MAX
        && limits.http.headers >= 6
        && limits.output_items > 0
        && limits.depth > 0
        && limits.tokens > 0
        && http::valid(&limits.http)
        && limits.sse.chunk > 0
        && sse::largest_demand(&limits.sse) <= limits.http.read
        && tokenizer::largest_demand(&filter::collector(limits).tokenizer) <= limits.sse.chunk
        && limits.skip < u32::MAX
        && openai::filter::valid(limits)
        && anthropic::filter::valid(limits)
}

/// Bounds request encoding workspace.
/// One borrowed request's fixed encoder/grammar scratch, excluding its reserved bytes.
/// Neither document density nor request counts grow it (llm/wire.md, section 1.2).
#[must_use]
pub fn encoder_bound(limits: &Limits) -> Option<u64> {
    openai::encoder_bound(&limits.native())
}

fn measure_headers(
    endpoint: &Endpoint,
    credential: Option<&Credential>,
    session: Option<&[u8; 36]>,
    limits: &Limits,
    coding: Encoding,
    content_length: u64,
) -> Result<u32, Error> {
    if let Some(credential) = credential
        && (credential.value.is_empty() || !header_value(&credential.value))
    {
        return Err(Error::Invalid { cause: Invalid::Credential });
    }
    if endpoint.provider == Provider::Anthropic
        && let Some(credential) = credential
        && credential.scheme == Scheme::Bearer
    {
        return Err(Error::Invalid { cause: Invalid::Credential });
    }
    let (scheme, value_bytes) = match credential {
        Some(credential) => (Some(credential.scheme), credential.value.len()),
        None => (None, 0),
    };
    let fields = route_fields(endpoint, session);
    let total = head_length(endpoint, value_bytes, coding, content_length, scheme, &fields)?;
    let mut fixed_count = if credential.is_some() { 5_usize } else { 4_usize };
    if coding == Encoding::Gzip {
        fixed_count =
            fixed_count.checked_add(1).ok_or(Error::limit(crate::Cap::ResponseFields, limits.http.headers))?;
    }
    for field in &fields {
        if field.is_some() {
            fixed_count =
                fixed_count.checked_add(1).ok_or(Error::limit(crate::Cap::ResponseFields, limits.http.headers))?;
        }
    }
    if total > usize_of(limits.http.request) {
        return Err(Error::limit(crate::Cap::RequestHead, limits.http.request));
    }
    if endpoint
        .headers
        .len()
        .checked_add(fixed_count)
        .ok_or(Error::limit(crate::Cap::ResponseFields, limits.http.headers))?
        > usize_of(limits.http.headers)
    {
        return Err(Error::limit(crate::Cap::ResponseFields, limits.http.headers));
    }
    u32::try_from(total).or(Err(Error::limit(crate::Cap::RequestHead, limits.http.request)))
}

fn headers(
    endpoint: &Endpoint,
    credential: Option<&Credential>,
    session: Option<&[u8; 36]>,
    limits: &Limits,
    coding: Encoding,
    content_length: u64,
) -> Result<Box<[Header]>, Error> {
    measure_headers(endpoint, credential, session, limits, coding, content_length)?;
    let mut headers = List::with_capacity(limits.http.headers);
    for (name, value) in [
        (b"Host".as_slice(), endpoint.authority.as_ref()),
        (b"Content-Type".as_slice(), b"application/json".as_slice()),
        (b"Accept".as_slice(), b"text/event-stream".as_slice()),
        (b"Accept-Encoding".as_slice(), b"identity".as_slice()),
    ] {
        headers
            .push(Header { name: bytes::copy_of(name), value: bytes::copy_of(value) })
            .expect("fixed headers fit the checked cap");
    }
    if coding == Encoding::Gzip {
        headers
            .push(Header { name: bytes::copy_of(b"Content-Encoding"), value: bytes::copy_of(b"gzip") })
            .expect("the coding field fits the checked cap");
    }
    for header in credential_headers(endpoint, credential)? {
        headers.push(header).expect("route and credential fields fit the checked cap");
    }
    if let Some(session) = session {
        headers
            .push(Header { name: bytes::copy_of(SESSION), value: bytes::copy_of(session) })
            .expect("the session field fits the checked cap");
    }
    for header in &endpoint.headers {
        headers.push(header.clone()).expect("extra headers fit the checked cap");
    }
    Ok(headers.into_boxed())
}

/// The route's version and credential fields, shared by calls and model-list reads
/// (skein/docs/design/llm/vocabulary.md, 1.6, and skein/docs/design/llm/wire.md, 1.9). No endpoint extra fields are copied.
pub fn credential_headers(endpoint: &Endpoint, credential: Option<&Credential>) -> Result<Box<[Header]>, Error> {
    let fields = provider_headers(endpoint);
    let mut headers = List::with_capacity(2);
    for (name, value) in fields.iter().flatten() {
        headers
            .push(Header { name: bytes::copy_of(name), value: bytes::copy_of(value) })
            .expect("provider headers fit the checked cap");
    }
    if let Some(credential) = credential {
        if credential.value.is_empty() || !header_value(&credential.value) {
            return Err(Error::Invalid { cause: Invalid::Credential });
        }
        let field = match (endpoint.provider, credential.scheme) {
            (Provider::Anthropic, Scheme::Key) => {
                Header { name: bytes::copy_of(b"x-api-key"), value: credential.value.clone() }
            }
            (Provider::Anthropic, Scheme::Bearer) => return Err(Error::Invalid { cause: Invalid::Credential }),
            (Provider::OpenAi, Scheme::Key | Scheme::Bearer) => {
                let len = credential.value.len().checked_add(7).ok_or(Error::Invalid { cause: Invalid::Head })?;
                let mut bearer = Writer::new(len);
                bearer.put(b"Bearer ").expect("the bearer prefix was measured");
                bearer.put(&credential.value).expect("the credential was measured");
                Header { name: bytes::copy_of(b"Authorization"), value: bearer.finish() }
            }
        };
        headers.push(field).expect("credential field fits the checked cap");
    }
    Ok(headers.into_boxed())
}

fn head_length(
    endpoint: &Endpoint,
    value_bytes: usize,
    coding: Encoding,
    content_length: u64,
    scheme: Option<Scheme>,
    fields: &[Option<(&[u8], &[u8])>],
) -> Result<usize, Error> {
    if endpoint.authority.is_empty() || !valid_authority(&endpoint.authority) || endpoint.target.first() != Some(&b'/')
    {
        return Err(Error::Invalid { cause: Invalid::Endpoint });
    }
    for &byte in &endpoint.target {
        if !(0x21..=0x7e).contains(&byte) || byte == b'#' {
            return Err(Error::Invalid { cause: Invalid::Endpoint });
        }
    }
    let mut total =
        header::field_len(b"Host".len(), endpoint.authority.len()).ok_or(Error::Invalid { cause: Invalid::Head })?;
    total = total.checked_add(value_bytes).ok_or(Error::Invalid { cause: Invalid::Head })?;
    for (index, header) in endpoint.headers.iter().enumerate() {
        if reserved(&header.name) || !header::is_token(&header.name) || !header_value(&header.value) {
            return Err(Error::Invalid { cause: Invalid::Header });
        }
        for previous in endpoint.headers.get(..index).ok_or(Error::Invalid { cause: Invalid::Header })? {
            if previous.is(&header.name) {
                return Err(Error::Invalid { cause: Invalid::Header });
            }
        }
        let len =
            header::field_len(header.name.len(), header.value.len()).ok_or(Error::Invalid { cause: Invalid::Head })?;
        total = total.checked_add(len).ok_or(Error::Invalid { cause: Invalid::Head })?;
    }
    // Check the wire length before allocating a request head or credential copy.
    for (name, value) in [
        (b"Content-Type".as_slice(), b"application/json".as_slice()),
        (b"Accept", b"text/event-stream"),
        (b"Accept-Encoding", b"identity"),
    ] {
        let len = header::field_len(name.len(), value.len()).ok_or(Error::Invalid { cause: Invalid::Head })?;
        total = total.checked_add(len).ok_or(Error::Invalid { cause: Invalid::Head })?;
    }
    if coding == Encoding::Gzip {
        let len = header::field_len(b"Content-Encoding".len(), b"gzip".len())
            .ok_or(Error::Invalid { cause: Invalid::Head })?;
        total = total.checked_add(len).ok_or(Error::Invalid { cause: Invalid::Head })?;
    }
    let credential_field = match (endpoint.provider, scheme) {
        (Provider::Anthropic, Some(Scheme::Bearer)) => return Err(Error::Invalid { cause: Invalid::Credential }),
        (Provider::OpenAi, Some(Scheme::Key | Scheme::Bearer)) => {
            header::field_len(b"Authorization".len(), b"Bearer ".len())
        }
        (Provider::Anthropic, Some(Scheme::Key)) => header::field_len(b"x-api-key".len(), 0),
        (Provider::OpenAi | Provider::Anthropic, None) => Some(0),
    };
    total = total
        .checked_add(credential_field.ok_or(Error::Invalid { cause: Invalid::Head })?)
        .ok_or(Error::Invalid { cause: Invalid::Head })?;
    for (name, value) in fields.iter().flatten() {
        let len = header::field_len(name.len(), value.len()).ok_or(Error::Invalid { cause: Invalid::Head })?;
        total = total.checked_add(len).ok_or(Error::Invalid { cause: Invalid::Head })?;
    }
    http::request_head_len(Method::Post, endpoint.target.len(), total, http::Body::Length(content_length), false)
        .ok_or(Error::Invalid { cause: Invalid::Head })
}

/// The field that keeps a conversation's Responses calls on the provider's
/// cached prefix (llm/wire.md, 1.8). Model-list reads carry none.
const SESSION: &[u8] = b"session_id";

/// The affinity key as a UUID, sent on Responses calls only.
fn session_id(endpoint: &Endpoint, prompt: &Prompt) -> Option<[u8; 36]> {
    match (endpoint.provider, prompt.affinity) {
        (Provider::OpenAi, Some(affinity)) => Some(crate::affinity::uuid(&affinity.key)),
        (Provider::OpenAi | Provider::Anthropic, _) => None,
    }
}

/// A call's fixed route fields: the provider's version field and the session.
fn route_fields<'a>(endpoint: &Endpoint, session: Option<&'a [u8; 36]>) -> [Option<(&'a [u8], &'a [u8])>; 2] {
    let [provider] = provider_headers(endpoint);
    match session {
        Some(session) => [provider, Some((SESSION, session.as_slice()))],
        None => [provider, None],
    }
}

fn provider_headers(endpoint: &Endpoint) -> [Option<(&'static [u8], &'static [u8])>; 1] {
    match endpoint.provider {
        Provider::OpenAi => [None],
        Provider::Anthropic => [default_header(endpoint, b"anthropic-version", b"2023-06-01")],
    }
}
fn default_header(
    endpoint: &Endpoint,
    name: &'static [u8],
    value: &'static [u8],
) -> Option<(&'static [u8], &'static [u8])> {
    for header in &endpoint.headers {
        if header.is(name) {
            return None;
        }
    }
    Some((name, value))
}

fn valid_authority(value: &[u8]) -> bool {
    for &byte in value {
        if !byte.is_ascii_alphanumeric() && !b".-:[]".contains(&byte) {
            return false;
        }
    }
    true
}

#[expect(clippy::disallowed_methods, reason = "the strict ASCII field predicate is one reading over HTTP's predicate")]
fn header_value(value: &[u8]) -> bool {
    value.iter().all(|&byte| byte.is_ascii() && header::is_field_byte(byte))
}

fn reserved(name: &[u8]) -> bool {
    for reserved in [
        b"host".as_slice(),
        b"authorization",
        b"chatgpt-account-id",
        b"session-id",
        b"session_id",
        b"thread-id",
        b"x-api-key",
        b"content-type",
        b"accept",
        b"accept-encoding",
        b"content-encoding",
        b"content-length",
        b"transfer-encoding",
        b"connection",
    ] {
        if name.eq_ignore_ascii_case(reserved) {
            return true;
        }
    }
    false
}

fn identity_encoding(headers: &[Header]) -> bool {
    let mut seen = false;
    for header in headers {
        if header.is(b"content-encoding") {
            if seen || !header::trim(&header.value).eq_ignore_ascii_case(b"identity") {
                return false;
            }
            seen = true;
        }
    }
    true
}

fn media_type(headers: &[Header]) -> Result<Option<&[u8]>, ()> {
    let mut found = None;
    for header in headers {
        if header.is(b"content-type") {
            if found.is_some() {
                return Err(());
            }
            let end = match bytes::find(&header.value, b";") {
                Some(end) => end,
                None => header.value.len(),
            };
            found = Some(header::trim(header.value.get(..end).expect("the delimiter is within the value")));
        }
    }
    Ok(found)
}

fn stream_type_detail(media: Result<Option<&[u8]>, ()>) -> Box<[u8]> {
    // Keep only a bounded media type, never its parameters or response body.
    const MEDIA_BYTES: usize = 64;
    const PREFIX: &[u8] = b"response is not an event stream (content-type: ";
    let value: &[u8] = match media {
        Ok(Some(value)) => {
            if value.len() > MEDIA_BYTES {
                b"too long"
            } else if let Some(slash) = bytes::find(value, b"/") {
                let kind = value.get(..slash).expect("the slash is within the media type");
                let subtype = value.get(slash.saturating_add(1)..).expect("the slash is within the media type");
                if header::is_token(kind) && header::is_token(subtype) { value } else { b"invalid" }
            } else {
                b"invalid"
            }
        }
        Ok(None) => b"missing",
        Err(()) => b"duplicate",
    };
    let length = PREFIX.len().checked_add(value.len()).expect("bounded media type");
    let length = length.checked_add(1).expect("bounded media detail");
    let mut out = Writer::new(length);
    out.put(PREFIX).expect("measured detail prefix");
    out.put(value).expect("measured media type");
    out.put(b")").expect("measured detail suffix");
    out.finish()
}

fn block_size(block: &Block) -> u64 {
    // Replay owns exactly its retained text and records. Its completion's
    // total belongs to the receiving reservation (llm/wire.md, section 1.2).
    let mut bytes = 0_u64;
    let replay = match block {
        Block::Text { text, replay } | Block::Refusal { text, replay } => {
            bytes = skein_lib::len_u64(text.len());
            replay.as_ref()
        }
        Block::ToolCall { id, name, arguments, replay } => {
            for part in [id, name, arguments] {
                bytes = bytes.saturating_add(skein_lib::len_u64(part.len()));
            }
            replay.as_ref()
        }
        Block::Oversize { id, name, .. } => {
            return skein_lib::len_u64(id.len()).saturating_add(skein_lib::len_u64(name.len()));
        }
        Block::Cut { id, name, arguments } => {
            return skein_lib::len_u64(id.len())
                .saturating_add(skein_lib::len_u64(name.len()))
                .saturating_add(skein_lib::len_u64(arguments.len()));
        }
        Block::ToolResult { id, text, .. } => {
            return skein_lib::len_u64(id.len()).saturating_add(skein_lib::len_u64(text.len()));
        }
        Block::Reasoning { replay } => Some(replay),
        Block::Dropped { .. } => return 0,
    };
    if let Some(replay) = replay {
        let document = replay.value.document();
        let records = List::<skein_json::Compact>::price(document.len()).expect("u32 record count fits u64");
        bytes = bytes.saturating_add(u64::from(document.text_len())).saturating_add(records);
    }
    bytes
}

#[cfg(test)]
mod tests;
