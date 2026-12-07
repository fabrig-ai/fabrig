use super::*;
use jig_domain_contract::{ops::Op, requests::ApplicationScope};
use jig_domain_core::{self as core, documents, reads};
use skein_lib::{ReplyTo, Token, Wall};

const G: u64 = FIRST;
const A: u64 = LAST;
const WORDS: &[u8] = b"the result is ready";
const AT: Wall = Wall::from_nanos(90_000_000);
const PASSED: tasks::Passed = tasks::Passed { task: G, requester: true };

pub(crate) fn word(number: u64, passed: Option<tasks::Passed>) -> tasks::Word {
    tasks::Word {
        forced: false,
        number,
        from: tasks::Party::Task(A),
        kind: tasks::MessageKind::Words,
        words: WORDS.into(),
        at: AT,
        hits: 1,
        eligible: false,
        each: false,
        passed,
    }
}

pub(crate) fn seed_words(world: &mut World, task: u64, words: Box<[tasks::Word]>) {
    type Root = jig_test_domain::Record;
    let mut row = live_row(world, task).clone();
    let mut header = world.store.rows[&jig_test_domain::Key::Core(core::Key::Core(core::CoreKey::Deployment))].clone();
    let Root::Core(core::Record::Core(core::CoreRecord::Deployment(numbers))) = &mut header else {
        panic!("deployment counters")
    };
    if let Some(last) = words.last() {
        numbers.messages = numbers.messages.max(last.number);
        row.last_message = row.last_message.max(last.number);
    }
    row.inbox = words;
    world.store.seed(Box::new([header, Root::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row))))]));
}

pub(crate) fn count(world: &mut World) -> u32 {
    jig_core_world::reads::ask(world, 3911, reads::Read::Frame);
    let reads::Answer::Document(frame) = jig_core_world::reads::latest(world) else { panic!("me") };
    let documents::Document::Frame(me) = frame.as_ref() else { panic!("me document") };
    me.need_counts.words
}

pub(crate) fn read_words(world: &mut World, task: u64, message: u64) -> &reads::Answer {
    jig_core_world::reads::ask(world, 3912, reads::Read::Words { task, message });
    jig_core_world::reads::latest(world)
}

pub(crate) fn seen(world: &mut World, sign_in: u64, key: u8, task: u64, through: u64) -> people::Seen {
    let seen = people::Seen::Words { task, through };
    ask_as(world, sign_in, key, people::PartyIntent::one(ApplicationScope::Own, Op::Seen { seen }));
    seen
}

pub(crate) fn done(world: &World, seen: people::Seen) {
    assert_eq!(world.people_answers.last(), Some(&people::Reply::Outcome(people::Outcome::MarkedSeen { seen })));
}

#[test]
fn a_gathering_shows_its_delegates_held_words_to_its_requester() {
    let seed = 391;
    let mut world = delegation::question_world(seed, true);
    let sign_in = world.sign_in.expect("requester signed in");
    assert_eq!(inbox(&mut world, sign_in, reads::Group::Needs), []);
    assert_eq!(count(&mut world), 0);
    seed_words(&mut world, G, Box::new([word(1, Some(PASSED))]));
    let arrivals = world.need_arrivals.clone();
    world.restart(seed, false);
    assert_eq!(inbox(&mut world, sign_in, reads::Group::Needs), [documents::InboxObject::Words { message: 1 }]);
    assert_eq!(count(&mut world), 1);
    let reads::Answer::Document(frame) = read_words(&mut world, G, 1) else { panic!("live words") };
    let documents::Document::Words(doc) = frame.as_ref() else { panic!("words document") };
    assert_eq!((doc.task, doc.message, doc.addressed, doc.from, doc.at), (G, 1, G, tasks::Party::Task(A), AT));
    assert_eq!(doc.words.bytes.as_ref(), WORDS);
    assert!(!doc.words.cut);
    assert_eq!(world.need_arrivals, arrivals, "a restored need is not an arrival");
}

#[test]
fn a_gatherings_unmarked_and_task_read_words_do_not_show() {
    let seed = 392;
    let mut world = delegation::question_world(seed, true);
    let requester = world.sign_in.expect("requester signed in");
    let other = jig_core_world::fixtures::second_party(&mut world, b"other reader", people::Role::Member);
    seed_words(&mut world, G, Box::new([word(1, None), word(2, Some(tasks::Passed { requester: false, ..PASSED }))]));
    world.restart(seed, false);
    for sign_in in [requester, other] {
        assert_eq!(inbox(&mut world, sign_in, reads::Group::Words), []);
        assert_eq!(count(&mut world), 0);
        for message in [1, 2] {
            assert_eq!(read_words(&mut world, G, message), &reads::Answer::None(reads::Why::Unknown));
        }
    }
}

fn send_words(world: &mut World, run: (u64, u64), task: u64, completion: u32) -> &core::CallPart {
    world.send(world.run_act(
        core::CallKey { task: run.0, attempt: run.1, completion, position: 0 },
        ReplyTo::new(Token::new(39_200 + u64::from(completion))),
        Op::Message { task, kind: tasks::MessageKind::Words, words: WORDS.into() },
        None,
    ));
    &world.answers.last().expect("send words answer").2
}

#[test]
fn seen_takes_only_the_requesters_prefix_and_returns_room() {
    let seed = 393;
    let mut world = delegation::question_world(seed, true);
    let requester = world.sign_in.expect("requester signed in");
    let other = jig_core_world::fixtures::second_party(&mut world, b"not the requester", people::Role::Member);
    // The delegate reserves the fourth inbox slot.
    let before: Box<[tasks::Word]> = Box::new([word(1, Some(PASSED)), word(2, None), word(3, Some(PASSED))]);
    let through = 2;
    let remaining = 3;
    seed_words(&mut world, G, before.clone());
    world.restart(seed, false);
    crate::run_helpers::hello(&mut world);
    let run = world.assignments.last().copied().expect("delegate run after restore");
    assert_eq!(run.0, A);
    let refused = send_words(&mut world, run, G, 1);
    assert!(
        matches!(refused, core::CallPart::MessageRefused(problem)
        if problem.why == tasks::Refusal::Busy && problem.capacity.is_some()),
        "full inbox: {refused:?}"
    );
    seen(&mut world, other, 120, G, through);
    refusal(&world, people::Refusal::Role { held: Some(people::Role::Member) });
    assert_eq!(live_row(&world, G).inbox, before);
    world.sign_in = Some(requester);
    assert_eq!(count(&mut world), 2);
    let first = seen(&mut world, requester, 121, G, through);
    done(&world, first);
    assert_eq!(live_row(&world, G).inbox.as_ref(), &before[1..]);
    assert_eq!(
        inbox(&mut world, requester, reads::Group::Words),
        [documents::InboxObject::Words { message: remaining }]
    );
    assert_eq!(count(&mut world), 1);
    let retry = seen(&mut world, requester, 121, G, through);
    done(&world, retry);
    assert!(matches!(send_words(&mut world, run, G, 2), core::CallPart::Sent { .. }));
}

pub(crate) fn person_delegate(
    world: &mut World,
    run: (u64, u64),
    completion: u32,
    address: tasks::PersonAddress,
) -> u64 {
    let mut child = jig_core_world::fixtures::member(world, tasks::Executor::Person(address), b"read the words");
    child.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    jig_core_world::fixtures::delegate(world, run, completion, child)
}

#[test]
fn a_run_sends_words_to_the_person_address_and_only_takers_of_taken_tasks() {
    let seed = 394;
    let (configuration, limits) = crate::person_support::person_world_fixture(seed);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    world.reads = Some(jig_core_world::reads::Parties::new(world.store.applied));
    let owner = world.sign_in.expect("owner signed in");
    let other = jig_core_world::fixtures::second_party(&mut world, b"second owner", people::Role::Owner);
    let run = world.assignments[0];
    for (index, address) in
        [tasks::PersonAddress::Person(PARTY), tasks::PersonAddress::Role(OWNER_ROLE)].into_iter().enumerate()
    {
        let completion = 1 + 3 * u32::try_from(index).expect("two addresses");
        let task = person_delegate(&mut world, run, completion, address);
        let arrivals = world.need_arrivals.len();
        let core::CallPart::Sent { message, .. } = *send_words(&mut world, run, task, completion + 1) else {
            panic!("words admitted: {:?}", world.answers.last());
        };
        let item = documents::InboxObject::Words { message };
        assert_eq!(inbox(&mut world, owner, reads::Group::Words), [item]);
        let role = index == 1;
        assert_eq!(inbox(&mut world, other, reads::Group::Words), if role { vec![item] } else { vec![] });
        let delivered = &world.need_arrivals[arrivals..];
        assert_eq!(delivered.len(), if role { 2 } else { 1 });
        assert!(delivered.iter().all(|&(_, project, held, needs)| project == PROJECT && held == task && needs >= 2));
        let marked = seen(&mut world, owner, 123, task, message);
        done(&world, marked);
        assert_eq!(inbox(&mut world, owner, reads::Group::Words), []);
        assert_eq!(inbox(&mut world, other, reads::Group::Words), []);
        if role {
            ask_as(
                &mut world,
                other,
                124,
                people::PartyIntent::one(ApplicationScope::Project(PROJECT), Op::TakePerson { task }),
            );
            assert!(matches!(
                world.people_answers.last(),
                Some(people::Reply::Outcome(people::Outcome::PersonTaken { .. }))
            ));
            let core::CallPart::Sent { message, .. } = *send_words(&mut world, run, task, completion + 2) else {
                panic!("words to taken task admitted");
            };
            assert_eq!(inbox(&mut world, owner, reads::Group::Words), []);
            assert_eq!(inbox(&mut world, other, reads::Group::Words), [documents::InboxObject::Words { message }]);
        }
    }
}
