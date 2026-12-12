//! Bounded subject marks gathered while a decision routes.
//! Task saves gather the affected watched subjects; party-entry updates gather
//! frame and inbox subjects. Marks coalesce until projection handoffs finish.
//! A watch that loses its subject ends as gone
//! (`jig/docs/design/client/domain/contract/watches.md`, 1.2).
//! Summary marks refresh one shared snapshot at its pace
//! (`jig/docs/design/domain/engine/views.md`, 7).

use crate::{
    Core, Limits, Output,
    documents::{self, Proposer, Subject, Touch},
};
use alloc::boxed::Box;
use jig_domain_people as people;
use jig_domain_people::ApplicationScope;
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::{Env, List, Map, Queue, Token};

impl Core {
    /// A list answer changes account lines and deployment facts without marking frames.
    pub(crate) fn touch_account_lines(&mut self, party: Option<u64>) {
        self.watches.touch_views(Touch::AccountLines(party));
    }

    /// Connector settlement changes the chips nested in watched documents.
    pub(crate) fn touch_task_number(&mut self, limits: &Limits, task: u64) {
        touch_number(self, limits, task);
    }

    /// Gather this party's frame, inbox and conversations after owned facts change.
    pub fn touch_party(&mut self, party: u64) {
        self.start_input();
        self.watches.touch_views(Touch::Party(party));
    }

    /// Mark every party's `me` after deployment-wide facts change.
    pub(crate) fn touch_frames(&mut self) {
        self.watches.touch_views(Touch::Frames);
    }

    /// Gather every settings watch after the inventory or its holders changes.
    pub fn touch_settings(&mut self) {
        self.start_input();
        self.watches.touch_views(Touch::Settings);
    }

    /// Gather deployment facts after host, account or capacity changes.
    pub fn touch_deployment(&mut self) {
        self.start_input();
        self.watches.touch_views(Touch::Deployment);
    }

    /// Host or account changes can replace a due task's next-run wait.
    pub(crate) fn touch_run_waits(&mut self) {
        self.waits.alarms_mut().changed_run_waits();
        self.watches.touch_run_waits(&self.tasks);
    }

    /// An asker's own sign-in, or shared source state that can serve every party.
    pub(crate) fn touch_accounts(&mut self, party: Option<u64>) {
        self.watches.touch_views(Touch::Accounts(party));
    }

    pub(crate) fn touch_project_parties(&mut self, project: u32) {
        self.touch_project_objects(project);
        let mut parties = List::with_capacity(self.flights.watch_flights());
        for (_, flight) in self.flights.iter() {
            let crate::routing::flight::Flight::Watch { binding, .. } = flight else { continue };
            if self.people.role(binding.party, project).is_some() {
                parties.push(binding.party).expect("one party per watch");
            }
        }
        for party in parties.into_boxed() {
            self.touch_party(party);
        }
    }

    pub(crate) fn touch_project_objects(&mut self, project: u32) {
        self.watches.touch_project_objects(&self.tasks, project);
    }
}

pub(crate) fn touch_task(core: &mut Core, limits: &Limits, row: &tasks::TaskRecord) {
    core.watches.application_mut().touch(row.number);
    touch_task_views(core, limits, row);
}

fn touch_task_views(core: &mut Core, limits: &Limits, row: &tasks::TaskRecord) {
    if core.watches.subjects().is_empty() {
        return;
    }
    core.watches.touch_summary(row.project, row.number);
    touch_task_lines(core, limits, row);
}

fn touch_task_lines(core: &mut Core, limits: &Limits, row: &tasks::TaskRecord) {
    core.touch_deployment();
    let mut trees = List::with_capacity(limits.tasks.depth.checked_add(1).expect("bounded lineage"));
    trees.push(row.number).expect("a task is in its own tree");
    let mut requester = row.requester;
    for _ in 0..limits.tasks.depth {
        requester = match requester {
            tasks::Party::Task(parent) => {
                trees.push(parent).expect("bounded task lineage");
                match core.tasks.delegation(parent) {
                    Some(parent) => parent.requester,
                    None => break,
                }
            }
            tasks::Party::Person(_) | tasks::Party::Deployment { .. } => break,
        };
    }
    for (name, flight) in core.flights.iter() {
        let crate::routing::flight::Flight::Watch { binding, .. } = flight else { continue };
        let subject = core.watches.subject(binding.subject).expect("bound subject");
        let touched = match subject {
            Subject::Task { task } | Subject::Tree { task } => trees.as_slice().contains(task),
            Subject::Run { task }
            | Subject::Escalation { task }
            | Subject::Question { task, .. }
            | Subject::PersonTask { task }
            | Subject::Result { task }
            | Subject::Proposal { proposer: Proposer::Task(task), .. } => *task == row.number,
            Subject::Project { project } => *project == row.project,
            Subject::Query { query } => {
                let mut matches = documents::task_query::may_touch(query, row);
                for number in &trees {
                    if let Some(ancestor) = core.tasks.task(*number) {
                        matches |= documents::task_query::may_touch(query, ancestor);
                    }
                }
                matches
            }
            Subject::Chips { tasks } => tasks.as_slice().contains(&row.number),
            Subject::Inbox { .. } => {
                let mut shown = false;
                for number in &trees {
                    shown |= binding.inbox_tasks.as_slice().contains(number);
                }
                shown
            }
            Subject::Summary { .. }
            | Subject::Terminal { .. }
            | Subject::Accounts { .. }
            | Subject::Frame { .. }
            | Subject::Settings
            | Subject::Deployment
            | Subject::Note { .. }
            | Subject::Application { .. }
            | Subject::Proposal { proposer: Proposer::Party(_), .. } => false,
        };
        if touched {
            core.watches.mark_subject(binding.subject);
        } else if crate::reads::parts::origin::changed(&binding.work_origins, row)
            || crate::reads::parts::goal::changed(core, &binding.goal_inputs, row)
        {
            core.watches.mark_watch(name.token());
        }
    }
}

pub(crate) fn touch_number(core: &mut Core, limits: &Limits, task: u64) {
    core.watches.application_mut().touch(task);
    if core.watches.subjects().is_empty() {
        return;
    }
    // The row belongs to the hub; this temporary copy ends in this call.
    let row = match core.tasks.task(task) {
        Some(row) => row.clone(),
        None => return,
    };
    touch_task_views(core, limits, &row);
}

pub(crate) fn touch_people_row(core: &mut Core, row: &people::Stored) {
    match row {
        people::Stored::Person { number, .. } => {
            core.touch_party(*number);
            super::signers::identity_changed(core, *number);
        }
        people::Stored::ReadResults { party: number, .. }
        | people::Stored::EndedRead { party: number, .. }
        | people::Stored::ReadConversation { party: number, .. } => {
            core.touch_party(*number);
        }
        people::Stored::Roles { project, holdings } => {
            super::signers::roster_changed(core, *project);
            for holding in holdings {
                core.touch_party(holding.person);
            }
        }
        people::Stored::Answer { .. } | people::Stored::Acted { .. } => core.touch_deployment(),
        people::Stored::SignIn { .. }
        | people::Stored::Deletion { .. }
        | people::Stored::Deleted { .. }
        | people::Stored::Public { .. }
        | people::Stored::Policy { .. } => {}
    }
}

pub(crate) fn touch_people_event(core: &mut Core, event: &people::Event) {
    match event {
        people::Event::Roles { project, .. } => {
            super::signers::roster_changed(core, *project);
            core.touch_accounts(None);
            core.touch_deployment();
            core.touch_project_parties(*project);
        }
        people::Event::ChatState { party, .. } => core.touch_party(*party),
        people::Event::MoveChat { from, to, .. } => {
            core.touch_party(*from);
            core.touch_party(*to);
        }
        people::Event::ConversationSeen { request, .. } => {
            if let Some((party, _)) = core.people.seen_context(*request) {
                core.touch_party(party);
            }
        }
        people::Event::Waiting { source, entries, .. } => {
            let mut parties = List::with_capacity(core.flights.watch_flights());
            for (_, flight) in core.flights.iter() {
                let crate::routing::flight::Flight::Watch { binding, .. } = flight else { continue };
                let mut touched = core.people.source_addresses(binding.party, *source);
                for entry in entries {
                    touched |= match entry.whom {
                        people::Whom::Person(party) => party == binding.party,
                        people::Whom::Role { project, role } => match core.people.role(binding.party, project) {
                            Some(held) => held.number() == role,
                            None => false,
                        },
                    };
                }
                if touched {
                    parties.push(binding.party).expect("bounded watched parties");
                }
            }
            for party in parties.into_boxed() {
                core.touch_party(party);
            }
        }
        people::Event::Forget { party, .. } => {
            if let Some(party) = party {
                core.touch_party(*party);
            }
        }
        people::Event::Deleting { .. }
        | people::Event::CloseProject { .. }
        | people::Event::ForgetProject { .. }
        | people::Event::MakeService { .. }
        | people::Event::ReissueService { .. }
        | people::Event::Seed { .. }
        | people::Event::ApplyRoles { .. }
        | people::Event::SignedIn { .. }
        | people::Event::Whose { .. }
        | people::Event::Renew { .. }
        | people::Event::SignOut { .. }
        | people::Event::Act { .. }
        | people::Event::BudgetsUnchanged { .. }
        | people::Event::Decided { .. }
        | people::Event::Restore { .. } => {}
    }
}

/// Clear best-effort reports before the fleet puts this host's attempts adrift.
pub(crate) fn background_lost(core: &mut Core, env: &Env<Limits>, channel: Token) {
    let mut lost = List::with_capacity(core.views.runs());
    for (&run, retained) in core.views.retained_run_states() {
        let (attempt, _, _) = retained.metadata();
        if retained.background_host() == Some(channel) {
            lost.push((run, attempt)).expect("one loss per retained run");
        }
    }
    for &(run, attempt) in &lost {
        let mut quiet = Queue::uncapped();
        crate::routing::step::step_views(core, env, views::Event::BackgroundLost { run, attempt }, &mut quiet);
        assert!(quiet.is_empty(), "background clearance emits no stream request");
        core.watches.mark_run(run.raw());
    }
}

#[derive(Debug)]
pub(crate) enum Reconciliation {
    Ended { run: Token },
    Committed { run: Token, attempt: u64, turn: u32 },
}

fn reconcile(core: &Core, token: Token, retained: &views::RetainedRun) -> Option<Reconciliation> {
    let (attempt, position, committed) = retained.metadata();
    match core.runs.proof(token.raw()) {
        Some(proof) if proof.terminal.is_none() && attempt == proof.attempt => match position {
            Some(writing) if writing.attempt != proof.attempt => Some(Reconciliation::Ended { run: token }),
            Some(writing) => match proof.turn {
                Some(kept) if writing.turn <= kept.turn && !committed => {
                    Some(Reconciliation::Committed { run: token, attempt: proof.attempt, turn: kept.turn })
                }
                Some(_) | None => None,
            },
            None => None,
        },
        Some(_) | None => Some(Reconciliation::Ended { run: token }),
    }
}

pub(crate) fn retention_owed(core: &Core) -> bool {
    for (token, retained) in core.views.retained_run_states() {
        if reconcile(core, *token, retained).is_some() {
            return true;
        }
    }
    false
}

fn timeless_ending(core: &Core, watcher: Token, binding: &crate::WatchBinding) -> Option<views::End> {
    if core.stopping() {
        Some(views::End::Stopping)
    } else if core.people.sign_in_person(binding.sign_in) != Some(binding.party) {
        Some(views::End::SignedOut)
    } else {
        visibility_end(core, watcher, binding)
    }
}

pub(crate) fn endings_owed(core: &Core) -> bool {
    if core.flights.watch_flights() == 0 {
        return false;
    }
    for (id, flight) in core.flights.iter() {
        let crate::routing::flight::Flight::Watch { binding, .. } = flight else { continue };
        let watcher = &id.token();
        if !core.views.is_closing(*watcher) && timeless_ending(core, *watcher, binding).is_some() {
            return true;
        }
    }
    false
}

fn ending(core: &Core, watcher: Token, binding: &crate::WatchBinding, env: &Env<Limits>) -> Option<views::End> {
    if core.stopping() {
        Some(views::End::Stopping)
    } else if core.people.person(binding.sign_in, env.now, env.wall) != Some(binding.party) {
        Some(views::End::SignedOut)
    } else {
        visibility_end(core, watcher, binding)
    }
}

pub(crate) fn finish_watches(core: &mut Core, env: &Env<Limits>) -> Queue<Output> {
    let reconcile_runs = retention_owed(core);
    let mut out = end_invalid(core, env);
    crate::reads::application_watch::finish(core, env, &mut out);
    if !core.watches.marks_owed() && !reconcile_runs {
        return out;
    }
    // Retained runs are live independently of watches.
    // A committed turn stops being provisional; only an ended attempt frees
    // its retained-run admission. Both are fenced by the core's durable proof.
    if reconcile_runs {
        let mut pending = List::with_capacity(core.views.runs());
        for (token, retained) in core.views.retained_run_states() {
            if let Some(event) = reconcile(core, *token, retained) {
                pending.push(event).expect("one reconciliation per retained run");
            }
        }
        for event in &pending {
            let event = match event {
                Reconciliation::Ended { run } => views::Event::RunEnded { run: *run },
                Reconciliation::Committed { run, attempt, turn } => {
                    views::Event::TurnCommitted { run: *run, attempt: *attempt, turn: *turn }
                }
            };
            let mut quiet = Queue::uncapped();
            crate::routing::step::step_views(core, env, event, &mut quiet);
            assert!(quiet.is_empty(), "ending writing emits no output");
        }
    }
    mark_summary_moves(core, env);
    let (changed, watched) = core.watches.take_marks(env.limits.views.watchers);
    for watcher in &watched {
        let Some(binding) = core.flights.watch_binding(*watcher) else { continue };
        // The subject's mark already covers this watch.
        if !changed.contains(&binding.subject) {
            append(super::routes::route_view(core, env, views::Event::WatchChanged { watcher: *watcher }), &mut out);
        }
    }
    for name in &changed {
        if let Some(Subject::Summary { project }) = core.watches.subject(*name) {
            if !core.open_project(*project) {
                continue;
            }
            let snapshot = documents::summary::make(core, &env.limits, *project, env.now);
            core.watches.keep_summary(*name, snapshot);
        }
        let mut subjects = List::with_capacity(1);
        subjects.push(name.token()).expect("one opaque subject mark");
        append(super::routes::route_view(core, env, views::Event::Changed { subjects }), &mut out);
    }
    out
}

// Compare after task saves, party-wait projection and connector handoffs have settled.
fn mark_summary_moves(core: &mut Core, env: &Env<Limits>) {
    for (&(name, task), ()) in &core.watches.take_summary_touches() {
        let Some(snapshot) = core.watches.summary(name) else { continue };
        let current = match core.tasks.task(task) {
            Some(row) => documents::summary::contribution(core, row),
            None => None,
        };
        if current.as_ref() != snapshot.counted.get(&task) {
            core.watches.request_summary(name, env.now);
        }
    }
}

pub(crate) fn end_invalid(core: &mut Core, env: &Env<Limits>) -> Queue<Output> {
    if core.flights.watch_flights() == 0 {
        let mut out = Queue::uncapped();
        crate::routing::stopping::drained(core, &mut out);
        return out;
    }
    let mut any = crate::routing::stopping::drain_ready(core);
    for (id, flight) in core.flights.iter() {
        let crate::routing::flight::Flight::Watch { binding, .. } = flight else { continue };
        let watcher = &id.token();
        if !core.views.is_closing(*watcher) && ending(core, *watcher, binding, env).is_some() {
            any = true;
            break;
        }
    }
    if !any {
        return Queue::uncapped();
    }
    let mut out = Queue::uncapped();
    let mut pending = Map::with_capacity(core.flights.watch_flights());
    for (id, flight) in core.flights.iter() {
        let crate::routing::flight::Flight::Watch { watcher: external, binding } = flight else { continue };
        let watcher = &id.token();
        if !core.views.is_closing(*watcher)
            && let Some(end) = ending(core, *watcher, binding, env)
        {
            pending.insert(*external, (*watcher, end)).expect("bounded watch endings");
        }
    }
    for (_, &(watcher, end)) in &pending {
        append(super::routes::route_view(core, env, views::Event::EndWatch { watcher, end }), &mut out);
    }
    crate::routing::stopping::drained(core, &mut out);
    out
}

fn append(requests: Queue<Output>, out: &mut Queue<Output>) {
    let mut requests = requests;
    for _ in 0..requests.len() {
        let request = requests.pop().expect("watch route outputs");
        out.push(request);
    }
}

fn inbox_visibility(core: &Core, party: u64, project: u32) -> Option<views::End> {
    if core.people.role(party, project).is_some() && (project == people::DEPLOYMENT || core.open_project(project)) {
        None
    } else {
        Some(views::End::NotAllowed)
    }
}

pub(crate) fn watch_visibility(core: &Core, watcher: Token) -> Option<views::End> {
    let binding = core.flights.watch_binding(watcher)?;
    visibility_end(core, watcher, binding)
}

fn visibility_end(core: &Core, watcher: Token, binding: &crate::WatchBinding) -> Option<views::End> {
    let Some(subject) = core.watches.subject(binding.subject) else { return Some(views::End::Gone) };
    match subject {
        Subject::Application { scope, .. } => {
            if *scope == ApplicationScope::Own || core.people.role(binding.party, scope.project()).is_some() {
                None
            } else {
                Some(views::End::NotAllowed)
            }
        }
        Subject::Task { task } => {
            let Some(row) = core.tasks.task(*task) else {
                return if core.views.is_making(watcher) { None } else { Some(views::End::Gone) };
            };
            match row.phase {
                tasks::Phase::Ended(_) if core.views.is_making(watcher) => {
                    if core.open_project(row.project) && core.people.role(binding.party, row.project).is_some()
                        || documents::task_tree::person_funded(row, binding.party)
                    {
                        None
                    } else {
                        Some(views::End::NotAllowed)
                    }
                }
                tasks::Phase::Ended(_) => Some(views::End::Gone),
                tasks::Phase::Waiting
                | tasks::Phase::Active(_)
                | tasks::Phase::Closing(_)
                | tasks::Phase::Held { .. } => {
                    if core.open_project(row.project) && core.people.role(binding.party, row.project).is_some()
                        || documents::task_tree::person_funded(row, binding.party)
                    {
                        None
                    } else {
                        Some(views::End::NotAllowed)
                    }
                }
            }
        }
        Subject::Tree { task } | Subject::Run { task } => {
            let Some(row) = core.tasks.task(*task) else {
                return if core.views.is_making(watcher) { None } else { Some(views::End::Gone) };
            };
            match row.phase {
                tasks::Phase::Ended(_) if core.views.is_making(watcher) => {
                    if core.people.role(binding.party, row.project).is_some() {
                        None
                    } else {
                        Some(views::End::NotAllowed)
                    }
                }
                tasks::Phase::Ended(_) => Some(views::End::Gone),
                tasks::Phase::Waiting
                | tasks::Phase::Active(_)
                | tasks::Phase::Closing(_)
                | tasks::Phase::Held { .. } => {
                    if core.people.role(binding.party, row.project).is_some() {
                        None
                    } else {
                        Some(views::End::NotAllowed)
                    }
                }
            }
        }
        Subject::Chips { tasks: named } => {
            for task in named {
                if let Some(row) = core.tasks.task(*task)
                    && core.people.role(binding.party, row.project).is_none()
                {
                    return Some(views::End::NotAllowed);
                }
            }
            None
        }
        Subject::Query { query } => match documents::task_query::admission(core, binding.party, query) {
            Ok(()) => None,
            Err(_) => Some(views::End::NotAllowed),
        },
        Subject::Settings | Subject::Deployment => {
            if core.people.role(binding.party, people::DEPLOYMENT).is_some() {
                None
            } else {
                Some(views::End::NotAllowed)
            }
        }
        Subject::Inbox { project: Some(project), .. } | Subject::Summary { project } => {
            inbox_visibility(core, binding.party, *project)
        }
        Subject::Frame { .. }
        | Subject::Inbox { project: None, .. }
        | Subject::Terminal { .. }
        | Subject::Accounts { .. } => None,
        Subject::Proposal { .. }
        | Subject::Escalation { .. }
        | Subject::Question { .. }
        | Subject::PersonTask { .. }
        | Subject::Result { .. }
        | Subject::Project { .. }
        | Subject::Note { .. } => Some(views::End::Gone),
    }
}

/// Keep the names of the charters being revised, including implicit revisions.
pub(crate) fn charter_names_before(core: &Core, items: &[crate::settings::Item]) -> Map<u32, Box<[u8]>> {
    let mut names = Map::with_capacity(u32::try_from(items.len()).expect("bounded version items"));
    if !core.watches.subjects().is_empty() {
        for item in items {
            if let crate::settings::Setting::Charter(number) = item.setting {
                let name = Box::from(documents::summary::agent_name(core, number));
                let previous = names.insert(number, name).expect("one charter per version item");
                assert!(previous.is_none(), "version items name distinct charters");
            }
        }
    }
    names
}

/// A revision moves the settings watch and any lines using a renamed charter.
pub(crate) fn settings_revised(
    core: &mut Core,
    limits: &Limits,
    frames_changed: bool,
    charters_changed: bool,
    before: &Map<u32, Box<[u8]>>,
) {
    core.touch_settings();
    if frames_changed {
        core.touch_frames();
    }
    let summaries = charters_changed && core.watches.summaries_watched();
    if !summaries && before.is_empty() {
        return;
    }
    for candidate in core.tasks.view_tasks().as_ref() {
        let row = core.tasks.task(candidate.number).expect("live task view");
        if summaries && documents::summary::uses_current_charter_name(row) {
            core.watches.touch_summary(row.project, row.number);
        }
        if let Some(charter) = documents::summary::current_charter(row)
            && let Some(previous) = before.get(&charter)
            && previous.as_ref() != documents::summary::agent_name(core, charter)
        {
            let row = row.clone();
            touch_task_lines(core, limits, &row);
        }
    }
}
