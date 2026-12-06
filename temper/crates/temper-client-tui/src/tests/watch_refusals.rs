//! Watch refusals leave terminal conversations and the box in their places.
use super::fixtures::{self as f, conversation as chat};
use crate::{Told, Tui, View};
use jig_client::{TooLarge, Up, contract as c};
use skein_lib::{Queue, Token, bytes};
use skein_ui::{Node, Role};
use temper_client_domain::{Domain, Event};
use temper_client_view_kit as kit;

const COMMITTED: &[u8] = b"The credentials have been checked.";
const HELD: &[u8] = b"Looking at the old ";
const CONTINUED: &[u8] = b"key.";
const GOAL_PREFIX: &[u8] = b"Farewell line for"; // The quiet line cuts goal_chip's title.
const RUN: TooLarge = TooLarge { field: "StreamText.value", bound: 65_536 };
const DOCUMENT: TooLarge = TooLarge { field: "Owned.record", bound: 16 };
const DIGEST: [u8; 32] = [1; 32];
const NOTICE: &[u8] = b"This couldn't be shown: it's too large to read.";
const COLUMNS: u16 = 100; // Both lines fit without wrapping.

fn watched(root: &mut Domain, watch: Token, event: c::WatchEvent) {
    chat::chat_event(root, Event::Client { event: jig_client::Event::Up { up: Up::Watched { watch, event } } });
}

fn refused(root: &mut Domain, watch: Token, refused: TooLarge, digest: Option<[u8; 32]>) {
    watched(root, watch, c::WatchEvent::TooLarge { refused, digest });
}

fn draw(root: &Domain) -> View {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: COLUMNS });
    let mut view = super::chat::view();
    crate::build(&mut view, &tui, root, f::NOW, &mut Queue::uncapped());
    view
}

fn named(nodes: &[Node], role: Role, name: &[u8]) -> Option<usize> {
    kit::chat_helpers::named_position(nodes, role, Some(name))
}

fn notice(nodes: &[Node], detail: &[u8]) -> usize {
    let at = named(nodes, Role::Paragraph, NOTICE).expect("notice paragraph");
    let end = at.checked_add(usize::try_from(nodes[at].size).expect("paragraph size fits")).expect("notice end fits");
    assert_eq!(nodes[end].role, Role::Paragraph);
    assert_eq!(nodes[end].name.as_deref(), Some(detail));
    assert!(named(nodes, Role::Disclosure, b"Details").is_none());
    at
}

fn log(nodes: &[Node]) -> &[Node] {
    let at = kit::chat_helpers::named_position(nodes, Role::Log, None).expect("conversation log");
    let end = at.checked_add(usize::try_from(nodes[at].size).expect("log size fits")).expect("log end fits");
    &nodes[at..end]
}

fn contains(nodes: &[Node], text: &[u8]) -> bool {
    bytes::find(&kit::nodes_text(nodes), text).is_some()
}

fn committed() -> c::DecodedActivityLine {
    chat::turn(&[c::Block::Text(chat::text(COMMITTED))])
}

#[test]
fn refused_live_text_keeps_chats_transcript_and_reply_box() {
    let (mut root, watches) = chat::root_watching(
        &chat::Input { rows: Box::new([committed()]), working: true, writing: Some(HELD), ..chat::Input::empty() },
        &chat::chat_limits(),
    );
    let watch = watches.run.expect("run watch");
    refused(&mut root, watch, RUN, None);

    let view = draw(&root);
    let nodes = view.tree().nodes();
    let log = log(nodes);
    let at = notice(log, b"Conversation: StreamText.value passes its bound of 65536.");
    assert!(contains(&log[..at], COMMITTED));
    assert!(contains(&log[..at], HELD));
    assert!(named(nodes, Role::TextArea, b"Message").is_some());
    assert!(contains(nodes, b"Live"));

    // The fixture holds provisional turn 2 after committed turn 1.
    let from = u32::try_from(HELD.len()).unwrap();
    let through = from.checked_add(u32::try_from(CONTINUED.len()).unwrap()).expect("text offset fits");
    watched(
        &mut root,
        watch,
        c::WatchEvent::Delivered(c::Delivery::Run(Box::new(c::RunText {
            attempt: chat::ATTEMPT,
            began: Some(f::NOW),
            turn: c::ProvisionalTurnName { attempt: chat::ATTEMPT, number: 2, retry: 0 },
            from,
            through,
            text: chat::text(CONTINUED),
            cut: false,
            call: None,
            writing: None,
        }))),
    );
    let healed = draw(&root);
    assert!(!contains(healed.tree().nodes(), NOTICE));
    assert!(contains(healed.tree().nodes(), b"Looking at the old key."));
}

#[test]
fn chat_refusals_leave_the_reply_box_and_draft() {
    let (mut root, watches) = chat::root_watching(
        &chat::Input {
            draft: true,
            asking: true,
            goal: Some(true),
            body: Some(b"# Draft stays"),
            ..chat::Input::empty()
        },
        &chat::chat_limits(),
    );
    chat::chat_event(
        &mut root,
        Event::Act {
            action: temper_client_domain::Action::Pages(temper_client_domain::pages::Act::Mode {
                mode: temper_client_domain::pages::chat::document::Mode::Split,
            }),
        },
    );
    refused(&mut root, watches.task.expect("task watch"), DOCUMENT, Some(DIGEST));
    refused(&mut root, watches.goal.expect("goal chips watch"), DOCUMENT, Some(DIGEST));

    let view = draw(&root);
    let nodes = view.tree().nodes();
    let task = notice(nodes, b"T2: Owned.record passes its bound of 16.");
    let composer = named(nodes, Role::TextArea, b"Message").expect("reply box");
    assert!(task < composer);
    let mut fallback = false;
    for node in nodes {
        if node.styles.as_slice() == [crate::look::NAME, crate::look::RULE_TITLE] {
            fallback |= f::text(view.tree(), node).as_ref() == b"T2";
        }
    }
    assert!(fallback, "the unreadable task's rule uses just its number");
    notice(&nodes[composer..], b"Goal: Owned.record passes its bound of 16.");
    assert!(!contains(nodes, chat::REQUEST));
    assert!(!contains(nodes, GOAL_PREFIX));
    assert!(contains(nodes, b"Draft stays"));
}

#[test]
fn a_talk_task_refusal_stays_in_the_head() {
    const PARTY: u64 = 73; // The fixture's signed-in person.
    let mut task = chat::task();
    task.talk = Some(c::Talk { party: PARTY, opened: f::NOW, last: f::NOW });
    let (mut root, watches) = chat::root_watching(
        &chat::Input { talk: true, task: Some(Box::new(task)), rows: Box::new([committed()]), ..chat::Input::empty() },
        &chat::chat_limits(),
    );
    refused(&mut root, watches.task.expect("role task watch"), DOCUMENT, Some(DIGEST));

    let view = draw(&root);
    let nodes = view.tree().nodes();
    let log = log(nodes);
    let at = notice(log, b"Talk: Owned.record passes its bound of 16.");
    assert!(contains(&log[at..], COMMITTED));
    assert!(named(nodes, Role::TextArea, b"Message").is_some());
}

#[test]
fn a_roots_refusal_stands_under_your_work_in_flight() {
    use super::launchpad::{WORK_HEADING, build, on, work_roots_watch};
    let (mut root, watch) = work_roots_watch();
    f::client(
        &mut root,
        jig_client::Event::Up {
            up: Up::Watched { watch, event: c::WatchEvent::TooLarge { refused: DOCUMENT, digest: Some(DIGEST) } },
        },
    );

    let view = build(&root, &on(crate::Tab::Status));
    let tree = view.tree();
    let heading = f::find(tree, Role::Paragraph, WORK_HEADING);
    assert_eq!(heading.styles.as_slice(), [crate::look::HEAD]);
    let at = f::index(tree, heading.id) + usize::try_from(heading.size).unwrap();
    let message = tree.nodes().get(at).expect("notice follows the heading");
    assert_eq!(message.role, Role::Paragraph);
    assert_eq!(f::text(tree, message).as_ref(), NOTICE);
    let detail = tree.nodes().get(at + usize::try_from(message.size).unwrap()).expect("refusal detail");
    assert_eq!(f::text(tree, detail).as_ref(), b"Your work in flight: Owned.record passes its bound of 16.");
}
