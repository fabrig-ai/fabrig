//! Connector notifications and documents retain only their opaque owner references.

use crate::engine::host::Assemble;
use crate::engine::{Peer, Request};
use crate::tests::*;
use jig_domain_contract as contract;
use jig_domain_contract::ops::{Batch, Op, Refused, Why};

#[test]
fn held_connector_parts_keep_exact_origin_and_refuse_shortened_retained_keys() {
    let (mut core, mut limits) = make_tree();
    let env = Env { now: Time::ZERO, wall: Wall::from_nanos(9), limits };
    let source = tasks::Name { connector: 2, path: Box::new([Box::from(&b"whole"[..])]) };
    let _out = connector_step(
        &mut core,
        &env,
        source.connector,
        contract::Up::Resources(contract::resources::Up::Drift { task: 2, resource: source.clone() }),
    );
    let row = core.tasks.task(2).unwrap();
    let tasks::Phase::Held { source: Some(origin), .. } = &row.phase else { panic!("retained source") };
    assert_eq!(**origin, tasks::HoldSource::Resource(source));
    let chip = chip_from_row(&limits, row).unwrap();
    let part = chip.details.hold.unwrap().source.unwrap();
    assert_eq!(part.connector, 2);
    assert_eq!(part.kind, PartKind::Resource);
    let PartKey::Path(path) = part.key else { panic!("whole path") };
    assert_eq!(path.get(0).unwrap().as_ref(), b"whole");
    let tasks::Phase::Held { was, why, source } = &row.phase else { panic!("held") };
    let hold = tasks::HoldRow {
        task: 2,
        position: row.hold,
        held: tasks::Held { was: was.clone(), why: *why, source: source.clone() },
        at: env.wall,
    };
    let line = hold_from_row(&limits, &hold).unwrap();
    assert!(line.source.is_some());
    limits.documents.text_bytes = 4;
    assert_eq!(chip_from_row(&limits, row), Err(Missing::TooLarge));
    assert_eq!(hold_from_row(&limits, &hold), Err(Missing::TooLarge));
}

#[test]
fn failed_and_uncertain_outbox_parts_keep_the_actual_connector_and_entry() {
    for outcome in [connector::OutboxOutcome::Failed, connector::OutboxOutcome::Held { entry: 8 }] {
        let (mut core, limits) = make_tree();
        let _out = connector_step(
            &mut core,
            &Env { now: Time::ZERO, wall: Wall::from_nanos(9), limits },
            2,
            contract::Up::Effects(contract::effects::Up::Outbox { task: 2, entry: 8, outcome, account: None }),
        );
        let chip = chip_from_row(&limits, core.tasks.task(2).unwrap()).unwrap();
        assert_eq!(
            chip.details.hold.unwrap().source,
            Some(Part { connector: 2, kind: PartKind::Outbox, key: PartKey::Number(8) })
        );
    }
}

#[test]
fn drift_task_document_keeps_the_hold_account_separate_from_the_whole_resource_origin() {
    let (mut core, limits) = make_tree();
    let resource = tasks::Name { connector: 2, path: Box::new([Box::from(&b"whole"[..]), Box::from(&[255, 0][..])]) };
    let _out = connector_step(
        &mut core,
        &Env { now: Time::ZERO, wall: Wall::from_nanos(9), limits },
        resource.connector,
        contract::Up::Resources(contract::resources::Up::Drift { task: 2, resource: resource.clone() }),
    );
    let row = core.tasks.task(2).unwrap();
    let tasks::Phase::Held { why, source: Some(origin), .. } = &row.phase else { panic!("held drift") };
    assert_eq!(*why, tasks::Hold::Drift);
    assert_eq!(**origin, tasks::HoldSource::Resource(resource.clone()));
    let Document::Task(task) = make(&core, &limits, 1, &Subject::Task { task: 2 }, &window(), Wall::EPOCH).unwrap()
    else {
        panic!("held task document")
    };
    let hold = task.hold.unwrap();
    assert_eq!(hold.account, Some(Part { connector: 2, kind: PartKind::Hold, key: PartKey::Number(2) }));
    let source = hold.source.unwrap();
    assert_eq!(source.connector, resource.connector);
    assert_eq!(source.kind, PartKind::Resource);
    let PartKey::Path(segments) = source.key else { panic!("resource origin") };
    assert_eq!(segments.as_slice(), resource.path.as_ref());
    assert_eq!(hold.reason, tasks::Hold::Drift);
    assert_eq!(hold.revision, row.revisions.hold);
    let Document::Escalation(escalation) =
        make(&core, &limits, 1, &Subject::Escalation { task: 2 }, &window(), Wall::EPOCH).unwrap()
    else {
        panic!("escalation")
    };
    assert_eq!(escalation.task.hold.unwrap().account, hold.account);
}

#[test]
fn failed_effect_task_document_names_the_held_task_account_and_preserves_the_actual_outbox_origin() {
    let (mut core, limits) = make_tree();
    let _out = connector_step(
        &mut core,
        &Env { now: Time::ZERO, wall: Wall::from_nanos(9), limits },
        2,
        contract::Up::Effects(contract::effects::Up::Outbox {
            task: 2,
            entry: 8,
            outcome: connector::OutboxOutcome::Failed,
            account: None,
        }),
    );
    let row = core.tasks.task(2).unwrap();
    let tasks::Phase::Held { why, source: Some(origin), .. } = &row.phase else { panic!("held failed effect") };
    assert_eq!(*why, tasks::Hold::EffectFailed);
    assert_eq!(**origin, tasks::HoldSource::Effect { connector: 2, entry: 8 });
    let Document::Task(task) = make(&core, &limits, 1, &Subject::Task { task: 2 }, &window(), Wall::EPOCH).unwrap()
    else {
        panic!("held task document")
    };
    let hold = task.hold.unwrap();
    assert_eq!(hold.account, Some(Part { connector: 2, kind: PartKind::Hold, key: PartKey::Number(2) }));
    assert_eq!(hold.source, Some(Part { connector: 2, kind: PartKind::Outbox, key: PartKey::Number(8) }));
    assert_eq!(hold.reason, tasks::Hold::EffectFailed);
    assert_eq!(hold.revision, row.revisions.hold);
    let Document::Escalation(escalation) =
        make(&core, &limits, 1, &Subject::Escalation { task: 2 }, &window(), Wall::EPOCH).unwrap()
    else {
        panic!("escalation")
    };
    assert_eq!(escalation.task.hold.unwrap().account, hold.account);
}

const EFFECT_TASK: u64 = 2; // The first delegate in make_tree.
const EFFECT_CONNECTOR: u16 = 2; // The connector declared by the tree fixture.
const EFFECT_ENTRY: u64 = 8;
const EFFECT_WORDS: &[u8] = b"The target refused the write";

fn outbox_fixture() -> (Core, Env<Limits>) {
    let (core, limits) = make_tree();
    (core, Env { now: Time::ZERO, wall: Wall::EPOCH, limits })
}

fn report_outbox(core: &mut Core, env: &Env<Limits>, outcome: connector::OutboxOutcome, account: Option<&[u8]>) {
    let _out = connector_step(
        core,
        env,
        EFFECT_CONNECTOR,
        contract::Up::Effects(contract::effects::Up::Outbox {
            task: EFFECT_TASK,
            entry: EFFECT_ENTRY,
            outcome,
            account: match account {
                Some(words) => Some(Box::from(words)),
                None => None,
            },
        }),
    );
}

#[test]
fn outbox_holds_use_the_reported_words_when_supplied() {
    use connector::OutboxOutcome;
    let account = tasks::HoldSource::Account {
        connector: EFFECT_CONNECTOR,
        entry: Some(EFFECT_ENTRY),
        words: EFFECT_WORDS.into(),
    };
    for (outcome, words, reason, expected) in [
        (OutboxOutcome::Failed, Some(EFFECT_WORDS), tasks::Hold::EffectFailed, account.clone()),
        (
            OutboxOutcome::Failed,
            None,
            tasks::Hold::EffectFailed,
            tasks::HoldSource::Effect { connector: EFFECT_CONNECTOR, entry: EFFECT_ENTRY },
        ),
        (OutboxOutcome::Withdrawn, Some(EFFECT_WORDS), tasks::Hold::EffectFailed, account.clone()),
        (
            OutboxOutcome::Held { entry: EFFECT_ENTRY },
            Some(EFFECT_WORDS),
            tasks::Hold::Uncertain { entry: EFFECT_ENTRY },
            account,
        ),
    ] {
        let (mut core, env) = outbox_fixture();
        report_outbox(&mut core, &env, outcome, words);
        let tasks::Phase::Held { why, source, .. } = &core.tasks.task(EFFECT_TASK).unwrap().phase else {
            panic!("the reported outcome holds the agent")
        };
        assert_eq!((*why, source.as_deref()), (reason, Some(&expected)), "{outcome:?}");
    }
}

#[test]
fn withdrawal_with_words_does_not_hold_a_cancelling_agent() {
    const CANCEL_REPLY: Token = Token::new(1);
    const OWNER: tasks::Party = tasks::Party::Person(1);
    let (mut core, env) = outbox_fixture();
    send_task(
        &mut core,
        &env.limits,
        tasks::Event::Cancel {
            reply_to: ReplyTo::new(CANCEL_REPLY),
            by: OWNER,
            operation: tasks::Cancel {
                task: EFFECT_TASK,
                reason: b"Work stopped".as_slice().into(),
                grace: None,
                message: None,
            },
        },
    );
    report_outbox(&mut core, &env, connector::OutboxOutcome::Withdrawn, Some(EFFECT_WORDS));
    let phase = &core.tasks.task(EFFECT_TASK).unwrap().phase;
    let tasks::Phase::Closing(tasks::Closing { ending: tasks::Ending::Cancelled { .. }, .. }) = phase else {
        panic!("the task should still be closing as cancelled: {phase:?}");
    };
}

#[test]
fn repeat_failure_words_leave_the_original_hold_revision_unchanged() {
    const LATER_WORDS: &[u8] = b"The same write is still refused";
    for first in [Some(EFFECT_WORDS), None] {
        let (mut core, env) = outbox_fixture();
        report_outbox(&mut core, &env, connector::OutboxOutcome::Failed, first);
        let before = core.tasks.task(EFFECT_TASK).unwrap();
        let revision = before.revisions.hold;
        let phase = before.phase.clone();
        report_outbox(&mut core, &env, connector::OutboxOutcome::Failed, Some(LATER_WORDS));
        let row = core.tasks.task(EFFECT_TASK).unwrap();
        assert_eq!((row.revisions.hold, &row.phase), (revision, &phase));
    }
}

struct ProjectionWriterFixture {
    core: Core,
    limits: Limits,
    resources: [tasks::Name; 2],
    entries: [u64; 2],
}

fn projection_writers(procedure: bool) -> ProjectionWriterFixture {
    let (mut core, limits) = tree_core_with_write_hold();
    let resources = [b"first".as_slice(), b"other".as_slice()]
        .map(|path| tasks::Name { connector: 2, path: Box::new([Box::from(path)]) });
    let hold = tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits };
    for resource in &resources {
        send_task(&mut core, &limits, tasks::Event::Resource { name: resource.clone(), hold });
        send_task(
            &mut core,
            &limits,
            tasks::Event::ResourceAccess {
                project: 1,
                name: resource.clone(),
                access: tasks::ResourceAccess::Writable,
            },
        );
    }
    let mut holder = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    holder.holdings = Box::new([
        tasks::Holding::Write { resource: resources[0].clone(), kind: 1, idle_bound: None },
        tasks::Holding::Write { resource: resources[1].clone(), kind: 1, idle_bound: None },
    ]);
    if procedure {
        holder.executor = tasks::Executor::Procedure { connector: 2, code: 1 };
    }
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(1)),
            creator: tasks::Party::Person(1),
            batch: Box::new([holder]),
        },
    );
    assert_eq!(core.tasks.holder(&resources[0]), Some(1));
    if procedure {
        send_task(
            &mut core,
            &limits,
            tasks::Event::Procedure {
                reads_project: false,
                reply_to: ReplyTo::new(Token::new(2)),
                task: 1,
                step: 1,
                read: None,
                decision: tasks::ProcedureDecision::new(StepEnd::Wait),
            },
        );
        assert_eq!(core.tasks.procedure_due(1), None);
    }
    let entries = [
        fresh(&mut core.counters, Family::ConnectorRow).unwrap(),
        fresh(&mut core.counters, Family::ConnectorRow).unwrap(),
    ];
    for (resource, entry) in resources.iter().zip(entries) {
        send_task(
            &mut core,
            &limits,
            tasks::Event::EffectInFlight {
                reply_to: ReplyTo::new(Token::new(3)),
                task: 1,
                resource: resource.clone(),
                entry,
            },
        );
        assert_eq!(core.tasks.writer(resource).unwrap().writer, tasks::Writer::Effect { entry });
    }
    ProjectionWriterFixture { core, limits, resources, entries }
}

#[test]
fn projection_outcomes_settle_only_their_writers_without_holding_or_waking_a_procedure() {
    use connector::OutboxOutcome;
    for (outcome, terminal) in [
        (OutboxOutcome::Made, true),
        (OutboxOutcome::Failed, true),
        (OutboxOutcome::Withdrawn, true),
        (OutboxOutcome::NotMade, true),
        (OutboxOutcome::Uncertain, false),
        (OutboxOutcome::Held { entry: 1 }, false),
    ] {
        let ProjectionWriterFixture { mut core, limits, resources, entries } = projection_writers(true);
        let before = core.tasks.task(1).unwrap().clone();
        let key = CallKey { task: 1, attempt: 1, completion: 1, position: 0 };
        let part = CallPart::Effect { connector: 2, entry: entries[1], deadline: Wall::EPOCH, outcome: None };
        core.calls.seed_decision(key, part.clone());
        let env = Env { now: Time::ZERO, wall: Wall::from_nanos(9), limits };
        for _ in 0_u8..2 {
            let mut out = connector_step(
                &mut core,
                &env,
                2,
                contract::Up::Projections(contract::projections::Up::Outbox { entry: entries[0], outcome }),
            );
            while let Some(request) = out.pop() {
                if let Output::Port(Request::Held(held)) = &request
                    && let Peer::Hosting(Assemble::Answer { .. }) = *held
                {
                    panic!("projection answered a call");
                }
                if let Output::Port(Request::Ask(
                    _,
                    contract::Ask::Procedures(contract::procedures::Ask::Start { .. }),
                )) = request
                {
                    panic!("projection started a procedure");
                }
            }
            assert_eq!(core.tasks.writer(&resources[0]).is_none(), terminal, "{outcome:?}");
            assert_eq!(core.tasks.writer(&resources[1]).unwrap().writer, tasks::Writer::Effect { entry: entries[1] });
            assert_eq!(core.tasks.task(1), Some(&before));
            assert_eq!(core.tasks.procedure_due(1), None);
            assert_eq!(core.calls.decision(key), Some(&part));
        }
        if !terminal {
            send_task(
                &mut core,
                &limits,
                tasks::Event::EffectInFlight {
                    reply_to: ReplyTo::new(Token::new(4)),
                    task: 1,
                    resource: resources[0].clone(),
                    entry: entries[0],
                },
            );
            assert_eq!(core.tasks.writer(&resources[0]).unwrap().writer, tasks::Writer::Effect { entry: entries[0] });
        }
    }
}

#[test]
fn projection_outcomes_ignore_unconfigured_connectors_and_unallocated_entries() {
    let ProjectionWriterFixture { mut core, limits, resources, entries } = projection_writers(false);
    for (connector, entry) in [(3, entries[0]), (2, 0), (2, entries[1] + 1)] {
        let _out = connector_step(
            &mut core,
            &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            connector,
            contract::Up::Projections(contract::projections::Up::Outbox {
                entry,
                outcome: connector::OutboxOutcome::Made,
            }),
        );
        assert!(core.tasks.writer(&resources[0]).is_some());
        assert!(core.tasks.writer(&resources[1]).is_some());
    }
}

#[test]
fn ordinary_writer_outcomes_still_hold_agents_and_wake_procedures() {
    use connector::OutboxOutcome;
    for (procedure, outcome) in [
        (false, OutboxOutcome::Failed),
        (false, OutboxOutcome::Held { entry: 1 }),
        (true, OutboxOutcome::Failed),
        (true, OutboxOutcome::Held { entry: 1 }),
    ] {
        let ProjectionWriterFixture { mut core, limits, resources, entries } = projection_writers(procedure);
        let _out = connector_step(
            &mut core,
            &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            2,
            contract::Up::Effects(contract::effects::Up::Outbox { task: 1, entry: entries[0], outcome, account: None }),
        );
        if procedure && outcome == OutboxOutcome::Failed {
            assert!(core.tasks.procedure_due(1).is_some());
        } else {
            let tasks::Phase::Held { source, .. } = &core.tasks.task(1).unwrap().phase else { panic!("ordinary hold") };
            assert_eq!(source.as_deref(), Some(&tasks::HoldSource::Effect { connector: 2, entry: entries[0] }));
        }
        assert_eq!(core.tasks.writer(&resources[0]).is_none(), outcome == OutboxOutcome::Failed);
    }
}

#[test]
fn held_effects_and_procedures_keep_the_connectors_words_in_task_chip_and_escalation() {
    for (why, entry, words) in [
        (tasks::Hold::EffectFailed, Some(8), b"restart on production/checkout: system refused permission".as_slice()),
        (
            tasks::Hold::Uncertain { entry: 8 },
            Some(8),
            b"restart on production/checkout: may or may not have been made",
        ),
        (tasks::Hold::Procedure, None, b"restart vetoed: missing grant; amend authority and release"),
    ] {
        let (mut core, mut limits) = make_tree();
        limits.documents.text_bytes = 512;
        send_task(
            &mut core,
            &limits,
            tasks::Event::HoldFrom {
                task: 2,
                why,
                source: Box::new(tasks::HoldSource::Account { connector: 2, entry, words: words.into() }),
            },
        );
        let row = core.tasks.task(2).unwrap();
        let hold = chip_from_row(&limits, row).unwrap().details.hold.unwrap();
        let explanation = &hold.words.as_ref().unwrap().bytes;
        assert!(skein_lib::bytes::find(explanation, words).is_some());
        assert!(skein_lib::bytes::find(explanation, b"Held since 1970-01-01T00:00Z.").is_some());
        assert_eq!(hold.account, Some(Part { connector: 2, kind: PartKind::Hold, key: PartKey::Number(2) }));
        for subject in [Subject::Task { task: 2 }, Subject::Escalation { task: 2 }] {
            let document = make(&core, &limits, 1, &subject, &window(), Wall::EPOCH).unwrap();
            let task = if let Document::Task(task) = document {
                task
            } else if let Document::Escalation(escalation) = document {
                escalation.task
            } else {
                panic!("task document")
            };
            assert_eq!(task.hold.unwrap(), hold);
        }
    }
}

#[test]
fn a_refused_procedure_batch_sends_its_findings_to_its_connector() {
    let (mut core, limits) = tree_core();
    let mut parent = new_row(&core, 1, tasks::Funder::Period { project: 1, period: 1 }, None);
    parent.executor = tasks::Executor::Procedure { connector: 2, code: 1 };
    send_task(
        &mut core,
        &limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(1)),
            creator: tasks::Party::Person(1),
            batch: Box::new([parent]),
        },
    );
    let child = new_row(&core, 2, tasks::Funder::Task(1), None);
    let mut authority = child.authority;
    authority.budget.spend = u64::MAX;
    let delegate = Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: jig_domain_tasks::CharterScope::Project,
        executor: child.executor,
        spec: child.spec,
        contract: child.contract,
        authority,
        deadline: tasks::Deadline::Named,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(child.wake),
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: people::Budget::Named,
    };
    let (_, _, step_number) = core.tasks.procedure_due(1).expect("due procedure");
    let mut out = connector_step(
        &mut core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
        2,
        contract::Up::Procedures(contract::procedures::Up::Step {
            task: 1,
            step: step_number,
            code: 1,
            decision: ProcedureStep {
                card: None,
                ops: Box::new([Op::Create { batch: Batch::Tasks(Box::new([delegate])) }]),
                ..ProcedureStep::new(StepEnd::Wait)
            },
        }),
    );
    let mut refused = false;
    while let Some(request) = out.pop() {
        if let Output::Port(Request::Ask(
            contract::Connector(2),
            contract::Ask::Procedures(contract::procedures::Ask::StepRefused {
                task: 1,
                why: Refused { at: None, why: Why::Denied { findings, .. } },
                ..
            }),
        )) = request
        {
            assert!(!findings.is_empty(), "the admission findings reach the connector");
            refused = true;
        }
    }
    assert!(refused);
    assert!(core.tasks.task(1).unwrap().delegates.is_empty());
}
