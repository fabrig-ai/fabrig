//! Reverse dependencies for watch endings. A selection is not an authorization decision.
use crate::reads::watches::WatchedSubject;
use crate::{
    Core, Limits, Output,
    documents::{self, Subject},
};
use jig_domain_people::{self as people, Access, ApplicationScope};
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::{Env, Id, Map, Queue, Set, Token};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Fact {
    People(Access),
    Task(u64),
    Subject(Id<WatchedSubject>),
}

/// Edges are owned by the internal flight token, not by a subject or an external watch name.
#[derive(Hash, Debug)]
pub(crate) struct Index {
    by_fact: Map<Fact, Set<Token>>,
    by_watch: Map<Token, Set<Fact>>,
    changed: Set<Token>,
    people_facts: u32,
    task_facts: u32,
    facts_per_watch: u32,
}

impl Index {
    pub(crate) fn new(limits: &Limits) -> Self {
        // One sign-in and subject, plus at most a task and a roster edge per named task.
        let facts_per_watch = limits.documents.chips.max(1).saturating_mul(2).saturating_add(2);
        Self {
            by_fact: Map::with_capacity(limits.views.watchers.saturating_mul(facts_per_watch)),
            by_watch: Map::with_capacity(limits.views.watchers),
            changed: Set::with_capacity(limits.views.watchers),
            people_facts: 0,
            task_facts: 0,
            facts_per_watch,
        }
    }

    pub(crate) fn subject_gone(&mut self, subject: Id<WatchedSubject>) {
        if let Some(group) = self.by_fact.get(&Fact::Subject(subject)) {
            for &watcher in group {
                let _added = self.changed.insert(watcher).expect("one ending candidate per watch");
            }
        }
    }

    pub(crate) fn project_closed(&mut self, project: u32) {
        let lower = Fact::People(Access::Role { project, party: 0 });
        let upper = Fact::People(Access::Role { project, party: u64::MAX });
        for (_, watchers) in self.by_fact.range(lower..=upper) {
            for &watcher in watchers {
                let _added = self.changed.insert(watcher).expect("bounded project watch candidates");
            }
        }
    }
}

fn role(facts: &mut Set<Fact>, project: u32, party: u64) {
    let _added = facts.insert(Fact::People(Access::Role { project, party })).expect("bounded roster dependencies");
}

fn task(core: &Core, facts: &mut Set<Fact>, task: u64, party: u64) {
    let _added = facts.insert(Fact::Task(task)).expect("bounded task dependencies");
    if let Some(row) = core.tasks.task(task) {
        role(facts, row.project, party);
    }
}

fn dependencies(core: &Core, watcher: Token) -> Set<Fact> {
    let binding = core.flights.watch_binding(watcher).expect("a watch owns its access dependencies");
    let mut facts = Set::with_capacity(core.watches.endings.facts_per_watch);
    let _added = facts.insert(Fact::People(Access::SignIn(binding.sign_in))).expect("one sign-in per watch");
    let _added = facts.insert(Fact::Subject(binding.subject)).expect("one subject per watch");
    let Some(subject) = core.watches.subject(binding.subject) else { return facts };
    let party = binding.party;
    match subject {
        Subject::Task { task: number } | Subject::Tree { task: number } | Subject::Run { task: number } => {
            task(core, &mut facts, *number, party);
        }
        Subject::Chips { tasks } => {
            for &number in tasks {
                task(core, &mut facts, number, party);
            }
        }
        Subject::Application { scope, .. } => {
            if *scope != ApplicationScope::Own {
                role(&mut facts, scope.project(), party);
            }
        }
        Subject::Summary { project } | Subject::Inbox { project: Some(project), .. } => {
            role(&mut facts, *project, party);
        }
        Subject::Query { query } => {
            if let Some(project) = query.project {
                role(&mut facts, project, party);
            }
        }
        Subject::Settings | Subject::Deployment => role(&mut facts, people::DEPLOYMENT, party),
        Subject::Inbox { project: None, .. }
        | Subject::Frame { .. }
        | Subject::Terminal { .. }
        | Subject::Accounts { .. }
        | Subject::Proposal { .. }
        | Subject::Escalation { .. }
        | Subject::Question { .. }
        | Subject::PersonTask { .. }
        | Subject::Result { .. }
        | Subject::Project { .. }
        | Subject::Note { .. } => {}
    }
    facts
}

pub(crate) fn bind(core: &mut Core, watcher: Token) {
    let facts = dependencies(core, watcher);
    if let Some(kept) = core.watches.endings.by_watch.get(&watcher)
        && kept.iter().eq(facts.iter())
    {
        return;
    }
    forget(core, watcher);
    let index = &mut core.watches.endings;
    for &fact in &facts {
        if let Some(group) = index.by_fact.get_mut(&fact) {
            let _added = group.insert(watcher).expect("bounded dependent watches");
        } else {
            let mut group = Set::with_capacity(index.by_watch.capacity());
            let _added = group.insert(watcher).expect("one admitted watch");
            let _prior = index.by_fact.insert(fact, group).expect("bounded watch dependencies");
            let bound = index.by_fact.capacity();
            match fact {
                Fact::People(key) => {
                    index.people_facts = index.people_facts.checked_add(1).expect("bounded observed people facts");
                    core.people.observe_access(key, bound);
                }
                Fact::Task(task) => {
                    index.task_facts = index.task_facts.checked_add(1).expect("bounded observed task facts");
                    core.tasks.observe_access(task, bound);
                }
                Fact::Subject(_) => {}
            }
        }
    }
    let _prior = index.by_watch.insert(watcher, facts).expect("bounded watched bindings");
}

pub(crate) fn forget(core: &mut Core, watcher: Token) {
    let index = &mut core.watches.endings;
    index.changed.remove(&watcher);
    let Some(facts) = index.by_watch.remove(&watcher) else { return };
    for &fact in &facts {
        let group = index.by_fact.get_mut(&fact).expect("a dependency owns its reverse edge");
        let removed = group.remove(&watcher);
        assert!(removed, "the reverse edge names its watcher");
        if group.is_empty() {
            drop(index.by_fact.remove(&fact));
            match fact {
                Fact::People(key) => {
                    index.people_facts = index.people_facts.checked_sub(1).expect("one released people fact");
                    core.people.forget_access(key);
                }
                Fact::Task(task) => {
                    index.task_facts = index.task_facts.checked_sub(1).expect("one released task fact");
                    core.tasks.forget_access(task);
                }
                Fact::Subject(_) => {}
            }
        }
    }
}

// Readiness asks for the first real ending and allocates nothing. Finishing
// uses the same selection, coalescing overlapping dependencies before judging.
struct Selection {
    all: Option<Set<Token>>,
    #[cfg(test)]
    inspections: u32,
}

impl Selection {
    fn watch(&mut self, core: &Core, watcher: Token) -> bool {
        if let Some(all) = &mut self.all {
            let _added = all.insert(watcher).expect("one candidate per admitted watch");
            return false;
        }
        #[cfg(test)]
        {
            self.inspections = self.inspections.checked_add(1).expect("bounded readiness probe");
        }
        let binding = core.flights.watch_binding(watcher).expect("indexed watch binding");
        !core.views.is_closing(watcher) && timeless_ending(core, watcher, binding).is_some()
    }

    fn group(&mut self, core: &Core, watchers: &Set<Token>) -> bool {
        for &watcher in watchers {
            if self.watch(core, watcher) {
                return true;
            }
        }
        false
    }

    fn fact(&mut self, core: &Core, fact: Fact) -> bool {
        if let Some(watchers) = core.watches.endings.by_fact.get(&fact) {
            return self.group(core, watchers);
        }
        false
    }
}

fn select(core: &Core, selection: &mut Selection) -> bool {
    let index = &core.watches.endings;
    if selection.group(core, &index.changed) || selection.group(core, core.flights.edited_watches()) {
        return true;
    }
    // Interests live with the child holding the facts. Replacing a whole
    // child loses those interests; no ordinary step drops a registered key.
    if core.people.observed_access() != index.people_facts {
        for (_, group) in index.by_fact.range(..Fact::Task(0)) {
            if selection.group(core, group) {
                return true;
            }
        }
    }
    if core.tasks.observed_access() != index.task_facts {
        for (_, group) in index.by_fact.range(Fact::Task(0)..=Fact::Task(u64::MAX)) {
            if selection.group(core, group) {
                return true;
            }
        }
    }
    for &fact in core.people.access_changes() {
        if selection.fact(core, Fact::People(fact)) {
            return true;
        }
    }
    for &task in core.tasks.access_changes() {
        if selection.fact(core, Fact::Task(task)) {
            return true;
        }
    }
    false
}

pub(crate) fn owed(core: &Core) -> bool {
    readiness(core).0
}

fn readiness(core: &Core) -> (bool, Selection) {
    let mut selection = Selection {
        all: None,
        #[cfg(test)]
        inspections: 0,
    };
    let owed = if core.stopping() { core.views.has_open_watch() } else { select(core, &mut selection) };
    (owed, selection)
}

#[cfg(test)]
pub(crate) fn readiness_inspections(core: &Core) -> (bool, u32) {
    let (owed, selection) = readiness(core);
    (owed, selection.inspections)
}

fn timed(core: &Core, env: &Env<Limits>, selection: &mut Selection) {
    if core.stopping() || !core.people.ready() {
        for (_, &watcher) in core.flights.watch_names() {
            let _found = selection.watch(core, watcher);
        }
        return;
    }
    for (sign_in, due) in core.people.sign_in_deadlines().iter() {
        if due > env.now {
            break;
        }
        let _found = selection.fact(core, Fact::People(Access::SignIn(sign_in)));
    }
    for &(expiry, sign_in) in core.people.sign_in_expiries() {
        if expiry > env.wall {
            break;
        }
        let _found = selection.fact(core, Fact::People(Access::SignIn(sign_in)));
    }
}

fn acknowledge(core: &mut Core) {
    let index = &mut core.watches.endings;
    let bound = index.by_fact.capacity();
    if core.people.observed_access() != index.people_facts {
        for (&fact, _) in index.by_fact.range(..Fact::Task(0)) {
            let Fact::People(key) = fact else { unreachable!("people range") };
            core.people.observe_access(key, bound);
        }
    }
    if core.tasks.observed_access() != index.task_facts {
        for (&fact, _) in index.by_fact.range(Fact::Task(0)..=Fact::Task(u64::MAX)) {
            let Fact::Task(task) = fact else { unreachable!("task range") };
            core.tasks.observe_access(task, bound);
        }
    }
    index.changed = Set::with_capacity(index.changed.capacity());
    core.flights.clear_edited_watches();
    core.people.clear_access_changes();
    core.tasks.clear_access_changes();
}

pub(crate) fn end_invalid(core: &mut Core, env: &Env<Limits>) -> Queue<Output> {
    let mut out = Queue::uncapped();
    if core.flights.watch_flights() != 0 {
        let mut selection = Selection {
            all: Some(Set::with_capacity(core.flights.watch_flights())),
            #[cfg(test)]
            inspections: 0,
        };
        let _found = select(core, &mut selection);
        if !core.stopping() || core.views.has_open_watch() {
            timed(core, env, &mut selection);
        }
        let all = selection.all.expect("finishing collects candidates");
        acknowledge(core);
        let mut pending = Map::with_capacity(all.len());
        for &watcher in &all {
            if core.views.is_closing(watcher) {
                continue;
            }
            let binding = core.flights.watch_binding(watcher).expect("selected watch is bound");
            if let Some(end) = ending(core, watcher, binding, env) {
                let external = core.flights.watcher(watcher).expect("bound external watch name");
                let _prior = pending.insert(external, (watcher, end)).expect("bounded watch endings");
            } else {
                bind(core, watcher);
            }
        }
        for (_, &(watcher, end)) in &pending {
            let event = views::Event::EndWatch { watcher, end };
            let mut routed = super::routes::route_view(core, env, event);
            for _ in 0..routed.len() {
                let request = routed.pop().expect("ending watch outputs");
                out.push(request);
            }
        }
    }
    crate::routing::stopping::drained(core, &mut out);
    out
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

fn ending(core: &Core, watcher: Token, binding: &crate::WatchBinding, env: &Env<Limits>) -> Option<views::End> {
    if core.stopping() {
        Some(views::End::Stopping)
    } else if core.people.person(binding.sign_in, env.now, env.wall) != Some(binding.party) {
        Some(views::End::SignedOut)
    } else {
        visibility_end(core, watcher, binding)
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
