//! Selective JSON collection (data/json.md, section 5.1): a tokenizer and one
//! bounded walk keep only a filter's named paths. The machine owns reusable
//! compact buffers and counts skipped wire bytes; it knows no transport or
//! application meaning. `Collect` reads one stream through its end; `Close`
//! withdraws its read and ends it. `restart` reuses the buffers on a new stream.
//!
//! | State | Collect | stream input | Close |
//! |---|---|---|---|
//! | Idle | Reading | retain end/fault below | Closed |
//! | Reading | owner bug | read, or Collected/Failed -> Over | Closed |
//! | Over | owner bug; restart first | absorb end/fault | Closed |
//! | Closed | owner bug | absorb withdrawn delivery | owner bug |

use alloc::boxed::Box;

use crate::document::{self, Builder};
use crate::tokenizer::{self as json, Tokenizer};
use crate::{Document, Kind, Token};
use skein_lib::stream::{Down, Up};
use skein_lib::{Env, List, Queue, Stack, len_u64};

mod supplement;
mod tagged;
use tagged::{Pending, TagPlan};

/// A static path selection supplied by the collector's owner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Filter {
    pub root: Keep,
}

/// A named runtime cap's index, supplied by the filter's owner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Cap(u8);

impl Cap {
    /// Names an entry in the cap table used to construct the collector.
    #[must_use]
    pub const fn new(index: u8) -> Cap {
        Cap(index)
    }

    /// The owner's cap-table index, for translating a named failure.
    #[must_use]
    pub const fn index(self) -> u8 {
        self.0
    }
}

/// How the owner asks to retain a value; unknown children are scanned.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Keep {
    /// Keep the complete bounded value for the decoder.
    Value,
    /// Keep a string only through this decoded byte count, or its length alone.
    Text(Cap),
    /// Keep a container and only the named children for the decoder.
    Into(&'static [Node]),
    /// Keep an object through the variant selected by its string tag.
    Tagged(&'static Tagged),
    /// Keep a projection, or only its discriminant for selected event kinds.
    Dispatch(&'static Dispatch),
    /// Keep an empty array in the projection and observe typed text in a separate, lossy lane.
    Supplement(&'static Supplement),
}

/// A tagged object selection supplied by the filter's owner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Tagged {
    /// The field whose string value selects a variant.
    pub tag: &'static [u8],
    pub known: &'static [Variant],
    /// Decoded text bytes in an unknown or untagged object kept whole.
    pub unknown: Cap,
}

/// The ordinary fields are projected when the tag is absent or not in
/// `ignore`. An ignored event retains just its tag, even when it comes last.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Dispatch {
    pub tag: &'static [u8],
    pub tag_cap: Cap,
    pub children: &'static [Node],
    pub ignore: &'static [&'static [u8]],
}

impl Dispatch {
    /// Maximum text needed to recognize one of the ignored discriminants.
    #[must_use]
    pub fn ignored_tag_bytes(&self) -> u32 {
        let mut bytes = 0;
        for value in self.ignore {
            bytes = bytes.max(u32::try_from(value.len()).expect("static discriminant length"));
        }
        bytes
    }
}

/// One best-effort array of objects with typed text. The text of matching
/// entries is joined with newlines; neither it nor its entry records takes
/// room from the mandatory projection. A filter may observe one such path.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Supplement {
    pub tag: &'static [u8],
    pub value: &'static [u8],
    pub text: &'static [u8],
    pub bytes: u32,
}

/// One known tag value and its retained children, supplied by the owner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Variant {
    pub value: &'static [u8],
    pub children: &'static [Node],
}

/// One statically named child and its retention, supplied by the owner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Node {
    pub key: Key,
    pub keep: Keep,
}

/// A child path supplied by the owner, matched against the peer's container.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    /// This decoded object field, for its named value.
    Field(&'static [u8]),
    /// Every array element, for the same child selection.
    Each,
}

/// The tokenizer and retained counts admitted by the collector's owner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Limits {
    pub tokenizer: json::Limits,
    pub tokens: u32,
    pub text: u32,
    pub skip: u64,
}

/// From the owner; each receives exactly one answer unless Close comes first.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Request {
    /// Read the stream's complete document; Collected or Failed answers it.
    Collect,
    /// End the machine in every state; Closed is its terminal.
    Close,
}

/// To the owner: its document's outcome, or the collector's terminal.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Event {
    /// The selected document, answering Collect.
    Collected(Document),
    /// The document failed or passed a count, answering Collect.
    Failed(Error),
    /// Close has ended the collector; nothing follows.
    Closed,
}

/// Why a Collect did not yield a document, reported to its owner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Error {
    /// The underlying JSON or stream failed.
    Tokenizer(json::Error),
    /// The document exceeded its retained record count.
    TooManyTokens,
    /// The document exceeded its decoded retained byte count.
    TooMuchText {
        /// A named cap when one applies, or the global retained text count.
        cap: Option<Cap>,
    },
    /// The skipped values exceeded their delivered byte count.
    SkippedTooLong,
    /// An object repeated a field named by the filter.
    Duplicate,
    /// The peer supplied a non-string discriminant for a tagged object.
    NotTagged,
}

/// A static filter keeps a shared field two ways; returned to its owner at construction.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AmbiguousFilter {
    pub field: &'static [u8],
}

/// What the owner observes while deciding whether its progress deadline runs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Waiting {
    /// No Collect is outstanding; the machine demands nothing below.
    Collect,
    /// The tokenizer is reading the outstanding Collect's stream.
    Bytes,
    /// The document's outcome was emitted; the owner closes or restarts it.
    Close,
    /// Close ended the machine.
    Nothing,
}

/// The counts reached by a document's selected records and skipped values.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Counts {
    pub tokens: u32,
    pub text: u32,
    pub skipped: u64,
}

/// The reusable state of one collector, owned by its connection.
#[derive(Debug)]
pub struct Collector {
    tokenizer: Tokenizer,
    events: Queue<json::Event>,
    // Stages one request within up (data/json.md, 5.1); empty on entry, so capacity 1 cannot reject a push.
    demands: Queue<Down>,
    walk: Stack<Frame>,
    document: Builder,
    state: State,
    position: Position,
    skipped: u64,
    caps: Box<[u32]>,
    filter: Filter,
    tags: List<Pending>,
    limits: Limits,
    settled_tokens: u32,
    settled_text: u32,
    supplement: supplement::Capture,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum State {
    Idle,
    Reading,
    Over,
    Closed,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Position {
    Value(Keep),
    Key,
    Skip,
    End,
    Ignored,
    Tag,
    Supplement,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Frame {
    kind: Kind,
    keep: Keep,
    start: u32,
    tag: Option<u32>,
    stored: bool,
}

impl Collector {
    /// Makes one collector under stable limits, initially waiting for Collect.
    /// Named fields must fit the tokenizer's retained string cap.
    pub fn new(filter: Filter, limits: &Limits, caps: &[u32]) -> Result<Collector, AmbiguousFilter> {
        assert!(caps.len() <= 256, "cap indexes fit u8");
        let tags = tagged::build(filter, limits, caps)?;
        let plan = tagged::describe(filter)?;
        let capacity =
            tagged::projection_limits(limits, &plan.tags).expect("the filter's projection capacities fit u32");
        Ok(Collector {
            tokenizer: Tokenizer::new(&limits.tokenizer),
            events: Queue::uncapped(),
            demands: Queue::with_capacity(1),
            walk: Stack::with_capacity(limits.tokenizer.depth),
            document: Builder::new(capacity),
            state: State::Idle,
            position: Position::Value(filter.root),
            skipped: 0,
            caps: Box::from(caps),
            filter,
            tags,
            limits: *limits,
            settled_tokens: 0,
            settled_text: 0,
            supplement: supplement::Capture::new(plan.supplement, limits),
        })
    }

    /// Its wait is a function of the machine's state, for the owner's deadline.
    #[must_use]
    pub fn waiting(&self) -> Waiting {
        match self.state {
            State::Idle => Waiting::Collect,
            State::Reading => Waiting::Bytes,
            State::Over => Waiting::Close,
            State::Closed => Waiting::Nothing,
        }
    }

    /// Running counts, including those reached before a failure.
    #[must_use]
    pub fn counts(&self) -> Counts {
        let progress = match self.state {
            State::Reading => match self.position {
                Position::Skip => self.tokenizer.skip_progress(),
                Position::Value(_)
                | Position::Key
                | Position::End
                | Position::Ignored
                | Position::Tag
                | Position::Supplement => 0,
            },
            State::Idle | State::Over | State::Closed => 0,
        };
        let skipped = self.skipped.checked_add(progress).expect("the delivered stream is bounded by u32 length");
        Counts { tokens: self.document.len(), text: self.document.text_len(), skipped }
    }

    /// Excludes an optional list if an accepted, decoded entry contains `value`,
    /// before the entry can be clipped. The guard survives `restart`. It spends
    /// at most `room` bytes of the caller's scratch; without room, or if the
    /// check runs out of work, it omits optional text, not the document.
    pub fn exclude_supplement(&mut self, value: &[u8], room: u64) {
        assert!(self.state == State::Idle, "the supplement policy precedes collection");
        self.supplement.exclude(value, room);
    }

    /// Releases the optional guard and discards any outstanding optional text.
    /// False means the guard could not check under its bounds: discard even
    /// earlier supplemental values from this stream's owner.
    pub fn disable_supplement(&mut self) -> bool {
        self.supplement.disable()
    }

    /// Takes the optional text once, after a successful collection. The
    /// caller interprets it only if the selected document names its form.
    pub fn take_supplement(&mut self) -> Box<[u8]> {
        self.supplement.take()
    }

    /// Starts a new stream after the previous outcome, retaining all capacities.
    pub fn restart(&mut self) {
        match self.state {
            State::Over => {}
            State::Idle | State::Reading | State::Closed => unreachable!("restart follows a document outcome"),
        }
        self.tokenizer.reset();
        self.document.clear();
        self.walk.clear();
        self.position = Position::Value(self.filter.root);
        for index in 0..self.tags.len() {
            self.tags.get_mut(index).expect("tag").reset();
        }
        self.settled_tokens = 0;
        self.settled_text = 0;
        self.skipped = 0;
        self.supplement.reset();
        self.state = State::Idle;
    }
}

/// Bounds one collection.
/// The collector's retained buffers, bounded walk and transient ownership.
#[must_use]
pub fn collector_bound(limits: &Limits, caps: &[u32], filter: &Filter) -> Option<u64> {
    if caps.len() > 256 {
        return None;
    }
    let cap_bytes = len_u64(caps.len()).checked_mul(u64::try_from(size_of::<u32>()).ok()?)?;
    let delivery = u64::from(json::largest_demand(&limits.tokenizer));
    let tokenizer = json::tokenizer_bound(&limits.tokenizer)?.checked_sub(delivery)?;
    let walk = Stack::<Frame>::price(limits.tokenizer.depth)?;
    let queue = Queue::<json::Event>::price(1)?;
    let demands = Queue::<Down>::price(1)?;
    let plan = tagged::describe(*filter).ok()?;
    let tags = &plan.tags;
    let retained = document::document_bound(&tagged::projection_limits(limits, tags)?)?;
    let candidates = tagged::candidate_bytes(limits, caps, tags)?;
    let token = u64::from(limits.tokenizer.string.max(limits.tokenizer.number));
    // A token's delivery and owned text coexist while the tokenizer emits it.
    // The output document is copied only after that delivery and token are gone.
    let planning = tagged::planning_bytes(&plan)?;
    let output = document::document_bound(&document::Limits { tokens: limits.tokens, text: limits.text })?;
    let description = List::<TagPlan>::price(plan.tags.capacity())?;
    let transient = delivery.checked_add(token)?.max(output).max(description);
    let receiving = tokenizer
        .checked_add(walk)?
        .checked_add(queue)?
        .checked_add(demands)?
        .checked_add(retained)?
        .checked_add(transient)?
        .checked_add(cap_bytes)?
        .checked_add(candidates)?
        .checked_add(supplement::bound(plan.supplement, limits))?;
    // Static planning happens before the tokenizer and document are allocated.
    // Its stack never coexists with a delivery or emitted document.
    Some(receiving.max(candidates.checked_add(planning)?))
}

/// Receives a stream event.
pub fn up(collector: &mut Collector, env: &Env<Limits>, event: Up, above: &mut Queue<Event>, below: &mut Queue<Down>) {
    let tokenizer_env = tokenizer_env(env);
    json::up(&mut collector.tokenizer, &tokenizer_env, event, &mut collector.events, &mut collector.demands);
    let skip_base = match active_tag(collector) {
        Some(index) if !has_parent(collector, index) => {
            match collector.tags.get(index).expect("tag").selected_skipped() {
                Some(skipped) => collector.skipped.checked_add(skipped),
                None => None,
            }
        }
        Some(_) => None,
        None => Some(collector.skipped),
    };
    if collector.state == State::Reading
        && collector.events.is_empty()
        && collector.position == Position::Skip
        && let Some(skip_base) = skip_base
    {
        let skipped = skip_base.checked_add(collector.tokenizer.skip_progress());
        match skipped {
            Some(count) if count <= env.limits.skip => {}
            Some(_) | None => {
                collector.demands.clear();
                collector.skipped = skipped.unwrap_or(u64::MAX);
                collector.state = State::Over;
                stop_tokenizer(collector, env, &mut Queue::uncapped());
                above.push(Event::Failed(Error::SkippedTooLong));
                return;
            }
        }
    }
    if let Some(demand) = collector.demands.pop() {
        below.push(demand);
    }
    drive(collector, env, above, below);
}

/// Receives the owner's demand.
pub fn down(
    collector: &mut Collector,
    env: &Env<Limits>,
    request: Request,
    above: &mut Queue<Event>,
    below: &mut Queue<Down>,
) {
    match request {
        Request::Collect => {
            match collector.state {
                State::Idle => {}
                State::Reading | State::Over | State::Closed => {
                    unreachable!("one Collect per stream, before its outcome or close")
                }
            }
            collector.state = State::Reading;
            demand(collector, env, below);
            drive(collector, env, above, below);
        }
        Request::Close => {
            match collector.state {
                State::Idle | State::Reading | State::Over => {}
                State::Closed => unreachable!("a Close after Closed"),
            }
            stop_tokenizer(collector, env, below);
            collector.document.clear();
            collector.walk.clear();
            collector.supplement.disable();
            collector.supplement.reset();
            collector.state = State::Closed;
            above.push(Event::Closed);
        }
    }
}

fn tokenizer_env(env: &Env<Limits>) -> Env<json::Limits> {
    env.with(env.limits.tokenizer)
}

fn stop_tokenizer(collector: &mut Collector, env: &Env<Limits>, below: &mut Queue<Down>) {
    match collector.tokenizer.waiting() {
        json::Waiting::Nothing => {}
        json::Waiting::Next | json::Waiting::Bytes | json::Waiting::Close => {
            json::down(
                &mut collector.tokenizer,
                &tokenizer_env(env),
                json::Request::Close,
                &mut collector.events,
                below,
            );
            assert!(collector.events.pop() == Some(json::Event::Closed), "the tokenizer answers Close once");
        }
    }
}

fn drive(collector: &mut Collector, env: &Env<Limits>, above: &mut Queue<Event>, below: &mut Queue<Down>) {
    // One delivery can finish a number, its held delimiter and a held end.
    // Every other continuation states a demand below rather than emitting a token.
    for _ in 0_u32..3 {
        let Some(event) = collector.events.pop() else {
            return;
        };
        match event {
            json::Event::Token(value) => {
                if let Err(error) = token(collector, &value) {
                    failed(collector, env, error, above, below);
                    return;
                }
            }
            json::Event::Long(length) => {
                if let Err(error) = long(collector, length) {
                    failed(collector, env, error, above, below);
                    return;
                }
            }
            json::Event::Skipped(length) => {
                assert!(collector.position == Position::Skip, "a Skip was outstanding");
                match active_tag(collector) {
                    Some(index) => collector.tags.get_mut(index).expect("tag").skip_value(length, env.limits.skip),
                    None => {
                        let Some(skipped) = collector.skipped.checked_add(length) else {
                            failed(collector, env, Error::SkippedTooLong, above, below);
                            return;
                        };
                        collector.skipped = skipped;
                        if skipped > env.limits.skip {
                            failed(collector, env, Error::SkippedTooLong, above, below);
                            return;
                        }
                    }
                }
                collector.position = after_value(collector);
                if let Some(frame) = collector.walk.top()
                    && let Some(index) = frame.tag
                {
                    collector.tags.get_mut(index).expect("tag").skip_finished();
                }
            }
            json::Event::Done => {
                collector.state = State::Over;
                above.push(Event::Collected(collector.document.document()));
                return;
            }
            json::Event::Failed(error) => {
                collector.state = State::Over;
                above.push(Event::Failed(Error::Tokenizer(error)));
                return;
            }
            json::Event::Closed => unreachable!("Close is consumed by stop_tokenizer"),
        }
        demand(collector, env, below);
    }
    assert!(collector.events.is_empty(), "at most a number, its held delimiter and its end");
}

fn failed(
    collector: &mut Collector,
    env: &Env<Limits>,
    error: Error,
    above: &mut Queue<Event>,
    below: &mut Queue<Down>,
) {
    collector.state = State::Over;
    stop_tokenizer(collector, env, below);
    above.push(Event::Failed(error));
}

fn demand(collector: &mut Collector, env: &Env<Limits>, below: &mut Queue<Down>) {
    let request = match collector.position {
        Position::Skip => json::Request::Skip,
        Position::End => json::Request::Next,
        Position::Tag => {
            let index = collector.walk.top().expect("tag frame").tag.expect("tag");
            let pending = collector.tags.get(index).expect("tag");
            let cap = match pending.plan {
                TagPlan::Opaque(_) => env.limits.tokenizer.string,
                TagPlan::Dispatch(dispatch) => cap_value(collector, dispatch.tag_cap).max(dispatch.ignored_tag_bytes()),
            };
            json::Request::Text(cap.max(copy_cap(collector)))
        }
        Position::Ignored => json::Request::Text(copy_cap(collector)),
        Position::Supplement => json::Request::Text(collector.supplement.demand().max(copy_cap(collector))),
        Position::Value(keep) => {
            let cap = match keep {
                Keep::Text(cap) => cap_value(collector, cap),
                Keep::Supplement(_) => 0,
                Keep::Value | Keep::Into(_) | Keep::Tagged(_) | Keep::Dispatch(_) => {
                    let room = match active_tag(collector) {
                        Some(index) => collector.tags.get(index).expect("tag").retention_room(),
                        None => {
                            collector.limits.text.checked_sub(collector.settled_text).expect("admitted settled text")
                        }
                    };
                    env.limits.tokenizer.string.min(room)
                }
            };
            json::Request::Text(cap.max(copy_cap(collector)))
        }
        Position::Key => {
            let frame = collector.walk.top().expect("a key is within an object");
            let cap = match frame.keep {
                Keep::Value | Keep::Text(_) => env.limits.tokenizer.string,
                Keep::Into(nodes) => field_cap(nodes),
                Keep::Tagged(tag) => TagPlan::Opaque(tag).key_bytes(),
                Keep::Dispatch(dispatch) => TagPlan::Dispatch(dispatch).key_bytes(),
                Keep::Supplement(_) => unreachable!("supplements use their own walk"),
            };
            assert!(cap <= env.limits.tokenizer.string, "the tokenizer retains every named field");
            json::Request::Text(cap.max(copy_cap(collector)))
        }
    };
    json::down(&mut collector.tokenizer, &tokenizer_env(env), request, &mut collector.events, below);
}

fn cap_value(collector: &Collector, cap: Cap) -> u32 {
    *collector.caps.get(usize::from(cap.index())).expect("the filter names a supplied cap")
}

fn copy_cap(collector: &Collector) -> u32 {
    let mut cap = 0;
    for tag in &collector.tags {
        if tag.active && tag.copies() {
            cap = cap.max(tag.copy_room());
        }
    }
    cap.min(collector.limits.tokenizer.string)
}

fn field_cap(nodes: &[Node]) -> u32 {
    let mut cap = 0;
    for node in nodes {
        match node.key {
            Key::Field(name) => cap = cap.max(u32::try_from(name.len()).expect("static name fits u32")),
            Key::Each => {}
        }
    }
    cap
}

fn current_keep(collector: &Collector) -> Keep {
    match collector.position {
        Position::Value(keep) => keep,
        Position::Ignored => Keep::Into(&[]),
        Position::Key | Position::Skip | Position::End | Position::Tag | Position::Supplement => {
            unreachable!("a value is selected first")
        }
    }
}

fn active_tag(collector: &Collector) -> Option<u32> {
    let mut active = None;
    let mut depth = 0;
    for (index, tag) in collector.tags.iter().enumerate() {
        if tag.active && tag.depth >= depth {
            active = Some(u32::try_from(index).expect("bounded tags"));
            depth = tag.depth;
        }
    }
    active
}

fn capture(collector: &mut Collector, token: &Token) {
    for index in 0..collector.tags.len() {
        let tag = collector.tags.get_mut(index).expect("tag");
        if tag.active {
            tag.capture(token);
        }
    }
}

fn capture_long(collector: &mut Collector) {
    for index in 0..collector.tags.len() {
        let tag = collector.tags.get_mut(index).expect("tag");
        if tag.active && tag.copies() {
            tag.copy_error = Some(if tag.copy_room() <= collector.limits.tokenizer.string {
                Error::TooMuchText { cap: tag.opaque() }
            } else {
                Error::Tokenizer(json::Error::StringTooLong)
            });
        }
    }
}

fn token(collector: &mut Collector, token: &Token) -> Result<(), Error> {
    if (*token != Token::ArrayEnd || collector.position == Position::Supplement) && begin_supplement(collector) {
        return supplement_token(collector, token);
    }
    begin_value(collector);
    capture(collector, token);
    if prepare_tag(collector, token)? {
        return Ok(());
    }
    match token {
        Token::ObjectStart | Token::ArrayStart => open(collector, token)?,
        Token::ObjectEnd | Token::ArrayEnd => close(collector, token)?,
        Token::Key(field_name) => key(collector, token, field_name)?,
        Token::String(value) => {
            if collector.position != Position::Ignored {
                match current_keep(collector) {
                    Keep::Text(cap)
                        if u32::try_from(value.len()).expect("bounded string") > cap_value(collector, cap) =>
                    {
                        push_long(collector, len_u64(value.len()))?;
                    }
                    Keep::Text(_)
                    | Keep::Value
                    | Keep::Into(_)
                    | Keep::Tagged(_)
                    | Keep::Dispatch(_)
                    | Keep::Supplement(_) => {
                        push(collector, token)?;
                    }
                }
            }
            collector.position = after_value(collector);
            finish_field(collector);
        }
        Token::Number(_) | Token::True | Token::False | Token::Null => {
            if collector.position != Position::Ignored {
                push(collector, token)?;
            }
            collector.position = after_value(collector);
            finish_field(collector);
        }
    }
    Ok(())
}

fn begin_supplement(collector: &mut Collector) -> bool {
    match collector.position {
        Position::Value(Keep::Supplement(spec)) => {
            begin_value(collector);
            collector.supplement.begin(spec);
            collector.position = Position::Supplement;
            true
        }
        Position::Supplement => true,
        Position::Value(Keep::Value | Keep::Text(_) | Keep::Into(_) | Keep::Tagged(_) | Keep::Dispatch(_))
        | Position::Key
        | Position::Skip
        | Position::End
        | Position::Ignored
        | Position::Tag => false,
    }
}

fn supplement_token(collector: &mut Collector, token: &Token) -> Result<(), Error> {
    capture(collector, token);
    if collector.supplement.token(token) {
        finish_supplement(collector)?;
    }
    Ok(())
}

fn finish_supplement(collector: &mut Collector) -> Result<(), Error> {
    push(collector, &Token::ArrayStart)?;
    push(collector, &Token::ArrayEnd)?;
    collector.position = after_value(collector);
    finish_field(collector);
    Ok(())
}

fn prepare_tag(collector: &mut Collector, token: &Token) -> Result<bool, Error> {
    if collector.position == Position::Tag {
        match token {
            Token::String(value) => {
                select(collector, token, value)?;
                return Ok(true);
            }
            Token::ObjectStart
            | Token::ArrayStart
            | Token::ObjectEnd
            | Token::ArrayEnd
            | Token::Key(_)
            | Token::Number(_)
            | Token::True
            | Token::False
            | Token::Null => {
                let index = collector.walk.top().expect("tag frame").tag.expect("tag");
                if !has_parent(collector, index) {
                    return Err(Error::NotTagged);
                }
                collector.tags.get_mut(index).expect("tag").deferred_error = Some(Error::NotTagged);
                collector.position = Position::Ignored;
            }
        }
    }
    match collector.position {
        Position::Value(Keep::Tagged(_) | Keep::Dispatch(_)) => match token {
            Token::ObjectStart | Token::ArrayEnd => {}
            Token::ObjectEnd
            | Token::ArrayStart
            | Token::Key(_)
            | Token::String(_)
            | Token::Number(_)
            | Token::True
            | Token::False
            | Token::Null => {
                match active_tag(collector) {
                    Some(index) => collector.tags.get_mut(index).expect("parent").fail_field(Error::NotTagged),
                    None => return Err(Error::NotTagged),
                }
                collector.position = Position::Ignored;
            }
        },
        Position::Value(Keep::Value | Keep::Text(_) | Keep::Into(_) | Keep::Supplement(_))
        | Position::Key
        | Position::Skip
        | Position::End
        | Position::Ignored
        | Position::Tag
        | Position::Supplement => {}
    }
    Ok(false)
}

fn open(collector: &mut Collector, token: &Token) -> Result<(), Error> {
    let kind = match token {
        Token::ObjectStart => Kind::ObjectStart,
        Token::ArrayStart => Kind::ArrayStart,
        Token::ObjectEnd
        | Token::ArrayEnd
        | Token::Key(_)
        | Token::String(_)
        | Token::Number(_)
        | Token::True
        | Token::False
        | Token::Null => unreachable!("container start"),
    };
    let mut keep = current_keep(collector);
    let mut stored = collector.position != Position::Ignored;
    match keep {
        Keep::Tagged(_) | Keep::Dispatch(_) if kind == Kind::ArrayStart => return Err(Error::NotTagged),
        Keep::Value | Keep::Text(_) => keep = Keep::Value,
        Keep::Into(_) | Keep::Tagged(_) | Keep::Dispatch(_) | Keep::Supplement(_) => {}
    }
    let start = collector.document.len();
    let text_start = collector.document.text_len();
    let plan = match keep {
        Keep::Tagged(filter) => Some(TagPlan::Opaque(filter)),
        Keep::Dispatch(filter) => Some(TagPlan::Dispatch(filter)),
        Keep::Value | Keep::Text(_) | Keep::Into(_) | Keep::Supplement(_) => None,
    };
    let mut tag = None;
    if let Some(plan) = plan {
        let (tokens, text) = match active_tag(collector) {
            Some(parent) => collector.tags.get(parent).expect("parent").remaining(),
            None => (
                collector.limits.tokens.checked_sub(collector.settled_tokens).expect("admitted settled tokens"),
                collector.limits.text.checked_sub(collector.settled_text).expect("admitted settled text"),
            ),
        };
        for index in 0..collector.tags.len() {
            let pending = collector.tags.get_mut(index).expect("tag");
            if pending.plan == plan && !pending.active {
                pending.begin(collector.walk.len(), start, text_start, tokens, text);
                pending.capture(token);
                tag = Some(index);
                break;
            }
        }
        assert!(tag.is_some(), "the static tagged node was allocated");
    }
    if stored {
        stored = push(collector, token)?;
    }
    collector.walk.push(Frame { kind, keep, start, tag, stored }).expect("tokenizer admitted depth");
    collector.position = match kind {
        Kind::ObjectStart => Position::Key,
        Kind::ArrayStart => array_position(keep, stored, has_copy(collector)),
        Kind::ObjectEnd
        | Kind::ArrayEnd
        | Kind::Key
        | Kind::String
        | Kind::Number
        | Kind::True
        | Kind::False
        | Kind::Null
        | Kind::Long => unreachable!("container start"),
    };
    Ok(())
}

fn close(collector: &mut Collector, token: &Token) -> Result<(), Error> {
    let frame = *collector.walk.top().expect("kept container");
    if frame.stored {
        push(collector, token)?;
    }
    collector.walk.pop().expect("kept container");
    if let Some(index) = frame.tag {
        finish_tag(collector, index)?;
    }
    collector.position = after_value(collector);
    finish_field(collector);
    Ok(())
}

fn key(collector: &mut Collector, token: &Token, key: &[u8]) -> Result<(), Error> {
    let frame = *collector.walk.top().expect("key's object");
    let selected = match frame.tag {
        Some(index) => {
            let pending = collector.tags.get_mut(index).expect("allocated tag");
            match pending.key(key, collector.tokenizer.token_wire().1, collector.document.len()) {
                Ok(()) => {}
                Err(error) => {
                    pending.deferred_error = Some(error);
                    collector.position = Position::Ignored;
                    return Ok(());
                }
            }
            if key == pending.plan.tag() {
                push(collector, token)?;
                collector.position = Position::Tag;
                return Ok(());
            }
            pending.keep(key)
        }
        None => match frame.keep {
            Keep::Value | Keep::Text(_) => Some(Keep::Value),
            Keep::Into(nodes) => field(nodes, key),
            Keep::Tagged(_) | Keep::Dispatch(_) => unreachable!("tag has runtime state"),
            Keep::Supplement(_) => unreachable!("supplements use their own walk"),
        },
    };
    collector.position = match selected {
        Some(keep) if frame.stored => {
            match frame.keep {
                Keep::Into(_) => {
                    if duplicate(&collector.document, frame.start, key) {
                        match active_tag(collector) {
                            Some(index) => {
                                collector.tags.get_mut(index).expect("tag").fail_field(Error::Duplicate);
                                collector.position = Position::Ignored;
                                return Ok(());
                            }
                            None => return Err(Error::Duplicate),
                        }
                    }
                }
                Keep::Value | Keep::Text(_) | Keep::Tagged(_) | Keep::Dispatch(_) | Keep::Supplement(_) => {}
            }
            if push(collector, token)? { Position::Value(keep) } else { ignored_position(collector) }
        }
        Some(_) | None => ignored_position(collector),
    };
    Ok(())
}

fn has_parent(collector: &Collector, index: u32) -> bool {
    for other in 0..collector.tags.len() {
        if other != index && collector.tags.get(other).expect("tag").active {
            return true;
        }
    }
    false
}

fn has_copy(collector: &Collector) -> bool {
    for tag in &collector.tags {
        if tag.active && tag.copies() {
            return true;
        }
    }
    false
}

fn ignored_position(collector: &Collector) -> Position {
    if has_copy(collector) { Position::Ignored } else { Position::Skip }
}

fn charge(collector: &mut Collector, tokens: u32, text: u32) -> Result<bool, Error> {
    match active_tag(collector) {
        Some(index) => {
            let tag = collector.tags.get_mut(index).expect("active tag");
            let stored = tag.charge(tokens, text);
            let error = tag.selected_error();
            if !has_parent(collector, index)
                && let Some(error) = error
            {
                return Err(error);
            }
            Ok(stored)
        }
        None => {
            collector.settled_tokens = collector.settled_tokens.checked_add(tokens).ok_or(Error::TooManyTokens)?;
            if collector.settled_tokens > collector.limits.tokens {
                return Err(Error::TooManyTokens);
            }
            collector.settled_text =
                collector.settled_text.checked_add(text).ok_or(Error::TooMuchText { cap: None })?;
            if collector.settled_text > collector.limits.text {
                return Err(Error::TooMuchText { cap: None });
            }
            Ok(true)
        }
    }
}

fn push(collector: &mut Collector, token: &Token) -> Result<bool, Error> {
    let text = match token {
        Token::Key(bytes) | Token::String(bytes) | Token::Number(bytes) => {
            u32::try_from(bytes.len()).expect("bounded token")
        }
        Token::ObjectStart
        | Token::ObjectEnd
        | Token::ArrayStart
        | Token::ArrayEnd
        | Token::True
        | Token::False
        | Token::Null => 0,
    };
    if !charge(collector, 1, text)? {
        return Ok(false);
    }
    if let Err(error) = collector.document.push(token) {
        return Err(document_error(error));
    }
    Ok(true)
}

fn push_long(collector: &mut Collector, length: u64) -> Result<(), Error> {
    if charge(collector, 1, 0)?
        && let Err(error) = collector.document.push_long(length)
    {
        return Err(document_error(error));
    }
    Ok(())
}

fn document_error(error: document::Error) -> Error {
    match error {
        document::Error::TooManyTokens => Error::TooManyTokens,
        document::Error::TooMuchText => Error::TooMuchText { cap: None },
        document::Error::Range => unreachable!("builder checks offsets"),
    }
}

fn long(collector: &mut Collector, length: u64) -> Result<(), Error> {
    if !begin_supplement(collector) {
        begin_value(collector);
    }
    capture_long(collector);
    match collector.position {
        Position::Tag => {
            let index = collector.walk.top().expect("tag frame").tag.expect("tag");
            let plan = collector.tags.get(index).expect("tag").plan;
            let error = match plan {
                TagPlan::Dispatch(dispatch) => Error::TooMuchText { cap: Some(dispatch.tag_cap) },
                TagPlan::Opaque(_) => Error::Tokenizer(json::Error::StringTooLong),
            };
            if !has_parent(collector, index) {
                return Err(error);
            }
            collector.tags.get_mut(index).expect("tag").deferred_error = Some(error);
            collector.position = Position::Key;
            finish_field(collector);
        }
        Position::Key => match collector.walk.top().expect("key frame").keep {
            Keep::Value | Keep::Text(_) => return Err(Error::Tokenizer(json::Error::StringTooLong)),
            Keep::Into(_) | Keep::Tagged(_) | Keep::Dispatch(_) => collector.position = ignored_position(collector),
            Keep::Supplement(_) => unreachable!("supplements use their own walk"),
        },
        Position::Value(Keep::Text(_)) => {
            push_long(collector, length)?;
            collector.position = after_value(collector);
            finish_field(collector);
        }
        Position::Value(Keep::Value | Keep::Into(_) | Keep::Tagged(_) | Keep::Dispatch(_) | Keep::Supplement(_)) => {
            match active_tag(collector) {
                Some(index) => {
                    let tag = collector.tags.get_mut(index).expect("tag");
                    tag.strict_long(length, collector.limits.tokenizer.string);
                    let error = tag.selected_error();
                    if !has_parent(collector, index)
                        && let Some(error) = error
                    {
                        return Err(error);
                    }
                }
                None => {
                    let room = collector.limits.text.checked_sub(collector.settled_text).expect("admitted text");
                    return Err(if collector.limits.tokenizer.string <= room {
                        Error::Tokenizer(json::Error::StringTooLong)
                    } else {
                        Error::TooMuchText { cap: None }
                    });
                }
            }
            collector.position = after_value(collector);
            finish_field(collector);
        }
        Position::Ignored => {
            collector.position = after_value(collector);
            finish_field(collector);
        }
        Position::Supplement => {
            if collector.supplement.long() {
                finish_supplement(collector)?;
            }
        }
        Position::Skip | Position::End => unreachable!("capped demand"),
    }
    Ok(())
}

fn select(collector: &mut Collector, token: &Token, value: &[u8]) -> Result<(), Error> {
    let index = collector.walk.top().expect("tag's object").tag.expect("tagged frame");
    let pending = collector.tags.get_mut(index).expect("allocated tag");
    let plan = pending.plan;
    let selected = pending.select(value);
    match selected {
        Ok(()) => {}
        Err(error) => {
            if !has_parent(collector, index) {
                return Err(error);
            }
            collector.tags.get_mut(index).expect("tag").deferred_error = Some(error);
        }
    }
    match plan {
        TagPlan::Dispatch(dispatch)
            if !dispatch.ignore.contains(&value)
                && len_u64(value.len()) > u64::from(cap_value(collector, dispatch.tag_cap)) =>
        {
            push_long(collector, len_u64(value.len()))?;
        }
        TagPlan::Opaque(_) | TagPlan::Dispatch(_) => {
            push(collector, token)?;
        }
    }
    collector.position = Position::Key;
    finish_field(collector);
    Ok(())
}

fn begin_value(collector: &mut Collector) {
    match collector.position {
        Position::Value(_) | Position::Ignored | Position::Tag => {
            if let Some(frame) = collector.walk.top()
                && let Some(index) = frame.tag
            {
                collector.tags.get_mut(index).expect("tag").begin_value(collector.tokenizer.token_wire().0);
            }
        }
        Position::Key | Position::Skip | Position::End | Position::Supplement => {}
    }
}

fn finish_field(collector: &mut Collector) {
    if let Some(frame) = collector.walk.top()
        && let Some(index) = frame.tag
    {
        collector
            .tags
            .get_mut(index)
            .expect("tag")
            .finish_field(collector.tokenizer.token_wire().1, collector.document.len());
    }
}

fn finish_tag(collector: &mut Collector, index: u32) -> Result<(), Error> {
    let pending = collector.tags.get_mut(index).expect("allocated tag");
    let outcome = pending.finish(&mut collector.document);
    pending.active = false;
    let start = pending.start;
    let text_start = pending.text_start;
    match outcome {
        Err(error) => match active_tag(collector) {
            Some(parent) => {
                collector.tags.get_mut(parent).expect("parent tag").fail_field(error);
                collector.document.truncate(start, text_start);
                Ok(())
            }
            None => Err(error),
        },
        Ok((tokens, text, skipped)) => {
            let stored = match active_tag(collector) {
                Some(parent) => collector.tags.get_mut(parent).expect("parent tag").charge_result(
                    tokens,
                    text,
                    skipped,
                    collector.limits.skip,
                ),
                None => {
                    collector.skipped = collector.skipped.checked_add(skipped).ok_or(Error::SkippedTooLong)?;
                    if collector.skipped > collector.limits.skip {
                        return Err(Error::SkippedTooLong);
                    }
                    charge(collector, tokens, text)?
                }
            };
            if !stored {
                collector.document.truncate(start, text_start);
            }
            Ok(())
        }
    }
}

fn after_value(collector: &Collector) -> Position {
    match collector.walk.top() {
        None => Position::End,
        Some(frame) => match frame.kind {
            Kind::ObjectStart => Position::Key,
            Kind::ArrayStart => array_position(frame.keep, frame.stored, has_copy(collector)),
            Kind::ObjectEnd
            | Kind::ArrayEnd
            | Kind::Key
            | Kind::String
            | Kind::Number
            | Kind::True
            | Kind::False
            | Kind::Null
            | Kind::Long => unreachable!("open container"),
        },
    }
}

fn array_position(keep: Keep, stored: bool, copy: bool) -> Position {
    if !stored {
        return if copy { Position::Ignored } else { Position::Skip };
    }
    match keep {
        Keep::Value | Keep::Text(_) => Position::Value(Keep::Value),
        Keep::Into(nodes) => {
            for node in nodes {
                match node.key {
                    Key::Each => return Position::Value(node.keep),
                    Key::Field(_) => {}
                }
            }
            if copy { Position::Ignored } else { Position::Skip }
        }
        Keep::Tagged(_) | Keep::Dispatch(_) => unreachable!("tagged arrays are refused"),
        Keep::Supplement(_) => unreachable!("supplement arrays use their own walk"),
    }
}

fn field(nodes: &'static [Node], key: &[u8]) -> Option<Keep> {
    for node in nodes {
        match node.key {
            Key::Field(name) if name == key => return Some(node.keep),
            Key::Field(_) | Key::Each => {}
        }
    }
    None
}

fn duplicate(builder: &Builder, start: u32, key: &[u8]) -> bool {
    let mut depth = 0_u32;
    for index in start..builder.len() {
        let record = builder.token(index).expect("retained record");
        match record.kind {
            Kind::ObjectStart | Kind::ArrayStart => depth = depth.checked_add(1).expect("tokenizer depth"),
            Kind::ObjectEnd | Kind::ArrayEnd => depth = depth.checked_sub(1).expect("open object"),
            Kind::Key => {
                if depth == 1 && builder.text(record) == key {
                    return true;
                }
            }
            Kind::String | Kind::Number | Kind::True | Kind::False | Kind::Null | Kind::Long => {}
        }
    }
    false
}
