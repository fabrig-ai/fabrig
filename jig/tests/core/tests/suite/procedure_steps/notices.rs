use super::{decide, make_delegate, program_world_with_batch};
use jig_core_world::fixtures::live_row;
use jig_core_world::world::World;
use jig_domain_contract as jig;
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{ReplyTo, Token};

const BATCH: u32 = 1;
const NOTICE_BYTES: usize = tasks::ANSWER_NOTICE_BYTES;

fn step(ops: Box<[ops::Op]>, notices: Box<[core::StepNotice]>) -> core::ProcedureStep {
    core::ProcedureStep { card: None, ops, notices, ..core::ProcedureStep::new(core::StepEnd::Wait) }
}

fn notice(question: u64, target: u64, words: &[u8]) -> core::StepNotice {
    core::StepNotice { question, target, words: words.into() }
}

fn message(task: u64, kind: tasks::MessageKind, words: &[u8]) -> ops::Op {
    ops::Op::Message { task, kind, words: words.into() }
}

fn wake(world: &mut World, task: u64) {
    world.send(root::Event::connector_up(1, jig::Up::Procedures(jig::procedures::Up::Wake { task })));
}

fn question_world(seed: u64) -> (World, u64, u64, u64) {
    let (mut world, asker) = program_world_with_batch(seed, None, None, Some(BATCH));
    let recipient = make_delegate(&mut world, asker);
    wake(&mut world, asker);
    decide(
        &mut world,
        asker,
        step(Box::new([message(recipient, tasks::MessageKind::Question, b"ready?")]), Box::new([])),
    );
    let question = live_row(&world, recipient).inbox.last().expect("sent word").number;
    (world, asker, recipient, question)
}

fn answer(world: &mut World, asker: u64, recipient: u64, question: u64) {
    let run = *world.assignments.iter().rev().find(|(task, _)| *task == recipient).expect("recipient agent's run");
    world.send(world.run_act(
        core::CallKey { task: run.0, attempt: run.1, completion: 1, position: 0 },
        ReplyTo::new(Token::new(9003)),
        ops::Op::Message {
            task: asker,
            kind: tasks::MessageKind::Answer { question },
            words: b"yes".as_slice().into(),
        },
        None,
    ));
    assert!(live_row(world, asker).inbox.iter().any(|word| word.kind == tasks::MessageKind::Answer { question }));
}

#[test]
fn a_procedure_notice_fits_beside_a_full_message_batch() {
    let (mut world, asker, recipient, question) = question_world(483);
    answer(&mut world, asker, recipient, question);
    let full_notice = [b'n'; NOTICE_BYTES];
    decide(
        &mut world,
        asker,
        step(
            Box::new([message(recipient, tasks::MessageKind::Words, b"ordinary")]),
            Box::new([notice(question, recipient, &full_notice)]),
        ),
    );
    let got = &live_row(&world, recipient).inbox;
    // The agent has not read its question yet.
    assert_eq!(got.len(), BATCH as usize + 2);
    for (word, expected) in got.iter().skip(1).zip([b"ordinary".as_slice(), full_notice.as_slice()]) {
        assert_eq!(word.kind, tasks::MessageKind::Words);
        assert_eq!(word.from, tasks::Party::Task(asker));
        assert_eq!(word.words.as_ref(), expected);
    }
    assert!(live_row(&world, asker).inbox.is_empty());
}

fn refuses_whole(world: &mut World, asker: u64, recipient: u64, notices: Box<[core::StepNotice]>) {
    let ops = Box::new([message(recipient, tasks::MessageKind::Words, b"ordinary")]);
    let parent = live_row(world, asker).clone();
    let child = live_row(world, recipient).clone();
    decide(
        world,
        asker,
        core::ProcedureStep { card: None, words: Some(b"must not commit".as_slice().into()), ..step(ops, notices) },
    );
    assert_eq!(live_row(world, asker), &parent);
    assert_eq!(live_row(world, recipient), &child);
}

#[test]
fn a_bad_notice_refuses_the_whole_step() {
    let (mut world, asker, recipient, question) = question_world(484);
    let good = || notice(question, recipient, b"notice");
    // The answer arrives after this step's offer, so even its real question
    // number cannot be used until the next step.
    wake(&mut world, asker);
    answer(&mut world, asker, recipient, question);
    refuses_whole(&mut world, asker, recipient, Box::new([good()]));
    decide(&mut world, asker, step(Box::new([]), Box::new([])));
    let other = world.assignments[0].0;
    for bad in [notice(question, other, b"wrong target"), notice(question, recipient, &[b'n'; NOTICE_BYTES + 1])] {
        refuses_whole(&mut world, asker, recipient, Box::new([bad]));
    }
    refuses_whole(&mut world, asker, recipient, Box::new([good(), good()]));
    decide(
        &mut world,
        asker,
        step(Box::new([message(recipient, tasks::MessageKind::Words, b"ordinary")]), Box::new([good()])),
    );
    assert_eq!(live_row(&world, recipient).inbox.last().expect("sent word").words.as_ref(), b"notice");
}
