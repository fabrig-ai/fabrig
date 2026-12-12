use super::fixtures as f;
use skein_ui::{Act, Role};
use temper_client_domain::{self as d, Address, ChatsFilter};

pub(super) use super::fixtures::home::{
    ChatFixture, NeedsFixture, STATUS_MINUTE, STATUS_NOW, StatusFixture, decisions_fixture, default_decided, deliver,
    drive, forge_rows, home_documents_with_status, home_limits, overturn_answer, settle_home, status_parts,
};

const UNKNOWN: u32 = 99;

pub(super) fn group_view(root: &d::Domain, browser: bool) -> crate::View {
    home_view_at(root, browser, f::groups::NOW)
}

fn home_view_at(root: &d::Domain, browser: bool, now: skein_lib::Wall) -> crate::View {
    let mut view = new_home_view(browser);
    crate::build(&mut view, root, now, &mut Queue::uncapped());
    view
}

fn new_home_view(browser: bool) -> crate::View {
    let words = if browser { f::browser_words() } else { f::words() };
    let domain = home_limits();
    let limits = crate::Limits::of(&domain, &words).unwrap();
    crate::View::new(&limits, &domain, words, f::FORGE)
}

const HELD_NEEDS: [c::ObjectKey; 2] = [c::ObjectKey::Escalation(80), c::ObjectKey::Escalation(81)];
const HELD_COUNT: u32 = 2; // The two escalation rows above.
const HELD_FINDINGS: u32 = 6;

fn held_findings_document(root: &mut d::Domain, opening: &Queue<d::Request>) {
    use jig_client::{Down, Up};
    use temper_client_protocol_wire as wire;
    let subject = d::forge::findings::watch(f::PROJECT, &home_limits().forge).unwrap();
    let mut watch = None;
    for request in opening {
        if let d::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch: token, subject: opened, .. } },
        } = request
            && *opened == subject
        {
            watch = Some(*token);
            break;
        }
    }
    let watch = watch.expect("Tell temper still reads the routing metadata on project Needs you");
    let holder = w::Holder::Party(w::HolderParty { number: 73 });
    let mut rows = List::with_capacity(HELD_FINDINGS);
    for number in 1..=HELD_FINDINGS {
        let mut row = f::groups::row(number, "A finding I hold", w::Severity::High, w::FindingKind::Review, 24);
        row.holder = holder.clone();
        rows.push(row).unwrap();
    }
    let document = w::Findings {
        project: f::PROJECT,
        rows,
        areas: List::with_capacity(0),
        triager: None,
        holder,
        cut: true,
        reds_owed: 0,
        areas_from: None,
        roles_from: None,
    };
    drive(
        root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::findings(&document),
                    },
                    digest: [0; 32],
                },
            },
        },
    );
}

const PROJECT_NEEDS: Address =
    Address::Inbox { filter: d::address::Filter { project: Some(f::PROJECT), ..d::address::Filter::ALL } };
fn stuck_project() -> d::Domain {
    let (mut root, _, _, _, _, _, _, standing) = f::root_at_with_values(
        Address::Settings { project: f::PROJECT },
        &home_limits(),
        b"Shop",
        None,
        None,
        None,
        Some(&[f::PROJECT]),
        true,
    );
    let standing = standing.expect("standing inbox watch");
    let mut opening = drive(&mut root, d::Event::Went { place: d::Place::Address(PROJECT_NEEDS) });
    held_findings_document(&mut root, &opening);
    let cards = f::needs::cards_watch(&opening).expect("separate card watch");
    for watch in [standing, cards] {
        f::needs::deliver_inbox(&mut root, watch, stuck_inbox(), &mut opening);
    }
    let needs = &NeedsFixture { objects: &HELD_NEEDS, delivered: true, decided: true };
    settle_home(&mut root, &mut opening, Some(needs), None, None);
    root
}

fn stuck_inbox() -> c::Inbox {
    let mut rows = List::with_capacity(HELD_COUNT);
    for (index, object) in HELD_NEEDS.into_iter().enumerate() {
        rows.push(super::documents::entry(
            object,
            f::PROJECT,
            u64::try_from(index).unwrap().checked_add(1).unwrap(),
            f::NOW,
            None,
        ))
        .unwrap();
    }
    super::documents::inbox(rows, HELD_COUNT, c::Count { value: 0, limited: false }, 0, false)
}

#[test]
fn project_navigation_keeps_the_rail_and_phone_count_at_two() {
    let mut root = stuck_project();
    let home = Address::Home { project: f::PROJECT };
    for address in [
        PROJECT_NEEDS,
        home.clone(),
        Address::Team { project: f::PROJECT, role: None },
        home,
        Address::WorkOverview { project: f::PROJECT },
        Address::Tasks { project: f::PROJECT, task: None, view: d::address::TasksView::all(), raw: false },
        Address::Chats { filter: ChatsFilter::All },
    ] {
        let mut opening = drive(&mut root, d::Event::Went { place: d::Place::Address(address.clone()) });
        let before = status_view(&root, true);
        settle_home(
            &mut root,
            &mut opening,
            Some(&NeedsFixture { objects: &HELD_NEEDS, delivered: true, decided: true }),
            None,
            None,
        );
        for view in [before, status_view(&root, true)] {
            for name in [b"Needs you 2".as_slice(), b"Needs 2"] {
                assert!(f::find(view.tree(), Role::Link, name).is_some(), "{address:?}: {name:?}");
            }
        }
    }
}

#[test]
fn project_inbox_lists_two_stuck_tasks_and_no_findings() {
    const LISTED: usize = HELD_NEEDS.len();
    let root = stuck_project();
    let browser = status_view(&root, true);
    let main = f::main_text(browser.tree());
    contains(&main, "Two things need you.");
    main_find(browser.tree(), Role::Heading { level: 2 }, "Needs you · 2".as_bytes());
    let terminal = status_view(&root, false);
    assert!(f::find(terminal.tree(), Role::Paragraph, b"2").is_some());
    for (shell, row_style) in [(&browser, crate::look::NEED_ROW), (&terminal, crate::look::KIND_HELD)] {
        let tree = shell.tree();
        let mut count = 0_usize;
        for node in main_nodes(tree) {
            if node.styles.as_slice().contains(&row_style) {
                count = count.checked_add(1).unwrap();
            }
        }
        assert_eq!(count, LISTED);
        let text = f::main_text(tree);
        absent(&text, "A finding I hold");
    }
}

#[test]
fn a_stuck_tasks_pager_counts_no_findings() {
    use d::address::{Filter, InboxDetail, NeedKey, TaskNeed};
    let mut root = stuck_project();
    let c::ObjectKey::Escalation(task) = HELD_NEEDS[0] else { panic!("a stuck task") };
    let address = Address::InboxDetail {
        filter: Filter { project: Some(f::PROJECT), ..Filter::ALL },
        detail: InboxDetail::Need(NeedKey::Task { task, at: Some(TaskNeed::Held) }),
    };
    drive(&mut root, d::Event::Went { place: d::Place::Address(address) });
    let view = status_view(&root, true);
    let nav = styled(view.tree(), crate::look::NEED_NAV);
    assert_eq!(f::nodes_text(subtree(view.tree(), nav.id)).as_ref(), b"1 of 2");
}

#[test]
fn across_projects_leave_out_the_projects_held_findings() {
    let mut root = stuck_project();
    for address in [Address::AllHome, Address::Inbox { filter: d::address::Filter::ALL }] {
        let mut opening = drive(&mut root, d::Event::Went { place: d::Place::Address(address) });
        for request in &opening {
            if let d::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: jig_client::Down::Open { subject: jig_client::Watchable::Family { record, .. }, .. },
                    },
            } = request
                && let Some(watching) = wire::decode_watching(&record.bytes, &w::CEILINGS)
                && let w::Watch::Findings(_) = watching.watch
            {
                panic!("no findings read without routing or a group");
            }
        }
        if let Some(cards) = f::needs::cards_watch(&opening) {
            f::needs::deliver_inbox(&mut root, cards, stuck_inbox(), &mut opening);
        }
        settle_home(
            &mut root,
            &mut opening,
            Some(&NeedsFixture { objects: &HELD_NEEDS, delivered: true, decided: true }),
            None,
            None,
        );
        let view = status_view(&root, true);
        contains(&f::main_text(view.tree()), "Two things need you.");
        main_find(view.tree(), Role::Heading { level: 2 }, "Needs you · 2".as_bytes());
        assert!(f::find(view.tree(), Role::Link, b"Needs you 2").is_some());
        assert!(f::find(view.tree(), Role::Link, b"Needs 2").is_some());
        absent(&f::main_text(view.tree()), "A finding I hold");
    }
}

#[test]
fn across_projects_count_each_findings_question_as_one_need() {
    const QUESTIONS: [&str; 2] = [f::groups::QUESTION, "Again?\nFindings: 2/2 2/8\nChoice: A"];
    let findings = f::groups::bugs();
    let inbox = Address::Inbox { filter: d::address::Filter::ALL };
    for address in [Address::AllHome, inbox] {
        let root = f::groups::at(&QUESTIONS, &findings, &[], false, address);
        let view = group_view(&root, true);
        main_find(view.tree(), Role::Heading { level: 1 }, b"Two things need you.");
        main_find(view.tree(), Role::Heading { level: 2 }, "Needs you · 2".as_bytes());
        assert!(f::find(view.tree(), Role::Link, b"Needs you 2").is_some());
    }
}

#[test]
fn every_open_row_counts_even_when_only_eight_cards_are_read() {
    let questions = [f::groups::QUESTION; 29];
    let findings = f::groups::bugs();
    for cut in [false, true] {
        for address in [Address::AllHome, Address::Inbox { filter: d::address::Filter::ALL }] {
            let root = f::groups::at(&questions, &findings, &[], cut, address);
            let inbox = root.pages().inbox().unwrap();
            assert_eq!(inbox.rows.len(), 29);
            assert_eq!(inbox.cards.len(), 8);
            for card in &inbox.cards {
                assert!(card.page.is_some());
            }
            for browser in [false, true] {
                let view = group_view(&root, browser);
                let text = f::main_text(view.tree());
                if root.pages().address() == &(Address::Inbox { filter: d::address::Filter::ALL }) && !browser {
                    contains(&text, if cut { "29+" } else { "29" });
                } else {
                    contains(&text, if cut { "29+ things need you." } else { "29 things need you." });
                    main_find(
                        view.tree(),
                        Role::Heading { level: 2 },
                        if cut { "Needs you · 29+" } else { "Needs you · 29" }.as_bytes(),
                    );
                }
            }
        }
    }
}

// Home's try survives leaving Ready (temper/docs/design/domain/trial.md, 6.3).
fn trial_home(beginning: bool) -> d::Domain {
    let (mut root, accounts) = home_root(forge_rows(true), !beginning, !beginning);
    super::accounts::deliver(
        &mut root,
        accounts,
        super::accounts::card_document(b"anthropic", b"owner", c::AccountKind::Program),
    );
    assert_eq!(d::pages::home::facts(&root, f::PROJECT, f::NOW).to_begin(), beginning);
    root
}

fn trial_rows(root: &mut d::Domain, state: Option<d::forge::trials::State>) {
    let rows: Box<[d::forge::trials::Row]> = match state {
        Some(state) => Box::new([d::forge::trials::Row {
            run_wait: None,
            account: 1,
            task: Some(91),
            took: None,
            step: d::forge::trials::Step::Answers,
            state,
        }]),
        None => Box::default(),
    };
    drive(
        root,
        d::Event::Forge(d::forge::Event::Trials { event: d::forge::trials::Event::Rows { rows }, adoption: None }),
    );
}

fn failed_trial() -> d::forge::trials::State {
    d::forge::trials::State::Failed { why: d::forge::trials::Why::Waited }
}

const TRY_STOPPED: &str = "Claude didn’t answer when tried";

#[test]
#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic node positions and attributes")]
fn home_says_a_try_that_stopped() {
    for beginning in [false, true] {
        let mut root = trial_home(beginning);
        trial_rows(&mut root, Some(failed_trial()));
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let nodes = if beginning {
                subtree(view.tree(), styled(view.tree(), crate::look::HOME_INTRO).id)
            } else {
                main_nodes(view.tree())
            };
            let line = nodes
                .iter()
                .position(|n| n.role == Role::Paragraph && n.name.as_deref() == Some(TRY_STOPPED.as_bytes()))
                .expect("stopped try under intro");
            let retry = nodes
                .iter()
                .position(|n| n.role == Role::Button && n.name.as_deref() == Some(b"Try again"))
                .expect("retry under intro");
            assert!(line < retry);
            assert!(nodes.get(line).unwrap().styles.as_slice().contains(&crate::look::HOME_BYLINE));
            if beginning {
                assert!(nodes.iter().take(line).any(|n| n.role == Role::Heading { level: 1 }));
            } else {
                assert!(nodes.iter().take(line).any(|n| n.styles.as_slice().contains(&crate::look::HOME_LIST)));
            }
            let output = printed(&view);
            let line = skein_lib::bytes::find(&output, TRY_STOPPED.as_bytes()).expect("printed stopped try");
            let retry = skein_lib::bytes::find(&output, b"Try again").expect("printed retry");
            assert!(line < retry);
        }
    }
}

#[test]
fn home_says_the_limit_before_and_after_its_reset() {
    let reset = skein_lib::Wall::from_nanos(34_200_000_000_000);
    for beginning in [true, false] {
        let mut root = trial_home(beginning);
        trial_rows(&mut root, Some(d::forge::trials::State::Limited { reset: Some(reset) }));
        let mut view = f::browser_page_view(&root);
        for why in [
            b"Claude subscription is at its usage limit until 09:30.".as_slice(),
            b"Claude subscription's limit has passed.",
        ] {
            main_find(view.tree(), Role::Button, b"Try again");
            let line = view.tree().find(main_find(view.tree(), Role::Paragraph, why)).unwrap();
            assert!(line.styles.as_slice().contains(&crate::look::HOME_BYLINE));
            let patches = view.limits().tree.patches;
            crate::build(&mut view, &root, reset, &mut Queue::with_capacity(patches));
        }
    }
}

fn silent_trial(state: d::forge::trials::State) {
    for beginning in [false, true] {
        let mut root = trial_home(beginning);
        trial_rows(&mut root, Some(state));
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            absent(&f::main_text(view.tree()), TRY_STOPPED);
            absent(&f::main_text(view.tree()), "Try again");
        }
    }
}

#[test]
fn answered_says_nothing_more() {
    silent_trial(d::forge::trials::State::Answered { seconds: 6 });
}

#[test]
fn running_says_nothing() {
    silent_trial(d::forge::trials::State::Running);
}

#[test]
fn try_again_runs_another_and_the_line_goes() {
    for beginning in [false, true] {
        for browser in [false, true] {
            let mut root = trial_home(beginning);
            trial_rows(&mut root, Some(failed_trial()));
            let mut view = if browser { f::browser_page_view(&root) } else { f::page_view(&root) };
            let retry = main_find(view.tree(), Role::Button, b"Try again");
            let action = crate::act(&mut view, retry, Act::Press).expect("retry acts");
            assert_eq!(action, d::Action::Forge(d::forge::Act::TryAccount { account: 1, again: true }));
            drive(&mut root, d::Event::Act { action });
            assert_eq!(root.forge().trial_asked(), Some(1));
            for running in [false, true] {
                if running {
                    trial_rows(&mut root, Some(d::forge::trials::State::Running));
                    assert_eq!(root.forge().trial_asked(), None);
                }
                f::build(&mut view, &root);
                absent(&f::main_text(view.tree()), TRY_STOPPED);
                absent(&f::main_text(view.tree()), "Try again");
            }
        }
    }
}

#[test]
fn a_home_with_no_trial_reads_as_today() {
    for beginning in [false, true] {
        let mut root = trial_home(beginning);
        let before = [f::page_view(&root), f::browser_page_view(&root)];
        trial_rows(&mut root, Some(failed_trial()));
        trial_rows(&mut root, None);
        for (before, after) in before.iter().zip([f::page_view(&root), f::browser_page_view(&root)]) {
            absent(&f::main_text(after.tree()), TRY_STOPPED);
            absent(&f::main_text(after.tree()), "Try again");
            assert_eq!(before.tree().nodes(), after.tree().nodes(), "no trial changes no node");
        }
    }
}

pub(super) fn printed(view: &crate::View) -> Box<[u8]> {
    let mut print = skein_ui_text::Print::new(&view.limits().tree).expect("terminal bounds");
    skein_ui_text::render(view.tree(), b"temper", None, &mut print);
    skein_lib::bytes::copy_of(print.text.as_slice())
}

fn main_nodes(tree: &skein_ui::Tree) -> &[skein_ui::Node] {
    let mut main = None;
    for (index, node) in tree.nodes().iter().enumerate() {
        if node.role == Role::Main {
            let end = index.checked_add(usize::try_from(node.size).expect("main size")).expect("main end");
            main = tree.nodes().get(index..end);
        }
    }
    main.expect("main subtree")
}

fn main_find(tree: &skein_ui::Tree, role: Role, name: &[u8]) -> skein_ui::NodeId {
    let mut found = None;
    for node in main_nodes(tree) {
        if node.role == role && node.name.as_deref() == Some(name) {
            found = Some(node.id);
        }
    }
    found.expect("main control")
}

#[test]
fn the_terminal_opens_settings_with_usable_tabs_while_ways_load() {
    let (root, _, _) = f::root_at(Address::Settings { project: f::PROJECT }, &f::domain_limits());
    let view = f::page_view(&root);
    let printed = printed(&view);
    assert!(printed.starts_with(b"== temper =="));
    assert!(skein_lib::bytes::find(&printed, b"] Repositories\n").is_some());
    assert!(skein_lib::bytes::find(&printed, b"## In Shop\n").is_some());
    assert!(skein_lib::bytes::find(&printed, b"not one of yours").is_none());
}

#[test]
fn unlisted_projects_draw_home_in_both_shells() {
    let expected = f::root_at(Address::AllHome, &f::domain_limits()).0;
    for address in [
        Address::Home { project: UNKNOWN },
        Address::Settings { project: UNKNOWN },
        Address::Repositories { project: UNKNOWN },
    ] {
        let root = f::root_at(address, &f::domain_limits()).0;
        assert_eq!(root.pages().address(), &Address::AllHome);
        for (view, home) in [
            (f::page_view(&root), f::page_view(&expected)),
            (f::browser_page_view(&root), f::browser_page_view(&expected)),
        ] {
            assert_eq!(f::main_text(view.tree()), f::main_text(home.tree()));
        }
    }
}

#[test]
fn settings_links_carry_the_forge_and_account_marks_in_both_shells() {
    use jig_client::contract::AccountState;
    use temper_client_protocol_wire::v1 as w;
    for (connection, account, style, forge_words, account_words) in [
        (
            w::Connection::Connecting,
            AccountState::Later { until: Some(f::NOW) },
            crate::look::NAV_LIMITED,
            b"a forge is setting up".as_slice(),
            b"an account is limited".as_slice(),
        ),
        (
            w::Connection::Stopped(w::Stopped { reason: Box::default() }),
            AccountState::SignInAgain,
            crate::look::NAV_NEEDS,
            b"a forge needs you",
            b"an account needs you",
        ),
    ] {
        let (mut root, watch) =
            f::forge_root_accounts(Address::Accounts, super::connect_forge::rows(connection, w::Offer::Offered));
        let mut accounts = super::accounts::document(1);
        accounts.accounts.get_mut(0).unwrap().sources.get_mut(0).unwrap().state = account;
        super::accounts::deliver(&mut root, watch, accounts);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            for (name, expected) in [(b"Forges".as_slice(), forge_words), (b"Accounts", account_words)] {
                let link = main_find(view.tree(), Role::Link, name);
                let mut marks = 0_u32;
                for node in subtree(view.tree(), link) {
                    if node.styles.as_slice().contains(&style) {
                        marks += 1;
                        assert_eq!(node.role, Role::Text);
                        assert_eq!(node.name.as_deref(), Some(expected));
                        assert_eq!(f::nodes_text(core::slice::from_ref(node)).as_ref(), expected);
                    }
                }
                assert_eq!(marks, 1, "one mark on each settings link");
            }
        }
        let text = printed(&f::page_view(&root));
        for expected in [forge_words, account_words] {
            assert!(skein_lib::bytes::find(&text, expected).is_some());
        }
    }
}

fn subtree(tree: &skein_ui::Tree, id: skein_ui::NodeId) -> &[skein_ui::Node] {
    for (at, node) in tree.nodes().iter().enumerate() {
        if node.id == id {
            let end = at.checked_add(usize::try_from(node.size).expect("subtree size")).expect("subtree end");
            return &tree.nodes()[at..end];
        }
    }
    panic!("subtree root exists")
}

use jig_client::contract as c;
use skein_lib::{List, Queue, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};

fn home_root(rows: List<w::ForgeRow>, configured: bool, chat: bool) -> (d::Domain, Token) {
    home_with_needs(rows, configured, chat, None)
}

fn home_with_needs(
    rows: List<w::ForgeRow>,
    configured: bool,
    chat: bool,
    needs: Option<NeedsFixture<'_>>,
) -> (d::Domain, Token) {
    home_documents(rows, configured, chat, needs, None)
}

fn home_documents(
    rows: List<w::ForgeRow>,
    configured: bool,
    chat: bool,
    needs: Option<NeedsFixture<'_>>,
    chats: Option<ChatFixture>,
) -> (d::Domain, Token) {
    home_documents_with_reads(rows, configured, chat, needs, chats, Some(&[]), true)
}
fn home_documents_with_reads(
    rows: List<w::ForgeRow>,
    configured: bool,
    chat: bool,
    needs: Option<NeedsFixture<'_>>,
    chats: Option<ChatFixture>,
    dismissed: Option<&[u32]>,
    settings_delivered: bool,
) -> (d::Domain, Token) {
    home_documents_with_status(rows, configured, chat, needs, chats, dismissed, settings_delivered, None)
}

fn contains(text: &[u8], words: &str) {
    assert!(skein_lib::bytes::find(text, words.as_bytes()).is_some(), "missing {words}: {text:?}");
}
fn absent(text: &[u8], words: &str) {
    assert!(skein_lib::bytes::find(text, words.as_bytes()).is_none(), "unexpected {words}");
}
#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic nodes and their event bindings")]
fn styled(tree: &skein_ui::Tree, style: skein_ui::Style) -> &skein_ui::Node {
    tree.nodes().iter().find(|node| node.styles.as_slice().contains(&style)).expect("styled Home node")
}
fn children(nodes: &[skein_ui::Node]) -> Box<[&skein_ui::Node]> {
    let mut children = List::with_capacity(u32::try_from(nodes.len()).unwrap());
    let mut at = 1;
    while at < nodes.len() {
        children.push(&nodes[at]).unwrap();
        at = at.checked_add(usize::try_from(nodes[at].size).unwrap()).unwrap();
    }
    children.into_boxed()
}
fn assert_action(view: &mut crate::View, role: Role, name: &[u8], act: d::pages::Act) {
    let id = main_find(view.tree(), role, name);
    let Some(d::Event::Act { action }) = crate::event(view, id, Act::Press) else { panic!("page act event") };
    assert_eq!(action, d::Action::Pages(act.clone()));
    assert_eq!(crate::act(view, id, Act::Press), Some(d::Action::Pages(act)));
}

fn home_foot(tree: &skein_ui::Tree) -> &skein_ui::Node {
    let mut foot = None;
    for node in children(main_nodes(tree)) {
        if node.styles.as_slice().contains(&crate::look::HOME_FACTS) {
            foot = Some(node);
        }
    }
    foot.unwrap()
}

#[test]
#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic nodes and their event bindings")]
fn home_ready_headline_and_done_steps_hold_in_both_shells() {
    for ways in [false, true] {
        for repository in [false, true] {
            for chat in [false, true] {
                let (root, _) =
                    home_root(if repository { forge_rows(true) } else { List::with_capacity(0) }, ways, chat);
                let left = u8::from(!repository) + u8::from(!chat);
                for (browser, mut view) in [(false, f::page_view(&root)), (true, f::browser_page_view(&root))] {
                    if left == 0 {
                        assert_hidden_home_switch(&view, browser);
                        assert!(!main_nodes(view.tree()).iter().any(|node| node.role == Role::Heading { level: 1 }));
                        continue;
                    }
                    main_find(view.tree(), Role::Heading { level: 1 }, b"Shop is ready.");
                    let steps = children(subtree(view.tree(), styled(view.tree(), crate::look::HOME_STEPS).id));
                    assert_eq!(steps.len(), 2);
                    for (step, done) in steps.iter().zip([repository, chat]) {
                        assert_eq!(step.styles.as_slice().contains(&crate::look::HOME_DONE), done);
                    }
                    if chat {
                        assert!(main_nodes(view.tree()).iter().all(|node| node.name.as_deref() != Some(b"New chat")));
                    } else {
                        assert_action(
                            &mut view,
                            Role::Button,
                            b"New chat",
                            d::pages::Act::OpenNewChatSheet { project: f::PROJECT },
                        );
                    }
                    let main = f::main_text(view.tree());
                    contains(&main, "Start a chat");
                    contains(
                        &main,
                        "One conversation for any size of work: land what you make together, or hand agents a change, a goal or a milestone.",
                    );
                    absent(&main, "Choose how work runs");
                    absent(&main, "See the ways");
                    if repository {
                        contains(&main, "work/hello is in Shop");
                        absent(&main, "CI ran on main and passed");
                        contains(&main, "temper can change its code now.");
                    }
                }
                let terminal = printed(&f::page_view(&root));
                absent(&terminal, "Connected");
                if left > 0 {
                    assert!(terminal.starts_with(b"== Shop is ready."));
                    absent(&terminal, "3. ");
                    for words in ["To begin", "1. ", "2. "] {
                        contains(&terminal, words);
                    }
                } else {
                    absent(&terminal, "To begin");
                }
            }
        }
    }
}

fn adopting(root: &mut d::Domain, refused: Option<w::ForgeReason>) {
    let attempt = adoption_attempt(root);
    if let Some(reason) = refused {
        adoption_reply(root, attempt, w::Outcome::ForgeRefused(w::ForgeRefused { reason }));
    }
}

#[expect(clippy::disallowed_methods, reason = "the fixture finds the adoption attempt")]
fn adoption_attempt(root: &mut d::Domain) -> Token {
    let mut out = drive(root, d::Event::Act { action: d::Action::Pages(d::pages::Act::AdoptFirst) });
    let mut stored = drive(root, d::Event::Client { event: jig_client::Event::Stored });
    while let Some(request) = stored.pop() {
        out.push(request);
    }
    out.iter()
        .find_map(|request| {
            if let d::Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { attempt, .. } },
            } = request
            {
                Some(*attempt)
            } else {
                None
            }
        })
        .expect("adoption request")
}

fn adoption_reply(root: &mut d::Domain, attempt: Token, outcome: w::Outcome) {
    drive(
        root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    why: None,
                    answer: Some(jig_client::Answered::Family(jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::answer(&w::Answer { outcome }),
                    })),
                },
            },
        },
    );
}

#[test]
fn home_draws_confirmed_and_unknown_from_the_answer_before_a_fresh_listing() {
    for confirmed in [false, true] {
        let (mut root, _) = home_root(forge_rows(false), false, false);
        let attempt = adoption_attempt(&mut root);
        let outcome = if confirmed {
            w::Outcome::Adopted(w::Adopted {
                forge: 3,
                repository: 1,
                owner: b"work".as_slice().into(),
                name: b"hello".as_slice().into(),
                landing: b"main".as_slice().into(),
                role: w::Role::Owned,
                home: true,
                protection: w::Protection::Absent,
                kinds: w::Kinds {
                    read: true,
                    push: true,
                    open: true,
                    land: true,
                    review: true,
                    status: true,
                    comment: true,
                    issue: true,
                    branch: true,
                },
            })
        } else {
            w::Outcome::Unknown
        };
        adoption_reply(&mut root, attempt, outcome);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let words = f::main_text(view.tree());
            if confirmed {
                contains(&words, "work/hello is in Shop");
                contains(&words, "temper can change its code now.");
                absent(&words, "CI passed");
            } else {
                contains(&words, "It is not known whether work/hello was adopted.");
                absent(&words, "is in no project yet");
            }
            for role in [Role::Button, Role::Link] {
                assert!(f::find(view.tree(), role, b"Adopt").is_none());
            }
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic nodes and their event bindings")]
#[expect(clippy::too_many_lines, reason = "the repository state matrix also checks every shared forge refusal")]
fn home_repository_states_keep_their_words_and_events() {
    for state in ["offered", "adopting", "refused", "none", "github"] {
        let mut rows = if state == "none" || state == "github" { List::with_capacity(1) } else { forge_rows(false) };
        if state == "github" {
            let mut parts = super::connect_forge::row(
                2,
                w::Kind::Github,
                w::Mode::Managed,
                super::connect_forge::connected(),
                w::Offer::NotOffered,
            );
            parts.installations = List::with_capacity(1);
            parts
                .installations
                .push(w::Installation {
                    id: 1,
                    account: Some(w::Account { id: 73, login: b"octo".as_slice().into() }),
                    suspended: false,
                    stray: false,
                })
                .unwrap();
            rows.push(parts).unwrap();
        }
        let (mut root, _) = home_root(rows, false, false);
        if state == "adopting" || state == "refused" {
            adopting(&mut root, if state == "refused" { Some(w::ForgeReason::HomeHeld) } else { None });
        }
        for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
            let words = f::main_text(view.tree());
            absent(&words, "Shop has no repository yet.");
            if state == "adopting" {
                contains(&words, "Adopting work/hello into Shop");
                contains(&words, "temper can change its code once it is in.");
                assert!(!main_nodes(view.tree()).iter().any(|node| node.name.as_deref() == Some(b"Adopt")));
            } else if state == "offered" || state == "refused" {
                contains(&words, "work/hello, made on your Forgejo at set up, is in no project yet.");
                assert_action(&mut view, Role::Button, b"Adopt", d::pages::Act::AdoptFirst);
                if state == "refused" {
                    let mut b = skein_ui::Builder::new(&f::tree_limits());
                    crate::forge::page::outcome(
                        &mut b,
                        (b"work", b"hello", b"temper/", b"3"),
                        &d::forge::Answer::ForgeRefused(d::forge::Reason::HomeHeld),
                        &f::words(),
                        512,
                    );
                    let expected = f::text(&b.finish());
                    assert!(skein_lib::bytes::find(&words, &expected).is_some());
                }
            } else {
                contains(
                    &words,
                    if state == "github" {
                        "temper’s App reaches its repositories on octo."
                    } else {
                        "Until one is in, temper talks and plans but changes no code."
                    },
                );
                assert_action(
                    &mut view,
                    Role::Link,
                    b"Adopt",
                    d::pages::Act::Go { address: Address::Adopt { project: f::PROJECT } },
                );
            }
            assert_action(
                &mut view,
                Role::Button,
                b"New chat",
                d::pages::Act::OpenNewChatSheet { project: f::PROJECT },
            );
            assert!(
                !main_nodes(view.tree())
                    .iter()
                    .any(|node| node.role == Role::Link && node.name.as_deref() == Some(b"New chat"))
            );
        }
        let terminal = printed(&f::page_view(&root));
        contains(&terminal, if state == "adopting" { "Adopting work/hello into Shop" } else { "Adopt a repository" });
    }
    for (wire_reason, reason) in [
        (w::ForgeReason::NoSuchForge, d::forge::Reason::NoSuchForge),
        (w::ForgeReason::NotFound, d::forge::Reason::NotFound),
        (w::ForgeReason::NoAccess, d::forge::Reason::NoAccess),
        (w::ForgeReason::Refused, d::forge::Reason::Refused),
        (w::ForgeReason::AnotherProject, d::forge::Reason::AnotherProject),
        (w::ForgeReason::HomeHeld, d::forge::Reason::HomeHeld),
        (w::ForgeReason::PrefixOccupied, d::forge::Reason::PrefixOccupied),
        (w::ForgeReason::InFlight, d::forge::Reason::InFlight),
        (w::ForgeReason::TooLarge, d::forge::Reason::TooLarge),
        (w::ForgeReason::Unreachable, d::forge::Reason::Unreachable),
        (w::ForgeReason::InvalidAnswer, d::forge::Reason::InvalidAnswer),
    ] {
        let (mut root, _) = home_root(forge_rows(false), false, false);
        adopting(&mut root, Some(wire_reason));
        let mut b = skein_ui::Builder::new(&f::tree_limits());
        crate::forge::page::outcome(
            &mut b,
            (b"work", b"hello", b"temper/", b"3"),
            &d::forge::Answer::ForgeRefused(reason),
            &f::words(),
            512,
        );
        let expected = f::text(&b.finish());
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            assert!(skein_lib::bytes::find(&f::main_text(view.tree()), &expected).is_some());
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic nodes and their event bindings")]
fn home_outline_matches_the_requested_main_and_terminal_lines_join() {
    let (mut root, accounts) = home_root(forge_rows(true), false, false);
    super::accounts::deliver(
        &mut root,
        accounts,
        super::accounts::card_document(b"openai", b"", c::AccountKind::SignIn),
    );
    let mut view = f::view_of(f::browser_words());
    let mut sign_in = crate::forge_sign_in::Forges::new();
    sign_in.read("3 forgejo http://forge.example:3000 owned");
    view.forge_sign_in(sign_in);
    f::build(&mut view, &root);
    let tree = view.tree();
    let main = main_nodes(tree);
    assert_eq!(main[0].styles.as_slice(), &[crate::look::MAIN, crate::look::HOME]);
    let top = children(main);
    assert_eq!(top.len(), 2);
    for (node, (style, role)) in
        top.iter().zip([(crate::look::HOME_INTRO, Role::Slot), (crate::look::HOME_BEGIN, Role::Region)])
    {
        assert_eq!(node.styles.as_slice(), &[style]);
        assert_eq!(node.role, role);
    }
    let intro = children(subtree(tree, top[0].id));
    assert_eq!(intro.len(), 3);
    for (node, role) in intro.iter().zip([Role::Paragraph, Role::Heading { level: 1 }, Role::Slot]) {
        assert_eq!(node.role, role);
    }
    assert_eq!(intro[0].styles.as_slice(), &[crate::look::HOME_KICKER]);
    assert_eq!(intro[2].styles.as_slice(), &[crate::look::HOME_LEDES]);
    contains(
        &f::node_text(tree, tree.nodes().iter().position(|node| node.id == intro[2].id).unwrap()),
        "Your agents run on your ChatGPT plan, and Forgejo on this machine.",
    );
    let begin = children(subtree(tree, top[1].id));
    assert_eq!(begin.len(), 3);
    assert_eq!(begin[0].styles.as_slice(), &[crate::look::HOME_HEAD]);
    let head = children(subtree(tree, begin[0].id));
    assert_eq!(head.len(), 3);
    assert_eq!((head[0].role, head[0].name.as_deref()), (Role::Heading { level: 2 }, Some(b"To begin".as_slice())));
    assert_eq!(head[1].role, Role::Text);
    assert_eq!(f::nodes_text(subtree(tree, head[1].id)).as_ref(), b"Optional");
    assert_eq!(head[1].styles.as_slice(), &[crate::look::HOME_TAG]);
    assert_eq!((head[2].role, head[2].name.as_deref()), (Role::Button, Some(b"Skip".as_slice())));
    assert_eq!(head[2].styles.as_slice(), &[crate::look::HOME_SKIP]);
    assert_eq!(begin[1].styles.as_slice(), &[crate::look::HOME_NOTE]);
    assert_eq!(begin[2].role, Role::List);
    assert_eq!(begin[2].styles.as_slice(), &[crate::look::HOME_STEPS]);
    let steps = children(subtree(tree, begin[2].id));
    assert_eq!(steps.len(), 2);
    for (step, done) in steps.iter().zip([true, false]) {
        assert_eq!(step.role, Role::Item);
        assert!(step.styles.as_slice().contains(&crate::look::HOME_STEP));
        assert_eq!(step.styles.as_slice().contains(&crate::look::HOME_DONE), done);
        let parts = children(subtree(tree, step.id));
        assert_eq!(parts[0].role, Role::Heading { level: 3 });
        assert_eq!(parts[1].role, Role::Paragraph);
        assert_eq!(parts.len(), if done { 2 } else { 3 });
        if !done {
            assert_eq!(parts[2].styles.as_slice(), &[crate::look::HOME_ACTS]);
        }
    }
    assert_eq!(children(subtree(tree, steps[0].id))[0].name.as_deref(), Some(b"work/hello is in Shop".as_slice()));
    assert_eq!(children(subtree(tree, steps[1].id))[0].name.as_deref(), Some(b"Start a chat".as_slice()));
    assert_action(&mut view, Role::Button, b"Skip", d::pages::Act::SkipToBegin);
    let mut terminal = f::view();
    let mut sign_in = crate::forge_sign_in::Forges::new();
    sign_in.read("3 forgejo http://forge.example:3000 owned");
    terminal.forge_sign_in(sign_in);
    f::build(&mut terminal, &root);
    let printed = printed(&terminal);
    contains(&printed, "To begin");
    contains(&printed, "Optional Skip\n");
    contains(&printed, "2. Start a chat");
    contains(&printed, "1. Done. work/hello is in Shop");
    absent(&printed, "3. ");
    absent(&printed, "Connected");
    absent(&printed, "Change model");
}

#[test]
fn home_kicker_tracks_the_current_day_and_minute() {
    let (root, _) = home_root(List::with_capacity(0), false, false);
    let mut view = f::browser_page_view(&root);
    let kicker = styled(view.tree(), crate::look::HOME_KICKER).name.as_deref().unwrap();
    contains(kicker, "Thursday,");
    contains(kicker, "00:00");
    absent(kicker, "Shop");
    assert_eq!(view.next_change(), Some(skein_lib::Wall::from_nanos(60_000_000_000)));
    crate::build(&mut view, &root, skein_lib::Wall::from_nanos(60_000_000_000), &mut Queue::uncapped());
    contains(styled(view.tree(), crate::look::HOME_KICKER).name.as_deref().unwrap(), "00:01");
}

#[test]
fn home_offers_adoption_after_an_empty_or_ended_forges_watch() {
    for ended in [false, true] {
        let (mut root, _, _, _, _, watch) = f::root_at_with_forges(
            Address::Home { project: f::PROJECT },
            &f::domain_limits(),
            b"Shop",
            None,
            None,
            None,
        );
        if ended {
            drive(
                &mut root,
                d::Event::Client {
                    event: jig_client::Event::Up {
                        up: jig_client::Up::WatchEnded {
                            watch: watch.expect("forges watch"),
                            end: c::WatchEnd::NotAllowed,
                        },
                    },
                },
            );
        }
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let text = f::main_text(view.tree());
            contains(&text, "To begin");
            contains(&text, "Adopt a repository");
            contains(&text, "Until one is in, temper talks and plans but changes no code.");
            absent(&text, "Shop has no repository yet.");
            absent(&text, "connected as");
        }
    }
}

// One featured need plus six others proves Home's five-row limit on both sides.
const QUESTIONS: [c::ObjectKey; 7] = [
    c::ObjectKey::Question { task: f::INBOX_TASK, message: 1 },
    c::ObjectKey::Question { task: f::INBOX_TASK, message: 2 },
    c::ObjectKey::Question { task: f::INBOX_TASK, message: 3 },
    c::ObjectKey::Question { task: f::INBOX_TASK, message: 4 },
    c::ObjectKey::Question { task: f::INBOX_TASK, message: 5 },
    c::ObjectKey::Question { task: f::INBOX_TASK, message: 6 },
    c::ObjectKey::Question { task: f::INBOX_TASK, message: 7 },
];
fn everyday(beginning: bool, objects: &[c::ObjectKey], delivered: bool) -> d::Domain {
    home_with_needs(forge_rows(true), true, !beginning, Some(NeedsFixture { objects, delivered, decided: true })).0
}
fn timed_view(root: &d::Domain, browser: bool) -> crate::View {
    let mut view = f::view_of(if browser { f::browser_words() } else { f::words() });
    crate::build(&mut view, root, FOUR_MINUTES, &mut Queue::uncapped());
    view
}
// Six rows is one beyond Home's five-row cap; a seventh can be an ended chat.
const CHAT_TITLES: [&[u8]; 7] = [b"README", b"Rust", b"Repository", b"Tests", b"Docs", b"Checks", b"Release"];
fn chat_fixture(live: usize, ended: usize, more: bool, after: bool) -> ChatFixture {
    let mut live_rows = List::with_capacity(u32::try_from(live).unwrap());
    let mut closed_rows = List::with_capacity(u32::try_from(ended).unwrap());
    for (index, title) in CHAT_TITLES.iter().take(live.checked_add(ended).unwrap()).enumerate() {
        let mut row = super::chats::line();
        row.chip.task = row.chip.task.checked_add(u64::try_from(index).unwrap()).unwrap();
        row.chip.title = f::task::document_words(title);
        if index == 0 {
            row.waits_on = c::WaitsOn::Party {
                whom: c::Whom::Person(73),
                entries: 1,
                task: row.chip.task,
                kind: c::WaitedFor::Question,
            };
        }
        if index < live {
            live_rows.push(row).unwrap();
        } else {
            row.ended_at = Some(skein_lib::Wall::from_nanos(180_000_000_000));
            closed_rows.push(row).unwrap();
        }
    }
    ChatFixture {
        live: c::Tasks { live_tail: if more { Some([1; 32]) } else { None }, rows: live_rows, more, ended_mark: 0 },
        ended: c::TaskPage {
            ended_mark: 0,
            live: List::with_capacity(0),
            live_after: None,
            ended: c::EndedGroup::Rows {
                rows: closed_rows,
                after: if after { Some(c::Cursor::new(b"next".as_slice().into(), 32).unwrap()) } else { None },
                cut: false,
            },
        },
    }
}
fn home_chats(chats: ChatFixture) -> d::Domain {
    home_documents(
        forge_rows(true),
        true,
        true,
        Some(NeedsFixture { objects: &[], delivered: true, decided: true }),
        Some(chats),
    )
    .0
}
#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "the view scenario constructs long titles and inspects semantic nodes"
)]
fn home_chat_rows_cut_titles_in_the_text_and_link_name() {
    let long = "abcd ".repeat(20).trim_end().to_owned();
    let cut = format!("{}…", vec!["abcd"; 16].join(" "));
    let mut chats = chat_fixture(1, 0, false, false);
    chats.live.rows.get_mut(0).unwrap().chip.title = f::needs::words(&long);
    let root = home_chats(chats);
    for browser in [false, true] {
        let mut view = timed_view(&root, browser);
        let name = format!("{cut}, waiting on you, 4 min");
        let link = main_find(view.tree(), Role::Link, name.as_bytes());
        assert!(f::nodes_text(subtree(view.tree(), link)).starts_with(cut.as_bytes()));
        absent(&f::main_text(view.tree()), &long);
        assert_eq!(
            crate::act(&mut view, link, Act::Press),
            Some(d::Action::Pages(d::pages::Act::Go { address: Address::Chat { task: 9 } }))
        );
    }
}

#[test]
fn ask_line_reads_back_types_and_sends_on_both_homes() {
    for address in [Address::Home { project: f::PROJECT }, Address::AllHome] {
        for words in [b"".as_slice(), b"What landed?"] {
            let mut root = everyday(false, &[], true);
            if address == Address::AllHome {
                drive(
                    &mut root,
                    d::Event::Act { action: d::Action::Pages(d::pages::Act::Go { address: address.clone() }) },
                );
            }
            let mut view = f::browser_page_view(&root);
            let field = f::find(view.tree(), Role::TextField, b"Ask temper").unwrap();
            let action = crate::act(&mut view, field, Act::Input { value: words.into() }).unwrap();
            assert_eq!(action, d::Action::Pages(d::pages::Act::AskLine { words: words.into() }));
            drive(&mut root, d::Event::Act { action });
            let mut view = f::browser_page_view(&root);
            let field = f::find(view.tree(), Role::TextField, b"Ask temper").unwrap();
            assert_eq!(view.tree().find(field).unwrap().value.as_ref().unwrap().text.as_ref(), words);
            let ask = d::Action::Pages(d::pages::Act::AskWith { words: words.into() });
            assert_eq!(crate::act(&mut view, field, Act::Submit), Some(ask.clone()));
            assert_action(&mut view, Role::Button, b"Ask", d::pages::Act::AskWith { words: words.into() });
            assert!(f::find(f::page_view(&root).tree(), Role::TextField, b"Ask temper").is_none());
            let parts = children(main_nodes(view.tree()));
            assert!(parts.last().unwrap().styles.as_slice().contains(&crate::look::ASK_LINE));
        }
    }
    let root = everyday(true, &[], true);
    assert!(f::find(f::browser_page_view(&root).tree(), Role::TextField, b"Ask temper").is_none());
}

#[test]
fn home_notes_name_where_the_remaining_steps_stay() {
    for (repository, chat, note) in [
        (false, false, "Two steps left. Skip them if you like; New chat stays in the rail."),
        (true, false, "One step left. Skip it if you like; New chat stays in the rail."),
        (false, true, "One step left. Skip it if you like; New chat stays in the rail."),
    ] {
        let (root, _) = home_root(forge_rows(repository), false, chat);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let node = styled(view.tree(), crate::look::HOME_NOTE);
            assert_eq!(node.role, Role::Paragraph);
            assert_eq!(node.name.as_deref(), Some(note.as_bytes()));
        }
    }
}

#[test]
fn home_waits_for_dismissals_but_not_ways_before_the_card() {
    for (dismissed, ways) in [(None, true), (Some(&[][..]), false)] {
        let (root, _) = home_documents_with_reads(forge_rows(true), false, false, None, None, dismissed, ways);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let text = f::main_text(view.tree());
            if dismissed.is_some() {
                contains(&text, "To begin");
                contains(&text, "Shop is ready.");
            } else {
                absent(&text, "To begin");
                absent(&text, "Shop is ready.");
            }
        }
    }
}

#[test]
fn home_skipped_project_draws_the_everyday_intro() {
    let (root, _) = home_documents_with_reads(
        forge_rows(true),
        false,
        false,
        Some(NeedsFixture { objects: &[], delivered: true, decided: true }),
        None,
        Some(&[f::PROJECT]),
        true,
    );
    for (browser, view) in [(false, f::page_view(&root)), (true, f::browser_page_view(&root))] {
        let text = f::main_text(view.tree());
        absent(&text, "To begin");
        absent(&text, "Shop is ready.");
        assert_hidden_home_switch(&view, browser);
        absent(&text, "Connected");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic nodes and request attempts")]
fn home_skip_hides_the_card_and_refusal_offers_retry() {
    let (mut root, _) = home_root(forge_rows(true), false, false);
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        assert_action(&mut view, Role::Button, b"Skip", d::pages::Act::SkipToBegin);
    }
    let mut out = drive(&mut root, d::Event::Act { action: d::Action::Pages(d::pages::Act::SkipToBegin) });
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        absent(&f::main_text(view.tree()), "To begin");
    }
    let mut stored = drive(&mut root, d::Event::Client { event: jig_client::Event::Stored });
    while let Some(request) = stored.pop() {
        out.push(request);
    }
    let attempt = out
        .iter()
        .find_map(|request| match request {
            d::Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { attempt, .. } },
            } => Some(*attempt),
            d::Request::Client { .. }
            | d::Request::Unlinked { .. }
            | d::Request::Show { .. }
            | d::Request::Leave { .. }
            | d::Request::SignOut
            | d::Request::Dropped { .. }
            | d::Request::Screen { .. }
            | d::Request::KeepLook { .. }
            | d::Request::Pick { .. }
            | d::Request::Save { .. }
            | d::Request::KeepSignIn { .. }
            | d::Request::Tab { .. }
            | d::Request::Copy { .. }
            | d::Request::Push(_)
            | d::Request::Fact { .. } => None,
        })
        .expect("Skip request");
    drive(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    answer: Some(jig_client::Answered::Jig(c::Answer::Refused {
                        refusal: c::Refusal::NotOffered,
                        at: None,
                    })),
                    why: None,
                },
            },
        },
    );
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        let begin = styled(view.tree(), crate::look::HOME_BEGIN);
        let parts = children(subtree(view.tree(), begin.id));
        assert_eq!(parts[1].styles.as_slice(), &[crate::look::HOME_NOTE]);
        assert_eq!(parts[2].role, Role::Alert);
        assert_eq!(parts[2].name.as_deref(), Some(b"temper couldn't keep that. Try Skip again.".as_slice()));
        assert_action(&mut view, Role::Button, b"Skip", d::pages::Act::SkipToBegin);
    }
}

fn home_accounts_document(holdings: &[(&[u8], c::AccountKind, bool)]) -> c::Accounts {
    let mut doc = super::accounts::document(0);
    doc.accounts = List::with_capacity(u32::try_from(holdings.len()).expect("fixture count"));
    for (index, (provider, kind, usable)) in holdings.iter().enumerate() {
        let mut row =
            super::accounts::card_document(provider, b"", *kind).accounts.get(0).expect("fixture row").clone();
        row.number = u32::try_from(index).expect("fixture index").checked_add(1).expect("fixture number");
        row.sources.get_mut(0).expect("fixture source").usable = *usable;
        doc.accounts.push(row).expect("fixture rows fit");
    }
    doc
}

#[test]
fn home_more_accounts_names_usable_holdings() {
    use c::AccountKind::{Key, Program, SignIn};
    type Holding = (&'static [u8], c::AccountKind, bool);
    let cases: &[(&[Holding], &str)] = &[
        (&[], "Add another account"),
        (&[(b"openai", SignIn, true)], "Add Claude or another plan"),
        (&[(b"anthropic", Program, true)], "Add ChatGPT or another plan"),
        (&[(b"openai", SignIn, true), (b"anthropic", Program, true)], "Add another account"),
        (&[(b"openai", Key, true)], "Add another account"),
        (&[(b"anthropic", Key, true)], "Add another account"),
        (&[(b"openai", SignIn, false), (b"anthropic", Program, false)], "Add another account"),
        (&[(b"openai", SignIn, true), (b"anthropic", Program, false)], "Add Claude or another plan"),
        (&[(b"openai", SignIn, false), (b"anthropic", Program, true)], "Add ChatGPT or another plan"),
        (&[(b"openai", SignIn, true), (b"openai", SignIn, true)], "Add Claude or another plan"),
        (&[(b"anthropic", Program, true), (b"anthropic", Program, true)], "Add ChatGPT or another plan"),
        (&[(b"custom", SignIn, true)], "Add another account"),
        (&[(b"openai", SignIn, true), (b"custom", Program, true)], "Add another account"),
        (&[(b"anthropic", Program, true), (b"openai", Key, true)], "Add another account"),
        (&[(b"openai", SignIn, true), (b"openai", Key, true)], "Add another account"),
    ];
    for (holdings, label) in cases {
        let (mut root, watch) = home_root(forge_rows(true), false, false);
        super::accounts::deliver(&mut root, watch, home_accounts_document(holdings));
        for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
            let wrapper = styled(view.tree(), crate::look::HOME_LEDES);
            let parts = children(subtree(view.tree(), wrapper.id));
            let link = parts.last().expect("Accounts link");
            assert_eq!(link.role, Role::Link);
            assert_eq!(link.name.as_deref(), Some(label.as_bytes()), "{holdings:?}");
            let id = link.id;
            assert_eq!(
                crate::href(&mut view, id, root.pages().me(root.client())).as_deref(),
                Some(b"/accounts".as_slice())
            );
            assert_eq!(
                crate::act(&mut view, id, Act::Press),
                Some(d::Action::Pages(d::pages::Act::Go { address: Address::Accounts }))
            );
        }
    }
}

#[test]
fn home_more_accounts_reads_every_source_and_ignores_playground() {
    let (mut root, watch) = home_root(forge_rows(true), false, false);
    let mut doc = home_accounts_document(&[(b"openai", c::AccountKind::SignIn, true)]);
    let row = doc.accounts.get_mut(0).expect("account");
    let mut key = row.sources.get(0).expect("source").clone();
    row.sources = List::with_capacity(2);
    row.sources.push(key.clone()).expect("plan source");
    key.kind = c::AccountKind::Key;
    key.number = 2;
    row.sources.push(key).expect("key source");
    super::accounts::deliver(&mut root, watch, doc);
    main_find(f::page_view(&root).tree(), Role::Link, b"Add another account");

    let (mut root, _, _, _, watch) = f::root_at_with_playground(
        Address::Home { project: f::PROJECT },
        &f::domain_limits(),
        b"Shop",
        Some((f::PROJECT, true)),
    );
    let playground = root.forge().playground_provider().expect("playground provider");
    let mut doc = home_accounts_document(&[
        (b"openai", c::AccountKind::SignIn, true),
        (b"anthropic", c::AccountKind::Program, true),
    ]);
    doc.accounts.get_mut(0).expect("playground row").provider = Some(playground);
    doc.accounts.get_mut(1).expect("real row").provider = Some(playground.checked_add(1).expect("provider"));
    super::accounts::deliver(&mut root, watch.expect("accounts watch"), doc);
    assert_eq!(crate::common::accounts::home_accounts(&root), (false, crate::words::Word::HomeAddChatGpt));
}

#[test]
fn home_lede_joins_only_the_facts_it_holds() {
    use c::AccountKind::{Key, Program, SignIn};
    for (holdings, start) in [
        (&[][..], ""),
        (&[(b"openai".as_slice(), SignIn, true)][..], "Your agents run on your ChatGPT plan"),
        (&[(b"anthropic".as_slice(), Program, true)][..], "Your agents run on your Claude subscription"),
        (&[(b"openai".as_slice(), Key, true)][..], "Your agents run on an API key"),
        (&[(b"anthropic".as_slice(), Key, true)][..], "Your agents run on an API key"),
        (&[(b"openai".as_slice(), Key, false)][..], ""),
    ] {
        for forge in ["here", "remote", "none", "disconnected", "fake"] {
            let mut rows = forge_rows(true);
            let mut parts = rows.get(0).expect("forge row").clone();
            match forge {
                "remote" => parts.mode = w::Mode::Managed,
                "disconnected" => parts.connection = w::Connection::NotConnected,
                "fake" => parts.mode = w::Mode::Fake,
                _ => {}
            }
            *rows.get_mut(0).expect("forge row") = parts;
            if forge == "none" {
                rows = List::with_capacity(0);
            }
            let end = match (forge, start.is_empty()) {
                ("here", false) => ", and Forgejo on this machine",
                ("here", true) => "Forgejo runs on this machine",
                ("remote", false) => ", and Forgejo holds your code",
                ("remote", true) => "Forgejo holds your code",
                _ => "",
            };
            let expected: Box<[u8]> = if start.is_empty() && end.is_empty() {
                Box::default()
            } else {
                crate::accounts::words::join(&[start.as_bytes(), end.as_bytes(), b"."])
            };
            let (mut root, watch) = home_root(rows, false, false);
            super::accounts::deliver(&mut root, watch, home_accounts_document(holdings));
            for view in [f::page_view(&root), f::browser_page_view(&root)] {
                let wrapper = styled(view.tree(), crate::look::HOME_LEDES);
                let parts = children(subtree(view.tree(), wrapper.id));
                assert_eq!(parts.len(), if expected.is_empty() { 1 } else { 2 });
                if !expected.is_empty() {
                    assert_eq!(parts[0].role, Role::Paragraph);
                    assert_eq!(parts[0].styles.as_slice(), &[crate::look::HOME_LEDE]);
                    assert_eq!(parts[0].name.as_deref(), Some(expected.as_ref()), "{forge} {holdings:?}");
                }
            }
        }
    }
}

#[test]
fn home_accounts_follow_the_lede_in_the_tree_and_terminal() {
    let (mut root, watch) = home_root(forge_rows(true), false, false);
    super::accounts::deliver(&mut root, watch, home_accounts_document(&[(b"openai", c::AccountKind::SignIn, true)]));
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        assert_eq!(crate::look::NAMES.style(crate::look::HOME_LEDES), Some(b"temper-home-ledes".as_slice()));
        let wrapper = styled(view.tree(), crate::look::HOME_LEDES);
        assert_eq!(wrapper.role, Role::Slot);
        let parts = children(subtree(view.tree(), wrapper.id));
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].role, Role::Paragraph);
        assert_eq!(parts[1].role, Role::Link);
        let id = parts[1].id;
        let (node, act) =
            f::terminal_command(view.tree(), &view.limits().tree, id, b"Add Claude or another plan", b"Shop is ready.");
        assert_eq!(
            crate::act(&mut view, node, act),
            Some(d::Action::Pages(d::pages::Act::Go { address: Address::Accounts }))
        );
    }
    let print = printed(&f::page_view(&root));
    let lede = skein_lib::bytes::find(&print, b"Your agents run on your ChatGPT plan, and Forgejo on this machine.")
        .expect("lede");
    let link = skein_lib::bytes::find(&print, b"Add Claude or another plan").expect("link");
    let begin = skein_lib::bytes::find(&print, b"To begin:").expect("card");
    assert!(lede < link && link < begin);
    drive(&mut root, d::Event::Act { action: d::Action::Pages(d::pages::Act::SkipToBegin) });
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        for node in main_nodes(view.tree()) {
            assert!(!node.styles.as_slice().contains(&crate::look::HOME_LEDES));
        }
        absent(&f::main_text(view.tree()), "Add Claude or another plan");
    }
}

#[test]
fn settings_ask_link_opens_the_delivered_asking_chat_in_both_shells() {
    let (mut root, me_watch, _) = f::root_at(Address::Accounts, &f::domain_limits());
    let template = f::chat::messaging_root();
    let me = f::asking_me(template.pages().me(template.client()).expect("me").clone());
    f::deliver_me(&mut root, me_watch, me);
    // Open Settings after its offered templates answer, observing the watch it owns.
    drive(&mut root, d::Event::Went { place: d::Place::Address(Address::Accounts) });
    let out = drive(&mut root, d::Event::Went { place: d::Place::Address(Address::Settings { project: f::PROJECT }) });
    let mut live = None;
    for request in &out {
        if let d::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        jig_client::Down::Open {
                            watch,
                            subject: jig_client::Watchable::Jig(c::Subject::Tasks { query, .. }),
                            ..
                        },
                },
        } = request
            && query.label != Some(3)
        {
            live = Some(*watch);
        }
    }
    let mut row = super::chats::line();
    row.chip.executor = c::ChipExecutor::Agent { charter: 37, scope: None, kind: None };
    let task = row.chip.task;
    let mut rows = List::with_capacity(1);
    rows.push(row).expect("one asking chat");
    deliver(
        &mut root,
        live.expect("Settings watches chats"),
        c::Delivery::Tasks(Box::new(c::Tasks { live_tail: None, ended_mark: 0, rows, more: false })),
    );
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        let mut links = List::uncapped();
        for node in view.tree().nodes() {
            if node.role == Role::Link && node.name.as_deref() == Some(b"Ask temper") {
                links.push(node.id).unwrap();
            }
        }
        assert!(!links.is_empty(), "the rail links to Ask temper");
        assert!(f::find(view.tree(), Role::MenuItem, b"Ask temper").is_none());
        for &link in &links {
            assert_eq!(
                crate::href(&mut view, link, root.pages().me(root.client())).as_deref(),
                Some(b"/chats/9".as_slice())
            );
            assert_eq!(
                crate::act(&mut view, link, Act::Press),
                Some(d::Action::Pages(d::pages::Act::Go { address: Address::Chat { task } }))
            );
        }
        let text = f::main_text(view.tree());
        assert!(skein_lib::bytes::find(&text, b"Hello").is_none(), "the watched row is not drawn on Settings");
    }
}

// Four epoch days leave room for the table's three-day previous sitting.

const MOVED_118_MINUTES_AGO: u64 = STATUS_NOW - 118 * STATUS_MINUTE;
const CHAT_SENTENCE: &str = "A chat suits one change.";

fn status_home(parts: w::ProjectStatus, answered: bool, beginning: bool, goals: bool) -> d::Domain {
    status_home_with_changes(parts, answered, beginning, goals, None)
}

fn status_home_with_changes(
    parts: w::ProjectStatus,
    answered: bool,
    beginning: bool,
    goals: bool,
    changes: Option<w::ChangesPanel>,
) -> d::Domain {
    let fixture = StatusFixture {
        document: Some(parts),
        changes,
        answered,
        goals,
        shown: goals,
        goal_rows: None,
        decisions: None,
    };
    home_documents_with_status(
        forge_rows(true),
        !beginning,
        !beginning,
        Some(NeedsFixture { objects: &[], delivered: true, decided: true }),
        None,
        Some(&[]),
        true,
        Some(&fixture),
    )
    .0
}
fn status_view(root: &d::Domain, browser: bool) -> crate::View {
    home_view_at(root, browser, skein_lib::Wall::from_nanos(STATUS_NOW))
}
fn kicker(root: &d::Domain, browser: bool) -> Box<[u8]> {
    let view = status_view(root, browser);
    styled(view.tree(), crate::look::HOME_KICKER).name.clone().unwrap()
}
#[test]
fn the_top_line_says_when_the_sitting_ended() {
    // The fractional spans prove the displayed unit is rounded down.
    for (seconds, expected) in [
        (61, "Monday, 00:00 · your last sitting ended a minute ago"),
        (179, "Monday, 00:00 · your last sitting ended 2 minutes ago"),
        (3601, "Monday, 00:00 · your last sitting ended an hour ago"),
        (35_999, "Monday, 00:00 · your last sitting ended 9 hours ago"),
        (86_401, "Monday, 00:00 · your last sitting ended a day ago"),
        (259_201, "Monday, 00:00 · your last sitting ended 3 days ago"),
    ] {
        let mut parts = status_parts();
        parts.previous = Some(STATUS_NOW - seconds * 1_000_000_000);
        let root = status_home(parts, true, false, false);
        for browser in [false, true] {
            assert_eq!(kicker(&root, browser).as_ref(), expected.as_bytes());
            contains(&printed(&status_view(&root, browser)), expected);
        }
    }
}
#[test]
fn no_previous_says_nothing() {
    let mut parts = status_parts();
    parts.previous = None;
    let root = status_home(parts, true, false, false);
    for browser in [false, true] {
        assert_eq!(kicker(&root, browser).as_ref(), "Monday, 00:00".as_bytes());
    }
}
#[test]
fn under_a_minute_says_nothing() {
    for seconds in [0, 59, 60] {
        let mut parts = status_parts();
        parts.previous = Some(STATUS_NOW - seconds * 1_000_000_000);
        let root = status_home(parts, true, false, false);
        for browser in [false, true] {
            absent(&kicker(&root, browser), "you last looked");
        }
    }
}
#[test]
fn the_headline_counts_what_landed() {
    for (landed, seen, main, seen_main, headline) in [
        (5, 0, 0, 0, "Nothing has landed yet."),
        (9, 2, 3, 3, "The last piece of work landed 3 hours ago."),
        (9, 2, 3, 2, "One piece of work landed since your last sitting."),
        (9, 2, 3, 1, "Two pieces of work landed since your last sitting."),
        (15, 2, 12, 2, "10 pieces of work landed since your last sitting."),
    ] {
        let mut parts = status_parts();
        parts.landed = landed;
        parts.seen = seen;
        parts.main = main;
        parts.seen_main = seen_main;
        parts.last_landed = Some(STATUS_NOW - STATUS_MINUTE);
        parts.last_main = if main == 0 { None } else { Some(STATUS_NOW - 180 * STATUS_MINUTE) };
        parts.writing = true; // Keep Brief even when nothing landed this sitting.
        let root = status_home(parts, true, false, false);
        for browser in [false, true] {
            let view = status_view(&root, browser);
            main_find(view.tree(), Role::Heading { level: 1 }, headline.as_bytes());
            contains(&printed(&view), headline);
        }
    }
}
fn assert_hidden_home_switch(view: &crate::View, browser: bool) {
    use crate::look;
    let tree = view.tree();
    let top = children(subtree(tree, styled(tree, look::HOME_TOP_LINE).id));
    if browser {
        assert_eq!(top.len(), 2);
        let placeholder = top[1];
        assert_eq!(placeholder.role, Role::Slot);
        assert!(placeholder.styles.as_slice().contains(&look::HOME_SWITCH));
        assert!(placeholder.styles.as_slice().contains(&look::HOME_HIDDEN));
        assert_eq!(placeholder.size, 1, "no children in the switch's well");
        assert!(placeholder.name.is_none() && placeholder.text.is_empty() && placeholder.binding.is_none());
    } else {
        assert_eq!(top.len(), 1, "no terminal slot for the switch");
    }
    for button in [b"Brief".as_slice(), b"Dashboard", b"Refresh"] {
        assert!(f::find(tree, Role::Button, button).is_none());
    }
}

fn waiting_for_status(root: &d::Domain) {
    for browser in [false, true] {
        let view = status_view(root, browser);
        assert_hidden_home_switch(&view, browser);
        let text = f::main_text(view.tree());
        absent(&text, "you last looked");
        absent(&text, "Landing:");
        for node in main_nodes(view.tree()) {
            assert_ne!(node.role, Role::Heading { level: 1 });
        }
    }
}
#[test]
fn home_draws_the_first_sitting_before_or_after_the_look_answers() {
    use f::home::{answer_status_look, deliver_status, home_status_entry};
    let (mut root, watch, attempt) = home_status_entry();
    waiting_for_status(&root);
    let mut status = status_parts();
    deliver_status(&mut root, watch, &status);
    let first = home_drawings(&root);
    for text in &first {
        contains(text, "your last sitting ended 9 hours ago");
        contains(text, "Two pieces of work landed since your last sitting.");
        contains(text, "Landing: main last moved 6 min ago · nothing on the way");
    }

    let (mut answered, second_watch, second_attempt) = home_status_entry();
    answer_status_look(&mut answered, second_attempt);
    waiting_for_status(&answered);
    deliver_status(&mut answered, second_watch, &status);
    same_home_drawings(&answered, &first, "answer before the delivery");

    answer_status_look(&mut root, attempt);
    same_home_drawings(&root, &first, "answer after the delivery");
    status.previous = Some(STATUS_NOW);
    status.seen = status.landed;
    status.seen_main = status.main;
    deliver_status(&mut root, watch, &status);
    same_home_drawings(&root, &first, "only the sitting in the document moved");

    status.main += 1;
    status.last_main = Some(STATUS_NOW - STATUS_MINUTE);
    deliver_status(&mut root, watch, &status);
    for text in home_drawings(&root) {
        contains(&text, "Three pieces of work landed since your last sitting.");
        contains(&text, "Landing: main last moved a minute ago · nothing on the way");
    }

    // A brief with no main count can only be new by the first sitting's time.
    status.brief = brief_parts(0, BRIEF_LEDE, STATUS_NOW - STATUS_MINUTE).brief;
    deliver_status(&mut root, watch, &status);
    for text in home_drawings(&root) {
        contains(&text, BRIEF_SENTENCE);
        contains(&text, BRIEF_LEDE);
        contains(&text, "Written by the status agent at Sun 23:59");
    }
    for (mut root, watch, end) in [
        (Box::new(root), watch, c::WatchEnd::SubjectEnded),
        (Box::new(answered), second_watch, c::WatchEnd::NotAllowed),
    ] {
        drive(
            &mut root,
            d::Event::Client { event: jig_client::Event::Up { up: jig_client::Up::WatchEnded { watch, end } } },
        );
        waiting_for_status(&root);
    }
}

#[test]
fn the_foot_keeps_branch_age_and_red() {
    const WAITING: u32 = 3;
    for (waiting, last, red, branch, expected) in [
        (
            WAITING,
            Some(STATUS_NOW - 6 * STATUS_MINUTE),
            false,
            b"main".as_slice(),
            "Landing: 3 on the way · last landed 6 min ago · Changes",
        ),
        (
            WAITING,
            Some(STATUS_NOW - STATUS_MINUTE),
            false,
            b"main".as_slice(),
            "Landing: 3 on the way · last landed a minute ago · Changes",
        ),
        (
            0,
            Some(STATUS_NOW - 60 * STATUS_MINUTE),
            false,
            b"main".as_slice(),
            "Landing: main last moved 1 h ago · nothing on the way · Changes",
        ),
        (
            0,
            Some(MOVED_118_MINUTES_AGO),
            false,
            b"main".as_slice(),
            "Landing: main last moved 1 h 58 min ago · nothing on the way · Changes",
        ),
        (
            0,
            Some(STATUS_NOW),
            false,
            b"main".as_slice(),
            "Landing: main last moved just now · nothing on the way · Changes",
        ),
        (0, None, false, b"main".as_slice(), "Landing: nothing has landed yet · nothing on the way · Changes"),
        (
            0,
            None,
            true,
            b"main".as_slice(),
            "Landing: nothing has landed yet · nothing on the way · main red · Changes",
        ),
        (0, None, true, b"".as_slice(), "Landing: nothing has landed yet · nothing on the way · landing red · Changes"),
    ] {
        let mut parts = status_parts();
        parts.main = u64::from(last.is_some());
        parts.last_landed = Some(STATUS_NOW - STATUS_MINUTE);
        parts.last_main = last;
        parts.red = red;
        parts.branch = branch.into();
        let panel = w::ChangesPanel {
            queues: List::from_boxed(Box::new([home_queue(w::Way::Turn, waiting)])),
            more: waiting,
            ..f::home::empty_changes()
        };
        let root = status_home_with_changes(parts, true, false, false, Some(panel));
        for browser in [false, true] {
            let view = status_view(&root, browser);
            let foot = home_foot(view.tree());
            assert_eq!(foot.role, Role::Paragraph);
            assert_eq!(foot.styles.as_slice(), &[crate::look::HOME_FACTS]);
            let nodes = subtree(view.tree(), foot.id);
            assert_eq!(f::nodes_text(nodes).as_ref(), expected.as_bytes());
            if red {
                let signal = styled(view.tree(), crate::look::CHANGES_RED);
                assert!(f::nodes_text(subtree(view.tree(), signal.id)).starts_with(" · ".as_bytes()));
            }
            contains(&printed(&view), "Landing:");
        }
    }
}
#[test]
fn the_foot_links_only_to_changes() {
    let root = status_home(status_parts(), true, false, false);
    for browser in [false, true] {
        let mut view = status_view(&root, browser);
        let foot = home_foot(view.tree());
        let mut links = List::with_capacity(1);
        for node in subtree(view.tree(), foot.id) {
            if node.role == Role::Link {
                links.push(node).expect("only one link in the foot");
            }
        }
        let [link] = links.as_slice() else { panic!("the foot has just one link") };
        assert_eq!(link.name.as_deref(), Some(b"Changes".as_slice()));
        let id = link.id;
        assert_eq!(
            crate::href(&mut view, id, root.pages().me(root.client())).as_deref(),
            Some(b"/Shop/changes".as_slice())
        );
        assert_eq!(
            crate::act(&mut view, id, Act::Press),
            Some(d::Action::Pages(d::pages::Act::Go { address: Address::Changes { project: f::PROJECT } })),
        );
    }
}
#[test]
fn no_foot_while_to_begin_shows() {
    for status_agent in [false, true] {
        let root = status_home(w::ProjectStatus { status_agent, ..status_parts() }, true, true, false);
        for browser in [false, true] {
            let view = status_view(&root, browser);
            main_find(view.tree(), Role::Heading { level: 1 }, b"Shop is ready.");
            absent(&f::main_text(view.tree()), "Landing:");
        }
    }
}
#[test]
fn chats_says_its_sentence_with_no_goal() {
    for mut root in
        [Box::new(home_chats(chat_fixture(1, 1, false, false))), Box::new(home_chats(chat_fixture(0, 0, false, false)))]
    {
        drive(&mut root, d::Event::Act { action: d::Action::Pages(d::pages::Act::SkipToBegin) });
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            main_find(view.tree(), Role::Paragraph, CHAT_SENTENCE.as_bytes());
            let region = styled(view.tree(), crate::look::HOME_CHATS);
            let last = children(subtree(view.tree(), region.id)).last().copied().unwrap();
            assert_eq!(last.name.as_deref(), Some(CHAT_SENTENCE.as_bytes()));
            assert_eq!(last.styles.as_slice(), &[crate::look::HOME_FACTS]);
        }
    }
}
#[test]
fn chats_has_no_sentence_with_a_goal() {
    let root = status_home(status_parts(), true, false, true);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        absent(&f::main_text(view.tree()), CHAT_SENTENCE);
    }
}

fn beginning_with_goals() -> d::Domain {
    let fixture = StatusFixture {
        document: Some(status_parts()),
        changes: None,
        answered: true,
        goals: true,
        shown: false,
        goal_rows: None,
        decisions: None,
    };
    home_documents_with_status(
        forge_rows(false),
        false,
        false,
        Some(NeedsFixture {
            objects: &[c::ObjectKey::Question { task: 9, message: 1 }],
            delivered: true,
            decided: true,
        }),
        Some(chat_fixture(1, 0, false, false)),
        Some(&[]),
        true,
        Some(&fixture),
    )
    .0
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "ordinary tests compare navigation subtrees in both shells"
)]
fn to_begin_cuts_the_rail_on_home_and_ask_alone() {
    for (address, skipped, cut) in [
        (Address::Home { project: f::PROJECT }, false, true),
        (Address::Ask { project: f::PROJECT }, false, true),
        (Address::Home { project: f::PROJECT }, true, false),
        (Address::Chats { filter: ChatsFilter::All }, false, false),
        (Address::Chat { task: 9 }, false, false),
    ] {
        let mut root = beginning_with_goals();
        if skipped {
            drive(&mut root, d::Event::Act { action: d::Action::Pages(d::pages::Act::SkipToBegin) });
        }
        let mut out = drive(&mut root, d::Event::Went { place: d::Place::Address(address.clone()) });
        settle_home(&mut root, &mut out, None, Some(&chat_fixture(0, 0, false, false)), None);
        for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
            if address == (Address::Home { project: f::PROJECT }) && !skipped {
                let styles = section_styles(view.tree());
                for style in [crate::look::HOME_NEEDS, crate::look::HOME_CHATS] {
                    assert!(!styles.contains(&style));
                }
                assert!(f::find(view.tree(), Role::Region, b"Where things stand").is_none());
            }
            let nav = styled(view.tree(), crate::look::RAIL_NAV);
            let rows = children(subtree(view.tree(), nav.id));
            let entries: Vec<_> = rows.iter().map(|node| (node.role, node.name.as_deref())).collect();
            let mut expected = vec![(Role::Link, Some(b"Home".as_slice()))];
            if !cut {
                let needs = if address == (Address::Home { project: f::PROJECT }) {
                    b"Needs you 1".as_slice()
                } else {
                    b"Needs you".as_slice()
                };
                expected.push((Role::Link, Some(needs)));
                expected.push((Role::Link, Some(b"Work".as_slice())));
                expected.push((Role::Link, Some(b"Chats".as_slice())));
            }
            expected.extend([
                (Role::Link, Some(b"Ask temper".as_slice())),
                (Role::Slot, None),
                (Role::Link, Some(b"How work runs".as_slice())),
            ]);
            assert_eq!(entries, expected, "{address:?}, skipped={skipped}");
            let separator = rows.get(rows.len().checked_sub(2).unwrap()).unwrap();
            assert_eq!(separator.styles.as_slice(), &[crate::look::RAIL_SEP]);
            let how = rows.last().unwrap().id;
            let new_box = styled(view.tree(), crate::look::RAIL_NEW);
            let new = children(subtree(view.tree(), new_box.id))[0];
            let name = b"New chat".as_slice();
            assert_eq!(new.name.as_deref(), Some(name));
            assert_eq!(new.role, if cut { Role::Button } else { Role::Link });
            assert_eq!(new_box.styles.as_slice().contains(&crate::look::RAIL_CHAT), cut);
            let foot = styled(view.tree(), crate::look::RAIL_FOOT);
            assert!(
                subtree(view.tree(), foot.id)
                    .iter()
                    .any(|node| node.role == Role::Link && node.name.as_deref() == Some(b"Deployment"))
            );
            assert_eq!(
                crate::act(&mut view, how, Act::Press),
                Some(d::Action::Pages(d::pages::Act::Go { address: Address::Settings { project: f::PROJECT } }))
            );
        }
        let view = f::browser_page_view(&root);
        let tabs = styled(view.tree(), crate::look::TABBAR);
        assert_eq!(tabs.styles.as_slice().contains(&crate::look::TABBAR_BEGINNING), cut);
        let links = children(subtree(view.tree(), tabs.id));
        let entries: Vec<_> = links.iter().filter_map(|node| node.name.as_deref()).collect();
        assert_eq!(
            entries,
            if cut {
                vec![b"Home".as_slice(), b"Ask temper", b"Deployment"]
            } else {
                let needs = if address == (Address::Home { project: f::PROJECT }) {
                    b"Needs 1".as_slice()
                } else {
                    b"Needs".as_slice()
                };
                vec![b"Home".as_slice(), needs, b"Chats", b"Ask temper"]
            },
            "{address:?}"
        );
        if cut {
            assert_eq!(f::nodes_text(subtree(view.tree(), links[1].id)).as_ref(), b"Ask");
        }
    }
}

pub(super) fn dismissals(page: &mut f::ReadPage, facts: Box<[w::PersonFact]>) {
    page.up(jig_client::Up::FamilyDelivered {
        watch: page.dismissals.expect("session dismissals watch"),
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::dismissals(&w::Dismissals { dismissed: List::from_boxed(facts) }),
        },
        digest: [0; 32],
    });
}

fn sheet_entry(owned: bool) -> f::ReadPage {
    let mut page = f::ReadPage::new(Address::Models { project: f::PROJECT });
    let deployment = page.deployment.expect("session deployment read");
    f::deliver_deployment(&mut page.root, deployment, false, owned);
    dismissals(&mut page, Box::default());
    page.event(d::Event::Went { place: d::Place::Address(Address::Home { project: f::PROJECT }) });
    settle_home(&mut page.root, &mut page.out, None, Some(&chat_fixture(0, 0, false, false)), None);
    page
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "one scenario walks both sheet entries and their shared controls in both shells"
)]
fn new_chat_shares_the_sheet_and_guides_people_to_the_terminal() {
    for (origin, command) in [
        ("http://127.0.0.1:8367", None),
        ("http://127.0.0.1:9367", None),
        ("https://temper.example.invalid", Some("temper https://temper.example.invalid")),
    ] {
        for browser in [true, false] {
            let mut page = sheet_entry(command.is_none());
            let words = if browser { f::browser_words() } else { f::words() };
            let limits = f::domain_limits();
            let mut view = crate::View::with_sign_in(
                &crate::Limits::of(&limits, &words).unwrap(),
                &limits,
                words,
                f::FORGE,
                crate::sign_in::Ways::parse("", origin.as_bytes()),
            );
            f::build(&mut view, &page.root);
            let main = main_find(view.tree(), Role::Button, b"New chat");
            let rail = children(subtree(view.tree(), styled(view.tree(), crate::look::RAIL_CHAT).id))[0].id;
            let open = crate::act(&mut view, main, Act::Press).expect("Home's button");
            assert_eq!(crate::act(&mut view, rail, Act::Press), Some(open.clone()));
            assert!(
                drive(&mut page.root, d::Event::Act { action: open.clone() }).is_empty(),
                "opening issues no request"
            );
            assert_eq!(page.root.pages().address(), &(Address::Home { project: f::PROJECT }));
            f::build(&mut view, &page.root);
            assert_eq!(skein_ui::outline::check(view.tree()), None);
            let dialog = f::find(view.tree(), Role::Dialog, b"Chat in your terminal").expect("new chat dialog");
            let text = f::nodes_text(subtree(view.tree(), dialog));
            contains(
                &text,
                "You work with agents in the terminal. This page shows where things stand and what needs you.",
            );
            let instruction = "In the terminal running temper box, type a prompt asking for a code change:";
            let hint = "What do you want to do in Shop?  / for commands";
            let code = subtree(view.tree(), dialog).iter().find(|node| node.role == Role::Code);
            let copy = f::find(view.tree(), Role::Button, b"Copy");
            if let Some(command) = command {
                absent(&text, instruction);
                absent(&text, hint);
                let code = code.expect("command code");
                assert_eq!(f::nodes_text(subtree(view.tree(), code.id)).as_ref(), command.as_bytes());
                if browser {
                    let action = crate::act(&mut view, copy.expect("copy command"), Act::Press).expect("copy act");
                    let mut out = drive(&mut page.root, d::Event::Act { action });
                    let Some(d::Request::Copy { words, .. }) = out.pop() else { panic!("clipboard copy") };
                    assert_eq!(words.as_ref(), command.as_bytes());
                    assert!(out.is_empty());
                } else {
                    contains(&printed(&view), command);
                    assert!(copy.is_none());
                }
            } else {
                contains(&text, instruction);
                let sketch = styled(view.tree(), crate::look::NEW_CHAT_PROMPT);
                assert_eq!(sketch.role, Role::Paragraph);
                let parts = children(subtree(view.tree(), sketch.id));
                let [caret, words] = parts.as_ref() else { panic!("a caret and a hint") };
                assert_eq!(caret.role, Role::Text);
                assert_eq!(caret.styles.as_slice(), &[crate::look::NEW_CHAT_CARET]);
                assert!(caret.text.is_empty() && caret.name.is_none(), "the web hides the decorative marker");
                assert_eq!(f::nodes_text(subtree(view.tree(), caret.id)).as_ref(), "❯".as_bytes());
                assert_eq!(words.role, Role::Text);
                assert_eq!(words.styles.as_slice(), &[crate::look::NEW_CHAT_HINT]);
                assert_eq!(f::nodes_text(subtree(view.tree(), words.id)).strip_prefix(b" "), Some(hint.as_bytes()));
                if !browser {
                    contains(&printed(&view), "❯ What do you want to do in Shop?  / for commands");
                }
                absent(&text, "/project");
                absent(&text, "Or open another terminal");
                assert!(code.is_none() && copy.is_none());
            }
            let done = f::find(view.tree(), Role::Button, b"Done").expect("Done closes the sheet");
            assert_eq!(view.tree().find(done).unwrap().shortcut, Some(skein_ui::Shortcut::ESCAPE));
            let action = crate::act(&mut view, done, Act::Press).unwrap();
            assert!(!drive(&mut page.root, d::Event::Act { action }).is_empty(), "Done ends To begin as Skip does");
            assert_eq!(page.root.pages().new_chat_sheet(), None);
            f::build(&mut view, &page.root);
            absent(&f::main_text(view.tree()), "To begin");
            let mut page = sheet_entry(command.is_none());
            drive(&mut page.root, d::Event::Act { action: open });
            f::build(&mut view, &page.root);
            let link = f::find(view.tree(), Role::Link, b"Chat in the browser instead").expect("normal New link");
            let action = crate::act(&mut view, link, Act::Press).unwrap();
            assert_eq!(action, d::Action::Pages(d::pages::Act::Go { address: Address::NewChat }));
            let out = drive(&mut page.root, d::Event::Act { action });
            let show = d::Request::Show { address: Address::NewChat, replace: false };
            assert!(out.iter().any(|request| request == &show), "the link opens New");
            assert!(out.len() > 1, "the browser link ends To begin as Skip does");
            assert_eq!(page.root.pages().new_chat_sheet(), None);
            f::build(&mut view, &page.root);
            absent(&f::main_text(view.tree()), "To begin");
        }
    }
}

const BRIEF_SENTENCE: &str = "41 changes landed overnight.";
const BRIEF_LEDE: &str = "The store task was split in two.";

fn brief_parts(main: u64, lede: &str, at: u64) -> w::ProjectStatus {
    let mut parts = status_parts();
    parts.brief = Some(w::StatusBrief {
        points: List::from_boxed(Box::new([BRIEF_SENTENCE.as_bytes().into(), lede.as_bytes().into()])),
        purposes: List::with_capacity(0),
        at,
        landed: main,
        main,
        tones: List::with_capacity(0),
    });
    parts
}

fn home_drawings(root: &d::Domain) -> [Box<[u8]>; 2] {
    [false, true].map(|browser| f::main_text(status_view(root, browser).tree()))
}

fn same_home_drawings(root: &d::Domain, expected: &[Box<[u8]>; 2], turn: &str) {
    assert_eq!(&home_drawings(root), expected, "{turn}");
}

fn copy_forges(states: &[Option<w::MakingState>], unasked: bool) -> List<w::ForgeRow> {
    let rows = forge_rows(false);
    let mut row = rows.get(0).unwrap().clone();
    row.first = None;
    let mut addresses = List::with_capacity(2);
    for address in COPY_ADDRESSES.iter().take(states.len()) {
        addresses.push((*address).into()).unwrap();
    }
    row.starts_with = w::StartsWith::Copies(w::CopyAddresses { addresses });
    row.makings = List::with_capacity(2);
    row.repositories = List::with_capacity(2);
    for (address, state) in COPY_ADDRESSES.iter().zip(states) {
        let (org, name) = d::forge::making::target(address).unwrap();
        if let Some(state) = state {
            row.makings
                .push(w::RepositoryMaking {
                    org,
                    name,
                    state: state.clone(),
                    from: w::MakeFrom::Copy(w::MakeCopy { address: (*address).into() }),
                    into: Some(w::MakeInto { project: f::PROJECT, home: *address == COPY_ADDRESSES[0] }),
                })
                .unwrap();
        } else if !unasked {
            row.repositories
                .push(w::Adoption { owner: org, name, project: f::PROJECT, landing: Some(b"main".as_slice().into()) })
                .unwrap();
        }
    }
    List::from_boxed(Box::new([row]))
}
#[test]
fn home_copy_lines_keep_order_completion_and_retry_in_browser_and_terminal() {
    let failed = w::MakingState::Failed(w::MakingFailed {
        step: w::MakeStep::Repository,
        reason: w::MakeFailure::Taken,
        words: b"name taken".as_slice().into(),
    });
    let made = w::MakingMade { id: 1, branch: b"main".as_slice().into() };
    for (states, expected, done, retry) in [
        (
            [Some(w::MakingState::Making), Some(w::MakingState::Waiting)],
            ["Copying acme/widget from github.com…", "Waiting to copy"],
            false,
            false,
        ),
        ([None, Some(failed)], ["acme/widget is in Shop", "acme/other failed at repository: name taken"], true, true),
        (
            [Some(w::MakingState::Made(made.clone())), Some(w::MakingState::Adopting(made))],
            ["Adopting acme/widget into Shop…", "Adopting acme/other into Shop…"],
            false,
            false,
        ),
    ] {
        let (root, _) = home_root(copy_forges(&states, false), false, false);
        for (mut view, browser) in [(f::page_view(&root), false), (f::browser_page_view(&root), true)] {
            let text = f::main_text(view.tree());
            let first = skein_lib::bytes::find(&text, expected[0].as_bytes()).expect("first copy's words");
            let second = skein_lib::bytes::find(&text, expected[1].as_bytes()).expect("second copy's words");
            assert!(first < second);
            let line = styled(view.tree(), crate::look::HOME_COPY);
            assert_eq!(line.styles.as_slice().contains(&crate::look::HOME_DONE), done);
            assert_eq!(crate::look::NAMES.style(crate::look::HOME_COPY), Some(b"temper-home-copy".as_slice()));
            if retry {
                assert_action(
                    &mut view,
                    Role::Button,
                    b"Copy again",
                    d::pages::Act::CopyAgain { org: b"acme".as_slice().into(), name: b"other".as_slice().into() },
                );
            } else {
                absent(&text, "Copy again");
            }
            if !browser {
                let text = printed(&view);
                contains(&text, expected[0]);
                contains(&text, expected[1]);
                if done {
                    contains(&text, "Done. acme/widget is in Shop");
                }
            }
        }
    }
}
#[test]
fn home_completed_copies_name_the_sources_and_explain_where_chats_write_in_both_shells() {
    for (count, title, detail) in [
        (
            1,
            "acme/widget is in Shop",
            "temper can change its code now, on your Forgejo; nothing goes back where it was copied from.",
        ),
        (
            2,
            "acme/widget, acme/other are in Shop",
            "temper can change their code now, on your Forgejo; nothing goes back where they were copied from.",
        ),
    ] {
        let (root, _) = home_root(copy_forges(&[None, None][..count], false), false, false);
        for (view, browser) in [(f::page_view(&root), false), (f::browser_page_view(&root), true)] {
            let text = f::main_text(view.tree());
            contains(&text, title);
            main_find(view.tree(), Role::Paragraph, detail.as_bytes());
            absent(&text, "temper can change its code now;");
            let step = styled(view.tree(), crate::look::HOME_DONE);
            assert_eq!(step.role, Role::Item);
            assert_eq!(step.styles.as_slice(), &[crate::look::HOME_STEP, crate::look::HOME_DONE]);
            if !browser {
                let heading = skein_lib::bytes::concat(&[b"1. Done. ", title.as_bytes()]);
                assert!(skein_lib::bytes::find(&printed(&view), &heading).is_some());
            }
        }
    }
}
#[test]
fn home_unasked_copies_offer_the_filled_addresses_and_one_copy_act_in_both_shells() {
    let (root, _) = home_root(copy_forges(&[None, None], true), false, false);
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        contains(&f::main_text(view.tree()), "Copy https://github.com/acme/widget");
        main_find(view.tree(), Role::Paragraph, b"https://github.com/acme/other");
        assert_action(&mut view, Role::Button, b"Copy", d::pages::Act::CopyOffered);
        let button = main_find(view.tree(), Role::Button, b"Copy");
        assert!(subtree(view.tree(), button)[0].styles.as_slice().contains(&crate::look::HOME_PRIMARY));
    }
    contains(&printed(&f::page_view(&root)), "Copy https://github.com/acme/widget");
    contains(&printed(&f::page_view(&root)), "https://github.com/acme/other");
}

fn add_rows() -> List<w::ForgeRow> {
    let mut row = forge_rows(false).get(0).unwrap().clone();
    row.first = None;
    row.starts_with = w::StartsWith::Nothing;
    List::from_boxed(Box::new([row]))
}
fn add_act(root: &mut d::Domain, act: d::pages::Act) -> Queue<d::Request> {
    drive(root, d::Event::Act { action: d::Action::Pages(act) })
}
#[test]
fn home_add_step_offers_small_make_copy_and_quiet_adoption_in_both_shells() {
    use d::forge::forges::Start;
    let (root, _) = home_root(add_rows(), false, false);
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        contains(&f::main_text(view.tree()), "Add a repository");
        main_find(
            view.tree(),
            Role::Paragraph,
            b"Your Forgejo has none yet. Until one is in, temper talks and plans but changes no code.",
        );
        for (name, start) in [(b"Make an empty one".as_slice(), Start::Empty), (b"Copy a public one", Start::Copies)] {
            assert_action(&mut view, Role::Button, name, d::pages::Act::AddOpen { start });
            let node = main_find(view.tree(), Role::Button, name);
            assert_eq!(subtree(view.tree(), node)[0].styles.as_slice(), &[crate::look::HOME_SMALL]);
        }
        assert_action(
            &mut view,
            Role::Link,
            "Adopt another…".as_bytes(),
            d::pages::Act::Go { address: Address::Adopt { project: f::PROJECT } },
        );
        let node = main_find(view.tree(), Role::Link, "Adopt another…".as_bytes());
        assert!(subtree(view.tree(), node)[0].styles.as_slice().contains(&crate::look::HOME_QUIET));
    }
    contains(&printed(&f::page_view(&root)), "Add a repository");
}
#[test]
fn home_add_sheet_keeps_choices_fields_cancel_escape_and_input_in_both_shells() {
    use d::forge::forges::Start;
    use d::pages::home::AddField;
    for (start, role, name, field, value) in [
        (Start::Empty, Role::TextField, "Organization", AddField::Org, "work"),
        (Start::Copies, Role::TextArea, "Their addresses, one per line", AddField::Addresses, ""),
    ] {
        let (mut root, _) = home_root(add_rows(), false, false);
        add_act(&mut root, d::pages::Act::AddOpen { start });
        for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
            main_find(view.tree(), Role::Dialog, b"Add a repository to Shop");
            main_find(view.tree(), Role::Paragraph, b"Made or copied on your Forgejo, then in this project at once.");
            main_find(view.tree(), Role::ChoiceGroup, b"A repository");
            main_find(
                view.tree(),
                Role::Paragraph,
                b"Copied into your Forgejo from GitHub or another git host, to play around with. Nothing is sent back.",
            );
            absent(&f::main_text(view.tree()), "Nothing for now");
            for (choice, name) in
                [(Start::Empty, b"An empty repository".as_slice()), (Start::Copies, b"Copies of public repositories")]
            {
                let node = main_find(view.tree(), Role::Choice, name);
                assert_eq!(
                    subtree(view.tree(), node)[0].states.as_slice().contains(&skein_ui::State::Selected),
                    choice == start
                );
                assert_eq!(
                    crate::act(&mut view, node, Act::Toggle),
                    Some(d::Action::Pages(d::pages::Act::AddChoose { start: choice }))
                );
            }
            let input = main_find(view.tree(), role, name.as_bytes());
            assert_eq!(subtree(view.tree(), input)[0].value.as_ref().unwrap().text.as_ref(), value.as_bytes());
            assert_eq!(
                crate::act(&mut view, input, Act::Input { value: b"written".as_slice().into() }),
                Some(d::Action::Pages(d::pages::Act::AddWrite { field, words: b"written".as_slice().into() }))
            );
            assert_eq!(
                crate::act(&mut view, input, Act::Submit),
                if role == Role::TextField { Some(d::Action::Pages(d::pages::Act::AddSubmit)) } else { None }
            );
            let cancel = main_find(view.tree(), Role::Button, b"Cancel");
            assert_eq!(subtree(view.tree(), cancel)[0].shortcut, Some(skein_ui::Shortcut::ESCAPE));
            assert_action(&mut view, Role::Button, b"Cancel", d::pages::Act::AddClose);
            assert_action(&mut view, Role::Button, b"Add it", d::pages::Act::AddSubmit);
        }
        let text = printed(&f::page_view(&root));
        contains(&text, "Add a repository to Shop");
        contains(&text, name);
        add_act(&mut root, d::pages::Act::AddClose);
        assert!(root.pages().home().unwrap().add.is_none());
    }
}
#[test]
fn home_add_sheet_says_welcome_validation_alerts_in_both_shells() {
    use d::forge::forges::Start;
    use d::pages::home::AddField;
    for (start, field, text, expected) in [
        (Start::Empty, AddField::Org, "", "Both an organization and a name."),
        (Start::Copies, AddField::Addresses, "", "At least one address, as github.com/owner/name."),
        (Start::Copies, AddField::Addresses, "bad", "Not an address: bad. Write it as github.com/owner/name."),
    ] {
        let (mut root, _) = home_root(add_rows(), false, false);
        add_act(&mut root, d::pages::Act::AddOpen { start });
        add_act(&mut root, d::pages::Act::AddWrite { field, words: text.as_bytes().into() });
        add_act(&mut root, d::pages::Act::AddSubmit);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            main_find(view.tree(), Role::Dialog, b"Add a repository to Shop");
            main_find(view.tree(), Role::Alert, expected.as_bytes());
        }
        contains(&printed(&f::page_view(&root)), expected);
    }
}
#[test]
fn home_empty_making_has_its_own_words_in_both_shells() {
    let mut row = add_rows().get(0).unwrap().clone();
    row.makings = List::from_boxed(Box::new([w::RepositoryMaking {
        org: b"work".as_slice().into(),
        name: b"hello".as_slice().into(),
        from: w::MakeFrom::Empty,
        into: Some(w::MakeInto { project: f::PROJECT, home: true }),
        state: w::MakingState::Making,
    }]));
    let (root, _) = home_root(List::from_boxed(Box::new([row])), false, false);
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        main_find(view.tree(), Role::Paragraph, "Making work/hello…".as_bytes());
        absent(&f::main_text(view.tree()), "Copy");
        contains(&f::main_text(view.tree()), "Add a repository");
    }
    contains(&printed(&f::page_view(&root)), "Making work/hello…");
}

#[test]
fn home_add_waits_for_kept_and_reports_forge_refusals_in_both_shells() {
    use d::forge::forges::Start;
    for (why, words) in [
        (None, None),
        (Some(w::MakeRefusal::NoSuchForge), Some("no such forge")),
        (Some(w::MakeRefusal::NotOffered), Some("not offered")),
        (Some(w::MakeRefusal::NotOwner), Some("not owner")),
        (Some(w::MakeRefusal::Invalid), Some("invalid")),
        (Some(w::MakeRefusal::HomeHeld), Some("The project has a home already.")),
        (Some(w::MakeRefusal::Full), Some("full")),
    ] {
        let (mut root, _) = home_root(add_rows(), false, false);
        add_act(&mut root, d::pages::Act::AddOpen { start: Start::Empty });
        let mut sent = add_act(&mut root, d::pages::Act::AddSubmit);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let add = main_find(view.tree(), Role::Button, b"Add it");
            assert!(subtree(view.tree(), add)[0].states.as_slice().contains(&skein_ui::State::Disabled));
            main_find(view.tree(), Role::Dialog, b"Add a repository to Shop");
        }
        let mut stored = drive(&mut root, d::Event::Client { event: jig_client::Event::Stored });
        while let Some(request) = stored.pop() {
            sent.push(request);
        }
        let mut attempt = None;
        while let Some(request) = sent.pop() {
            if let d::Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { attempt: found, .. } },
            } = request
            {
                attempt = Some(found);
            }
        }
        let outcome = match why {
            Some(why) => w::Outcome::MakeRefused(w::MakeRefused { why }),
            None => w::Outcome::MakeKept,
        };
        let record = wire::answer(&w::Answer { outcome });
        drive(
            &mut root,
            d::Event::Client {
                event: jig_client::Event::Up {
                    up: jig_client::Up::Answer {
                        attempt: attempt.unwrap(),
                        envelope: skein_lib::RequestEnvelope::Final,
                        why: None,
                        answer: Some(jig_client::Answered::Family(jig_client::Family {
                            family: wire::FORGE,
                            version: wire::CLIENT_VERSION,
                            bytes: record,
                        })),
                    },
                },
            },
        );
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            match words {
                Some(words) => {
                    let alert = skein_lib::bytes::concat(&[b"Could not add the repository: ", words.as_bytes()]);
                    main_find(view.tree(), Role::Alert, &alert);
                    let add = main_find(view.tree(), Role::Button, b"Add it");
                    assert!(!subtree(view.tree(), add)[0].states.as_slice().contains(&skein_ui::State::Disabled));
                }
                None => assert!(root.pages().home().unwrap().add.is_none()),
            }
        }
    }
}

fn unanswered_home() -> f::ReadPage {
    let mut page = f::ReadPage::new(Address::Home { project: f::PROJECT });
    page.drop_inbox();
    page
}
fn answered_home(closed: &[jig_client::contract::TaskLine]) -> f::ReadPage {
    let mut page = f::ReadPage::new(Address::Home { project: f::PROJECT });
    page.live_chats(&[]);
    page.closed(closed);
    page.refresh_inbox();
    page.sections(false);
    page
}
fn home_empty(root: &d::Domain, expected: bool) {
    for (browser, view) in [(false, f::page_view(root)), (true, f::browser_page_view(root))] {
        let main = f::main_text(view.tree());
        assert_eq!(
            skein_lib::bytes::find(&main, b"No chats yet.").is_some(),
            expected,
            "{main:?} facts={:?}",
            d::pages::home::facts(root, f::PROJECT, f::NOW)
        );
        assert_hidden_home_switch(&view, browser);
    }
}
#[test]
fn behind_with_unanswered_reads_home_claims_no_empty() {
    let page = unanswered_home();
    home_empty(&page.root, false);
    for view in [f::page_view(&page.root), f::browser_page_view(&page.root)] {
        assert!(f::find(view.tree(), Role::Status, b"Behind").is_some());
        assert!(f::find(view.tree(), Role::Region, b"Needs you").is_none());
        assert!(f::find(view.tree(), Role::Heading { level: 2 }, b"Chats").is_some());
    }
}
#[test]
fn answered_empty_reads_still_say_so_on_home() {
    let mut page = answered_home(&[]);
    page.drop_inbox();
    assert!(f::find(f::page_view(&page.root).tree(), Role::Status, b"Behind").is_some());
    home_empty(&page.root, true);
}
#[test]
fn home_keeps_what_it_knew_through_a_dropped_link_and_a_lost_read() {
    let mut ended = super::chats::line();
    ended.ended_at = Some(f::NOW);
    let mut page = answered_home(core::slice::from_ref(&ended));
    page.up(jig_client::Up::WatchEnded { watch: page.chats.unwrap(), end: jig_client::contract::WatchEnd::Dropped });
    page.collect();
    let read = page.reads.last().unwrap().0;
    page.answer(read, jig_client::contract::ReadResult::None(jig_client::contract::ReadNone::Unreachable));
    for view in [f::page_view(&page.root), f::browser_page_view(&page.root)] {
        assert!(skein_lib::bytes::find(&f::main_text(view.tree()), ended.chip.title.bytes()).is_some());
    }
    let mut page = answered_home(&[]);
    home_empty(&page.root, true);
    page.up(jig_client::Up::WatchEnded { watch: page.chats.unwrap(), end: jig_client::contract::WatchEnd::Dropped });
    page.collect();
    page.drop_inbox();
    home_empty(&page.root, true);
}

#[test]
fn home_with_agent_off_draws_only_dashboard_in_both_shells() {
    use crate::look;
    let long_ago = Some(STATUS_NOW - 120 * STATUS_MINUTE);
    let last_sitting = "Monday, 00:00 · your last sitting ended 2 hours ago";
    for (saved, writing, deferred, unpaid, previous, expected) in [
        (true, false, false, false, long_ago, last_sitting),
        (false, true, false, false, long_ago, last_sitting),
        (false, false, true, false, long_ago, last_sitting),
        (false, false, false, true, Some(STATUS_NOW - STATUS_MINUTE), "Monday, 00:00"),
        (true, false, false, false, None, "Monday, 00:00"),
    ] {
        let mut status = brief_parts(5, BRIEF_LEDE, STATUS_NOW - 10 * STATUS_MINUTE);
        status.status_agent = false;
        status.main = 6;
        status.seen_main = 4;
        status.read = Some(STATUS_NOW - STATUS_MINUTE);
        status.read_main = 5;
        status.previous = previous;
        if !saved {
            status.brief = None;
        }
        status.writing = writing;
        status.brief_deferred = deferred;
        status.unpaid = unpaid;
        let root = status_home(status, true, false, false);
        for browser in [false, true] {
            let view = status_view(&root, browser);
            let tree = view.tree();
            assert_hidden_home_switch(&view, browser);
            main_find(tree, Role::Link, b"Tasks");
            assert_eq!(styled(tree, look::HOME_KICKER).name.as_deref(), Some(expected.as_bytes()));
            let text = if browser { f::main_text(tree) } else { printed(&view) };
            for words in [
                BRIEF_LEDE,
                "since this brief",
                "since you read the brief",
                "Written by the status agent",
                "writing your brief",
                "cooldown",
                "no account pays",
                "Progress",
            ] {
                absent(&text, words);
            }
            for node in main_nodes(tree) {
                assert!(!node.styles.as_slice().contains(&look::HOME_POINTS));
            }
        }
    }
}

#[test]
fn home_top_line_follows_the_read_and_refreshes_in_place() {
    use d::pages::home::{Act as HomeAct, Mode};
    use f::home::{deliver_status, home_status_entry};
    let day = STATUS_NOW + 2 * 24 * 60 * STATUS_MINUTE;
    let now = skein_lib::Wall::from_nanos(day + (18 * 60 + 24) * STATUS_MINUTE);
    let (mut root, watch, _) = home_status_entry();
    let mut status = brief_parts(5, BRIEF_LEDE, day + (18 * 60 + 2) * STATUS_MINUTE);
    status.previous = Some(now.as_nanos() - 120 * STATUS_MINUTE);
    status.read = Some(day + (18 * 60 + 7) * STATUS_MINUTE);
    status.main = 6;
    status.read_main = 5;
    status.seen_main = 4;
    deliver_status(&mut root, watch, &status);
    for browser in [false, true] {
        let mut view = home_view_at(&root, browser, now);
        let id = main_find(view.tree(), Role::Button, b"Dashboard");
        assert!(view.tree().find(id).unwrap().states.as_slice().contains(&skein_ui::State::Pressed));
        contains(
            &f::main_text(view.tree()),
            "Wednesday, 18:24 · One piece of work landed since you read the brief at 18:07.",
        );
        assert!(f::find(view.tree(), Role::Button, b"Refresh").is_none());
        assert_action(&mut view, Role::Button, b"Brief", d::pages::Act::Home(HomeAct::Choose(Mode::Brief)));
    }
    drive(&mut root, d::Event::Act { action: d::Action::Pages(d::pages::Act::Home(HomeAct::Choose(Mode::Brief))) });
    for browser in [false, true] {
        let mut view = home_view_at(&root, browser, now);
        let id = main_find(
            view.tree(),
            Role::Paragraph,
            "Wednesday, 18:24 · One piece of work landed since this brief.".as_bytes(),
        );
        let parts = children(subtree(view.tree(), id));
        assert_eq!(parts.last().unwrap().name.as_deref(), Some(b"Refresh".as_slice()));
        assert_action(&mut view, Role::Button, b"Refresh", d::pages::Act::Home(HomeAct::Refresh));
    }
    let mut same_count = status.clone();
    same_count.main = 5;
    deliver_status(&mut root, watch, &same_count);
    let view = home_view_at(&root, false, now);
    contains(&printed(&view), "Wednesday, 18:24 · Nothing landed since this brief.");
    assert!(f::find(view.tree(), Role::Button, b"Refresh").is_none());
    deliver_status(&mut root, watch, &status);
    drive(&mut root, d::Event::Act { action: d::Action::Pages(d::pages::Act::Home(HomeAct::Refresh)) });
    for browser in [false, true] {
        let view = home_view_at(&root, browser, now);
        let text = f::main_text(view.tree());
        assert_writing_brief(&view, browser, None);
        absent(&text, BRIEF_SENTENCE);
        absent(&text, "Written by the status agent");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test inspects child and subtree order")]
fn home_keeps_top_and_area_but_draws_only_its_shown_list() {
    use crate::look;
    use d::pages::{
        Act as PageAct,
        home::{Act as HomeAct, Mode},
    };
    let mut status = brief_parts(5, BRIEF_LEDE, STATUS_NOW + (18 * 60 + 2) * STATUS_MINUTE);
    status.brief.as_mut().unwrap().points = List::from_boxed(Box::new([BRIEF_SENTENCE.as_bytes().into()]));
    status.previous = None;
    status.main = 5;
    status.seen_main = 4;
    let mut root = status_home(status, true, false, false);
    let wall = skein_lib::Wall::from_nanos(STATUS_NOW + (18 * 60 + 24) * STATUS_MINUTE);
    for mode in [Mode::Brief, Mode::Dashboard] {
        drive(&mut root, d::Event::Act { action: d::Action::Pages(PageAct::Home(HomeAct::Choose(mode))) });
        let mut view = home_view_at(&root, true, wall);
        let tree = view.tree();
        for cell in [look::HOME_TOP_STATES, look::HOME_AREA] {
            let modes = children(subtree(tree, styled(tree, cell).id));
            assert_eq!(modes.len(), 2);
            let hidden = usize::from(mode == Mode::Brief);
            assert!(modes[hidden].styles.as_slice().contains(&look::HOME_HIDDEN));
            assert!(!modes[1 - hidden].styles.as_slice().contains(&look::HOME_HIDDEN));
        }
        let list = children(subtree(tree, styled(tree, look::HOME_LIST).id));
        if mode == Mode::Brief {
            assert_eq!(list.len(), 1);
            assert!(list[0].styles.as_slice().contains(&look::HOME_PROGRESS));
        } else {
            assert!(list.is_empty(), "the answered empty Dashboard has no sections or hidden Progress");
        }
        let switch = children(subtree(tree, styled(tree, look::HOME_SWITCH).id));
        for (node, (label, pressed)) in
            switch.iter().zip([(b"Brief".as_slice(), mode == Mode::Brief), (b"Dashboard", mode == Mode::Dashboard)])
        {
            assert_eq!((node.role, node.name.as_deref()), (Role::Button, Some(label)));
            assert_eq!(node.states.as_slice().contains(&skein_ui::State::Pressed), pressed);
        }
        let points = styled(tree, look::HOME_POINTS);
        assert_eq!(points.role, Role::List);
        let points = children(subtree(tree, points.id));
        assert_eq!(points.len(), 4);
        assert!(points.iter().all(|node| node.role == Role::Item));
        assert_eq!(f::nodes_text(subtree(tree, points[0].id)).as_ref(), BRIEF_SENTENCE.as_bytes());
        assert!(points[1..].iter().all(|point| point.text.is_empty()));
        assert!(main_nodes(tree).iter().all(|node| !node.styles.as_slice().contains(&look::HOME_LEDE)));
        contains(&f::main_text(tree), "Written by the status agent at 18:02");
        let main = children(main_nodes(tree));
        let list = main.iter().position(|node| node.styles.as_slice().contains(&look::HOME_LIST)).unwrap();
        assert!(main[list + 1].styles.as_slice().contains(&look::HOME_CHATS));
        for name in [b"Needs you".as_slice(), b"Decided for you", b"Where things stand"] {
            assert!(f::find(tree, Role::Region, name).is_none());
        }
        assert_action(&mut view, Role::Link, b"Tasks", PageAct::Go { address: tasks_address() });
        let terminal = home_view_at(&root, false, wall);
        let printed = printed(&terminal);
        contains(&printed, "Brief");
        contains(&printed, "Dashboard");
        if mode == Mode::Brief {
            contains(&printed, BRIEF_SENTENCE);
            contains(&printed, "Progress");
            absent(&printed, "Latest");
            absent(&printed, "Tasks");
        } else {
            absent(&printed, BRIEF_SENTENCE);
            absent(&printed, "Progress");
            contains(&printed, "Tasks");
        }
    }
}

#[test]
fn home_brief_uses_each_points_tone_in_both_shells() {
    use crate::look;
    use w::PointTone::{Landed, Moving, NeedsYou, None as NoTone, Trouble};

    let words = [b"Settings save now.".as_slice(), b"Four tests fail.", b"The forge is live.", b"Approve the budget."];
    let cases = [
        (
            [Landed, Trouble, NoTone, NeedsYou].as_slice(),
            [
                Some("temper-home-point-landed"),
                Some("temper-home-point-trouble"),
                None,
                Some("temper-home-point-needs"),
            ],
            [
                "- landed: Settings save now.\n",
                "- trouble: Four tests fail.\n",
                "- The forge is live.\n",
                "- needs you: Approve the budget.\n",
            ],
        ),
        (
            &[Moving],
            [Some("temper-home-point-moving"), None, None, None],
            [
                "- moving: Settings save now.\n",
                "- Four tests fail.\n",
                "- The forge is live.\n",
                "- Approve the budget.\n",
            ],
        ),
        (
            &[],
            [None; 4],
            ["- Settings save now.\n", "- Four tests fail.\n", "- The forge is live.\n", "- Approve the budget.\n"],
        ),
    ];
    for (tones, styles, lines) in cases {
        let mut status = brief_parts(5, BRIEF_LEDE, STATUS_NOW);
        status.previous = None;
        status.main = 5;
        status.seen_main = 4;
        let brief = status.brief.as_mut().unwrap();
        brief.points = List::from_boxed(Box::new(words.map(Into::into)));
        brief.tones = List::from_boxed(tones.into());
        let mut root = status_home(status, true, false, false);
        choose_brief(&mut root);

        let browser = status_view(&root, true);
        let tree = browser.tree();
        let points = children(subtree(tree, styled(tree, look::HOME_POINTS).id));
        assert_eq!(points.len(), words.len());
        for ((point, style), words) in points.iter().zip(styles).zip(words) {
            assert_eq!(point.role, Role::Item);
            if let Some(class) = style {
                assert_eq!(point.styles.as_slice().len(), 1);
                let token = point.styles.get(0).expect("the tone's style");
                assert_eq!(look::NAMES.style(*token), Some(class.as_bytes()));
            } else {
                assert_eq!(point.styles.as_slice(), []);
            }
            assert_eq!(f::nodes_text(subtree(tree, point.id)).as_ref(), words);
        }
        let output = printed(&status_view(&root, false));
        for line in lines {
            contains(&output, line);
        }
    }
}

fn progress_purpose(name: &[u8], pieces: &[u64]) -> w::StatusPurpose {
    w::StatusPurpose { name: name.into(), pieces: List::from_boxed(pieces.into()) }
}

fn progress_goal(task: u64, title: &[u8], phase: c::ChipPhase) -> c::TaskLine {
    let mut row = f::goals::line();
    row.chip.task = task;
    temper_fixtures::client_documents::way_root(&mut row, b"goal");
    row.chip.title = f::task::document_words(title);
    row.chip.phase = phase.compact();
    row.chip.details.phase = phase;
    if row.chip.phase == c::Phase::Ended {
        row.chip.details.details.ending =
            Some(c::ChipEnding::Done(c::ResultValue::Report(f::task::document_words(b"Ready."))));
    }
    row
}

const ACTIVE_PROGRESS_GOAL: u64 = 845;
const WAITING_PROGRESS_GOAL: u64 = 846;
const ENDED_PROGRESS_GOAL: u64 = 900;
const LANDED_PROGRESS_CHANGE: u64 = 950;
const QUEUED_PROGRESS_CHANGE: u64 = 951;
const NEWER_PROGRESS_CHANGE: u64 = 952;
const NEWEST_PROGRESS_CHANGE: u64 = 953;
const UNREAD_PROGRESS_TASK: u64 = 999;
const PROGRESS_BRIEF_AT: u64 = STATUS_NOW + (18 * 60 + 2) * STATUS_MINUTE;
const PROGRESS_NOW: skein_lib::Wall = skein_lib::Wall::from_nanos(PROGRESS_BRIEF_AT + 22 * STATUS_MINUTE);

fn choose_brief(root: &mut d::Domain) {
    use d::pages::{
        Act,
        home::{Act as HomeAct, Mode},
    };
    drive(root, d::Event::Act { action: d::Action::Pages(Act::Home(HomeAct::Choose(Mode::Brief))) });
}

fn progress_home(status: Option<w::ProjectStatus>, goals: &[c::TaskLine], changes: w::ChangesPanel) -> d::Domain {
    let fixture = StatusFixture {
        document: status,
        changes: Some(changes),
        answered: true,
        goals: true,
        shown: true,
        goal_rows: Some(ChatFixture {
            live: c::Tasks { live_tail: None, ended_mark: 0, rows: List::from_boxed(goals.into()), more: false },
            ended: c::TaskPage {
                ended_mark: 0,
                live: List::with_capacity(0),
                live_after: None,
                ended: c::EndedGroup::Rows {
                    rows: List::from_boxed(Box::new([progress_goal(
                        ENDED_PROGRESS_GOAL,
                        b"Sign-in flow",
                        c::ChipPhase::Ended,
                    )])),
                    after: None,
                    cut: false,
                },
            },
        }),
        decisions: None,
    };
    let (mut root, _, work) = f::home::home_documents_with_work_watch(
        forge_rows(true),
        true,
        true,
        Some(NeedsFixture { objects: &[], delivered: true, decided: true }),
        None,
        Some(&[]),
        true,
        Some(&fixture),
    );
    let mut rows = List::uncapped();
    for goal in goals {
        rows.push(goal.clone()).unwrap();
    }
    for queue in &fixture.changes.as_ref().unwrap().queues {
        for change in &queue.changes {
            let mut line = super::work::rooted(change.task, &change.title, b"change");
            line.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
            rows.push(line).unwrap();
        }
    }
    deliver(
        &mut root,
        work.unwrap(),
        c::Delivery::Tasks(Box::new(c::Tasks { live_tail: None, ended_mark: 0, rows, more: false })),
    );
    choose_brief(&mut root);
    root
}

fn progress_goals() -> [c::TaskLine; 2] {
    let mut active =
        progress_goal(ACTIVE_PROGRESS_GOAL, b"Preferences layout", c::ChipPhase::Active(c::RunStage::Idle));
    active.delegates_done = 1;
    active.delegates_total = 3;
    active.ordinary_delegates = c::OrdinaryDelegates { done: 1, running: 1, waiting: 1, total: 3 };
    active.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::goal_part(
        Some((b"The menu now fits.", PROGRESS_NOW)),
        None,
    )]));
    let waiting = progress_goal(
        WAITING_PROGRESS_GOAL,
        b"Settings links",
        c::ChipPhase::Waiting {
            dependencies: List::from_boxed(Box::new([ACTIVE_PROGRESS_GOAL])),
            more: false,
            holds: false,
        },
    );
    [active, waiting]
}

fn five_progress_pieces(status: w::ProjectStatus) -> d::Domain {
    let mut changes = f::home::empty_changes();
    changes.landed_default = List::from_boxed(Box::new([w::ChangesLanded {
        work: None,
        task: LANDED_PROGRESS_CHANGE,
        title: b"Fix fit".as_slice().into(),
        at: STATUS_NOW - STATUS_MINUTE,
        commit: [1; 32],
        default_branch: true,
        goal: None,
        chat: None,
        milestone: None,
        signed: List::with_capacity(0),
    }]));
    let mut queued = List::uncapped();
    for (task, title) in [
        (QUEUED_PROGRESS_CHANGE, b"Fix font".as_slice()),
        (NEWER_PROGRESS_CHANGE, b"Fix alignment"),
        (NEWEST_PROGRESS_CHANGE, b"Fix colour"),
    ] {
        queued
            .push(w::ChangesQueued {
                task,
                title: title.into(),
                goal: None,
                chat: None,
                milestone: None,
                ready_since: STATUS_NOW - STATUS_MINUTE,
                checks_since: None,
            })
            .unwrap();
    }
    changes.queues = List::from_boxed(Box::new([w::ChangesQueue {
        batch: List::with_capacity(0),
        waiting: 0,
        home: false,
        way: w::Way::Queue,
        in_flight: None,
        repository: b"owner/repo".as_slice().into(),
        branch: b"main".as_slice().into(),
        red: false,
        changes: queued,
    }]));
    progress_home(Some(status), &progress_goals(), changes)
}

fn progress_nodes(tree: &skein_ui::Tree) -> Box<[&skein_ui::Node]> {
    children(subtree(tree, styled(tree, crate::look::HOME_PROGRESS).id))
}

fn assert_progress_link(view: &mut crate::View, node: &skein_ui::Node) {
    assert_eq!(node.role, Role::Link);
    assert_eq!(node.name.as_deref(), Some(b"Work".as_slice()));
    assert_eq!(
        crate::act(view, node.id, Act::Press),
        Some(d::Action::Pages(d::pages::Act::OpenDashboard { project: f::PROJECT })),
    );
}

fn assert_progress_head_work(view: &mut crate::View, head: skein_ui::NodeId) {
    let head = children(subtree(view.tree(), head));
    assert_eq!(head.len(), 2);
    let work = head[1].clone();
    assert_progress_link(view, &work);
}

fn assert_progress_empty_rows(nodes: &[&skein_ui::Node]) {
    assert_eq!(nodes.len(), 3, "one entry leaves three empty slots");
    for node in nodes {
        assert_eq!(node.styles.as_slice(), &[crate::look::HOME_EMPTY_ROW]);
        assert_eq!(node.size, 1);
    }
}

#[test]
fn home_progress_shows_nothing_in_the_first_rows_room() {
    let root = progress_home(None, &[], f::home::empty_changes());
    for browser in [true, false] {
        let view = status_view(&root, browser);
        let tree = view.tree();
        let part = progress_nodes(tree);
        let head = children(subtree(tree, part[0].id));
        assert_eq!(head.len(), 1, "nothing at the right of the head");
        let note = part[1];
        assert_eq!(note.styles.as_slice(), &[crate::look::HOME_PROGRESS_NOTE]);
        assert_eq!(f::nodes_text(subtree(tree, note.id)).as_ref(), b"Nothing in flight.");
        if browser {
            assert_progress_empty_rows(&part[2..]);
        } else {
            assert_eq!(part.len(), 2);
            contains(&printed(&view), "Nothing in flight.\n");
        }
    }
}

struct ProgressExpected<'a> {
    title: &'a str,
    tag: &'a str,
    count: Option<&'a str>,
    state: &'a str,
}

#[expect(clippy::manual_find, reason = "the fixture finds the style without an iterator closure")]
fn progress_field(nodes: &[skein_ui::Node], style: skein_ui::Style) -> Option<&skein_ui::Node> {
    for node in nodes {
        if node.styles.as_slice().contains(&style) {
            return Some(node);
        }
    }
    None
}

fn assert_progress_rows(tree: &skein_ui::Tree, rows: &[&skein_ui::Node], expected: &[ProgressExpected<'_>]) {
    use crate::look;
    assert_eq!(rows.len(), expected.len());
    for (row, want) in rows.iter().zip(expected) {
        assert_eq!(row.role, Role::Slot);
        assert_eq!(row.styles.as_slice(), &[look::FLIGHT_LINE]);
        let fields = subtree(tree, row.id);
        let find = |style| progress_field(fields, style);
        if want.tag.is_empty() {
            assert!(find(look::FLIGHT_TAG).is_none());
        } else {
            let tag = find(look::FLIGHT_TAG).unwrap();
            assert_eq!(tag.role, Role::Text, "Brief never opens direct tasks");
            assert_eq!(f::nodes_text(subtree(tree, tag.id)).as_ref(), want.tag.as_bytes());
        }
        let name = find(look::FLIGHT_LINK).unwrap();
        assert_eq!(name.role, Role::Link);
        assert_eq!(name.name.as_deref(), Some(want.title.as_bytes()));
        let count = find(look::FLIGHT_COUNT);
        if let Some(expected) = want.count {
            assert_eq!(f::nodes_text(subtree(tree, count.unwrap().id)).as_ref(), expected.as_bytes());
        } else {
            assert!(count.is_none());
        }
        let state = find(look::FLIGHT_STATE).unwrap();
        assert_eq!(f::nodes_text(subtree(tree, state.id)).as_ref(), want.state.as_bytes());
    }
}

#[test]
fn home_progress_draws_a_goals_work_line_before_status() {
    let [active, _] = progress_goals();
    let root = progress_home(None, &[active], f::home::empty_changes());
    let mut view = status_view(&root, true);
    let tree = view.tree();
    let part = progress_nodes(tree);
    let head = part[0].id;
    assert_progress_rows(
        tree,
        &part[1..2],
        &[ProgressExpected { title: "Preferences layout", tag: "goal", count: Some("1 / 3"), state: "moving" }],
    );
    assert_progress_empty_rows(&part[2..]);
    assert_progress_head_work(&mut view, head);
    assert_action(
        &mut view,
        Role::Link,
        b"Preferences layout",
        d::pages::Act::Go { address: Address::Work { task: ACTIVE_PROGRESS_GOAL } },
    );
    let terminal = printed(&status_view(&root, false));
    contains(&terminal, "Preferences layout · 1 / 3 · moving\n");
    absent(&terminal, "The menu now fits.");
}

#[test]
fn home_progress_uses_works_state_for_a_closing_goal() {
    use w::GoalClosing::{Closing, Landing, Resolving};
    for (closing, held, state, terminal_line) in [
        (Closing, false, "moving", "Preferences layout · 1 / 3 · moving\n"),
        (Landing, false, "landing", "Preferences layout · 1 / 3 · landing\n"),
        (Resolving, false, "repairing", "Preferences layout · 1 / 3 · repairing\n"),
        (Closing, true, "stuck", "Preferences layout · 1 / 3 · stuck\n"),
        (Landing, true, "stuck", "Preferences layout · 1 / 3 · stuck\n"),
        (Resolving, true, "stuck", "Preferences layout · 1 / 3 · stuck\n"),
    ] {
        let [mut active, _] = progress_goals();
        let attention = held.then_some(w::Attention::ForgeHeld(w::AttentionForgeHeld {
            since: PROGRESS_NOW.as_nanos(),
            hold: w::Hold::Repairs,
        }));
        active.parts = List::from_boxed(Box::new([super::work::work_part(attention, closing, 0)]));
        let root = progress_home(None, &[active], f::home::empty_changes());
        let view = status_view(&root, true);
        let tree = view.tree();
        let part = progress_nodes(tree);
        assert_progress_rows(
            tree,
            &part[1..2],
            &[ProgressExpected { title: "Preferences layout", tag: "goal", count: Some("1 / 3"), state }],
        );
        contains(&printed(&status_view(&root, false)), terminal_line);
    }
}

#[test]
fn home_progress_draws_four_pieces_in_works_order() {
    let root = super::work::home_progress_with_milestone();
    let view = status_view(&root, true);
    let tree = view.tree();
    let part = progress_nodes(tree);
    assert_progress_rows(
        tree,
        &part[1..],
        &[
            ProgressExpected { title: "membership-handoff", tag: "goal", count: Some("6 / 9"), state: "needs you" },
            ProgressExpected { title: "Witness rejoin test", tag: "change", count: None, state: "stuck" },
            ProgressExpected { title: "Store shape", tag: "gather", count: Some("2 / 3"), state: "moving" },
            ProgressExpected { title: "The comment is stale", tag: "change", count: None, state: "building" },
        ],
    );
}

#[test]
fn home_progress_discloses_live_and_ended_pieces_by_old_purposes() {
    use crate::look;
    use skein_ui::{Fraction, State};
    let mut status = brief_parts(5, BRIEF_LEDE, PROGRESS_BRIEF_AT);
    status.previous = Some(PROGRESS_BRIEF_AT + STATUS_MINUTE);
    status.writing = true;
    status.main = 5;
    status.seen_main = 5;
    status.brief.as_mut().unwrap().purposes = List::from_boxed(Box::new([
        progress_purpose(
            b"Settings page",
            &[ACTIVE_PROGRESS_GOAL, UNREAD_PROGRESS_TASK, WAITING_PROGRESS_GOAL, ENDED_PROGRESS_GOAL],
        ),
        progress_purpose(b"Sign-in", &[ENDED_PROGRESS_GOAL]),
        progress_purpose(b"Fixes", &[LANDED_PROGRESS_CHANGE, ACTIVE_PROGRESS_GOAL, QUEUED_PROGRESS_CHANGE]),
        progress_purpose(b"Other work", &[UNREAD_PROGRESS_TASK]),
    ]));
    let root = five_progress_pieces(status);
    let view = home_view_at(&root, true, PROGRESS_NOW);
    let tree = view.tree();
    let part = progress_nodes(tree);
    contains(&f::nodes_text(subtree(tree, part[0].id)), "Grouped by the status agent at 18:02");
    assert_eq!(part.len(), 5, "head and four purposes");
    let purpose = part[1];
    assert_eq!(purpose.role, Role::Disclosure);
    assert_eq!(purpose.styles.as_slice(), &[look::HOME_PURPOSE]);
    let fields = children(subtree(tree, purpose.id));
    assert!(fields[0].styles.as_slice().contains(&look::HOME_PURPOSE_LINE));
    assert!(fields[0].states.as_slice().contains(&State::ShownFolded));
    let line = children(subtree(tree, fields[0].id));
    assert_eq!(line[0].styles.as_slice(), &[look::HOME_PURPOSE_CARET]);
    assert_eq!(line[1].styles.as_slice(), &[look::HOME_PURPOSE_NAME]);
    assert_eq!(line[2].styles.as_slice(), &[look::FLIGHT_BAR, look::FLIGHT_SEGMENTS]);
    assert_eq!(line[2].fraction, Some(Fraction { done: 1, total: 3 }));
    let bar = children(subtree(tree, line[2].id));
    let shares = children(subtree(tree, bar[0].id));
    assert_eq!(shares.len(), 3);
    for (share, style) in shares.iter().zip([look::FLIGHT_DONE, look::FLIGHT_LIVE, look::FLIGHT_WAITING]) {
        assert_eq!(share.styles.as_slice(), &[look::FLIGHT_SHARE, style]);
    }
    assert_eq!(line[3].styles.as_slice(), &[look::FLIGHT_COUNT]);
    assert_eq!(f::nodes_text(subtree(tree, line[3].id)).as_ref(), b"1 / 3");
    assert_eq!(line[4].styles.as_slice(), &[look::FLIGHT_STATE, look::FLIGHT_MUTED]);
    assert_eq!(line[4].hint.as_deref(), Some(b"1 moving, 1 waiting, 1 done".as_slice()));
    assert_eq!(f::nodes_text(subtree(tree, line[4].id)).as_ref(), b"waiting");
    assert_eq!(fields[1].styles.as_slice(), &[look::FLIGHT_ROWS, look::HOME_PURPOSE_PIECES]);
    let pieces = children(subtree(tree, fields[1].id));
    assert_progress_rows(
        tree,
        &pieces,
        &[
            ProgressExpected { title: "Preferences layout", tag: "goal", count: Some("1 / 3"), state: "moving" },
            ProgressExpected { title: "Settings links", tag: "goal", count: None, state: "waiting" },
            ProgressExpected { title: "Sign-in flow", tag: "goal", count: None, state: "✓ done" },
        ],
    );
    let ended = subtree(tree, pieces[2].id);
    assert!(progress_field(ended, look::FLIGHT_BAR).is_none());
    let landed = progress_field(subtree(tree, part[2].id), look::FLIGHT_STATE).unwrap();
    assert_eq!(landed.styles.as_slice(), &[look::FLIGHT_STATE, look::FLIGHT_GOOD]);
    assert_eq!(landed.hint.as_deref(), Some(b"1 done".as_slice()));
    assert!(progress_field(subtree(tree, landed.id), look::FLIGHT_CHECK).is_some());
    let fixes = subtree(tree, part[3].id);
    let landing = progress_field(fixes, look::FLIGHT_STATE).unwrap();
    assert_eq!(landing.styles.as_slice(), &[look::FLIGHT_STATE, look::FLIGHT_GOOD]);
    assert_eq!(landing.hint.as_deref(), Some(b"1 landing, 1 moving, 1 landed".as_slice()));
    let pieces = children(subtree(tree, progress_field(fixes, look::HOME_PURPOSE_PIECES).unwrap().id));
    let landed_piece = subtree(tree, pieces[0].id);
    assert!(progress_field(landed_piece, look::FLIGHT_BAR).is_none());
    assert!(progress_field(landed_piece, look::FLIGHT_COUNT).is_none());
    assert!(progress_field(landed_piece, look::FLIGHT_CHECK).is_some());
    let empty = children(subtree(tree, part[4].id));
    let empty = children(subtree(tree, empty[0].id));
    assert_eq!(empty.len(), 3, "empty track, no count or state");
    assert!(empty[2].styles.as_slice().contains(&look::FLIGHT_EMPTY));

    let terminal = printed(&home_view_at(&root, false, PROGRESS_NOW));
    contains(&terminal, "Grouped by the status agent at 18:02");
    contains(&terminal, "Settings page · 1 / 3 · waiting · Preferences layout, Settings links, Sign-in flow\n");
    contains(&terminal, "Sign-in · 1 / 1 · ✓ landed · Sign-in flow\n");
    contains(&terminal, "Fixes · 1 / 3 · landing · Fix fit, Preferences layout, Fix font\n");
    contains(&terminal, "Other work\n");
}

#[test]
fn home_progress_purpose_bars_switch_after_eight_units() {
    use crate::look;
    use skein_ui::Fraction;
    // Each live goal contributes one unit, alongside the fixture's ended goal.
    const FIRST: u64 = 860;
    const LIVE_AT_LIMIT: u64 = 7;
    const LIVE_PAST_LIMIT: u64 = 8;
    for (live, segmented) in [(LIVE_AT_LIMIT, true), (LIVE_PAST_LIMIT, false)] {
        let mut goals = List::uncapped();
        let mut pieces = List::uncapped();
        pieces.push(ENDED_PROGRESS_GOAL).unwrap();
        for task in FIRST..FIRST + live {
            goals.push(progress_goal(task, b"Preferences", c::ChipPhase::Active(c::RunStage::Idle))).unwrap();
            pieces.push(task).unwrap();
        }
        let mut status = brief_parts(5, BRIEF_LEDE, PROGRESS_BRIEF_AT);
        status.brief.as_mut().unwrap().purposes =
            List::from_boxed(Box::new([progress_purpose(b"Settings", pieces.as_slice())]));
        let root = progress_home(Some(status), goals.as_slice(), f::home::empty_changes());
        let view = home_view_at(&root, true, PROGRESS_NOW);
        let tree = view.tree();
        let purpose = progress_nodes(tree)[1];
        let bar = progress_field(subtree(tree, purpose.id), look::FLIGHT_BAR).unwrap();
        let total = live + 1;
        assert_eq!(bar.fraction, Some(Fraction { done: 1, total }));
        assert_eq!(bar.styles.as_slice().contains(&look::FLIGHT_SEGMENTS), segmented);
        let track = children(subtree(tree, bar.id));
        let shares = children(subtree(tree, track[0].id));
        if segmented {
            assert_eq!(shares.len(), usize::try_from(total).unwrap());
        } else {
            assert_eq!(shares.len(), 2);
            let [done_share, live_share] = shares.as_ref() else { unreachable!("two shares") };
            assert_eq!(done_share.fraction, Some(Fraction { done: 1, total }));
            assert_eq!(live_share.fraction, Some(Fraction { done: live, total }));
        }
    }
}

#[test]
fn home_progress_keeps_three_rows_and_links_the_rest() {
    let status = brief_parts(5, BRIEF_LEDE, PROGRESS_BRIEF_AT);
    let root = five_progress_pieces(status);
    let mut view = status_view(&root, true);
    let mut terminal = status_view(&root, false);
    let tree = view.tree();
    let part = progress_nodes(tree);
    assert_progress_rows(
        tree,
        &part[1..4],
        &[
            ProgressExpected { title: "Fix colour", tag: "change", count: None, state: "landing" },
            ProgressExpected { title: "Fix alignment", tag: "change", count: None, state: "landing" },
            ProgressExpected { title: "Fix font", tag: "change", count: None, state: "landing" },
        ],
    );
    let head = part[0].id;
    for shell in [&mut view, &mut terminal] {
        let tree = shell.tree();
        let part = progress_nodes(tree);
        assert_eq!(part.len(), 5, "heading, three pieces and one note");
        let note = part[4];
        assert_eq!(note.styles.as_slice(), &[crate::look::HOME_PROGRESS_NOTE]);
        assert_eq!(f::nodes_text(subtree(tree, note.id)).as_ref(), "2 more in flight · Work".as_bytes());
        let work = (*children(subtree(tree, note.id)).last().unwrap()).clone();
        assert_progress_link(shell, &work);
    }
    assert_progress_head_work(&mut view, head);
    contains(&printed(&terminal), "2 more in flight · ");
}

#[test]
fn each_progress_work_link_opens_dashboard_without_reading_the_brief() {
    use d::pages::home::{Mode, Status, facts};
    let project = f::PROJECT;
    for link_index in [0, 1] {
        let status = brief_parts(5, BRIEF_LEDE, PROGRESS_BRIEF_AT);
        let mut root = five_progress_pieces(status);
        let before = facts(&root, project, PROGRESS_NOW);
        assert_eq!(before.mode, Mode::Brief);
        let Status::Shown(status) = before.status else { panic!("a delivered status") };
        assert!(status.brief.is_some() && status.read.is_none());
        let mut view = status_view(&root, true);
        let progress = styled(view.tree(), crate::look::HOME_PROGRESS);
        let mut links = List::with_capacity(2);
        for node in subtree(view.tree(), progress.id) {
            if node.role == Role::Link && node.name.as_deref() == Some(b"Work") {
                links.push(node.id).unwrap();
            }
        }
        assert_eq!(links.len(), 2);
        let link = *links.get(link_index).unwrap();
        let href = crate::href(&mut view, link, root.pages().me(root.client()));
        let event = crate::act_event(&mut view, link, Act::Press).expect("Progress link acts");
        f::root_event(&mut root, event);
        assert_eq!(root.pages().address(), &Address::Home { project });
        let after = facts(&root, project, PROGRESS_NOW);
        assert_eq!(after.mode, Mode::Dashboard);
        assert_eq!(href.as_deref(), Some(b"/Shop?view=dashboard".as_slice()));
        let Status::Shown(status) = after.status else { panic!("the same status") };
        assert!(status.brief.is_some() && status.read.is_none());
        for browser in [true, false] {
            let view = status_view(&root, browser);
            let tree = view.tree();
            let dashboard = f::find(tree, Role::Button, b"Dashboard").expect("Dashboard mode switch");
            assert!(tree.find(dashboard).unwrap().states.as_slice().contains(&skein_ui::State::Pressed));
            assert!(styled(tree, crate::look::HOME_TILES).size > 1);
            assert!(f::find(tree, Role::Region, b"Progress").is_none());
            let mut home = 0_u32;
            for node in tree.nodes() {
                if node.role == Role::Link && node.name.as_deref() == Some(b"Home") {
                    assert!(node.states.as_slice().contains(&skein_ui::State::Current));
                    home = home.checked_add(1).unwrap();
                }
            }
            assert_eq!(home, if browser { 2 } else { 1 });
        }
    }
}

#[test]
fn home_progress_draws_grouping_rows_only_in_the_browser() {
    use crate::look;
    const PALE_ROWS: usize = 3;
    const COLUMNS: usize = 3;
    let mut status = brief_parts(5, BRIEF_LEDE, PROGRESS_BRIEF_AT);
    status.writing = true;
    let root = five_progress_pieces(status);
    for browser in [true, false] {
        let view = status_view(&root, browser);
        let tree = view.tree();
        let part = progress_nodes(tree);
        let head = children(subtree(tree, part[0].id));
        assert_eq!(head.len(), 2);
        assert_eq!(head[1].role, Role::Text);
        assert_eq!(f::nodes_text(subtree(tree, head[1].id)).as_ref(), b"Being grouped");
        if browser {
            let (rows, empty) = part[1..].split_at_checked(PALE_ROWS).expect("three pale rows");
            for row in rows {
                assert_eq!(row.role, Role::Slot);
                assert_eq!(row.styles.as_slice(), &[look::HOME_PALE_ROW]);
                assert!(row.name.is_none() && row.binding.is_none() && row.text.is_empty());
                let columns = children(subtree(tree, row.id));
                assert_eq!(columns.len(), COLUMNS);
                for bar in columns {
                    assert_empty_shape(bar, look::HOME_PALE);
                }
            }
            assert_eq!(empty.len(), 1, "the fourth room stays empty");
            assert_eq!(empty[0].styles.as_slice(), &[look::HOME_EMPTY_ROW]);
            assert_eq!(empty[0].size, 1);
        } else {
            assert_eq!(part.len(), 1, "the terminal draws the head alone");
            contains(&printed(&view), "Being grouped\n");
        }
    }
}

const DASHBOARD_WALL: skein_lib::Wall = skein_lib::Wall::from_nanos(STATUS_NOW + (18 * 60 + 24) * STATUS_MINUTE);
const SETTINGS_PIECE: u64 = 812;
const SAVE_CHANGE: u64 = 901;
const FIRST_INDEPENDENT: u64 = 905;
// Eight independent changes and one way root, plus its older duplicate.
const INDEPENDENT_TITLES: [&[u8]; 8] = [
    b"Independent 1",
    b"Independent 2",
    b"Independent 3",
    b"Independent 4",
    b"Independent 5",
    b"Independent 6",
    b"Independent 7",
    b"Independent 8",
];
const NOW_LANDING: u64 = STATUS_NOW + 18 * 60 * STATUS_MINUTE;

fn dashboard_rows_home() -> d::Domain {
    let sample = w::ChangesLanded {
        work: Some(w::WorkLanding {
            piece: w::ChangeFrom { task: SETTINGS_PIECE, title: b"Settings saving".as_slice().into() },
            inside: None,
        }),
        task: SAVE_CHANGE,
        title: b"Persist settings".as_slice().into(),
        at: NOW_LANDING,
        goal: None,
        chat: None,
        milestone: None,
        signed: List::with_capacity(0),
        default_branch: true,
        commit: [1; 32],
    };
    let mut landings = List::uncapped();
    landings.push(sample.clone()).unwrap();
    landings
        .push(w::ChangesLanded { task: SAVE_CHANGE + 1, at: NOW_LANDING - STATUS_MINUTE, ..sample.clone() })
        .unwrap();
    for (index, &title) in INDEPENDENT_TITLES.iter().enumerate() {
        let index = u64::try_from(index).unwrap();
        let minute = index.checked_add(1).unwrap().checked_mul(STATUS_MINUTE).unwrap();
        landings
            .push(w::ChangesLanded {
                task: FIRST_INDEPENDENT.checked_add(index).unwrap(),
                title: title.into(),
                at: NOW_LANDING.checked_add(minute).unwrap(),
                work: None,
                ..sample.clone()
            })
            .unwrap();
    }
    let panel = w::ChangesPanel { landed_default: landings, ..f::home::empty_changes() };
    let mut goal = work_tile_goal(
        TILE_WORK,
        c::ChipPhase::Active(c::RunStage::Running { attempt: 1 }),
        w::GoalClosing::None,
        None,
    );
    goal.delegates_total = 1;
    goal.chip.title = f::task::document_words(b"Live preferences");
    work_tile_root_with_changes(&[goal], &[], panel)
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the fixture inspects headings, rows and the disclosure subtree in order"
)]
fn dashboard_lists_work_below_tiles_without_an_extra_chart() {
    use crate::look;
    const FLIGHT: &[u8] = "In flight · 1".as_bytes();
    const LANDED: &[u8] = "Landed, last 24 h · 9".as_bytes();
    const FOLD: &[u8] = b"1 more in the last 24 hours";
    let mut root = dashboard_rows_home();
    let mut browser = home_view_at(&root, true, DASHBOARD_WALL);
    let tree = browser.tree();
    let main = children(main_nodes(tree));
    let list = styled(tree, look::HOME_LIST);
    let at = main.iter().position(|node| node.id == list.id).unwrap();
    assert!(subtree(tree, main[at - 1].id).iter().any(|node| node.styles.as_slice().contains(&look::HOME_TILES)));
    let sections = children(subtree(tree, list.id));
    assert_eq!(
        sections.iter().map(|node| node.name.as_deref().unwrap()).collect::<Box<[_]>>().as_ref(),
        [FLIGHT, LANDED]
    );
    for (section, heading) in sections.iter().zip([FLIGHT, LANDED]) {
        assert_eq!(section.role, Role::Region);
        assert!(
            subtree(tree, section.id)
                .iter()
                .any(|node| { node.role == Role::Heading { level: 2 } && node.name.as_deref() == Some(heading) })
        );
    }
    let landed = subtree(tree, sections[1].id);
    let fold =
        landed.iter().position(|node| node.role == Role::Disclosure && node.name.as_deref() == Some(FOLD)).unwrap();
    let rows =
        |nodes: &[skein_ui::Node]| nodes.iter().filter(|n| n.styles.as_slice().contains(&look::WORK_DAY_ROW)).count();
    assert_eq!(rows(&landed[..fold]), INDEPENDENT_TITLES.len());
    assert_eq!(rows(&landed[fold..]), 1);
    let links = landed.iter().filter(|node| node.role == Role::Link).map(|node| node.name.as_deref().unwrap());
    let expected = [b"Changes".as_slice()]
        .into_iter()
        .chain(INDEPENDENT_TITLES.into_iter().rev())
        .chain([b"Settings saving".as_slice()]);
    assert!(links.eq(expected), "newest first, keeping one row per piece");
    for style in [look::WORK_INTRO, look::WORK_HEADLINE, look::WORK_LANDING, look::HOME_PROGRESS] {
        assert!(main_nodes(tree).iter().all(|node| !node.styles.as_slice().contains(&style)));
    }
    assert_eq!(
        main_nodes(tree).iter().filter(|node| node.styles.as_slice().contains(&look::HOME_TILE_HOUR)).count(),
        24
    );
    absent(&f::main_text(tree), "Latest");
    assert_action(
        &mut browser,
        Role::Link,
        b"Live preferences",
        d::pages::Act::Go { address: Address::Work { task: TILE_WORK } },
    );
    assert_action(&mut browser, Role::Link, b"Changes", d::pages::Act::Go { address: QUEUE_ADDRESS });
    let terminal = home_view_at(&root, false, DASHBOARD_WALL);
    for text in ["In flight · 1", "Landed, last 24 h · 9", "Settings saving", "Live preferences"] {
        contains(&printed(&terminal), text);
    }
    choose_brief(&mut root);
    for browser in [true, false] {
        let view = home_view_at(&root, browser, DASHBOARD_WALL);
        let tree = view.tree();
        let list = children(subtree(tree, styled(tree, look::HOME_LIST).id));
        assert_eq!(list.len(), 1);
        assert!(list[0].styles.as_slice().contains(&look::HOME_PROGRESS));
        for text in ["In flight · 1", "Landed, last 24 h · 9", "Settings saving"] {
            absent(&f::main_text(tree), text);
        }
    }
}

const WRITING_BRIEF: &str = "The status agent is writing your brief";
const DEFERRED_BRIEF: &str = "Your next brief is delayed by the one-hour cooldown.";

fn assert_empty_shape(node: &skein_ui::Node, style: skein_ui::Style) {
    assert_eq!(node.role, Role::Text);
    assert_eq!(node.styles.as_slice(), &[style]);
    assert_eq!(node.size, 1);
    assert!(node.name.is_none() && node.binding.is_none() && node.text.is_empty());
}

fn assert_writing_brief(view: &crate::View, browser: bool, elapsed: Option<&str>) {
    use crate::look;
    const PALE_POINTS: usize = 4;
    let tree = view.tree();
    let byline = styled(tree, look::HOME_WRITING);
    assert_eq!(byline.role, Role::Paragraph);
    assert!(byline.styles.as_slice().contains(&look::HOME_BYLINE));
    let byline = subtree(tree, byline.id);
    let parts = children(byline);
    if let Some(elapsed) = elapsed {
        assert_writing_time(view, elapsed);
    } else {
        assert_eq!(f::nodes_text(byline).as_ref(), WRITING_BRIEF.as_bytes());
        for part in &parts {
            assert!(!part.styles.as_slice().contains(&look::HOME_WRITING_TIME));
        }
    }
    let part_count = match (browser, elapsed.is_some()) {
        (true, true) => 3, // Spinner, words, time.
        (true, false) | (false, true) => 2,
        (false, false) => 1, // Words alone.
    };
    assert_eq!(parts.len(), part_count);
    let points = children(subtree(tree, styled(tree, look::HOME_POINTS).id));
    if browser {
        assert_empty_shape(parts[0], look::HOME_SPINNER);
        assert_eq!(points.len(), PALE_POINTS);
        for point in points {
            assert_eq!(point.role, Role::Item);
            assert_eq!(point.styles.as_slice(), []);
            let bars = children(subtree(tree, point.id));
            assert_eq!(bars.len(), 1);
            assert_empty_shape(bars[0], look::HOME_PALE);
        }
    } else {
        assert!(points.is_empty(), "the terminal draws no blank points");
        if elapsed.is_none() {
            contains(&printed(view), "The status agent is writing your brief\n");
        }
    }
}

#[test]
fn home_brief_uses_the_unpaid_point_or_writing_byline() {
    for unpaid in [true, false] {
        let mut status = status_parts();
        status.brief = None;
        status.unpaid = unpaid;
        status.writing = true;
        status.brief_deferred = true;
        let root = status_home(status, false, false, false);
        for browser in [false, true] {
            let mut view = status_view(&root, browser);
            let text = f::main_text(view.tree());
            absent(&text, DEFERRED_BRIEF);
            if unpaid {
                let points = styled(view.tree(), crate::look::HOME_POINTS);
                let points = subtree(view.tree(), points.id);
                let unpaid = children(points)[0];
                assert_eq!(unpaid.role, Role::Item);
                assert_eq!(unpaid.styles.as_slice(), []);
                contains(&f::nodes_text(points), "No brief: no account pays for your work here. Accounts");
                if !browser {
                    contains(&printed(&view), "- No brief: no account pays for your work here.");
                }
                assert_action(&mut view, Role::Link, b"Accounts", d::pages::Act::Go { address: Address::Accounts });
                absent(&text, WRITING_BRIEF);
                for node in view.tree().nodes() {
                    assert!(!node.styles.as_slice().contains(&crate::look::HOME_PALE));
                }
            } else {
                assert_writing_brief(&view, browser, None);
                absent(&text, "No brief:");
            }
        }
    }
}

fn assert_no_writing_shapes(view: &crate::View) {
    use crate::look;
    for node in main_nodes(view.tree()) {
        for style in [look::HOME_WRITING, look::HOME_SPINNER, look::HOME_PALE] {
            assert!(!node.styles.as_slice().contains(&style));
        }
    }
}

#[test]
fn a_deferred_brief_writes_and_arrives_in_place() {
    use crate::look;
    use f::home::{deliver_status, home_status_entry};
    const HEADLINE: &[u8] = b"Two pieces of work landed since your last sitting.";
    const WRITTEN: &str = "Written by the status agent at 00:00";
    const NEW_POINT: &str = "Settings now save correctly.";
    const LAST_SITTING: u64 = STATUS_NOW - 30 * STATUS_MINUTE;
    const OLD_BRIEF: u64 = STATUS_NOW - 60 * STATUS_MINUTE;
    const ELAPSED: u64 = 40 * WRITING_SECOND;
    let (mut root, watch, _) = home_status_entry();
    let mut status = brief_parts(status_parts().seen_main, BRIEF_LEDE, OLD_BRIEF);
    status.previous = Some(LAST_SITTING);
    status.brief_deferred = true;
    deliver_status(&mut root, watch, &status);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        let tree = view.tree();
        main_find(tree, Role::Heading { level: 1 }, HEADLINE);
        let byline = styled(tree, look::HOME_BYLINE);
        assert_eq!(byline.styles.as_slice(), &[look::HOME_BYLINE]);
        assert_eq!(f::nodes_text(subtree(tree, byline.id)).as_ref(), DEFERRED_BRIEF.as_bytes());
        let text = f::main_text(tree);
        for hidden in [BRIEF_SENTENCE, BRIEF_LEDE, "Refresh", WRITING_BRIEF] {
            absent(&text, hidden);
        }
        assert_no_writing_shapes(&view);
        contains(&printed(&view), DEFERRED_BRIEF);
    }

    // A later delivery's sitting may move, but this open page keeps its first one.
    status.previous = Some(STATUS_NOW);
    status.seen_main = status.main;
    status.brief_deferred = false;
    status.writing = true;
    status.writing_since = Some(STATUS_NOW - ELAPSED);
    deliver_status(&mut root, watch, &status);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        main_find(view.tree(), Role::Heading { level: 1 }, HEADLINE);
        absent(&f::main_text(view.tree()), DEFERRED_BRIEF);
        assert_writing_brief(&view, browser, Some(" · 40 s"));
        contains(&printed(&view), "The status agent is writing your brief · 40 s");
    }

    status.writing = false;
    status.writing_since = None;
    status.brief = Some(w::StatusBrief {
        points: List::from_boxed(Box::new([NEW_POINT.as_bytes().into()])),
        purposes: List::with_capacity(0),
        at: STATUS_NOW,
        landed: status.landed,
        main: status.main,
        tones: List::with_capacity(0),
    });
    deliver_status(&mut root, watch, &status);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        main_find(view.tree(), Role::Heading { level: 1 }, HEADLINE);
        let text = f::main_text(view.tree());
        contains(&text, NEW_POINT);
        contains(&text, WRITTEN);
        absent(&text, DEFERRED_BRIEF);
        absent(&text, WRITING_BRIEF);
        assert_no_writing_shapes(&view);
    }
}

#[test]
fn findings_only_deferral_opens_brief_unless_read() {
    for (read, pressed) in [(None, b"Brief".as_slice()), (Some(STATUS_NOW), b"Dashboard")] {
        let mut status = status_parts();
        status.main = status.seen_main;
        status.read = read;
        status.brief_deferred = true;
        let root = status_home(status, true, false, false);
        for browser in [false, true] {
            let view = status_view(&root, browser);
            let button = main_find(view.tree(), Role::Button, pressed);
            let node = view.tree().find(button).unwrap();
            assert!(node.states.as_slice().contains(&skein_ui::State::Pressed));
        }
    }
}

const WRITING_SECOND: u64 = 1_000_000_000;
// A fractional start puts elapsed boundaries before the corresponding clock ticks.
const WRITING_SINCE: u64 = STATUS_NOW - WRITING_SECOND / 2;

fn writing_home() -> d::Domain {
    let mut status = status_parts();
    status.writing = true;
    status.writing_since = Some(WRITING_SINCE);
    status_home(status, false, false, false)
}

fn assert_writing_time(view: &crate::View, expected: &str) {
    use crate::look;
    let tree = view.tree();
    let byline = styled(tree, look::HOME_WRITING);
    assert_eq!(byline.role, Role::Paragraph);
    assert!(byline.styles.as_slice().contains(&look::HOME_BYLINE));
    let byline = subtree(tree, byline.id);
    let time = styled(tree, look::HOME_WRITING_TIME);
    assert_eq!(children(byline).last().unwrap().id, time.id);
    assert_eq!(time.role, Role::Text);
    assert_eq!(f::nodes_text(subtree(tree, time.id)).as_ref(), expected.as_bytes());
    assert_eq!(f::nodes_text(byline).strip_prefix(WRITING_BRIEF.as_bytes()), Some(expected.as_bytes()));
}

#[test]
fn home_writing_byline_shows_whole_seconds_then_whole_minutes() {
    use skein_lib::Wall;
    assert_eq!(crate::look::NAMES.style(crate::look::HOME_WRITING_TIME), Some(b"temper-home-writing-time".as_slice()));
    let root = writing_home();
    for (wall, expected) in [
        (WRITING_SINCE - WRITING_SECOND, " · 0 s"),
        (WRITING_SINCE, " · 0 s"),
        (WRITING_SINCE + 40 * WRITING_SECOND, " · 40 s"),
        (WRITING_SINCE + STATUS_MINUTE - WRITING_SECOND / 10, " · 59 s"),
        (WRITING_SINCE + STATUS_MINUTE, " · 1 min"),
        (WRITING_SINCE + 2 * STATUS_MINUTE - WRITING_SECOND, " · 1 min"),
        (WRITING_SINCE + 60 * STATUS_MINUTE - WRITING_SECOND, " · 59 min"),
    ] {
        let view = home_view_at(&root, true, Wall::from_nanos(wall));
        assert_writing_time(&view, expected);
    }
}

#[test]
fn home_writing_browser_wakes_when_the_elapsed_figure_changes() {
    use skein_lib::Wall;
    let root = writing_home();
    for (start, next, expected) in [
        (WRITING_SINCE + 40 * WRITING_SECOND, WRITING_SINCE + 41 * WRITING_SECOND, " · 41 s"),
        (WRITING_SINCE + 2 * STATUS_MINUTE - WRITING_SECOND, WRITING_SINCE + 2 * STATUS_MINUTE, " · 2 min"),
    ] {
        let mut view = home_view_at(&root, true, Wall::from_nanos(start + WRITING_SECOND / 4));
        let next = Wall::from_nanos(next);
        assert_eq!(view.next_change(), Some(next));
        crate::build(&mut view, &root, next, &mut Queue::uncapped());
        assert_writing_time(&view, expected);
    }
}

#[test]
fn home_writing_terminal_prints_one_line_and_wakes_each_minute() {
    use skein_lib::Wall;
    let root = writing_home();
    let mut view = home_view_at(&root, false, Wall::from_nanos(WRITING_SINCE + 40 * WRITING_SECOND));
    contains(&printed(&view), "The status agent is writing your brief · 40 s\n");
    let next = Wall::from_nanos(WRITING_SINCE + STATUS_MINUTE);
    assert_eq!(view.next_change(), Some(next));
    crate::build(&mut view, &root, next, &mut Queue::uncapped());
    contains(&printed(&view), "The status agent is writing your brief · 1 min\n");
}

const FOUR_MINUTES: skein_lib::Wall = skein_lib::Wall::from_nanos(240_000_000_000);

const COPY_ADDRESSES: [&[u8]; 2] = [b"https://github.com/acme/widget", b"https://github.com/acme/other"];

pub(super) fn needs_section(page: &f::ReadPage, group: c::InboxReadGroup) -> Token {
    for (token, read) in page.reads.iter().rev() {
        if let c::Read::Inbox { group: asked, .. } = read
            && *asked == group
        {
            return *token;
        }
    }
    panic!("section read")
}

pub(super) fn answer_needs(page: &mut f::ReadPage, count: u32, after: Option<c::Cursor>) {
    let mut rows = List::with_capacity(count);
    for number in 1..=count {
        rows.push(temper_fixtures::client_documents::entry(
            c::ObjectKey::Question { task: f::INBOX_TASK, message: u64::from(number) },
            f::PROJECT,
            u64::from(number),
            f::NOW,
            None,
        ))
        .unwrap();
    }
    let read = needs_section(page, c::InboxReadGroup::Needs);
    page.answer(
        read,
        c::ReadResult::Value(c::ReadValue::Inbox(Box::new(c::InboxPage {
            rows,
            after,
            before: None,
            cut: false,
            selection: None,
        }))),
    );
}

#[expect(clippy::disallowed_methods, reason = "the test collects direct section styles in document order")]
fn section_styles(tree: &skein_ui::Tree) -> Box<[skein_ui::Style]> {
    children(main_nodes(tree))
        .iter()
        .filter(|node| !node.styles.as_slice().contains(&crate::look::ASK_LINE))
        .map(|node| node.styles.as_slice()[0])
        .collect()
}

#[test]
fn chats_keep_live_then_ended_status_age_names_and_events() {
    for (after, name, label) in [(false, "All 3 chats", "All 3"), (true, "All 3+ chats", "All 3+")] {
        let root = home_chats(chat_fixture(2, 1, false, after));
        for browser in [false, true] {
            let mut view = timed_view(&root, browser);
            let region = styled(view.tree(), crate::look::HOME_CHATS);
            assert_eq!(region.role, Role::Region);
            assert_eq!(region.name.as_deref(), Some(b"Chats".as_slice()));
            let parts = children(subtree(view.tree(), region.id));
            assert_eq!(parts.len(), 3);
            assert_eq!(parts[0].styles.as_slice(), &[crate::look::HOME_HEAD]);
            assert_eq!(parts[1].styles.as_slice(), &[crate::look::HOME_ROWS]);
            let heading = children(subtree(view.tree(), parts[0].id));
            assert_eq!(heading[0].role, Role::Heading { level: 2 });
            assert_eq!(heading[1].name.as_deref(), Some(name.as_bytes()));
            assert_eq!(f::nodes_text(subtree(view.tree(), heading[1].id)).as_ref(), label.as_bytes());
            let rows = children(subtree(view.tree(), parts[1].id));
            assert_eq!(rows.len(), 3);
            for (row, (name, title, when, task)) in rows.iter().zip([
                ("README, waiting on you, 4 min", "README", "waiting on you · 4 min", 9),
                ("Rust, Parked, 4 min", "Rust", "Parked · 4 min", 10),
                ("Repository, closed, 1 min", "Repository", "closed · 1 min", 11),
            ]) {
                assert_eq!(row.role, Role::Item);
                let links = children(subtree(view.tree(), row.id));
                assert_eq!(links.len(), 1);
                assert_eq!(links[0].role, Role::Link);
                assert_eq!(links[0].name.as_deref(), Some(name.as_bytes()));
                let spans = children(subtree(view.tree(), links[0].id));
                assert_eq!(f::nodes_text(subtree(view.tree(), spans[0].id)).as_ref(), title.as_bytes());
                assert_eq!(spans[1].styles.as_slice(), &[crate::look::HOME_WHEN]);
                contains(&f::nodes_text(subtree(view.tree(), spans[1].id)), when);
                let id = links[0].id;
                let Some(d::Event::Act { action }) = crate::event(&view, id, Act::Press) else {
                    panic!("chat navigation");
                };
                assert_eq!(action, d::Action::Pages(d::pages::Act::Go { address: Address::Chat { task } }));
            }
            assert_action(
                &mut view,
                Role::Link,
                name.as_bytes(),
                d::pages::Act::Go { address: Address::Chats { filter: ChatsFilter::All } },
            );
            if !browser {
                let print = printed(&view);
                contains(&print, "README · waiting on you · 4 min");
                contains(&print, "Repository · closed · 1 min");
            }
        }
    }
}

#[test]
fn home_chat_rows_name_the_delegate_count() {
    const CHATS: usize = 1; // One live chat and no closed chats.
    let mut chats = chat_fixture(CHATS, 0, false, false);
    let row = chats.live.rows.get_mut(0).unwrap();
    row.waits_on = c::WaitsOn::Delegates;
    row.chip.details.details.live_delegates = f::chats::DELEGATES;
    let view = timed_view(&home_chats(chats), true);
    assert!(f::find(view.tree(), Role::Link, b"README, waiting on 3, 4 min").is_some());
}

#[test]
fn a_home_chat_names_a_lone_goal_after_its_watch_answers() {
    use jig_client::{Down, UnlinkedRequest, Watchable};
    let mut chats = chat_fixture(1, 0, false, false);
    let chat = chats.live.rows.get_mut(0).unwrap();
    chat.waits_on = c::WaitsOn::Delegates;
    chat.chip.details.details.live_delegates = 1;
    let mut child = super::chats::line();
    child.chip.task = f::delegation::CHANGE;
    child.requester = c::Requester::Task(chat.chip.task);
    child.recipes = Some(c::WorkRecipes {
        name: b"goal".as_slice().into(),
        source: Box::default(),
        revision: 1,
        shown: b"goal".as_slice().into(),
    });
    let (mut root, _) = home_documents(
        forge_rows(false),
        false,
        true,
        Some(NeedsFixture { objects: &[], delivered: true, decided: true }),
        Some(chats),
    );
    // To begin hides the rows and their delegate reads until skipped.
    let out = drive(&mut root, d::Event::Act { action: d::Action::Pages(d::pages::Act::SkipToBegin) });
    let mut delegate_watch = None;
    for request in &out {
        if let d::Request::Unlinked {
            request:
                UnlinkedRequest::Down {
                    down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. },
                },
        } = request
            && query.requester == Some(child.requester)
        {
            delegate_watch = Some(*watch);
            break;
        }
    }
    let watch = delegate_watch.expect("Home lone delegate watch");
    for (answered, name, line) in [
        (false, "README, waiting on a delegate, 4 min", "waiting on a delegate · 4 min"),
        (true, "README, waiting on a goal, 4 min", "waiting on a goal · 4 min"),
    ] {
        if answered {
            deliver(
                &mut root,
                watch,
                c::Delivery::Tasks(Box::new(c::Tasks {
                    rows: List::from_boxed(Box::new([child.clone()])),
                    more: false,
                    ended_mark: 0,
                    live_tail: None,
                })),
            );
        }
        let view = timed_view(&root, true);
        let link = main_find(view.tree(), Role::Link, name.as_bytes());
        contains(&f::nodes_text(subtree(view.tree(), link)), line);
    }
}

#[test]
fn home_does_not_count_an_unfinished_live_chat_window() {
    let root = home_chats(chat_fixture(2, 0, true, false));
    for browser in [false, true] {
        let view = timed_view(&root, browser);
        let tree = view.tree();
        let region = styled(tree, crate::look::HOME_CHATS);
        let parts = children(subtree(tree, region.id));
        let heading = children(subtree(tree, parts[0].id));
        assert_eq!(heading[0].role, Role::Heading { level: 2 });
        assert_eq!(heading.len(), 1, "no All chats link while the first live read is unfinished");
    }
}

#[test]
fn chat_rows_stop_at_five_without_changing_the_total() {
    for (live, ended, label) in [(5, 0, "All 5 chats"), (6, 0, "All 6 chats"), (2, 4, "All 6 chats")] {
        let root = home_chats(chat_fixture(live, ended, false, false));
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let region = styled(view.tree(), crate::look::HOME_CHATS);
            let parts = children(subtree(view.tree(), region.id));
            assert_eq!(children(subtree(view.tree(), parts[1].id)).len(), 5);
            main_find(view.tree(), Role::Link, label.as_bytes());
            absent(&f::main_text(view.tree()), "Checks");
        }
    }
}

const TILE_WORK: u64 = 100;

fn dashboard_status() -> w::ProjectStatus {
    let mut status = status_parts();
    status.seen_main = status.main;
    status
}

fn tile_summary(
    page: &mut f::home::DashboardEntry,
    names: &[(&[u8], u32, u8)],
    [queued, idle, waiting, closing, paused, stuck]: [u32; 6],
) {
    let mut ranked = List::uncapped();
    for (name, count, mark) in names {
        ranked.push(c::SummaryName { name: (*name).into(), count: *count, mark: *mark }).unwrap();
    }
    deliver(
        &mut page.root,
        page.summary,
        c::Delivery::Summary(c::ProjectSummary { names: ranked, queued, idle, waiting, closing, paused, stuck }),
    );
}

fn dashboard_tile(tree: &skein_ui::Tree, label: &[u8]) -> skein_ui::NodeId {
    let tiles = styled(tree, crate::look::HOME_TILES);
    for node in subtree(tree, tiles.id) {
        if node.name.as_deref() == Some(label) {
            return node.id;
        }
    }
    panic!("missing Dashboard tile {label:?}");
}

#[expect(
    clippy::disallowed_methods,
    reason = "the fixture checks lines and counts terminal runs in the semantic subtree"
)]
fn check_tile(
    view: &mut crate::View,
    label: &str,
    number: &str,
    lines: &[&str],
    address: Option<Address>,
    browser: bool,
) {
    let tree = view.tree();
    let id = dashboard_tile(tree, label.as_bytes());
    let nodes = subtree(tree, id);
    if browser {
        let count = nodes.iter().find(|node| node.styles.as_slice().contains(&crate::look::HOME_TILE_NUMBER)).unwrap();
        assert_eq!(count.name.as_deref(), Some(number.as_bytes()), "{label}");
        let drawn: Box<[_]> = nodes
            .iter()
            .filter(|node| node.styles.as_slice().contains(&crate::look::HOME_TILE_LINE))
            .filter(|node| !node.text.is_empty() || !node.styles.as_slice().contains(&crate::look::HOME_TILE_CAPTION))
            .map(|node| core::str::from_utf8(&node.text.get(0).unwrap().text).unwrap())
            .collect();
        assert_eq!(drawn.as_ref(), lines, "{label}");
    } else {
        let mut words = label.to_owned();
        if !number.is_empty() {
            words.push(' ');
            words.push_str(number);
        }
        for line in lines {
            words.push_str(" · ");
            words.push_str(line);
        }
        let runs: Box<[_]> = nodes.iter().flat_map(|node| node.text.iter()).map(|run| run.text.as_ref()).collect();
        assert_eq!(runs.as_ref(), [words.as_bytes()], "a single terminal run for {label}");
    }
    if let Some(address) = address {
        assert_eq!(nodes[0].role, Role::Link);
        let action = d::Action::Pages(d::pages::Act::Go { address });
        let Some(d::Event::Act { action: triggered }) = crate::event(view, id, Act::Press) else {
            panic!("tile act event")
        };
        assert_eq!(triggered, action);
        assert_eq!(crate::act(view, id, Act::Press), Some(action));
    } else {
        assert_eq!(nodes[0].role, if browser { Role::Slot } else { Role::Paragraph });
        assert!(nodes[0].binding.is_none());
        assert_eq!(crate::act(view, id, Act::Press), None);
    }
}

fn tasks_address() -> Address {
    Address::Tasks { project: f::PROJECT, task: None, view: d::address::TasksView::all(), raw: false }
}

fn work_tile_root(goals: &[c::TaskLine], objects: &[c::ObjectKey]) -> d::Domain {
    work_tile_root_with_changes(goals, objects, f::home::empty_changes())
}

fn work_tile_root_with_changes(goals: &[c::TaskLine], objects: &[c::ObjectKey], changes: w::ChangesPanel) -> d::Domain {
    let fixture = StatusFixture {
        document: Some(dashboard_status()),
        changes: Some(changes),
        answered: true,
        goals: true,
        shown: true,
        goal_rows: Some(ChatFixture {
            live: c::Tasks { live_tail: None, ended_mark: 0, rows: List::from_boxed(goals.into()), more: false },
            ended: c::TaskPage {
                ended_mark: 0,
                live: List::with_capacity(0),
                live_after: None,
                ended: c::EndedGroup::None,
            },
        }),
        decisions: None,
    };
    home_documents_with_status(
        forge_rows(true),
        true,
        true,
        Some(NeedsFixture { objects, delivered: true, decided: true }),
        None,
        Some(&[]),
        true,
        Some(&fixture),
    )
    .0
}

fn work_tile_goal(
    task: u64,
    phase: c::ChipPhase,
    closing: w::GoalClosing,
    attention: Option<w::Attention>,
) -> c::TaskLine {
    let mut line = progress_goal(task, b"Preferences", phase);
    temper_fixtures::client_documents::way_root(&mut line, b"goal");
    let reds = if let Some(w::Attention::Reds(owed)) = &attention { owed.owed } else { 0 };
    line.parts = List::from_boxed(Box::new([super::work::work_part(attention, closing, reds)]));
    line
}

#[expect(clippy::disallowed_methods, reason = "the fixture checks each Work line's exact title and styles")]
fn check_work_styles(view: &crate::View, rows: &[(&str, &[skein_ui::Style])], accent: bool) {
    use crate::look::{HOME_TILE_LINE, HOME_TILE_NUMBER, HOME_TILE_WORK_ACCENT, HOME_TILE_WORK_LINES};
    let tree = view.tree();
    let tile = subtree(tree, dashboard_tile(tree, b"Work"));
    assert_eq!(tile[0].styles.as_slice().contains(&HOME_TILE_WORK_ACCENT), accent);
    let direct = children(tile);
    let [_, number, states] = direct.as_ref() else { panic!("Work has a label, number and state list") };
    assert!(number.styles.as_slice().contains(&HOME_TILE_NUMBER));
    assert_eq!(states.styles.as_slice(), &[HOME_TILE_WORK_LINES], "Work's list starts under the number");
    let lines = children(subtree(tree, states.id));
    assert_eq!(lines.len(), rows.len());
    for (node, (title, styles)) in lines.iter().zip(rows) {
        assert_eq!(node.styles.as_slice(), &[&[HOME_TILE_LINE], *styles].concat());
        assert_eq!(node.hint.as_deref(), if title.is_empty() { None } else { Some(title.as_bytes()) });
    }
}

fn work_address() -> Address {
    Address::WorkOverview { project: f::PROJECT }
}

fn check_work_terminal(root: &d::Domain, count: &str, lines: &[&str]) {
    let mut terminal = status_view(root, false);
    check_tile(&mut terminal, "Work", count, lines, Some(work_address()), false);
    let tree = terminal.tree();
    for node in subtree(tree, dashboard_tile(tree, b"Work")) {
        assert!(node.styles.is_empty());
        assert!(node.hint.is_none());
        for run in &node.text {
            assert_eq!(run.run, skein_ui::Run::Plain);
        }
    }
}

const WORK_STUCK_TITLE: &str = "it is held and cannot move on its own. Someone needs to decide what happens next.";
const WORK_REPAIRING_TITLE: &str = "temper is handling a problem without waiting for someone outside the work.";

#[test]
fn dashboard_work_shows_the_same_stuck_title_with_or_without_budgets() {
    use crate::look::{HOME_TILE_WORK_SIGNAL as SIGNAL, HOME_TILE_WORK_STATE as STATE};
    use w::GoalClosing::None as NotLanding;
    const NEEDS_TASK: u64 = 10;
    const STUCK_TASK: u64 = 11;
    let active = c::ChipPhase::Active(c::RunStage::Idle);
    let hold = w::Attention::ForgeHeld(w::AttentionForgeHeld { since: STATUS_NOW, hold: w::Hold::Repairs });
    let goals = [
        work_tile_goal(NEEDS_TASK, active.clone(), NotLanding, None),
        work_tile_goal(STUCK_TASK, active, NotLanding, Some(hold)),
    ];
    let mut root = work_tile_root(&goals, &[c::ObjectKey::Question { task: NEEDS_TASK, message: 1 }]);
    for (budgets, needs) in [
        (c::Budgets::On, "a question, an approval or funds that only you can give."),
        (c::Budgets::Off, "a question or an approval that only you can give."),
    ] {
        f::set_fixture_budgets(&mut root, budgets);
        check_work_styles(
            &f::browser_page_view(&root),
            &[(needs, &[STATE, SIGNAL]), (WORK_STUCK_TITLE, &[STATE, SIGNAL])],
            true,
        );
        check_work_terminal(&root, "2", &["needs you 1", "stuck 1"]);
    }
}

const NO_BUDGET_STUCK_TITLE: &str =
    "temper stopped it after repeated failures or a failed step. Nothing moves until someone releases or cancels it.";

const WORK_RED_TITLE: &str = "after it landed, tests on main went red and were blamed on it; it owes their repair.";

#[test]
fn dashboard_work_draws_red_as_an_unaccented_ring() {
    use crate::look::{
        HOME_TILE_WORK_MOVING as MOVING, HOME_TILE_WORK_REPAIRING as RING, HOME_TILE_WORK_STATE as STATE,
    };
    const GOAL: u64 = 10;
    let goal = work_tile_goal(
        GOAL,
        c::ChipPhase::Active(c::RunStage::Idle),
        w::GoalClosing::None,
        Some(w::Attention::Reds(w::AttentionReds { owed: 1 })),
    );
    let root = work_tile_root(&[goal], &[]);
    let mut view = status_view(&root, true);
    let lines = ["moving 1", "red after landing 1"];
    check_tile(&mut view, "Work", "1", &lines, Some(work_address()), true);

    check_work_styles(&view, &[("under way.", &[STATE, MOVING]), (WORK_RED_TITLE, &[STATE, RING])], false);
    check_work_terminal(&root, "1", &lines);
}

#[test]
fn dashboard_work_selects_priority_then_count_and_keeps_display_order() {
    use crate::look::{
        HOME_TILE_NARROW_ONLY as NARROW, HOME_TILE_WIDE_ONLY as WIDE, HOME_TILE_WORK_LANDING as LANDING,
        HOME_TILE_WORK_REPAIRING as REPAIR, HOME_TILE_WORK_SIGNAL as SIGNAL, HOME_TILE_WORK_STATE as STATE,
    };
    use w::GoalClosing::{Landing, None as NotLanding};

    const FIRST: u64 = 10;
    const MAX_GOALS: u32 = 20; // Largest sum of the case counts below.
    let active = c::ChipPhase::Active(c::RunStage::Idle);
    let waiting = c::ChipPhase::Waiting { dependencies: List::with_capacity(0), more: false, holds: true };
    let paused = c::ChipPhase::Held { reason: c::HoldCategory::Placed { hold: FIRST }, revision: 1 };
    let hold = w::Attention::ForgeHeld(w::AttentionForgeHeld { since: STATUS_NOW, hold: w::Hold::Repairs });
    let cases = [
        (&active, NotLanding, None), // The reader's need names the first card.
        (&active, NotLanding, Some(hold)),
        (&active, NotLanding, Some(w::Attention::Failed(w::AttentionFailed { at: Some(STATUS_NOW) }))),
        (&active, NotLanding, Some(w::Attention::Reds(w::AttentionReds { owed: 1 }))),
        (&active, NotLanding, Some(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci }))),
        (&active, Landing, None),
        (&active, NotLanding, None),
        (&waiting, NotLanding, None),
        (&paused, NotLanding, None),
    ];
    let signals: [(&str, &[skein_ui::Style]); 3] = [
        ("a question, an approval or funds that only you can give.", &[STATE, SIGNAL]),
        (WORK_STUCK_TITLE, &[STATE, SIGNAL, WIDE]),
        (
            "one of its goals gave up and ended failed; someone decides whether to retry, drop or change it.",
            &[STATE, SIGNAL, WIDE],
        ),
    ];
    let red: (&str, &[skein_ui::Style]) = (WORK_RED_TITLE, &[STATE, REPAIR]);
    let repairing: (&str, &[skein_ui::Style]) = (WORK_REPAIRING_TITLE, &[STATE, REPAIR, WIDE]);
    let landing: (&str, &[skein_ui::Style]) =
        ("all its work is built, and it is going into main.", &[STATE, LANDING, WIDE]);
    for (counts, count, fourth, fourth_style, other, narrow_other, red_line) in [
        // Exactly six positive states still overflow when reds reserve a line.
        ([1_u32, 1, 2, 1, 3, 5, 0, 0, 0], "13", "landing 5", landing, "other 4", "other 12", "red after landing 1"),
        ([1, 1, 2, 1, 3, 5, 3, 1, 3], "20", "landing 5", landing, "other 11", "other 19", "red after landing 1"),
        // Repairing wins a tie with landing and moving in display order.
        ([1, 1, 2, 1, 4, 4, 3, 1, 1], "18", "repairing 4", repairing, "other 10", "other 17", "red after landing 1"),
    ] {
        let mut goals = List::with_capacity(MAX_GOALS);
        for ((phase, closing, attention), size) in cases.iter().zip(counts) {
            for _ in 0..size {
                let task = FIRST + u64::from(goals.len());
                goals.push(work_tile_goal(task, (*phase).clone(), closing.clone(), attention.clone())).unwrap();
            }
        }
        let root = work_tile_root(goals.as_slice(), &[c::ObjectKey::Question { task: FIRST, message: 1 }]);
        let mut view = status_view(&root, true);
        let lines = ["needs you 1", "stuck 1", "failed 2", fourth, other, narrow_other, red_line];
        check_tile(&mut view, "Work", count, &lines, Some(work_address()), true);
        let [needs, stuck, failed] = signals;
        check_work_styles(&view, &[needs, stuck, failed, fourth_style, ("", &[WIDE]), ("", &[NARROW]), red], true);
        check_work_terminal(&root, count, &["needs you 1", "stuck 1", "failed 2", fourth, other, red_line]);
    }
}

#[test]
fn dashboard_work_shows_ordinary_states_at_the_narrow_limit() {
    use crate::look::{HOME_TILE_WORK_MOVING as MOVING, HOME_TILE_WORK_MUTED as MUTED, HOME_TILE_WORK_STATE as STATE};
    let goals = [
        work_tile_goal(10, c::ChipPhase::Active(c::RunStage::Idle), w::GoalClosing::None, None),
        work_tile_goal(
            11,
            c::ChipPhase::Waiting { dependencies: List::with_capacity(0), more: false, holds: true },
            w::GoalClosing::None,
            None,
        ),
        work_tile_goal(
            12,
            c::ChipPhase::Held { reason: c::HoldCategory::Placed { hold: 1 }, revision: 1 },
            w::GoalClosing::None,
            None,
        ),
    ];
    let root = work_tile_root(&goals, &[]);
    let mut view = status_view(&root, true);
    let lines = ["moving 1", "waiting 1", "paused 1"];
    check_tile(&mut view, "Work", "3", &lines, Some(work_address()), true);
    check_work_styles(
        &view,
        &[
            ("under way.", &[STATE, MOVING]),
            ("on other work it depends on, or for room to run.", &[STATE, MUTED]),
            ("you paused it.", &[STATE, MUTED]),
        ],
        false,
    );
    check_work_terminal(&root, "3", &lines);
}

#[test]
fn dashboard_work_fades_a_signal_row_without_accenting_the_tile() {
    use crate::look::{HOME_TILE_FADED as FADED, HOME_TILE_WORK_SIGNAL as SIGNAL, HOME_TILE_WORK_STATE as STATE};
    let mut page = queue_dashboard();
    let mut panel = f::home::empty_changes();
    panel.attending = List::from_boxed(Box::new([w::ChangesAttending {
        task: TILE_WORK,
        title: b"Fix fit".as_slice().into(),
        since: STATUS_NOW,
        attention: w::Attention::ForgeHeld(w::AttentionForgeHeld { since: STATUS_NOW, hold: w::Hold::Repairs }),
    }]));
    f::home::deliver_changes(&mut page.root, page.changes, &panel);
    let mut held = work_tile_goal(TILE_WORK, c::ChipPhase::Active(c::RunStage::Idle), w::GoalClosing::None, None);
    temper_fixtures::client_documents::way_root(&mut held, b"change");
    deliver(
        &mut page.root,
        page.work,
        c::Delivery::Tasks(Box::new(c::Tasks {
            rows: List::from_boxed(Box::new([held])),
            more: false,
            ended_mark: 0,
            live_tail: None,
        })),
    );
    check_work_styles(&status_view(&page.root, true), &[(WORK_STUCK_TITLE, &[STATE, SIGNAL])], true);
    deliver(
        &mut page.root,
        page.work,
        c::Delivery::Tasks(Box::new(c::Tasks { rows: List::uncapped(), more: false, ended_mark: 0, live_tail: None })),
    );
    f::home::deliver_changes(&mut page.root, page.changes, &f::home::empty_changes());
    let mut view = status_view(&page.root, true);
    check_tile(&mut view, "Work", "0", &["stuck 0"], Some(work_address()), true);
    check_work_styles(&view, &[(WORK_STUCK_TITLE, &[STATE, SIGNAL, FADED])], false);
    check_work_terminal(&page.root, "0", &["stuck 0"]);
}

#[expect(clippy::disallowed_methods, reason = "the fixture checks style membership and order within Running")]
fn check_running_styles(view: &crate::View, rows: &[(&str, &[skein_ui::Style])]) {
    use crate::look::{HOME_TILE_FOOT, HOME_TILE_LINE, HOME_TILE_RUNNING};

    let tree = view.tree();
    let tile = subtree(tree, main_find(tree, Role::Link, b"Tasks"));
    let names = styled(tree, HOME_TILE_RUNNING);
    assert!(tile.contains(names));
    let names = subtree(tree, names.id);
    assert!(!names[0].styles.as_slice().contains(&HOME_TILE_FOOT), "names start under the number");
    let all: Box<[_]> = names.iter().filter(|node| node.styles.as_slice().contains(&HOME_TILE_LINE)).collect();
    assert_eq!(all.len(), rows.len());
    for (row, (words, styles)) in all.iter().zip(rows) {
        assert_eq!(row.text.get(0).unwrap().text.as_ref(), words.as_bytes());
        assert_eq!(row.styles.as_slice(), &[&[HOME_TILE_LINE], *styles].concat(), "{words}");
    }
}

type PhaseCell = (skein_ui::Style, &'static str, &'static str, bool);

#[expect(clippy::disallowed_methods, reason = "the fixture checks the headline and both responsive footer cuts")]
fn check_tasks_details(view: &crate::View, has_count: bool, cells: &[PhaseCell], narrow: Option<&str>) {
    use crate::look::{
        HOME_TILE_FADED, HOME_TILE_FOOT, HOME_TILE_LINE, HOME_TILE_NARROW_ONLY, HOME_TILE_NUMBER, HOME_TILE_RUNNING,
        HOME_TILE_TASK_PHASES, HOME_TILE_TASKS_FOOT, HOME_TILE_TASKS_SUFFIX, HOME_TILE_WIDE_ONLY,
    };

    let tree = view.tree();
    let tile = subtree(tree, main_find(tree, Role::Link, b"Tasks"));
    let number = tile.iter().find(|node| node.styles.as_slice().contains(&HOME_TILE_NUMBER));
    let suffix = tile.iter().find(|node| node.styles.as_slice().contains(&HOME_TILE_TASKS_SUFFIX));
    assert_eq!(suffix.is_some(), has_count);
    if let Some(suffix) = suffix {
        assert_eq!(f::nodes_text(subtree(tree, suffix.id)).as_ref(), b"running");
        assert!(subtree(tree, number.unwrap().id).contains(suffix), "running is a suffix of the number");
    }
    let foot = tile.iter().find(|node| node.styles.as_slice().contains(&HOME_TILE_TASKS_FOOT));
    assert_eq!(foot.is_some(), !cells.is_empty());
    if let Some(foot) = foot {
        let names = styled(tree, HOME_TILE_RUNNING);
        assert!(!subtree(tree, names.id).contains(foot), "the foot is outside the running-name cuts");
        assert_eq!(foot.styles.as_slice(), &[HOME_TILE_FOOT, HOME_TILE_TASKS_FOOT]);
        let cuts = children(subtree(tree, foot.id));
        let (wide, rest) = cuts.split_first().unwrap();
        assert_eq!(wide.styles.as_slice(), &[HOME_TILE_TASK_PHASES, HOME_TILE_WIDE_ONLY]);
        let drawn = children(subtree(tree, wide.id));
        assert_eq!(drawn.len(), cells.len(), "only present cells have nodes");
        for (cell, (slot, words, title, faded)) in drawn.iter().zip(cells) {
            assert_eq!(cell.text.get(0).unwrap().text.as_ref(), words.as_bytes());
            assert_eq!(cell.hint.as_deref(), Some(title.as_bytes()));
            let styles = cell.styles.as_slice();
            if *faded {
                assert_eq!(styles, &[HOME_TILE_LINE, *slot, HOME_TILE_FADED]);
            } else {
                assert_eq!(styles, &[HOME_TILE_LINE, *slot]);
            }
        }
        if let Some(total) = narrow {
            let [compact] = rest else { panic!("the narrow total is a full-width sibling of the wide grid") };
            assert_eq!(compact.text.get(0).unwrap().text.as_ref(), total.as_bytes());
            assert!(compact.hint.is_none());
            assert_eq!(compact.styles.as_slice(), &[HOME_TILE_LINE, HOME_TILE_NARROW_ONLY]);
        } else {
            assert!(rest.is_empty(), "the narrow total is absent at zero");
        }
    } else {
        assert!(narrow.is_none());
    }
}

const QUEUED_TITLE: &str = "wants a run, and waits for a worker, an account, or its retry after a failed attempt.";
const IDLE_TITLE: &str =
    "an agent between turns, until a message, an answer or its sub-tasks wake it. No worker, no tokens.";
const WAITING_TITLE: &str = "not started yet: a task it depends on isn't done, or a resource it needs is taken.";
const CLOSING_TITLE: &str = "its work is over, and it is settling: its sub-tasks closing, its last effects going out.";
const STUCK_TITLE: &str = "temper stopped it after repeated failures, a spent budget or a failed step. Nothing moves until someone releases or cancels it.";
const PAUSED_TITLE: &str = "a person paused it.";

#[test]
fn dashboard_draws_independent_name_and_phase_cuts() {
    use crate::look::HOME_TILE_WIDE_ONLY as WIDE;
    use crate::look::{HOME_TILE_KIND as KIND, HOME_TILE_KIND_MARKS as MARKS, HOME_TILE_NARROW_ONLY as NARROW};
    use crate::look::{HOME_TILE_TASK_CLOSING, HOME_TILE_TASK_QUEUED, HOME_TILE_TASK_STUCK, HOME_TILE_TASK_WAITING};

    let mut page = tasks_dashboard();
    let names = [
        (b"job".as_slice(), 7, 0),
        (b"implementer", 5, 1),
        (b"goal", 3, 5),
        (b"agent", 2, 2),
        (b"review", 2, 3),
        (b"triager", 1, 4),
    ];
    tile_summary(&mut page, &names[..4], [0; 6]);
    let mut browser = status_view(&page.root, true);
    check_tile(
        &mut browser,
        "Tasks",
        "17",
        &["agent 2", "goal 3", "implementer 5", "job 7", "other 5"],
        Some(tasks_address()),
        true,
    );
    check_tasks_details(&browser, true, &[], None);
    check_tasks_terminal(&page.root, "17 running", &["agent 2", "goal 3", "implementer 5", "job 7"]);

    tile_summary(&mut page, &names, [2, 0, 3, 4, 0, 1]);
    let mut browser = status_view(&page.root, true);
    check_tile(
        &mut browser,
        "Tasks",
        "20",
        &[
            "goal 3",
            "implementer 5",
            "job 7",
            "other 5",
            "other 8",
            "queued 2",
            "waiting 3",
            "closing 4",
            "stuck 1",
            "not running 10",
        ],
        Some(tasks_address()),
        true,
    );
    check_running_styles(
        &browser,
        &[
            ("goal 3", &[KIND, MARKS[4], WIDE]),
            ("implementer 5", &[KIND, MARKS[0]]),
            ("job 7", &[KIND]),
            ("other 5", &[WIDE]),
            ("other 8", &[NARROW]),
        ],
    );
    check_tasks_details(
        &browser,
        true,
        &[
            (HOME_TILE_TASK_QUEUED, "queued 2", QUEUED_TITLE, false),
            (HOME_TILE_TASK_WAITING, "waiting 3", WAITING_TITLE, false),
            (HOME_TILE_TASK_CLOSING, "closing 4", CLOSING_TITLE, false),
            (HOME_TILE_TASK_STUCK, "stuck 1", STUCK_TITLE, false),
        ],
        Some("not running 10"),
    );
    check_tasks_terminal(
        &page.root,
        "20 running",
        &["goal 3", "implementer 5", "job 7", "other 5", "queued 2", "waiting 3 · closing 4", "stuck 1"],
    );
}

fn check_tasks_terminal(root: &d::Domain, count: &str, lines: &[&str]) {
    let mut terminal = status_view(root, false);
    check_tile(&mut terminal, "Tasks", count, lines, Some(tasks_address()), false);
    let tree = terminal.tree();
    for node in subtree(tree, main_find(tree, Role::Link, b"Tasks")) {
        assert!(node.styles.is_empty());
        assert!(node.hint.is_none());
        for run in &node.text {
            assert_eq!(run.run, skein_ui::Run::Plain);
        }
    }
}

#[test]
fn dashboard_tasks_tile_shows_goal_agent_kinds_and_marks() {
    use crate::look::{HOME_TILE_KIND as KIND, HOME_TILE_KIND_MARKS as MARKS};

    const ONE_PER_KIND: u32 = 1;
    const GOAL_MARK: u8 = 2;
    const LINES: [&str; 2] = ["coordinator 1", "designer 1"];
    let mut page = tasks_dashboard();
    tile_summary(
        &mut page,
        &[(b"designer", ONE_PER_KIND, GOAL_MARK), (b"coordinator", ONE_PER_KIND, GOAL_MARK)],
        [0; 6],
    );
    let browser = status_view(&page.root, true);
    let styles = [KIND, MARKS[1]]; // mark 2
    check_running_styles(&browser, &[(LINES[0], &styles), (LINES[1], &styles)]);
    check_tasks_terminal(&page.root, "2 running", &LINES);
}

#[test]
fn dashboard_fades_a_retained_name_without_changing_its_mark() {
    use crate::look::{
        HOME_TILE_FADED as FADED, HOME_TILE_KIND as KIND, HOME_TILE_KIND_MARKS as MARKS, HOME_TILE_TASK_IDLE,
        HOME_TILE_TASK_QUEUED,
    };

    let mut page = tasks_dashboard();
    tile_summary(&mut page, &[(b"review", 2, 3)], [0; 6]);
    tile_summary(&mut page, &[(b"job", 7, 0)], [1, 3, 0, 0, 0, 0]);
    let mut browser = status_view(&page.root, true);
    check_tile(
        &mut browser,
        "Tasks",
        "7",
        &["review 0", "job 7", "idle 3", "queued 1", "not running 4"],
        Some(tasks_address()),
        true,
    );
    check_running_styles(&browser, &[("review 0", &[KIND, MARKS[2], FADED]), ("job 7", &[KIND])]);
    check_tasks_details(
        &browser,
        true,
        &[(HOME_TILE_TASK_IDLE, "idle 3", IDLE_TITLE, false), (HOME_TILE_TASK_QUEUED, "queued 1", QUEUED_TITLE, false)],
        Some("not running 4"),
    );
    check_tasks_terminal(&page.root, "7 running", &["review 0", "job 7", "queued 1 · idle 3"]);
}

#[test]
fn dashboard_keeps_phase_cells_in_their_slots_when_other_cells_appear() {
    use crate::look::{HOME_TILE_TASK_CLOSING, HOME_TILE_TASK_PAUSED, HOME_TILE_TASK_QUEUED, HOME_TILE_TASK_WAITING};
    let mut page = tasks_dashboard();
    let queued = (HOME_TILE_TASK_QUEUED, "queued 2", QUEUED_TITLE, false);
    let paused = (HOME_TILE_TASK_PAUSED, "paused 5", PAUSED_TITLE, false);
    tile_summary(&mut page, &[], [2, 0, 0, 0, 5, 0]);
    check_tasks_details(&status_view(&page.root, true), true, &[queued, paused], Some("not running 7"));

    tile_summary(&mut page, &[], [2, 0, 3, 4, 5, 0]);
    check_tasks_details(
        &status_view(&page.root, true),
        true,
        &[
            queued,
            (HOME_TILE_TASK_WAITING, "waiting 3", WAITING_TITLE, false),
            (HOME_TILE_TASK_CLOSING, "closing 4", CLOSING_TITLE, false),
            paused,
        ],
        Some("not running 14"),
    );
}

#[test]
fn dashboard_fades_only_the_falling_phase_and_omits_a_zero_narrow_sum() {
    use crate::look::{HOME_TILE_TASK_IDLE, HOME_TILE_TASK_PAUSED, HOME_TILE_TASK_QUEUED, HOME_TILE_TASK_STUCK};
    let mut page = tasks_dashboard();
    tile_summary(&mut page, &[], [2, 7, 0, 0, 0, 0]);
    tile_summary(&mut page, &[], [0, 7, 0, 0, 0, 0]);
    let idle = (HOME_TILE_TASK_IDLE, "idle 7", IDLE_TITLE, false);
    check_tasks_details(
        &status_view(&page.root, true),
        true,
        &[idle, (HOME_TILE_TASK_QUEUED, "queued 0", QUEUED_TITLE, true)],
        Some("not running 7"),
    );
    check_tasks_terminal(&page.root, "0 running", &["queued 0 · idle 7"]);

    let now = skein_lib::Time::ZERO.saturating_add(skein_lib::Duration::from_secs(60));
    let env = skein_lib::Env { now, wall: f::NOW, limits: home_limits() };
    d::fire(&mut page.root, &env, &mut Queue::uncapped());
    check_tasks_details(&status_view(&page.root, true), true, &[idle], Some("not running 7"));
    check_tasks_terminal(&page.root, "0 running", &["idle 7"]);

    // A separate summary sequence at fixture time zero leaves the wide and terminal cuts with only lingers.
    let mut page = tasks_dashboard();
    tile_summary(&mut page, &[], [0, 3, 0, 0, 5, 1]);
    check_tasks_terminal(&page.root, "0 running", &["idle 3", "paused 5 · stuck 1"]);
    tile_summary(&mut page, &[], [0; 6]);
    check_tasks_details(
        &status_view(&page.root, true),
        true,
        &[
            (HOME_TILE_TASK_IDLE, "idle 0", IDLE_TITLE, true),
            (HOME_TILE_TASK_STUCK, "stuck 0", STUCK_TITLE, true),
            (HOME_TILE_TASK_PAUSED, "paused 0", PAUSED_TITLE, true),
        ],
        None,
    );
    check_tasks_terminal(&page.root, "0 running", &["idle 0", "paused 0 · stuck 0"]);

    d::fire(&mut page.root, &env, &mut Queue::uncapped());
    let mut browser = status_view(&page.root, true);
    check_tile(&mut browser, "Tasks", "0", &[], Some(tasks_address()), true);
    check_tasks_details(&browser, true, &[], None);
    check_tasks_terminal(&page.root, "0 running", &[]);
}

#[test]
fn dashboard_tasks_stuck_title_leaves_out_a_spent_budget() {
    const ONE_STUCK: [u32; 6] = [0, 0, 0, 0, 0, 1];
    let mut page = tasks_dashboard();
    tile_summary(&mut page, &[], ONE_STUCK);
    for (budgets, title) in [(c::Budgets::On, STUCK_TITLE), (c::Budgets::Off, NO_BUDGET_STUCK_TITLE)] {
        f::set_fixture_budgets(&mut page.root, budgets);
        check_tasks_details(
            &f::browser_page_view(&page.root),
            true,
            &[(crate::look::HOME_TILE_TASK_STUCK, "stuck 1", title, false)],
            Some("not running 1"),
        );
        check_tasks_terminal(&page.root, "0 running", &["stuck 1"]);
    }
}

#[test]
fn dashboard_pending_tasks_has_no_running_or_phase_facts() {
    let page = tasks_dashboard();
    let mut browser = status_view(&page.root, true);
    check_tile(&mut browser, "Tasks", "", &[], Some(tasks_address()), true);
    check_tasks_details(&browser, false, &[], None);
    check_tasks_terminal(&page.root, "", &[]);
}

fn tasks_dashboard() -> f::home::DashboardEntry {
    let mut page = f::home::home_dashboard_entry();
    f::home::deliver_status(&mut page.root, page.status, &dashboard_status());
    page
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture checks the Dashboard's ordered links")]
fn dashboard_links_all_four_tiles_with_work_going_to_history() {
    let mut page = queue_dashboard();
    tile_summary(&mut page, &[(b"job", 1, 0)], [0, 0, 2, 0, 3, 0]);
    for browser in [true, false] {
        let mut view = status_view(&page.root, browser);
        let tree = view.tree();
        let tiles = styled(tree, crate::look::HOME_TILES);
        let links: Box<[_]> = subtree(tree, tiles.id).iter().filter(|node| node.role == Role::Link).collect();
        let labels: Box<[_]> = links.iter().map(|node| node.name.as_deref().unwrap()).collect();
        assert_eq!(labels.as_ref(), [b"Work".as_slice(), b"Tasks", QUEUE_LABEL.as_bytes(), LANDED_LABEL.as_bytes()]);
        let tile = links.first().expect("Work tile link").id;
        let me = page.root.pages().me(page.root.client()).expect("Dashboard project");
        let name = &me.projects.get(0).expect("first project").name;
        let href = skein_lib::bytes::concat(&[b"/", name.bytes(), b"/work"]);
        assert_eq!(crate::href(&mut view, tile, Some(me)).as_deref(), Some(href.as_ref()));
        assert_eq!(
            crate::act(&mut view, tile, Act::Press),
            Some(d::Action::Pages(d::pages::Act::Go { address: work_address() }))
        );
    }
}

const QUEUE_ADDRESS: Address = Address::Changes { project: f::PROJECT };
const QUEUE_LABEL: &str = "Landing queue";
const LANDED_LABEL: &str = "Landed, last 24 h";
const QUEUE_ROW_LIMIT: u32 = 32; // ChangesPanel's row limit in small (forge/records.md, 9).
const QUEUE_FIRST_TASK: u64 = TILE_WORK + 2;

fn queue_dashboard() -> f::home::DashboardEntry {
    let mut page = f::home::home_dashboard_entry();
    let mut status = dashboard_status();
    status.last_main = Some(MOVED_118_MINUTES_AGO);
    f::home::deliver_status(&mut page.root, page.status, &status);
    page
}

fn home_queue(way: w::Way, waiting: u32) -> w::ChangesQueue {
    w::ChangesQueue {
        batch: List::with_capacity(0),
        repository: b"owner/repo".as_slice().into(),
        // The visible branch and its red come from status, not the queue.
        branch: b"queued-branch".as_slice().into(),
        red: false,
        changes: List::with_capacity(QUEUE_ROW_LIMIT),
        way,
        in_flight: None,
        waiting,
        home: true,
    }
}

fn waiting_row(task: u64, checks_since: Option<u64>) -> w::ChangesQueued {
    w::ChangesQueued {
        task,
        title: b"Fix fit".as_slice().into(),
        ready_since: MOVED_118_MINUTES_AGO,
        checks_since,
        goal: None,
        chat: None,
        milestone: None,
    }
}

fn batch(step: w::LandingStep, members: u16, since: u64) -> w::TrainLanding {
    w::TrainLanding {
        task: TILE_WORK,
        member: TILE_WORK + 1,
        title: b"Fix font".as_slice().into(),
        ready_since: MOVED_118_MINUTES_AGO,
        probe: None,
        round: 1,
        step,
        goal: None,
        chat: None,
        milestone: None,
        members,
        since,
    }
}

fn deliver_tile_queue(page: &mut f::home::DashboardEntry, queue: w::ChangesQueue, more: u32) {
    let panel = w::ChangesPanel { queues: List::from_boxed(Box::new([queue])), more, ..f::home::empty_changes() };
    f::home::deliver_changes(&mut page.root, page.changes, &panel);
}

#[expect(clippy::disallowed_methods, reason = "the fixture inspects signal lines under this tile only")]
fn check_queue_tile(root: &d::Domain, count: &str, lines: &[&str], signal: &[&str]) {
    for browser in [true, false] {
        let mut view = status_view(root, browser);
        check_tile(&mut view, QUEUE_LABEL, count, lines, Some(QUEUE_ADDRESS), browser);
        if browser {
            let tree = view.tree();
            let tile = subtree(tree, main_find(tree, Role::Link, QUEUE_LABEL.as_bytes()));
            let signalled: Box<[_]> = tile
                .iter()
                .filter(|node| node.styles.as_slice().contains(&crate::look::HOME_TILE_RED))
                .map(|node| core::str::from_utf8(&node.text.get(0).unwrap().text).unwrap())
                .collect();
            assert_eq!(signalled.as_ref(), signal);
        }
    }
}

#[test]
fn dashboard_links_the_queue_with_recent_movement_and_red() {
    const WAITING: u32 = 4;
    let moved = STATUS_NOW - 5 * STATUS_MINUTE;
    for (queue, branch, at, red, count, lines, signal) in [
        (
            Some(home_queue(w::Way::Turn, WAITING)),
            b"main".as_slice(),
            Some(MOVED_118_MINUTES_AGO),
            false,
            "4",
            &["4 waiting", "main moved 1 h ago"][..],
            &[][..],
        ),
        (
            Some(home_queue(w::Way::Turn, WAITING)),
            b"main",
            Some(moved),
            true,
            "4",
            &["4 waiting", "main red"][..],
            &["main red"][..],
        ),
        (
            Some(home_queue(w::Way::Turn, 0)),
            b"main",
            None,
            false,
            "0",
            &["nothing queued", "nothing has landed yet"][..],
            &[][..],
        ),
        (
            Some(w::ChangesQueue {
                home: false,
                branch: b"goal/fit".as_slice().into(),
                ..home_queue(w::Way::Turn, WAITING)
            }),
            b"",
            Some(moved),
            true,
            "0",
            &["nothing queued", "landing red"][..],
            &["landing red"][..],
        ),
        (None, b"", Some(moved), false, "", &["landing moved 5 min ago"][..], &[][..]),
    ] {
        let mut page = f::home::home_dashboard_entry();
        let mut status = dashboard_status();
        status.branch = branch.into();
        status.last_main = at;
        status.red = red;
        f::home::deliver_status(&mut page.root, page.status, &status);
        if let Some(queue) = queue {
            deliver_tile_queue(&mut page, queue, 0);
        }
        check_queue_tile(&page.root, count, lines, signal);
    }
}

#[test]
fn home_counts_only_its_landing_branch_in_tile_and_foot() {
    const MEMBERS: u16 = 1;
    const GATE_STARTED: u64 = STATUS_NOW - 2 * STATUS_MINUTE;
    const MOVED: u64 = STATUS_NOW - 7 * STATUS_MINUTE;
    const GOAL_LANDING: u64 = TILE_WORK + 2;
    const GOAL_MEMBER: u64 = TILE_WORK + 3;
    let mut page = f::home::home_dashboard_entry();
    let mut status = dashboard_status();
    status.queued = 0; // Both batches are already in flight, not queued.
    status.last_main = Some(MOVED);
    f::home::deliver_status(&mut page.root, page.status, &status);

    let mut main = home_queue(w::Way::Turn, 0);
    main.in_flight = Some(batch(w::LandingStep::Proving, MEMBERS, GATE_STARTED));
    let goal = w::ChangesQueue {
        branch: b"goal/fit".as_slice().into(),
        home: false,
        in_flight: Some(w::TrainLanding {
            task: GOAL_LANDING,
            member: GOAL_MEMBER,
            ..batch(w::LandingStep::Proving, MEMBERS, GATE_STARTED)
        }),
        ..home_queue(w::Way::Turn, 0)
    };
    for (queues, count, lines, foot) in [
        (
            List::from_boxed(Box::new([main, goal])),
            "1",
            &["batch of 1 change", "gate running 2 min", "main moved 7 min ago"][..],
            "Landing: 1 on the way · last landed 7 min ago · Changes",
        ),
        (
            List::with_capacity(0),
            "0",
            &["nothing queued", "main moved 7 min ago"][..],
            "Landing: main last moved 7 min ago · nothing on the way · Changes",
        ),
    ] {
        let panel = w::ChangesPanel { queues, ..f::home::empty_changes() };
        f::home::deliver_changes(&mut page.root, page.changes, &panel);
        for browser in [true, false] {
            let mut view = status_view(&page.root, browser);
            let tree = view.tree();
            let line = f::nodes_text(subtree(tree, home_foot(tree).id));
            assert_eq!(line.as_ref(), foot.as_bytes());
            check_tile(&mut view, QUEUE_LABEL, count, lines, Some(QUEUE_ADDRESS), browser);
        }
    }
}

#[test]
fn home_agrees_on_the_goal_while_its_change_resolves_and_rejoins() {
    use w::GoalClosing::{Closing, Landing, Resolving};
    const GOAL: u64 = TILE_WORK;
    const LAND_CHANGE: u64 = QUEUE_FIRST_TASK;
    const MAIN_MOVED: &str = "main moved 6 min ago";
    for (closing, queued, queue_count, queue_line, state, work_line) in [
        (Closing, false, "0", "nothing queued", "moving", "moving 1"),
        (Landing, true, "1", "1 waiting", "landing", "landing 1"),
        (Resolving, false, "0", "nothing queued", "repairing", "repairing 1"),
        (Landing, true, "1", "1 waiting", "landing", "landing 1"),
    ] {
        let mut queue = home_queue(w::Way::Turn, u32::from(queued));
        if queued {
            let mut row = waiting_row(LAND_CHANGE, None);
            row.goal = Some(w::ChangeFrom { task: GOAL, title: b"Preferences".as_slice().into() });
            queue.changes.push(row).unwrap();
        }
        let goal = work_tile_goal(GOAL, c::ChipPhase::Active(c::RunStage::Idle), closing, None);
        let panel = w::ChangesPanel { queues: List::from_boxed(Box::new([queue])), ..f::home::empty_changes() };
        let root = work_tile_root_with_changes(&[goal], &[], panel);
        check_queue_tile(&root, queue_count, &[queue_line, MAIN_MOVED], &[]);
        for browser in [true, false] {
            let mut view = status_view(&root, browser);
            check_tile(&mut view, "Work", "1", &[work_line], Some(work_address()), browser);
            let tree = view.tree();
            let row = styled(tree, crate::look::FLIGHT_LINE);
            assert!(f::nodes_text(subtree(tree, row.id)).ends_with(state.as_bytes()));
        }
    }
}

#[test]
fn landing_queue_words_each_batch_step_and_its_age() {
    use w::LandingStep::{
        Cancelled, Held, Judging, Landed, Leaving, Preparing, Probing, ProbingByTest, Proved, Proving, Recording,
        Telling, Turn, Waiting,
    };

    const MEMBERS: u16 = 3;
    const WAITING: u32 = 4;
    const LANDING: &str = "main moved 1 h ago";
    let mut page = queue_dashboard();
    for (step, age, line, signal) in [
        (Preparing, Some(2), Some("preparing 2 min"), &[][..]),
        (Proving, Some(12), Some("gate running 12 min"), &[][..]),
        (Probing, Some(3), Some("bisecting 3 min"), &[][..]),
        (ProbingByTest, Some(3), Some("bisecting 3 min"), &[][..]),
        (Judging, Some(1), Some("judging 1 min"), &[][..]),
        (Leaving, Some(1), Some("ending round 1 min"), &[][..]),
        (Held, Some(20), Some("held 20 min"), &["held 20 min"][..]),
        (Proved, Some(12), Some("merging"), &[][..]),
        (Turn, Some(12), Some("merging"), &[][..]),
        (Recording, Some(12), Some("merging"), &[][..]),
        (Telling, Some(12), Some("merging"), &[][..]),
        (Waiting, Some(12), Some("starting"), &[][..]),
        (Proving, None, Some("gate running"), &[][..]),
        (Preparing, Some(0), Some("preparing"), &[][..]),
        (Proving, Some(0), Some("gate running"), &[][..]),
        (Probing, Some(0), Some("bisecting"), &[][..]),
        (Judging, Some(0), Some("judging"), &[][..]),
        (Leaving, Some(0), Some("ending round"), &[][..]),
        (Held, Some(0), Some("held"), &["held"][..]),
        (Landed, Some(12), None, &[][..]),
        (Cancelled, Some(12), None, &[][..]),
    ] {
        let since = match age {
            Some(minutes) => STATUS_NOW - minutes * STATUS_MINUTE,
            None => 0,
        };
        let mut queue = home_queue(w::Way::Turn, WAITING);
        queue.in_flight = Some(batch(step, MEMBERS, since));
        deliver_tile_queue(&mut page, queue, 0);
        let lines = if let Some(line) = line {
            &["batch of 3 changes", line, "4 waiting behind", LANDING][..]
        } else {
            &["batch of 3 changes", "4 waiting behind", LANDING][..]
        };
        check_queue_tile(&page.root, "7", lines, signal);
    }
}

#[test]
fn landing_queue_counts_every_change_beyond_the_row_limit() {
    const MEMBERS: u16 = 3;
    const WAITING: u32 = 40;
    let mut page = queue_dashboard();
    let mut queue = home_queue(w::Way::Turn, WAITING);
    queue.in_flight = Some(batch(w::LandingStep::Proving, MEMBERS, STATUS_NOW - 12 * STATUS_MINUTE));
    for number in 0..QUEUE_ROW_LIMIT {
        queue.changes.push(waiting_row(QUEUE_FIRST_TASK + u64::from(number), None)).unwrap();
    }
    deliver_tile_queue(&mut page, queue, WAITING - QUEUE_ROW_LIMIT);
    check_queue_tile(
        &page.root,
        "43",
        &["batch of 3 changes", "gate running 12 min", "40 waiting behind", "main moved 1 h ago"],
        &[],
    );
}

#[test]
fn landing_queue_separates_first_change_from_waiting_behind() {
    const CHECKS: u64 = STATUS_NOW - 4 * STATUS_MINUTE;
    const WAITING: u32 = 5;
    const ONLY_FIRST: u32 = 1;
    const MOVED: &str = "main moved 1 h ago";
    let mut page = queue_dashboard();
    for (waiting, first, count, lines) in [
        (
            WAITING,
            Some(waiting_row(QUEUE_FIRST_TASK, Some(CHECKS))),
            "5",
            &["1 change", "checks running 4 min", "4 waiting behind", MOVED][..],
        ),
        (
            ONLY_FIRST,
            Some(waiting_row(QUEUE_FIRST_TASK, Some(CHECKS))),
            "1",
            &["1 change", "checks running 4 min", MOVED][..],
        ),
        (WAITING, None, "5", &["1 change", "4 waiting behind", MOVED][..]),
        (WAITING, Some(waiting_row(QUEUE_FIRST_TASK, None)), "5", &["1 change", "4 waiting behind", MOVED][..]),
        (0, None, "0", &["nothing queued", MOVED][..]),
    ] {
        let mut queue = home_queue(w::Way::Queue, waiting);
        if let Some(row) = first {
            queue.changes.push(row).unwrap();
        }
        let more = waiting - queue.changes.len();
        deliver_tile_queue(&mut page, queue, more);
        check_queue_tile(&page.root, count, lines, &[]);
    }
}

#[test]
fn landing_queue_ticks_without_waiting_for_the_branch() {
    const SUB_MINUTE: u64 = 10_000_000_000;
    const MEMBERS: u16 = 1;
    const NEXT: u64 = STATUS_NOW + STATUS_MINUTE - SUB_MINUTE;
    let mut page = f::home::home_dashboard_entry();
    for (elapsed, before_line, next_line) in [
        (SUB_MINUTE, "preparing", "preparing 1 min"),
        (2 * STATUS_MINUTE + SUB_MINUTE, "preparing 2 min", "preparing 3 min"),
    ] {
        let mut queue = home_queue(w::Way::Turn, 0);
        queue.in_flight = Some(batch(w::LandingStep::Preparing, MEMBERS, STATUS_NOW - elapsed));
        deliver_tile_queue(&mut page, queue, 0);
        // Before status arrives, the terminal shows Brief; the browser also builds the hidden Dashboard.
        let mut before = status_view(&page.root, true);
        check_tile(&mut before, QUEUE_LABEL, "1", &["batch of 1 change", before_line], Some(QUEUE_ADDRESS), true);
        let tick = skein_lib::Wall::from_nanos(NEXT);
        assert_eq!(before.next_change(), Some(tick));
        let mut later = home_view_at(&page.root, true, tick);
        check_tile(&mut later, QUEUE_LABEL, "1", &["batch of 1 change", next_line], Some(QUEUE_ADDRESS), true);
    }
}

#[test]
fn landing_queue_checks_and_move_redraw_at_the_first_minute() {
    const SINCE: u64 = STATUS_NOW + 10_000_000_000;
    const FIRST_MINUTE: u64 = SINCE + STATUS_MINUTE;
    const ONLY_FIRST: u32 = 1;
    let mut page = f::home::home_dashboard_entry();
    let mut status = dashboard_status();
    status.last_main = Some(SINCE);
    f::home::deliver_status(&mut page.root, page.status, &status);
    let mut queue = home_queue(w::Way::Queue, ONLY_FIRST);
    queue.changes.push(waiting_row(QUEUE_FIRST_TASK, Some(SINCE))).unwrap();
    deliver_tile_queue(&mut page, queue, 0);
    for browser in [true, false] {
        let mut before = home_view_at(&page.root, browser, skein_lib::Wall::from_nanos(FIRST_MINUTE - 1));
        check_tile(
            &mut before,
            QUEUE_LABEL,
            "1",
            &["1 change", "checks running", "main moved just now"],
            Some(QUEUE_ADDRESS),
            browser,
        );
        let tick = skein_lib::Wall::from_nanos(FIRST_MINUTE);
        assert_eq!(before.next_change(), Some(tick));
        let mut after = home_view_at(&page.root, browser, tick);
        check_tile(
            &mut after,
            QUEUE_LABEL,
            "1",
            &["1 change", "checks running 1 min", "main moved 1 min ago"],
            Some(QUEUE_ADDRESS),
            browser,
        );
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture finds the branch line independently of the train")]
fn landing_queue_styles_the_branch_and_clips_only_long_names() {
    use crate::look::{HOME_TILE_BRANCH, HOME_TILE_BRANCH_CLIP};

    const SINCE: u64 = STATUS_NOW + 1;
    for (branch, last_main, red, line, clip) in [
        ("main", Some(SINCE), false, "main moved just now", false),
        ("", Some(SINCE), false, "landing moved just now", false),
        ("release/train", Some(SINCE), false, "release/train moved just now", true),
        ("release/train", None, true, "release/train red", true),
        ("release/train", None, false, "nothing has landed yet", false),
    ] {
        let mut page = f::home::home_dashboard_entry();
        let mut status = dashboard_status();
        status.branch = branch.as_bytes().into();
        status.last_main = last_main;
        status.red = red;
        f::home::deliver_status(&mut page.root, page.status, &status);
        deliver_tile_queue(&mut page, home_queue(w::Way::Turn, 0), 0);
        for browser in [true, false] {
            let mut view = home_view_at(&page.root, browser, skein_lib::Wall::from_nanos(SINCE));
            check_tile(&mut view, QUEUE_LABEL, "0", &["nothing queued", line], Some(QUEUE_ADDRESS), browser);
            let tree = view.tree();
            let tile = subtree(tree, main_find(tree, Role::Link, QUEUE_LABEL.as_bytes()));
            for (style, show) in [(HOME_TILE_BRANCH, browser), (HOME_TILE_BRANCH_CLIP, browser && clip)] {
                let styled: Box<[_]> = tile
                    .iter()
                    .filter(|node| node.styles.as_slice().contains(&style))
                    .map(|node| node.text.get(0).unwrap().text.as_ref())
                    .collect();
                let expected = [line.as_bytes()];
                assert_eq!(styled.as_ref(), if show { &expected[..] } else { &[][..] });
            }
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the view test inspects every hour in the semantic tree")]
fn dashboard_redraws_the_rolling_landed_tile_each_local_hour() {
    use skein_lib::Wall;

    const ZONE: i32 = 330; // UTC+05:30, so an hour starts at :30 UTC.
    const HOUR: u64 = 60 * STATUS_MINUTE;
    const NEXT: u64 = STATUS_NOW - 330 * STATUS_MINUTE; // 00:00 local.
    const CURRENT: u64 = NEXT - HOUR;
    const FIRST: u64 = CURRENT - 23 * HOUR;
    const READ_AT: u64 = FIRST + 9 * HOUR;
    const BEFORE: [u64; 24] = [2, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    const AFTER: [u64; 24] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1];
    for (read, in_window) in [(READ_AT, true), (FIRST - 1, false)] {
        let mut status = dashboard_status();
        status.read = Some(read);
        status.recent_main = List::with_capacity(0);
        status.previous = None;
        status.last_main = None; // No wake from the queue's elapsed span.
        let mut changes = f::home::empty_changes();
        changes.landed_default = List::with_capacity(6);
        for (task, at) in [(10, FIRST - 1), (11, FIRST), (12, FIRST + 1), (13, READ_AT), (14, CURRENT), (15, NEXT)] {
            changes
                .landed_default
                .push(w::ChangesLanded {
                    work: None,
                    task,
                    title: b"Track the day".as_slice().into(),
                    at,
                    default_branch: true,
                    commit: [1; 32],
                    signed: List::with_capacity(0),
                    goal: None,
                    chat: None,
                    milestone: None,
                })
                .unwrap();
        }
        let status = StatusFixture {
            document: Some(status),
            changes: Some(changes),
            answered: true,
            goals: false,
            shown: false,
            goal_rows: None,
            decisions: None,
        };
        let (mut root, _) = home_documents_with_status(
            forge_rows(true),
            true,
            true,
            Some(NeedsFixture { objects: &[], delivered: true, decided: true }),
            None,
            Some(&[]),
            true,
            Some(&status),
        );
        root.set_zone_minutes(ZONE);
        for browser in [true, false] {
            let mut view = new_home_view(browser);
            for (now, next, count, caption, counts, peak, first_good) in [
                (NEXT - 1, NEXT, "4", "1 since you read it", BEFORE, 2, 9),
                // Home's clock refreshes every minute, ahead of the next chart tick.
                (NEXT, NEXT + STATUS_MINUTE, "3", "2 since you read it", AFTER, 1, 8),
            ] {
                crate::build(&mut view, &root, Wall::from_nanos(now), &mut Queue::uncapped());
                let lines = if in_window { core::slice::from_ref(&caption) } else { &[] };
                check_tile(&mut view, LANDED_LABEL, count, lines, Some(QUEUE_ADDRESS), browser);
                assert_eq!(view.next_change(), Some(Wall::from_nanos(next)));
                let tree = view.tree();
                let tile = subtree(tree, dashboard_tile(tree, LANDED_LABEL.as_bytes()));
                let bars: Box<[_]> = tile.iter().filter(|node| node.role == Role::Meter).collect();
                if browser {
                    let number = styled(tree, crate::look::HOME_TILE_LANDED_NUMBER);
                    assert!(tile.contains(number), "the landed count has the good look");
                    assert!(number.styles.as_slice().contains(&crate::look::HOME_TILE_NUMBER));
                    let direct = children(tile);
                    let [_, _, foot] = direct.as_ref() else { panic!("the landed tile has a label, count and foot") };
                    assert_eq!(foot.styles.as_slice(), &[crate::look::HOME_TILE_FOOT]);
                    let parts = children(subtree(tree, foot.id));
                    let [hours, caption] = parts.as_ref() else { panic!("the chart always reserves a caption row") };
                    assert_eq!(hours.styles.as_slice(), &[crate::look::HOME_TILE_HOURS]);
                    assert_eq!(
                        caption.styles.as_slice(),
                        &[crate::look::HOME_TILE_LINE, crate::look::HOME_TILE_CAPTION]
                    );
                    assert_eq!(caption.text.is_empty(), lines.is_empty());
                    assert_eq!(bars.len(), counts.len());
                    for (hour, (bar, count)) in bars.into_iter().zip(counts).enumerate() {
                        assert_eq!(bar.fraction, Some(skein_ui::Fraction { done: count, total: peak }));
                        assert_eq!(
                            bar.styles.as_slice().contains(&crate::look::HOME_TILE_AFTER_READ),
                            in_window && hour >= first_good
                        );
                    }
                } else {
                    assert!(bars.is_empty(), "the terminal does not draw the bars");
                }
            }
        }
    }
}

fn watch_event(root: &mut d::Domain, watch: Token, event: c::WatchEvent) {
    drive(root, d::Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched { watch, event } } });
}
fn refuse_watch(root: &mut d::Domain, watch: Token, field: &'static str) {
    watch_event(
        root,
        watch,
        c::WatchEvent::TooLarge { refused: jig_client::TooLarge { field, bound: 16 }, digest: Some([1; 32]) },
    );
}

#[test]
fn landing_queue_reports_either_documents_refusal_in_its_tile() {
    const WAITING: u32 = 4;
    for (changes, field, detail) in [
        (true, "ChangesPanel.queues", "Landing queue: ChangesPanel.queues passes its bound of 16."),
        (false, "ProjectStatus.branch", "Landing queue: ProjectStatus.branch passes its bound of 16."),
    ] {
        let mut page = queue_dashboard();
        deliver_tile_queue(&mut page, home_queue(w::Way::Turn, WAITING), 0);
        let watch = if changes { page.changes } else { page.status };
        refuse_watch(&mut page.root, watch, field);
        for browser in [true, false] {
            let mut view = status_view(&page.root, browser);
            let tree = view.tree();
            let tiles = styled(tree, crate::look::HOME_TILES);
            let words = f::nodes_text(subtree(tree, tiles.id));
            contains(&words, "This couldn't be shown: it's too large to read.");
            contains(&words, detail);
            absent(&words, "4 waiting");
            absent(&words, "main moved");
            assert_action(&mut view, Role::Link, QUEUE_LABEL.as_bytes(), d::pages::Act::Go { address: QUEUE_ADDRESS });
        }
    }
}

#[test]
fn dashboard_summary_refusal_leaves_the_other_tiles_drawn_and_linked() {
    let mut page = queue_dashboard();
    deliver_tile_queue(&mut page, home_queue(w::Way::Turn, 4), 0);
    tile_summary(&mut page, &[(b"job", 1, 0)], [2, 0, 0, 0, 0, 1]);
    refuse_watch(&mut page.root, page.summary, "Summary.names");
    for browser in [true, false] {
        let mut view = status_view(&page.root, browser);
        let tree = view.tree();
        let tiles = styled(tree, crate::look::HOME_TILES);
        let words = f::nodes_text(subtree(tree, tiles.id));
        contains(&words, "Tasks: Summary.names passes its bound of 16.");
        absent(&words, "job 1");
        absent(&words, "Blocked");
        absent(&words, " running");
        absent(&words, "queued 2");
        absent(&words, "stuck 1");
        assert_action(&mut view, Role::Link, b"Tasks", d::pages::Act::Go { address: tasks_address() });
        check_tile(&mut view, QUEUE_LABEL, "4", &["4 waiting", "main moved 1 h ago"], Some(QUEUE_ADDRESS), browser);
        check_tile(&mut view, LANDED_LABEL, "0", &[], Some(QUEUE_ADDRESS), browser);
    }
}

#[test]
fn home_refused_inbox_leaves_the_dashboard_landing_and_link_intact() {
    let mut page = tasks_dashboard();
    tile_summary(&mut page, &[(b"job", 1, 0)], [0; 6]);
    let entry = super::documents::entry(QUESTIONS[0], f::PROJECT, 1, f::NOW, None);
    let inbox = super::documents::inbox(
        List::from_boxed(Box::new([entry])),
        1,
        c::Count { value: 0, limited: false },
        0,
        false,
    );
    deliver(&mut page.root, page.needs, c::Delivery::Inbox(Box::new(inbox.clone())));
    let before = status_view(&page.root, true);
    let foot = home_foot(before.tree());
    let landing = f::nodes_text(subtree(before.tree(), foot.id));
    assert!(!landing.is_empty());
    assert!(f::find(before.tree(), Role::Link, b"Needs you 1").is_some());

    refuse_watch(&mut page.root, page.needs, "Charter.alternatives");
    let mut view = status_view(&page.root, true);
    let line = b"This couldn't be shown: it's too large to read.";
    let tiles = styled(view.tree(), crate::look::HOME_TILES);
    contains(&f::nodes_text(subtree(view.tree(), tiles.id)), "Work: Charter.alternatives passes its bound of 16.");
    assert!(f::find(view.tree(), Role::Status, b"Live").is_some());
    assert!(f::find(view.tree(), Role::Link, b"Needs you").is_some());
    assert!(f::find(view.tree(), Role::Link, b"Needs you 1").is_none());
    let foot = home_foot(view.tree());
    assert_eq!(f::nodes_text(subtree(view.tree(), foot.id)), landing);
    check_tile(&mut view, "Tasks", "1", &["job 1"], Some(tasks_address()), true);

    watch_event(
        &mut page.root,
        page.needs,
        c::WatchEvent::Document { value: c::Delivery::Inbox(Box::new(inbox)), digest: [2; 32] },
    );
    let healed = status_view(&page.root, true);
    assert!(f::find(healed.tree(), Role::Status, line).is_none());
    assert!(f::find(healed.tree(), Role::Link, b"Needs you 1").is_some());
}

#[test]
fn all_home_keeps_inbox_decisions_and_follows_refusals_separate() {
    use jig_client::{Down, UnlinkedRequest, Watchable};
    let limits = home_limits();
    let (mut root, _, _, standing) = f::root_at_with_needs(Address::Settings { project: f::PROJECT }, &limits);
    let opening = drive(&mut root, d::Event::Went { place: d::Place::Address(Address::AllHome) });
    let mut inbox = standing;
    for request in &opening {
        if let d::Request::Unlinked {
            request:
                UnlinkedRequest::Down {
                    down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Inbox { project: None, .. }), .. },
                },
        } = request
        {
            inbox = *watch;
        }
    }
    let mut family_watches = List::with_capacity(2);
    for (subject, details) in [
        (d::forge::decided::watch(f::PROJECT, &limits.forge), "Decided for you: Owned.record passes its bound of 16."),
        (
            d::forge::follows::watch(f::PROJECT, &limits.forge),
            "What follows what: Owned.record passes its bound of 16.",
        ),
    ] {
        let subject = subject.expect("served family");
        let mut token = None;
        for request in &opening {
            if let d::Request::Unlinked {
                request: UnlinkedRequest::Down { down: Down::Open { watch, subject: open, .. } },
            } = request
                && *open == subject
            {
                token = Some(*watch);
            }
        }
        let Some(token) = token else { panic!("watch for {details}") };
        family_watches.push((token, details)).unwrap();
    }
    refuse_watch(&mut root, inbox, "Charter.alternatives");
    let view = status_view(&root, true);
    let detail = "Needs you: Charter.alternatives passes its bound of 16.";
    contains(&f::main_text(view.tree()), detail);

    for (watch, _) in &family_watches {
        refuse_watch(&mut root, *watch, "Owned.record");
    }
    let view = status_view(&root, true);
    let main = f::main_text(view.tree());
    contains(&main, detail);
    for (_, detail) in &family_watches {
        contains(&main, detail);
    }
    let empty = super::documents::inbox(List::with_capacity(0), 0, c::Count { value: 0, limited: false }, 0, false);
    watch_event(
        &mut root,
        inbox,
        c::WatchEvent::Document { value: c::Delivery::Inbox(Box::new(empty)), digest: [2; 32] },
    );
    let view = status_view(&root, true);
    let main = f::main_text(view.tree());
    absent(&main, detail);
    for (_, detail) in &family_watches {
        contains(&main, detail);
    }
}

#[test]
fn dashboard_work_shows_the_same_repairing_title_for_holds_and_close_checks() {
    use crate::look::{HOME_TILE_WORK_REPAIRING as REPAIR, HOME_TILE_WORK_STATE as STATE};
    use temper_fixtures::client_documents::close_attention;
    const GOAL: u64 = 10;
    let active = c::ChipPhase::Active(c::RunStage::Idle);
    let held = c::ChipPhase::Held { reason: c::HoldCategory::EffectFailed, revision: 1 };
    let failed = w::AttentionForgeHeld { since: STATUS_NOW, hold: w::Hold::Failed };
    for (phase, closing, attention) in [
        (held, w::GoalClosing::None, w::Attention::ForgeHeldRepairing(failed)),
        (active.clone(), w::GoalClosing::Closing, close_attention(true)),
        (active, w::GoalClosing::Closing, close_attention(false)),
    ] {
        let goal = work_tile_goal(GOAL, phase, closing, Some(attention));
        let root = work_tile_root(&[goal], &[]);
        let mut view = status_view(&root, true);
        check_tile(&mut view, "Work", "1", &["repairing 1"], Some(work_address()), true);
        check_work_styles(&view, &[(WORK_REPAIRING_TITLE, &[STATE, REPAIR])], false);
        check_work_terminal(&root, "1", &["repairing 1"]);
    }
}

#[test]
fn project_home_keeps_its_everyday_intro_with_the_dial_hands_off() {
    let mut root = default_decided(decisions_fixture(1));
    // A test-owned subscription puts the engine document in the client
    // without depending on any page or forge-side dial code.
    let handle = jig_client::Handle { asker: d::owner::Owner::Forge.asker(), number: u64::MAX };
    let opened = drive(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Watch {
                handle,
                subject: jig_client::Watchable::Family {
                    scope: c::Scope::Own,
                    window: c::Window { rows: 0, after: None },
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::watching(&w::Watching { watch: w::Watch::Dial }),
                    },
                },
            },
        },
    );
    let mut watch = None;
    for request in &opened {
        if let d::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Open { watch: opened, .. } },
        } = request
        {
            watch = Some(*opened);
        }
    }
    let watch = watch.expect("test watch opened");
    let row = w::DialRow { project: f::PROJECT, position: w::ReachDial::HandsOff };
    let record = jig_client::Family {
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        bytes: wire::dials(&w::Dials { rows: List::from_boxed(Box::new([row])) }),
    };
    drive(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::FamilyDelivered { watch, record: record.clone(), digest: [0; 32] },
            },
        },
    );
    assert_eq!(root.client().document(handle).unwrap().latest, Some(&jig_client::Latest::Family(record)));
    for browser in [false, true] {
        let view = status_view(&root, browser);
        assert_eq!(kicker(&root, browser).as_ref(), b"Monday, 00:00 \xc2\xb7 your last sitting ended 9 hours ago");
        main_find(view.tree(), Role::Heading { level: 1 }, b"Two pieces of work landed since your last sitting.");
    }
}
