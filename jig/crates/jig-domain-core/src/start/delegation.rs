//! Delegation brought by a release (jig/docs/design/domain/engine/settings-store.md, 1).
use crate::{Core, CoreRecord, Key, Limits, Output, Record, Write, admission::policy, engine::Request, settings};
use alloc::boxed::Box;
use jig_domain_authority::{Executor, Policy};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use settings::{Edit, Lacking, Left, LeftBy, Setting, Value};
use skein_lib::{Env, List, Map, Queue, Set};

pub(crate) struct Deployment {
    changes: Map<Setting, Released>,
}

#[derive(Debug)]
struct Released {
    fresh: Box<[Executor]>,
    name: Option<Box<[u8]>>,
}

impl Deployment {
    /// Capture each changed setting's new default executors and its stored name before names are filled.
    pub(crate) fn released(core: &Core, previous: &Map<Setting, settings::Default>, limits: &Limits) -> Self {
        let mut changes = Map::with_capacity(limits.authority.projects.checked_add(1).expect("policy and rules slots"));
        if !core.settings.to_bring().is_empty() {
            for (&setting, change) in &core.settings.current().changes {
                if let Some(value) = &change.value
                    && let Some(before) = previous.get(&setting)
                    && let Some(after) = core.settings.current().default_value(setting)
                {
                    let fresh = select(
                        core.settings.to_bring(),
                        ceiling(after),
                        ceiling(&before.value),
                        limits.authority.executors,
                    );
                    if !fresh.is_empty() {
                        let name = match value.name() {
                            Some(name) => Some(skein_lib::bytes::copy_of(name)),
                            None => None,
                        };
                        changes.insert(setting, Released { fresh, name }).expect("one rules and bounded policies");
                    }
                }
            }
        }
        Self { changes }
    }
}

fn ceiling(value: &Value) -> &[Executor] {
    if let Some(rules) = value.as_rules() {
        &rules.ceiling.delegation.kinds
    } else if let Some(policy) = value.as_policy() {
        &policy.policy.ceiling.delegation.kinds
    } else {
        &[]
    }
}

fn select(given: &[Executor], allowed: &[Executor], excluded: &[Executor], limit: u32) -> Box<[Executor]> {
    let mut selected = List::with_capacity(limit);
    for &executor in given {
        if allowed.contains(&executor) && !excluded.contains(&executor) {
            remember_executor(&mut selected, executor);
        }
    }
    selected.into_boxed()
}

fn remember_executor(list: &mut List<Executor>, executor: Executor) {
    if !list.as_slice().contains(&executor) {
        list.push(executor).expect("eligible executors fit in the ceiling");
    }
}

struct Report {
    executors: List<Executor>,
    gained: Set<Setting>,
    left: Map<Lacking, Left>,
    tasks: u32,
}

impl Report {
    fn new(limits: &Limits) -> Self {
        let policies = limits.authority.projects.checked_mul(2).expect("configured and live policy slots");
        let settings = policies.checked_add(1).expect("policy and rules slots");
        let lists = policies
            .saturating_mul(limits.authority.roles.saturating_add(1))
            .saturating_add(1)
            .saturating_add(limits.tasks.tasks);
        Self {
            executors: List::with_capacity(limits.authority.executors),
            gained: Set::with_capacity(settings),
            left: Map::with_capacity(lists),
            tasks: 0,
        }
    }

    fn setting(&mut self, setting: Setting, widened: Widened, checked: bool, given: &[Executor]) {
        if !checked {
            let mut wanted = widened.gained;
            for left in &widened.left {
                for &executor in &left.executors {
                    remember_executor(&mut wanted, executor);
                }
            }
            let executors = select(given, wanted.as_slice(), &[], wanted.len());
            self.left(Left { list: Lacking::Ceiling(setting), executors, why: LeftBy::Check });
            return;
        }
        if !widened.gained.is_empty() {
            self.gained.insert(setting).expect("bounded settings");
            for &executor in &widened.gained {
                remember_executor(&mut self.executors, executor);
            }
        }
        for left in widened.left.into_boxed() {
            self.left(left);
        }
    }

    fn left(&mut self, left: Left) {
        assert!(self.left.insert(left.list, left).expect("bounded executor lists").is_none(), "one report per list");
    }

    fn finish(mut self, given: &[Executor]) -> settings::Brought {
        let mut left = List::with_capacity(self.left.len());
        for _ in 0..self.left.len() {
            let (&list, _) = self.left.first().expect("counted executor lists");
            left.push(self.left.remove(&list).expect("counted list")).expect("one report per list");
        }
        settings::Brought {
            executors: select(given, self.executors.as_slice(), &[], self.executors.len()),
            gained: ordered_settings(&self.gained),
            left: left.into_boxed(),
            tasks: self.tasks,
        }
    }
}

fn ordered_settings(set: &Set<Setting>) -> Box<[Setting]> {
    let mut settings = List::with_capacity(set.len());
    for &setting in set {
        settings.push(setting).expect("one entry per setting");
    }
    settings.into_boxed()
}

impl Core {
    /// What the last start brought; empty until a start has ended, and after one
    /// that brought and left nothing.
    #[must_use]
    pub fn settings_brought(&self) -> &settings::Brought {
        self.settings.brought()
    }

    pub(super) fn bring_delegation(
        &mut self,
        env: &Env<Limits>,
        deployment: Option<Deployment>,
        before_link: u32,
        out: &mut Queue<Output>,
    ) {
        let given = self.settings.take_to_bring();
        if given.is_empty() {
            return;
        }
        let mut report = Report::new(&env.limits);
        let mut saves = Map::with_capacity(settings::brought_writes(&env.limits).expect("delegation write room"));
        if let Some(mut deployment) = deployment {
            if let Some(released) = deployment.changes.remove(&Setting::Rules) {
                let mut rules = self.settings.current().rules().clone();
                let mut widened = Widened::new(env.limits.authority.executors, 1);
                widened.include(
                    Lacking::Ceiling(Setting::Rules),
                    &mut rules.ceiling.delegation.kinds,
                    &released.fresh,
                    &released.fresh,
                );
                if let Some(row) = self.bring_change(
                    env,
                    Setting::Rules,
                    Value::Rules(Box::new(rules)),
                    &released,
                    widened,
                    &mut report,
                ) {
                    keep(&mut saves, row);
                    self.tell_rules();
                }
            }
            for (&setting, released) in &deployment.changes {
                if let Some(value) = self.settings.current().value(setting)
                    && let Some(policy) = value.as_policy()
                {
                    let mut policy = policy.clone();
                    let eligible = select(&released.fresh, self.rules_kinds(), &[], env.limits.authority.executors);
                    let widened = widen(setting, &mut policy.policy, &eligible, env.limits.authority.executors);
                    if let Some(row) =
                        self.bring_change(env, setting, Value::Policy(Box::new(policy)), released, widened, &mut report)
                    {
                        keep(&mut saves, row);
                    }
                }
            }
        }
        let eligible = select(&given, self.rules_kinds(), &[], env.limits.authority.executors);
        if !eligible.is_empty() {
            for project in self.projects.numbers().to_boxed() {
                if project != people::DEPLOYMENT
                    && !self.projects.deletions().contains(project)
                    && let Some(row) = self.bring_project(env, project, &eligible, &mut report)
                {
                    keep(&mut saves, row);
                }
            }
            self.bring_tasks(env, &eligible, &mut report, &mut saves);
        }
        save(saves, before_link, out);
        self.lifecycle.script_mut().brought = Some(report.finish(&given));
    }

    fn bring_tasks(
        &mut self,
        env: &Env<Limits>,
        given: &[Executor],
        report: &mut Report,
        saves: &mut Map<Key, Record>,
    ) {
        let live = self.tasks.view_tasks();
        let count = u32::try_from(live.len()).expect("bounded live tasks");
        let mut next = Queue::uncapped();
        let mut children: Map<u64, List<u64>> = Map::with_capacity(count);
        for row in live {
            match row.requester {
                tasks::Party::Task(creator) if self.tasks.task(creator).is_some() => {
                    if !children.contains_key(&creator) {
                        children.insert(creator, List::with_capacity(count)).expect("at most one creator per task");
                    }
                    children.get_mut(&creator).expect("creator present").push(row.number).expect("bounded live tasks");
                }
                tasks::Party::Task(_) | tasks::Party::Person(_) | tasks::Party::Deployment { .. } => {
                    next.push(row.number);
                }
            }
        }
        // Follow requester edges, not load order or a funding chain. Each reachable
        // task is queued once, after its creator's persisted authority is settled.
        for _ in 0..count {
            let Some(number) = next.pop() else { break };
            if let Some(kinds) = self.task_widening(env, given, report, number) {
                let (live, cold) = self.tasks.restore_delegation(number, kinds);
                keep(saves, Record::Tasks(live));
                keep(saves, Record::Tasks(cold));
            }
            if let Some(delegates) = children.remove(&number) {
                for number in delegates.into_boxed() {
                    next.push(number);
                }
            }
        }
    }

    fn task_widening(
        &self,
        env: &Env<Limits>,
        given: &[Executor],
        report: &mut Report,
        number: u64,
    ) -> Option<Box<[tasks::AuthorityExecutor]>> {
        let row = self.tasks.task(number).expect("live task");
        let held = &row.authority.delegation.kinds;
        if row.project == people::DEPLOYMENT
            || self.projects.deletions().contains(row.project)
            || held.is_empty()
            || task_ended(row)
        {
            return None;
        }
        let project = self.authority.policy(row.project)?;
        let ceiling = &project.ceiling.delegation.kinds;
        let (task_kinds, role_kinds) = match row.requester {
            tasks::Party::Task(creator) => {
                let creator = self.tasks.task(creator)?;
                if task_ended(creator) {
                    return None;
                }
                (creator.authority.delegation.kinds.as_ref(), &[][..])
            }
            tasks::Party::Person(person) => {
                let role = self.people.role(person, row.project)?;
                let authority = &self.authority.role(row.project, role.number())?.authority;
                (&[][..], authority.delegation.kinds.as_ref())
            }
            tasks::Party::Deployment { .. } => (&[][..], ceiling.as_ref()),
        };
        let mut additions = Additions::new(env.limits.tasks.executor_kinds, held.len(), env.limits.authority.executors);
        for &executor in given {
            let kind = task_kind(executor);
            if ceiling.contains(&executor)
                && !held.contains(&kind)
                && (task_kinds.contains(&kind) || role_kinds.contains(&executor))
            {
                additions.consider(executor);
            }
        }
        let Additions { gained, left } = additions;
        if !left.is_empty() {
            report.left(Left { list: Lacking::Task(number), executors: left.into_boxed(), why: LeftBy::Bound });
        }
        if gained.is_empty() {
            return None;
        }
        let mut widened = List::with_capacity(env.limits.tasks.executor_kinds);
        for &kind in held.as_ref() {
            widened.push(kind).expect("held task kinds fit");
        }
        for &executor in &gained {
            widened.push(task_kind(executor)).expect("widened task kinds fit");
            remember_executor(&mut report.executors, executor);
        }
        report.tasks = report.tasks.checked_add(1).expect("bounded live tasks");
        Some(widened.into_boxed())
    }

    fn rules_kinds(&self) -> &[Executor] {
        &self.settings.current().rules().ceiling.delegation.kinds
    }

    fn bring_change(
        &mut self,
        env: &Env<Limits>,
        setting: Setting,
        value: Value,
        released: &Released,
        widened: Widened,
        report: &mut Report,
    ) -> Option<Record> {
        let offered = self.checked_delegation(env, setting, value, &widened);
        report.setting(setting, widened, offered.is_ok(), &released.fresh);
        let offered = offered.ok()??;
        let mut stored = offered.clone();
        stored.set_name(released.name.as_deref());
        let changed = self.settings.current_mut().changes.get_mut(&setting).expect("stored change");
        changed.value = Some(offered);
        let changed = settings::Changed { value: Some(stored), revision: changed.revision };
        Some(Record::Core(CoreRecord::Settings(settings::Record::Changed { setting, changed })))
    }

    fn checked_delegation(
        &self,
        env: &Env<Limits>,
        setting: Setting,
        value: Value,
        widened: &Widened,
    ) -> Result<Option<Value>, settings::Failure> {
        if widened.gained.is_empty() {
            return Ok(None);
        }
        let item = settings::Item { setting, edit: Edit::Set(value) };
        settings::check::check_change_with_budgets(
            self.settings.current(),
            core::slice::from_ref(&item),
            self.settings.configured(),
            self.config.connectors(),
            &env.limits,
            self.counters.deployment.budgets,
        )?;
        match item.edit {
            Edit::Set(value) => Ok(Some(value)),
            Edit::Removed | Edit::Reset => unreachable!("delegation sets the checked value"),
        }
    }

    fn bring_project(
        &mut self,
        env: &Env<Limits>,
        project: u32,
        brought: &[Executor],
        report: &mut Report,
    ) -> Option<Record> {
        let mut value = self.configured_policy(project).expect("live project policy");
        let setting = Setting::ProjectPolicy { project };
        let widened = widen(setting, &mut value.policy, brought, env.limits.authority.executors);
        let checked = self.check_project_widening(env, project, value, &widened);
        report.setting(setting, widened, checked.is_ok(), brought);
        checked.ok().flatten()
    }

    fn check_project_widening(
        &mut self,
        env: &Env<Limits>,
        project: u32,
        value: crate::ConfiguredPolicy,
        widened: &Widened,
    ) -> Result<Option<Record>, ()> {
        let value = match self.checked_delegation(
            env,
            Setting::ProjectPolicy { project },
            Value::Policy(Box::new(value)),
            widened,
        ) {
            Ok(Some(Value::Policy(value))) => value,
            Ok(None) => return Ok(None),
            Err(_) => return Err(()),
            Ok(Some(
                Value::Charter(_)
                | Value::Overlay(_)
                | Value::Template(_)
                | Value::Model(_)
                | Value::Rules(_)
                | Value::Limits(_)
                | Value::Provider(_)
                | Value::Worker(_)
                | Value::Application(_),
            )) => unreachable!("delegation replaces the project policy"),
        };
        let rules = self.settings.current().rules();
        if !policy::role_models_fit(&value.policy, rules) {
            return Err(());
        }
        let Ok((snapshot, resize)) = self.check_policy_replacement(&env.limits, project, &value, rules) else {
            return Err(());
        };
        assert!(resize.period.is_none() && resize.pools.is_empty(), "bringing delegation never changes spend");
        self.commit_policy(project, value.policy, value.permissions, value.templates);
        let name = Box::from(self.project_name(project).expect("live project name"));
        Ok(Some(Record::People(people::Stored::Policy { project, name, value: snapshot })))
    }
}

fn task_kind(executor: Executor) -> tasks::AuthorityExecutor {
    match executor {
        Executor::Charter(number) => tasks::AuthorityExecutor::Charter(number),
        Executor::Procedure(number) => tasks::AuthorityExecutor::Procedure(number),
        Executor::Role(number) => tasks::AuthorityExecutor::Role(number),
        Executor::Job(number) => tasks::AuthorityExecutor::Job(number),
    }
}

fn task_ended(task: &tasks::TaskRecord) -> bool {
    match task.phase {
        tasks::Phase::Ended(_) => true,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => false,
    }
}

/// A list takes its candidates in release order until its own room is used.
struct Additions {
    gained: List<Executor>,
    left: List<Executor>,
}

impl Additions {
    fn new(limit: u32, held: usize, candidates: u32) -> Self {
        let held = u32::try_from(held).expect("held executor kinds are bounded");
        Self { gained: List::with_capacity(limit.saturating_sub(held)), left: List::with_capacity(candidates) }
    }

    fn consider(&mut self, executor: Executor) {
        if let Err(executor) = self.gained.push(executor) {
            self.left.push(executor).expect("at most the eligible executors");
        }
    }
}

struct Widened {
    gained: List<Executor>,
    left: List<Left>,
}

impl Widened {
    fn new(limit: u32, lists: u32) -> Self {
        Self { gained: List::with_capacity(limit), left: List::with_capacity(lists) }
    }

    fn include(&mut self, list: Lacking, kinds: &mut Box<[Executor]>, brought: &[Executor], ceiling: &[Executor]) {
        if kinds.is_empty() {
            return;
        }
        let limit = self.gained.capacity();
        let mut additions = Additions::new(limit, kinds.len(), limit);
        for &executor in brought {
            if ceiling.contains(&executor) && !kinds.contains(&executor) {
                additions.consider(executor);
            }
        }
        let Additions { gained, left } = additions;
        if !left.is_empty() {
            self.left
                .push(Left { list, executors: left.into_boxed(), why: LeftBy::Bound })
                .expect("one report per list");
        }
        if gained.is_empty() {
            return;
        }
        let mut union = List::with_capacity(limit);
        for &executor in kinds.as_ref() {
            union.push(executor).expect("held executor kinds fit");
        }
        for &executor in &gained {
            union.push(executor).expect("widened executor kinds fit");
            remember_executor(&mut self.gained, executor);
        }
        *kinds = union.into_boxed();
    }
}

// Brought is already filtered by the rules, even where a policy kept older kinds.
fn widen(setting: Setting, policy: &mut Policy, brought: &[Executor], limit: u32) -> Widened {
    let roles = u32::try_from(policy.roles.len()).expect("bounded policy roles");
    let mut widened = Widened::new(limit, roles.saturating_add(1));
    widened.include(Lacking::Ceiling(setting), &mut policy.ceiling.delegation.kinds, brought, brought);
    for role in &mut policy.roles {
        widened.include(
            Lacking::Role { setting, role: role.number },
            &mut role.authority.delegation.kinds,
            brought,
            &policy.ceiling.delegation.kinds,
        );
    }
    widened
}

fn keep(saves: &mut Map<Key, Record>, row: Record) {
    assert!(saves.insert(row.key(), row).expect("delegation write room").is_none(), "one widening per row");
}

fn save(mut saves: Map<Key, Record>, before_link: u32, out: &mut Queue<Output>) {
    if saves.is_empty() {
        return;
    }
    // A seed policy, a linked wait, or a release withdrawal can also save a widened row.
    // Keep only the widened form, which already includes those earlier changes.
    for position in 0..out.len() {
        let request = out.pop().expect("queued link output");
        match &request {
            Output::Port(Request::Write(Write::Save(row)))
                if position >= before_link && saves.contains_key(&row.key()) => {}
            Output::Port(
                Request::Write(
                    Write::Save(_)
                    | Write::Erase(_)
                    | Write::Output { .. }
                    | Write::DropTranscript { .. }
                    | Write::DropHistory { .. }
                    | Write::CopySettingsRevision(_)
                    | Write::Wires,
                )
                | Request::Ask(..)
                | Request::AskApplication(_)
                | Request::AskDecided(..)
                | Request::Held(_)
                | Request::Now(_),
            )
            | Output::Host(_) => out.push(request),
        }
    }
    for _ in 0..saves.len() {
        let (key, _) = saves.first().expect("counted delegation saves");
        let key = key.clone();
        let row = saves.remove(&key).expect("counted delegation save");
        out.push(Output::Port(Request::Write(Write::Save(row))));
    }
}
