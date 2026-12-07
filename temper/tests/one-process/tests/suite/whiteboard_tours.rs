//! The terminal and browser share Whiteboard's tours (temper/docs/design/playground.md, 9).
use jig_domain_core::test_access;
use skein_fake_forge_domain::commit_count;
use skein_fake_person::{Face, Find, Found, Person, Step, Target, TreeFace};
use skein_lib::{Duration, bytes::find};
use skein_ui::{Act, NodeId, Role, State};
use skein_ui_screen_terminal::Key;
use temper_client_domain::{Action, Address, ChatsFilter, Event, pages};
use temper_client_walk_world::{
    Native, facts,
    web::{Page, Walked},
};
use temper_engine_domain::Domain;
use temper_engine_domain_forge::{CopyOffer, CopyOfferState};
use temper_playground::{programs::Process, story};

const WITHIN: Duration = Duration::from_secs(120);
const TOURS: &str = "Try a tour: /tour pair, /tour milestone.";
const LAUNCHPAD_BOX: &str = "❯ What do you want to do in whiteboard?";
const PAIR: &str = "Snap shapes to a grid while dragging";
const MILESTONE: &str = "Add comments to boards";
const PAIR_TITLE: &str = "Pair on a change";
const MILESTONE_TITLE: &str = "Run a milestone";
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

fn status(page: &mut Page) {
    use temper_client_tui::{Event, Tab};

    see_tui(page, LAUNCHPAD_BOX);
    // The restart keeps the terminal's tab. Walk the five-tab ring to Status.
    for _ in 0..5 {
        let next = page
            .until(page.now().saturating_add(WITHIN), |page| {
                let terminal = page.tui().expect("original terminal");
                terminal.frame();
                Ok(terminal.event_of(&Key::BackTab))
            })
            .expect("the launchpad can switch tabs");
        page.tui_key(Key::BackTab).expect("previous launchpad tab");
        if matches!(next, Event::Tab { tab: Tab::Status }) {
            page.until(page.now().saturating_add(WITHIN), |page| {
                let text = frame(page);
                let words = text.lines().map(|line| line.trim_matches(['│', ' '])).collect::<Vec<_>>().join(" ");
                Ok(words.contains(TOURS).then_some(()))
            })
            .expect("the terminal reads both tour commands in Status");
            return;
        }
    }
    panic!("the terminal's tab ring reaches Status");
}

fn see_tui(page: &mut Page, words: &str) {
    page.tui_wait(words.as_bytes(), WITHIN).unwrap_or_else(|why| panic!("terminal waiting for {words:?}: {why:?}"));
}

fn frame(page: &mut Page) -> String {
    String::from_utf8(page.tui().expect("original terminal").frame().text().into_vec()).expect("UTF-8 frame")
}

fn engine(page: &Page) -> &Domain {
    let Process::Service(service) = &page.world().processes()[0] else { panic!("service first") };
    service.service.engine_domain().expect("running engine")
}

fn project(page: &mut Page) -> u32 {
    page.wait(&Find::exactly_named(Role::Dialog, ARRIVAL), None, WITHIN).expect("Whiteboard arrival guide");
    let project = engine(page).playground().and_then(|row| row.project).expect("adopted playground project");
    assert!(page.tree().nodes().iter().any(|row| row.role == Role::Link
        && row.name.as_deref() == Some(b"Home")
        && row.states.as_slice().contains(&State::Current)
        && matches!(page.host().event_of(row.id, Act::Press),
            Some(Event::Act { action: Action::Pages(pages::Act::Go { address: Address::Home { project: shown } }) }) if shown == project
        )), "the guide is on the adopted project's Home");
    project
}

fn chat_for(page: &Page, project: u32, request: &str) -> Option<u64> {
    let tasks = &test_access::core(engine(page).test_engine()).tasks;
    let rows = tasks.view_tasks();
    let mut matching = rows.iter().filter(|row| {
        row.project == project
            && tasks.task(row.number).is_some_and(|task| task.spec.words.as_ref() == request.as_bytes())
    });
    let chat = matching.next().map(|row| row.number);
    assert!(matching.next().is_none(), "one chat for {request:?}");
    chat
}

fn pair_offer(page: &Page, chat: u64) -> &CopyOffer {
    let copy = engine(page).forge().copy(chat).expect("the pair chat has its own planning copy");
    let mut offers = copy
        .offer
        .iter()
        .chain(copy.offers.iter().map(|row| &row.offer))
        .filter(|offer| offer.way.as_deref() == Some(b"change") && offer.title.as_ref() == OFFER);
    let offer = offers.next().expect("the pair chat's grid-snap change offer");
    assert!(offers.next().is_none(), "one matching offer");
    offer
}

fn open_chats(page: &mut Page) {
    let mut person = Person::new(Box::new([Step::Go { address: Address::Chats { filter: ChatsFilter::All } }]));
    assert_eq!(page.walk(&mut person, WITHIN), Walked::Done, "navigate to the browser's chat list");
}

fn accept_pair(page: &mut Page, chat: u64) -> u32 {
    page.wait(&Find::exactly_named(Role::Button, "Playground · Pair on a change, 2 of 4".as_bytes()), None, WITHIN)
        .expect("the browser also reads the pair offer step");
    press(page, b"Got it");
    open_chats(page);
    let link = actionable(page, &Find::exactly_named(Role::Link, format!("T{chat}").as_bytes()));
    assert!(matches!(page.host().event_of(link, Act::Press),
        Some(Event::Act { action: Action::Pages(pages::Act::Go { address: Address::Chat { task } }) }) if task == chat
    ));
    page.act(link, Act::Press).expect("open the terminal's chat");
    page.wait(&Find::text(PAIR.as_bytes()), None, WITHIN).expect("terminal's request in the browser chat");
    let region = || Box::new([Target::ExactRole { role: Role::Region, name: b"Offers".as_slice().into() }]);
    page.wait(&Find::text(OFFER).within(region()), None, WITHIN).expect("named change in the Offers region");
    let accept = actionable(page, &Find::exactly_named(Role::Button, b"Accept").within(region()));
    let offer = pair_offer(page, chat);
    assert_eq!(offer.state, CopyOfferState::Standing);
    let number = offer.number;
    assert!(matches!(
        page.host().event_of(accept, Act::Press),
        Some(Event::Act { action: Action::Pages(pages::Act::AcceptOffer { offer }) }) if offer == number
    ));
    page.act(accept, Act::Press).expect("accept the pair chat's offer in the browser");
    number
}

fn assert_pair_landed(page: &Page, project: u32, chat: u64, offered: u32) {
    let offer = pair_offer(page, chat);
    assert_eq!(offer.number, offered);
    let work = offer.state.started().expect("accepted work's task number");
    let domain = engine(page);
    let home = domain.project_home(project).expect("Whiteboard home");
    let main =
        domain.forge().landing_log(home.provider).and_then(|log| log.recent_main.as_ref()).expect("main landings");
    assert_eq!(main.branch.as_ref(), b"main");
    let landing = main.changes.iter().find(|row| row.task == work).expect("the accepted task landed on main");
    let transport = story::parameters(page.world()).forge;
    let forge = transport.forge.borrow();
    let commit = commit_count(&landing.commit).expect("fake commit id");
    let tip = forge.domain.branch(b"playground/whiteboard", b"main").expect("main in the fake forge");
    assert!(forge.domain.is_ancestor(commit, tip), "the accepted task's landing is in main's history");
    let landed = forge.domain.object(commit).expect("landed commit in the forge");
    let drag = landed.tree.get(b"client/src/shapes/drag.ts".as_slice()).expect("edited drag source");
    assert!(find(drag, b"=> snap(pointer - offset);").is_some(), "main contains the reviewer's corner-snapping repair");
}

fn send_milestone(page: &mut Page) {
    press(page, START_MILESTONE);
    let send = actionable(page, &Find::exactly_named(Role::Button, b"Send"));
    assert!(matches!(
        page.host().event_of(send, Act::Press),
        Some(Event::Act { action: Action::Pages(pages::Act::StartChat) })
    ));
    let composer = page.tree().nodes().iter().find(|row| row.role == Role::TextArea).expect("new chat composer");
    assert_eq!(composer.value.as_ref().map(|value| value.text.as_ref()), Some(MILESTONE.as_bytes()));
    page.act(send, Act::Press).expect("send the browser's prefilled request");
}

fn terminal_connection(page: &Page) -> (usize, u64) {
    let mut connections = page.world().processes().iter().enumerate().filter_map(|(at, process)| {
        if let Process::Other(Native::Terminal(connection)) = process {
            Some((at, connection.opened_streams()))
        } else {
            None
        }
    });
    let connection = connections.next().expect("terminal connection");
    assert!(connections.next().is_none(), "no second terminal was started");
    assert!(connection.1 > 0, "the native stream opened");
    connection
}

#[test]
fn whiteboard_tours_cross_clients_and_start_over() {
    let mut page = Page::start(facts::whiteboard(), b"whiteboard").expect("hosted Whiteboard");
    page.tui_start().expect("native terminal starts");
    see_tui(&mut page, "then press Approve.");
    page.tui_approve(WITHIN).expect("approve the terminal in the browser");
    press(&mut page, b"Try the playground");
    let first = project(&mut page);
    status(&mut page);
    let terminal = terminal_connection(&page);

    for ch in "/tour pair".chars() {
        page.tui_key(Key::Char(ch)).expect("type the command");
    }
    page.tui_key(Key::Enter).expect("start the tour, without sending a chat");
    let request = format!("❯ {PAIR}");
    see_tui(&mut page, &request);
    assert!(frame(&mut page).lines().any(|line| line.trim() == request), "the exact request is in the box");
    assert_eq!(chat_for(&page, first, PAIR), None, "no pair chat before the separate Enter");
    page.wait_for_playground_ways(WITHIN).expect("the service has read the laid project's ways");
    page.tui_key(Key::Enter).expect("send the prefilled pair request");
    see_tui(&mut page, "Pair on a change, 2 of 4: Accept the offer");
    see_tui(&mut page, "Accept the offer in the browser.");
    let pair = chat_for(&page, first, PAIR).expect("the chat started from the TUI");
    let offer = accept_pair(&mut page, pair);
    see_tui(&mut page, "Pair on a change, 4 of 4: Landed");
    assert_pair_landed(&page, first, pair, offer);

    send_milestone(&mut page);
    see_tui(&mut page, "Run a milestone, 1 of 8: Ask for it");
    let before_reset = frame(&mut page);
    assert!(!before_reset.contains(PAIR_TITLE), "the milestone step replaces the pair step");
    assert!(before_reset.contains("❯ Reply, or ← to leave."), "reading the browser's step leaves the chat box empty");
    assert!(!before_reset.contains(MILESTONE), "reading the browser's step doesn't prefill the terminal");
    let milestone = chat_for(&page, first, MILESTONE).expect("the chat started from the browser");
    assert_eq!(terminal_connection(&page), terminal, "the original native stream read the milestone step");

    press(&mut page, b"Start over");
    let fresh = project(&mut page);
    assert_ne!(fresh, first, "Start over adopts a different project");
    for tour in [START_PAIR, START_MILESTONE] {
        actionable(&mut page, &Find::exactly_named(Role::Button, tour));
    }
    status(&mut page);
    let fresh_frame = frame(&mut page);
    assert!(fresh_frame.contains(LAUNCHPAD_BOX), "the fresh launchpad has an empty box");
    for old in [PAIR_TITLE, MILESTONE_TITLE, PAIR, MILESTONE] {
        assert!(!fresh_frame.contains(old), "the fresh launchpad doesn't show {old:?}");
    }
    let reconnected = terminal_connection(&page);
    assert_eq!(reconnected.0, terminal.0, "the same terminal process is still open");
    assert!(reconnected.1 > terminal.1, "the terminal reopened its stream after the second laying");

    press(&mut page, b"Close playground guide");
    open_chats(&mut page);
    page.wait(&Find::text(b"Bump dependencies"), None, WITHIN).expect("fresh Whiteboard chats");
    for old in [pair, milestone] {
        let link = format!("T{old}");
        assert_eq!(TreeFace::new(page.tree()).find(&Find::exactly_named(Role::Link, link.as_bytes())), Found::Absent);
    }
    let ask = actionable(&mut page, &Find::exactly_named(Role::Link, b"Ask temper"));
    page.act(ask, Act::Press).expect("open Ask temper from its rail link");
    for question in [b"How does temper work?".as_slice(), b"What can I configure here?"] {
        actionable(&mut page, &Find::exactly_named(Role::Button, question));
    }
    page.tui_stop();
}
