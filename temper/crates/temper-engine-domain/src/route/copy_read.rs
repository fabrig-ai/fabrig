//! A holder's readable copy (temper/docs/design/domain/copies/README.md, 6; offers.md, 7).
use super::{Domain, Limits, forge, people, tasks};
use alloc::boxed::Box;
use skein_lib::{Decimal, Env, List, Wall, Writer, bytes};
use temper_engine_domain_ways::work::{change, offers::exits};
use temper_protocol_temper_dir::{ExitKind, Take};

pub(super) fn read(
    domain: &Domain,
    env: &Env<Limits>,
    sign_in: u64,
    scope: people::ApplicationScope,
    task: u64,
) -> Option<Box<forge::CopyView>> {
    let party = super::kinds::read_party(domain, env, sign_in)?;
    document(domain, env, scope, task, party).ok()?
}

pub(super) fn document(
    domain: &Domain,
    env: &Env<Limits>,
    scope: people::ApplicationScope,
    task: u64,
    party: u64,
) -> Result<Option<Box<forge::CopyView>>, jig_domain_views::End> {
    use jig_domain_views::End;
    let holder = domain.tasks().task(task).ok_or(End::Gone)?;
    match scope {
        people::ApplicationScope::Project(project) if project == holder.project => {}
        people::ApplicationScope::Deployment => {}
        people::ApplicationScope::Own | people::ApplicationScope::Project(_) => return Err(End::NotAllowed),
    }
    if !domain.core().open_project(holder.project) || super::kinds::read_role(domain, party, holder.project).is_none() {
        return Err(End::NotAllowed);
    }
    Ok(view(domain, env, holder))
}

pub(super) fn chat_person(domain: &Domain, task: u64) -> Option<u64> {
    let row = domain.tasks().task(task)?;
    if !row.flags.conversation || !domain.core().open_project(row.project) {
        return None;
    }
    match row.phase {
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => return None,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => {}
    }
    match row.requester {
        tasks::Party::Person(person) => Some(person),
        tasks::Party::Task(_) | tasks::Party::Deployment { .. } => None,
    }
}

pub(super) fn offers(domain: &Domain, wall: Wall, party: u64) -> forge::Offers {
    let copies = domain.forge.copy_tasks();
    let mut chats = List::with_capacity(u32::try_from(copies.len()).expect("bounded copy count"));
    for chat in copies {
        if chat_person(domain, chat) == Some(party) {
            chats.push(chat).expect("a subset of the forge's copies");
        }
    }
    domain.forge.offers(party, chats.as_slice(), wall)
}

fn view(domain: &Domain, env: &Env<Limits>, holder: &tasks::TaskRecord) -> Option<Box<forge::CopyView>> {
    let copy = domain.forge.copy(holder.number)?;
    let mut view = domain.forge.copy_view(copy, holder.project, holder.root, env.limits.forge.name_bytes)?;
    view.attended = match chat_person(domain, holder.number) {
        Some(person) => domain.forge.attended(person, holder.number, env.wall),
        None => false,
    };
    view.exits = read_exits(domain, holder.project);
    if let Some(offer) = &mut view.offer
        && offer.way.is_none()
        && offer.prompt.is_none()
        && let Some(text) = super::land_offer::legacy_change_text(domain, holder)
        && let Some(context) = domain.tasks().run_context(holder.number)
        && let Some(recorded) = change::read(domain.core(), &context, text, None, domain.forge.charters().review)
    {
        offer.prompt = Some(landing_waits(&recorded.way.landing));
    }
    let mut asks = List::with_capacity(2);
    if let Some(holder_ask) = ask(domain.tasks(), holder) {
        asks.push(holder_ask).expect("one hold on the holder");
    }
    if let Some(link) = copy.change
        && let Some(change) = domain.tasks().task(link.task)
        && change.project == holder.project
        && let Some(change_ask) = ask(domain.tasks(), change)
    {
        asks.push(change_ask).expect("one hold on the change");
    }
    view.state = state(copy, &holder.phase, !asks.is_empty());
    view.asks = asks.into_boxed();
    view.started = started(domain, copy);
    Some(Box::new(view))
}

fn started(domain: &Domain, copy: &forge::CopyRecord) -> Box<[forge::CopyStartedView]> {
    let mut rows = List::with_capacity(forge::COPY_OFFER_HISTORY.saturating_add(forge::COPY_EXIT_LIMIT));
    for old in &copy.older_offers {
        if let Some(start) = copy.milestone_start(old.number) {
            rows.push(starting_view(start)).expect("bounded offer history");
        } else if let Some(task) = old.started
            && let Some(way) = &old.way
        {
            rows.push(started_view(domain, old.number, way, task)).expect("bounded offer history");
        }
    }
    for entry in &copy.offers {
        let offer = &entry.offer;
        if let Some(start) = copy.milestone_start(offer.number) {
            rows.push(starting_view(start)).expect("bounded exits");
        } else if let Some(task) = offer.state.started()
            && let Some(way) = &offer.way
        {
            rows.push(started_view(domain, offer.number, way, task)).expect("bounded exits");
        }
    }
    rows.into_boxed()
}

fn starting_view(start: &forge::MilestoneStart) -> forge::CopyStartedView {
    forge::CopyStartedView {
        offer: start.offer,
        task: start.milestone,
        way: start.way.clone(),
        state: b"starting".as_slice().into(),
    }
}

fn started_view(domain: &Domain, offer: u32, way: &[u8], task: u64) -> forge::CopyStartedView {
    let state = started_state(domain, task);
    forge::CopyStartedView { offer, task, way: way.into(), state: state.into() }
}

fn started_state(domain: &Domain, task: u64) -> &'static [u8] {
    let Some(row) = domain.tasks().task(task) else {
        return match domain.tasks().stub(task) {
            Some(stub) => match stub.phase {
                tasks::Status::Done => b"landed",
                tasks::Status::Failed => b"failed",
                tasks::Status::Cancelled => b"cancelled",
            },
            None => b"ended",
        };
    };
    match &row.phase {
        tasks::Phase::Ended(ending) => {
            return match ending {
                tasks::Ending::Done(_) => b"landed",
                tasks::Ending::Failed { .. } => b"failed",
                tasks::Ending::Cancelled { .. } => b"cancelled",
            };
        }
        tasks::Phase::Held { .. } => return b"asks you",
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) => {}
    }
    if !row.waiting_on.is_empty() {
        return b"waiting";
    }
    if let Some(change) = domain.forge.change(task) {
        if let super::forge_change::State::Gating { .. } = &change.change.state {
            return b"in review";
        }
        return b"landing";
    }
    b"working"
}

fn read_exits(domain: &Domain, project: u32) -> Box<[forge::CopyExitView]> {
    let Ok(catalogue) = super::work::catalog(domain, project) else { return Box::default() };
    let Ok(exits) = exits(&catalogue) else { return Box::default() };
    let mut view = List::with_capacity(u32::try_from(exits.len()).expect("bounded exits"));
    for exit in exits {
        let kind = match exit.kind {
            ExitKind::Landing => forge::CopyExitKind::Landing,
            ExitKind::Delegate => forge::CopyExitKind::Delegate,
        };
        let mut takes = List::with_capacity(4);
        for take in exit.takes {
            let take = match take {
                Take::Diff => forge::CopyExitTake::Diff,
                Take::Branch => forge::CopyExitTake::Branch,
                Take::Words => forge::CopyExitTake::Words,
                Take::Documents => forge::CopyExitTake::Documents,
            };
            takes.push(take).expect("one of four inputs");
        }
        view.push(forge::CopyExitView {
            name: exit.name,
            kind,
            headline: exit.headline,
            line: exit.line,
            takes: takes.into_boxed(),
        })
        .expect("one row per exit");
    }
    view.into_boxed()
}

fn ask(domain: &tasks::Domain, row: &tasks::TaskRecord) -> Option<forge::CopyAsk> {
    let tasks::Phase::Held { why, source, .. } = &row.phase else { return None };
    if *why == tasks::Hold::Circle {
        return None; // This hold lifts by itself when the circle breaks.
    }
    let words = match source.as_deref() {
        Some(tasks::HoldSource::Account { words, .. } | tasks::HoldSource::Wait { words }) if !words.is_empty() => {
            let text = bytes::utf8_replaced(words);
            bytes::copy_of(bytes::utf8_prefix(&text, tasks::HOLD_WORDS))
        }
        Some(_) | None => tasks::hold_words(Some(domain), row)?.bytes,
    };
    Some(forge::CopyAsk { task: row.number, revision: row.revisions.hold, words })
}

fn state(copy: &forge::CopyRecord, phase: &tasks::Phase, asks: bool) -> forge::CopyState {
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

fn landing_waits(rule: &forge::change_way::WayRequirements) -> Box<[u8]> {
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

#[cfg(test)]
mod tests;
