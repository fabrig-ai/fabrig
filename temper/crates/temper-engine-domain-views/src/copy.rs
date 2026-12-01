//! A holder's readable copy (temper/docs/design/domain/copies/README.md, 6; offers.md, 7).
use alloc::boxed::Box;
use jig_domain_core::Engine;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Decimal, List, Wall, Writer, bytes};
use temper_engine_domain_forge as forge;

mod work;

#[derive(Debug)]
pub struct Copies<'a> {
    pub engine: &'a Engine,
    pub forge: &'a forge::Domain,
    pub depth: u32,
}

#[must_use]
pub fn chat_person(domain: &Copies<'_>, task: u64) -> Option<u64> {
    domain.engine.live_conversation_requester(task)
}

#[must_use]
pub fn offers(domain: &Copies<'_>, wall: Wall, party: u64) -> forge::Offers {
    let copies = domain.forge.copy_tasks();
    let mut chats = List::with_capacity(u32::try_from(copies.len()).expect("bounded copy count"));
    for chat in copies {
        if chat_person(domain, chat) == Some(party) {
            chats.push(chat).expect("a subset of the forge's copies");
        }
    }
    domain.forge.offers(party, chats.as_slice(), wall)
}

/// Read the live and retained work of an admitted copy document.
#[must_use]
pub fn started(
    domain: &Copies<'_>,
    copy: &forge::CopyRecord,
    project: u32,
    holder: u64,
    party: u64,
) -> Box<[forge::CopyStartedView]> {
    work::read(domain, copy, project, holder, party)
}

#[must_use]
pub fn view(
    domain: &Copies<'_>,
    wall: Wall,
    name_bytes: u32,
    holder: &tasks::RunContext,
    party: u64,
) -> Option<Box<forge::CopyView>> {
    let copy = domain.forge.copy(holder.task)?;
    let mut view = domain.forge.copy_view(copy, holder.project, holder.root, name_bytes)?;
    view.attended = match chat_person(domain, holder.task) {
        Some(person) => domain.forge.attended(person, holder.task, wall),
        None => false,
    };
    let mut asks = List::with_capacity(2);
    if let Some(holder_ask) = ask(domain.engine, holder) {
        asks.push(holder_ask).expect("one hold on the holder");
    }
    if let Some(link) = copy.change
        && let Some(change) = domain.engine.task_context(link.task)
        && change.project == holder.project
        && let Some(change_ask) = ask(domain.engine, &change)
    {
        asks.push(change_ask).expect("one hold on the change");
    }
    view.state = state(copy, &holder.phase, !asks.is_empty());
    view.asks = asks.into_boxed();
    view.started = started(domain, copy, holder.project, holder.task, party);
    Some(Box::new(view))
}

fn ask(engine: &Engine, row: &tasks::RunContext) -> Option<forge::CopyAsk> {
    let tasks::Phase::Held { why, source, .. } = &row.phase else { return None };
    if *why == tasks::Hold::Circle {
        return None; // This hold lifts by itself when the circle breaks.
    }
    let words = match source.as_deref() {
        Some(tasks::HoldSource::Account { words, .. } | tasks::HoldSource::Wait { words }) if !words.is_empty() => {
            let text = bytes::utf8_replaced(words);
            bytes::copy_of(bytes::utf8_prefix(&text, tasks::HOLD_WORDS))
        }
        Some(_) | None => engine.task_hold_words(row.task)?,
    };
    Some(forge::CopyAsk { task: row.task, revision: row.revisions.hold, words })
}

#[must_use]
pub fn state(copy: &forge::CopyRecord, phase: &tasks::Phase, asks: bool) -> forge::CopyState {
    use forge::CopyState;
    match phase {
        tasks::Phase::Ended(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { was: tasks::Was::Closing(_), .. } => {
            return CopyState::Closed;
        }
        tasks::Phase::Active(_) | tasks::Phase::Waiting | tasks::Phase::Held { .. } => {}
    }
    if asks {
        return CopyState::AsksYou;
    }
    if let tasks::Phase::Active(tasks::Active::Running { .. }) = phase {
        return CopyState::Pairing;
    }
    let Some(change) = copy.change else { return CopyState::Paused };
    if !change.landed {
        return CopyState::Landing;
    }
    if let Some(forge::CopyDue::Replay { .. }) = copy.due {
        match copy.turn {
            Some(turn) if turn.start == copy.due => {}
            Some(_) | None => return CopyState::Landed,
        }
    }
    CopyState::Paused
}

#[must_use]
pub fn landing_waits(rule: &forge::change_way::WayRequirements) -> Box<[u8]> {
    let mut measure = Writer::measure(usize::MAX);
    write_waits(rule, &mut measure);
    let mut out = Writer::new(measure.written());
    write_waits(rule, &mut out);
    out.finish()
}

fn write_waits(rule: &forge::change_way::WayRequirements, out: &mut Writer) {
    let mut separator = b"".as_slice();
    for (required, words) in [(rule.ci, b"lands after CI".as_slice()), (rule.up_to_date, b"once up to date")] {
        if required {
            out.put(separator).expect("measured waits");
            out.put(words).expect("measured waits");
            separator = b", ";
        }
    }
    for approval in &rule.approvals {
        out.put(separator).expect("measured waits");
        out.put(b"after ").expect("measured waits");
        out.put(Decimal::of(u64::from(approval.people)).as_bytes()).expect("measured waits");
        out.put(b" approvals").expect("measured waits");
        separator = b", ";
    }
    if separator.is_empty() {
        out.put(b"lands at once").expect("measured waits");
    }
}
