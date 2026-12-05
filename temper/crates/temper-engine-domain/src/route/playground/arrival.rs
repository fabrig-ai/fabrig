//! Arrival from the starter's committed project, not from the prelude's intentions
//! (temper/docs/design/protocol/setup/playground.md, 2).
use super::{ArrivalAttempt, Domain, Env, Limits, Work, arrived, arriving, core, forge, prelude};
use alloc::boxed::Box;
use forge::playground_story::{Arrival, Name, Triaged};
use jig_domain_core::{
    documents::NoteLocation,
    reads::{Answer, ApplicationFacts, Cursor, Filter, Group, PageRow, Read, Reader},
};
use jig_domain_core_vocabulary::{notes, tasks};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain_forge_change as change;

#[derive(Debug, Hash)]
pub(super) struct Observation {
    snapshot: Snapshot,
    brief: Option<BriefRequest>,
}

impl Observation {
    pub(super) const fn new() -> Self {
        Self { snapshot: Snapshot::Unread, brief: None }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Snapshot {
    Unread,
    Checked(u64),
    Ready(u64),
}

#[derive(Debug, Hash)]
struct BriefRequest {
    landed: u64,
    main: u64,
    previous: Option<forge::Brief>,
}

// A read still owns its reply route when the attempt it read for is retired.
#[derive(Debug, Hash)]
pub(crate) struct Flight {
    request: Token,
    reply: Token,
    commit: u64,
    mark: Mark,
}

#[derive(Clone, Copy, Debug, Hash)]
enum Mark {
    Now { role: u64 },
    Need { goal: u64 },
}

pub(super) fn advance(domain: &mut Domain, env: &Env<Limits>) -> bool {
    let Some(attempt) = arriving(domain) else { return false };
    // The caller has no writes in its open decision. The header also fences
    // changes sealed by earlier decisions but not yet confirmed by the store.
    let commit = domain.commit_position();
    if domain.playground_arrival_read.is_some() || domain.deployment().commits != commit {
        return false;
    }
    let story = &domain.forge.playground_config().expect("arrival has a story").story;
    let marks = &story.arrival;
    let Some(home) = story_home(domain, attempt) else { return false };
    if !landed(domain, attempt, home, &marks.landed) {
        return false;
    }
    let observation = &domain.playground_history.as_ref().expect("arriving history").observation;
    let brief = domain.forge.person_brief(attempt.party, attempt.project);
    let saved = match brief {
        Some(row) => row.brief.as_ref(),
        None => None,
    };
    let refresh = if marks.brief {
        match &observation.brief {
            Some(asked) => {
                let Some(saved) = saved else { return false };
                if saved.main < asked.main || saved.landed < asked.landed || Some(saved) == asked.previous.as_ref() {
                    return false;
                }
                false
            }
            None => {
                if let Some(brief) = brief
                    && brief.running.is_some()
                {
                    return false;
                }
                true
            }
        }
    } else {
        false
    };
    // Start the brief on the stable part of the snapshot. Its report may take
    // longer than the in-flight marks take to appear, and those marks must
    // still be true when the attempt arrives.
    if !refresh && !in_flight(domain, env, attempt, home, marks) {
        return false;
    }
    let triager = match &marks.triager {
        Some(name) => {
            let Some(role) = attempt.task(name) else { return false };
            if domain.forge.project_triager(attempt.project) != Some(&forge::settings::AreaOwner::Task(role)) {
                return false;
            }
            Some(role)
        }
        None => None,
    };
    let request = attempt.request;
    let project = attempt.project;
    if observation.snapshot == Snapshot::Ready(commit) {
        if refresh {
            let (landed, main) = domain.forge.project_landing_totals(project);
            let asked = BriefRequest { landed, main, previous: saved.cloned() };
            domain.playground_history.as_mut().expect("arriving history").observation.brief = Some(asked);
            prelude::refresh(domain, project);
        } else {
            arrived(domain, request);
        }
        return true;
    }
    if observation.snapshot == Snapshot::Checked(commit) {
        return false;
    }
    domain.playground_history.as_mut().expect("arriving history").observation.snapshot = Snapshot::Checked(commit);
    if let Some(role) = triager {
        issue(domain, Mark::Now { role }, None);
    } else {
        need(domain);
    }
    true
}

fn issue(domain: &mut Domain, mark: Mark, from: Option<Cursor>) {
    let attempt = arriving(domain).expect("an arrived read belongs to a live attempt");
    let (request, project, party) = (attempt.request, attempt.project, attempt.party);
    let reply = domain.fresh_part();
    let reader = Reader::Application { reply: ReplyTo::new(reply), party };
    let read = match mark {
        Mark::Now { role } => Read::ScopedNotes {
            scope: notes::Scope::Goal { project, goal: role },
            description: Some(Box::from(b"now".as_slice())),
            from,
        },
        Mark::Need { .. } => {
            Read::Inbox { group: Group::Needs, filter: Filter { project: Some(project), goal: None }, from }
        }
    };
    domain.playground_arrival_read = Some(Flight { request, reply, commit: domain.commit_position(), mark });
    domain.work.push(Work::Engine(core::Event::Party(core::engine::party::In::Read { reader, read })));
}

fn need(domain: &mut Domain) {
    let attempt = arriving(domain).expect("arrival is live");
    let marks = &domain.forge.playground_config().expect("arrival has a story").story.arrival;
    if let Some(name) = &marks.question {
        if let Some(goal) = attempt.task(name) {
            issue(domain, Mark::Need { goal }, None);
        }
    } else {
        ready(domain);
    }
}

fn ready(domain: &mut Domain) {
    let commit = domain.commit_position();
    domain.playground_history.as_mut().expect("arriving history").observation.snapshot = Snapshot::Ready(commit);
}

pub(crate) fn waiting(domain: &Domain, reply: Token) -> bool {
    if let Some(read) = &domain.playground_arrival_read { read.reply == reply } else { false }
}

pub(crate) fn answered(domain: &mut Domain, answer: Answer, facts: Option<Box<ApplicationFacts>>) {
    let flight = domain.playground_arrival_read.take().expect("the reply names the pending read");
    let Some(attempt) = arriving(domain) else { return };
    if attempt.request != flight.request
        || domain.commit_position() != flight.commit
        || domain.deployment().commits != flight.commit
    {
        return;
    }
    match flight.mark {
        Mark::Now { role } => {
            if let Answer::Page(page) = answer {
                for row in &page.rows {
                    if let PageRow::Note(note) = row
                        && note.scope == (NoteLocation::Goal { project: attempt.project, task: role })
                        && note.description.bytes.as_ref() == b"now"
                    {
                        need(domain);
                        return;
                    }
                }
                if let Some(next) = page.next {
                    issue(domain, flight.mark, Some(next));
                }
            }
        }
        Mark::Need { goal } => {
            if let Some(ApplicationFacts::ProjectNeeds(needs)) = facts.as_deref() {
                for need in needs {
                    if need.asker == Some(goal) && need.entry.project == attempt.project {
                        ready(domain);
                        return;
                    }
                }
            }
        }
    }
}

pub(super) fn story_home<'a>(domain: &'a Domain, attempt: &ArrivalAttempt) -> Option<&'a forge::Repository> {
    let story = &domain.forge.playground_config()?.story;
    let home = domain.forge.home(attempt.project)?;
    if home.provider.forge == attempt.forge
        && home.owner == story.owner
        && home.name == story.name
        && home.landing == story.landing
    {
        Some(home)
    } else {
        None
    }
}

pub(super) fn landed(domain: &Domain, attempt: &ArrivalAttempt, home: &forge::Repository, names: &[Name]) -> bool {
    for name in names {
        let Some(task) = attempt.task(name) else { return false };
        let Some(log) = domain.forge.landing_log(home.provider) else { return false };
        if !landed_on(log, &home.landing, task) {
            return false;
        }
    }
    true
}

fn landed_on(log: &forge::LandingLog, home: &[u8], task: u64) -> bool {
    for landing in &log.landings {
        if landing.branch.as_ref() != home {
            continue;
        }
        for change in &landing.changes {
            if change.task == task || change.goal == Some(task) || piece(change.work.as_ref(), task) {
                return true;
            }
        }
    }
    // A landing at a commit already logged on another branch still has its own main capture.
    if let Some(main) = &log.recent_main
        && main.branch.as_ref() == home
    {
        for change in &main.changes {
            if change.task == task || piece(change.work.as_ref(), task) {
                return true;
            }
        }
    }
    false
}

fn piece(work: Option<&forge::WorkLanding>, task: u64) -> bool {
    if let Some(work) = work { work.piece.task == task } else { false }
}

fn in_flight(
    domain: &Domain,
    env: &Env<Limits>,
    attempt: &ArrivalAttempt,
    home: &forge::Repository,
    marks: &Arrival,
) -> bool {
    if let Some(mark) = &marks.checking {
        let Some(role) = attempt.task(&mark.role) else { return false };
        if !checking(domain, env, home, role, mark) {
            return false;
        }
    }
    if let Some(name) = &marks.landing {
        let Some(task) = attempt.task(name) else { return false };
        let Some(row) = domain.forge.change(task) else { return false };
        if row.repository != home.provider || row.base != home.landing || row.terminal() || row.ending.is_some() {
            return false;
        }
        if let change::State::Held { .. } = row.change.state {
            return false;
        }
        // A stock land offer checks the handed head before it takes its turn.
        return domain.forge.change_landing_in_flight(task) || pending_ci(domain, env, home.project, task);
    }
    true
}

fn checking(domain: &Domain, env: &Env<Limits>, home: &forge::Repository, role: u64, mark: &Triaged) -> bool {
    for (&task, row) in domain.forge.changes() {
        if row.repository != home.provider || row.base != home.landing || row.title != mark.title || row.terminal() {
            continue;
        }
        let Some(context) = domain.forge.procedure_context(task) else { continue };
        if context.project == home.project
            && context.requester == tasks::Party::Task(role)
            && pending_ci(domain, env, home.project, task)
        {
            return true;
        }
    }
    false
}

fn pending_ci(domain: &Domain, env: &Env<Limits>, project: u32, task: u64) -> bool {
    let Some(panel) = domain.forge.panel(task, super::ApplicationScope::Project(project), env.wall, &env.limits.forge)
    else {
        return false;
    };
    panel.hold.is_none() && panel.ci_required && panel.ci == change::Status::Pending
}
