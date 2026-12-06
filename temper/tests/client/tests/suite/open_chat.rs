//! Open chats through the person and the real engine, client/pages/README.md and client/root.md, 1.6.
use jig_client_kit::harness::{ClientId, Until, World};
use jig_domain_tasks as tasks;
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_domain::Address;
use temper_client_world::{app::Temper, fixtures, front::Joint};
use temper_engine_domain as engine;

type Pages = World<Temper, Joint>;
const QUESTION: &[u8] = b"A chat that stays open";
const SECOND_MESSAGE: &[u8] = b"And then?";
const TWO_ANSWERS: u32 = 2;
const NO_ANSWERS: u32 = 0;
const NO_ATTEMPT: u64 = 0;
const REFUSAL: &[u8] =
    b"Next run refused \xc2\xb7 A worker was refused at 00:00. Unconfigured or occupied worker position 7.";

fn see(find: Find) -> Step<Address> {
    Step::See { find, within: fixtures::WITHIN }
}

fn open_change(world: &mut Pages) -> (ClientId, Vec<Step<Address>>) {
    world.front().answer_runs = true;
    world.front().reply_runs = true;
    let person = world.client(fixtures::PARTY, fixtures::chats_page());
    let steps = fixtures::start_change()
        .into_iter()
        .chain([
            see(Find::named(Role::TextArea, b"What do you want done?")),
            Step::Type { find: Find::named(Role::TextArea, b"What do you want done?"), words: QUESTION.into() },
            Step::Send { find: Find::named(Role::TextArea, b"What do you want done?") },
        ])
        .collect();
    (person, steps)
}

#[test]
fn an_open_chat_stays_live_takes_a_second_message_and_is_closed() {
    let mut world = fixtures::copy_chat_world(fixtures::SEED);
    let (person, mut steps) = open_change(&mut world);
    steps.extend([
        see(Find::text(b"Answered, run 1")),
        see(Find::text(b"waiting on your words")),
        see(Find::named(Role::TextArea, b"Message")),
        see(Find::named(Role::Button, b"Send")),
        Step::Type { find: Find::named(Role::TextArea, b"Message"), words: SECOND_MESSAGE.into() },
        Step::Press { find: Find::named(Role::Button, b"Send") },
        see(Find::text(b"Answered, run 2")),
        see(Find::text(b"waiting on your words")),
        Step::Press { find: Find::named(Role::Button, b"Close") },
        see(Find::named(Role::Dialog, b"Close this chat?")),
        see(Find::text("You can still read it, but it can’t be reopened.".as_bytes())),
        Step::Press { find: Find::named(Role::Button, b"Close chat") },
        // The world's epoch clock stays within its first minute throughout this story.
        see(Find::text(b"Closed at 00:00")),
        Step::Gone { find: Find::named(Role::TextArea, b"Message"), within: fixtures::WITHIN },
        Step::Go { address: fixtures::chats_page() },
        see(Find::named(Role::Heading { level: 1 }, b"Talk to an agent")),
        see(Find::text(QUESTION)),
        see(Find::text(b"Closed").within(Box::new([skein_fake_person::Target::ExactRole {
            role: Role::List,
            name: b"Your chats".as_slice().into(),
        }]))),
    ]);
    world.person(person, steps);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    let front = world.front();
    let chat = front
        .engine
        .store
        .rows
        .values()
        .find_map(|row| {
            if let engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(chat))) = row {
                Some(chat)
            } else {
                None
            }
        })
        .expect("the engine holds the ended chat");
    assert!(front.engine.task(chat.number).is_none(), "the closed chat left live work");
    assert!(
        matches!(&chat.phase,
            tasks::Phase::Ended(tasks::Ending::Cancelled { by: tasks::Party::Person(fixtures::PARTY), reason, .. })
                if reason.as_ref() == b"Chat closed"
        ),
        "the requester closed the chat: {:?}",
        chat.phase
    );
    // A conversation with no live turn is cancelled at once (jig/docs/design/domain/tasks/changes.md, 5).
    assert_eq!(front.runs_answered, TWO_ANSWERS);
    assert_eq!(front.assignments.len(), 2, "closing a parked chat starts no turn");
    for assignment in &front.assignments {
        assert_eq!(assignment.task, chat.number);
        assert!(
            !assignment.messages.iter().any(|word| matches!(word.kind, tasks::MessageKind::FinishRequested { .. })),
            "no finish request is delivered for a parked chat"
        );
    }
}

#[test]
fn a_chat_with_a_refused_hello_says_why_and_starts_nothing() {
    let mut world = fixtures::copy_chat_refused_hello_world(fixtures::SEED);
    let (person, mut steps) = open_change(&mut world);
    steps.extend([
        see(Find::text(b"Cannot start yet")),
        see(Find::text(REFUSAL)),
        see(Find::named(Role::TextArea, b"Message")),
        see(Find::named(Role::Button, b"Send")),
    ]);
    world.person(person, steps);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
    let front = world.front();
    assert_eq!(front.runs_answered, NO_ANSWERS);
    let chat = front
        .engine
        .store
        .rows
        .values()
        .find_map(|row| {
            if let engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(chat))) = row {
                Some(chat)
            } else {
                None
            }
        })
        .expect("the refused chat stays live");
    assert_eq!(chat.attempt, NO_ATTEMPT, "no run was assigned");
    assert_eq!(chat.tries(), tasks::Tries::NONE);
}
