//! A cut or malformed HTTP exchange, as the failure a caller retries or not
//! (llm/vocabulary.md, section 1.5).
#![expect(clippy::wildcard_enum_match_arm, reason = "ordinary tests make focused partial-variant assertions")]
#![expect(clippy::disallowed_types, reason = "ordinary test code collects the events in Vec")]
#![expect(clippy::disallowed_methods, reason = "tests slice and search the bytes they deliver")]
#![expect(clippy::arithmetic_side_effects, reason = "the test's trusted cursor uses ordinary arithmetic")]

use super::*;
use skein_lib::{Time, Wall};

fn limits() -> Limits {
    Limits {
        http: http::Limits { request: 4096, head: 4096, headers: 32, read: 256, send: 4096 },
        sse: sse::Limits { line: 4096, event: 8192, field: 128, chunk: 128 },
        request: 8192,
        retained: 8192,
        strings: 4096,
        depth: 32,
        tokens: 1024,
        output_items: 16,
        input: 2048,
        reasoning: 2048,
        answer: 8192,
        detail_bytes: 256,
        tools: 16,
        history_items: 16,
        metadata: 2048,
        receiving: 1_048_576,
        skip: 8192,
        error_bytes: 4096,
        drop_reasoning: false,
        declared_output_tokens: 4096,
        calls_per_response: 7,
    }
}

fn call() -> Call {
    Call {
        owner: Token::new(7),
        prompt: Prompt {
            model: bytes::copy_of(b"test-model"),
            instructions: Box::new([]),
            tools: Box::new([]),
            choice: crate::ToolChoice::Auto,
            messages: Box::new([crate::Message {
                role: crate::Role::User,
                content: Box::new([Block::Text { text: bytes::copy_of(b"hi"), replay: None }]),
            }]),
            reasoning_effort: None,
            speed: None,
            affinity: None,
            max_output_tokens: None,
        },
        endpoint: Endpoint::openai(),
        credential: Some(Credential::bearer(bytes::copy_of(b"secret"))),
    }
}

fn gzip_call() -> Call {
    Call { endpoint: Endpoint { encoding: Encoding::Gzip, ..Endpoint::openai() }, ..call() }
}

/// One call, started and sent, with the events it has raised so far.
struct World {
    client: Client,
    env: Env<Limits>,
    above: Queue<Event>,
    below: Queue<Down>,
    events: Vec<Event>,
    read: Read,
    sent: Vec<u8>,
}

impl World {
    fn started() -> World {
        World::started_with(call())
    }

    fn started_with(call: Call) -> World {
        World::started_within(call, limits())
    }

    fn started_within(call: Call, limits: Limits) -> World {
        let client = Client::prepare(call, &limits).expect("the call is admitted");
        Self::started_client(client, limits)
    }

    fn started_client(client: Client, limits: Limits) -> World {
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let mut world = World {
            client,
            env,
            above: Queue::uncapped(),
            below: Queue::uncapped(),
            events: Vec::new(),
            read: Read::Nothing,
            sent: Vec::new(),
        };
        world.down(Request::Start);
        world
    }

    /// Run the client to rest, granting the room it demands as io would and
    /// noting whether it reads.
    fn settle(&mut self) {
        loop {
            while self.client.has_work() {
                resume(&mut self.client, &self.env, &mut self.above, &mut self.below);
            }
            while let Some(event) = self.above.pop() {
                self.events.push(event);
            }
            let mut room = false;
            while let Some(request) = self.below.pop() {
                match request {
                    Down::Demand { read, room: wanted } => {
                        room = wanted > 0;
                        self.read = if room { Read::Nothing } else { read };
                    }
                    Down::Send(bytes) => self.sent.extend_from_slice(&bytes),
                    Down::Finish => {}
                }
            }
            if !room || self.client.stopped() {
                return;
            }
            up(&mut self.client, &self.env, Up::Room, &mut self.above, &mut self.below);
        }
    }

    fn down(&mut self, request: Request) {
        down(&mut self.client, &self.env, request, &mut self.above, &mut self.below);
        self.settle();
    }

    fn up(&mut self, event: Up) {
        up(&mut self.client, &self.env, event, &mut self.above, &mut self.below);
        self.settle();
    }

    /// Deliver `data` as the client's reads take it.
    fn feed(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            let wanted = match self.read {
                Read::Nothing => panic!("the client reads nothing, with bytes left to deliver"),
                Read::Fill(count) => usize::try_from(count).unwrap(),
                Read::Scan { until, max } => {
                    let max = usize::try_from(max).unwrap();
                    match bytes::find(&data[..data.len().min(max)], until.as_bytes()) {
                        Some(offset) => offset + until.as_bytes().len(),
                        None => max,
                    }
                }
                Read::Line { max } => {
                    let max = usize::try_from(max).unwrap();
                    data[..data.len().min(max)]
                        .iter()
                        .position(|byte| *byte == b'\r' || *byte == b'\n')
                        .map_or(max, |at| at + 1)
                }
                Read::Arrived { max } => usize::try_from(max).unwrap(),
            }
            .min(data.len());
            let (now, later) = data.split_at(wanted);
            self.up(Up::Bytes(bytes::copy_of(now)));
            data = later;
        }
    }

    fn failure(&self) -> (Failure, Evidence, &[u8]) {
        let mut failed = self.events.iter().filter_map(|event| match event {
            Event::Failed { failure, evidence, detail, .. } => Some((*failure, *evidence, &**detail)),
            _ => None,
        });
        let first = failed.next().expect("the call failed");
        assert_eq!(failed.next(), None, "one terminal failure");
        first
    }
}

const HEAD: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: 1000\r\n\r\n";

#[test]
fn a_connection_closed_before_a_response_is_unavailable_possibly_sent() {
    let mut world = World::started();
    world.up(Up::End);
    let (failure, evidence, detail) = world.failure();
    assert_eq!(failure, Failure::Unavailable);
    assert_eq!(evidence, Evidence::Unknown);
    assert_eq!(detail, b"connection closed before a response");
}

#[test]
fn a_connection_cut_within_a_body_is_unavailable_with_a_response_received() {
    let mut world = World::started();
    world.down(Request::Next);
    world.feed(HEAD);
    world.feed(b"data: {");
    world.up(Up::End);
    let (failure, evidence, detail) = world.failure();
    assert_eq!(failure, Failure::Unavailable);
    assert_eq!(evidence, Evidence::Response { status: 200 });
    assert_eq!(detail, b"connection closed within the response");
}

#[test]
fn a_stream_failing_after_the_request_went_out_is_unavailable() {
    let mut world = World::started();
    world.up(Up::Failed(skein_lib::stream::Fault::Reset));
    let (failure, evidence, detail) = world.failure();
    assert_eq!(failure, Failure::Unavailable);
    assert_eq!(evidence, Evidence::Unknown);
    assert_eq!(detail, b"connection failed");
}

#[test]
fn a_malformed_status_line_is_still_a_protocol_failure() {
    let mut world = World::started();
    world.feed(b"HTTP/x.y 200 OK\r\n\r\n");
    let (failure, _, detail) = world.failure();
    assert_eq!(failure, Failure::Protocol);
    assert_eq!(detail, b"malformed HTTP response: status line");
}

/// The sent request's head, as text, and its body.
fn split(sent: &[u8]) -> (&str, &[u8]) {
    let at = bytes::find(sent, b"\r\n\r\n").expect("a whole head") + 4;
    (core::str::from_utf8(&sent[..at]).expect("a text head"), &sent[at..])
}

fn content_length(head: &str) -> usize {
    let line = head.lines().find_map(|line| line.strip_prefix("Content-Length: ")).expect("a Content-Length");
    line.parse().expect("decimal digits")
}

#[test]
fn a_gzip_endpoint_sends_its_rendered_body_gzip_encoded_with_its_length() {
    let world = World::started_with(gzip_call());
    let (head, body) = split(&world.sent);
    let rendered = translate::encode_request(Provider::OpenAi, &call().prompt, &limits().native()).unwrap();
    let mut room = bytes::zeroed(skein_deflate::gzip::bound(rendered.len()).unwrap());
    let end = skein_deflate::gzip::encode(&rendered, &mut room).unwrap();
    assert!(head.contains("\r\nContent-Encoding: gzip\r\n"), "{head}");
    assert_eq!(content_length(head), body.len());
    assert_eq!(body, &room[..end], "the body is the encoder's member of the rendered body");
    let measured = world.client.measured();
    let wide = |value: u32| usize::try_from(value).unwrap();
    assert_eq!(wide(measured.body), rendered.len());
    assert_eq!(wide(measured.compressed), room.len());
    assert_eq!(world.client.request_bytes(), skein_lib::len_u64(world.sent.len()));
    let digits = |length: usize| length.to_string().len();
    assert_eq!(wide(measured.head), head.len() - digits(body.len()) + digits(room.len()), "measured at the bound");
}

#[test]
fn a_gzip_endpoint_compresses_only_while_it_and_its_room_fit_the_request_bound() {
    let rendered = translate::encode_request(Provider::OpenAi, &call().prompt, &limits().native()).unwrap();
    let rendered = u32::try_from(rendered.len()).unwrap();
    // A body within one stored block takes 10 header, 5 block and 8 trailer
    // bytes beside its own in its bound: 2 × rendered + 23 holds both.
    let both = 2 * rendered + 23;
    for (request, gzip) in [(both, true), (both - 1, false)] {
        let mut bounds = limits();
        bounds.request = request;
        let world = World::started_within(gzip_call(), bounds);
        let (head, body) = split(&world.sent);
        assert_eq!(head.contains("\r\nContent-Encoding: gzip\r\n"), gzip, "{request}: {head}");
        assert_eq!(content_length(head), body.len());
        let measured = world.client.measured();
        assert_eq!(measured.compressed, if gzip { rendered + 23 } else { 0 }, "{request}");
        if !gzip {
            let as_rendered = translate::encode_request(Provider::OpenAi, &call().prompt, &bounds.native());
            assert_eq!(body, &*as_rendered.unwrap(), "a body past the bound's room is sent as rendered");
            assert_eq!(usize::try_from(measured.head).unwrap(), head.len());
        }
        assert_eq!(world.client.request_bytes(), skein_lib::len_u64(world.sent.len()));
        // The call stays within the largest reservation and its head within
        // the largest head the endpoint's bounds measure.
        assert!(reservation(measured, &bounds).unwrap() <= largest_reservation(&bounds).unwrap());
        assert!(u64::from(measured.body) + u64::from(measured.compressed) <= u64::from(request));
        let largest_head = request_head(&gzip_call().endpoint, &CredentialLimits { value: 6 }, &bounds);
        assert!(measured.head <= largest_head.unwrap(), "{request}");
    }
}

#[test]
fn an_openai_request_sends_its_rendered_body_as_it_is() {
    let mut input = call();
    input.endpoint = Endpoint::openai();
    input.credential = Some(Credential::key(bytes::copy_of(b"key")));
    let world = World::started_with(input);
    let (head, body) = split(&world.sent);
    let rendered = translate::encode_request(Provider::OpenAi, &call().prompt, &limits().native()).unwrap();
    assert!(!head.to_ascii_lowercase().contains("content-encoding"), "{head}");
    assert_eq!(content_length(head), body.len());
    assert_eq!(body, &*rendered);
    let measured = world.client.measured();
    let wide = |value: u32| usize::try_from(value).unwrap();
    assert_eq!((wide(measured.head), wide(measured.body), measured.compressed), (head.len(), body.len(), 0));
    assert_eq!(world.client.request_bytes(), skein_lib::len_u64(world.sent.len()));
}

#[test]
fn the_largest_head_and_body_have_an_exact_request_byte_measure() {
    let measured = Measured { head: u32::MAX, body: u32::MAX, compressed: 0 };
    assert_eq!(sent_bytes(measured, u64::from(u32::MAX)), 8_589_934_590);
    let gzip = Measured { head: u32::MAX, body: u32::MAX, compressed: u32::MAX };
    assert_eq!(sent_bytes(gzip, 9), 4_294_967_295 - 10 + 1 + 9, "the sent length's digits replace the bound's");
}

#[test]
fn a_caller_field_cannot_name_the_content_coding() {
    let mut input = call();
    let mut endpoint = Endpoint::openai();
    endpoint.headers = Box::new([Header { name: bytes::copy_of(b"Content-Encoding"), value: bytes::copy_of(b"br") }]);
    input.endpoint = endpoint;
    assert!(Client::prepare(input, &limits()).is_err());
}

#[test]
fn non_ascii_endpoint_or_credential_fields_are_invalid() {
    let endpoint = Endpoint {
        headers: Box::new([Header { name: bytes::copy_of(b"X-Extra"), value: bytes::copy_of(b"caf\xc3\xa9") }]),
        ..Endpoint::openai()
    };
    for (input, cause) in [
        (Call { endpoint, ..call() }, Invalid::Header),
        (Call { credential: Some(Credential::bearer(bytes::copy_of(b"caf\xc3\xa9"))), ..call() }, Invalid::Credential),
    ] {
        assert_eq!(Client::prepare(input, &limits()).err(), Some(Error::Invalid { cause }));
    }
}

/// Dispatch a collected SSE message while the caller has no Next outstanding.
fn dispatch_without_next(world: &mut World, source: &[u8], activity: u64) -> bool {
    let json = openai::Json::from_bytes(source, &world.env.limits.native().document()).unwrap();
    world.client.event_data = EventData::Collected(json.document().clone());
    sse_event(
        &mut world.client,
        sse::Event::Dispatched(sse::Dispatch { name: bytes::copy_of(b"message"), id: Box::new([]) }),
        &world.env,
        &mut world.above,
        &mut world.below,
    );
    assert!(!world.client.asked(), "the caller has not demanded its next output");
    assert!(world.above.is_empty(), "dispatch holds output until Next");
    assert_eq!(world.client.activity(), activity, "activity is counted before output is drained: {source:?}");
    let mut completed = false;
    while let Some(output) = world.client.outputs.pop() {
        match output {
            dialect::Output::Completed { .. } => completed = true,
            dialect::Output::Failed { failure, .. } => panic!("expected a valid stream, got {failure:?}"),
            dialect::Output::Part(Err(error)) => panic!("expected a valid part, got {error:?}"),
            dialect::Output::Part(Ok(_))
            | dialect::Output::TextDelta { .. }
            | dialect::Output::ToolStart { .. }
            | dialect::Output::ArgumentsDelta { .. }
            | dialect::Output::ReasoningDelta { .. }
            | dialect::Output::Progress => {}
        }
    }
    completed
}

#[test]
fn responses_activity_counts_output_at_dispatch_and_ignores_status_and_extension_events() {
    {
        let endpoint = Endpoint::openai();
        let mut input = call();
        input.endpoint = endpoint;
        input.credential = Some(Credential::key(bytes::copy_of(b"key")));
        let mut world = World::started_with(input);
        world.feed(HEAD);
        assert_eq!(world.client.activity(), 0, "the response head carries no model output");
        for source in [
            br#"{"type":"ping"}"#.as_slice(),
            br#"{"type":"response.created"}"#,
            br#"{"type":"response.in_progress"}"#,
            br#"{"type":"future.extension"}"#,
            br#"{"type":"response.content_part.added"}"#,
            br#"{"type":"response.output_text.done"}"#,
            br#"{"type":"response.content_part.done"}"#,
            br#"{"type":"response.output_item.added","output_index":0,"item":{"id":"msg_1","type":"message"}}"#,
        ] {
            assert!(!dispatch_without_next(&mut world, source, 0));
        }
        assert!(!dispatch_without_next(
            &mut world,
            br#"{"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":"Hello"}"#,
            1,
        ));
        assert!(!dispatch_without_next(&mut world, br#"{"type":"response.in_progress"}"#, 1));
        assert!(!dispatch_without_next(
            &mut world,
            br#"{"type":"response.output_item.done","output_index":0,"item":{"id":"msg_1","type":"message","content":[{"type":"output_text","text":"Hello"}]}}"#,
            2,
        ));
        assert!(dispatch_without_next(
            &mut world,
            br#"{"type":"response.completed","response":{"status":"completed"}}"#,
            3,
        ));
        assert!(!dispatch_without_next(&mut world, br#"{"type":"future.extension"}"#, 3));
    }
}

#[test]
fn responses_summary_progress_does_not_count_as_activity() {
    let mut world = World::started_with(provider_call(Provider::OpenAi));
    world.feed(HEAD);
    let native = [
        br#"{"type":"response.output_item.added","output_index":0,"item":{"id":"r","type":"reasoning"}}"#.as_slice(),
        br#"{"type":"response.reasoning_summary_text.delta","output_index":0,"summary_index":0,"delta":"not visible"}"#,
        br#"{"type":"response.reasoning_summary_part.done","output_index":0}"#,
        br#"{"type":"response.reasoning_summary_text.done","output_index":0}"#,
    ];
    for event in native {
        assert!(!dispatch_without_next(&mut world, event, 0));
    }
}

#[test]
fn responses_completed_summary_checks_decoded_prose_across_deliveries() {
    const VALUE: &[u8] = b"synthetic\"key\\value";
    const FRAMES: &[&str] = &[
        r#"{"type":"response.output_item.added","output_index":0,"item":{"id":"r","type":"reasoning"}}"#,
        r#"{"type":"response.reasoning_summary_text.delta","output_index":0,"summary_index":0,"delta":"synthetic\"key\\value"}"#,
        r#"{"item":{"summary":[{"text":"heard: synthetic\u0022key\u005cvalue","type":"summary_text"}],"type":"reasoning","id":"r","encrypted_content":"cipher"},"type":"response.output_item.done","output_index":0}"#,
        r#"{"type":"response.completed","response":{"status":"completed"}}"#,
    ];
    let input = Call { credential: Some(Credential::bearer(bytes::copy_of(VALUE))), ..call() };
    let mut world = World::started_with(input);
    let mut body = Vec::new();
    for frame in FRAMES {
        body.extend_from_slice(b"data: ");
        body.extend_from_slice(frame.as_bytes());
        body.extend_from_slice(b"\n\n");
    }
    let mut head = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: ".to_vec();
    head.extend_from_slice(Decimal::of(u64::try_from(body.len()).unwrap()).as_bytes());
    head.extend_from_slice(b"\r\n\r\n");
    world.feed(&head);
    for byte in &body {
        if world.client.waiting() == Waiting::Next {
            world.down(Request::Next);
        }
        world.feed(core::slice::from_ref(byte));
    }
    if world.client.waiting() == Waiting::Next {
        world.down(Request::Next);
    }
    let [
        Event::Block { block: Block::Reasoning { replay: part }, .. },
        Event::Completed { completion, .. },
        Event::Reusable,
    ] = world.events.as_slice()
    else {
        panic!(
            "expected one block, one terminal and reuse, with no summary delta: {:?}, {:?}",
            world.events,
            world.client.waiting()
        )
    };
    let [Block::Reasoning { replay }] = completion.content.as_ref() else { panic!("mandatory reasoning") };
    assert!(replay.reasoning_summary(crate::REASONING_SUMMARY_BYTES).is_empty());
    assert_eq!(replay, part);
    let document = world.env.limits.native().document();
    assert_eq!(
        replay.value.to_bytes(&document).unwrap().as_ref(),
        br#"{"summary":[],"type":"reasoning","id":"r","encrypted_content":"cipher"}"#
    );
}

#[test]
fn anthropic_activity_counts_output_at_dispatch_and_ignores_pings() {
    let mut input = call();
    input.endpoint = Endpoint::anthropic();
    input.credential = Some(Credential::key(bytes::copy_of(b"key")));
    let mut world = World::started_with(input);
    world.feed(HEAD);
    assert_eq!(world.client.activity(), 0);
    for source in [
        br#"{"type":"ping"}"#.as_slice(),
        br#"{"type":"future.extension"}"#,
        br#"{"type":"message_start","message":{"type":"message","role":"assistant","content":[]}}"#,
        br#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
    ] {
        assert!(!dispatch_without_next(&mut world, source, 0));
    }
    assert!(!dispatch_without_next(
        &mut world,
        br#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello"}}"#,
        1,
    ));
    assert!(!dispatch_without_next(&mut world, br#"{"type":"ping"}"#, 1));
    assert!(!dispatch_without_next(&mut world, br#"{"type":"content_block_stop","index":0}"#, 2));
    assert!(!dispatch_without_next(&mut world, br#"{"type":"message_delta","delta":{"stop_reason":"end_turn"}}"#, 2,));
    assert!(dispatch_without_next(&mut world, br#"{"type":"message_stop"}"#, 3));
    assert!(!dispatch_without_next(&mut world, br#"{"type":"ping"}"#, 3));
}

#[test]
fn a_done_sentinel_counts_the_terminal_it_decodes() {
    let mut world = World::started();
    world.down(Request::Next);
    world.feed(HEAD);
    world.feed(b"data: [DONE]\n\n");
    assert_eq!(world.client.activity(), 1);
    assert_eq!(world.failure().0, Failure::Protocol, "an incomplete stream ends in failure");
}

#[test]
fn a_malformed_message_fails_without_counting_activity() {
    let mut world = World::started();
    world.down(Request::Next);
    world.feed(HEAD);
    world.feed(b"data: {\"type\":4}\n\n");
    assert_eq!(world.client.activity(), 0);
    assert_eq!(world.failure().0, Failure::Protocol);
}

fn provider_call(provider: Provider) -> Call {
    let mut input = call();
    input.endpoint = match provider {
        Provider::OpenAi => Endpoint::openai(),
        Provider::Anthropic => Endpoint::anthropic(),
    };
    if provider != Provider::OpenAi {
        input.credential = Some(Credential::key(bytes::copy_of(b"key")));
    }
    input
}

#[test]
fn an_owned_measurement_preserves_provider_bytes_lengths_and_policy() {
    for provider in [Provider::OpenAi, Provider::Anthropic] {
        for enabled in [false, true] {
            for encoding in [Encoding::Identity, Encoding::Gzip] {
                let mut input = provider_call(provider);
                input.endpoint.encoding = encoding;
                let mut bounds = limits();
                let admitted = bounds;
                let expected = measure(&input.prompt, input.credential.as_ref(), &input.endpoint, &bounds).unwrap();
                let rendered = match provider {
                    Provider::OpenAi => translate::encode_request(provider, &input.prompt, &bounds.native()).unwrap(),
                    Provider::Anthropic => {
                        anthropic::encode_request(&input.prompt, bounds.declared_output_tokens, &bounds.native())
                            .unwrap()
                    }
                };
                let checked = measure_request(input, &bounds, enabled).unwrap();
                assert_eq!(checked.measured(), expected);
                assert_eq!(checked.drop_reasoning, enabled);
                // Changing the caller's copy cannot change the admitted request.
                bounds.request = 0;
                bounds.drop_reasoning = !enabled;
                let prepared = Client::prepare_measured(checked).unwrap();
                assert_eq!(prepared.limits, admitted);
                assert_eq!(prepared.measured(), expected);
                assert_eq!(rendered.len(), usize::try_from(expected.body).unwrap());
                let actual = match &prepared.upload {
                    Upload::Sending { body, .. } => body,
                    Upload::Done => panic!("a prepared call holds its upload"),
                };
                if expected.compressed == 0 {
                    assert_eq!(actual, &rendered, "{provider:?}/{enabled}/{encoding:?}");
                } else {
                    let mut room = bytes::zeroed(usize::try_from(expected.compressed).unwrap());
                    let end = skein_deflate::gzip::encode(&rendered, &mut room).unwrap();
                    assert_eq!(prepared.upload_end, end);
                    assert_eq!(actual, &room, "{provider:?}/{enabled}/{encoding:?}");
                }
                assert!(
                    measure_request(provider_call(provider), &bounds, enabled).is_err(),
                    "a new input uses its own limits"
                );
            }
        }
    }
}

#[test]
fn owned_measurement_preserves_admission_refusals() {
    for provider in [Provider::OpenAi, Provider::Anthropic] {
        for enabled in [false, true] {
            for fault in 0_usize..6 {
                let mut input = provider_call(provider);
                let mut bounds = limits();
                match fault {
                    0 => bounds.request = 1,
                    1 => input.credential.as_mut().unwrap().value = bytes::copy_of(b"bad\r\nvalue"),
                    2 => input.credential.as_mut().unwrap().value = Box::new([]),
                    3 => input.prompt.model = Box::new([]),
                    4 => bounds.depth = 0,
                    5 => bounds.http.headers = 0,
                    _ => unreachable!(),
                }
                let expected = measure(&input.prompt, input.credential.as_ref(), &input.endpoint, &bounds).err();
                assert!(expected.is_some(), "{provider:?}/{fault} refuses");
                assert_eq!(measure_request(input, &bounds, enabled).err(), expected, "{provider:?}/{fault}/{enabled}");
            }
        }
    }
}

#[test]
fn request_goldens_follow_the_declared_calls_per_response() {
    for calls in [1, 2] {
        let declared = crate::Declared {
            window: 4096,
            output: 4096,
            tool_payload: 256,
            tools: 2,
            history_items: 8,
            calls_per_response: calls,
            reasoning_item: 256,
            conversations: 1,
        };
        let derived = crate::Limits::derive(&declared).unwrap();
        for provider in [Provider::OpenAi, Provider::Anthropic] {
            let bounds = derived.dialect(provider);
            let prompt = call().prompt;
            let expected: &[u8] = match provider {
                Provider::OpenAi => {
                    if calls == 1 {
                        br#"{"model":"test-model","instructions":"","stream":true,"store":false,"include":["reasoning.encrypted_content"],"tools":[],"tool_choice":"auto","parallel_tool_calls":false,"input":[{"type":"message","role":"user","content":[{"type":"input_text","text":"hi"}]}],"text":{"verbosity":"low"}}"#
                    } else {
                        br#"{"model":"test-model","instructions":"","stream":true,"store":false,"include":["reasoning.encrypted_content"],"tools":[],"tool_choice":"auto","parallel_tool_calls":true,"input":[{"type":"message","role":"user","content":[{"type":"input_text","text":"hi"}]}],"text":{"verbosity":"low"}}"#
                    }
                }
                Provider::Anthropic => {
                    if calls == 1 {
                        br#"{"model":"test-model","max_tokens":4096,"stream":true,"tool_choice":{"type":"auto","disable_parallel_tool_use":true},"messages":[{"role":"user","content":[{"type":"text","text":"hi","cache_control":{"type":"ephemeral"}}]}]}"#
                    } else {
                        br#"{"model":"test-model","max_tokens":4096,"stream":true,"messages":[{"role":"user","content":[{"type":"text","text":"hi","cache_control":{"type":"ephemeral"}}]}]}"#
                    }
                }
            };
            let encoded = match provider {
                Provider::OpenAi => translate::encode_request(provider, &prompt, &bounds.native()).unwrap(),
                Provider::Anthropic => {
                    anthropic::encode_request(&prompt, bounds.declared_output_tokens, &bounds.native()).unwrap()
                }
            };
            assert_eq!(encoded.as_ref(), expected, "{provider:?}, {calls} calls");
            if provider == Provider::OpenAi {
                let native = translate::request(&prompt, provider, &bounds.native()).unwrap();
                assert_eq!(openai::encode_request(&native, &bounds.native()).unwrap().as_ref(), expected);
            }
        }
    }
}

#[test]
fn valid_accepts_test_limits() {
    assert!(valid(&limits()));
}

fn refuses_limits(bounds: Limits) {
    assert!(!valid(&bounds));
    assert!(Client::prepare(call(), &bounds).is_err());
}

#[test]
fn invalid_client_limits_refuse_validation_and_preparation() {
    skein_rows::check(
        [
            ("valid_refuses_zero_error_bytes", Limits { error_bytes: 0, ..limits() }),
            (
                "valid_refuses_too_few_http_headers",
                Limits { http: http::Limits { headers: 5, ..limits().http }, ..limits() },
            ),
            ("valid_refuses_zero_output_items", Limits { output_items: 0, ..limits() }),
            ("valid_refuses_zero_depth", Limits { depth: 0, ..limits() }),
            ("valid_refuses_zero_tokens", Limits { tokens: 0, ..limits() }),
            (
                "valid_refuses_an_http_head_below_blank_line",
                Limits { http: http::Limits { head: 1, ..limits().http }, ..limits() },
            ),
            ("valid_refuses_a_zero_http_read", Limits { http: http::Limits { read: 0, ..limits().http }, ..limits() }),
            ("valid_refuses_a_zero_http_send", Limits { http: http::Limits { send: 0, ..limits().http }, ..limits() }),
            ("valid_refuses_a_zero_sse_chunk", Limits { sse: sse::Limits { chunk: 0, ..limits().sse }, ..limits() }),
            (
                "valid_refuses_sse_demand_past_http_read",
                Limits { http: http::Limits { read: 1, ..limits().http }, ..limits() },
            ),
            (
                "valid_refuses_json_demand_past_sse_chunk",
                Limits { sse: sse::Limits { chunk: 1, ..limits().sse }, ..limits() },
            ),
            ("valid_refuses_a_wire_length_past_tokenizer", Limits { skip: u32::MAX, ..limits() }),
            ("valid_refuses_an_error_length_past_tokenizer", Limits { error_bytes: u32::MAX, ..limits() }),
            ("valid_refuses_tagged_token_capacity_past_u32", Limits { tokens: u32::MAX, ..limits() }),
            ("valid_refuses_tagged_text_capacity_past_u32", Limits { retained: u32::MAX, ..limits() }),
        ],
        refuses_limits,
    );
}

#[test]
fn valid_ignores_heap_opened_items() {
    let bounds = Limits { output_items: u32::MAX, input: u32::MAX, retained: 1, ..limits() };
    assert!(valid(&bounds));
}

#[test]
fn model_schema_and_identifier_refusals_name_their_rules() {
    for provider in [Provider::OpenAi, Provider::Anthropic] {
        let mut input = call();
        input.endpoint = match provider {
            Provider::OpenAi => Endpoint::openai(),
            Provider::Anthropic => Endpoint::anthropic(),
        };
        input.credential = None;
        let control = Call {
            owner: input.owner,
            prompt: input.prompt.clone(),
            endpoint: input.endpoint.clone(),
            credential: None,
        };
        let _control = Client::prepare(control, &limits()).expect("valid request for either dialect");
        input.prompt.model = Box::new([]);
        assert_eq!(Client::prepare(input, &limits()).err(), Some(Error::Invalid { cause: Invalid::Model }));

        for (name, schema, cause) in
            [(b"read".as_slice(), b"[]".as_slice(), Invalid::ToolSchema), (b"", b"{}", Invalid::Identifier)]
        {
            let mut input = call();
            input.endpoint = match provider {
                Provider::OpenAi => Endpoint::openai(),
                Provider::Anthropic => Endpoint::anthropic(),
            };
            input.credential = None;
            input.prompt.tools = Box::new([crate::Tool {
                name: bytes::copy_of(name),
                description: Box::new([]),
                schema: crate::Json::from_bytes(schema, &limits().native().document()).expect("schema JSON"),
            }]);
            assert_eq!(Client::prepare(input, &limits()).err(), Some(Error::Invalid { cause }));
        }
    }
}

#[test]
fn inconsistent_limits_name_the_startup_rule() {
    let mut bounds = limits();
    bounds.sse.chunk = 0;
    assert!(!valid(&bounds));
    assert_eq!(Client::prepare(call(), &bounds).err(), Some(Error::Invalid { cause: Invalid::Limits }));
}

#[test]
fn anthropic_refuses_a_bearer_at_admission() {
    let mut input = call();
    input.endpoint = Endpoint::anthropic();
    input.credential = Some(Credential::bearer(bytes::copy_of(b"secret")));
    assert_eq!(Client::prepare(input, &limits()).err(), Some(Error::Invalid { cause: Invalid::Credential }));
}

#[test]
fn anthropic_sends_a_key_or_no_credential_with_its_version() {
    for credential in [Some(Credential::key(bytes::copy_of(b"secret"))), None] {
        let present = credential.is_some();
        let mut input = call();
        input.endpoint = Endpoint::anthropic();
        input.credential = credential;
        let world = World::started_with(input);
        let (head, _) = split(&world.sent);
        let lower = head.to_ascii_lowercase();
        assert_eq!(lower.contains("\r\nx-api-key: secret\r\n"), present);
        assert!(lower.contains("\r\nanthropic-version: 2023-06-01\r\n"));
        assert!(!lower.contains("authorization:"));
        assert!(!lower.contains("anthropic-beta:"));
        assert_eq!(usize::try_from(world.client.measured().head).unwrap(), head.len());
        if present {
            let maximum = request_head(&Endpoint::anthropic(), &CredentialLimits { value: 6 }, &limits())
                .expect("key head bound");
            let digits = |length: usize| length.to_string().len();
            assert_eq!(
                usize::try_from(maximum).unwrap(),
                head.len() - digits(content_length(head)) + digits(usize::try_from(limits().request).unwrap())
            );
        }
    }
}

#[test]
fn a_prepared_call_keeps_its_rendered_body_only_when_asked() {
    for (provider, encoding) in [
        (Provider::OpenAi, Encoding::Identity),
        (Provider::Anthropic, Encoding::Identity),
        (Provider::OpenAi, Encoding::Gzip),
    ] {
        for keep in [false, true] {
            let mut input = call();
            input.endpoint = match provider {
                Provider::OpenAi => Endpoint::openai(),
                Provider::Anthropic => Endpoint::anthropic(),
            };
            input.endpoint.encoding = encoding;
            if provider == Provider::Anthropic {
                input.credential = Some(Credential::key(bytes::copy_of(b"secret")));
            }
            let mut request = measure_request(input, &limits(), false).unwrap();
            if keep {
                request.keep_body();
            }
            let mut client = Client::prepare_measured(request).unwrap();
            let kept = client.take_kept_body();
            assert!(client.take_kept_body().is_none());
            let world = World::started_client(client, limits());
            let (_, body) = split(&world.sent);
            if keep {
                let kept = kept.unwrap();
                assert!(!kept.windows(b"secret".len()).any(|part| part == b"secret"));
                match encoding {
                    Encoding::Identity => assert_eq!(kept.as_ref(), body),
                    Encoding::Gzip => {
                        let mut inflated = List::with_capacity(limits().request);
                        skein_fake_llm_protocol::provider::inflate(body, &mut inflated).unwrap();
                        assert_eq!(kept.as_ref(), inflated.as_slice());
                    }
                }
            } else {
                assert!(kept.is_none());
            }
        }
    }
}

#[test]
fn responses_speed_uses_the_same_measured_bytes_in_both_writers() {
    let bounds = limits();
    let native = bounds.native();
    let provider = Provider::OpenAi;
    assert_eq!(provider.standard_speed(), b"default");
    for (speed, member) in [
        (None, ""),
        (Some(b"ultrafast".as_slice()), r#""service_tier":"ultrafast""#),
        (Some(provider.standard_speed()), r#""service_tier":"default""#),
    ] {
        let mut input = provider_call(provider);
        input.prompt.speed = speed.map(bytes::copy_of);
        let owned = translate::request(&input.prompt, provider, &native).unwrap();
        let checked = measure_request(input, &bounds, false).unwrap();
        let prepared = Client::prepare_measured(checked).unwrap();
        let Upload::Sending { body, .. } = &prepared.upload else { panic!("prepared body") };
        let text = core::str::from_utf8(body).unwrap();
        if member.is_empty() {
            assert!(!text.contains("service_tier"), "{text}");
        } else {
            assert!(text.contains(member), "{text}");
        }
        assert_eq!(usize::try_from(prepared.measured().body).unwrap(), body.len());
        assert_eq!(&openai::encode_request(&owned, &native).unwrap(), body);
        assert_eq!(openai::measure_request(&owned, &native).unwrap(), prepared.measured().body);
        let json = crate::Json::from_bytes(body, &native.request_document()).unwrap();
        assert_eq!(openai::decode_request(&json, &native).unwrap().service_tier.as_deref(), speed);
    }
}

#[test]
fn speed_admission_has_a_typed_refusal_and_an_inclusive_name_bound() {
    let maximum = b"abcdefghijklmnopqrstuvwxyz12-_34";
    let past_maximum = b"abcdefghijklmnopqrstuvwxyz12-_345";
    assert_eq!(maximum.len(), 32);
    assert_eq!(past_maximum.len(), 33);
    for provider in [Provider::OpenAi, Provider::Anthropic] {
        for name in [b"".as_slice(), past_maximum, b"tier:fast", b"Fast"] {
            let mut input = provider_call(provider);
            input.prompt.speed = Some(bytes::copy_of(name));
            assert_eq!(measure_request(input, &limits(), false).err(), Some(Error::Invalid { cause: Invalid::Speed }));
        }
        let mut input = provider_call(provider);
        input.prompt.speed = Some(bytes::copy_of(maximum));
        assert!(Client::prepare(input, &limits()).is_ok(), "{provider:?}");
    }
}
