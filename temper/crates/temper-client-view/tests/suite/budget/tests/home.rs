//! Home's cold-open budget (temper/docs/design/client/pages/home.md, 1.1).
use super::*;
use jig_client::{Event as ClientEvent, Message, Request as WireRequest, Streamed};
use skein_ui::{Role, Tree};
use temper_client_protocol_wire::{self as wire, v1 as f};
use temper_client_view::look;
use temper_client_view_kit::engine::owned;

pub(super) fn address() -> Address {
    Address::Home { project: PROJECT }
}

pub(super) fn project(bounded: bool) -> Project {
    let mut project = Project::new(bounded);
    let window = fixture::limits().client.domain.rows;
    let rows = if bounded { window } else { 4 };
    project.needs = (1..=u64::from(rows)).map(|n| (n, 100)).collect();
    project.extra_needs = if bounded { 3 } else { 0 };
    project.decisions = if bounded { 7 } else { 2 };
    if !bounded {
        // Two goals, one milestone and one chat with a change: the four-piece state.
        project.milestones.pop().expect("two milestones in the small project");
        project.ended_milestones.clear();
    }
    project.status.brief.as_mut().expect("Home fixture has a brief").purposes =
        List::from_boxed(Box::new([f::StatusPurpose {
            name: b"Finish the shop".as_slice().into(),
            pieces: List::from_boxed(Box::new([project.goals[0].chip.task])),
        }]));
    project
}

pub(super) fn assert_progress_piece(tree: &Tree, title: &[u8]) {
    let nodes = tree.nodes();
    let (start, region) = nodes
        .iter()
        .enumerate()
        .find(|(_, node)| node.role == Role::Region && node.styles.as_slice().contains(&look::HOME_PROGRESS))
        .expect("Progress region");
    let end = start
        .checked_add(usize::try_from(region.size).expect("Progress subtree fits"))
        .expect("Progress subtree ends inside the tree");
    assert!(
        (start..end).any(|index| nodes[index].styles.as_slice().contains(&look::FLIGHT_LINK)
            && kit::node_text(tree, index).as_ref() == title),
        "Progress shows {title:?} as a piece or a purpose's piece"
    );
}

fn delivery(event: &ClientEvent) -> Option<w::Delivery> {
    let ClientEvent::Streamed { message: Streamed::Record(bytes) } = event else { return None };
    let w::StreamEvent::Delivery(delivery) = w::StreamEvent::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap()
    else {
        return None;
    };
    Some(delivery)
}

fn looked(sent: &[WireRequest]) -> (Vec<ClientEvent>, Vec<[u8; 16]>) {
    let mut answers = Vec::new();
    let mut kept = Vec::new();
    for request in sent {
        let WireRequest::Exchange { exchange, message: Message::Request(bytes), .. } = request else { continue };
        let request = w::Keyed::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap();
        match request.owner {
            w::Owner::Jig => kept.push(request.key),
            w::Owner::Family(family) => {
                assert_eq!(family.number, wire::FORGE);
                let envelope = w::FamilyRequest::decode(&w::CEILINGS, &mut Reader::new(&request.request)).unwrap();
                let asking = wire::decode_requesting(&envelope.record, &f::CEILINGS).unwrap();
                assert_eq!(asking.request, f::Request::Looked(f::Looked { project: PROJECT, act: f::LookAct::Look }));
                let answer = owned(wire::answer(&f::Answer { outcome: f::Outcome::Looked }), Some(wire::FORGE));
                let message = w::KeyedAnswer::FinalAnswer(answer).encode(&w::CEILINGS).unwrap();
                answers.push(ClientEvent::Reply { exchange: *exchange, message });
            }
        }
    }
    (answers, kept)
}

fn with_status_held(project: &Project, kept: List<jig_client::Record>) -> (Page, Vec<ClientEvent>, u32) {
    let mut page = Page::open(address(), kept, project.me());
    let sent = page.take();
    assert_eq!(page_requests(&sent), 1);
    let [WireRequest::OpenStream { .. }] = sent.as_slice() else { panic!("only the stream before hello: {sent:?}") };
    page.wave(&sent, project);
    let sent = page.take();
    let count = page_requests(&sent);
    assert_eq!(count, 1, "one batch after the hello: {sent:?}");
    let events = page.engine.wave(&sent, |subject, watch| project.answer(subject, watch));
    let status = owned(wire::project_status(&project.status), Some(wire::FORGE));
    let (held, rest): (Vec<_>, _) =
        events.into_iter().partition(|event| delivery(event).is_some_and(|delivery| delivery.document == status));
    assert_eq!(held.len(), 1, "the first batch holds status");
    page.receive(rest);
    (page, held, count)
}

pub(super) fn cold(project: &Project, kept: List<jig_client::Record>, look_first: bool) -> (Budget, Page) {
    let reload = !kept.is_empty();
    let (mut page, held, count) = with_status_held(project, kept);
    let sent = page.take();
    let (look, late_kept) = looked(&sent);
    assert!(late_kept.is_empty(), "kept requests go beside the initial page batch");
    let resent = page.engine.keyed.iter().map(|request| request.key).collect::<Vec<_>>();
    assert_eq!(resent, if reload { vec![[11; 16], [12; 16]] } else { vec![] });
    assert_eq!(page.engine.replaces, [if reload { Some([7; 16]) } else { None }]);
    assert_eq!(
        look.len(),
        usize::from(!project.beginning),
        "one look when To begin is gone; facts: {:?}; outgoing: {sent:?}",
        domain::pages::home::facts(&page.root, PROJECT, NOW)
    );
    let after_status = if look_first {
        page.receive(look);
        Vec::new()
    } else {
        look
    };
    page.draw();
    assert!(!has(&kit::main_text(page.view.tree()), "Landing: "), "foot awaits status");
    if !project.beginning && project.goals.len() == 2 && project.milestones.len() == 1 {
        assert_progress_piece(page.view.tree(), b"Live goal 0");
    }
    page.receive(held);
    page.draw();
    if !project.beginning {
        intro(&kit::main_text(page.view.tree()), project);
    }
    if !after_status.is_empty() {
        page.receive(after_status);
        page.draw();
        intro(&kit::main_text(page.view.tree()), project);
    }
    assert!(page.take().is_empty(), "neither status nor its look answer starts a read");
    let mut followups = sent;
    followups.retain(|request| {
        if let WireRequest::Exchange { message: Message::Request(_), .. } = request {
            return false;
        }
        true
    });
    assert!(followups.is_empty(), "the rail's left-off rows need no card reads: {followups:?}");
    let cost = Budget { waves: 2, requests: count.checked_add(1).unwrap() };
    assert_eq!(cost, BUDGET);
    assert_lists(&page.engine.batches[0]);
    drawn(page.view.tree(), project);
    (cost, page)
}

fn assert_lists(batch: &w::Batch) {
    assert_eq!(
        page_members(batch),
        [
            "watch 8", "read 8", "ways", "roots", "status", "summary", "needs", "watch 9", "read 9", "watch 7",
            "read 7", "changes"
        ]
    );
}

fn has(text: &[u8], needle: &str) -> bool {
    skein_lib::bytes::find(text, needle.as_bytes()).is_some()
}

fn intro(main: &[u8], project: &Project) {
    if project.status.brief.is_some() {
        contains(main, "The fixtures landed.");
        contains(main, "The shop is ready.");
    } else if project.status.unpaid {
        contains(main, "No brief: no account pays for your work here.");
    } else if project.status.writing {
        contains(main, "The status agent is writing your brief");
    }
    // The fixture lists every queued change on its single home branch.
    let waiting = project.changes.queues.get(0).expect("home queue").changes.len();
    contains(main, format!("Landing: {waiting} on the way · last landed 6 min ago · Changes"));
}

fn drawn(tree: &Tree, project: &Project) {
    let main = kit::main_text(tree);
    for removed in ["Decided for you", "Where things stand", "you last looked", "Need question 1?", "Latest"] {
        assert!(!has(&main, removed), "removed part: {removed}");
    }
    if project.beginning {
        contains(&main, "To begin");
        contains(&main, "Start a chat");
        contains(&main, "One conversation for any size of work");
        assert!(!has(&main, "Choose how work runs"));
        assert!(!has(&main, "Landing: "));
        assert!(!has(&main, "Dashboard"));
        return;
    }
    intro(&main, project);
    if project.status.read.is_some() {
        contains(&main, "In flight · ");
        contains(&main, "Landed, last 24 h · ");
        assert!(!has(&main, "Progress"));
    } else {
        contains(&main, "Progress");
        assert!(!has(&main, "In flight · "));
        assert!(!has(&main, "Landed, last 24 h · "));
    }
    if project.goals.is_empty() && project.milestones.is_empty() {
        contains(&main, "Draft chat 0");
        contains(&main, "A chat suits one change.");
    } else {
        assert!(!tree.nodes().iter().any(|node| node.styles.as_slice().contains(&look::HOME_CHATS)));
    }
}

fn both(case: impl Fn(bool) -> Budget) {
    let small = case(false);
    let bounded = case(true);
    assert_eq!(small, bounded);
    assert_eq!(bounded, BUDGET);
}

fn both_look_orders(case: impl Fn(bool, bool) -> Budget) {
    for look_first in [true, false] {
        both(|bounded| case(bounded, look_first));
    }
}

#[test]
fn home_opens_whole_with_the_look_on_either_side_of_status() {
    for (read, brief, writing, unpaid, later) in [
        (false, true, false, false, false),
        (true, true, false, false, false),
        (true, true, false, false, true),
        (true, false, false, false, false),
        (false, false, true, false, false),
        (false, false, false, true, false),
        (false, false, false, false, false),
    ] {
        both_look_orders(|bounded, look_first| {
            let mut project = project(bounded);
            if read {
                project.status.read = project.status.last_main;
                project.status.read_main = project.status.main;
            }
            if !brief {
                project.status.brief = None;
            }
            if later {
                project.status.main = project.status.main.checked_add(1).unwrap();
            }
            project.status.writing = writing;
            project.status.unpaid = unpaid;
            let (cost, mut page) = cold(&project, List::with_capacity(0), look_first);
            let mode = if read { "Dashboard" } else { "Brief" };
            assert_pressed_mode(page.view.tree(), mode);
            if read && brief {
                use domain::pages::{Act, home};
                domain::step(
                    &mut page.root,
                    &env(),
                    Event::Act { action: domain::Action::Pages(Act::Home(home::Act::Choose(home::Mode::Brief))) },
                    &mut page.out,
                );
                page.settle();
                page.draw();
                assert!(page.take().is_empty(), "showing the read brief starts no exchange");
                let refresh = page
                    .view
                    .tree()
                    .nodes()
                    .iter()
                    .any(|node| node.role == Role::Button && node.name.as_deref() == Some(b"Refresh"));
                assert_eq!(refresh, later);
            }
            cost
        });
    }
}

pub(super) fn open_dashboard(page: &mut Page) {
    domain::step(
        &mut page.root,
        &env(),
        Event::Act { action: domain::Action::Pages(domain::pages::Act::OpenDashboard { project: PROJECT }) },
        &mut page.out,
    );
    page.settle();
}

fn assert_pressed_mode(tree: &Tree, mode: &str) {
    let switch = tree
        .nodes()
        .iter()
        .find(|node| node.role == Role::Button && node.name.as_deref() == Some(mode.as_bytes()))
        .expect("Home switch");
    assert!(switch.states.as_slice().contains(&skein_ui::State::Pressed), "{mode} is pressed");
}

fn assert_mode(page: &Page, mode: domain::pages::home::Mode, delivered: bool) {
    use domain::pages::home::Mode;
    assert_eq!(domain::pages::home::facts(&page.root, PROJECT, NOW).mode, mode);
    if delivered {
        let name = match mode {
            Mode::Brief => "Brief",
            Mode::Dashboard => "Dashboard",
        };
        assert_pressed_mode(page.view.tree(), name);
    } else {
        for name in [b"Brief".as_slice(), b"Dashboard"] {
            assert!(kit::find(page.view.tree(), Role::Button, name).is_none());
        }
    }
}

fn assert_dashboard(page: &mut Page, flight: &[u8], delivered: bool) {
    assert_eq!(page.root.pages().address(), &address());
    page.draw();
    assert_mode(page, domain::pages::home::Mode::Dashboard, delivered);
    let tree = page.view.tree();
    let (index, _) = tree
        .nodes()
        .iter()
        .enumerate()
        .find(|(_, node)| node.role == Role::Region && node.name.as_deref() == Some(flight))
        .expect("Dashboard's In flight board is visible");
    contains(&kit::node_text(tree, index), "Live goal 0");
    assert!(!tree.nodes().iter().any(|node| node.styles.as_slice().contains(&look::HOME_PROGRESS)));
}

#[test]
fn opening_dashboard_in_place_keeps_the_address_and_all_watches() {
    // Home's small fixture has two goals and one milestone on the roots watch.
    const FLIGHT: &[u8] = "In flight · 3".as_bytes();
    let project = project(false);
    for first_status_held in [true, false] {
        let (mut page, mut status, _) = with_status_held(&project, List::with_capacity(0));
        let (look, kept) = looked(&page.take());
        assert_eq!(look.len(), 1, "ordinary entry look");
        assert_eq!(kept, Vec::<[u8; 16]>::new());
        page.receive(look);
        if !first_status_held {
            page.receive(core::mem::take(&mut status));
        }
        page.draw();
        assert_mode(&page, domain::pages::home::Mode::Brief, !first_status_held);
        assert_progress_piece(page.view.tree(), b"Live goal 0");

        open_dashboard(&mut page);
        assert!(page.take().is_empty(), "no address duty, keyed request, or watch reopen in place");
        assert_dashboard(&mut page, FLIGHT, !first_status_held);
        if first_status_held {
            page.receive(status);
            assert!(page.take().is_empty(), "the unread brief does not cause new traffic");
            assert_dashboard(&mut page, FLIGHT, true);
        }
    }
}

#[test]
fn opening_dashboard_from_goals_moves_to_home_once() {
    // The untrimmed fixture delivers two goals and two milestones as roots.
    const FLIGHT: &[u8] = "In flight · 4".as_bytes();
    let project = Project::new(false);
    let goals = Address::Goals { project: PROJECT, filter: GoalsFilter::All };
    let (_, mut page) = drive_work(goals, &project, List::with_capacity(0));
    open_dashboard(&mut page);
    assert_eq!(page.out.pop(), Some(Request::Show { address: address(), replace: false }));
    let sent = page.take();
    let (mut look, mut kept) = looked(&sent);
    page.wave(&sent, &project);
    let (later_look, later_kept) = looked(&page.take());
    look.extend(later_look);
    kept.extend(later_kept);
    assert_eq!(look.len(), 1, "moving to Home still sends the ordinary entry look");
    assert_eq!(kept, Vec::<[u8; 16]>::new());
    page.receive(look);
    assert!(page.take().is_empty(), "no second address duty or request when status and the look settle");
    assert_dashboard(&mut page, FLIGHT, true);
    assert!(!page.view.tree().nodes().iter().any(|node| node.styles.as_slice().contains(&look::GOALS_ROW)));
}

#[test]
fn home_opens_whole_with_to_begin_showing() {
    both(|bounded| {
        let mut project = project(bounded);
        project.beginning = true;
        let (cost, mut page) = cold(&project, List::with_capacity(0), false);
        open_dashboard(&mut page);
        assert!(page.take().is_empty(), "To begin still withholds the entry look");
        page.draw();
        drawn(page.view.tree(), &project);
        assert!(!has(&kit::main_text(page.view.tree()), "In flight · "));
        cost
    });
}

#[test]
fn home_opens_whole_on_a_project_with_chats_and_no_needs() {
    both_look_orders(|bounded, look_first| {
        let mut project = project(bounded);
        project.needs.clear();
        project.extra_needs = 0;
        project.goals.clear();
        project.ended.clear();
        project.milestones.clear();
        project.ended_milestones.clear();
        cold(&project, List::with_capacity(0), look_first).0
    });
}

#[test]
fn home_reloads_without_waiting_for_kept_routes() {
    both_look_orders(|bounded, look_first| cold(&project(bounded), kept(), look_first).0);
}

#[test]
fn home_keeps_its_budget_with_left_off_rail_cards() {
    for bounded in [false, true] {
        let mut project = project(bounded);
        project.left_off = vec![1, 2];
        assert_eq!(cold(&project, List::with_capacity(0), false).0, BUDGET);
    }
}
