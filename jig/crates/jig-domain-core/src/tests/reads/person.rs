//! Person reads admit one project and recheck retained ownership (domain/engine/executors-tools.md, 1).
use crate::engine::host::Assemble;
use crate::engine::store as engine_store;
use crate::engine::{Peer, Request};
use crate::reads::{
    self,
    person::{Admission, admitted},
};
use crate::tests::*;
use jig_domain_people::{ApplicationScope, Proposer};

const PROJECT: u32 = 1;
const OTHER_PROJECT: u32 = 2;
const TASK: u64 = 1;
const RETAINED: u64 = 90;
const PERSON: u64 = 1;
const KEY: CallKey = CallKey { task: TASK, attempt: 7, completion: 500, position: 0 };
fn read_as_person(core: &mut Core, env: &Env<Limits>, reply: Token, read: reads::Read) -> Queue<Output> {
    reads::start(
        core,
        env,
        &mut Queue::uncapped(),
        reads::Reader::Run { to: ReplyTo::new(reply), key: KEY, standing: reads::Standing::Requester },
        read,
    )
}

fn query() -> TaskQuery {
    TaskQuery {
        parts: List::with_capacity(0),
        project: Some(PROJECT),
        requester: None,
        root: None,
        parent: None,
        label: None,
        phase: None,
        executor: None,
        tracked: None,
        work_roots: false,
        order: QueryOrder::Number,
    }
}

#[test]
fn admission_names_exactly_one_project_or_a_task_to_check() {
    for project in [PROJECT, OTHER_PROJECT] {
        let named = if project == PROJECT { Admission::Project } else { Admission::Refused };
        for read in [
            reads::Read::Project { project },
            reads::Read::Spend { project, from: None },
            reads::Read::Tasks { query: TaskQuery { project: Some(project), ..query() }, live: None, ended: None },
            reads::Read::Notes { project, from: None },
            reads::Read::ScopedNotes { scope: notes::Scope::Project { project }, description: None, from: None },
            reads::Read::ScopedNotes {
                scope: notes::Scope::Goal { project, goal: TASK },
                description: None,
                from: None,
            },
            reads::Read::Inbox {
                group: reads::Group::Needs,
                filter: reads::Filter { project: Some(project), goal: None },
                from: None,
            },
            reads::Read::Application {
                scope: ApplicationScope::Project(project),
                connector: 1,
                read: Token::new(1),
                window: window(),
            },
        ] {
            assert_eq!(admitted(&read, PROJECT), named, "{read:?}");
        }
        let task = u64::from(project);
        for read in [
            reads::Read::Task { task },
            reads::Read::TaskText { task, field: reads::TaskTextField::Specification, from: 0 },
            reads::Read::Activity { task, before: None },
            reads::Read::ActivityBeside { task, position: 1, side: reads::Side::Earlier },
            reads::Read::Turn { task, attempt: 1, turn: 1 },
            reads::Read::EndedDelegates { task, from: None },
            reads::Read::History { task, subtree: true, from: None },
            reads::Read::Result { task },
            reads::Read::Reply { task, activity: 1 },
            reads::Read::Question { task, message: 1 },
            reads::Read::Escalation { task },
            reads::Read::PersonTask { task },
            reads::Read::Proposal { proposer: Proposer::Task(task), proposal: 1 },
        ] {
            assert_eq!(admitted(&read, PROJECT), Admission::Task(task), "{read:?}");
        }
    }
    for read in [
        reads::Read::Frame,
        reads::Read::Deployment,
        reads::Read::Settings,
        reads::Read::Setting {
            project: None,
            setting: crate::settings::Setting::Charter(1),
            revision: 0,
            proposal: None,
        },
        reads::Read::Revision { number: 1 },
        reads::Read::Revisions { before: None },
        reads::Read::Proposal { proposer: Proposer::Party(PERSON), proposal: 1 },
        reads::Read::Tasks { query: TaskQuery { project: None, ..query() }, live: None, ended: None },
        reads::Read::Inbox {
            group: reads::Group::Needs,
            filter: reads::Filter { project: None, goal: None },
            from: None,
        },
        reads::Read::Spend { project: people::DEPLOYMENT, from: None },
        reads::Read::ScopedNotes { scope: notes::Scope::Deployment, description: None, from: None },
        reads::Read::ScopedNotes {
            scope: notes::Scope::Resources {
                project: PROJECT,
                connector: 1,
                pattern: notes::Pattern { segments: Box::new([]), last: notes::Last::Open(Box::new([])) },
            },
            description: None,
            from: None,
        },
        reads::Read::Application { scope: ApplicationScope::Own, connector: 1, read: Token::new(1), window: window() },
        reads::Read::Application {
            scope: ApplicationScope::Deployment,
            connector: 1,
            read: Token::new(1),
            window: window(),
        },
    ] {
        assert_eq!(admitted(&read, PROJECT), Admission::Refused, "{read:?}");
    }
    assert_eq!(admitted(&reads::Read::Project { project: 0 }, 0), Admission::Refused);
}

#[test]
fn only_the_immediate_same_project_pool_funded_procedure_supplies_a_reader() {
    const PROCEDURE: u64 = 2;
    const DELEGATE: u64 = 3;
    const ROWS: u32 = 3; // Procedure, direct delegate and calling task.
    const POOL: tasks::Funder = tasks::Funder::Pool { project: PROJECT, person: PERSON, period: 0 };
    const DEPLOYMENT: tasks::Party = tasks::Party::Deployment { project: PROJECT };
    const EXECUTOR: tasks::Executor = tasks::Executor::Procedure { connector: 1, code: 1 };
    for (case, caller_requester, requester, executor, procedure_project, funder) in [
        ("task funding", PROCEDURE, DEPLOYMENT, EXECUTOR, PROJECT, tasks::Funder::Task(DELEGATE)),
        (
            "project funding",
            PROCEDURE,
            DEPLOYMENT,
            EXECUTOR,
            PROJECT,
            tasks::Funder::Period { project: PROJECT, period: 0 },
        ),
        (
            "foreign pool",
            PROCEDURE,
            DEPLOYMENT,
            EXECUTOR,
            PROJECT,
            tasks::Funder::Pool { project: OTHER_PROJECT, person: PERSON, period: 0 },
        ),
        ("foreign deployment", PROCEDURE, tasks::Party::Deployment { project: OTHER_PROJECT }, EXECUTOR, PROJECT, POOL),
        ("foreign procedure", PROCEDURE, DEPLOYMENT, EXECUTOR, OTHER_PROJECT, POOL),
        ("person requested procedure", PROCEDURE, tasks::Party::Person(PERSON), EXECUTOR, PROJECT, POOL),
        ("ordinary agent", PROCEDURE, DEPLOYMENT, tasks::Executor::Agent { charter: 1 }, PROJECT, POOL),
        ("grandchild", DELEGATE, DEPLOYMENT, EXECUTOR, PROJECT, POOL),
    ] {
        let (mut core, mut limits) = watch_core();
        limits.tasks.tasks = ROWS;
        core.settings.configured_mut().tools.ask = authority::Tools(1);
        let mut caller = core.tasks.task(TASK).expect("asking run").clone();
        let mut procedure = caller.clone();
        procedure.number = PROCEDURE;
        procedure.requester = requester;
        procedure.project = procedure_project;
        procedure.part = tasks::ExecutorPart::new(executor);
        procedure.funder = funder;
        let mut delegate = caller.clone();
        delegate.number = DELEGATE;
        delegate.requester = tasks::Party::Task(PROCEDURE);
        delegate.funder = tasks::Funder::Task(PROCEDURE);
        caller.requester = tasks::Party::Task(caller_requester);
        caller.funder = tasks::Funder::Task(caller_requester);
        fixtures::restore(&mut core, &limits, Box::new([procedure, delegate, caller]));
        let token = Token::new(500);
        let mut out = read_as_person(
            &mut core,
            &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            token,
            reads::Read::Project { project: PROJECT },
        );
        let Some(Output::Port(Request::Now(Peer::Hosting(Assemble::Read {
            to: answered,
            key,
            kind: reads::RunReadKind::Requester,
            answer,
            ..
        })))) = out.pop()
        else {
            panic!("person read answer: {case}")
        };
        assert_eq!(
            (answered.into_token(), key, *answer),
            (token, KEY, reads::Answer::None(reads::Why::Unknown)),
            "{case}"
        );
        assert!(out.is_empty());
    }
}

fn retained_row(core: &Core) -> reads::Row {
    let mut owner = core.tasks.task(TASK).expect("person's run").clone();
    owner.number = RETAINED;
    owner.phase = tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
        raised: Box::new([]),
        words: b"retained".as_slice().into(),
    }));
    stored_row(Record::Tasks(tasks::Stored::Ended(Box::new(owner))), None)
}

fn stored_load(core: &mut Core, limits: &Limits) -> (Token, reads::Row) {
    let row = retained_row(core);
    core.settings.configured_mut().tools.ask = authority::Tools(1);
    let mut out = read_as_person(
        core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
        Token::new(500),
        reads::Read::Task { task: RETAINED },
    );
    let Some(Output::Port(Request::Held(held))) = out.pop() else { panic!("retained load") };
    let Peer::Store(engine_store::Out::Load { load, .. }) = held else { panic!("retained load") };
    assert!(out.is_empty());
    (load, row)
}

fn completed(core: &mut Core, limits: &Limits, load: Token, result: engine_store::Answer) -> Option<reads::Answer> {
    let mut out = reads::loaded(
        core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
        &mut Queue::uncapped(),
        load,
        result,
    );
    let answer = match out.pop() {
        Some(Output::Port(Request::Now(now))) => {
            let Peer::Hosting(Assemble::Read { kind: reads::RunReadKind::Requester, key, answer, .. }) = now else {
                panic!("person answer")
            };
            assert_eq!(key, KEY);
            Some(*answer)
        }
        Some(_) => panic!("unrecorded answer"),
        None => None,
    };
    assert!(out.is_empty(), "no writes or call records");
    answer
}

#[derive(Debug, Clone, Copy)]
enum Change {
    Attempt,
    Requester(tasks::Party),
    Project,
    Role,
    Closed,
}

#[test]
fn stored_person_reads_recheck_the_attempt_requester_and_role() {
    for (change, expected) in [
        (Change::Attempt, None),
        (Change::Requester(tasks::Party::Person(2)), Some(reads::Answer::None(reads::Why::Unknown))),
        (Change::Requester(tasks::Party::Task(2)), Some(reads::Answer::None(reads::Why::Unknown))),
        (
            Change::Requester(tasks::Party::Deployment { project: PROJECT }),
            Some(reads::Answer::None(reads::Why::Unknown)),
        ),
        (Change::Project, Some(reads::Answer::None(reads::Why::Unknown))),
        (Change::Role, Some(reads::Answer::None(reads::Why::Unknown))),
        (Change::Closed, Some(reads::Answer::None(reads::Why::Unknown))),
    ] {
        let (mut core, limits) = watch_core();
        let (load, row) = stored_load(&mut core, &limits);
        let mut caller = core.tasks.task(TASK).expect("caller").clone();
        match change {
            Change::Attempt => core.runs.proof_mut(TASK).expect("current attempt").attempt = 8,
            Change::Requester(party) => caller.requester = party,
            Change::Project => caller.project = OTHER_PROJECT,
            Change::Role => {
                people::step(
                    &mut core.people,
                    &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
                    people::Event::Roles { project: PROJECT, holdings: Box::new([]) },
                    &mut Queue::uncapped(),
                );
            }
            Change::Closed => core.projects.clear_fixture_numbers(),
        }
        fixtures::restore(&mut core, &limits, Box::new([caller]));
        assert_eq!(
            completed(
                &mut core,
                &limits,
                load,
                engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([row]), next: None })
            ),
            expected,
            "{change:?}"
        );
    }
}

#[test]
fn stored_person_reads_refuse_foreign_owners_and_linked_rows() {
    for linked in [false, true] {
        let (mut core, limits) = watch_core();
        let (load, mut row) = stored_load(&mut core, &limits);
        let Record::Tasks(tasks::Stored::Ended(owner)) = &mut row.value else { panic!("owner") };
        if linked {
            let mut foreign = owner.clone();
            foreign.project = OTHER_PROJECT;
            row.linked = Box::new([foreign]);
        } else {
            owner.project = OTHER_PROJECT;
        }
        assert_eq!(
            completed(
                &mut core,
                &limits,
                load,
                engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([row]), next: None })
            ),
            Some(reads::Answer::None(reads::Why::Unknown)),
            "linked {linked}"
        );
    }
}

#[test]
fn retained_pages_prove_their_owner_even_when_empty() {
    for read in [
        reads::Read::Activity { task: RETAINED, before: None },
        reads::Read::ActivityBeside { task: RETAINED, position: 1, side: reads::Side::Earlier },
        reads::Read::History { task: RETAINED, subtree: true, from: None },
        reads::Read::EndedDelegates { task: RETAINED, from: None },
    ] {
        let (mut core, mut limits) = watch_core();
        limits.load_slots = 1;
        core.loads = loads::Loads::new(read_slots(limits.load_slots), limits.load_slots, limits.tasks.tasks);
        let row = retained_row(&core);
        core.settings.configured_mut().tools.ask = authority::Tools(1);
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let mut out = read_as_person(&mut core, &env, Token::new(500), read.clone());
        let Some(Output::Port(Request::Held(held))) = out.pop() else { panic!("owner load: {read:?}") };
        let Peer::Store(engine_store::Out::Load { load, range: engine_store::Range::Read(range) }) = held else {
            panic!("owner load")
        };
        assert_eq!(
            range.scope,
            reads::Scope::TaskText { task: RETAINED, field: reads::TaskTextField::Specification, from: 0 }
        );
        let mut next = reads::loaded(
            &mut core,
            &env,
            &mut Queue::uncapped(),
            load,
            engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([row]), next: None }),
        );
        let Some(Output::Port(Request::Held(held))) = next.pop() else { panic!("page load: {read:?}") };
        let Peer::Store(engine_store::Out::Load { load, range: engine_store::Range::Read(range) }) = held else {
            panic!("page load reuses its admission")
        };
        assert_eq!(Some(range.scope), reads::scope(&read));
        let answer = completed(
            &mut core,
            &limits,
            load,
            engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([]), next: None }),
        )
        .expect("empty page");
        let reads::Answer::Page(page) = answer else { panic!("empty retained page: {read:?}") };
        assert!(page.rows.is_empty());
        assert!(page.next.is_none());
    }
}
