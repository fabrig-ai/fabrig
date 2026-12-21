//! What counts as work started outside a way, and who may start it raw.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare tables with vectors"
)]
use super::*;
use jig_domain_contract::ops::AncestorContext;
use skein_lib::{Env, List, Queue, Time, Wall};
use temper_engine_step_kit::{goal_hold, project_charters::owned_repository, start::limits};

const CONNECTOR: u16 = 1;
/// A project with no repository at all.
const BARE: u32 = 7;
/// A project whose home is writable.
const HOMED: u32 = 5;
/// A project whose only repository is writable and named, but is no home.
const NAMED: u32 = 6;
/// A project whose only repository is read-only.
const READ_ONLY: u32 = 9;

fn tag(forge: u16) -> u64 {
    u64::from(forge) << 32 | 1
}

fn adopted() -> forge::Domain {
    let mut limits = limits();
    limits.forge.repositories = 4;
    limits.forge.client.repositories = 4;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
    let mut configured = List::with_capacity(3);
    for number in [1, 3, 4] {
        let row = forge::Configured {
            admin_connect: false,
            bot: Box::new([]),
            owned: None,
            git: Box::new([]),
            web: None,
            read_only: false,
            number,
            kind: forge::Kind::Forgejo,
            mode: forge::Mode::Owned,
            asked: true,
        };
        configured.push(row).expect("bounded forges");
    }
    let configured = configured.into_boxed();
    let mut forge =
        forge::Domain::new(&env.limits.forge, 7, config, &[], &configured, false).expect("bounded forge fixture");
    forge.restore_begin(env.wall);
    let named = forge::Repository { project: NAMED, name: b"named".as_slice().into(), ..owned_repository(3) };
    let mut read = owned_repository(4);
    read.project = READ_ONLY;
    read.kinds.push = false;
    for row in [owned_repository(1), named, read] {
        let record = forge::Event::Restore { record: forge::Stored::Repository(row) };
        forge::step(&mut forge, &env.with(env.limits.forge), record, &mut Queue::uncapped());
    }
    let restored = forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic };
    forge::step(&mut forge, &env.with(env.limits.forge), restored, &mut Queue::uncapped());
    forge
}

fn plain() -> Agent {
    Agent { exempt: false, tracked: false, delegates: false, symbols: false }
}

fn names(forge: u16) -> Vec<tasks::Parameter> {
    vec![tasks::Parameter::Resource { name: 1, connector: CONNECTOR, resource: tag(forge) }]
}

#[test]
fn only_a_procedure_or_an_agent_that_holds_or_directs_is_work_outside_a_way() {
    let forge = adopted();
    let charter = tasks::Executor::Agent { charter: 2 };
    let answer = tasks::Executor::Person(tasks::PersonAddress::Role(0));
    let procedure = tasks::Executor::Procedure { connector: CONNECTOR, code: 2 };
    let held = names(3);
    let other = names(4);
    let nothing = Vec::new();
    // (what, executor, its agent facts, project, its parameters, whether it is work)
    let cases = [
        ("a procedure", procedure, plain(), BARE, &nothing, true),
        (
            "a person's answer",
            answer,
            Agent { tracked: true, delegates: true, symbols: true, ..plain() },
            HOMED,
            &nothing,
            false,
        ),
        ("a plain agent in a project with no repository", charter, plain(), BARE, &nothing, false),
        ("a tracked agent", charter, Agent { tracked: true, ..plain() }, BARE, &nothing, true),
        ("an agent that delegates", charter, Agent { delegates: true, ..plain() }, BARE, &nothing, true),
        ("an agent with symbolic grants", charter, Agent { symbols: true, ..plain() }, BARE, &nothing, true),
        ("a plain agent where the home is writable", charter, plain(), HOMED, &nothing, true),
        ("a plain agent naming a writable repository", charter, plain(), NAMED, &held, true),
        ("a plain agent naming no repository", charter, plain(), NAMED, &nothing, false),
        ("a plain agent naming a read-only repository", charter, plain(), READ_ONLY, &other, false),
        ("a plain agent naming another project's repository", charter, plain(), BARE, &held, false),
        (
            "a chat or standing role, though tracked",
            charter,
            Agent { exempt: true, tracked: true, delegates: true, symbols: true },
            BARE,
            &nothing,
            false,
        ),
        (
            "a chat or standing role where the home is writable",
            charter,
            Agent { exempt: true, ..plain() },
            HOMED,
            &nothing,
            false,
        ),
    ];
    for (what, executor, agent, project, parameters, expected) in cases {
        let run = is_work(executor, agent, &forge, CONNECTOR, project, Parameters::Run(parameters));
        assert_eq!(run, expected, "{what}");
    }
}

#[test]
fn a_roles_raw_batch_identifies_the_first_member_that_is_work() {
    const CHARTER: u32 = 5; // The charter of the step kit's plain delegate.
    let forge = adopted();
    let mut role = goal_hold::holder(Box::new([]));
    role.project = READ_ONLY;
    role.ended_by = tasks::EndedBy::Standing;
    role.work_root = None;
    role.recipes = None;

    let leaf = crate::work_members::tests::member(tasks::Deadline::Named, None);
    let person = Delegate { executor: tasks::Executor::Person(tasks::PersonAddress::Role(0)), ..leaf.clone() };
    let tracked = Delegate { tracked: Some(0), ..leaf.clone() };
    let mut directing = leaf.clone();
    directing.authority.delegation =
        tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Charter(CHARTER)]), tasks: 1, depth: 1 };
    let change = Delegate {
        executor: tasks::Executor::Procedure {
            connector: CONNECTOR,
            code: temper_engine_domain_translate::CHANGE_CODE,
        },
        ..leaf.clone()
    };
    for (case, members, expected) in [
        ("a plain leaf", [leaf.clone()].as_slice(), None),
        ("a tracked leaf", [tracked.clone()].as_slice(), Some(1)),
        ("a directing leaf", [directing].as_slice(), Some(1)),
        ("a change", [change.clone()].as_slice(), Some(1)),
        ("two work members", [tracked, change].as_slice(), Some(1)),
    ] {
        let mut batch = Vec::from([person.clone()]);
        batch.extend_from_slice(members);
        assert_eq!(run(&forge, CONNECTOR, &role, &batch), expected, "{case}");
    }
}

fn in_flags(conversation: bool) -> tasks::Flags {
    tasks::Flags { conversation, ..tasks::Flags::PLAIN }
}

fn ancestor(task: u64, conversation: bool) -> AncestorContext {
    AncestorContext {
        task,
        executor: tasks::Executor::Agent { charter: 1 },
        contract: tasks::Contract::Report { words: 1 },
        requester: tasks::Party::Person(1),
        work: None,
        flags: in_flags(conversation),
    }
}

#[test]
fn a_run_is_in_a_way_unless_it_is_a_chat_or_under_a_chat_that_began_the_work() {
    let root = goal_hold::HOLDER;
    let caller = |change: &dyn Fn(&mut tasks::RunContext)| {
        let mut caller = goal_hold::holder(Box::new([]));
        change(&mut caller);
        caller
    };
    let under = |ancestors: Vec<AncestorContext>| {
        caller(&|caller| {
            caller.task = root + 1;
            caller.lineage = ancestors.clone().into();
        })
    };
    // (what, the run, whether its raw batches are left to the way's edges)
    let cases = [
        ("a way's own root", caller(&|_| {}), true),
        ("a chat's own run, whose recipe is its charter's and no work's", caller(&|c| c.flags = in_flags(true)), false),
        ("a run with no recipes", caller(&|c| c.recipes = None), false),
        ("a run with no work root", caller(&|c| c.work_root = None), false),
        ("a delegate of a way's root", under(vec![ancestor(root, false)]), true),
        ("a delegate under a chat's own work root", under(vec![ancestor(root, true)]), false),
        ("a delegate whose root is not among its ancestors", under(vec![ancestor(root + 5, true)]), true),
        ("a delegate with no ancestors at all", under(vec![]), true),
    ];
    for (what, run, expected) in cases {
        assert_eq!(in_way(&run), expected, "{what}");
    }
}

fn member(change: impl FnOnce(&mut party::Member)) -> party::Member {
    let mut member = party::Member {
        charter: None,
        recipe: None,
        recipes: None,
        executor: party::TaskExecutor::Agent { charter: 2 },
        words: b"Read the examples".as_slice().into(),
        parameters: Box::new([]),
        inputs: Box::new([]),
        contract: party::Contract::Report { words: 1 },
        authority: party::Authority {
            tools: 0,
            models: None,
            grants: Box::new([]),
            delegation: party::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            spend: 0,
            deadline: None,
            notes: 0,
            note_resources: Box::new([]),
        },
        budget: people::Budget::Named,
        deadline: party::Deadline::Named,
        wake: None,
        dependencies: Box::new([]),
        named: Box::new([]),
        symbols: Box::new([]),
        tracked: None,
        label: 0,
        flags: party::Flags::PLAIN,
        llm: None,
        cadence: None,
    };
    change(&mut member);
    member
}

#[test]
fn a_party_batch_member_is_work_by_its_executor_its_tracking_and_its_delegation_unless_a_chat_or_role() {
    let delegating = |kinds: usize, tasks: u32, depth: u32| {
        let kinds = vec![party::Executor::Charter(2); kinds].into();
        move |member: &mut party::Member| member.authority.delegation = party::Delegation { kinds, tasks, depth }
    };
    let forge = adopted();
    // (what, the member, its project, whether the batch starts work outside a way)
    let cases = [
        ("a plain agent", member(|_| {}), BARE, false),
        ("a plain agent where the home is writable", member(|_| {}), HOMED, true),
        ("a tracked agent", member(|m| m.tracked = Some(1)), BARE, true),
        ("an agent that delegates", member(delegating(1, 1, 1)), BARE, true),
        ("an agent allowed no tasks", member(delegating(1, 0, 1)), BARE, false),
        ("an agent allowed no depth", member(delegating(1, 1, 0)), BARE, false),
        ("an agent allowed no kind", member(delegating(0, 1, 1)), BARE, false),
        (
            "a procedure",
            member(|m| m.executor = party::TaskExecutor::Procedure { connector: CONNECTOR, code: 2 }),
            BARE,
            true,
        ),
        (
            "a person's need",
            member(|m| m.executor = party::TaskExecutor::Person(party::PersonAddress::Role(0))),
            HOMED,
            false,
        ),
        (
            "a chat, though tracked",
            member(|m| {
                m.flags.conversation = true;
                m.tracked = Some(1);
            }),
            HOMED,
            false,
        ),
        (
            "a standing role, though tracked",
            member(|m| {
                m.flags.ended_by = party::EndedBy::Standing;
                m.tracked = Some(1);
            }),
            HOMED,
            false,
        ),
    ];
    for (what, member, project, expected) in cases {
        assert_eq!(party_work(&forge, CONNECTOR, project, &member), expected, "{what}");
    }
}
