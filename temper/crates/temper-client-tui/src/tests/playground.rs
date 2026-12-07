//! Tour screens (temper/docs/design/client/tui/box.md, 6).
use super::{
    fixtures as f,
    launchpad::{self, CHAT, OTHER_PROJECT, PROJECT},
};
use crate::{Tab, Told, Tui, look, view};
use skein_lib::{List, bytes::find};
use skein_ui::{Role, Tree};
use temper_client_domain::{Address, Domain, Event};
use temper_client_protocol_wire::v1 as w;
use temper_client_view_kit::{playground as story, roots};

const HOME: Address = Address::Home { project: PROJECT };
const CHAT_PAGE: Address = Address::Chat { task: CHAT };
const BANNER: &[u8] = b"This is the playground: whiteboard, on a scripted model and an in-memory forge. Try a tour: /tour pair, /tour milestone.";
const WIDGET: &[u8] = b"This is the playground: a scripted model and in-memory forge. Set temper up in your browser when you're ready to leave it.";
const OFFER_HEADING: &[u8] = b"Pair on a change, 2 of 3: A standing offer";
const OFFER_DIRECTION: &[u8] = b"Accept the offer in the browser.";
const FIRST: u32 = 1;
const LATER: u32 = 2;
const RESET: u32 = 3;

fn reached(step: u8, revision: u32) -> w::PlaygroundAnswer {
    story::answer(Some(w::TourReached { step, revision, focus: None, since: None }), false)
}

fn root(address: Address, playground: w::PlaygroundAnswer) -> Domain {
    launchpad::home_at(None, &[], false, Some(playground), address)
}

fn on(tab: Tab) -> Tui {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Tab { tab });
    tui
}

fn paragraph(tree: &Tree, words: &[u8]) -> bool {
    for node in tree.nodes() {
        if node.role == Role::Paragraph && f::text(tree, node).as_ref() == words {
            return true;
        }
    }
    false
}

#[test]
fn status_tab_advertises_tours_only_in_the_toured_playground() {
    let whiteboard = story::answer(None, false);
    let widget =
        w::PlaygroundAnswer { name: b"widget".as_slice().into(), tours: List::with_capacity(0), ..whiteboard.clone() };
    for (address, record, banner, quiet) in [
        (HOME, whiteboard.clone(), Some(BANNER), true),
        (HOME, widget, Some(WIDGET), true),
        (Address::Home { project: OTHER_PROJECT }, whiteboard, None, false),
    ] {
        let root = root(address, record);
        let view = launchpad::build(&root, &on(Tab::Status));
        let tree = view.tree();
        assert_eq!(paragraph(tree, BANNER), banner == Some(BANNER));
        assert_eq!(paragraph(tree, WIDGET), banner == Some(WIDGET));
        let (_, right) = f::bottom_halves(tree);
        let status = f::text(tree, right);
        assert_eq!(find(&status, b"playground").is_some(), quiet, "{status:?}");
        assert!(find(&status, b"/tour").is_none());
    }
}

#[test]
fn every_tab_shows_the_reached_offer_below_its_tabs() {
    let root = root(HOME, reached(2, LATER));
    for tab in [Tab::Chats, Tab::Needs, Tab::Team, Tab::Status, Tab::Config] {
        let view = launchpad::build(&root, &on(tab));
        let tree = view.tree();
        let heading = f::find(tree, Role::Paragraph, OFFER_HEADING);
        let mut tabs = false;
        for node in tree.nodes() {
            if node.id == heading.id {
                break;
            }
            if node.region == Some(look::TABS) {
                tabs = true;
            }
        }
        assert!(tabs, "tour before tabs: {tab:?}");
        f::find(tree, Role::Paragraph, story::OFFER_WORDS);
        f::find(tree, Role::Paragraph, OFFER_DIRECTION);
    }
}

#[test]
fn a_chat_points_to_the_destination_of_its_tour_step() {
    for (when, points_at, body, direction) in [
        (
            w::TourWhen::Request,
            None,
            b"A screenplay sentence.".as_slice(),
            b"Send the request and follow its chat in the terminal.".as_slice(),
        ),
        (
            w::TourWhen::Accepted,
            Some(w::TourPoint::ChatWork),
            b"A screenplay sentence.",
            b"Follow the chat in the terminal.",
        ),
        (
            w::TourWhen::Accepted,
            Some(w::TourPoint::Work),
            b"A screenplay sentence.",
            b"Follow the work and its goals in the browser.",
        ),
        (
            w::TourWhen::CiFailed,
            Some(w::TourPoint::FailedCheck),
            b"A screenplay sentence.",
            b"Look at the failed check in the browser.",
        ),
        (
            w::TourWhen::Question,
            Some(w::TourPoint::Need),
            b"Use /needs to answer this.",
            b"Answer the question in the terminal's Needs you tab.",
        ),
    ] {
        let mut read = reached(2, LATER);
        let step = read.tours.get_mut(0).unwrap().steps.get_mut(1).unwrap();
        step.when = when;
        step.points_at = points_at;
        step.words = body.into();
        let heading = if step.when == w::TourWhen::CiFailed {
            step.title = b"A red".as_slice().into();
            step.panel = Some(w::TourPanel {
                title: Some(b"A check fails".as_slice().into()),
                words: b"A pin drifts from its shape when zoomed.".as_slice().into(),
                waiting: None,
                quote: None,
                look: List::with_capacity(0),
                waiting_look: List::with_capacity(0),
            });
            b"Pair on a change, 2 of 3: A red".as_slice()
        } else {
            OFFER_HEADING
        };
        let root = root(CHAT_PAGE, read);
        let view = launchpad::build(&root, &on(Tab::Chats));
        let tree = view.tree();
        f::find(tree, Role::Paragraph, heading);
        f::find(tree, Role::Paragraph, direction);
        assert!(!paragraph(tree, b"Use /needs to answer this."));
    }
}

#[test]
fn a_playground_read_replaces_then_retires_the_note() {
    const ASK: &[u8] = b"Pair on a change, 1 of 3: Send the request";
    let (mut root, watch) = roots::forge_root_watch(HOME, List::with_capacity(0));
    roots::root_event(&mut root, Event::Launchpad);
    let tui = on(Tab::Chats);
    let mut view = f::view();
    for (revision, record, request, offer) in [
        (FIRST, reached(1, FIRST), true, false),
        (LATER, reached(2, LATER), false, true),
        (RESET, w::PlaygroundAnswer { state: w::PlaygroundState::Resetting, ..reached(2, LATER) }, false, false),
    ] {
        story::refresh(&mut root, &f::limits(), watch, revision, &record);
        f::build(&mut view, &tui, &root);
        assert_eq!(paragraph(view.tree(), ASK), request);
        assert_eq!(paragraph(view.tree(), OFFER_HEADING), offer);
    }
}

#[test]
fn a_reached_step_does_not_follow_to_another_project() {
    let root = root(Address::Home { project: OTHER_PROJECT }, reached(2, LATER));
    let view = launchpad::build(&root, &on(Tab::Chats));
    assert!(!paragraph(view.tree(), OFFER_HEADING));
}

#[test]
fn wrapping_the_tour_note_leaves_less_room_for_rows() {
    // Three one-line notes, a heading, four chats and the closed-chat hint.
    const ROWS: u16 = 9;
    const WIDE: u16 = 80;
    // Twenty-eight columns inside the band wrap each of the three paragraphs.
    const NARROW: u16 = 30;
    let chats = [
        launchpad::line(CHAT, b"Grid", 1, false),
        launchpad::line(CHAT + 1, b"Pins", 2, false),
        launchpad::line(CHAT + 2, b"Shapes", 3, false),
        launchpad::line(CHAT + 3, b"Boards", 4, false),
    ];
    let root = launchpad::home_at(None, &chats, false, Some(reached(2, LATER)), HOME);
    for (columns, shown) in [(WIDE, 4), (NARROW, 1)] {
        let mut tui = on(Tab::Chats);
        tui.step(Told::Size { columns });
        tui.step(Told::Body { rows: ROWS });
        let part = view::launchpad::read(&root, &tui, &f::words(), f::NOW, &mut view::launchpad::FirstShown::new());
        assert_eq!(part.window_rows(), shown, "{columns} columns");
    }
}
