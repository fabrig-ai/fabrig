//! Finished task and tree watches reuse the bounded durable task load (client/domain/contract/watches.md, 1.2).
use crate::ended_groups::{Key, Marks};
use crate::engine::store as engine_store;
use crate::{
    Core, Limits, Output, PartAsk, PartInputs,
    documents::{self, Document, Missing, Proposer, Subject, TaskQuery, Touch, summary::Snapshot},
    reads::{Answer, Destination, EndedValue, Pending, Range, Row, Scope, rows},
};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::PartKind;
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::{Deadlines, Duration, Env, Id, List, Map, Queue, Set, Slab, Time, Token};

use super::application_watch::TaskWatches;

// Paced snapshots use the core's monotonic clock (jig/docs/design/domain/engine/views.md, 7).
const SUMMARY_PACE: Duration = Duration::from_secs(2);

/// The core's watched subjects and last-reported facts (jig/docs/design/domain/engine/state.md, 2).
#[derive(Hash, Debug)]
pub(crate) struct Watches {
    /// Subjects owned by the parent; the child echoes each watch token.
    view_names: Slab<WatchedSubject>,
    changed_views: Set<Id<WatchedSubject>>,
    summary_projects: Map<u32, Id<WatchedSubject>>,
    summary_pace: Deadlines<Id<WatchedSubject>>,
    // Decision scratch, not retained through the pace. A decision can replace live tasks.
    summary_touches: Map<(Id<WatchedSubject>, u64), ()>,
    summary_makings: u64,
    application_tasks: TaskWatches,
    watch_marks: Set<Token>,
    document_signers: Map<(u16, u32), Box<[u64]>>,
    part_slot_waiting: bool,
    ended_groups: Marks,
    settings_holders: u32,
    task_capacity_mark: u64,
    told_sole_owner: Option<u64>,
}

impl Watches {
    pub(crate) fn new(limits: &Limits) -> Self {
        Self {
            view_names: Slab::with_capacity(limits.views.watchers),
            changed_views: Set::with_capacity(limits.views.watchers),
            summary_projects: Map::with_capacity(limits.views.watchers),
            summary_pace: Deadlines::with_capacity(limits.views.watchers),
            summary_touches: Map::uncapped(),
            summary_makings: 0,
            application_tasks: TaskWatches::new(limits.tasks.tasks),
            watch_marks: Set::with_capacity(limits.views.watchers),
            document_signers: Map::with_capacity(
                limits.connectors.checked_mul(limits.authority.projects).expect("bounded connector project pairs"),
            ),
            part_slot_waiting: false,
            ended_groups: Marks::new(limits.tasks.tasks),
            settings_holders: 0,
            task_capacity_mark: 0,
            told_sole_owner: None,
        }
    }

    pub(crate) fn subjects(&self) -> &Slab<WatchedSubject> {
        &self.view_names
    }

    pub(crate) fn subject(&self, name: Id<WatchedSubject>) -> Option<&Subject> {
        Some(&self.view_names.get(name)?.subject)
    }

    fn named_subject(&self, subject: &Subject) -> Option<Id<WatchedSubject>> {
        for (name, bound) in &self.view_names {
            // Iteration includes slots retired in this pass.
            if bound.watchers != 0 && &bound.subject == subject {
                return Some(name);
            }
        }
        None
    }

    pub(crate) fn bind_subject(&mut self, subject: Subject) -> Result<Id<WatchedSubject>, Subject> {
        if let Some(name) = self.named_subject(&subject) {
            let shared = self.view_names.get_mut(name).expect("shared watched subject");
            shared.watchers = shared.watchers.checked_add(1).expect("bounded subject watchers");
            Ok(name)
        } else if self.view_names.is_full() {
            Err(subject)
        } else {
            let project = if let Subject::Summary { project } = subject { Some(project) } else { None };
            let name = self
                .view_names
                .insert(WatchedSubject { subject, watchers: 1, snapshot: None })
                .expect("admitted watched subject");
            if let Some(project) = project {
                let previous = self.summary_projects.insert(project, name).expect("bounded summary subjects");
                assert!(previous.is_none(), "one subject per project summary");
            }
            Ok(name)
        }
    }

    pub(crate) fn release_subject(&mut self, name: Id<WatchedSubject>) {
        let Some(subject) = self.view_names.get_mut(name) else { return };
        subject.watchers = subject.watchers.checked_sub(1).expect("an ending watch owns its subject");
        if subject.watchers == 0 {
            if let Subject::Summary { project } = subject.subject {
                let bound = self.summary_projects.remove(&project);
                assert!(bound == Some(name), "the project indexes its bound summary");
                self.summary_pace.cancel(name);
                subject.snapshot = None;
            }
            let _changed = self.changed_views.remove(&name);
            self.view_names.retire(name);
        }
    }

    pub(crate) fn summaries_watched(&self) -> bool {
        !self.summary_projects.is_empty()
    }

    pub(crate) fn touch_summary(&mut self, project: u32, task: u64) {
        let Some(&name) = self.summary_projects.get(&project) else { return };
        let _previous = self.summary_touches.insert((name, task), ()).expect("decision summary touches");
    }

    pub(crate) fn take_summary_touches(&mut self) -> Map<(Id<WatchedSubject>, u64), ()> {
        core::mem::replace(&mut self.summary_touches, Map::uncapped())
    }

    pub(crate) fn summary(&self, name: Id<WatchedSubject>) -> Option<&Snapshot> {
        self.view_names.get(name)?.snapshot.as_deref()
    }

    pub(crate) fn keep_summary(&mut self, name: Id<WatchedSubject>, snapshot: Snapshot) {
        self.view_names.get_mut(name).expect("bound summary subject").snapshot = Some(Box::new(snapshot));
        self.summary_makings = self.summary_makings.checked_add(1).expect("summary making count");
    }

    pub(crate) fn summary_makings(&self) -> u64 {
        self.summary_makings
    }

    pub(crate) fn request_summary(&mut self, name: Id<WatchedSubject>, now: Time) {
        let Some(snapshot) = self.summary(name) else { return };
        let at = snapshot.made.saturating_add(SUMMARY_PACE);
        if now < at {
            self.summary_pace.arm(name, at).expect("one pace deadline per watched summary");
        } else {
            self.summary_pace.cancel(name);
            self.mark_subject(name);
        }
    }

    pub(crate) fn summary_deadline(&self) -> Option<Time> {
        self.summary_pace.next()
    }

    pub(crate) fn release_summary_pace(&mut self, now: Time) {
        for _ in 0..self.summary_pace.len() {
            let Some(name) = self.summary_pace.expire(now) else { break };
            self.mark_subject(name);
        }
    }

    pub(crate) fn reclaim(&mut self) {
        self.view_names.reclaim();
    }

    pub(crate) fn mark_task_output(&mut self, task: u64) {
        if let Some(name) = self.named_subject(&Subject::Task { task }) {
            self.mark_subject(name);
        }
    }

    pub(crate) fn mark_run(&mut self, task: u64) {
        if let Some(name) = self.named_subject(&Subject::Run { task }) {
            self.mark_subject(name);
        }
    }

    pub(crate) fn mark_subject(&mut self, name: Id<WatchedSubject>) {
        let _new = self.changed_views.insert(name).expect("bounded watched subject marks");
    }

    pub(crate) fn mark_watch(&mut self, watcher: Token) {
        let _new = self.watch_marks.insert(watcher).expect("bounded watch marks");
    }

    pub(crate) fn unmark_watch(&mut self, watcher: Token) {
        let _marked = self.watch_marks.remove(&watcher);
    }

    #[cfg(test)]
    pub(crate) fn subject_marks(&self) -> &Set<Id<WatchedSubject>> {
        &self.changed_views
    }

    #[cfg(test)]
    pub(crate) fn unmark_subject(&mut self, name: Id<WatchedSubject>) {
        let _marked = self.changed_views.remove(&name);
    }

    pub(crate) fn marks_owed(&self) -> bool {
        !self.changed_views.is_empty() || !self.watch_marks.is_empty() || !self.summary_touches.is_empty()
    }

    pub(crate) fn take_marks(&mut self, bound: u32) -> (Set<Id<WatchedSubject>>, Set<Token>) {
        (
            core::mem::replace(&mut self.changed_views, Set::with_capacity(bound)),
            core::mem::replace(&mut self.watch_marks, Set::with_capacity(bound)),
        )
    }

    pub(crate) fn application(&self) -> &TaskWatches {
        &self.application_tasks
    }

    pub(crate) fn application_mut(&mut self) -> &mut TaskWatches {
        &mut self.application_tasks
    }

    pub(crate) fn signers(&self) -> &Map<(u16, u32), Box<[u64]>> {
        &self.document_signers
    }

    pub(crate) fn replace_signers(&mut self, connector: u16, project: u32, persons: Box<[u64]>) -> bool {
        let key = (connector, project);
        if persons.is_empty() {
            self.document_signers.remove(&key).is_some()
        } else if self.document_signers.get(&key) == Some(&persons) {
            false
        } else {
            let _previous =
                self.document_signers.insert(key, persons).expect("one set per known connector and project");
            true
        }
    }

    pub(crate) fn remove_signers(&mut self, connector: u16, project: u32) {
        drop(self.document_signers.remove(&(connector, project)));
    }

    pub(crate) fn wait_for_part_slot(&mut self) {
        self.part_slot_waiting = true;
    }

    pub(crate) fn take_part_slot_wait(&mut self) -> bool {
        core::mem::replace(&mut self.part_slot_waiting, false)
    }

    pub(crate) fn ended_mark(&self, query: &TaskQuery) -> u64 {
        self.ended_groups.query(query)
    }

    pub(crate) fn restart_ended_groups(&mut self, commits: u64) {
        self.ended_groups.restart(commits);
    }

    pub(crate) fn take_ended_change(&mut self) -> bool {
        self.ended_groups.take_changed()
    }

    pub(crate) fn mark_ended_group(&mut self, key: Key, position: u64) {
        let mut before = List::with_capacity(self.view_names.len());
        for (name, watched) in &self.view_names {
            if let Subject::Query { query } = &watched.subject {
                before.push((name, self.ended_groups.query(query))).expect("one mark per subject");
            }
        }
        self.ended_groups.put(key, position);
        for (name, old) in before.into_boxed() {
            let Subject::Query { query } = self.subject(name).expect("watched query") else {
                unreachable!("query mark")
            };
            if self.ended_groups.query(query) > old {
                self.mark_subject(name);
            }
        }
    }

    pub(crate) fn touch_part_queries(&mut self, row: &tasks::TaskRecord, kinds: &[PartKind], input: PartInput) {
        for (name, watched) in &self.view_names {
            let Subject::Query { query } = &watched.subject else { continue };
            if documents::task_query::may_touch(query, row) && input.affects(&query.parts, kinds) {
                let _new = self.changed_views.insert(name).expect("bounded part input marks");
            }
        }
    }

    pub(crate) fn settings_holders_changed(&mut self, holders: u32) -> bool {
        if holders == self.settings_holders {
            return false;
        }
        self.settings_holders = holders;
        true
    }

    pub(crate) fn task_capacity_changed(&mut self, mark: u64) -> bool {
        if mark == self.task_capacity_mark && mark != u64::MAX {
            return false;
        }
        self.task_capacity_mark = mark;
        true
    }

    pub(crate) fn remember_sole_owner(&mut self, person: Option<u64>, starting: bool) -> bool {
        if !starting && person == self.told_sole_owner {
            return false;
        }
        self.told_sole_owner = person;
        true
    }

    /// A rate changes only documents that carry its holder's account facts (domain/accounts-lists.md, 1).
    pub(crate) fn touch_account_rate(&mut self, holder: jig_domain_accounts::Holder) {
        for (name, watched) in &self.view_names {
            if watched.watchers == 0 {
                continue;
            }
            let subject = &watched.subject;
            let shown = match holder {
                jig_domain_accounts::Holder::Party(party) => {
                    *subject != Subject::Deployment && subject.touched_by(Touch::AccountLines(Some(party)))
                }
                jig_domain_accounts::Holder::Deployment => *subject == Subject::Deployment,
            };
            if shown {
                let _new = self.changed_views.insert(name).expect("bounded watched marks");
            }
        }
    }

    pub(crate) fn touch_run_waits(&mut self, tasks: &tasks::Domain) {
        self.application_tasks.touch_run_waits(tasks);
        for (name, watched) in &self.view_names {
            if watched.watchers == 0 {
                continue;
            }
            let Subject::Task { task } = &watched.subject else { continue };
            let Some(row) = tasks.task(*task) else { continue };
            if let tasks::Executor::Agent { .. } | tasks::Executor::Job { .. } = row.executor()
                && let tasks::Phase::Active(tasks::Active::Due | tasks::Active::Preparing) = row.phase
            {
                let _new = self.changed_views.insert(name).expect("bounded watched marks");
            }
        }
    }

    pub(crate) fn touch_views(&mut self, touch: Touch) {
        for (name, watched) in &self.view_names {
            if watched.watchers == 0 {
                continue;
            }
            if watched.subject.touched_by(touch) {
                let _new = self.changed_views.insert(name).expect("bounded watched marks");
            }
        }
    }

    /// Role, policy and funding facts govern offers on every project object.
    pub(crate) fn touch_project_objects(&mut self, domain: &tasks::Domain, project: u32) {
        for (name, watched) in &self.view_names {
            if watched.watchers == 0 {
                continue;
            }
            let subject = &watched.subject;
            let touched = match subject {
                Subject::Project { project: owned } => *owned == project,
                // Store-only note names do not retain their scope in this core.
                Subject::Query { query } => query.project == Some(project),
                Subject::Note { .. } => true,
                Subject::Task { task }
                | Subject::Tree { task }
                | Subject::Run { task }
                | Subject::Escalation { task }
                | Subject::Question { task, .. }
                | Subject::PersonTask { task }
                | Subject::Result { task }
                | Subject::Proposal { proposer: Proposer::Task(task), .. } => match domain.task(*task) {
                    Some(row) => row.project == project,
                    None => false,
                },
                Subject::Proposal { proposer: Proposer::Party(party), number } => {
                    match domain.person_proposal(*party, *number) {
                        Some(row) => row.project == project,
                        None => false,
                    }
                }
                Subject::Chips { tasks } => {
                    let mut touched = false;
                    for task in tasks {
                        touched |= match domain.task(*task) {
                            Some(row) => row.project == project,
                            None => false,
                        };
                    }
                    touched
                }
                Subject::Summary { .. }
                | Subject::Terminal { .. }
                | Subject::Accounts { .. }
                | Subject::Frame { .. }
                | Subject::Inbox { .. }
                | Subject::Settings
                | Subject::Deployment
                | Subject::Application { .. } => false,
            };
            if touched {
                let _new = self.changed_views.insert(name).expect("bounded watched marks");
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum PartInput {
    Notes,
    DelegateNotes,
    Records(u16),
}

impl PartInput {
    pub(crate) fn uses(self, inputs: PartInputs, connector: u16) -> bool {
        match self {
            Self::Notes => inputs.notes,
            Self::DelegateNotes => inputs.delegate_notes,
            Self::Records(owner) => inputs.records && connector == owner,
        }
    }

    pub(crate) fn affects(self, parts: &List<PartAsk>, kinds: &[PartKind]) -> bool {
        for ask in parts {
            for kind in kinds {
                if (ask.owner, ask.kind) == (kind.owner, kind.kind) && self.uses(kind.inputs, kind.connector) {
                    return true;
                }
            }
        }
        false
    }
}

pub(crate) fn start_watch(core: &mut Core, env: &Env<Limits>, watcher: Token) -> Queue<Output> {
    if !core.loads.accepts_new_read() {
        return crate::routing::view::routes::retained_made(core, env, watcher, Err(views::End::Gone));
    }
    let task = crate::routing::view::routes::retained_task(core, watcher).expect("task construction");
    let binding = core.flights.watch_binding(watcher).expect("bound construction");
    let range = Range {
        party: binding.party,
        scope: Scope::Task { task },
        after: None,
        backwards: false,
        rows: env.limits.documents.rows,
        bytes: env.limits.load_bytes,
    };
    let pending = Pending {
        destination: Destination::Watch(watcher),
        sign_in: binding.sign_in,
        party: binding.party,
        range: range.clone(),
        tasks: None,
        parts: None,
        timeline: None,
    };
    let Ok(load) = core.loads.insert_read(pending) else {
        return crate::routing::view::routes::retained_made(core, env, watcher, Err(views::End::Gone));
    };
    let mut out = Queue::uncapped();
    out.push(crate::loads::read(load, range));
    out
}

pub(super) fn watch_loaded(
    core: &mut Core,
    env: &Env<Limits>,
    load: Token,
    watcher: Token,
    result: engine_store::Answer,
) -> Queue<Output> {
    let pending = core.loads.read_mut(load).expect("pending watch load");
    pending.destination = Destination::Done;
    let sign_in = pending.sign_in;
    let party = pending.party;
    let range = pending.range.clone();
    core.loads.retire(load);
    let document = if core.people.person(sign_in, env.now, env.wall) == Some(party) {
        from_store(core, env, watcher, &range, result)
    } else {
        Err(views::End::SignedOut)
    };
    crate::routing::view::routes::retained_made(core, env, watcher, document)
}

fn from_store(
    core: &Core,
    env: &Env<Limits>,
    watcher: Token,
    range: &Range,
    result: engine_store::Answer,
) -> Result<Document, views::End> {
    let (raw, next) = match result {
        engine_store::Answer::Rows(engine_store::Rows::Read { rows, next }) => (rows, next),
        engine_store::Answer::Rows(_)
        | engine_store::Answer::Cut { .. }
        | engine_store::Answer::Output(_)
        | engine_store::Answer::Failed(_) => {
            return Err(views::End::Gone);
        }
    };
    let Some(binding) = core.flights.watch_binding(watcher) else { return Err(views::End::Gone) };
    let subject = core.watches.subject(binding.subject).expect("bound task subject");
    // Validate the same row, byte, identity and visibility bounds as an ordinary task read.
    match subject {
        Subject::Tree { .. } => return tree(core, &env.limits, range, &raw, next.is_some()),
        Subject::Task { .. } => {}
        Subject::Frame { .. }
        | Subject::Chips { .. }
        | Subject::Inbox { .. }
        | Subject::Terminal { .. }
        | Subject::Accounts { .. }
        | Subject::Query { .. }
        | Subject::Summary { .. }
        | Subject::Run { .. }
        | Subject::Settings
        | Subject::Deployment
        | Subject::Proposal { .. }
        | Subject::Escalation { .. }
        | Subject::Question { .. }
        | Subject::PersonTask { .. }
        | Subject::Result { .. }
        | Subject::Project { .. }
        | Subject::Note { .. }
        | Subject::Application { .. } => return Err(views::End::Gone),
    }
    match rows::from_store(core, &env.limits, range, raw, next, env.wall) {
        Answer::Ended(value) => {
            let document = match value.value {
                EndedValue::Task { document, .. } => document,
                EndedValue::PersonProposal { .. }
                | EndedValue::Proposal(_)
                | EndedValue::PartyProposal(_)
                | EndedValue::Escalation { .. }
                | EndedValue::Question { .. }
                | EndedValue::PersonTask { .. }
                | EndedValue::Turn(_)
                | EndedValue::WithheldTurn(_)
                | EndedValue::Reply(_) => return Err(views::End::Gone),
            };
            Ok(Document::Task(document))
        }
        Answer::RunText(_)
        | Answer::RelatedTaskText(_)
        | Answer::Models(_)
        | Answer::Recalled { .. }
        | Answer::Setting(_)
        | Answer::Revision(_)
        | Answer::Revisions(_)
        | Answer::TaskText(_)
        | Answer::Tasks(_)
        | Answer::Waits(_)
        | Answer::Processes(_)
        | Answer::Output(_)
        | Answer::Document(_)
        | Answer::Timeline(_)
        | Answer::Page(_)
        | Answer::None(_) => Err(views::End::Gone),
    }
}

// A point tree needs only its retained root, never the task page's whole-value bounds.
fn tree(core: &Core, limits: &Limits, range: &Range, raw: &[Row], more: bool) -> Result<Document, views::End> {
    if raw.len() != 1 || range.rows == 0 || more {
        return Err(views::End::Gone);
    }
    let row = raw.first().expect("one retained root");
    let Some(bytes) = row.owned_bytes() else { return Err(views::End::Gone) };
    if bytes > range.bytes || !super::admits(range.party, &range.scope, &row.value.key()) {
        return Err(views::End::Gone);
    }
    let Some(owner) = super::vocabulary::row_owner(row) else { return Err(views::End::Gone) };
    match documents::task_tree::ended_tree(core, limits, range.party, owner) {
        Ok(tree) => Ok(Document::Tree(tree)),
        Err(Missing::NotAllowed | Missing::Unknown | Missing::Ended | Missing::TooLarge) => Err(views::End::Gone),
    }
}

/// A watch's authenticated owner and concrete construction inputs.
/// `client/domain/contract/watches.md`, sections 1.1 and 1.2.
#[derive(Hash, Debug)]
pub(crate) struct WatchBinding {
    /// The party whose document is constructed.
    pub(crate) party: u64,
    /// The sign-in that admitted this watch.
    pub(crate) sign_in: u64,
    /// The core-owned subject.
    pub(crate) subject: Id<WatchedSubject>,
    /// The requested bounded window.
    pub(crate) window: documents::Window,
    pub(crate) inbox_tasks: List<u64>,
    pub(crate) inbox_needs: List<u64>,
    pub(crate) goal_inputs: super::parts::goal::Inputs,
    pub(crate) work_origins: super::parts::origin::Inputs,
    pub(crate) parts: super::parts::retry::Wait,
}

/// A concrete subject shared by watches, with its opaque child name.
#[derive(Hash, Debug)]
pub(crate) struct WatchedSubject {
    subject: Subject,
    watchers: u32,
    snapshot: Option<Box<Snapshot>>,
}

impl WatchedSubject {
    pub(crate) fn subject(&self) -> &Subject {
        &self.subject
    }

    pub(crate) fn active(&self) -> bool {
        self.watchers != 0
    }
}
