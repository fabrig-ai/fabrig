//! Run calls feed the person's inbox through the holding task, not a seeded word
//! (`jig/docs/design/domain/tasks/messages.md`, 5; `jig/docs/design/domain/people/README.md`, 5).
use crate::parties::{
    delegation::{A, G, answer_gathering_question, deployment_gathering, question_world},
    words::{count, done, read_words, seen},
};
use crate::passed_messages::{non_reading_procedure_chain, receipt, send, sent};
use jig_core_world::{
    fixtures::{PARTY, PROJECT, finish_chat, inbox_objects, live_row, second_party},
    reads::Parties,
    world::World,
};
use jig_domain_core::{self as core, documents, reads};
use jig_domain_people::Role;
use jig_domain_tasks::{self as tasks, MessageKind, Party};

const WORDS: &[u8] = b"the delegate has finished checking";

fn tell_person(world: &mut World, holding: u64, addressed: u64) -> u64 {
    let arrivals = world.need_arrivals.len();
    send(world, addressed, 0, MessageKind::Words, WORDS);
    let message = sent(world);
    assert_eq!(receipt(world), Some(core::MessagePass { addressed, reader: Party::Person(PARTY), question: false }));
    assert_eq!(&world.need_arrivals[arrivals..], &[(PARTY, PROJECT, holding, 1)]);
    message
}

fn show_words(world: &mut World, holding: u64, addressed: u64, sender: u64, message: u64) {
    let sign_in = world.sign_in.expect("requester signed in");
    assert_eq!(inbox_objects(world, sign_in, reads::Group::Needs), [documents::InboxObject::Words { message }]);
    assert_eq!(count(world), 1);
    let reads::Answer::Document(document) = read_words(world, holding, message) else { panic!("live words") };
    let documents::Document::Words(words) = document.as_ref() else { panic!("words document") };
    assert_eq!(
        (words.task, words.message, words.addressed, words.from),
        (holding, message, addressed, Party::Task(sender))
    );
    assert_eq!(words.words.bytes.as_ref(), WORDS);
    assert!(!words.words.cut);
}

fn mark_read(world: &mut World, holding: u64, message: u64) {
    let sign_in = world.sign_in.expect("requester signed in");
    let mark = seen(world, sign_in, 165, holding, message);
    done(world, mark);
    assert!(!live_row(world, holding).inbox.iter().any(|word| word.number == message));
    assert_eq!(inbox_objects(world, sign_in, reads::Group::Needs), []);
    assert_eq!(count(world), 0);
    assert_eq!(read_words(world, holding, message), &reads::Answer::None(reads::Why::Unknown));
}

#[test]
fn a_gatherings_passed_words_arrive_and_leave_by_seen() {
    let mut world = question_world(420, false);
    finish_chat(&mut world, 0, b"");
    let message = tell_person(&mut world, G, G);
    show_words(&mut world, G, G, A, message);
    mark_read(&mut world, G, message);
}

#[test]
fn a_person_reads_words_addressed_two_non_readers_below_them() {
    let (mut world, gathering, procedure, delegate) = non_reading_procedure_chain(421);
    world.reads = Some(Parties::new(world.store.applied));
    let message = tell_person(&mut world, gathering, procedure);
    show_words(&mut world, gathering, procedure, delegate, message);
    assert!(live_row(&world, procedure).inbox.is_empty());
    mark_read(&mut world, gathering, message);
}

#[test]
fn unread_words_under_a_deployment_never_arrive_for_a_person() {
    let mut world = deployment_gathering(422);
    let requester = world.sign_in.expect("signed in");
    let other = second_party(&mut world, b"another member", Role::Member);
    let arrivals = world.need_arrivals.len();
    send(&mut world, G, 0, MessageKind::Words, WORDS);
    assert_eq!(
        world.answers.last().expect("call answered").2,
        core::CallPart::MessageRefused(tasks::Problem::new(Some(G), tasks::Refusal::Unread { question: false }))
    );
    assert_eq!(world.need_arrivals.len(), arrivals);
    assert!(live_row(&world, G).inbox.is_empty());
    for viewer in [requester, other] {
        assert_eq!(inbox_objects(&mut world, viewer, reads::Group::Words), []);
        assert_eq!(count(&mut world), 0);
    }
}

#[test]
fn a_restart_retains_passed_words_without_telling_their_arrival_again() {
    let seed = 423;
    let mut world = question_world(seed, false);
    finish_chat(&mut world, 0, b"");
    let message = tell_person(&mut world, G, G);
    let arrivals = world.need_arrivals.len();
    world.restart(seed, false);
    show_words(&mut world, G, G, A, message);
    assert_eq!(world.need_arrivals.len(), arrivals);
    mark_read(&mut world, G, message);
}

#[test]
fn a_passed_question_waits_for_its_person_with_either_answer_setting() {
    for person_answers in [false, true] {
        let mut world = question_world(424, person_answers);
        finish_chat(&mut world, 0, b"");
        send(&mut world, G, 0, MessageKind::Question, b"proceed?");
        let question = sent(&world);
        assert_eq!(
            receipt(&world),
            Some(core::MessagePass { addressed: G, reader: Party::Person(PARTY), question: true })
        );
        let sign_in = world.sign_in.expect("requester signed in");
        assert_eq!(
            inbox_objects(&mut world, sign_in, reads::Group::Needs),
            [documents::InboxObject::Question { message: question }],
            "person_answers={person_answers}"
        );
        answer_gathering_question(&mut world, sign_in, question, b"proceed");
        assert!(
            live_row(&world, A).inbox.iter().any(|word| word.from == Party::Task(G)
                && word.kind == MessageKind::Answer { question }
                && word.words.as_ref() == b"proceed"),
            "answer: {:?}",
            world.people_answers.last()
        );
        assert_eq!(inbox_objects(&mut world, sign_in, reads::Group::Needs), []);
    }
}
