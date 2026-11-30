//! Delegation brought to a project's stored policy (jig/docs/design/domain/engine/settings-store.md, 1).
use super::links::link_writes;
use crate::start::{Action, Phase};
use crate::tests::*;
use authority::Executor::{self, Charter, Procedure};

const PROJECT: u32 = 1;
const PARTY: u64 = 1;
const FIRST_TASK: u64 = 1;
const OWNER: usize = 0;
const READER: usize = 1;
const CHARTER: u32 = 2;
const OLD: [Executor; 2] = [Charter(1), Procedure(1)];
const X: Executor = Charter(CHARTER);
const Y: Executor = Procedure(2);
const WIDENED: [Executor; 4] = [OLD[0], OLD[1], X, Y];
const POLICY_KEY: Key = Key::People(people::Key::Policy(PROJECT));

fn configuration(rules: &[Executor], held: &[Executor], brought: &[Executor]) -> Config {
    let mut config = config(41);
    let mut charter = config.defaults.charters[0].clone();
    charter.number = CHARTER;
    config.defaults.charters = Box::new([config.defaults.charters[0].clone(), charter]);
    config.defaults.rules.ceiling.delegation.kinds = rules.into();
    config.defaults.brought = brought.into();
    let policy = &mut config.seed_projects[0].policy;
    policy.permissions = Box::new([people::PermissionRole { connector: 1, permission: 3, role: 0 }]);
    policy.policy.ceiling.delegation.kinds = held.into();
    let mut owner = policy.policy.roles[0].clone();
    owner.authority.delegation.kinds = held.into();
    let mut reader = owner.clone();
    reader.number = 3;
    reader.authority.delegation = authority::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    reader.requests = authority::Requests(0);
    reader.decides = authority::Proposals(0);
    policy.policy.roles = Box::new([owner, reader]);
    config
}

fn environment() -> Env<Limits> {
    let mut limits = limits();
    limits.tasks.charters = 2;
    limits.authority.roles = 2;
    limits.authority.executors = u32::try_from(WIDENED.len()).unwrap();
    Env { now: Time::ZERO, wall: Wall::EPOCH, limits }
}

fn stored(env: &Env<Limits>, rules: &[Executor], held: &[Executor]) -> Box<[Record]> {
    let mut core = new_core(configuration(rules, held, &[]), &env.limits).unwrap();
    let out = finish_start(&mut core, env);
    let mut header = core.counters.deployment();
    header.commits = 1;
    let mut rows = List::with_capacity(out.len().checked_add(1).expect("start outputs and one header"));
    rows.push(Record::Core(CoreRecord::Deployment(header))).unwrap();
    for request in out.into_boxed() {
        if let Output::Port(Request::Write(Write::Save(record))) = request {
            rows.push(record).unwrap();
        }
    }
    rows.into_boxed()
}

fn link(env: &Env<Limits>, rows: &[Record], rules: &[Executor]) -> (Core, Action, Box<[Write]>) {
    let mut core = new_core(configuration(rules, &OLD, &[X, Y]), &env.limits).unwrap();
    let _begin = core.start_begin(false, env.wall);
    for record in rows {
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

fn own(rows: &mut [Record]) -> &mut Record {
    for row in rows {
        if row.key() == POLICY_KEY {
            return row;
        }
    }
    panic!("stored project policy");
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
    assert_eq!(core.current.newest(), 1, "bringing delegation is not a revision");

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
    assert_eq!(core.current.newest(), 2, "only the rules change makes a revision");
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
    assert_eq!(task.executor, tasks::Executor::Agent { charter: CHARTER });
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
