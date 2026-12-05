//! The fake's script: what it answers, from the query and its random state.
//!
//! - With the configured chances, the call fails as overloaded, rate-limited,
//!   unavailable, too long for the context window, or unauthorised.
//! - The query must end with a user message, and every user message's tool
//!   outputs must answer exactly the tool calls of the assistant message
//!   before it. Real providers reject anything else, and so does the fake: the
//!   call fails as invalid.
//! - With the configured chances, the answer is refused, or says it calls
//!   tools and calls none.
//! - A system cue, then the latest request's cue, then fallback turns choose
//!   the script. System turns count every assistant message; request and
//!   fallback turns count those after the last user message holding text.
//!   A stretch spans several counts and draws over named offered tools.
//!   Opted-in rules select a fixed turn from fresh text and tool output.
//!   Past its last turn, a script answers "done", or fails under strict (2.5).
//! - While the conversation has had fewer rounds of tool calls than
//!   configured since the client last wrote, and the query offers tools, the
//!   answer calls some of them, picked at random, with arguments from a small
//!   menu; with the configured chance, a call is malformed instead.
//! - Otherwise the answer is the text "done".
//! - An answer longer than the query's `max_tokens` is cut short there, in
//!   its first tool call if it makes any.
//! - The prompt takes a token for every four bytes of text. All of it but the
//!   last message is read from the cache, written by the call before; the
//!   last message is read afresh, and cached for the next call.
//!
//! Contract: docs/design/testing/fakes/llm.md, sections 2–5; programming-model.md, sections 4.4 and 6.3.

use alloc::boxed::Box;

#[cfg(test)]
use skein_lib::Rng;
use skein_lib::bytes::{self, copy_of};
use skein_lib::{Duration, List, Time, usize_of};

use crate::api::{
    Answer, Error, Failure, Finish, Key, Line, Message, Pace, Part, Query, Role, Rule, Rules, Script, Turn, Usage,
};
use crate::domain::{Config, Played};
use crate::draws::{Draws, SlotCapture};
use crate::{limits, pieces, stretches};

mod random;

/// Calls reaching one cut, shared across credentials.
#[derive(Debug)]
pub(crate) struct Cuts {
    place: pieces::Place,
    line: usize,
    calls: u32,
}

pub(crate) fn cut_count(scripts: &[Script]) -> Option<u32> {
    let mut count = 0_u32;
    for script in scripts {
        for turn in &script.turns {
            for line in &turn.lines {
                match line {
                    Line::Cut { .. } => count = count.checked_add(1)?,
                    Line::Drawn { .. }
                    | Line::Take { .. }
                    | Line::Fail { .. }
                    | Line::Pieces { .. }
                    | Line::Text { .. }
                    | Line::Opaque { .. }
                    | Line::Served { .. }
                    | Line::Call { .. } => {}
                }
            }
        }
    }
    Some(count)
}

fn cutting(cuts: &mut List<Cuts>, place: pieces::Place, line: usize, times: u32) -> bool {
    for cut in cuts.iter_mut() {
        if cut.place == place && cut.line == line {
            if cut.calls == times {
                return false;
            }
            cut.calls = cut.calls.checked_add(1).expect("below times");
            return true;
        }
    }
    cuts.push(Cuts { place, line, calls: 1 }).expect("reserved cut state");
    true
}

pub(crate) type Response = Result<(Answer, Option<pieces::Place>), (Failure, Option<pieces::Place>)>;

/// The first failure for one reset-bearing line and credential, or all calls.
#[derive(Debug)]
pub(crate) struct Reset {
    place: pieces::Place,
    line: usize,
    credential: Option<u32>,
    first: Time,
}

pub(crate) fn reset_count(scripts: &[Script]) -> Option<u32> {
    let mut count = 0_u32;
    for script in scripts {
        for turn in &script.turns {
            for line in &turn.lines {
                if let Line::Fail { error: Error::Exhausted { retry_after: Some(_) }, credentials, .. } = line {
                    count = count.checked_add(u32::try_from(credentials.len().max(1)).ok()?)?;
                }
            }
        }
    }
    Some(count)
}

fn before_reset(
    resets: &mut List<Reset>,
    place: pieces::Place,
    line: usize,
    credential: Option<u32>,
    now: Time,
    delay: Duration,
) -> bool {
    for reset in resets.as_slice() {
        if reset.place == place && reset.line == line && reset.credential == credential {
            return now.saturating_since(reset.first) < delay;
        }
    }
    resets.push(Reset { place, line, credential, first: now }).expect("room for every admitted reset");
    true
}

#[cfg(test)]
#[cfg_attr(
    target_pointer_width = "64",
    expect(clippy::result_large_err, reason = "the response retains owned failure evidence and its stream position")
)]
pub(crate) fn respond(
    rng: &mut Rng,
    minted: &mut u64,
    config: &Config,
    played: &mut Played,
    menu: &crate::api::Menu,
    query: &Query,
    now: Time,
) -> Response {
    by_input(rng, minted, config, played, &Rules { cued: Box::new([]), asked: Box::new([]) }, menu, query, now)
}

#[cfg(test)]
#[cfg_attr(
    target_pointer_width = "64",
    expect(clippy::result_large_err, reason = "the response fixture returns the domain's owned failure evidence")
)]
#[expect(clippy::too_many_arguments, reason = "step response fixture passes the inputs independently")]
pub(crate) fn by_input(
    rng: &mut Rng,
    minted: &mut u64,
    config: &Config,
    played: &mut Played,
    rules: &Rules,
    menu: &crate::api::Menu,
    query: &Query,
    now: Time,
) -> Response {
    let mut draws = Draws::new(config, crate::api::Seeds::One(rng.state()), menu, crate::api::Capture::none());
    let (result, _) = with_draws(&mut draws, minted, config, played, rules, menu, query, now);
    *rng = Rng::new(draws.faults().state());
    result
}

#[expect(clippy::too_many_arguments, reason = "response inputs include independent script rules and injected time")]
pub(crate) fn with_draws(
    draws: &mut Draws,
    minted: &mut u64,
    config: &Config,
    played: &mut Played,
    rules: &Rules,
    menu: &crate::api::Menu,
    query: &Query,
    now: Time,
) -> (Response, Option<Pace>) {
    if let Some(error) = played.accounts.check(query, now) {
        return (Err((error.into(), None)), None);
    }
    let (result, first_range) = match before_script(draws, config, query) {
        Some(result) => (result, None),
        None => {
            let choice = played.choose_by_input(query, rules);
            let pace = match choice {
                Some((script, _)) => played.scripts.get(script).expect("selected among the scripts").pace,
                None => None,
            };
            (selected(draws, minted, config, played, choice, menu, query, now), pace)
        }
    };
    let rng = draws.faults();
    if config.cut == 0 || !rng.chance(config.cut) {
        return (result, first_range);
    }
    let result = match result {
        Ok((answer, place)) => {
            let end = rng.below(skein_lib::len_u64(answer.parts.len()).saturating_add(1));
            let mut parts = List::from_boxed(answer.parts);
            parts.truncate(u32::try_from(end).expect("bounded parts"));
            let failure = cut_failure(parts);
            let place = if failure.parts.is_empty() { None } else { place };
            Err((failure, place))
        }
        Err(failure) => Err(failure),
    };
    (result, first_range)
}

fn before_script(draws: &mut Draws, config: &Config, query: &Query) -> Option<Response> {
    let roll = draws.faults().below(1000);
    let failures = [
        (config.overloaded, Error::Overloaded),
        (config.rate_limited, Error::RateLimited { retry_after: config.retry_after }),
        (config.unavailable, Error::Unavailable),
        (config.too_long, Error::ContextTooLong),
        (config.unauthorized, Error::Unauthorized),
    ];
    let mut below: u64 = 0;
    for (chance, error) in failures {
        below = below.saturating_add(u64::from(chance));
        if roll < below {
            return Some(Err((error.into(), None)));
        }
    }
    if !valid(&query.messages) || !valid_choice(query) {
        return Some(Err((Error::InvalidRequest.into(), None)));
    }
    let roll = draws.faults().below(1000);
    let refused = u64::from(config.refused);
    if roll < refused {
        return Some(Ok((
            answer(query, Box::new([Part::Text { text: copy_of(b"no") }]), Finish::ContentFilter, 1, cut_text()),
            None,
        )));
    }
    if roll < refused.saturating_add(u64::from(config.no_calls)) {
        let parts = Box::new([Part::Text { text: copy_of(b"let me call a tool") }]);
        return Some(Ok((answer(query, parts, Finish::ToolCalls, 4, cut_text()), None)));
    }
    None
}

#[cfg_attr(
    target_pointer_width = "64",
    expect(clippy::result_large_err, reason = "the response retains owned failure evidence and its stream position")
)]
#[expect(
    clippy::too_many_arguments,
    reason = "a selected reply still uses independent answer inputs and injected time"
)]
fn selected(
    draws: &mut Draws,
    minted: &mut u64,
    config: &Config,
    played: &mut Played,
    choice: Option<(usize, usize)>,
    menu: &crate::api::Menu,
    query: &Query,
    now: Time,
) -> Response {
    let mut missing_script = None;
    let mut stretch = None;
    if let Some((script, turn_index)) = choice {
        let turns = &played.scripts.get(script).expect("found among the scripts").turns;
        if let Some(turn) = turns.get(turn_index) {
            if let Some((_, tools)) = stretches::drawn(turn) {
                if menu.arguments.is_empty() || !query_offers(query, tools) {
                    return Err((undrawable(played, script, query), None));
                }
                stretch = Some((script, tools));
            } else {
                return regular_turn(
                    minted,
                    played,
                    query,
                    config.answer_bytes,
                    pieces::Place { script, turn: turn_index },
                    now,
                );
            }
        } else {
            missing_script = Some(script);
        }
    }
    let key = draws.key(query);
    if let Some(replay) = draws.replay(key) {
        let turn = &replay.answer;
        if !limits::fits(limits::scripted_answer(turn), config.answer_bytes) {
            return Err((Error::ContextTooLong.into(), None));
        }
        let parts = match replay_parts(minted, turn) {
            Ok(parts) => parts,
            Err(error) => return Err((error.into(), None)),
        };
        let finish = turn.finish;
        let tokens = turn.tokens;
        let mut slots = draws.slot_capture();
        slots.replay(&replay.slots, &parts);
        return Ok((drawn_answer(draws, key, query, parts, finish, tokens, slots), None));
    }
    let tools = match stretch {
        Some((_, tools)) => tools,
        None => {
            if config.strict {
                return Err((no_script(played, missing_script, query), None));
            }
            if missing_script.is_some() {
                let parts = Box::new([Part::Text { text: copy_of(b"done") }]);
                return Ok((answer(query, parts, Finish::Stop, 1, cut_text()), None));
            }
            &[]
        }
    };
    match random(draws, key, minted, config, menu, query, tools) {
        Ok(Some(answer)) => Ok((answer, None)),
        Ok(None) => {
            let Some((script, _)) = stretch else { unreachable!("an unrestricted draw can answer with text") };
            Err((undrawable(played, script, query), None))
        }
        Err(error) => Err((error.into(), None)),
    }
}

#[cfg_attr(
    target_pointer_width = "64",
    expect(clippy::result_large_err, reason = "the response retains owned failure evidence and its stream position")
)]
fn regular_turn(
    minted: &mut u64,
    played: &mut Played,
    query: &Query,
    answer_bytes: u32,
    position: pieces::Place,
    now: Time,
) -> Response {
    let script = played.scripts.get(position.script).expect("found among the scripts");
    let turn = script.turns.get(position.turn).expect("found among the turns");
    if let Err(failure) = crate::take::check(turn, query, answer_bytes) {
        return Err((failure, None));
    }
    let place = match turn.lines.first() {
        Some(Line::Pieces { .. }) if turn.tokens <= u64::from(query.max_tokens) => Some(position),
        Some(
            Line::Drawn { .. }
            | Line::Cut { .. }
            | Line::Take { .. }
            | Line::Fail { .. }
            | Line::Pieces { .. }
            | Line::Text { .. }
            | Line::Opaque { .. }
            | Line::Served { .. }
            | Line::Call { .. },
        )
        | None => None,
    };
    match scripted(minted, query, turn, &mut played.resets, &mut played.cuts, position, now) {
        Ok(answer) => Ok((answer, place)),
        Err(failure) => Err((failure, place)),
    }
}

fn random(
    draws: &mut Draws,
    key: Key,
    minted: &mut u64,
    config: &Config,
    menu: &crate::api::Menu,
    query: &Query,
    tools: &[Box<[u8]>],
) -> Result<Option<Answer>, Error> {
    let bound = draws.menu_bound;
    let mut slots = draws.slot_capture();
    let mut named = draws.agent(key);
    let rng = match &mut named {
        Some(rng) => rng,
        None => draws.faults(),
    };
    let outside = rng.chance(config.outside_choice) && tool_count(query, tools, true) != 0;
    if !tools.is_empty() || tool_rounds(&query.messages) < config.tool_rounds {
        let eligible = tool_count(query, tools, outside);
        if eligible != 0 && !menu.arguments.is_empty() {
            let count =
                u32::try_from(rng.between(1, config.calls_per_answer.max(1).into())).expect("drawn below a u32");
            let bytes = match bound {
                Some(bound) => bound.answer(query, count, tools),
                None => None,
            };
            if !limits::fits(bytes, config.answer_bytes) {
                return Err(Error::ContextTooLong);
            }
            let batch =
                random::Batch { count, outside, eligible, malformed: config.malformed, bytes: config.answer_bytes };
            let calls = random::batch(rng, minted, menu, query, tools, batch, &mut slots)?;
            let tokens = u64::from(calls.len()).saturating_mul(8);
            return Ok(Some(drawn_answer(draws, key, query, calls.into_boxed(), Finish::ToolCalls, tokens, slots)));
        }
    }
    if !tools.is_empty() {
        return Ok(None);
    }
    let tokens = rng.between(1, config.answer_tokens.max(1).into());
    let parts = Box::new([Part::Text { text: copy_of(b"done") }]);
    Ok(Some(drawn_answer(draws, key, query, parts, Finish::Stop, tokens, slots)))
}

/// Replay uses literal lines, not script interpolation, and mints new ids.
fn replay_parts(minted: &mut u64, turn: &Turn) -> Result<Box<[Part]>, Error> {
    let mut parts = List::with_capacity(u32::try_from(turn.lines.len()).expect("admitted replay lines"));
    for line in &turn.lines {
        let part = match line {
            Line::Call { name, arguments } => {
                *minted = minted.checked_add(1).ok_or(Error::InvalidRequest)?;
                Part::ToolCall { id: call_id(*minted), name: name.clone(), arguments: arguments.clone() }
            }
            Line::Text { text } => Part::Text { text: text.clone() },
            Line::Drawn { .. }
            | Line::Take { .. }
            | Line::Cut { .. }
            | Line::Fail { .. }
            | Line::Pieces { .. }
            | Line::Opaque { .. }
            | Line::Served { .. } => {
                unreachable!("replay admission checks the line shapes")
            }
        };
        parts.push(part).expect("room for every line");
    }
    Ok(parts.into_boxed())
}

fn drawn_answer(
    draws: &mut Draws,
    key: Key,
    query: &Query,
    parts: Box<[Part]>,
    finish: Finish,
    tokens: u64,
    slots: SlotCapture,
) -> Answer {
    draws.answered(key, &parts, finish, tokens, slots);
    // The query's token cap cuts a batch partway into its first call.
    let cut = match parts.first() {
        Some(Part::ToolCall { id, name, arguments }) => {
            Box::new([Part::ToolCall { id: id.clone(), name: name.clone(), arguments: cut_arguments(arguments) }])
        }
        Some(Part::Text { .. } | Part::Opaque { .. } | Part::ToolOutput { .. }) | None => cut_text(),
    };
    answer(query, parts, finish, tokens, cut)
}

/// Strict's provider text and evidence (testing/fakes/llm.md, 2.5).
fn no_script(played: &Played, selected: Option<usize>, query: &Query) -> Failure {
    let reason = match selected {
        Some(index) => {
            let script = played.scripts.get(index).expect("selected among the scripts");
            let count = skein_lib::Decimal::of(stretches::count(&script.turns));
            let source = script_source(played, index);
            bytes::concat(&[b"past the ", count.as_bytes(), b" turns of ", &source])
        }
        None => copy_of(b"no cue matches"),
    };
    let reason = bytes::concat(&[b"no script answers: ", &reason]);
    invalid_script(b"no_script", &reason, query)
}

fn undrawable(played: &Played, index: usize, query: &Query) -> Failure {
    let source = script_source(played, index);
    let reason = bytes::concat(&[b"no script answers: the stretch of ", &source, b" offers none of its tools"]);
    invalid_script(b"no_script", &reason, query)
}

fn script_source(played: &Played, index: usize) -> Box<[u8]> {
    let named = played.cued.checked_add(played.asked).expect("admitted script groups");
    if index < named {
        let script = played.scripts.get(index).expect("selected among the scripts");
        bytes::concat(&[b"the script cued \"", &script.cue, b"\""])
    } else {
        copy_of(b"otherwise")
    }
}

/// Shared Invalid evidence and last-request text for strict and take failures.
pub(crate) fn invalid_script(code: &[u8], reason: &[u8], query: &Query) -> Failure {
    let request = last_request_text(&query.messages);
    Failure {
        error: Error::InvalidRequest,
        report: crate::api::Report { code: copy_of(code), ..crate::api::Report::none() },
        message: bytes::concat(&[reason, b"; last request: \"", &request, b"\""]),
        parts: Box::new([]),
    }
}

/// Joins only text parts, stopping at strict's request-text clip.
fn last_request_text(messages: &[Message]) -> Box<[u8]> {
    const CLIP: u32 = 512;
    let Some(request) = latest_request(messages) else { return Box::new([]) };
    let mut text = List::with_capacity(CLIP);
    let mut separated = false;
    for part in &request.parts {
        match part {
            Part::Text { text: part } => {
                if separated {
                    if text.len() == CLIP {
                        return bytes::concat(&[text.as_slice(), "…".as_bytes()]);
                    }
                    text.push(b'\n').expect("room before the clip");
                }
                let room = usize_of(CLIP.checked_sub(text.len()).expect("text within the clip"));
                let prefix = bytes::utf8_prefix(part, room);
                for byte in prefix {
                    text.push(*byte).expect("prefix fits the clip");
                }
                if prefix.len() < part.len() {
                    return bytes::concat(&[text.as_slice(), "…".as_bytes()]);
                }
                separated = true;
            }
            Part::Opaque { .. } | Part::ToolCall { .. } | Part::ToolOutput { .. } => {}
        }
    }
    text.into_boxed()
}

/// Only names offered distinct tools; the independent domain validates its inputs.
fn valid_choice(query: &Query) -> bool {
    match &query.choice {
        crate::api::ToolChoice::Auto | crate::api::ToolChoice::None => true,
        crate::api::ToolChoice::Only(names) => {
            if names.is_empty() {
                return false;
            }
            for (index, name) in names.iter().enumerate() {
                let mut offered = false;
                for tool in &query.tools {
                    offered |= tool.name == *name;
                }
                if !offered {
                    return false;
                }
                for previous in names.get(..index).expect("an index through the names") {
                    if previous == name {
                        return false;
                    }
                }
            }
            true
        }
    }
}

fn allowed(choice: &crate::api::ToolChoice, name: &[u8]) -> bool {
    match choice {
        crate::api::ToolChoice::Auto => true,
        crate::api::ToolChoice::None => false,
        crate::api::ToolChoice::Only(names) => {
            for offered in names {
                if offered.as_ref() == name {
                    return true;
                }
            }
            false
        }
    }
}

fn query_offers(query: &Query, tools: &[Box<[u8]>]) -> bool {
    for tool in &query.tools {
        if stretches::includes(tools, &tool.name) {
            return true;
        }
    }
    false
}

fn tool_count(query: &Query, tools: &[Box<[u8]>], outside: bool) -> u64 {
    let mut count: u64 = 0;
    for tool in &query.tools {
        if stretches::includes(tools, &tool.name) && allowed(&query.choice, &tool.name) != outside {
            count = count.checked_add(1).expect("a count through a bounded tool array");
        }
    }
    count
}

/// What a text answer cut short says.
///
/// Contract: docs/design/testing/fakes/llm.md, sections 2–5; programming-model.md, section 4.4.
fn cut_text() -> Box<[Part]> {
    Box::new([Part::Text { text: copy_of(b"do") }])
}

/// A literal prefix of caller bytes when its requested output token allowance cuts a call.
fn cut_arguments(arguments: &[u8]) -> Box<[u8]> {
    copy_of(arguments.get(..arguments.len().min(3)).expect("bounded caller prefix"))
}

/// The answer of `parts`, which take `tokens` to say; or, past the query's
/// `max_tokens`, of `cut`, which takes them all.
///
/// Contract: docs/design/testing/fakes/llm.md, sections 2–5; programming-model.md, section 4.4.
fn answer(query: &Query, parts: Box<[Part]>, finish: Finish, tokens: u64, cut: Box<[Part]>) -> Answer {
    let most = u64::from(query.max_tokens);
    if tokens > most {
        return Answer { parts: cut, finish: Finish::Length, usage: usage(query, most), served: None };
    }
    Answer { parts, finish, usage: usage(query, tokens), served: None }
}

impl Played {
    /// The script and turn answering this query, in system/request/fallback order.
    #[cfg(test)]
    pub(crate) fn choose(&self, query: &Query) -> Option<(usize, usize)> {
        self.choose_by_input(query, &Rules { cued: Box::new([]), asked: Box::new([]) })
    }

    pub(crate) fn choose_by_input(&self, query: &Query, rules: &Rules) -> Option<(usize, usize)> {
        let cued_scripts = self.scripts.get(..self.cued).expect("retained cued range");
        if let Some(script) = cued(cued_scripts, &query.system) {
            if let Some(turn) = input_turn(&rules.cued, script, &query.messages) {
                return Some((script, turn));
            }
            let count = said(&query.messages);
            return Some((script, self.counted_turn(script, count)));
        }
        let end = self.cued.checked_add(self.asked).expect("retained asked range");
        let requested_scripts = self.scripts.get(..end).expect("retained request range");
        if let Some(request) = latest_request(&query.messages) {
            for part in &request.parts {
                match part {
                    Part::Text { text } => {
                        if let Some(script) = cued(requested_scripts, text) {
                            let selected = match script.checked_sub(self.cued) {
                                Some(index) => input_turn(&rules.asked, index, &query.messages),
                                None => input_turn(&rules.cued, script, &query.messages),
                            };
                            let turn = match selected {
                                Some(turn) => turn,
                                None => self.counted_turn(script, requested(&query.messages).1),
                            };
                            return Some((script, turn));
                        }
                    }
                    Part::Opaque { .. } | Part::ToolCall { .. } | Part::ToolOutput { .. } => {}
                }
            }
        }
        if self.scripts.len() > end { Some((end, self.counted_turn(end, requested(&query.messages).1))) } else { None }
    }

    fn counted_turn(&self, script: usize, count: usize) -> usize {
        let script = self.scripts.get(script).expect("selected among the scripts");
        stretches::position(&script.turns, count)
    }
}

fn latest_request(messages: &[Message]) -> Option<&Message> {
    for message in messages.iter().rev() {
        match message.role {
            Role::User => {
                if says_any(&message.parts) {
                    return Some(message);
                }
            }
            Role::Assistant => {}
        }
    }
    None
}

/// Rules take precedence across parts and messages, and their default also
/// answers an empty fresh batch. No cue spans two parts.
fn input_turn(group: &[Box<[Rule]>], script: usize, messages: &[Message]) -> Option<usize> {
    let rules = group.get(script)?;
    if rules.is_empty() {
        return None;
    }
    let mut start = 0;
    for (index, message) in messages.iter().enumerate().rev() {
        match message.role {
            Role::Assistant => {
                start = index.checked_add(1).expect("bounded by message count");
                break;
            }
            Role::User => {}
        }
    }
    let fresh = messages.get(start..).expect("fresh input is a conversation suffix");
    for rule in rules {
        if rule.cue.is_empty() {
            return Some(usize_of(rule.turn));
        }
        for message in fresh {
            for part in &message.parts {
                let text = match part {
                    Part::Text { text } => text,
                    Part::ToolOutput { output, .. } => output,
                    Part::Opaque { .. } | Part::ToolCall { .. } => continue,
                };
                if bytes::find(text, &rule.cue).is_some() {
                    return Some(usize_of(rule.turn));
                }
            }
        }
    }
    unreachable!("admitted input rules end with an empty cue")
}

/// Which of `scripts` cues the conversation of `system`: the one whose cue
/// comes first in it, the first listed of those that come at once.
///
/// Contract: docs/design/testing/fakes/llm.md, sections 2–5; programming-model.md, section 4.4.
fn cued(scripts: &[Script], system: &[u8]) -> Option<usize> {
    let mut first_bytes = [false; 256];
    for (index, script) in scripts.iter().enumerate() {
        // Includes the empty cue, which cannot lose to a later position.
        if system.starts_with(&script.cue) {
            return Some(index);
        }
        if let Some(first) = script.cue.first() {
            *first_bytes.get_mut(usize::from(*first)).expect("a byte indexes the byte alphabet") = true;
        }
    }
    // Scan the text once; compare cues only where one can begin. Looking for
    // each absent cue separately would scan the same long system text again.
    for (offset, byte) in system.iter().enumerate().skip(1) {
        if !first_bytes.get(usize::from(*byte)).expect("a byte indexes the byte alphabet") {
            continue;
        }
        let text = system.get(offset..).expect("an enumerated byte begins a suffix");
        for (index, script) in scripts.iter().enumerate() {
            if text.starts_with(&script.cue) {
                return Some(index);
            }
        }
    }
    None
}

/// The scripted answer `turn`, its calls named afresh; cut short past the
/// query's `max_tokens` as any answer is, partway into its first call if it
/// starts with one.
///
/// Contract: docs/design/testing/fakes/llm.md, sections 2–5; programming-model.md, section 4.4.
fn scripted(
    minted: &mut u64,
    query: &Query,
    turn: &Turn,
    resets: &mut List<Reset>,
    cuts: &mut List<Cuts>,
    place: pieces::Place,
    now: Time,
) -> Result<Answer, Failure> {
    let mut count = u32::try_from(turn.lines.len()).expect("a script's answer fits a u32");
    for line in &turn.lines {
        match line {
            Line::Drawn { .. } => unreachable!("stretches use the random batch path"),
            Line::Take { .. } | Line::Cut { .. } | Line::Served { .. } => {
                count = count.checked_sub(1).expect("a control line emits no part");
            }
            Line::Text { .. } | Line::Call { .. } | Line::Opaque { .. } | Line::Pieces { .. } | Line::Fail { .. } => {}
        }
    }
    let mut parts = List::with_capacity(count);
    let mut served = None;
    for (index, line) in turn.lines.iter().enumerate() {
        let earlier = turn.lines.get(..index).expect("line prefix");
        let part = match line {
            Line::Drawn { .. } => unreachable!("stretches use the random batch path"),
            Line::Served { name } => {
                served = Some(name);
                continue;
            }
            Line::Take { .. } => continue,
            Line::Cut { times } => {
                if cutting(cuts, place, index, *times) {
                    return Err(cut_failure(parts));
                }
                continue;
            }
            Line::Fail { error, report, credentials } => {
                let named = match query.credential {
                    Some(index) => credentials.contains(&index),
                    None => false,
                };
                if credentials.is_empty() || named {
                    if let Error::Exhausted { retry_after: Some(delay) } = error {
                        let credential = if credentials.is_empty() { None } else { query.credential };
                        if !before_reset(resets, place, index, credential, now, *delay) {
                            continue;
                        }
                    }
                    return Err(Failure {
                        error: *error,
                        report: report.clone(),
                        message: Box::new([]),
                        parts: parts.into_boxed(),
                    });
                }
                continue;
            }
            Line::Pieces { pieces } => Part::Text { text: pieces::join(pieces) },
            Line::Text { text } => Part::Text { text: crate::take::expand(text, earlier, query, false) },
            Line::Opaque { bytes } => Part::Opaque { bytes: bytes.clone() },
            Line::Call { name, arguments } => {
                *minted = minted.checked_add(1).ok_or(Error::InvalidRequest)?;
                Part::ToolCall {
                    id: call_id(*minted),
                    name: copy_of(name),
                    arguments: crate::take::expand(arguments, earlier, query, true),
                }
            }
        };
        parts.push(part).expect("room for every line");
    }
    let cut = match parts.get(0) {
        Some(Part::ToolCall { id, name, arguments }) => {
            Box::new([Part::ToolCall { id: id.clone(), name: name.clone(), arguments: cut_arguments(arguments) }])
        }
        Some(Part::Opaque { .. } | Part::Text { .. } | Part::ToolOutput { .. }) | None => cut_text(),
    };
    let mut result = answer(query, parts.into_boxed(), turn.finish, turn.tokens, cut);
    result.served = served.cloned();
    Ok(result)
}

fn cut_failure(mut parts: List<Part>) -> Failure {
    let place = match parts.len().checked_sub(1) {
        Some(index) => match parts.get_mut(index).expect("last part") {
            Part::ToolCall { arguments, .. } => {
                let half = arguments.len().checked_div(2).expect("nonzero divisor");
                *arguments = copy_of(arguments.get(..half).expect("half the arguments"));
                crate::api::Cut::MidCall
            }
            Part::Text { .. } | Part::Opaque { .. } | Part::ToolOutput { .. } => crate::api::Cut::MidText,
        },
        None => crate::api::Cut::BeforeOutput,
    };
    Failure {
        error: Error::Cut(place),
        report: crate::api::Report::none(),
        message: Box::new([]),
        parts: parts.into_boxed(),
    }
}

/// The assistant messages a conversation has had.
///
/// Contract: docs/design/testing/fakes/llm.md, sections 2–5; programming-model.md, section 4.4.
fn said(messages: &[Message]) -> usize {
    let mut said: usize = 0;
    for message in messages {
        match message.role {
            Role::Assistant => said = said.saturating_add(1),
            Role::User => {}
        }
    }
    said
}

/// The last user message holding text, and assistant messages after it.
/// Without such a request, every assistant message counts.
fn requested(messages: &[Message]) -> (Option<&Message>, usize) {
    let mut turn = 0_usize;
    for message in messages.iter().rev() {
        match message.role {
            Role::Assistant => turn = turn.checked_add(1).expect("bounded by the message count"),
            Role::User => {
                if says_any(&message.parts) {
                    return (Some(message), turn);
                }
            }
        }
    }
    (None, turn)
}

/// Output accounting; the domain fills prompt accounting from its actual cache table.
fn usage(_query: &Query, output: u64) -> Usage {
    Usage { input: None, cache_read: None, cache_write: None, output: Some(output), reasoning: Some(0) }
}

/// Whether the conversation ends with a user message, and every user message's
/// tool outputs answer exactly the tool calls of the assistant message before
/// it: no call goes unanswered, and no output answers nothing.
///
/// Contract: docs/design/testing/fakes/llm.md, sections 2–5; programming-model.md, section 4.4.
fn valid(messages: &[Message]) -> bool {
    match messages.last() {
        Some(last) => match last.role {
            Role::User => {}
            Role::Assistant => return false,
        },
        None => return false,
    }
    let mut previous: Option<&Message> = None;
    for message in messages {
        for part in &message.parts {
            match message.role {
                Role::User => match part {
                    Part::ToolCall { .. } => return false,
                    Part::ToolOutput { .. } | Part::Text { .. } | Part::Opaque { .. } => {}
                },
                Role::Assistant => match part {
                    Part::ToolOutput { .. } => return false,
                    Part::ToolCall { .. } | Part::Text { .. } | Part::Opaque { .. } => {}
                },
            }
        }
        let calls: &[Part] = match previous {
            Some(previous) => match previous.role {
                Role::Assistant => &previous.parts,
                Role::User => &[],
            },
            None => &[],
        };
        let paired = match message.role {
            Role::User => answers(&message.parts, calls),
            Role::Assistant => !calls_any(calls),
        };
        if !paired {
            return false;
        }
        previous = Some(message);
    }
    true
}

/// Whether the tool outputs among `parts` answer exactly the tool calls among
/// `calls`.
///
/// Contract: docs/design/testing/fakes/llm.md, sections 2–5; programming-model.md, section 4.4.
fn answers(parts: &[Part], calls: &[Part]) -> bool {
    for part in parts {
        match part {
            Part::ToolOutput { id, .. } => {
                if calls_with(calls, id) != 1 || outputs_for(parts, id) != 1 {
                    return false;
                }
            }
            Part::Opaque { .. } | Part::Text { .. } | Part::ToolCall { .. } => {}
        }
    }
    for part in calls {
        match part {
            Part::ToolCall { id, .. } => {
                if outputs_for(parts, id) != 1 || calls_with(calls, id) != 1 {
                    return false;
                }
            }
            Part::Opaque { .. } | Part::Text { .. } | Part::ToolOutput { .. } => {}
        }
    }
    true
}

fn calls_with(parts: &[Part], wanted: &[u8]) -> u32 {
    let mut count: u32 = 0;
    for part in parts {
        match part {
            Part::ToolCall { id, .. } => {
                if **id == *wanted {
                    count = count.saturating_add(1);
                }
            }
            Part::Opaque { .. } | Part::Text { .. } | Part::ToolOutput { .. } => {}
        }
    }
    count
}

fn outputs_for(parts: &[Part], wanted: &[u8]) -> u32 {
    let mut count: u32 = 0;
    for part in parts {
        match part {
            Part::ToolOutput { id, .. } => {
                if **id == *wanted {
                    count = count.saturating_add(1);
                }
            }
            Part::Opaque { .. } | Part::Text { .. } | Part::ToolCall { .. } => {}
        }
    }
    count
}

/// Assistant messages that call tools, since the last user message that the
/// client wrote (one with text, not only tool outputs).
///
/// Contract: docs/design/testing/fakes/llm.md, sections 2–5; programming-model.md, section 4.4.
fn tool_rounds(messages: &[Message]) -> u32 {
    let mut rounds: u32 = 0;
    for message in messages {
        match message.role {
            Role::Assistant => {
                if calls_any(&message.parts) {
                    rounds = rounds.saturating_add(1);
                }
            }
            Role::User => {
                if says_any(&message.parts) {
                    rounds = 0;
                }
            }
        }
    }
    rounds
}

fn says_any(parts: &[Part]) -> bool {
    for part in parts {
        match part {
            Part::Text { .. } => return true,
            Part::Opaque { .. } | Part::ToolCall { .. } | Part::ToolOutput { .. } => {}
        }
    }
    false
}

fn calls_any(parts: &[Part]) -> bool {
    for part in parts {
        match part {
            Part::ToolCall { .. } => return true,
            Part::Opaque { .. } | Part::Text { .. } | Part::ToolOutput { .. } => {}
        }
    }
    false
}

/// "call_" and sixteen hex digits of `n`.
///
/// Contract: docs/design/testing/fakes/llm.md, sections 2–5; programming-model.md, section 4.4.
fn call_id(n: u64) -> Box<[u8]> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut id = *b"call_0000000000000000";
    let mut rest = n;
    for digit in id.iter_mut().rev().take(16) {
        let nibble = usize::try_from(rest & 0xF).expect("a nibble fits in a usize");
        *digit = *HEX.get(nibble).expect("a nibble indexes sixteen digits");
        rest = rest.wrapping_shr(4);
    }
    copy_of(&id)
}

#[cfg(test)]
mod tests {
    use alloc::boxed::Box;

    use skein_lib::bytes::copy_of;
    use skein_lib::{Duration, List, Rng};

    use super::{call_id, respond, valid};
    use crate::api::{Error, Finish, Line, Message, Part, Role, ToolSpec, Turn};
    use crate::domain::Config;
    use crate::tests::{CONFIG, played, query, says, script, user};

    fn menu() -> crate::api::Menu {
        crate::api::Menu {
            arguments: Box::new([copy_of(br#"{"a":1}"#)]),
            invalid: Box::new([
                crate::api::InvalidInput { name: Some(copy_of(b"unknown")), arguments: copy_of(b"{}") },
                crate::api::InvalidInput { name: None, arguments: copy_of(b"{") },
            ]),
            slots: Box::new([]),
        }
    }

    fn assistant(parts: Box<[Part]>) -> Message {
        Message { role: Role::Assistant, parts }
    }

    fn text() -> Part {
        Part::Text { text: copy_of(b"hi") }
    }

    fn call(id: &[u8]) -> Part {
        Part::ToolCall { id: copy_of(id), name: copy_of(b"ls"), arguments: copy_of(b"{}") }
    }

    fn output(id: &[u8]) -> Part {
        Part::ToolOutput { id: copy_of(id), output: copy_of(b"ok"), is_error: false }
    }

    #[test]
    fn tool_outputs_must_answer_exactly_the_calls_before_them() {
        assert!(valid(&[user(Box::new([text()]))]));
        assert!(!valid(&[]));
        assert!(!valid(&[assistant(Box::new([text()]))]));
        let asked = assistant(Box::new([call(b"a"), call(b"b")]));
        assert!(valid(&[asked.clone(), user(Box::new([output(b"b"), output(b"a")]))]));
        assert!(!valid(&[user(Box::new([call(b"a")]))]), "a call cannot arrive on the user side");
        assert!(valid(&[assistant(Box::new([text()])), user(Box::new([text()]))]));
        assert!(
            !valid(&[assistant(Box::new([output(b"a")])), user(Box::new([text()]))]),
            "a result cannot arrive on the assistant side"
        );
        assert!(!valid(&[asked.clone(), user(Box::new([output(b"a")]))]));
        assert!(!valid(&[asked.clone(), user(Box::new([output(b"a"), output(b"b"), output(b"c")]))]));
        assert!(!valid(&[assistant(Box::new([call(b"a")])), user(Box::new([output(b"a"), output(b"a")]))]));
        assert!(!valid(&[assistant(Box::new([call(b"a"), call(b"a")])), user(Box::new([output(b"a")]))]));
        // Further back too: a call left unanswered, an output answering none.
        let answered = user(Box::new([output(b"a"), output(b"b")]));
        let later = [assistant(Box::new([text()])), user(Box::new([text()]))];
        assert!(valid(&[asked.clone(), answered.clone(), later[0].clone(), later[1].clone()]));
        assert!(!valid(&[asked.clone(), user(Box::new([text()])), later[0].clone(), later[1].clone()]));
        assert!(!valid(&[user(Box::new([output(b"a")])), later[0].clone(), later[1].clone()]));
        assert!(!valid(&[asked, later[0].clone(), later[1].clone()]));
    }

    /// The id and the name of the tool call `part`.
    ///
    /// Contract: docs/design/testing/fakes/llm.md, sections 2–5; programming-model.md, section 4.4.
    fn called(part: Option<&Part>) -> (&[u8], &[u8], &[u8]) {
        let Some(Part::ToolCall { id, name, arguments }) = part else {
            panic!("expected a tool call, not {part:?}");
        };
        (id, name, arguments)
    }

    #[test]
    fn the_script_calls_tools_for_the_configured_rounds_then_answers() {
        let mut rng = Rng::new(1);
        let mut minted = 0;
        let first = respond(
            &mut rng,
            &mut minted,
            &CONFIG,
            &mut played(&[]),
            &menu(),
            &query(Box::new([user(Box::new([text()]))])),
            skein_lib::Time::ZERO,
        );
        let answer = first.expect("a valid query").0;
        assert_eq!(answer.finish, Finish::ToolCalls);
        let (id, name, arguments) = called(answer.parts.first());
        assert_eq!((id, name, arguments.first()), (&b"call_0000000000000001"[..], &b"ls"[..], Some(&b'{')));

        let called = assistant(answer.parts);
        let messages =
            Box::new([user(Box::new([text()])), called.clone(), user(Box::new([output(b"call_0000000000000001")]))]);
        let answer =
            respond(&mut rng, &mut minted, &CONFIG, &mut played(&[]), &menu(), &query(messages), skein_lib::Time::ZERO)
                .expect("a valid query")
                .0;
        assert_eq!(answer.finish, Finish::Stop);

        // The client writes again: another round of tools, then the answer.
        let messages = Box::new([
            user(Box::new([text()])),
            called,
            user(Box::new([output(b"call_0000000000000001")])),
            assistant(answer.parts),
            user(Box::new([text()])),
        ]);
        let answer =
            respond(&mut rng, &mut minted, &CONFIG, &mut played(&[]), &menu(), &query(messages), skein_lib::Time::ZERO)
                .expect("a valid query")
                .0;
        assert_eq!(answer.finish, Finish::ToolCalls);
    }

    #[test]
    fn the_script_fails_with_the_configured_chances() {
        let mut rng = Rng::new(1);
        let mut minted = 0;
        let config = Config { rate_limited: 1000, retry_after: Duration::from_secs(2), ..CONFIG };
        let result = respond(
            &mut rng,
            &mut minted,
            &config,
            &mut played(&[]),
            &menu(),
            &query(Box::new([user(Box::new([text()]))])),
            skein_lib::Time::ZERO,
        );
        assert_eq!(result, Err((Error::RateLimited { retry_after: Duration::from_secs(2) }.into(), None)));
        let cases = [
            (Config { unavailable: 1000, ..CONFIG }, Error::Unavailable),
            (Config { too_long: 1000, ..CONFIG }, Error::ContextTooLong),
        ];
        for (config, error) in cases {
            let result = respond(
                &mut rng,
                &mut minted,
                &config,
                &mut played(&[]),
                &menu(),
                &query(Box::new([user(Box::new([text()]))])),
                skein_lib::Time::ZERO,
            );
            assert_eq!(result, Err((error.into(), None)));
        }
        let config = Config { unauthorized: 1000, ..CONFIG };
        let result = respond(
            &mut rng,
            &mut minted,
            &config,
            &mut played(&[]),
            &menu(),
            &query(Box::new([user(Box::new([text()]))])),
            skein_lib::Time::ZERO,
        );
        assert_eq!(result, Err((Error::Unauthorized.into(), None)));
    }

    #[test]
    fn the_script_refuses_or_names_no_tool_with_the_configured_chances() {
        let mut rng = Rng::new(1);
        let mut minted = 0;
        let first = || query(Box::new([user(Box::new([text()]))]));
        let config = Config { refused: 1000, ..CONFIG };
        let answer =
            respond(&mut rng, &mut minted, &config, &mut played(&[]), &menu(), &first(), skein_lib::Time::ZERO)
                .expect("a valid query")
                .0;
        assert_eq!(answer.finish, Finish::ContentFilter);
        let config = Config { no_calls: 1000, ..CONFIG };
        let answer =
            respond(&mut rng, &mut minted, &config, &mut played(&[]), &menu(), &first(), skein_lib::Time::ZERO)
                .expect("a valid query")
                .0;
        assert_eq!(answer.finish, Finish::ToolCalls);
        assert!(!super::calls_any(&answer.parts), "it names no tool");
    }

    #[test]
    fn an_answer_longer_than_its_max_tokens_is_cut_short() {
        let mut rng = Rng::new(1);
        let mut minted = 0;
        let mut first = query(Box::new([user(Box::new([text()]))]));
        first.max_tokens = 3;
        let answer = respond(&mut rng, &mut minted, &CONFIG, &mut played(&[]), &menu(), &first, skein_lib::Time::ZERO)
            .expect("a valid query")
            .0;
        assert_eq!((answer.finish, answer.usage.output), (Finish::Length, Some(3)));
        // It was to call a tool, and stops partway into the call.
        assert_eq!(answer.parts.len(), 1);
        assert_eq!(called(answer.parts.first()), (&b"call_0000000000000001"[..], &b"ls"[..], &br#"{"a"#[..]));
        let config = Config { tool_rounds: 0, answer_tokens: 2, ..CONFIG };
        let answer = respond(&mut rng, &mut minted, &config, &mut played(&[]), &menu(), &first, skein_lib::Time::ZERO)
            .expect("a valid query")
            .0;
        assert_eq!(answer.finish, Finish::Stop);
        assert!(answer.usage.output.expect("fake reports output") <= 2, "within the configured answer");
    }

    #[test]
    fn an_answer_makes_up_to_its_configured_calls_and_some_may_be_malformed() {
        let mut rng = Rng::new(1);
        let mut minted = 0;
        let first = || query(Box::new([user(Box::new([text()]))]));
        let config = Config { calls_per_answer: 3, ..CONFIG };
        let mut most: usize = 0;
        for _ in 0..20_u32 {
            let answer =
                respond(&mut rng, &mut minted, &config, &mut played(&[]), &menu(), &first(), skein_lib::Time::ZERO)
                    .expect("a valid query")
                    .0;
            assert!((1..=3).contains(&answer.parts.len()), "between one and three calls");
            most = most.max(answer.parts.len());
        }
        assert_eq!(most, 3);
        let config = Config { malformed: 1000, ..CONFIG };
        for _ in 0..20_u32 {
            let answer =
                respond(&mut rng, &mut minted, &config, &mut played(&[]), &menu(), &first(), skein_lib::Time::ZERO)
                    .expect("a valid query")
                    .0;
            let (_, name, arguments) = called(answer.parts.first());
            let unknown = name == b"unknown";
            let broken = arguments == b"{";
            assert!(unknown != broken, "malformed one way: {name:?} {arguments:?}");
        }
    }

    #[test]
    fn cues_choose_the_earliest_position_then_the_first_script() {
        type Case = (&'static [&'static [u8]], &'static [u8], Option<usize>);
        let cases: &[Case] = &[
            (&[b"late", b"early"], b"prefix early late", Some(1)),
            (&[b"early", b"ear"], b"prefix early", Some(0)),
            (&[b"ear", b"early"], b"prefix early", Some(0)),
            (&[b"missing"], b"prefix", None),
            (&[b"missing", b""], b"", Some(1)),
            (&[b"x", b""], b"prefix x", Some(1)),
            (&[b"x", b""], b"x", Some(0)),
            (&[b"\xffy", b"\0x"], b"prefix \0x \xffy", Some(1)),
            (&[b"xy"], b"prefix x", None),
            (&[], b"", None),
        ];
        for &(cues, text, expected) in cases {
            let mut scripts = List::with_capacity(u32::try_from(cues.len()).expect("test cue count"));
            for cue in cues {
                scripts.push(script(cue, Box::new([]))).expect("room for every test cue");
            }
            assert_eq!(super::cued(scripts.as_slice(), text), expected, "cues {cues:?} in {text:?}");
        }
    }

    #[test]
    fn a_conversation_its_system_text_cues_plays_its_script_turn_by_turn() {
        let mut rng = Rng::new(1);
        let mut minted = 0;
        let calls = Turn {
            lines: Box::new([
                Line::Text { text: copy_of(b"looking") },
                Line::Call { name: copy_of(b"ls"), arguments: copy_of(b"{}") },
                Line::Call { name: copy_of(b"nope"), arguments: copy_of(b"[") },
            ]),
            finish: Finish::ToolCalls,
            tokens: 5,
        };
        let scripts = [script(b"@main", Box::new([calls, says(b"fixed")])), script(b"@child", Box::new([says(b"hi")]))];
        let mut first = query(Box::new([user(Box::new([text()]))]));
        first.system = copy_of(b"Do it. @main");
        let answer =
            respond(&mut rng, &mut minted, &CONFIG, &mut played(&scripts), &menu(), &first, skein_lib::Time::ZERO)
                .expect("a valid query")
                .0;
        assert_eq!((answer.finish, answer.usage.output), (Finish::ToolCalls, Some(5)));
        let [Part::Text { .. }, Part::ToolCall { id, name, .. }, Part::ToolCall { arguments, .. }] = &*answer.parts
        else {
            panic!("expected the scripted calls, got {:?}", answer.parts);
        };
        assert_eq!((&**id, &**name, &**arguments), (&b"call_0000000000000001"[..], &b"ls"[..], &b"["[..]));

        // The next turn answers the conversation with one assistant message.
        let outputs = || user(Box::new([output(b"call_0000000000000001"), output(b"call_0000000000000002")]));
        let called = assistant(answer.parts);
        let mut second = query(Box::new([user(Box::new([text()])), called.clone(), outputs()]));
        second.system = copy_of(b"Do it. @main");
        let answer =
            respond(&mut rng, &mut minted, &CONFIG, &mut played(&scripts), &menu(), &second, skein_lib::Time::ZERO)
                .expect("a valid query")
                .0;
        assert_eq!(&*answer.parts, &[Part::Text { text: copy_of(b"fixed") }]);

        // Past its end, it is done; and the cue that comes first wins.
        let history = [user(Box::new([text()])), called, outputs(), assistant(answer.parts), user(Box::new([text()]))];
        let mut third = query(Box::new(history));
        third.system = copy_of(b"Do it. @main");
        let answer =
            respond(&mut rng, &mut minted, &CONFIG, &mut played(&scripts), &menu(), &third, skein_lib::Time::ZERO)
                .expect("a valid query")
                .0;
        assert_eq!((&*answer.parts, answer.finish), (&[Part::Text { text: copy_of(b"done") }][..], Finish::Stop));
        first.system = copy_of(b"@child, then @main");
        let answer =
            respond(&mut rng, &mut minted, &CONFIG, &mut played(&scripts), &menu(), &first, skein_lib::Time::ZERO)
                .expect("a valid query")
                .0;
        assert_eq!(&*answer.parts, &[Part::Text { text: copy_of(b"hi") }]);
    }

    #[test]
    fn a_scripted_answer_past_its_max_tokens_is_cut_partway_into_its_first_call() {
        let mut rng = Rng::new(1);
        let mut minted = 0;
        let calls = Turn {
            lines: Box::new([Line::Call { name: copy_of(b"ls"), arguments: copy_of(b"{}") }]),
            finish: Finish::ToolCalls,
            tokens: 500,
        };
        let scripts = [script(b"@main", Box::new([calls]))];
        let mut first = query(Box::new([user(Box::new([text()]))]));
        first.system = copy_of(b"@main");
        let answer =
            respond(&mut rng, &mut minted, &CONFIG, &mut played(&scripts), &menu(), &first, skein_lib::Time::ZERO)
                .expect("a valid query")
                .0;
        assert_eq!((answer.finish, answer.usage.output), (Finish::Length, Some(100)));
        assert_eq!(called(answer.parts.first()), (&b"call_0000000000000001"[..], &b"ls"[..], &b"{}"[..]));
    }

    #[test]
    fn call_ids_are_hex() {
        assert_eq!(&*call_id(0xAB), b"call_00000000000000ab");
        assert_eq!(&*call_id(u64::MAX), b"call_ffffffffffffffff");
    }
    #[test]
    fn random_tool_choices_honour_none_only_and_the_breach_chance() {
        for seed in 0..64 {
            let mut query = query(Box::new([user(Box::new([text()]))]));
            let other = ToolSpec { name: copy_of(b"other"), description: Box::new([]), parameters: copy_of(b"{}") };
            query.tools = Box::new([query.tools.first().expect("offered tool").clone(), other]);
            query.choice = crate::api::ToolChoice::None;
            let mut rng = Rng::new(seed);
            let mut minted = 0;
            let answer =
                respond(&mut rng, &mut minted, &CONFIG, &mut played(&[]), &menu(), &query, skein_lib::Time::ZERO)
                    .expect("valid choice")
                    .0;
            assert_eq!(answer.finish, Finish::Stop);
            assert!(!super::calls_any(&answer.parts), "None calls no tool");
            query.choice = crate::api::ToolChoice::Only(Box::new([copy_of(b"other")]));
            let answer =
                respond(&mut rng, &mut minted, &CONFIG, &mut played(&[]), &menu(), &query, skein_lib::Time::ZERO)
                    .expect("valid choice")
                    .0;
            assert_eq!(called(answer.parts.first()).1, b"other");
            let config = Config { outside_choice: 1000, ..CONFIG };
            let answer =
                respond(&mut rng, &mut minted, &config, &mut played(&[]), &menu(), &query, skein_lib::Time::ZERO)
                    .expect("configured breach")
                    .0;
            assert_eq!(called(answer.parts.first()).1, b"ls");
            query.choice = crate::api::ToolChoice::None;
            let answer =
                respond(&mut rng, &mut minted, &config, &mut played(&[]), &menu(), &query, skein_lib::Time::ZERO)
                    .expect("configured breach")
                    .0;
            assert_eq!(answer.finish, Finish::ToolCalls);
            assert!(super::calls_any(&answer.parts), "None breach still calls an offered tool");
        }
    }
}

#[cfg(test)]
mod failures;

#[cfg(test)]
mod played;

#[cfg(test)]
mod strict;
#[cfg(test)]
mod take;
