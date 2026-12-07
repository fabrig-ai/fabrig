use jig_domain_tasks::{
    self as tasks, Active, End, Event, Executor, MessageKind, Phase, ProcedureDecision, StepEnd, WakeRule, Word,
};
use jig_tasks_world::{LIMITS, PERSON_PARTY, Reply, World, response, task};
use skein_lib::Wall;

const TASK: u64 = 1;

pub(crate) fn idle(seed: u64, procedure: bool) -> World {
    let mut world = World::new(seed, tasks::Limits { inbox_messages: 16, ..LIMITS });
    let mut recipient = task(TASK, &[]);
    recipient.wake.words = WakeRule::Immediate;
    if procedure {
        recipient.executor = Executor::Procedure { connector: 1, code: 1 };
    } else {
        let mut charters = jig_tasks_world::charters();
        charters[0].resumes = true;
        world.send(Event::Charters { newest: 1, charters, catalogue: jig_tasks_world::catalogue() });
    }
    assert_eq!(world.make(PERSON_PARTY, vec![recipient]), Reply::Made(vec![TASK]));
    if procedure {
        fence(&mut world, true, &[]);
    } else {
        assert_eq!(
            response(&mut world, |reply_to| Event::Subscribe {
                reads_project: false,
                reply_to,
                task: TASK,
                subscription: tasks::Subscription {
                    number: 99,
                    kind: tasks::SubscriptionKind::Timer { at: Wall::from_nanos(10_000_000_000), period: None }
                },
            }),
            Reply::Done
        );
        world.claim_fresh(TASK);
        assert!(matches!(world.terminal(TASK, End::Parked), Reply::Acknowledged(_)));
    }
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Idle));
    world
}

pub(crate) fn say(world: &mut World, number: u64, held: bool) {
    let before = world.record(TASK).phase.clone();
    assert_eq!(
        response(world, |reply_to| Event::Message {
            reply_to,
            project: 1,
            operation: tasks::Message {
                task: TASK,
                word: Word {
                    forced: false,
                    number,
                    from: PERSON_PARTY,
                    kind: MessageKind::Words,
                    words: b"one word".as_slice().into(),
                    at: Wall::EPOCH,
                    hits: 1,
                    eligible: false,
                    each: false,
                    passed: held.then_some(tasks::Passed { task: TASK, requester: true }),
                },
            },
        }),
        Reply::Done
    );
    if held {
        assert_eq!(world.record(TASK).phase, before, "held words do not wake");
        assert!(!world.run_context(TASK).inbox.iter().any(|word| word.number == number));
    }
}

pub(crate) fn fence(world: &mut World, procedure: bool, ordinary: &[u64]) {
    let numbers = |inbox: &[Word]| inbox.iter().map(|word| word.number).collect::<Vec<_>>();
    assert_eq!(numbers(&world.run_context(TASK).inbox), ordinary, "the fresh context belongs to the executor");
    if procedure {
        assert_eq!(numbers(&world.contexts[&TASK].inbox), ordinary, "the offered step context is filtered");
        let (_, _, step) = world.procedure_due(TASK).expect("due procedure");
        assert_eq!(
            response(world, |reply_to| Event::Procedure {
                reads_project: false,
                reply_to,
                task: TASK,
                step,
                read: ordinary.last().copied(),
                decision: ProcedureDecision::new(StepEnd::Wait),
            }),
            Reply::Done
        );
    } else {
        world.claim_fresh(TASK);
        let attempt = world.record(TASK).attempt;
        let read = ordinary.last().copied();
        assert_eq!(
            response(world, |reply_to| Event::Turn {
                refused: Box::new([]),
                reply_to,
                task: TASK,
                attempt,
                turn: 1,
                read,
                offered: read,
                outstanding: ordinary.into(),
                holding_offers: Box::new([]),
                cumulative: 0,
            }),
            Reply::Turn(tasks::Accepted::New)
        );
        assert!(matches!(world.terminal(TASK, End::Parked), Reply::Acknowledged(_)));
    }
    assert_eq!(world.record(TASK).phase, Phase::Active(Active::Idle));
}

pub(crate) fn remaining(world: &World, held: &[u64]) {
    assert_eq!(world.record(TASK).inbox.iter().map(|word| word.number).collect::<Vec<_>>(), held);
    assert!(world.run_context(TASK).inbox.is_empty());
}

#[test]
fn only_the_executor_s_word_wakes_is_offered_and_is_taken() {
    for procedure in [false, true] {
        let mut world = idle(3921, procedure);
        say(&mut world, 1, true);
        say(&mut world, 2, false);
        fence(&mut world, procedure, &[2]);
        remaining(&world, &[1]);
    }
}
