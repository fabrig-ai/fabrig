use jig_domain_tasks::{
    self as tasks, Active, End, Event, Executor, Funder, Party, Phase, ProcedureDecision, TaskResult,
};
use jig_tasks_world::{LIMITS, PERSON as REQUESTER, PERSON_PARTY, Reply, World, task};
use skein_lib::ReplyTo;

const ROOT: u64 = 1;
const PROCEDURE: u64 = 2;
const CHILD: u64 = 3;
const NEXT_CHILD: u64 = 4;
const AMENDMENT: u64 = 10;
const MESSAGE: u64 = 11;

fn step(world: &mut World, task: u64, step: u64, decision: ProcedureDecision) -> Reply {
    let key = stage_step(world, task, step, decision);
    world.durable();
    world.deliver();
    world.replies[&key].clone()
}

fn stage_step(world: &mut World, task: u64, step: u64, decision: ProcedureDecision) -> u64 {
    let reply_to = world.to();
    let key = reply_to.into_token().raw();
    let read = world.contexts.get(&task).and_then(|context| context.inbox.last().map(|word| word.number));
    world.stage(Event::Procedure {
        reads_project: false,
        read,
        reply_to: ReplyTo::new(skein_lib::Token::new(key)),
        task,
        step,
        decision,
    });
    key
}

#[test]
fn a_procedure_steps_through_delegates_to_its_result() {
    let mut world = World::new(201, LIMITS);
    world.make(PERSON_PARTY, vec![task(1, &[])]);
    let mut procedure = task(2, &[]);
    procedure.executor = Executor::Procedure { connector: 1, code: 1 };
    procedure.funder = Funder::Task(1);
    world.make(Party::Task(1), vec![procedure]);
    assert_eq!(world.record(2).phase, Phase::Active(Active::Due));
    let mut child = task(3, &[]);
    child.funder = Funder::Task(2);
    assert_eq!(
        step(
            &mut world,
            2,
            1,
            ProcedureDecision { card: None, batch: Box::new([child]), ..ProcedureDecision::new(tasks::StepEnd::Wait) }
        ),
        Reply::Made(vec![3])
    );
    assert_eq!(world.record(2).phase, Phase::Active(Active::Idle));
    world.claim_task(3);
    world.terminal(
        3,
        End::Finished {
            result: TaskResult::Report { raised: Box::new([]), words: Box::new([7]) },
            cancel_delegates: false,
        },
    );
    world.settle(3);
    assert_eq!(world.record(2).phase, Phase::Active(Active::Due));
    assert_eq!(
        step(
            &mut world,
            2,
            2,
            ProcedureDecision::new(tasks::StepEnd::Result(TaskResult::Report {
                raised: Box::new([]),
                words: Box::new([8])
            }))
        ),
        Reply::Done
    );
    world.settle(2);
    assert!(
        matches!(world.results.get(&2), Some(tasks::Ending::Done(TaskResult::Report { words , .. })) if words.as_ref() == [8])
    );
    let before = world.records.clone();
    world.restart();
    assert_eq!(world.records, before);
}

fn procedure_with_child() -> World {
    let mut world = World::new(202, LIMITS);
    world.make(Party::Person(REQUESTER), vec![task(ROOT, &[])]);
    let mut procedure = task(PROCEDURE, &[]);
    procedure.executor = Executor::Procedure { connector: 1, code: 1 };
    procedure.funder = Funder::Task(ROOT);
    world.make(Party::Task(ROOT), vec![procedure]);
    let mut child = task(CHILD, &[]);
    child.funder = Funder::Task(PROCEDURE);
    step(
        &mut world,
        PROCEDURE,
        1,
        ProcedureDecision { card: None, batch: Box::new([child]), ..ProcedureDecision::new(tasks::StepEnd::Wait) },
    );
    world.send(Event::WakeProcedure { task: PROCEDURE });
    world
}

fn amendment() -> tasks::Amend {
    tasks::Amend {
        funder: None,
        task: CHILD,
        message: AMENDMENT,
        stop_run: false,
        amendment: Box::new(tasks::Amendment {
            wake_mark: None,
            cadence: None,
            name: None,
            tracked: None,
            addressed: None,
            instructions: None,
            release: None,
            spec: Some(tasks::Spec {
                job: None,
                asks: false,
                words: b"amended".as_slice().into(),
                parameters: Box::new([]),
                inputs: Box::new([]),
            }),
            wake: None,
            dependencies: None,
            authority: None,
            llm: None,
            reason: b"evidence".as_slice().into(),
        }),
    }
}

fn message(words: &[u8]) -> tasks::Message {
    tasks::Message {
        task: CHILD,
        word: tasks::Word {
            forced: false,
            number: MESSAGE,
            from: Party::Task(PROCEDURE),
            kind: tasks::MessageKind::Words,
            words: words.into(),
            at: skein_lib::Wall::EPOCH,
            hits: 1,
            eligible: true,
            each: false,
            passed: None,
        },
    }
}

#[test]
fn a_step_amending_and_messaging_commits_as_one_decision() {
    let mut world = procedure_with_child();
    let decision = ProcedureDecision {
        card: None,
        amendments: Box::new([amendment()]),
        messages: Box::new([tasks::ProcedureMessage::ordinary(message(b"hello"))]),
        ..ProcedureDecision::new(tasks::StepEnd::Wait)
    };
    assert_eq!(step(&mut world, PROCEDURE, 2, decision), Reply::Done);
    assert_eq!(world.record(CHILD).spec.words.as_ref(), b"amended");
    assert_eq!(world.record(CHILD).revisions.spec, 1);
    assert_eq!(
        world.record(CHILD).inbox.iter().find(|word| word.number == MESSAGE).expect("step message").words.as_ref(),
        b"hello"
    );
    let before = world.records.clone();
    world.restart();
    assert_eq!(world.records, before);
}

#[test]
fn a_step_with_one_refused_part_changes_nothing() {
    let mut world = procedure_with_child();
    let before = world.records.clone();
    let decision = ProcedureDecision {
        card: None,
        amendments: Box::new([amendment()]),
        messages: Box::new([tasks::ProcedureMessage::ordinary(message(b""))]),
        ..ProcedureDecision::new(tasks::StepEnd::Wait)
    };
    assert_eq!(
        step(&mut world, PROCEDURE, 2, decision),
        Reply::Refused(tasks::Problem {
            task: Some(CHILD),
            why: tasks::Refusal::Read,
            blocked_by: None,
            recipe: None,
            capacity: None,
            deferral: None,
        })
    );
    assert_eq!(world.records, before);
}

#[test]
fn a_step_counts_its_batch_before_admitting_a_tracking_amendment() {
    let mut world = procedure_with_child();
    world.env.limits.project_goals = 1;
    let mut child = task(NEXT_CHILD, &[]);
    child.funder = Funder::Task(PROCEDURE);
    child.numbers.budget = 0;
    child.authority.budget.spend = 0;
    child.tracked = Some(1);
    let mut part = amendment();
    part.amendment.tracked = Some(tasks::Tracking::Tracked { priority: 2 });
    let before = world.records.clone();
    let decision = ProcedureDecision {
        card: None,
        batch: Box::new([child]),
        amendments: Box::new([part]),
        ..ProcedureDecision::new(tasks::StepEnd::Wait)
    };
    assert_eq!(
        step(&mut world, PROCEDURE, 2, decision),
        Reply::Refused(tasks::Problem {
            task: Some(CHILD),
            why: tasks::Refusal::Goals,
            blocked_by: None,
            recipe: None,
            capacity: None,
            deferral: None,
        })
    );
    assert_eq!(world.records, before);
}

const PROPOSAL: u64 = 12;
const NEXT_PROPOSAL: u64 = 13;
const PROPOSAL_ROOM_CASES: [(&str, bool); 2] = [("existing proposal", true), ("delegate reservation", false)];

fn proposal(world: &World, number: u64) -> tasks::Proposal {
    tasks::Proposal {
        number,
        proposer: PROCEDURE,
        project: world.record(PROCEDURE).project,
        action: tasks::ProposalAction::Widen { task: PROCEDURE, authority: world.record(PROCEDURE).authority.clone() },
        reason: Box::new([]),
        as_holder: false,
        state: tasks::ProposalState::Pending {
            holder: tasks::ProposalHolder::Task(ROOT),
            since: skein_lib::Wall::EPOCH,
            holding: None,
        },
    }
}

#[test]
fn a_step_with_no_room_for_its_proposal_keeps_its_message_uncommitted() {
    for (case, pending) in PROPOSAL_ROOM_CASES {
        let mut world = procedure_with_child();
        let cause = if pending {
            let proposal = proposal(&world, PROPOSAL);
            let reply_to = world.to();
            world.send(Event::Propose { reply_to, proposal });
            tasks::CapacityCause::Proposals { limit: 1 }
        } else {
            world.env.limits.inbox_messages = 1;
            tasks::CapacityCause::Inbox { task: PROCEDURE, messages: 1, bytes: LIMITS.inbox_bytes }
        };
        let before = world.records.clone();
        let decision = ProcedureDecision {
            card: None,
            messages: Box::new([tasks::ProcedureMessage::ordinary(message(b"hello"))]),
            proposals: Box::new([proposal(&world, NEXT_PROPOSAL)]),
            ..ProcedureDecision::new(tasks::StepEnd::Wait)
        };
        assert_eq!(
            step(&mut world, PROCEDURE, 2, decision),
            Reply::Refused(tasks::Problem::capacity(
                Some(PROCEDURE),
                tasks::Refusal::Busy,
                tasks::Capacity {
                    project: Some(1),
                    by: Party::Task(PROCEDURE),
                    action: tasks::CapacityAction::Proposal { number: NEXT_PROPOSAL },
                    cause,
                },
            )),
            "{case}"
        );
        assert_eq!(world.records, before, "{case}");
    }
}

fn new_child() -> tasks::New {
    let mut child = task(NEXT_CHILD, &[]);
    child.funder = Funder::Task(PROCEDURE);
    child.numbers.budget = 0;
    child.authority.budget.spend = 0;
    child
}

fn refused_without_writes(world: &mut World, decision: ProcedureDecision, why: tasks::Refusal) {
    let before = world.records.clone();
    let capacities = world.capacity_refusals();
    let key = stage_step(world, PROCEDURE, 2, decision);
    assert!(matches!(world.staged_requests(), [tasks::Request::Refused { problem, .. }] if problem.why == why));
    assert_eq!(world.capacity_refusals(), capacities);
    assert_eq!(world.record(PROCEDURE).attempt, 1);
    world.durable();
    world.deliver();
    assert!(matches!(&world.replies[&key], Reply::Refused(problem) if problem.why == why));
    assert_eq!(world.records, before);
}

#[test]
fn a_step_refuses_a_second_amendment_that_precedes_the_first_without_making_its_batch() {
    let mut world = procedure_with_child();
    let mut first = amendment();
    first.message = MESSAGE;
    refused_without_writes(
        &mut world,
        ProcedureDecision {
            card: None,
            batch: Box::new([new_child()]),
            amendments: Box::new([first, amendment()]),
            ..ProcedureDecision::new(tasks::StepEnd::Wait)
        },
        tasks::Refusal::Read,
    );
}

#[test]
fn a_step_refuses_words_made_stale_by_its_amendment_without_making_its_batch() {
    let mut world = procedure_with_child();
    let mut part = amendment();
    part.message = MESSAGE;
    refused_without_writes(
        &mut world,
        ProcedureDecision {
            card: None,
            batch: Box::new([new_child()]),
            amendments: Box::new([part]),
            messages: Box::new([tasks::ProcedureMessage::ordinary(message(b"hello"))]),
            ..ProcedureDecision::new(tasks::StepEnd::Wait)
        },
        tasks::Refusal::Read,
    );
}

#[test]
fn a_step_applies_its_batch_amendments_words_proposal_and_cancel_once() {
    let mut world = procedure_with_child();
    let mut second = amendment();
    second.message = MESSAGE;
    second.amendment.spec.as_mut().expect("amended spec").words = b"second".as_slice().into();
    let mut sent = message(b"hello");
    sent.word.number = MESSAGE + 1;
    let offered = proposal(&world, PROPOSAL);
    let before = world.record(PROCEDURE).revision;
    let key = stage_step(
        &mut world,
        PROCEDURE,
        2,
        ProcedureDecision {
            card: None,
            batch: Box::new([new_child()]),
            amendments: Box::new([amendment(), second]),
            messages: Box::new([tasks::ProcedureMessage::ordinary(sent)]),
            proposals: Box::new([offered.clone()]),
            cancels: Box::new([tasks::Cancel {
                task: CHILD,
                reason: b"done".as_slice().into(),
                grace: None,
                message: None,
            }]),
            ..ProcedureDecision::new(tasks::StepEnd::Wait)
        },
    );
    assert_eq!(
        world.staged_requests().iter().filter(|request| matches!(request, tasks::Request::Made { .. })).count(),
        1
    );
    assert!(!world.staged_requests().iter().any(|request| matches!(
        request,
        tasks::Request::Done { .. } | tasks::Request::Sent { .. } | tasks::Request::Refused { .. }
    )));
    world.durable();
    world.deliver();
    assert_eq!(world.replies[&key], Reply::Made(vec![NEXT_CHILD]));
    assert_eq!(world.record(CHILD).revisions.spec, 2);
    assert_eq!(world.record(CHILD).revision, 3);
    assert_eq!(world.record(CHILD).spec.words.as_ref(), b"second");
    assert_eq!(world.record(CHILD).inbox.iter().filter(|word| word.number == MESSAGE + 1).count(), 1);
    assert!(matches!(world.record(CHILD).phase, Phase::Closing(_)));
    assert_eq!(world.record(PROCEDURE).revision, before + 1);
    assert_eq!(world.record(PROCEDURE).proposal.as_deref(), Some(&offered));
    assert_eq!(world.record(PROCEDURE).delegates.as_ref(), [CHILD, NEXT_CHILD]);
    let records = world.records.clone();
    world.restart();
    assert_eq!(world.records, records);
}

#[test]
fn a_step_checks_duplicate_cancels_against_the_first_and_keeps_its_batch_unmade() {
    let mut world = procedure_with_child();
    let cancel = tasks::Cancel { task: CHILD, reason: Box::new([]), grace: None, message: None };
    refused_without_writes(
        &mut world,
        ProcedureDecision {
            card: None,
            batch: Box::new([new_child()]),
            cancels: Box::new([cancel.clone(), cancel]),
            ..ProcedureDecision::new(tasks::StepEnd::Wait)
        },
        tasks::Refusal::State,
    );
}

#[test]
fn a_step_counts_each_questions_reply_credit_before_its_next_message_or_proposal() {
    for proposing in [false, true] {
        let mut world = procedure_with_child();
        // The child can hold both questions and their notices. Two words
        // after the offer leave only one reply credit in the procedure's inbox.
        world.env.limits.inbox_messages = 4;
        world.env.limits.inbox_bytes = 1024;
        for number in [MESSAGE - 2, MESSAGE - 1] {
            let reply_to = world.to();
            let mut late = message(b"late");
            late.task = PROCEDURE;
            late.word.from = Party::Task(ROOT);
            late.word.number = number;
            world.send(Event::Message { reply_to, project: 1, operation: late });
        }
        assert_eq!(world.record(PROCEDURE).inbox.len(), 2);
        let mut first = message(b"first?");
        first.word.kind = tasks::MessageKind::Question;
        let mut second = message(b"second?");
        second.word.kind = tasks::MessageKind::Question;
        second.word.number = MESSAGE + 1;
        let offered = proposal(&world, PROPOSAL);
        let first = tasks::ProcedureMessage::ordinary(first);
        let second = tasks::ProcedureMessage::ordinary(second);
        let messages = if proposing { vec![first] } else { vec![first, second] };
        let proposals = if proposing { vec![offered] } else { vec![] };
        refused_without_writes(
            &mut world,
            ProcedureDecision {
                card: None,
                messages: messages.into_boxed_slice(),
                proposals: proposals.into_boxed_slice(),
                ..ProcedureDecision::new(tasks::StepEnd::Wait)
            },
            tasks::Refusal::Busy,
        );
    }
}

#[test]
fn procedure_words_share_the_specification_bound_with_parameters() {
    let mut world = World::new(207, LIMITS);
    world.make(Party::Person(REQUESTER), vec![task(ROOT, &[])]);
    let mut procedure = task(PROCEDURE, &[]);
    procedure.executor = Executor::Procedure { connector: 1, code: 1 };
    procedure.funder = Funder::Task(ROOT);
    procedure.spec.parameters = Box::new([tasks::Parameter::Bytes { name: 1, value: Box::new([b'p'; 8]) }]);
    world.make(Party::Task(ROOT), vec![procedure]);
    let bound = usize::try_from(LIMITS.spec_bytes).expect("spec bound") - 8;
    assert_eq!(
        step(
            &mut world,
            PROCEDURE,
            1,
            ProcedureDecision {
                card: None,
                words: Some(vec![b'x'; bound].into_boxed_slice()),
                ..ProcedureDecision::new(tasks::StepEnd::Wait)
            }
        ),
        Reply::Done
    );
    world.send(Event::WakeProcedure { task: PROCEDURE });
    let before = world.record(PROCEDURE).clone();
    for words in [vec![b'x'; bound + 1], vec![255]] {
        let reply = step(
            &mut world,
            PROCEDURE,
            2,
            ProcedureDecision {
                card: None,
                words: Some(words.into_boxed_slice()),
                ..ProcedureDecision::new(tasks::StepEnd::Wait)
            },
        );
        assert!(matches!(reply, Reply::Refused(problem) if problem.why == tasks::Refusal::Spec));
        assert_eq!(world.record(PROCEDURE), &before);
    }
}

#[test]
fn a_procedure_names_its_own_work_and_other_roots_in_its_project() {
    use jig_tasks_kit::work_lineage::{NESTED, NESTED_TITLE, OUTER, OUTER_TITLE, nested};
    let context = nested();
    assert_eq!(context.work_root, Some(NESTED));
    assert_ne!(context.root, NESTED);
    let roots: Vec<_> = context.work_lineage.iter().map(|root| (root.task, root.title.as_ref())).collect();
    assert_eq!(roots.as_slice(), &[(NESTED, NESTED_TITLE), (OUTER, OUTER_TITLE)]);
}
