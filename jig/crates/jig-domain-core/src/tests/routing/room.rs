//! The procedure refusal and its durable room condition leave the core together.
use crate::engine::Request;
use crate::tests::*;
use jig_domain_contract as contract;
use jig_domain_contract::ops::{Refused, Why};

#[test]
fn a_full_key_table_names_the_retry_for_the_act() {
    const DRIVER_ACCOUNTS: u32 = 16; // Figure sent by the accounts component.
    let (core, _) = tree_core();
    let full = people::TableFull { table: people::FullTable::KeyAdoptions, figure: DRIVER_ACCOUNTS };
    let answer = jig_domain_accounts::Answer::Refused {
        refusal: jig_domain_accounts::Refusal::NotKept { why: jig_domain_accounts::KeyFailure::Full(full) },
    };
    assert_eq!(
        crate::routing::party::account_requests::outcome(&core, answer),
        people::Outcome::Again(people::Again::TableFull(full))
    );
}

#[test]
fn resuming_a_source_that_is_not_limited_is_refused_as_not_offered() {
    let (core, _) = tree_core();
    let answer = jig_domain_accounts::Answer::Refused { refusal: jig_domain_accounts::Refusal::NotLimited };
    assert_eq!(
        crate::routing::party::account_requests::outcome(&core, answer),
        people::Outcome::refused(people::Refusal::NotOffered)
    );
}

#[test]
fn a_refused_procedure_batch_keeps_its_room_wait_write_with_the_refusal() {
    let (mut core, mut limits) = tree_core();
    let mut parent = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    parent.executor = tasks::Executor::Procedure { connector: 1, code: 1 };
    let blocker = new_row(&core, 2, tasks::Funder::Period { project: 1, period: 1 }, None);
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(1)),
            creator: tasks::Party::Person(1),
            batch: Box::new([parent, blocker]),
        },
    );
    limits.tasks.tasks = 2;
    let child = new_row(&core, 3, tasks::Funder::Task(1), None);
    let (_, _, step_number) = core.tasks.procedure_due(1).unwrap();
    let read = core.tasks.procedure_offered(1);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = step(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Procedure {
            reads_project: false,
            reply_to: ReplyTo::new(Token::new(1)),
            task: 1,
            step: step_number,
            read,
            decision: tasks::ProcedureDecision {
                card: None,
                batch: Box::new([child]),
                ..tasks::ProcedureDecision::new(StepEnd::Wait)
            },
        }),
    );
    let wait = tasks::RoomWait { room: tasks::LiveRoom::Deployment, order: 1 };
    let mut saved = 0_u32;
    let mut refused = 0_u32;
    while let Some(request) = out.pop() {
        match request {
            Output::Port(Request::AskApplication(_)) => unreachable!("this fixture does not judge party acts"),
            Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(row))))) if row.number == 1 => {
                assert_eq!(row.room_wait(), Some(wait));
                assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
                saved = saved.checked_add(1).unwrap();
            }
            Output::Port(Request::Ask(
                contract::Connector(1),
                contract::Ask::Procedures(contract::procedures::Ask::StepRefused {
                    task: 1,
                    step,
                    why,
                    context: Some(context),
                }),
            )) => {
                assert_eq!((step, context.task), (step_number, 1));
                assert_eq!(context.phase, tasks::Phase::Active(tasks::Active::Idle));
                assert_eq!(context.waiting_for_room, Some(wait.room));
                let Refused { at: None, why: Why::Problem(problem) } = why else { panic!("task refusal") };
                assert_eq!(tasks::freeing_count(&problem), Some(tasks::LiveRoom::Deployment));
                refused = refused.checked_add(1).unwrap();
            }
            Output::Port(
                Request::Write(_) | Request::Ask(..) | Request::AskDecided(..) | Request::Held(_) | Request::Now(_),
            )
            | Output::Host(_) => {}
        }
    }
    assert_eq!((saved, refused), (1, 1));
    assert_eq!(core.tasks.task(1).unwrap().room_wait(), Some(wait));
    assert!(core.tasks.procedure_due(1).is_none());
}

#[test]
fn ending_a_procedure_releases_its_memory_only_wait_report() {
    let (mut core, limits) = tree_core();
    let mut procedure = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    procedure.executor = tasks::Executor::Procedure { connector: 1, code: 1 };
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(1)),
            creator: tasks::Party::Person(1),
            batch: Box::new([procedure]),
        },
    );
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let report = Reported {
        kind: WaitKind::Step,
        object: WaitObject::Procedure { step: 1, things: List::with_capacity(0) },
        since: env.wall,
        bound: ReportedBound::None(Unbounded::OperatorHold),
    };
    let out = connector_step(
        &mut core,
        &env,
        1,
        contract::Up::Procedures(contract::procedures::Up::Waits {
            task: 1,
            waits: List::from_boxed(Box::new([report])),
        }),
    );
    let out = out.into_boxed();
    let [
        Output::Port(Request::Ask(
            contract::Connector(1),
            contract::Ask::Procedures(contract::procedures::Ask::WaitsChanged { task: 1, .. }),
        )),
    ] = out.as_ref()
    else {
        panic!("one admitted report notice: {out:?}")
    };
    assert!(core.waits.reports().contains_key(&1));
    drop(step(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            by: tasks::Party::Person(1),
            reply_to: ReplyTo::new(Token::new(2)),
            operation: tasks::Cancel { task: 1, reason: Box::new([]), grace: None, message: None },
        }),
    ));
    for number in Box::<[u16]>::from(core.config.connectors()) {
        drop(connector_step(&mut core, &env, number, contract::Up::Effects(contract::effects::Up::Closed { task: 1 })));
    }
    drop(connector_step(&mut core, &env, 1, contract::Up::Effects(contract::effects::Up::Released { task: 1 })));
    assert!(core.tasks.task(1).is_none());
    assert!(core.waits.reports().is_empty(), "the ended task's report must not occupy a slot");
}

// One retained creation is enough to exhaust the configured people flight room.
const CREATION_ROOM: u32 = 1;
const FIRST_CREATION: Token = Token::new(100);
const NEXT_CREATION: Token = Token::new(101);

fn creation_room(resources: &[u16]) -> (Core, Env<Limits>, crate::routing::party::dispatch::Routed) {
    let mut limits = limits();
    limits.people.pending = CREATION_ROOM;
    (
        {
            let configured = config(41);
            let declarations = fixture_declarations(&configured, resources, &[], &[]);
            core_with_declarations(configured, &limits, &declarations)
        },
        Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
        crate::routing::party::dispatch::Routed::new(&mut Queue::uncapped()),
    )
}

fn refuses_next_creation(routed: &mut crate::routing::party::dispatch::Routed) {
    let Some(Work::People(people::Event::Decided { request, outcome })) = routed.work.pop() else {
        panic!("expected a creation refusal")
    };
    assert_eq!(request, NEXT_CREATION);
    assert_eq!(
        outcome,
        people::Outcome::Again(people::Again::TableFull(people::TableFull {
            table: people::FullTable::CreationFlights,
            figure: CREATION_ROOM,
        }))
    );
}

#[test]
fn a_full_input_loading_table_names_creation_room() {
    use crate::routing::party::inputs::{self, Inputs};
    let (mut core, env, mut routed) = creation_room(&[]);
    for (number, request) in [(2, FIRST_CREATION), (3, NEXT_CREATION)] {
        let mut row = new_row(&core, number, tasks::Funder::Period { project: 1, period: 1 }, None);
        row.spec.inputs = Box::new([1]);
        let route = Inputs {
            by: crate::routing::CreationBy::Person,
            beneath: None,
            person: 1,
            project: 1,
            role: people::Role::Owner,
            executors: Box::new([row.executor]),
            symbols: Box::new([Box::new([])]),
            members: Box::new([row]),
            given: None,
            proposal: None,
            ids: Box::new([]),
            at: 0,
            row: None,
            stubs: List::with_capacity(0),
        };
        inputs::begin(&mut core, &env, &mut routed, route, request);
    }
    refuses_next_creation(&mut routed);
}

#[test]
fn a_full_holdings_flight_table_names_creation_room() {
    use crate::routing::{CreationKind, party::holdings::begin_creation};
    let (mut core, env, mut routed) = creation_room(&[1]);
    for (number, request) in [(2, FIRST_CREATION), (3, NEXT_CREATION)] {
        let row = new_row(&core, number, tasks::Funder::Period { project: 1, period: 1 }, None);
        let kind = CreationKind::Batch {
            by: crate::routing::CreationBy::Person,
            beneath: None,
            person: 1,
            given: None,
            stubs: Box::new([]),
            executors: Box::new([row.executor]),
        };
        begin_creation(&mut core, &env, &mut routed, request, kind, Box::new([row]), Box::new([Box::new([])]));
    }
    refuses_next_creation(&mut routed);
}
