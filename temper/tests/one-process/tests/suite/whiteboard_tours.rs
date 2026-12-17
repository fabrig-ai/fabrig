//! Whiteboard's web tours leave the terminal on the ordinary project (temper/docs/design/playground.md, 9).
use skein_fake_person::{Find, Target};
use skein_lib::Duration;
use skein_ui::{Act, NodeId, Role};
use temper_client_walk_world::{Native, facts, web::Page};
use temper_playground::programs::Process;

const WITHIN: Duration = Duration::from_secs(120);
const LAUNCHPAD_BOX: &str = "❯ What do you want to do in whiteboard?";
const PAIR: &str = "Snap shapes to a grid while dragging";
const MILESTONE: &str = "Add comments to boards";
const PAIR_TITLE: &str = "Pair on a change";
const OFFER: &[u8] = b"Snap dragged shapes to the grid";
const ARRIVAL: &[u8] = b"This is the playground";
const START_PAIR: &[u8] = b"Start Pair on a change";
const START_MILESTONE: &[u8] = b"Start Run a milestone";

fn actionable(page: &mut Page, target: &Find) -> NodeId {
    page.wait(target, Some(&Act::Press), WITHIN).unwrap_or_else(|why| panic!("{target:?}: {why:?}"))
}

fn press(page: &mut Page, name: &[u8]) {
    let node = actionable(page, &Find::exactly_named(Role::Button, name));
    page.act(node, Act::Press).expect("press the visible control");
}

fn see_tui(page: &mut Page, words: &str) {
    page.tui_wait(words.as_bytes(), WITHIN).unwrap_or_else(|why| panic!("terminal waiting for {words:?}: {why:?}"));
}

fn frame(page: &mut Page) -> String {
    String::from_utf8(page.tui().expect("original terminal").frame().text().into_vec()).expect("UTF-8 frame")
}

fn in_conversation(words: &[u8]) -> Find {
    // The timeline quotes the request even before Send creates a chat.
    Find::text(words).within(Box::new([Target::ExactRole { role: Role::Log, name: b"Conversation".as_slice().into() }]))
}

fn accept_pair(page: &mut Page) {
    let accept = Find::exactly_named(Role::Button, b"Accept the offer")
        .within(Box::new([Target::ExactRole { role: Role::Region, name: PAIR_TITLE.as_bytes().into() }]));
    page.wait(&in_conversation(PAIR.as_bytes()), None, WITHIN).expect("the request in the browser chat");
    let region = || Box::new([Target::ExactRole { role: Role::Region, name: b"Offers".as_slice().into() }]);
    page.wait(&Find::text(OFFER).within(region()), None, WITHIN).expect("named change in the Offers region");
    let accept = actionable(page, &accept);
    page.act(accept, Act::Press).expect("accept the pair chat's offer in the browser");
}

fn send_milestone(page: &mut Page) {
    let next = Find::exactly_named(Role::Button, START_MILESTONE)
        .within(Box::new([Target::ExactRole { role: Role::List, name: b"Next".as_slice().into() }]));
    let start = actionable(page, &next);
    page.act(start, Act::Press).expect("select the next tour on the browser timeline");
    press(page, b"Send it in a new chat");
}

/// The terminal's process and how many native streams it has opened.
fn terminal_connection(page: &Page) -> (usize, u64) {
    page.world()
        .processes()
        .iter()
        .enumerate()
        .find_map(|(at, process)| match process {
            Process::Other(Native::Terminal(connection)) => Some((at, connection.opened_streams())),
            _ => None,
        })
        .expect("terminal connection")
}

#[test]
fn whiteboard_tours_leave_the_terminal_on_the_project_and_start_over() {
    let mut page = Page::start(facts::whiteboard(), b"whiteboard").expect("hosted Whiteboard");
    page.tui_start().expect("native terminal starts");
    see_tui(&mut page, "then press Approve.");
    page.tui_approve(WITHIN).expect("approve the terminal in the browser");
    press(&mut page, b"Try the playground");
    page.wait(&Find::exactly_named(Role::Dialog, ARRIVAL), None, WITHIN).expect("Whiteboard arrival guide");
    see_tui(&mut page, LAUNCHPAD_BOX);
    let terminal = terminal_connection(&page);

    press(&mut page, START_PAIR);
    page.wait_for_playground_ways(WITHIN).expect("the service has read the laid project's ways");
    press(&mut page, b"Send it in a new chat");
    accept_pair(&mut page);
    actionable(&mut page, &Find::exactly_named(Role::Link, b"Open the change"));

    send_milestone(&mut page);
    page.wait(&in_conversation(MILESTONE.as_bytes()), None, WITHIN).expect("the milestone chat");
    assert!(frame(&mut page).contains(LAUNCHPAD_BOX), "the terminal stays on its launchpad");
    assert_eq!(terminal_connection(&page), terminal, "the original native stream stayed open during the tours");
    page.tui_stop();
}
