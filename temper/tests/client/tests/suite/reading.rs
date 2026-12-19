//! A person reads a bounded conversation through the engine and store.
use jig_client_kit::harness::{ClientId, Until, World};
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_world::{app::Temper, fixtures, front::Joint};

type ChatWorld = World<Temper, Joint>;

fn see(text: &[u8]) -> Step<temper_client_domain::Address> {
    Step::See { find: Find::text(text), within: fixtures::WITHIN }
}
fn person(world: &mut ChatWorld, client: ClientId, steps: Vec<Step<temper_client_domain::Address>>) {
    world.person(client, steps);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}

// Reading back through the windows (up, down, Page Up) is the client's alone:
// `temper-client-view`'s `tests::reading`. What stays here is each reply reaching the page through the engine.

#[test]
fn each_reply_to_a_person_reaches_the_terminal_page_through_the_engine() {
    const FIRST: &str = "First terminal answer. This whole answer leaves the window as later replies arrive. This whole answer leaves the window as later replies arrive. This whole answer leaves the window as later replies arrive.";
    const MIDDLE: &str = "Middle terminal answer. This whole answer leaves the window as later replies arrive. This whole answer leaves the window as later replies arrive. This whole answer leaves the window as later replies arrive.";
    const LAST: &str = "Last terminal answer. This whole answer leaves the window as earlier replies arrive. This whole answer leaves the window as earlier replies arrive. This whole answer leaves the window as earlier replies arrive.";
    // These committed turns carry only the reply, not the LLM's input messages.
    // Longer replies cross the same 2,048-byte window with three turns.
    let [first, middle, last] = [FIRST, MIDDLE, LAST].map(|text| text.repeat(4));
    let mut world = fixtures::terminal::reading_world(fixtures::SEED);
    let task = fixtures::chat(world.front(), b"Read our earlier words");
    fixtures::reading_turn(world.front(), task, first.as_bytes());
    let client = fixtures::terminal::reading_client(&mut world, task);
    person(&mut world, client, vec![see(first.as_bytes())]);
    let limits = fixtures::terminal::reading_limits();
    let mut page = super::terminal::printed(&world, client, &limits);
    assert!(page.contains(&first), "{page}");
    assert!(!page.contains("▍"), "{page}");
    for (message, answer) in [
        (b"Please continue the conversation with a second answer".as_slice(), &middle),
        (b"Please continue the conversation with a third answer".as_slice(), &last),
    ] {
        let composer = Find::named(Role::TextArea, b"Message");
        person(
            &mut world,
            client,
            vec![Step::Type { find: composer.clone(), words: message.into() }, Step::Send { find: composer }],
        );
        fixtures::reading_turn(world.front(), task, answer.as_bytes());
        person(&mut world, client, vec![see(answer.as_bytes())]);
        page = super::terminal::printed(&world, client, &limits);
        assert!(page.contains(answer), "{page}");
        assert!(!page.contains("▍"), "{page}");
    }
}
