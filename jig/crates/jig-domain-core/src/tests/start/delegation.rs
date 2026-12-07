//! Delegation brought to stored settings and live work (jig/docs/design/domain/engine/settings-store.md, 1).
use super::links::link_writes;
use crate::tests::*;
use crate::{
    settings::{self, Lacking, Left, LeftBy},
    start::{Action, Phase},
};
use authority::Executor::{self, Charter, Procedure};

const PROJECT: u32 = 1;
const PARTY: u64 = 1;
const FIRST_TASK: u64 = 1;
const OWNER: usize = 0;
const READER: usize = 1;
const READER_ROLE: u32 = 3;
const CHARTER: u32 = 2;
const OLD: [Executor; 2] = [Charter(1), Procedure(1)];
const X: Executor = Charter(CHARTER);
const Y: Executor = Procedure(2);
const WIDENED: [Executor; 4] = [OLD[0], OLD[1], X, Y];
const POLICY_KEY: Key = Key::People(people::Key::Policy(PROJECT));
const PROJECT_SETTING: settings::Setting = settings::Setting::ProjectPolicy { project: PROJECT };

fn configuration(rules: &[Executor], held: &[Executor], brought: &[Executor]) -> Config {
    let mut config = config(41);
    let mut charter = config.defaults.charters[0].clone();
    charter.number = CHARTER;
    config.defaults.charters = Box::new([config.defaults.charters[0].clone(), charter]);
    config.defaults.rules.ceiling.delegation.kinds = rules.into();
    config.defaults.rules.ceiling.delegation.tasks = LIVE_TREE_LIMIT;
    config.defaults.brought = brought.into();
    let policy = &mut config.seed_projects[0].policy;
    policy.permissions = Box::new([people::PermissionRole { connector: 1, permission: 3, role: 0 }]);
    policy.policy.ceiling.delegation.kinds = held.into();
    policy.policy.ceiling.delegation.tasks = LIVE_TREE_LIMIT;
    let mut owner = policy.policy.roles[0].clone();
    owner.authority.delegation.kinds = held.into();
    owner.authority.delegation.tasks = LIVE_TREE_LIMIT;
    let mut reader = owner.clone();
    reader.number = READER_ROLE;
    reader.authority.delegation = authority::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    reader.requests = authority::Requests(0);
    reader.decides = authority::Proposals(0);
    policy.policy.roles = Box::new([owner, reader]);
    config
}

fn environment() -> Env<Limits> {
    let mut limits = limits();
    limits.tasks.charters = CHARTER;
    limits.tasks.tasks = LIVE_TREE_LIMIT;
    limits.tasks.project_tasks = LIVE_TREE_LIMIT;
    limits.tasks.tree_tasks = LIVE_TREE_LIMIT;
    limits.tasks.delegates = DELEGATE_ROOM;
    limits.tasks.batch = CHILDREN;
    // Every child reserves one result in the requester's inbox.
    limits.tasks.inbox_bytes = DELEGATE_ROOM.checked_mul(limits.tasks.result_bytes).unwrap();
    limits.authority.roles = 2;
    let executors = u32::try_from(WIDENED.len()).unwrap();
    limits.authority.executors = executors;
    limits.tasks.executor_kinds = executors;
    Env { now: Time::ZERO, wall: Wall::EPOCH, limits }
}

type Rows = alloc::collections::BTreeMap<Key, Record>;

fn stored(env: &Env<Limits>, rules: &[Executor], held: &[Executor]) -> Rows {
    seeded(env, configuration(rules, held, &[])).1
}

fn seeded(env: &Env<Limits>, config: Config) -> (Core, Rows) {
    let mut core = new_core(config, &env.limits).unwrap();
    let out = finish_start(&mut core, env);
    let mut header = core.counters.deployment();
    header.commits = 1;
    let mut rows = Rows::new();
    rows.insert(Key::Core(CoreKey::Deployment), Record::Core(CoreRecord::Deployment(header)));
    for request in out.into_boxed() {
        if let Output::Port(Request::Write(Write::Save(record))) = request {
            rows.insert(record.key(), record);
        }
    }
    (core, rows)
}

fn link(env: &Env<Limits>, rows: &Rows, rules: &[Executor]) -> (Core, Action, Box<[Write]>) {
    link_with(env, rows, configuration(rules, &OLD, &[X, Y]))
}

fn link_with(env: &Env<Limits>, rows: &Rows, config: Config) -> (Core, Action, Box<[Write]>) {
    let mut core = new_core(config, &env.limits).unwrap();
    let _begin = core.start_begin(false, env.wall);
    for record in rows.values() {
        if let Record::Tasks(row) = record
            && !row.key().live()
        {
            continue;
        }
        let (Restore::Kept | Restore::Deployment { .. }) = core.restore(env, record.clone()) else {
            panic!("kept row {:?}", record.key());
        };
    }
    let mut out = Queue::uncapped();
    let action = link_writes(&mut core, env, &mut out);
    let mut writes = List::with_capacity(out.len());
    for request in out.into_boxed() {
        if let Output::Port(Request::Write(write)) = request {
            writes.push(write).unwrap();
        }
    }
    (core, action, writes.into_boxed())
}

fn own(rows: &mut Rows) -> &mut Record {
    rows.get_mut(&POLICY_KEY).expect("stored project policy")
}

fn policy(core: &Core) -> &authority::Policy {
    core.authority.policy(PROJECT).expect("live project policy")
}

#[test]
fn brought_delegation_is_saved_once_without_a_settings_revision() {
    let env = environment();
    let mut rows = stored(&env, &WIDENED, &OLD);
    let (mut core, action, writes) = link(&env, &rows, &WIDENED);
    let Action::Commit(continuation) = action else { panic!("policy needs a Link commit: {action:?}") };
    let [Write::Save(row)] = writes.as_ref() else { panic!("one policy save, no revision: {writes:?}") };
    assert_eq!(row.key(), POLICY_KEY);
    assert_eq!(policy(&core).ceiling.delegation.kinds.as_ref(), &WIDENED);
    assert_eq!(policy(&core).roles[OWNER].authority.delegation.kinds.as_ref(), &WIDENED);
    assert!(policy(&core).roles[READER].authority.delegation.kinds.is_empty());
    super::step_phase(core.start_resume(&env, continuation, &mut Queue::uncapped()), Phase::Sweep);
    assert_eq!(core.settings.current().newest(), 1, "bringing delegation is not a revision");

    *own(&mut rows) = row.clone();
    let (second, action, writes) = link(&env, &rows, &WIDENED);
    super::step_phase(action, Phase::Sweep);
    assert!(writes.is_empty(), "an already widened policy needs no write");
    assert_eq!(second.configured_policy(PROJECT), core.configured_policy(PROJECT));
}

#[test]
fn bringing_delegation_uses_the_released_rules_ceiling() {
    let env = environment();
    let rows = stored(&env, &[OLD[0], OLD[1], Y], &OLD);
    let allowed = [OLD[0], OLD[1], X];
    let (core, action, writes) = link(&env, &rows, &allowed);
    let Action::Commit(_) = action else { panic!("the release commits: {action:?}") };
    assert_eq!(policy(&core).ceiling.delegation.kinds.as_ref(), &allowed);
    assert_eq!(policy(&core).roles[OWNER].authority.delegation.kinds.as_ref(), &allowed);
    let mut saved = false;
    for write in &writes {
        if let Write::Save(row) = write {
            saved |= row.key() == POLICY_KEY;
        }
    }
    assert!(saved, "the policy is in the release commit");
    assert_eq!(core.settings.current().newest(), 2, "only the rules change makes a revision");
}

#[test]
fn an_oversized_widening_keeps_the_stored_policy() {
    let mut env = environment();
    let mut rows = stored(&env, &WIDENED, &OLD);
    let Record::People(people::Stored::Policy { value, .. }) = own(&mut rows) else { panic!("policy row") };
    env.limits.policy_bytes = people::policy_bytes(value).expect("the old policy fits exactly");
    let (mut core, action, writes) = link(&env, &rows, &WIDENED);
    assert!(writes.is_empty(), "an invalid widening saves nothing");
    assert_eq!(policy(&core).ceiling.delegation.kinds.as_ref(), &OLD);
    assert_eq!(policy(&core).roles[OWNER].authority.delegation.kinds.as_ref(), &OLD);
    drop(finish_started(&mut core, &env, action));
    assert!(core.start_opened());
    assert_eq!(
        core.settings_brought(),
        &settings::Brought {
            left: Box::new([Left {
                list: Lacking::Ceiling(PROJECT_SETTING),
                executors: Box::new([X, Y]),
                why: LeftBy::Check
            }]),
            ..settings::Brought::default()
        }
    );
}

#[test]
fn a_project_owner_can_create_with_a_brought_executor() {
    let env = environment();
    let rows = stored(&env, &WIDENED, &OLD);
    let (mut core, action, _) = link(&env, &rows, &WIDENED);
    drop(finish_started(&mut core, &env, action));
    settle_fleet(&mut core.fleet, &env.with(env.limits.fleet));
    let sign_in = signed_in(&mut core, &env);
    drop(step(
        &mut core,
        &env,
        CoreEvent::Application(application::In::Period { project: PROJECT, period: 1, budget: 1000, next: None }),
    ));
    let mut member = fixtures::member(b"New charter", 100);
    member.executor = people::TaskExecutor::Agent { charter: CHARTER };
    let out = step(
        &mut core,
        &env,
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(Token::new(3)), sign_in, key: [1; 16] },
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                ops::Op::Create { batch: ops::Batch::People(Box::new([member])) },
            )),
            carrying: None,
            models: Box::new([]),
        },
    );
    let Some(task) = core.tasks.task(FIRST_TASK) else { panic!("new task not admitted: {out:?}") };
    assert_eq!(task.executor(), tasks::Executor::Agent { charter: CHARTER });
}

const POLICY_NUMBER: u32 = 1;
const DEFAULT_POLICY: settings::Setting = settings::Setting::Policy(POLICY_NUMBER);
const INITIAL_REVISION: u32 = 1;
const POLICY_NAME: &[u8] = b"projects";
const RELEASED_POLICY_NAME: &[u8] = b"new-projects";
const GAIN_X: [Executor; 3] = [OLD[0], OLD[1], X];
const ONE_SLOT: [Executor; 3] = [OLD[0], OLD[1], OLD[0]];
const FULL_WITHOUT_X: [Executor; 4] = [OLD[0], OLD[1], OLD[0], OLD[1]];

fn with_policy(rules: &[Executor], brought: &[Executor], name: &[u8]) -> Config {
    let mut config = configuration(rules, &OLD, brought);
    let mut default = config.seed_projects[0].policy.clone();
    default.name = Some(name.into());
    default.policy.ceiling.delegation.kinds = rules.into();
    default.policy.roles[OWNER].authority.delegation.kinds = rules.into();
    config.defaults.policies = Map::with_capacity(1);
    config.defaults.policies.insert(POLICY_NUMBER, default).unwrap();
    config
}

fn changed(setting: settings::Setting, value: settings::Value) -> Record {
    Record::Core(CoreRecord::Settings(settings::Record::Changed {
        setting,
        changed: settings::Changed { revision: INITIAL_REVISION, value: Some(value) },
    }))
}

fn edited_deployment(env: &Env<Limits>, old_defaults: &[Executor], edited_rules: &[Executor]) -> (Core, Rows) {
    let owner = configuration(edited_rules, &OLD, &[]);
    let (core, mut rows) = seeded(env, with_policy(old_defaults, &[], POLICY_NAME));
    for row in [
        changed(settings::Setting::Rules, settings::Value::Rules(Box::new(owner.defaults.rules))),
        changed(DEFAULT_POLICY, settings::Value::Policy(Box::new(owner.seed_projects[0].policy.clone()))),
    ] {
        rows.insert(row.key(), row);
    }
    (core, rows)
}

fn apply_saves(rows: &mut Rows, writes: &[Write]) {
    for write in writes {
        match write {
            Write::Save(row) => {
                rows.insert(row.key(), row.clone());
            }
            Write::Erase(key) => {
                rows.remove(key);
            }
            Write::CopySettingsRevision(_) | Write::Wires => {}
            Write::Output { .. } | Write::DropTranscript { .. } | Write::DropHistory { .. } => {
                panic!("unexpected startup write {write:?}")
            }
        }
    }
}

fn saved(writes: &[Write], key: Key) -> Option<&Record> {
    let mut found = None;
    for write in writes {
        if let Write::Save(row) = write
            && row.key() == key
        {
            assert!(found.replace(row).is_none(), "one save for {key:?}");
        }
    }
    found
}

#[test]
fn only_new_default_executors_widen_the_deployments_changes() {
    let env = environment();
    let (mut source, mut rows) = edited_deployment(&env, &OLD, &OLD);
    make_live_tree(&mut source, &env, &mut rows, &OLD_TASK_KINDS, &OLD_TASK_KINDS);
    let (mut core, action, writes) = link_with(&env, &rows, with_policy(&GAIN_X, &[X], RELEASED_POLICY_NAME));
    assert_eq!(core.settings_brought(), &settings::Brought::default(), "Link has not opened decisions");
    let opened = finish_started(&mut core, &env, action);
    let expected = settings::Brought {
        executors: Box::new([X]),
        gained: Box::new([DEFAULT_POLICY, settings::Setting::Rules, PROJECT_SETTING]),
        tasks: WIDENED_TASKS,
        ..settings::Brought::default()
    };
    assert_eq!(core.settings_brought(), &expected);
    let mut reports = 0_u32;
    for request in &opened {
        if let Output::Port(Request::Now(Peer::Application(application::Out::SettingsBrought(brought)))) = request {
            reports = reports.checked_add(1).expect("bounded start outputs");
            assert_eq!(brought.as_ref(), &expected);
        }
    }
    assert_eq!(reports, 1, "Open tells the application the brought counts once");
    assert_eq!(core.settings.current().newest(), INITIAL_REVISION, "both effective settings follow stored changes");
    let rules = configuration(&GAIN_X, &OLD, &[]).defaults.rules;
    assert_eq!(core.authority.rules(), &rules);
    let rules = changed(settings::Setting::Rules, settings::Value::Rules(Box::new(rules)));
    assert_eq!(saved(&writes, rules.key()), Some(&rules));
    let policy = configuration(&GAIN_X, &GAIN_X, &[]).seed_projects[0].policy.clone();
    let stored = changed(DEFAULT_POLICY, settings::Value::Policy(Box::new(policy.clone())));
    assert_eq!(saved(&writes, stored.key()), Some(&stored), "do not persist the filled default name");
    let mut offered = policy;
    offered.name = Some(RELEASED_POLICY_NAME.into());
    assert_eq!(core.settings.current().value(DEFAULT_POLICY), Some(&settings::Value::Policy(Box::new(offered))));

    apply_saves(&mut rows, &writes);
    let (mut again, action, writes) = link_with(&env, &rows, with_policy(&GAIN_X, &[X], RELEASED_POLICY_NAME));
    assert!(writes.is_empty(), "already committed authority needs no Link writes: {writes:?}");
    drop(finish_started(&mut again, &env, action));
    assert_eq!(again.settings_brought(), &settings::Brought::default());
}

#[test]
fn an_executor_removed_from_a_previous_default_stays_out() {
    let env = environment();
    let (_, rows) = edited_deployment(&env, &GAIN_X, &OLD);
    let (mut core, action, writes) = link_with(&env, &rows, with_policy(&GAIN_X, &[X], POLICY_NAME));
    drop(finish_started(&mut core, &env, action));
    assert_eq!(core.authority.rules().ceiling.delegation.kinds.as_ref(), &OLD);
    assert!(writes.is_empty(), "the owner removed the executor: {writes:?}");
    assert_eq!(core.settings_brought(), &settings::Brought::default());
}

#[test]
fn an_empty_project_ceiling_stays_empty() {
    let env = environment();
    let rows = stored(&env, &WIDENED, &[]);
    let (mut core, action, writes) = link(&env, &rows, &WIDENED);
    drop(finish_started(&mut core, &env, action));
    assert!(policy(&core).ceiling.delegation.kinds.is_empty());
    assert!(policy(&core).roles[OWNER].authority.delegation.kinds.is_empty());
    assert!(writes.is_empty(), "empty lists need no write");
}

#[test]
fn a_nearly_full_rules_list_takes_the_first_executor() {
    let env = environment();
    let (_, rows) = edited_deployment(&env, &OLD, &ONE_SLOT);
    let (mut core, action, _) = link_with(&env, &rows, with_policy(&WIDENED, &[Y, X], POLICY_NAME));
    drop(finish_started(&mut core, &env, action));
    assert_eq!(core.authority.rules().ceiling.delegation.kinds.as_ref(), &[OLD[0], OLD[1], OLD[0], Y]);
    assert_eq!(
        core.settings_brought(),
        &settings::Brought {
            executors: Box::new([Y]),
            gained: Box::new([DEFAULT_POLICY, settings::Setting::Rules, PROJECT_SETTING]),
            left: Box::new([Left {
                list: Lacking::Ceiling(settings::Setting::Rules),
                executors: Box::new([X]),
                why: LeftBy::Bound
            }]),
            ..settings::Brought::default()
        }
    );
}

#[test]
fn a_full_role_does_not_block_another_roles_gain() {
    let env = environment();
    let mut initial = configuration(&WIDENED, &OLD, &[]);
    initial.seed_projects[0].policy.policy.roles[READER].authority.delegation.kinds = FULL_WITHOUT_X.into();
    let (_, rows) = seeded(&env, initial);
    let brought = [Y, X, Y];
    let (mut core, action, writes) = link_with(&env, &rows, configuration(&WIDENED, &OLD, &brought));
    drop(finish_started(&mut core, &env, action));
    let expected = [OLD[0], OLD[1], Y, X];
    let current = policy(&core);
    assert_eq!(current.ceiling.delegation.kinds.as_ref(), &expected);
    assert_eq!(current.roles[OWNER].authority.delegation.kinds.as_ref(), &expected);
    assert_eq!(current.roles[READER].authority.delegation.kinds.as_ref(), &FULL_WITHOUT_X);
    assert!(saved(&writes, POLICY_KEY).is_some());
    assert_eq!(
        core.settings_brought(),
        &settings::Brought {
            executors: Box::new([Y, X]),
            gained: Box::new([PROJECT_SETTING]),
            left: Box::new([Left {
                list: Lacking::Role { setting: PROJECT_SETTING, role: READER_ROLE },
                executors: Box::new([Y, X]),
                why: LeftBy::Bound
            }]),
            ..settings::Brought::default()
        }
    );
}

const CHILD: u64 = 2;
const NONDELEGATING: u64 = 3;
const NEW_DELEGATE: u64 = 4;
const WIDENED_TASKS: u32 = 2; // Root and one delegate; the other has no executor kinds.
const CHILDREN: u32 = 2; // One delegating child and one with an empty list.
const DELEGATE_ROOM: u32 = 3; // Two existing children and room for one more.
const LIVE_TREE_LIMIT: u32 = 4; // The root and its three delegates.
const PERIOD: u64 = 1;
const PROJECT_FUNDS: tasks::Funder = tasks::Funder::Period { project: PROJECT, period: PERIOD };
const ROOT_FUNDS: tasks::Funder = tasks::Funder::Task(FIRST_TASK);
const PERIOD_BUDGET: u64 = 1_000;
const TASK_X: tasks::AuthorityExecutor = tasks::AuthorityExecutor::Charter(CHARTER);
const OLD_TASK_KINDS: [tasks::AuthorityExecutor; 2] =
    [tasks::AuthorityExecutor::Charter(1), tasks::AuthorityExecutor::Procedure(1)];
const TASK_GAIN_X: [tasks::AuthorityExecutor; 3] = [OLD_TASK_KINDS[0], OLD_TASK_KINDS[1], TASK_X];

fn keep_task_writes(core: &mut Core, env: &Env<Limits>, rows: &mut Rows, event: tasks::Event) {
    let mut out = Queue::uncapped();
    tasks::step(&mut core.tasks, &env.with(env.limits.tasks), event, &mut out);
    for request in out.into_boxed() {
        if let tasks::Request::Refused { ref problem, .. } = request {
            panic!("fixture task refused: {problem:?}");
        }
        if let tasks::Request::Save { record } = request
            && record.key().live()
        {
            let row = Record::Tasks(record);
            rows.insert(row.key(), row);
        }
    }
}

fn task_pair(
    core: &Core,
    root_kinds: &[tasks::AuthorityExecutor],
    child_kinds: &[tasks::AuthorityExecutor],
) -> (tasks::New, [tasks::New; 2]) {
    let mut root = new_row(core, FIRST_TASK, PROJECT_FUNDS, None);
    root.authority.delegation.kinds = root_kinds.into();
    root.authority.delegation.tasks = DELEGATE_ROOM;
    let mut child = new_row(core, CHILD, ROOT_FUNDS, None);
    child.authority.delegation = tasks::Delegation { kinds: child_kinds.into(), tasks: 0, depth: 0 };
    let mut empty = child.clone();
    empty.number = NONDELEGATING;
    empty.authority.delegation.kinds = Box::new([]);
    (root, [child, empty])
}

fn make_batch(creator: tasks::Party, batch: Box<[tasks::New]>) -> tasks::Event {
    tasks::Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: ReplyTo::new(Token::new(1)),
        creator,
        batch,
    }
}

fn make_live_tree(
    core: &mut Core,
    env: &Env<Limits>,
    rows: &mut Rows,
    root: &[tasks::AuthorityExecutor],
    child: &[tasks::AuthorityExecutor],
) {
    keep_task_writes(
        core,
        env,
        rows,
        tasks::Event::OpenPeriod {
            reply_to: ReplyTo::new(Token::new(1)),
            project: PROJECT,
            period: PERIOD,
            budget: PERIOD_BUDGET,
        },
    );
    let (root, children) = task_pair(core, root, child);
    keep_task_writes(core, env, rows, make_batch(tasks::Party::Person(PARTY), Box::new([root])));
    keep_task_writes(core, env, rows, make_batch(tasks::Party::Task(FIRST_TASK), Box::new(children)));
    let Some(Record::Core(CoreRecord::Deployment(header))) = rows.get_mut(&Key::Core(CoreKey::Deployment)) else {
        panic!("deployment header");
    };
    header.tasks = NONDELEGATING;
}

fn old_tree(env: &Env<Limits>, child: &[tasks::AuthorityExecutor]) -> (Core, Rows) {
    let (mut source, mut rows) = seeded(env, configuration(&GAIN_X, &OLD, &[]));
    make_live_tree(&mut source, env, &mut rows, &OLD_TASK_KINDS, child);
    (source, rows)
}

fn assert_widened_task(rows: &Rows, core: &Core, writes: &[Write], number: u64, kinds: &[tasks::AuthorityExecutor]) {
    let key = Key::Tasks(tasks::Key::Live(number));
    let Some(Record::Tasks(tasks::Stored::Live(before))) = rows.get(&key) else { panic!("stored task {number}") };
    let mut expected = *before.clone();
    expected.authority.delegation.kinds = kinds.into();
    assert_eq!(core.tasks.task(number), Some(&expected), "widen only the task's kinds");
    assert_eq!(saved(writes, key), Some(&Record::Tasks(tasks::Stored::Live(Box::new(expected.clone())))));
    assert_eq!(
        saved(writes, Key::Tasks(tasks::Key::LiveCold(number))),
        Some(&Record::Tasks(tasks::Stored::LiveCold {
            number,
            spec: Box::new(expected.spec),
            contract: expected.contract,
            authority: expected.authority,
            instructions: match before.instructions() {
                Some(words) => Some(Box::from(words)),
                None => None,
            },
        }))
    );
}

#[test]
fn live_work_gains_only_the_executor_kinds() {
    let mut env = environment();
    let (mut source, mut rows) = old_tree(&env, &OLD_TASK_KINDS);
    keep_task_writes(&mut source, &env, &mut rows, tasks::Event::HoldTask { task: CHILD, why: tasks::Hold::Budget });
    env.wall = Wall::from_nanos(100);
    let (core, action, writes) = link(&env, &rows, &GAIN_X);
    let Action::Commit(_) = action else { panic!("widened tasks commit at Link: {action:?}") };
    assert_widened_task(&rows, &core, &writes, FIRST_TASK, &TASK_GAIN_X);
    assert_widened_task(&rows, &core, &writes, CHILD, &TASK_GAIN_X);
    assert!(core.tasks.task(NONDELEGATING).unwrap().authority.delegation.kinds.is_empty());
    assert!(saved(&writes, Key::Tasks(tasks::Key::Live(NONDELEGATING))).is_none());
}

const STORED_KINDS: [tasks::AuthorityExecutor; 3] =
    [tasks::AuthorityExecutor::Charter(4), tasks::AuthorityExecutor::Charter(19), tasks::AuthorityExecutor::Job(5)];
const FULL_CEILING: [Executor; 3] = [Executor::Job(5), Charter(19), Charter(4)];

fn hand_down_fixture() -> (Env<Limits>, Core, Rows) {
    let mut env = environment();
    env.limits.tasks.charters = 19;
    let mut config = configuration(&FULL_CEILING, &FULL_CEILING, &[]);
    config.defaults.charters = [1, 4, 19]
        .map(|number| {
            let mut charter = config.defaults.charters[0].clone();
            charter.number = number;
            charter
        })
        .into();
    let (core, rows) = seeded(&env, config);
    (env, core, rows)
}

fn narrow_rules(core: &mut Core) {
    let mut out = Queue::uncapped();
    let mut rules = core.authority.rules().clone();
    rules.ceiling.delegation.kinds = Box::new([Executor::Job(5), Charter(4)]);
    authority::step(&mut core.authority, authority::Event::Rules(Box::new(rules)), &mut out);
    assert!(out.is_empty());
}

#[test]
fn handed_down_intersects_both_live_ceilings_in_stored_order() {
    let (env, mut core, mut rows) = hand_down_fixture();
    make_live_tree(&mut core, &env, &mut rows, &STORED_KINDS, &STORED_KINDS);
    let stored = core.tasks.delegation(FIRST_TASK).unwrap();
    assert_eq!(stored.authority.delegation.kinds.as_ref(), STORED_KINDS);
    assert_eq!(core.handed_down(FIRST_TASK), Some(stored.clone()));

    narrow_rules(&mut core);
    let mut expected = stored.clone();
    expected.authority.delegation.kinds = Box::new([STORED_KINDS[0], STORED_KINDS[2]]);
    assert_eq!(core.handed_down(FIRST_TASK), Some(expected.clone()));

    let mut policy = policy(&core).clone();
    policy.ceiling.delegation.kinds = Box::new([Charter(4)]);
    policy.roles[OWNER].authority.delegation.kinds = Box::new([Charter(4)]);
    let mut out = Queue::uncapped();
    authority::step(&mut core.authority, authority::Event::Policy { project: PROJECT, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Changed { project: PROJECT }));
    expected.authority.delegation.kinds = Box::new([STORED_KINDS[0]]);
    assert_eq!(core.handed_down(FIRST_TASK), Some(expected));
    assert_eq!(core.tasks.delegation(FIRST_TASK), Some(stored));

    let empty = core.tasks.delegation(NONDELEGATING).unwrap();
    assert!(empty.authority.delegation.kinds.is_empty());
    assert_eq!(core.handed_down(NONDELEGATING), Some(empty));
    assert_eq!(core.handed_down(NEW_DELEGATE), None);
}

#[test]
fn handed_down_outside_a_project_uses_the_rules_alone() {
    let (env, mut core, mut rows) = hand_down_fixture();
    let project = authority::NO_PROJECT;
    keep_task_writes(
        &mut core,
        &env,
        &mut rows,
        tasks::Event::OpenPeriod {
            reply_to: ReplyTo::new(Token::new(1)),
            project,
            period: PERIOD,
            budget: PERIOD_BUDGET,
        },
    );
    let mut task = new_row(&core, FIRST_TASK, tasks::Funder::Period { project, period: PERIOD }, None);
    task.project = project;
    task.authority.delegation.kinds = Box::new(STORED_KINDS);
    keep_task_writes(&mut core, &env, &mut rows, make_batch(tasks::Party::Person(PARTY), Box::new([task])));
    let mut expected = core.tasks.delegation(FIRST_TASK).unwrap();
    narrow_rules(&mut core);
    expected.authority.delegation.kinds = Box::new([STORED_KINDS[0], STORED_KINDS[2]]);
    assert_eq!(core.handed_down(FIRST_TASK), Some(expected));
}

#[test]
fn a_bound_creator_cannot_pass_the_executor_down() {
    let mut env = environment();
    env.limits.tasks.executor_kinds = u32::try_from(OLD_TASK_KINDS.len()).unwrap();
    let child = [OLD_TASK_KINDS[0]]; // Room for X, but only if the creator holds it.
    let (_, rows) = old_tree(&env, &child);
    let (mut core, action, writes) = link(&env, &rows, &GAIN_X);
    drop(finish_started(&mut core, &env, action));
    assert_eq!(core.tasks.task(FIRST_TASK).unwrap().authority.delegation.kinds.as_ref(), &OLD_TASK_KINDS);
    assert_eq!(core.tasks.task(CHILD).unwrap().authority.delegation.kinds.as_ref(), &child);
    assert!(saved(&writes, Key::Tasks(tasks::Key::Live(FIRST_TASK))).is_none());
    assert!(saved(&writes, Key::Tasks(tasks::Key::Live(CHILD))).is_none());
    assert_eq!(
        core.settings_brought(),
        &settings::Brought {
            executors: Box::new([X]),
            gained: Box::new([PROJECT_SETTING]),
            left: Box::new([Left { list: Lacking::Task(FIRST_TASK), executors: Box::new([X]), why: LeftBy::Bound }]),
            ..settings::Brought::default()
        }
    );
}

fn new_delegate(core: &Core) -> Delegate {
    let row = new_row(core, NEW_DELEGATE, ROOT_FUNDS, None);
    Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Deployment,
        executor: tasks::Executor::Agent { charter: CHARTER },
        spec: row.spec,
        contract: row.contract,
        authority: tasks::Authority {
            delegation: tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            ..row.authority
        },
        deadline: row.deadline,
        llm: row.llm,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: None,
        tracked: None,
        label: row.label,
        flags: row.flags,
        budget: people::Budget::Named,
    }
}

#[test]
fn a_restored_root_can_delegate_with_a_brought_executor() {
    const ATTEMPT: u64 = 1;
    const CALL: CallKey = CallKey { task: FIRST_TASK, attempt: ATTEMPT, completion: 1, position: 0 };
    let env = environment();
    let (_, rows) = old_tree(&env, &OLD_TASK_KINDS);
    let (mut core, action, _) = link(&env, &rows, &GAIN_X);
    drop(finish_started(&mut core, &env, action));
    settle_fleet(&mut core.fleet, &env.with(env.limits.fleet));
    core.runs.seed_proof(FIRST_TASK, RunProof::claimed(FIRST_TASK, ATTEMPT, 1, None, fleet::HostKind::Worker));
    let batch = Box::new([new_delegate(&core)]);
    let out = step(
        &mut core,
        &env,
        CoreEvent::run_act(
            CALL,
            ReplyTo::new(Token::new(4)),
            PROJECT,
            ops::Op::Create { batch: ops::Batch::Tasks(batch) },
            None,
        ),
    );
    let Some(task) = core.tasks.task(NEW_DELEGATE) else { panic!("delegate not admitted: {out:?}") };
    assert_eq!(task.executor(), tasks::Executor::Agent { charter: CHARTER });
    assert_eq!(task.requester, tasks::Party::Task(FIRST_TASK));
}

fn signed_in(core: &mut Core, env: &Env<Limits>) -> u64 {
    let identity = core.people.identity(PARTY).expect("seed owner identity").clone();
    let out = step(
        core,
        env,
        CoreEvent::Party(crate::engine::party::In::SignIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(2)),
            identity,
        }),
    );
    for request in out.into_boxed() {
        if let Output::Port(Request::Held(held)) = request
            && let Peer::Party(crate::engine::party::Out::Reply {
                reply: people::Reply::SignedIn { sign_in, .. }, ..
            }) = held
        {
            return sign_in;
        }
    }
    panic!("owner sign-in");
}
