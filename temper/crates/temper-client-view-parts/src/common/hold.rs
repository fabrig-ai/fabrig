//! The person's sentence and decision account (temper/docs/design/client/pages/needs-you.md, 1, Why it's held).
use crate::{
    cards::{CardWords as _, P},
    words::Words,
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::bytes::{concat, find};
use skein_ui::{Builder, Role, phrases::Hole};
use temper_client_protocol_wire::{Owner, owner};

#[must_use]
pub fn summary(task: Option<&c::Task>, w: &Words, budgets: c::Budgets) -> Box<[u8]> {
    let Some(task) = task else { return w.say_card(P::StuckSentence, &[]) };
    if let Some(question) = crate::cards::proposal::dependency_question(task, w) {
        return question;
    }
    let Some(hold) = &task.hold else { return w.say_card(P::StuckSentence, &[]) };
    sentence(hold.reason, Some(hold), w, budgets)
}

/// The same reason when only the census chip's facts are available.
#[must_use]
pub fn sentence(reason: c::HoldCategory, hold: Option<&c::ChipHold>, w: &Words, budgets: c::Budgets) -> Box<[u8]> {
    use c::HoldCategory as H;
    if crate::cards::hides_hold_reason(&reason, budgets) {
        return w.say_card(P::StuckSentence, &[]);
    }
    let hold = match hold {
        Some(hold) if hold.reason == reason => Some(hold),
        Some(_) | None => None,
    };
    if let Some(hold) = hold
        && let Some((words, cut)) = evidence(hold)
        && let Some(line) = evidence_sentence(words, cut)
    {
        return line;
    }
    let word = match reason {
        H::Effects | H::EffectFailed => P::StuckActionFailed,
        H::Stalled => P::StuckStalled,
        H::Failures { class } => return failures(class, hold, w),
        H::Exceeded(_) => P::StuckLimit,
        H::Stopped => P::StuckStopped,
        H::Placed { .. } => P::StuckPaused,
        H::Deadline => P::StuckDeadline,
        H::Budget => P::StuckBudget,
        H::Uncertain { .. } => P::StuckUncertain,
        H::HoldsWaited => P::StuckResourceWait,
        H::ResourceUnavailable => P::StuckResourceMissing,
        H::ResourceAccess => P::StuckResourceAccess,
        H::PoolLost { .. } => P::StuckSlotLost,
        H::Drift => P::StuckChanged,
        H::Circle => P::StuckCircle,
        H::Waited => P::StuckWaited,
        H::Procedure => P::StuckDecision,
        H::Dependency { .. } => P::StuckSentence,
    };
    w.say_card(word, &[])
}

fn failures(class: c::HoldFailure, hold: Option<&c::ChipHold>, w: &Words) -> Box<[u8]> {
    use c::HoldFailure as F;
    let Some(hold) = hold else { return w.say_card(P::StuckFailures, &[]) };
    let count = match class {
        F::Transient => hold.tries.transient,
        F::Permanent => hold.tries.permanent,
        F::Run => hold.tries.run,
        F::Agent => hold.tries.agent,
        F::Lost => hold.tries.lost,
        F::Invalid => hold.tries.invalid,
        F::Infrastructure => hold.tries.infrastructure,
    };
    match count {
        0 => w.say_card(P::StuckFailures, &[]),
        1 => w.say_card(P::StuckFailedOnce, &[]),
        2..=u32::MAX => w.say_card(P::StuckFailureCount, &[Hole::Number(u64::from(count))]),
    }
}

fn evidence(hold: &c::ChipHold) -> Option<(&[u8], bool)> {
    // A stalled hold keeps connector evidence only when it names an account.
    if hold.reason == c::HoldCategory::Stalled && hold.account.is_none() {
        return None;
    }
    let text = hold.words.as_ref()?;
    let bytes = text.bytes();
    let prefix = generated_prefix(hold.reason);
    let generated = bytes.starts_with(prefix) || (text.cut && prefix.starts_with(bytes));
    let (words, cut) = if let Some(end) = clock_at(bytes, generated && text.cut) {
        let cause = bytes.get(..end).expect("clock follows the cause");
        (kept_cause(hold, cause, generated)?, cause.ends_with("…".as_bytes()))
    } else if generated && text.cut {
        (kept_cause(hold, bytes, true)?, true)
    } else {
        (bytes, text.cut)
    };
    // Connector accounts can carry a CLI recovery tail. It belongs to the technical read.
    let end = command_clause(words);
    Some((words.get(..end).expect("account before commands"), cut && end == words.len()))
}

fn clock_at(words: &[u8], cut: bool) -> Option<usize> {
    let marker = b" Held since";
    let at = find(words, marker)?;
    let start = at.checked_add(marker.len()).expect("clock marker in words");
    let clock = words.get(start..)?.strip_prefix(b" ");
    if cut {
        return Some(at);
    }
    if let Some(clock) = clock
        && let Some(b'0'..=b'9') = clock.first()
        && clock.get(10) == Some(&b'T')
        && clock.get(16) == Some(&b'Z')
    {
        Some(at)
    } else {
        None
    }
}

fn kept_cause<'a>(hold: &c::ChipHold, cause: &'a [u8], generated: bool) -> Option<&'a [u8]> {
    if !generated {
        return if hold.account.is_some() { Some(cause) } else { None };
    }
    if let Some(source) = &hold.source
        && source.kind == c::PartKind::Resource
    {
        // Jig also names a hold part for resource drift without a retained account.
        return None;
    }
    // These simple generated causes have no colon of their own. An account part
    // distinguishes kept connector prose from Jig's other generated details.
    if hold.account.is_none()
        && hold.reason != c::HoldCategory::Procedure
        && hold.reason != c::HoldCategory::Effects
        && hold.reason != c::HoldCategory::EffectFailed
    {
        return None;
    }
    let words = after_colon(cause)?;
    if hold.reason == c::HoldCategory::HoldsWaited
        && (words.starts_with(b"resource connector ") || words.starts_with(b"pool connector "))
    {
        // The queue cause can list holdings before the forge's refusal account.
        return after_colon(words);
    }
    Some(words)
}

fn after_colon(words: &[u8]) -> Option<&[u8]> {
    let start = find(words, b": ")?.checked_add(2).expect("separator in cause");
    words.get(start..)
}

// Jig's prose is not a connector account, including when its bounded read ends
// before the clock (jig/docs/design/domain/tasks/lifecycle-holds.md, 3).
fn generated_prefix(reason: c::HoldCategory) -> &'static [u8] {
    use c::HoldCategory as H;
    match reason {
        H::Exceeded(_) => b"It reached its ",
        H::Failures { .. } => b"It ran out of tries for ",
        H::Stalled => b"Its executor made no progress",
        H::Dependency { .. } => b"Dependency task ",
        H::Stopped => b"It was stopped",
        H::Placed { .. } => b"Hold ",
        H::Drift => b"A resource drifted",
        H::Effects | H::EffectFailed => b"An effect failed for good",
        H::Uncertain { .. } => b"Effect entry ",
        H::Budget => b"It spent ",
        H::Deadline => b"Its deadline",
        H::HoldsWaited => b"Its resource queue reached its bound",
        H::ResourceUnavailable => b"A resource is unavailable",
        H::ResourceAccess => b"Access to a resource was refused",
        H::PoolLost { .. } => b"It lost its allocation in pool ",
        H::Procedure => b"Its procedure asked for a decision",
        H::Circle => b"A circle of waits among tasks",
        H::Waited => b"A wait reached its bound",
    }
}

fn command_clause(words: &[u8]) -> usize {
    let command = [b"task release ".as_slice(), b"task cancel ", b"task amend "];
    let mut at = words.len();
    for prefix in command {
        if let Some(found) = find(words, prefix) {
            at = at.min(found);
        }
    }
    if at == words.len() {
        return at;
    }
    let mut end = 0;
    let before = words.get(..at).expect("words before a command");
    for (i, _) in before.iter().enumerate() {
        if clause_separator(before, i) {
            end = i;
        } else if sentence_end(before, i) {
            end = i.checked_add(1).expect("sentence ends within the account");
        }
    }
    end
}

fn sentence_end(words: &[u8], at: usize) -> bool {
    let next = at.checked_add(1).expect("position within words");
    matches_punctuation(words.get(at)) && (next == words.len() || is_space(words.get(next)))
}

fn matches_punctuation(byte: Option<&u8>) -> bool {
    byte == Some(&b'.') || byte == Some(&b'!') || byte == Some(&b'?')
}

fn is_space(byte: Option<&u8>) -> bool {
    match byte {
        Some(byte) => byte.is_ascii_whitespace(),
        None => false,
    }
}

fn clause_separator(words: &[u8], at: usize) -> bool {
    if let Some(rest) = words.get(at..) { rest.starts_with(b"\n") || rest.starts_with(b"; ") } else { false }
}

fn first_end(words: &[u8]) -> Option<usize> {
    for (i, _) in words.iter().enumerate() {
        if clause_separator(words, i) {
            return Some(i);
        }
        if sentence_end(words, i) {
            return Some(i.checked_add(1).expect("sentence ends within the account"));
        }
        let ellipsis = "…".as_bytes();
        if let Some(rest) = words.get(i..)?.strip_prefix(ellipsis)
            && is_space(rest.first())
        {
            return i.checked_add(ellipsis.len());
        }
    }
    None
}

fn evidence_sentence(words: &[u8], cut: bool) -> Option<Box<[u8]>> {
    let end = first_end(words);
    let clause = words.get(..end.unwrap_or(words.len()))?.trim_ascii();
    if clause.is_empty() {
        return None;
    }
    let ending = ending(clause, end.is_none() && cut);
    let mut written = concat(&[clause, ending]);
    if let Some(first) = written.first_mut() {
        first.make_ascii_uppercase();
    }
    Some(written)
}

/// The remaining evidence, after the clause used as the card's heading.
fn evidence_rest(words: &[u8], cut: bool) -> Option<Box<[u8]>> {
    let rest = words.get(first_end(words)?..)?;
    let rest = rest.strip_prefix(b";").unwrap_or(rest).trim_ascii();
    if rest.is_empty() {
        return None;
    }
    Some(concat(&[rest, if cut && !rest.ends_with("…".as_bytes()) { "…".as_bytes() } else { b"" }]))
}

fn ending(words: &[u8], cut: bool) -> &'static [u8] {
    if words.ends_with("…".as_bytes()) {
        b""
    } else if cut {
        "…".as_bytes()
    } else if matches_punctuation(words.last()) {
        b""
    } else {
        b"."
    }
}

/// The browser need's account, not the technical hold inspector.
pub fn account(b: &mut Builder, escalation: &c::Escalation, w: &Words, budgets: c::Budgets) {
    use c::HoldCategory as H;
    let Some(hold) = &escalation.task.hold else { return };
    if crate::cards::hides_hold_reason(&hold.reason, budgets) {
        return;
    }
    if let H::Dependency { .. } = hold.reason {
        // Its question already names what needs to change before release.
        return;
    }
    if hold.reason == H::Budget {
        funds_guidance(b, w);
        return;
    }
    origin(b, hold, w);
    if let Some((words, cut)) = evidence(hold)
        && let Some(rest) = evidence_rest(words, cut)
    {
        crate::cards::text(b, Role::Paragraph, &rest);
    }
    let word = match hold.reason {
        H::Uncertain { .. } => P::StuckCheck,
        H::Exceeded(_) => P::StuckRaiseLimit,
        H::Deadline => P::StuckMoveDeadline,
        H::ResourceAccess | H::ResourceUnavailable => P::StuckResourceBack,
        H::PoolLost { .. } => P::StuckWaitForSlot,
        H::Waited | H::HoldsWaited => P::StuckWaitAgain,
        H::Circle => P::StuckBreakCircle,
        H::Placed { .. } => P::StuckLiftPause,
        H::Drift => P::StuckCheckResource,
        H::Dependency { .. } | H::Budget => return,
        H::Effects | H::EffectFailed | H::Stalled | H::Failures { .. } | H::Stopped | H::Procedure => P::StuckContinue,
    };
    line(b, w, word, &[]);
    if let Some(c::Admission::Allowed | c::Admission::Bounded { .. }) =
        jig_client::facts::offer(escalation.acts.as_slice(), c::ActKind::Release)
        && jig_client::facts::effect(escalation.acts.as_slice(), c::ActKind::Release)
            == Some(&c::Effect::Release(c::ReleaseEffect::Uncertain))
    {
        line(b, w, P::StuckChooseRepeat, &[]);
    }
}

pub fn funds_guidance(b: &mut Builder, w: &Words) {
    line(b, w, P::FundsGuidance, &[]);
}

fn origin(b: &mut Builder, hold: &c::ChipHold, w: &Words) {
    let source = hold.source.as_ref();
    let entry = if let Some(c::Part { kind: c::PartKind::Outbox, key: c::PartKey::Number(entry), .. }) = source {
        Some(*entry)
    } else if let c::HoldCategory::Uncertain { entry } = hold.reason {
        Some(entry)
    } else {
        None
    };
    let mut system = None;
    for part in [source, hold.account.as_ref()].into_iter().flatten() {
        system = match owner(part.connector) {
            Some(Owner::Forge) => Some(P::StuckForge),
            Some(Owner::Pages) => Some(P::StuckPages),
            Some(Owner::Runner) => Some(P::StuckRunner),
            None => continue,
        };
        break;
    }
    match (entry, system) {
        (Some(entry), Some(system)) => {
            line(b, w, P::StuckSystemStep, &[Hole::Number(entry), Hole::Name(w.say_card(system, &[]))]);
        }
        (Some(entry), None) => line(b, w, P::StuckStep, &[Hole::Number(entry)]),
        (None, Some(system)) => line(b, w, P::StuckSystem, &[Hole::Name(w.say_card(system, &[]))]),
        (None, None) => {}
    }
}

fn line(b: &mut Builder, w: &Words, word: P, holes: &[Hole]) {
    crate::cards::text(b, Role::Paragraph, &w.say_card(word, holes));
}
