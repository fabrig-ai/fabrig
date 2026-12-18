//! A person reads a bounded conversation through the engine and store (client/pages/chat/conversation.md, 2).
use std::ops::Range;

use jig_client_kit::harness::{ClientId, Until, World};
use skein_fake_person::{Face, Find, Found, Step, Target, TreeFace};
use skein_ui::{LogEdge, Role};
use skein_world::domain::Verdict;
use temper_client_world::{app::Temper, fixtures, front::Joint};

type ChatWorld = World<Temper, Joint>;
const TURNS: usize = 10;

fn words(number: usize) -> Vec<u8> {
    format!("Reading turn {number:02}: {} end {number:02}.", "whole words ".repeat(20)).into_bytes()
}
fn see(text: &[u8]) -> Step<temper_client_domain::Address> {
    Step::See { find: Find::text(text), within: fixtures::WITHIN }
}
fn gone(text: &[u8]) -> Step<temper_client_domain::Address> {
    Step::Gone { find: Find::text(text), within: fixtures::WITHIN }
}
fn near(edge: LogEdge) -> Step<temper_client_domain::Address> {
    Step::Near { find: Find::named(Role::Log, b"Conversation"), edge }
}
fn person(world: &mut ChatWorld, client: ClientId, steps: Vec<Step<temper_client_domain::Address>>) {
    world.person(client, steps);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}
fn run(world: &mut ChatWorld, client: ClientId, steps: Vec<Step<temper_client_domain::Address>>) {
    person(world, client, steps);
    assert_eq!(TreeFace::new(world.tree(client)).find(&Find::exactly_named(Role::Button, b"Older")), Found::Absent);
    assert_eq!(TreeFace::new(world.tree(client)).find(&Find::text(b"omitted")), Found::Absent);
    assert_eq!(
        TreeFace::new(world.tree(client)).find(
            &Find::text(b"left")
                .within(Box::new([Target::Role { role: Role::Log, name: b"Conversation".as_slice().into() },]))
        ),
        Found::Absent
    );
    for node in world.tree(client).nodes() {
        let text: Vec<u8> = node.text.as_slice().iter().flat_map(|run| run.text.iter().copied()).collect();
        if text.starts_with(b"Reading turn ") {
            assert!((0..TURNS).any(|number| text == words(number)), "a turn is whole: {text:?}");
        }
    }
    for number in held(world, client) {
        assert_eq!(
            TreeFace::new(world.tree(client)).find(&Find::text(&words(number)).nth(1)),
            Found::Absent,
            "a turn appears once"
        );
    }
}
fn long_chat() -> (ChatWorld, ClientId, u64) {
    let mut world = fixtures::reading_world(fixtures::SEED);
    let task = fixtures::chat(world.front(), b"Read the conversation");
    for number in 0..TURNS {
        fixtures::reading_turn(world.front(), task, &words(number));
    }
    let client = fixtures::reading_client(&mut world, task);
    run(&mut world, client, vec![see(&words(TURNS - 1))]);
    (world, client, task)
}
fn held(world: &ChatWorld, client: ClientId) -> Vec<usize> {
    (0..TURNS)
        .filter(|number| matches!(TreeFace::new(world.tree(client)).find(&Find::text(&words(*number))), Found::Node(_)))
        .collect()
}
fn start() -> Find {
    Find::text(b"Read the conversation")
        .within(Box::new([Target::Role { role: Role::Log, name: b"Conversation".as_slice().into() }]))
}
fn back(world: &mut ChatWorld, client: ClientId) {
    for _ in 0..TURNS {
        if matches!(TreeFace::new(world.tree(client)).find(&start()), Found::Node(_)) {
            return;
        }
        run(world, client, vec![near(LogEdge::Head)]);
    }
    panic!("the first turn is reachable");
}

#[test]
fn up_down_and_the_page_up_line_read_the_conversation() {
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
    for (command, holds, lacks) in
        [(b"up".as_slice(), &first, &last), (b"down".as_slice(), &last, &first), (b"\x1b[5~".as_slice(), &first, &last)]
    {
        for _ in 0..3 {
            page = super::terminal::line(&mut world, client, command);
        }
        assert!(page.contains(holds), "{page}");
        assert!(!page.contains(lacks), "{page}");
        assert!(page.contains("(up, down: more lines)"), "{page}");
    }
}

#[test]
fn reading_back_then_forward_recovers_whole_lines_and_follows_new_turns() {
    let (mut world, client, task) = long_chat();
    let mut visited = held(&world, client);
    back(&mut world, client);
    run(
        &mut world,
        client,
        vec![Step::See { find: start(), within: fixtures::WITHIN }, see(&words(0)), gone(&words(TURNS - 1))],
    );
    for _ in 0..TURNS {
        if held(&world, client).contains(&(TURNS - 1)) {
            break;
        }
        visited.extend(held(&world, client));
        run(&mut world, client, vec![near(LogEdge::Foot)]);
    }
    run(&mut world, client, vec![see(&words(TURNS - 1)), gone(&words(0))]);
    visited.extend(held(&world, client));
    visited.sort_unstable();
    visited.dedup();
    assert_eq!(visited, (0..TURNS).collect::<Vec<_>>(), "every turn is recovered");
    fixtures::reading_turn(world.front(), task, b"A new turn at the end");
    run(&mut world, client, vec![see(b"A new turn at the end")]);
}

// In the 4,096-byte window, three recent pairs reach the opening weight
// and a fourth still fits. The four older, longer pairs take the history past two windows.
const ORDERED_PAIRS: u8 = 8;
const RECENT_PAIRS: u8 = 4;
const RECENT_REPLY_BYTES: usize = 710;
const OLDER_REPLY_BYTES: usize = 955;

#[test]
fn a_long_chat_keeps_its_order_through_each_window_both_ways() {
    // The opening and each subsequent message take one key; leave room for Seen.
    let mut world = fixtures::roomy_reading_world(fixtures::SEED, u32::from(ORDERED_PAIRS) + 1);
    let mut order = Vec::new();
    let mut task = None;
    for number in 1..=ORDERED_PAIRS {
        let message = format!("Reading message {number:02}: please go on.").into_bytes();
        let mut reply = format!("Reading reply {number:02}: ").into_bytes();
        let end = format!(" end {number:02}.");
        let bytes = if number > ORDERED_PAIRS - RECENT_PAIRS { RECENT_REPLY_BYTES } else { OLDER_REPLY_BYTES };
        reply.resize(bytes - end.len(), b'x');
        reply.extend_from_slice(end.as_bytes());
        let task = match task {
            Some(task) => {
                fixtures::long_message(world.front(), task, number, &message);
                task
            }
            None => *task.insert(fixtures::chat(world.front(), &message)),
        };
        fixtures::reading_reply(world.front(), task, &reply);
        order.extend([message, reply]);
    }
    let client = fixtures::roomy_reading_client(&mut world, task.expect("ordered chat"));
    person(&mut world, client, vec![see(order.last().expect("last reply"))]);
    let opening = ordered_window(&world, client, &order);
    assert_eq!(opening.end, order.len(), "opening at the end");

    person(&mut world, client, vec![near(LogEdge::Head)]);
    let earlier = ordered_window(&world, client, &order);
    assert!(
        earlier.start < opening.start && earlier.start.is_multiple_of(2),
        "earlier read starts at a message: {earlier:?}"
    );
    assert_eq!(earlier.end, order.len(), "first earlier read still holds the end");

    let first = walk_windows(&mut world, client, &order, LogEdge::Head, earlier);
    assert_eq!(first.start, 0, "the first message and reply return");
    assert!(first.len() >= 2 && first.end < order.len(), "reading back lets the newest reply go: {first:?}");
    let last = walk_windows(&mut world, client, &order, LogEdge::Foot, first);
    assert_eq!(last.end, order.len(), "the newest reply returns");
    assert!(last.start > 0, "reading forward lets the first message go: {last:?}");
}

fn walk_windows(
    world: &mut ChatWorld,
    client: ClientId,
    order: &[Vec<u8>],
    edge: LogEdge,
    mut previous: Range<usize>,
) -> Range<usize> {
    const MIN_SEAMS: usize = 2;
    for seams in 0..order.len() {
        if match edge {
            LogEdge::Head => previous.start == 0,
            LogEdge::Foot => previous.end == order.len(),
        } {
            assert!(seams >= MIN_SEAMS, "at least two seams toward {edge:?}");
            return previous;
        }
        person(world, client, vec![near(edge)]);
        let next = ordered_window(world, client, order);
        // Each slice is already whole and ordered. Its new portion must extend
        // the previous slice on the requested side, without a gap at that edge.
        assert!(
            match edge {
                LogEdge::Head => next.start < previous.start && (previous.start..=previous.end).contains(&next.end),
                LogEdge::Foot => next.end > previous.end && (previous.start..=previous.end).contains(&next.start),
            },
            "seam toward {edge:?}: {previous:?} -> {next:?}"
        );
        previous = next;
    }
    panic!("reaches the {edge:?} of the conversation");
}

fn ordered_window(world: &ChatWorld, client: ClientId, order: &[Vec<u8>]) -> Range<usize> {
    let log = conversation(world, client);
    let drawn: Vec<Vec<u8>> = log
        .iter()
        .enumerate()
        .filter(|(_, node)| node.styles.as_slice().contains(&temper_client_view::look::SAYS))
        .map(|(at, node)| {
            let count = usize::try_from(node.size).expect("words subtree size");
            log[at..at + count]
                .iter()
                .flat_map(|child| child.text.as_slice())
                .flat_map(|run| run.text.iter().copied())
                .collect()
        })
        .collect();
    let first = drawn.first().expect("nonempty window");
    let start = order.iter().position(|line| line == first).expect("window starts with a whole conversation line");
    let end = start + drawn.len();
    assert_eq!(order.get(start..end), Some(drawn.as_slice()), "whole lines in conversation order at {start}..{end}");
    start..end
}

fn conversation(world: &ChatWorld, client: ClientId) -> &[skein_ui::Node] {
    let nodes = world.tree(client).nodes();
    let at = nodes.iter().position(|node| node.role == Role::Log).expect("conversation log");
    let count = usize::try_from(nodes[at].size).expect("log subtree size");
    &nodes[at..at + count]
}

const LONG_MESSAGES: usize = 66;
fn long_words(number: usize, length: usize) -> Vec<u8> {
    let mut words = format!("Long message {number:02}: ").into_bytes();
    words.resize(length - 7, b'x');
    words.extend_from_slice(format!(" end{number:02}.").as_bytes());
    assert_eq!(words.len(), length);
    words
}

fn read_long_messages(agent: bool) {
    use temper_client_domain::Address;
    let mut world = fixtures::long_messages_world(fixtures::SEED);
    let cases = [(1, 538), (2, 1149)].map(|(number, length)| {
        let task = fixtures::long_messages_task(world.front(), agent, number);
        let messages: Vec<_> = (0..LONG_MESSAGES).map(|number| long_words(number, length)).collect();
        let words: Vec<_> = messages.iter().map(Vec::as_slice).collect();
        fixtures::long_messages(world.front(), task, 1, &words);
        (length, task, messages)
    });
    let mut client = None;
    for (length, task, messages) in cases {
        let indices: std::collections::BTreeMap<_, _> =
            messages.iter().enumerate().map(|(number, words)| (words.as_slice(), number)).collect();
        let address = if agent { Address::Task { task } } else { Address::Chat { task } };
        let client = if let Some(client) = client {
            world.go(client, address);
            client
        } else {
            let first = fixtures::long_messages_client(&mut world, address);
            client = Some(first);
            first
        };
        world.person(client, vec![see(messages.last().expect("last message"))]);
        let outcome = world.run(Until::Done);
        assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
        if agent {
            assert!(
                world
                    .tree(client)
                    .nodes()
                    .iter()
                    .any(|node| node.styles.as_slice().contains(&temper_client_view::look::AGENT_PAGE))
            );
        }
        let mut visited = vec![false; LONG_MESSAGES];
        for _ in 0..LONG_MESSAGES {
            let mut face = TreeFace::new(world.tree(client));
            assert_eq!(face.find(&Find::text(b"Couldn't load earlier messages")), Found::Absent);
            for node in world.tree(client).nodes() {
                let mut text = Vec::new();
                for run in node.text.as_slice() {
                    text.extend_from_slice(&run.text);
                }
                if text.starts_with(b"Long message ") {
                    let number = indices.get(text.as_slice()).expect("a message draws whole");
                    visited[*number] = true;
                }
            }
            if visited.iter().all(|seen| *seen) {
                break;
            }
            // Near the head decodes to Older on both pages.
            world.person(client, vec![near(LogEdge::Head)]);
            let outcome = world.run(Until::Done);
            assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
        }
        assert!(visited.iter().all(|seen| *seen), "every {length}-byte message is read to the start: {visited:?}");
    }
}

#[test]
fn sixty_six_long_messages_read_to_their_start() {
    read_long_messages(false);
}

#[test]
fn an_agents_page_reads_long_lines_through_older() {
    read_long_messages(true);
}
