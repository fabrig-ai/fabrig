//! Arrival from the starter's committed project, not from the prelude's intentions
//! (temper/docs/design/protocol/setup/playground.md, 2).
use super::ArrivalAttempt;
use alloc::boxed::Box;
use forge::playground_story::{Arrival, Name, Triaged};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::{
    documents::NoteLocation,
    reads::{Answer, ApplicationFacts, Cursor, Filter, Group, PageRow, Read, Reader},
};
use jig_domain_core_vocabulary::{notes, people, tasks};
use skein_lib::{ReplyTo, Token, Wall};
use temper_engine_domain_forge as forge;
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
pub struct Flight {
    request: Token,
    reply: Token,
    commit: u64,
    mark: Mark,
}

#[derive(Clone, Copy, Debug, Hash)]
pub enum Mark {
    Now { role: u64 },
    Need { goal: u64 },
}

#[derive(Debug)]
pub enum Advance {
    Wait,
    Refresh,
    Arrived,
    Check(Option<Mark>),
}

impl Observation {
    pub(super) fn advance(
        &mut self,
        attempt: &ArrivalAttempt,
        forge: &forge::Domain,
        now: Wall,
        limits: &forge::Limits,
        commit: u64,
    ) -> Advance {
        let story = &forge.playground_config().expect("arrival has a story").story;
        let marks = &story.arrival;
        let Some(home) = story_home(forge, attempt.project, attempt.forge) else { return Advance::Wait };
        if !landed(forge, attempt, home, &marks.landed) {
            return Advance::Wait;
        }
        let brief = forge.person_brief(attempt.party, attempt.project);
        let saved = match brief {
            Some(row) => row.brief.as_ref(),
            None => None,
        };
        let refresh = if marks.brief {
            match &self.brief {
                Some(asked) => {
                    let Some(saved) = saved else { return Advance::Wait };
                    if saved.main < asked.main || saved.landed < asked.landed || Some(saved) == asked.previous.as_ref()
                    {
                        return Advance::Wait;
                    }
                    false
                }
                None => {
                    if let Some(brief) = brief
                        && brief.running.is_some()
                    {
                        return Advance::Wait;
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
        if !refresh && !in_flight(forge, now, limits, attempt, home, marks) {
            return Advance::Wait;
        }
        let triager = match &marks.triager {
            Some(name) => {
                let Some(role) = attempt.task(name) else { return Advance::Wait };
                if forge.project_triager(attempt.project) != Some(&forge::settings::AreaOwner::Task(role)) {
                    return Advance::Wait;
                }
                Some(Mark::Now { role })
            }
            None => None,
        };
        if self.snapshot == Snapshot::Ready(commit) {
            if refresh {
                let (landed, main) = forge.project_landing_totals(attempt.project);
                self.brief = Some(BriefRequest { landed, main, previous: saved.cloned() });
                return Advance::Refresh;
            }
            return Advance::Arrived;
        }
        if self.snapshot == Snapshot::Checked(commit) {
            return Advance::Wait;
        }
        self.snapshot = Snapshot::Checked(commit);
        Advance::Check(triager)
    }

    pub(super) fn ready(&mut self, commit: u64) {
        self.snapshot = Snapshot::Ready(commit);
    }
}

#[derive(Debug)]
#[expect(clippy::large_enum_variant, reason = "pass the page cursor to the next read without an allocation")]
pub enum Seen {
    Wait,
    ReadNext { mark: Mark, from: Cursor },
    Now,
    Need,
}

impl Flight {
    #[must_use]
    pub fn issue(
        attempt: &ArrivalAttempt,
        reply: Token,
        commit: u64,
        mark: Mark,
        from: Option<Cursor>,
    ) -> (Self, Reader, Read) {
        let (request, project, party) = (attempt.request, attempt.project, attempt.party);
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
        (Self { request, reply, commit, mark }, reader, read)
    }

    #[must_use]
    pub fn waiting(&self, reply: Token) -> bool {
        self.reply == reply
    }

    #[must_use]
    pub fn answered(
        self,
        attempt: &ArrivalAttempt,
        commit: u64,
        written: u64,
        answer: Answer,
        facts: Option<&ApplicationFacts>,
        forge: &forge::Domain,
    ) -> Seen {
        if attempt.request != self.request || commit != self.commit || written != self.commit {
            return Seen::Wait;
        }
        match self.mark {
            Mark::Now { role } => {
                if let Answer::Page(page) = answer {
                    for row in &page.rows {
                        if let PageRow::Note(note) = row
                            && note.scope == (NoteLocation::Goal { project: attempt.project, task: role })
                            && note.description.bytes.as_ref() == b"now"
                        {
                            return Seen::Now;
                        }
                    }
                    if let Some(from) = page.next {
                        return Seen::ReadNext { mark: self.mark, from };
                    }
                }
            }
            Mark::Need { goal } => {
                if let Some(ApplicationFacts::ProjectNeeds(needs)) = facts {
                    for need in needs {
                        if need.entry.project == attempt.project
                            && need.entry.kind == people::EntryKind::PersonTask
                            && forge.is_card_for(goal, need.entry.task)
                        {
                            return Seen::Need;
                        }
                    }
                }
            }
        }
        Seen::Wait
    }
}

pub(super) fn story_home(forge: &forge::Domain, project: u32, number: u16) -> Option<&forge::Repository> {
    let story = &forge.playground_config()?.story;
    let home = forge.home(project)?;
    if home.provider.forge == number
        && home.owner == story.owner
        && home.name == story.name
        && home.landing == story.landing
    {
        Some(home)
    } else {
        None
    }
}

pub(super) fn landed(
    forge: &forge::Domain,
    attempt: &ArrivalAttempt,
    home: &forge::Repository,
    names: &[Name],
) -> bool {
    for name in names {
        let Some(task) = attempt.task(name) else { return false };
        let Some(log) = forge.landing_log(home.provider) else { return false };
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
    forge: &forge::Domain,
    now: Wall,
    limits: &forge::Limits,
    attempt: &ArrivalAttempt,
    home: &forge::Repository,
    marks: &Arrival,
) -> bool {
    if let Some(mark) = &marks.checking {
        let Some(role) = attempt.task(&mark.role) else { return false };
        if !checking(forge, now, limits, home, role, mark) {
            return false;
        }
    }
    if let Some(name) = &marks.landing {
        let Some(task) = attempt.task(name) else { return false };
        let Some(row) = forge.change(task) else { return false };
        if row.repository != home.provider || row.base != home.landing || row.terminal() || row.ending.is_some() {
            return false;
        }
        if let change::State::Held { .. } = row.change.state {
            return false;
        }
        // A stock land offer checks the handed head before it takes its turn.
        return forge.change_landing_in_flight(task) || pending_ci(forge, now, limits, home.project, task);
    }
    true
}

fn checking(
    forge: &forge::Domain,
    now: Wall,
    limits: &forge::Limits,
    home: &forge::Repository,
    role: u64,
    mark: &Triaged,
) -> bool {
    for (&task, row) in forge.changes() {
        if row.repository != home.provider || row.base != home.landing || row.title != mark.title || row.terminal() {
            continue;
        }
        let Some(context) = forge.procedure_context(task) else { continue };
        if context.project == home.project
            && context.requester == tasks::Party::Task(role)
            && pending_ci(forge, now, limits, home.project, task)
        {
            return true;
        }
    }
    false
}

fn pending_ci(forge: &forge::Domain, now: Wall, limits: &forge::Limits, project: u32, task: u64) -> bool {
    let Some(panel) = forge.panel(task, ApplicationScope::Project(project), now, limits) else {
        return false;
    };
    panel.hold.is_none() && panel.ci_required && panel.ci == change::Status::Pending
}
