//! The procedure refusal and its durable room condition leave the core together.
use crate::engine::Request;
use crate::tests::*;
use jig_domain_contract as contract;
use jig_domain_contract::ops::{Refused, Why};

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
            Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(row))))) if row.number == 1 => {
                assert_eq!(row.room_wait, Some(wait));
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
    assert_eq!(core.tasks.task(1).unwrap().room_wait, Some(wait));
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
    assert!(out.is_empty());
    assert!(core.reported_waits.contains_key(&1));
    drop(step(
        &mut core,
        &env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            by: tasks::Party::Person(1),
            reply_to: ReplyTo::new(Token::new(2)),
            operation: tasks::Cancel { task: 1, reason: Box::new([]), grace: None, message: None },
        }),
    ));
    for number in core.connectors.clone() {
        drop(connector_step(&mut core, &env, number, contract::Up::Effects(contract::effects::Up::Closed { task: 1 })));
    }
    drop(connector_step(&mut core, &env, 1, contract::Up::Effects(contract::effects::Up::Released { task: 1 })));
    assert!(core.tasks.task(1).is_none());
    assert!(core.reported_waits.is_empty(), "the ended task's report must not occupy a slot");
}
