use crate::passed_messages::{AGENT, GATHERING, configured, party_make, receipt, run_op_from, seed_row, sent, world};
use jig_core_world::fixtures::{CONNECTOR, PARTY, PROJECT, live_row};
use jig_core_world::world::World;
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use skein_lib::Rng;

#[derive(Clone, Copy, Debug)]
struct Reader {
    task: u64,
    words: bool,
    questions: bool,
}

fn check(world: &World, chain: &[Reader], sender: u64, deployment: bool, question: bool, message: u64) {
    let addressed = chain.last().expect("addressed task").task;
    let task = chain.iter().rev().find(|reader| if question { reader.questions } else { reader.words });
    let (holding, requester, answerer) = match task {
        Some(reader) => (reader.task, false, tasks::Party::Task(reader.task)),
        None if !deployment => (chain[0].task, true, tasks::Party::Person(PARTY)),
        None => {
            assert_eq!(message, 0);
            return;
        }
    };
    assert_ne!(message, 0);
    let mark = (holding != addressed || requester).then_some(tasks::Passed { task: addressed, requester });
    for reader in chain {
        let row = live_row(world, reader.task);
        let item = row.inbox.iter().find(|item| item.number == message);
        if reader.task == holding && !(question && requester) {
            let item = item.expect("delivered at its reader");
            assert_eq!((item.from, item.passed), (tasks::Party::Task(sender), mark));
        } else {
            assert!(item.is_none(), "wrong holding task: {}", reader.task);
        }
        if question {
            assert_eq!(row.question_lines.iter().any(|line| line.message == message), reader.task == holding);
        }
    }
    if question {
        let credit =
            live_row(world, sender).questions.iter().find(|credit| credit.number == message).expect("question credit");
        assert_eq!((credit.asked, credit.answerer, credit.passed), (tasks::Party::Task(holding), answerer, mark));
    }
}

#[test]
fn random_messages_find_the_first_reader_across_restart() {
    const SLOTS: u32 = 6;
    for seed in 4100..4112 {
        let mut random = Rng::new(seed);
        let deployment = seed % 3 == 0;
        let depth = u32::try_from(1 + random.below(4)).expect("small depth");
        let declarations: Vec<_> = (3..=6)
            .map(|code| tasks::ProcedureTakes {
                connector: CONNECTOR,
                code,
                words: random.below(2) == 0,
                questions: random.below(2) == 0,
            })
            .collect();
        let (config, mut limits) = configured(seed, &declarations, 16, None);
        limits.engine.fleet.slots = SLOTS;
        limits.engine.fleet.engine_slots = SLOTS;
        limits.engine.fleet.attempts = 8;
        jig_core_world::peers::journal(&mut limits);
        let mut world = world(seed, config, &limits);
        let mut chain = Vec::new();
        let mut parent = None;
        for at in 0..depth {
            let declaration = declarations[usize::try_from(at).expect("bounded depth")];
            let (executor, words, questions) = if at == 0 && seed % 3 == 1 {
                (GATHERING, false, false)
            } else if at == 0 && seed % 3 == 2 || at != 0 && random.below(2) == 0 {
                (AGENT, true, true)
            } else {
                (
                    tasks::Executor::Procedure { connector: CONNECTOR, code: declaration.code },
                    declaration.words,
                    declaration.questions,
                )
            };
            let task =
                party_make(&mut world, parent, executor, depth - at, 90 + u8::try_from(at).expect("small depth"));
            chain.push(Reader { task, words, questions });
            parent = Some(task);
        }
        let sender = party_make(&mut world, parent, AGENT, 0, 95);
        if deployment {
            let mut root = live_row(&world, chain[0].task).clone();
            root.requester = tasks::Party::Deployment { project: PROJECT };
            seed_row(&mut world, root);
            world.restart_with(configured(seed, &declarations, 16, None).0);
            crate::run_helpers::hello_with_slots(&mut world, Box::new([]), SLOTS);
        }
        let addressed = parent.expect("sender's requester");
        let mut heard = Vec::new();
        for position in 0..4 {
            if position == 2 {
                world.restart_with(configured(seed, &declarations, 16, None).0);
                crate::run_helpers::hello_with_slots(&mut world, Box::new([]), SLOTS);
                for &(question, message) in &heard {
                    check(&world, &chain, sender, deployment, question, message);
                }
            }
            let question = random.below(2) == 0;
            let kind = if question { tasks::MessageKind::Question } else { tasks::MessageKind::Words };
            let reader = chain.iter().rev().find(|reader| if question { reader.questions } else { reader.words });
            run_op_from(
                &mut world,
                sender,
                position,
                ops::Op::Message { task: addressed, kind, words: b"seeded message".as_slice().into() },
            );
            let message = match reader {
                None if deployment => {
                    assert_eq!(
                        world.answers.last().expect("refused").2,
                        core::CallPart::MessageRefused(tasks::Problem::new(
                            Some(addressed),
                            tasks::Refusal::Unread { question }
                        ),)
                    );
                    0
                }
                _ => {
                    let expected = match reader {
                        Some(reader) if reader.task == addressed => None,
                        Some(reader) => Some(tasks::Party::Task(reader.task)),
                        None => Some(tasks::Party::Person(PARTY)),
                    };
                    assert_eq!(
                        receipt(&world),
                        expected.map(|reader| core::MessagePass { reader, addressed, question })
                    );
                    sent(&world)
                }
            };
            heard.push((question, message));
            check(&world, &chain, sender, deployment, question, message);
        }
    }
}
