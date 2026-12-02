use super::fixtures as f;
use skein_ui::{Act, Role};
use temper_client_domain::{self as d, Address, ChatsFilter};

pub(super) use super::fixtures::home::{
    ChatFixture, NeedsFixture, STATUS_MINUTE, STATUS_NOW, StatusFixture, away_fixture, away_home, away_home_with_needs,
    default_away, deliver, drive, forge_rows, home_documents_with_status, home_limits, overturn_answer, settle_home,
    status_parts,
};

const UNKNOWN: u32 = 99;

pub(super) fn group_view(root: &d::Domain, browser: bool) -> crate::View {
    home_view_at(root, browser, f::groups::NOW)
}

fn home_view_at(root: &d::Domain, browser: bool, now: skein_lib::Wall) -> crate::View {
    let words = if browser { f::browser_words() } else { f::words() };
    let domain = home_limits();
    let limits = crate::Limits::of(&domain, &words).unwrap();
    let mut view = crate::View::new(&limits, &domain, words, f::FORGE);
    crate::build(&mut view, root, now, &mut Queue::uncapped());
    view
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the count scenarios assemble finding rows and inspect semantic heads")]
fn group_counts_agree_on_homes_and_needs_intro() {
    let mut rows = f::groups::bugs().into_vec();
    for (number, severity) in [
        (3, w::Severity::High),
        (4, w::Severity::Medium),
        (5, w::Severity::Medium),
        (6, w::Severity::Low),
        (7, w::Severity::Low),
        (9, w::Severity::Low),
        (12, w::Severity::Low),
    ] {
        rows.push(f::groups::row(number, "Flake", severity, w::FindingKind::Flake, 16));
    }
    let mut own = f::groups::row(11, "My finding", w::Severity::Medium, w::FindingKind::Review, 24);
    own.holder = w::Holder::Party(w::HolderParty { number: 1 });
    let mine = [own];
    let groups = [
        f::groups::QUESTION,
        "CI?\nFindings: 2/3 2/4 2/5\nChoice: A",
        "Flakes?\nFindings: 2/6 2/7 2/9 2/12\nChoice: A",
    ];
    for (questions, cut, sentence, head, counts) in [
        (groups.to_vec(), false, "11 findings need you.", "Needs you · 11", ["2 high", "4 medium", "5 low"]),
        (
            [groups.as_slice(), &["Plain?\nChoice: A"]].concat(),
            false,
            "Five things need you.",
            "Needs you · 5",
            ["2 high", "4 medium", "5 low"],
        ),
        (
            [f::groups::QUESTION, "Again?\nFindings: 2/2\nChoice: A"].to_vec(),
            false,
            "Four findings need you.",
            "Needs you · 4",
            ["1 high", "2 medium", "1 low"],
        ),
        (groups.to_vec(), true, "4+ things need you.", "Needs you · 4+", ["2 high", "4 medium", "5 low"]),
    ] {
        for (address, is_needs) in [
            (Address::Home { project: f::groups::PROJECT }, false),
            (Address::AllHome, false),
            (
                Address::Inbox {
                    filter: d::address::Filter { project: Some(f::groups::PROJECT), ..d::address::Filter::ALL },
                },
                true,
            ),
        ] {
            let root = f::groups::at(&questions, &rows, &mine, cut, address);
            for browser in [false, true] {
                if is_needs && !browser {
                    continue;
                }
                let view = group_view(&root, browser);
                let text = f::main_text(view.tree());
                contains(&text, sentence);
                if is_needs {
                    main_find(view.tree(), Role::Heading { level: 2 }, head.as_bytes());
                } else {
                    main_find(view.tree(), Role::Heading { level: 2 }, head.as_bytes());
                    let sevs = styled(view.tree(), crate::look::HOME_SEVS);
                    let sevs = f::nodes_text(subtree(view.tree(), sevs.id));
                    for count in counts {
                        contains(&sevs, count);
                    }
                }
            }
        }
    }
}

#[test]
fn every_open_row_counts_even_when_only_eight_cards_are_read() {
    let questions = [f::groups::QUESTION; 29];
    let findings = f::groups::bugs();
    for cut in [false, true] {
        for address in [
            Address::Home { project: f::groups::PROJECT },
            Address::AllHome,
            Address::Inbox { filter: d::address::Filter::ALL },
        ] {
            let root = f::groups::at(&questions, &findings, &[], cut, address);
            let inbox = root.pages().inbox().unwrap();
            if let Address::Home { .. } = root.pages().address() {
                assert_eq!(inbox.rows.len(), home_limits().client.domain.rows);
                assert_eq!(inbox.cards.len(), home_limits().client.domain.rows);
            } else {
                assert_eq!(inbox.rows.len(), 29);
                assert_eq!(inbox.cards.len(), 8);
            }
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
            let intro = styled(view.tree(), crate::look::HOME_INTRO);
            let nodes = subtree(view.tree(), intro.id);
            let direct = children(nodes);
            let mut last = direct.iter().rev();
            assert_eq!(last.next().expect("retry").name.as_deref(), Some(b"Try again".as_slice()));
            assert_eq!(last.next().expect("stopped line").name.as_deref(), Some(TRY_STOPPED.as_bytes()));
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
            assert!(nodes.iter().take(line).any(|n| n.role == Role::Heading { level: 1 }));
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
            let intro = styled(view.tree(), crate::look::HOME_INTRO);
            let direct = children(subtree(view.tree(), intro.id));
            let mut last = direct.iter().rev();
            assert_eq!(last.next().unwrap().name.as_deref(), Some(b"Try again".as_slice()));
            let line = last.next().unwrap();
            assert_eq!(line.name.as_deref(), Some(why));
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
fn project_pages_draw_their_heading_in_both_shells() {
    for (address, heading) in [
        (Address::Home { project: f::PROJECT }, b"Shop".as_slice()),
        (Address::Settings { project: f::PROJECT }, b"How work runs in Shop.".as_slice()),
    ] {
        let (root, _, _) = f::root_at(address, &f::domain_limits());
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let tree = view.tree();
            let main = main_nodes(tree);
            assert!(main.first().expect("main").styles.as_slice().contains(&crate::look::MAIN));
            let _heading = main_find(tree, Role::Heading { level: 1 }, heading);
            assert!(skein_lib::bytes::find(&f::main_text(tree), b"not one of yours").is_none());
        }
        let view = f::page_view(&root);
        let printed = printed(&view);
        assert!(skein_lib::bytes::find(&printed, heading).is_some());
    }
}

#[test]
fn unlisted_projects_explain_and_link_to_chats() {
    for address in [
        Address::Home { project: UNKNOWN },
        Address::Settings { project: UNKNOWN },
        Address::Repositories { project: UNKNOWN },
    ] {
        let (mut root, read) = missing_project(address, UNKNOWN);
        answer_missing_project(&mut root, read, c::ReadNone::Unknown);
        for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
            let main = f::main_text(view.tree());
            assert!(skein_lib::bytes::find(&main, b"Project 99 is not one of yours.").is_some());
            let link = main_find(view.tree(), Role::Link, b"Chats");
            assert_eq!(
                crate::act(&mut view, link, Act::Press),
                Some(d::Action::Pages(d::pages::Act::Go { address: Address::Chats { filter: ChatsFilter::All } }))
            );
        }
        let view = f::page_view(&root);
        assert!(skein_lib::bytes::find(&printed(&view), b"Project 99 is not one of yours.").is_some());
    }
}

fn missing_project(address: Address, project: u32) -> (d::Domain, Token) {
    let limits = f::domain_limits();
    let (mut root, _, _) = f::root_at(Address::AllHome, &limits);
    let mut out = Queue::uncapped();
    d::step(
        &mut root,
        &skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits },
        d::Event::Went { place: d::Place::Address(address) },
        &mut out,
    );
    let mut token = None;
    for request in &out {
        if let d::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        jig_client::Down::Read {
                            read,
                            what: jig_client::Readable::Jig(c::Read::Project { project: number }),
                        },
                },
        } = request
            && *number == project
        {
            assert!(token.replace(*read).is_none(), "one project read");
        }
    }
    (root, token.expect("project read"))
}

fn answer_missing_project(root: &mut d::Domain, read: Token, why: c::ReadNone) {
    let mut out = Queue::uncapped();
    d::step(
        root,
        &skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits: f::domain_limits() },
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::ReadDone { read, result: jig_client::Readout::Jig(c::ReadResult::None(why)) },
            },
        },
        &mut out,
    );
}

#[test]
fn missing_project_pages_wait_then_name_deleted_projects_in_both_shells() {
    const PROJECT: u32 = 3;
    for address in [Address::Home { project: PROJECT }, Address::Settings { project: PROJECT }] {
        let (mut root, read) = missing_project(address, PROJECT);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let main = main_nodes(view.tree());
            let mut headings = 0_u32;
            for node in main {
                if node.role == (Role::Heading { level: 1 }) {
                    headings = headings.checked_add(1).expect("headings fit");
                }
                assert!(
                    node.role != Role::Paragraph
                        && node.role != Role::Link
                        && node.role != Role::Button
                        && node.role != Role::Navigation,
                    "only the heading while reading, found {:?}",
                    node.role
                );
            }
            assert_eq!(headings, 1);
        }
        answer_missing_project(&mut root, read, c::ReadNone::Gone);
        for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
            let text = f::main_text(view.tree());
            assert!(skein_lib::bytes::find(&text, b"Project 3 was deleted.").is_some());
            assert!(skein_lib::bytes::find(&text, b"not one of yours").is_none());
            assert!(skein_lib::bytes::find(&printed(&view), b"Project 3 was deleted.").is_some());
            let link = main_find(view.tree(), Role::Link, b"Chats");
            assert_eq!(
                crate::act(&mut view, link, Act::Press),
                Some(d::Action::Pages(d::pages::Act::Go { address: Address::Chats { filter: ChatsFilter::All } }))
            );
        }
    }
}

#[test]
fn missing_project_none_answers_other_than_gone_keep_not_yours() {
    for address in [Address::Home { project: 3 }, Address::Settings { project: 3 }] {
        for why in [c::ReadNone::Unknown, c::ReadNone::Refused, c::ReadNone::TooLarge { bytes: 1 }] {
            let (mut root, read) = missing_project(address.clone(), 3);
            answer_missing_project(&mut root, read, why);
            for view in [f::page_view(&root), f::browser_page_view(&root)] {
                let text = f::main_text(view.tree());
                assert!(skein_lib::bytes::find(&text, b"Project 3 is not one of yours.").is_some());
                let _link = main_find(view.tree(), Role::Link, b"Chats");
            }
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

fn assert_first_card_action(view: &mut crate::View, name: &[u8], action: d::pages::Act) {
    let card = styled(view.tree(), crate::look::NEED_CARD);
    let mut id = None;
    for node in subtree(view.tree(), card.id) {
        if node.role == Role::Button && node.name.as_deref() == Some(name) {
            id = Some(node.id);
        }
    }
    assert_eq!(crate::act(view, id.unwrap(), Act::Press), Some(d::Action::Pages(action)));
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
    for configured in [false, true] {
        for repository in [false, true] {
            for chat in [false, true] {
                let (root, _) =
                    home_root(if repository { forge_rows(true) } else { List::with_capacity(0) }, configured, chat);
                let left = u8::from(!configured) + u8::from(!repository);
                let headline = if left > 0 { "Shop is ready." } else { "Shop" };
                for view in [f::page_view(&root), f::browser_page_view(&root)] {
                    main_find(view.tree(), Role::Heading { level: 1 }, headline.as_bytes());
                    assert_eq!(
                        main_nodes(view.tree())
                            .iter()
                            .filter(|node| node.styles.as_slice().contains(&crate::look::HOME_DONE))
                            .count(),
                        if left == 0 { 0 } else { usize::from(2 - left) }
                    );
                    assert_eq!(
                        main_nodes(view.tree())
                            .iter()
                            .any(|node| node.role == Role::Button && node.name.as_deref() == Some(b"Start")),
                        !configured
                    );
                    let main = f::main_text(view.tree());
                    if left > 0 {
                        assert_eq!(
                            skein_lib::bytes::find(
                                &main,
                                b"In your own words: how you plan, review and land work. temper proposes how it will run that, and nothing changes until you accept."
                            )
                            .is_some(),
                            !configured
                        );
                        absent(&main, "Start a chat");
                        absent(&main, "Ask about the code or ask for a change.");
                        if repository {
                            contains(&main, "work/hello is in Shop");
                            absent(&main, "CI ran on main and passed");
                            contains(&main, "temper can change its code now.");
                        }
                    }
                }
                let terminal = printed(&f::page_view(&root));
                assert!(terminal.strip_prefix(b"== ").unwrap().starts_with(headline.as_bytes()));
                absent(&terminal, "Connected");
                for words in ["To begin", "1. ", "2. "] {
                    if left > 0 {
                        contains(&terminal, words);
                    } else {
                        absent(&terminal, words);
                    }
                }
            }
        }
    }
}

#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic nodes and their event bindings")]
fn adopting(root: &mut d::Domain, refused: Option<w::ForgeReason>) {
    let mut out = drive(root, d::Event::Act { action: d::Action::Pages(d::pages::Act::AdoptFirst) });
    let mut stored = drive(root, d::Event::Client { event: jig_client::Event::Stored });
    while let Some(request) = stored.pop() {
        out.push(request);
    }
    if let Some(reason) = refused {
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
                | d::Request::KeepSignIn { .. }
                | d::Request::Tab { .. }
                | d::Request::Copy { .. }
                | d::Request::Push(_)
                | d::Request::Fact { .. } => None,
            })
            .expect("adoption request");
        let answer = w::Answer { outcome: w::Outcome::ForgeRefused(w::ForgeRefused { reason }) };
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
                            bytes: wire::answer(&answer),
                        })),
                    },
                },
            },
        );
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
                b"Start",
                d::pages::Act::Go { address: Address::Ask { project: f::PROJECT } },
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
    assert_eq!(children(subtree(tree, steps[1].id))[0].name.as_deref(), Some(b"Tell temper how you work".as_slice()));
    assert_action(&mut view, Role::Button, b"Skip", d::pages::Act::SkipToBegin);
    let mut terminal = f::view();
    let mut sign_in = crate::forge_sign_in::Forges::new();
    sign_in.read("3 forgejo http://forge.example:3000 owned");
    terminal.forge_sign_in(sign_in);
    f::build(&mut terminal, &root);
    let printed = printed(&terminal);
    contains(&printed, "To begin");
    contains(&printed, "Optional Skip\n");
    contains(&printed, "2. Tell temper how you work");
    contains(&printed, "1. Done. work/hello is in Shop");
    absent(&printed, "3. Start a chat");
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
fn home_unknown_and_ended_forges_draw_only_known_facts() {
    let (mut root, _, _, _, _, watch) =
        f::root_at_with_forges(Address::Home { project: f::PROJECT }, &f::domain_limits(), b"Shop", None, None, None);
    // An ended watch cannot claim that the project has no repository.
    let watch = watch.expect("forges watch");
    drive(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Up { up: jig_client::Up::WatchEnded { watch, end: c::WatchEnd::NotAllowed } },
        },
    );
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        let text = f::main_text(view.tree());
        absent(&text, "Until one is in, temper talks and plans but changes no code.");
        absent(&text, "Shop has no repository yet.");
        absent(&text, "connected as");
    }
    let root = f::root_at(Address::Home { project: f::PROJECT }, &f::domain_limits()).0;
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        let text = f::main_text(view.tree());
        absent(&text, "Adopt a repository");
        absent(&text, "Until one is in");
        absent(&text, "has no repository yet");
        absent(&text, "To begin");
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
    home_with_needs(forge_rows(true), !beginning, true, Some(NeedsFixture { objects, delivered, decided: true })).0
}
fn inbox_act() -> d::pages::Act {
    d::pages::Act::Go {
        address: Address::Inbox { filter: d::address::Filter { project: Some(f::PROJECT), kind: None, goal: None } },
    }
}
#[expect(
    clippy::disallowed_methods,
    reason = "test fixtures and assertions inspect semantic nodes and public event deliveries"
)]
fn section_styles(tree: &skein_ui::Tree) -> Box<[skein_ui::Style]> {
    children(main_nodes(tree))
        .iter()
        .filter(|node| !node.styles.as_slice().contains(&crate::look::ASK_LINE))
        .map(|node| node.styles.as_slice()[0])
        .collect()
}
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "test fixtures and assertions inspect semantic nodes and public event deliveries"
)]
fn everyday_headlines_count_known_needs() {
    let questions: Box<[_]> = (1..=11).map(|message| c::ObjectKey::Question { task: f::INBOX_TASK, message }).collect();
    for (objects, headline) in [
        (&QUESTIONS[..0], "Nothing needs you."),
        (&QUESTIONS[..1], "One thing needs you."),
        (&questions[..2], "Two things need you."),
        (&questions[..3], "Three things need you."),
        (&questions[..4], "Four things need you."),
        (&questions[..5], "Five things need you."),
        (&questions[..6], "Six things need you."),
        (&questions[..7], "Seven things need you."),
        (&questions[..8], "Eight things need you."),
        (&questions[..9], "Nine things need you."),
        (&questions[..10], "10 things need you."),
        (&questions[..11], "11 things need you."),
    ] {
        let root = everyday(false, objects, true);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            main_find(view.tree(), Role::Heading { level: 1 }, headline.as_bytes());
            let styles = section_styles(view.tree());
            assert_eq!(styles.contains(&crate::look::HOME_NEEDS), !objects.is_empty());
            assert!(
                !main_nodes(view.tree()).iter().any(|node| node.styles.as_slice().contains(&crate::look::HOME_LEDE))
            );
            absent(&f::main_text(view.tree()), "Work carries on");
            assert_eq!(f::find(view.tree(), Role::Region, b"Needs you").is_some(), !objects.is_empty());
        }
    }
}
#[test]
#[expect(clippy::disallowed_methods, reason = "the table inspects semantic cards in both shells")]
fn first_need_keeps_card_order_navigation_and_terminal_words() {
    use d::forge::{approvals::ApprovalSet, forges::Kind};
    for beginning in [false, true] {
        let root = everyday(beginning, &[PARSED], true);
        for (mut view, browser) in [(f::page_view(&root), false), (f::browser_page_view(&root), true)] {
            let nodes = main_nodes(view.tree());
            assert_eq!(
                nodes.iter().filter(|n| n.styles.as_slice().contains(&crate::look::NEED_CARD)).count(),
                usize::from(!beginning)
            );
            if beginning {
                continue;
            }
            let card = styled(view.tree(), crate::look::NEED_CARD);
            let nodes = subtree(view.tree(), card.id);
            assert!(!nodes.iter().any(|n| n.styles.as_slice().contains(&crate::look::CHIP)));
            assert!(nodes.iter().any(|n| n.styles.as_slice().contains(&crate::look::NEED_FROM)));
            assert!(nodes.iter().any(|n| n.name.as_deref() == Some(b"Which license?")));
            assert_eq!(nodes.iter().any(|n| n.styles.as_slice().contains(&crate::look::NEED_MORE)), browser);
            assert_action(
                &mut view,
                Role::Button,
                b"MIT",
                d::pages::Act::Needs(d::pages::needs::Act::Choose { object: PARSED, words: b"MIT".as_slice().into() }),
            );
            assert_first_card_action(
                &mut view,
                b"Tell it something else",
                d::pages::Act::Needs(d::pages::needs::Act::Open { object: PARSED }),
            );
            if browser {
                assert_first_card_action(
                    &mut view,
                    b"More",
                    d::pages::Act::Needs(d::pages::needs::Act::Open { object: PARSED }),
                );
            }
            assert_action(&mut view, Role::Link, b"All needs", inbox_act());
            absent(&printed(&view), "Answer in a row");
        }
    }
    for (kind, sets, label) in [
        (Kind::Forgejo, [].as_slice(), "Review on Forgejo ↗"),
        (Kind::Forgejo, [1].as_slice(), "Sign off on Forgejo ↗"),
        (Kind::GitHub, [].as_slice(), "Review on GitHub ↗"),
        (Kind::GitHub, [1].as_slice(), "Sign off on GitHub ↗"),
    ] {
        let mut root = everyday(false, &[], true);
        let row = d::forge::approvals::Row {
            kind,
            sets: sets.iter().map(|number| ApprovalSet { number: *number, name: b"core".as_slice().into() }).collect(),
            ..super::needs::approval_row()
        };
        super::needs::approvals(&mut root, core::slice::from_ref(&row), 0);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            contains(&f::main_text(view.tree()), "Needs you · 1");
            let id = f::find(view.tree(), Role::Link, label.as_bytes()).unwrap();
            assert_eq!(view.tree().external(id), Some(row.address.as_ref()));
        }
    }
}
#[test]
#[expect(clippy::disallowed_methods, reason = "locate the approval's internal link in the terminal's numbering")]
fn a_compact_approval_offers_review_on_its_line() {
    const QUESTION: &[u8] = b"Approve A change on GitHub";
    const REVIEW: &str = "Review on GitHub ↗";
    const URL: &[u8] = b"https://github.example/work/hello/pull/24/files";
    // The question is at the epoch; at FOUR_MINUTES this newer approval is three minutes old.
    const APPROVAL_SINCE: skein_lib::Wall = skein_lib::Wall::from_nanos(60_000_000_000);
    let mut root = everyday(false, &[QUESTIONS[0]], true);
    let row = d::forge::approvals::Row {
        kind: d::forge::forges::Kind::GitHub,
        since: APPROVAL_SINCE,
        address: URL.into(),
        ..super::needs::approval_row()
    };
    super::needs::approvals(&mut root, core::slice::from_ref(&row), 0);

    let browser = timed_view(&root, true);
    let tree = browser.tree();
    let card = styled(tree, crate::look::NEED_CARD);
    contains(&f::nodes_text(subtree(tree, card.id)), "Which license?");
    let line = styled(tree, crate::look::HOME_LINE);
    let parts = children(subtree(tree, line.id));
    assert_eq!(parts.len(), 4, "glyph, disclosure, age, and one act");
    assert_eq!(parts[1].role, Role::Disclosure);
    let folded = children(subtree(tree, parts[1].id))[0];
    assert!(folded.states.as_slice().contains(&skein_ui::State::ShownFolded));
    assert_eq!(f::nodes_text(subtree(tree, folded.id)).as_ref(), QUESTION);
    assert_eq!(parts[3].role, Role::Link);
    assert_eq!(parts[3].name.as_deref(), Some(REVIEW.as_bytes()));
    assert_eq!(tree.external(parts[3].id), Some(row.address.as_ref()));

    let terminal = timed_view(&root, false);
    let node = main_find(terminal.tree(), Role::Link, QUESTION);
    let mut print = skein_ui_text::Print::new(&terminal.limits().tree).unwrap();
    skein_ui_text::render(terminal.tree(), b"temper", None, &mut print);
    let number = print.numbers.iter().position(|id| *id == node).unwrap() + 1;
    let number = skein_lib::Decimal::of(u64::try_from(number).unwrap());
    let expected = skein_lib::bytes::concat(&[
        b"[",
        number.as_bytes(),
        b"] ",
        QUESTION,
        " · 3 min ".as_bytes(),
        REVIEW.as_bytes(),
        b" <",
        URL,
        b">\n",
    ]);
    assert!(skein_lib::bytes::find(print.text.as_slice(), &expected).is_some(), "missing compact approval in terminal");
}
#[test]
fn unread_need_waits_in_both_shells_and_keeps_unknown_headline() {
    let root = everyday(false, &QUESTIONS[..1], false);
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        main_find(view.tree(), Role::Heading { level: 1 }, b"Shop");
        assert!(!section_styles(view.tree()).contains(&crate::look::HOME_NEEDS));
    }
}
#[test]
#[expect(clippy::disallowed_methods, clippy::disallowed_macros, reason = "the table inspects card counts and actions")]
fn additional_needs_stop_at_five_lines_and_link_to_the_project() {
    for (count, more) in [(1, None), (6, None), (7, Some("One more"))] {
        let root = everyday(false, &QUESTIONS[..count], true);
        for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
            let region = styled(view.tree(), crate::look::HOME_NEEDS);
            let nodes = subtree(view.tree(), region.id);
            assert_eq!(nodes.iter().filter(|n| n.styles.as_slice().contains(&crate::look::NEED_CARD)).count(), 1);
            assert!(!nodes.iter().any(|n| n.styles.as_slice().contains(&crate::look::CHIP)));
            assert_eq!(
                nodes.iter().filter(|n| n.styles.as_slice().contains(&crate::look::HOME_LINE)).count(),
                count.saturating_sub(1).min(5)
            );
            assert_eq!(nodes.iter().any(|n| n.styles.as_slice().contains(&crate::look::HOME_MORE)), more.is_some());
            let heading = format!("Needs you · {count}");
            main_find(view.tree(), Role::Heading { level: 2 }, heading.as_bytes());
            assert_action(&mut view, Role::Link, b"All needs", inbox_act());
            if let Some(more) = more {
                assert_action(&mut view, Role::Link, more.as_bytes(), inbox_act());
            }
        }
    }
}
#[test]
#[expect(clippy::disallowed_methods, reason = "inspect the folded and open parts of the line")]
fn a_compact_question_keeps_its_choice_and_undo_in_place() {
    use d::pages::needs::Act as N;
    let mut root = everyday(false, &[QUESTIONS[0], PARSED], true);
    let choice = N::Choose { object: PARSED, words: b"MIT".as_slice().into() };
    let mut browser = f::browser_page_view(&root);
    let line = styled(browser.tree(), crate::look::HOME_LINE);
    let parts = children(subtree(browser.tree(), line.id));
    assert_eq!(parts[0].styles.as_slice(), &[crate::look::HOME_LINE_GLYPH]);
    assert_eq!(parts[0].size, 1, "a question keeps an empty glyph place");
    assert_eq!(parts[1].role, Role::Disclosure);
    let opened = children(subtree(browser.tree(), parts[1].id));
    assert!(opened[0].states.as_slice().contains(&skein_ui::State::ShownFolded));
    assert_eq!(opened[0].hint.as_deref(), Some(b"a question".as_slice()));
    assert_eq!(f::nodes_text(subtree(browser.tree(), opened[0].id)).as_ref(), b"Which license?");
    assert_eq!(parts[2].name.as_deref(), Some(b"under 1 min".as_slice()));
    assert_eq!(parts[3].name.as_deref(), Some(b"MIT".as_slice()));
    let detail = subtree(browser.tree(), opened[1].id);
    assert!(!detail.iter().any(|node| node.name.as_deref() == Some(b"MIT")));
    assert!(!detail.iter().any(|node| node.states.as_slice().contains(&skein_ui::State::ShownFolded)));
    assert_action(
        &mut browser,
        Role::Link,
        b"Tell it something else",
        d::pages::Act::Needs(N::Open { object: PARSED }),
    );
    assert_action(
        &mut browser,
        Role::Button,
        b"Apache",
        d::pages::Act::Needs(N::Choose { object: PARSED, words: b"Apache".as_slice().into() }),
    );
    assert_action(&mut browser, Role::Button, b"MIT", d::pages::Act::Needs(choice.clone()));

    let mut terminal = f::page_view(&root);
    let mut print = skein_ui_text::Print::new(&terminal.limits().tree).unwrap();
    skein_ui_text::render(terminal.tree(), b"temper", None, &mut print);
    let mut numbers = List::with_capacity(2);
    for (role, label, action) in [
        (Role::Link, b"Which license?".as_slice(), N::Open { object: PARSED }),
        (Role::Button, b"MIT".as_slice(), choice.clone()),
    ] {
        let node = main_find(terminal.tree(), role, label);
        let number = print.numbers.iter().position(|id| *id == node).unwrap() + 1;
        let number = skein_lib::Decimal::of(u64::try_from(number).unwrap());
        let skein_ui_text::Command::Act { node: pressed, first, .. } = skein_ui_text::command(
            number.as_bytes(),
            Some(print.numbers.as_slice()),
            terminal.tree(),
            terminal.limits().tree.text_per_node,
        ) else {
            panic!("inline command")
        };
        assert_eq!(pressed, node);
        assert_eq!(crate::act(&mut terminal, pressed, first), Some(d::Action::Pages(d::pages::Act::Needs(action))));
        numbers.push(number).unwrap();
    }
    let line = skein_lib::bytes::concat(&[
        b"[",
        numbers.get(0).unwrap().as_bytes(),
        b"] Which license? \xc2\xb7 under 1 min [",
        numbers.get(1).unwrap().as_bytes(),
        b"] MIT",
    ]);
    assert!(skein_lib::bytes::find(print.text.as_slice(), &line).is_some());
    needs_act(&mut root, choice);
    let mut answered = f::browser_page_view(&root);
    assert_action(
        &mut answered,
        Role::Button,
        b"Undo",
        d::pages::Act::Needs(N::Undo { subject: d::pages::needs::Subject::Object(PARSED) }),
    );
    assert!(!main_nodes(answered.tree()).iter().any(|node| node.styles.as_slice().contains(&crate::look::HOME_LINE)));
    needs_act(&mut root, N::Undo { subject: d::pages::needs::Subject::Object(PARSED) });
    let mut restored = f::browser_page_view(&root);
    assert_action(
        &mut restored,
        Role::Button,
        b"MIT",
        d::pages::Act::Needs(N::Choose { object: PARSED, words: b"MIT".as_slice().into() }),
    );
}
#[test]
fn nonquestion_need_keeps_its_kind_and_deciding_act() {
    for (object, kind, action) in [
        (c::ObjectKey::PersonTask(f::INBOX_TASK), "a person task", "Open"),
        (c::ObjectKey::Escalation(f::INBOX_TASK), "held", "Release"),
        (
            c::ObjectKey::Proposal(c::ProposalKey {
                proposer: c::Proposer::Task(f::INBOX_TASK),
                number: f::INBOX_QUESTION,
            }),
            "a proposal",
            "Accept",
        ),
    ] {
        let root = everyday(false, &[object], true);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            contains(&f::main_text(view.tree()), kind);
            main_find(view.tree(), Role::Button, action.as_bytes());
        }
    }
}

// Home's span cases build four minutes after its fixture's epoch.
const FOUR_MINUTES: skein_lib::Wall = skein_lib::Wall::from_nanos(240_000_000_000);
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
        live: c::Tasks { rows: live_rows, more, ended_mark: 0 },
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
fn chats_keep_live_then_ended_status_age_names_and_events() {
    for (more, after, name, label) in [
        (false, false, "All 3 chats", "All 3"),
        (true, false, "All 3+ chats", "All 3+"),
        (false, true, "All 3+ chats", "All 3+"),
    ] {
        let root = home_chats(chat_fixture(2, 1, more, after));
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
fn home_shows_a_named_chat_by_its_name() {
    let mut chats = chat_fixture(1, 0, false, false);
    chats.live.rows.get_mut(0).unwrap().chip.name = Some(f::delegation::text(b"Away mode"));
    let root = home_chats(chats);
    let view = timed_view(&root, true);
    let link = main_find(view.tree(), Role::Link, b"Away mode, waiting on you, 4 min");
    assert!(f::nodes_text(subtree(view.tree(), link)).starts_with(b"Away mode"));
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
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "test fixtures and assertions inspect semantic nodes and public event deliveries"
)]
fn sections_are_hidden_while_to_begin_shows() {
    for (objects, chats_count, need_line, chat_line) in [
        (&[][..], 0, "", "No chats yet."),
        (&[PARSED][..], 1, "Which license?", "README"),
        (&[PARSED, QUESTIONS[0], QUESTIONS[1]][..], 1, "Which license?", "README"),
    ] {
        for shown in [true, false] {
            let mut root = home_documents(
                forge_rows(true),
                false,
                false,
                Some(NeedsFixture { objects, delivered: true, decided: true }),
                Some(chat_fixture(chats_count, 0, false, false)),
            )
            .0;
            if !shown {
                drive(&mut root, d::Event::Act { action: d::Action::Pages(d::pages::Act::SkipToBegin) });
            }
            for view in [f::page_view(&root), f::browser_page_view(&root)] {
                let styles = section_styles(view.tree());
                assert_eq!(
                    styles.contains(&crate::look::HOME_NEEDS),
                    !shown && !objects.is_empty(),
                    "needs: {objects:?}, shown={shown}"
                );
                assert_eq!(styles.contains(&crate::look::HOME_CHATS), !shown, "chats: {objects:?}, shown={shown}");
                let nodes = main_nodes(view.tree());
                if shown {
                    assert!(!nodes.iter().any(|node| node.role == Role::Heading { level: 2 }
                        && node.name.as_deref() == Some("Needs you · 1".as_bytes())));
                    assert!(
                        !nodes
                            .iter()
                            .any(|node| node.role == Role::Link && node.name.as_deref() == Some(b"All 1 chats"))
                    );
                    absent(&f::main_text(view.tree()), "Which license?");
                } else {
                    if !objects.is_empty() {
                        let needs = styled(view.tree(), crate::look::HOME_NEEDS);
                        contains(&f::nodes_text(subtree(view.tree(), needs.id)), need_line);
                    }
                    let chats = styled(view.tree(), crate::look::HOME_CHATS);
                    contains(&f::nodes_text(subtree(view.tree(), chats.id)), chat_line);
                    if chats_count == 0 {
                        assert!(!nodes.iter().any(|node| node.role == Role::Link
                            && node.name.as_deref().is_some_and(|name| name.starts_with(b"All "))));
                    } else {
                        main_find(view.tree(), Role::Link, b"All 1 chats");
                    }
                }
            }
        }
    }
}

#[test]
fn read_need_without_a_title_links_by_task_number() {
    let root = everyday(false, &QUESTIONS[6..], true);
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        assert_action(
            &mut view,
            Role::Link,
            b"Task 9",
            d::pages::Act::Go { address: Address::Task { task: f::INBOX_TASK } },
        );
        assert_action(
            &mut view,
            Role::Button,
            b"Tell it something else",
            d::pages::Act::Needs(d::pages::needs::Act::Open { object: QUESTIONS[6] }),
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
    for (configured, repository, note) in [
        (false, false, "Two steps left. Skip them if you like; they stay in How work runs and Ask temper."),
        (false, true, "One step left. Skip it if you like; it stays in Ask temper."),
        (true, false, "One step left. Skip it if you like; it stays in How work runs."),
    ] {
        let (root, _) = home_root(forge_rows(repository), configured, false);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let node = styled(view.tree(), crate::look::HOME_NOTE);
            assert_eq!(node.role, Role::Paragraph);
            assert_eq!(node.name.as_deref(), Some(note.as_bytes()));
        }
    }
}

#[test]
fn home_waits_for_settings_and_dismissals_before_the_card() {
    for (dismissed, settings) in [(None, true), (Some(&[][..]), false)] {
        let (root, _) = home_documents_with_reads(forge_rows(true), false, false, None, None, dismissed, settings);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let text = f::main_text(view.tree());
            absent(&text, "To begin");
            absent(&text, "Shop is ready.");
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
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        let text = f::main_text(view.tree());
        absent(&text, "To begin");
        absent(&text, "Shop is ready.");
        main_find(view.tree(), Role::Heading { level: 1 }, b"Nothing needs you.");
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
            assert_eq!(crate::href(&mut view, id).as_deref(), Some(b"/accounts".as_slice()));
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
    row.chip.executor = c::ChipExecutor::Agent { charter: 37 };
    let task = row.chip.task;
    let mut rows = List::with_capacity(1);
    rows.push(row).expect("one asking chat");
    deliver(
        &mut root,
        live.expect("Settings watches chats"),
        c::Delivery::Tasks(Box::new(c::Tasks { ended_mark: 0, rows, more: false })),
    );
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        let link = f::find(view.tree(), Role::Link, b"Ask temper").unwrap();
        assert_eq!(crate::href(&mut view, link).as_deref(), Some(b"/chats/9".as_slice()));
        assert_eq!(
            crate::act(&mut view, link, Act::Press),
            Some(d::Action::Pages(d::pages::Act::Go { address: Address::Chat { task } }))
        );
        let menu = f::find(view.tree(), Role::MenuItem, b"Ask temper").unwrap();
        assert_eq!(
            crate::act(&mut view, menu, Act::Press),
            Some(d::Action::Pages(d::pages::Act::Go { address: Address::Chat { task } }))
        );
        let text = f::main_text(view.tree());
        assert!(skein_lib::bytes::find(&text, b"Hello").is_none(), "the watched row is not drawn on Settings");
    }
}

// Four epoch days leave room for the table's three-day previous sitting.

const CHAT_SENTENCE: &str = "A chat suits one change. For bigger work, a chat can write a draft beside it and start a goal from it: a plan, its tasks, landing.";

fn status_home(parts: w::ProjectStatus, answered: bool, beginning: bool, goals: bool) -> d::Domain {
    let fixture = StatusFixture {
        document: Some(parts),
        changes: None,
        answered,
        goals,
        shown: goals,
        goal_rows: None,
        away: None,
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
fn the_kicker_says_when_you_last_looked() {
    // The fractional spans prove the displayed unit is rounded down.
    for (seconds, expected) in [
        (61, "Monday, 00:00 · you last looked a minute ago"),
        (179, "Monday, 00:00 · you last looked 2 minutes ago"),
        (3601, "Monday, 00:00 · you last looked an hour ago"),
        (35_999, "Monday, 00:00 · you last looked 9 hours ago"),
        (86_401, "Monday, 00:00 · you last looked a day ago"),
        (259_201, "Monday, 00:00 · you last looked 3 days ago"),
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
        (5, 0, 0, 0, "Nothing needs you."),
        (9, 2, 3, 3, "The last piece of work landed 6 minutes ago. Nothing needs you."),
        (9, 2, 3, 2, "One piece of work landed since you last looked. Nothing needs you."),
        (9, 2, 3, 1, "Two pieces of work landed since you last looked. Nothing needs you."),
        (15, 2, 14, 2, "12 pieces of work landed since you last looked. Nothing needs you."),
    ] {
        let mut parts = status_parts();
        parts.landed = landed;
        parts.seen = seen;
        parts.main = main;
        parts.seen_main = seen_main;
        parts.last_landed = Some(STATUS_NOW - STATUS_MINUTE);
        if main == 0 {
            parts.last_main = None;
        }
        let root = status_home(parts, true, false, false);
        for browser in [false, true] {
            let view = status_view(&root, browser);
            main_find(view.tree(), Role::Heading { level: 1 }, headline.as_bytes());
            contains(&printed(&view), headline);
        }
    }
}
#[test]
fn the_headline_counts_needs_without_a_status_document() {
    needs_alone(&everyday(false, &[], true));
}

fn needs_alone(root: &d::Domain) {
    for browser in [false, true] {
        let view = status_view(root, browser);
        main_find(view.tree(), Role::Heading { level: 1 }, b"Nothing needs you.");
        let text = f::main_text(view.tree());
        absent(&text, "you last looked");
        absent(&text, "Landing:");
        no_brief_prose(&view);
    }
}
#[test]
fn home_draws_the_first_sitting_before_or_after_the_look_answers() {
    use f::home::{answer_status_look, deliver_status, home_status_entry};
    let (mut root, watch, attempt) = home_status_entry();
    needs_alone(&root);
    let mut status = status_parts();
    deliver_status(&mut root, watch, &status);
    let first = home_drawings(&root);
    for text in &first {
        contains(text, "you last looked 9 hours ago");
        contains(text, "Two pieces of work landed since you last looked. Nothing needs you.");
        contains(text, "Landing: 3 queued");
    }

    let (mut answered, second_watch, second_attempt) = home_status_entry();
    answer_status_look(&mut answered, second_attempt);
    needs_alone(&answered);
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
    status.queued = 2;
    status.last_main = Some(STATUS_NOW - STATUS_MINUTE);
    deliver_status(&mut root, watch, &status);
    for text in home_drawings(&root) {
        contains(&text, "Three pieces of work landed since you last looked. Nothing needs you.");
        contains(&text, "Landing: 2 queued · last landed a minute ago");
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
        needs_alone(&root);
    }
}

#[test]
fn the_foot_says_what_is_queued() {
    for (queued, last, red, branch, expected) in [
        (
            3,
            Some(STATUS_NOW - 6 * STATUS_MINUTE),
            false,
            b"main".as_slice(),
            "Landing: 3 queued · last landed 6 min ago · Work · Changes",
        ),
        (
            3,
            Some(STATUS_NOW - STATUS_MINUTE),
            false,
            b"main".as_slice(),
            "Landing: 3 queued · last landed a minute ago · Work · Changes",
        ),
        (
            0,
            Some(STATUS_NOW - 60 * STATUS_MINUTE),
            false,
            b"main".as_slice(),
            "Landing: main last moved 1 h ago · nothing queued · Work · Changes",
        ),
        (0, None, false, b"main".as_slice(), "Landing: nothing has landed yet · Work · Changes"),
        (0, None, true, b"main".as_slice(), "Landing: nothing has landed yet · main red · Work · Changes"),
        (0, None, true, b"".as_slice(), "Landing: nothing has landed yet · landing red · Work · Changes"),
    ] {
        let mut parts = status_parts();
        parts.queued = queued;
        parts.main = u64::from(last.is_some());
        parts.last_landed = Some(STATUS_NOW - STATUS_MINUTE);
        parts.last_main = last;
        parts.red = red;
        parts.branch = branch.into();
        let root = status_home(parts, true, false, false);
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
fn the_foot_links_to_work_and_changes() {
    let root = status_home(status_parts(), true, false, false);
    for browser in [false, true] {
        let mut view = status_view(&root, browser);
        for (label, url, address) in [
            (
                b"Work".as_slice(),
                b"/projects/1/work".as_slice(),
                Address::Work { project: f::PROJECT, filter: d::WorkFilter::All },
            ),
            (b"Changes".as_slice(), b"/projects/1/changes".as_slice(), Address::Changes { project: f::PROJECT }),
        ] {
            let link = main_find(view.tree(), Role::Link, label);
            assert_eq!(crate::href(&mut view, link).as_deref(), Some(url));
            assert_eq!(crate::act(&mut view, link, Act::Press), Some(d::Action::Pages(d::pages::Act::Go { address })));
        }
    }
}
#[test]
fn no_foot_while_to_begin_shows() {
    let root = status_home(status_parts(), true, true, false);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        main_find(view.tree(), Role::Heading { level: 1 }, b"Shop is ready.");
        absent(&f::main_text(view.tree()), "Landing:");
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

const PARSED: c::ObjectKey = c::ObjectKey::Question { task: f::INBOX_TASK, message: 8 };
fn needs_act(root: &mut d::Domain, act: d::pages::needs::Act) {
    drive(root, d::Event::Act { action: d::Action::Pages(d::pages::Act::Needs(act)) });
}
#[test]
fn home_cards_prefix_the_milestone_and_goal() {
    let root = f::needs::with_task(super::needs::milestone_task(true), d::address::Filter::ALL);
    let card = root.pages().inbox().unwrap().cards.get(0).unwrap();
    for words in [f::browser_words(), f::words()] {
        let mut builder = skein_ui::Builder::new(&f::tree_limits());
        let mut bindings = crate::frame::Bindings::new(128);
        crate::pages::home_cards::cards(
            &mut builder,
            &root,
            &[d::pages::needs::Need::Card(card)],
            true,
            &words,
            &mut bindings,
            &mut crate::words::Times::new(f::NOW),
        );
        let tree = builder.finish();
        let from = styled(&tree, crate::look::NEED_FROM);
        let text = f::nodes_text(subtree(&tree, from.id));
        contains(&text, "Store shape › S7 history in task logs › Keep task history · a question");
        let milestone = styled(&tree, crate::look::MS_FROM);
        assert_eq!(
            bindings.decode(milestone.binding.unwrap().token, Act::Press),
            Some(d::Action::Pages(d::pages::Act::Go { address: Address::Task { task: 700 } }))
        );
    }
}

#[test]
fn project_home_from_lines_use_the_need_parts_and_the_person_requester() {
    use w::Record;
    const MILESTONE: u64 = 700;
    const GOAL: u64 = 701;
    const REQUESTER: u64 = 702;
    let mut page = WatchedHome::new(4);
    let mut part = w::NeedPart {
        requester: None,
        milestone: Some(w::ChangeFrom { task: MILESTONE, title: b"Store shape".as_slice().into() }),
        goal: Some(w::ChangeFrom { task: GOAL, title: b"S7 task logs".as_slice().into() }),
    };
    let c::ReadValue::Question(mut question) = f::home::home_need_page(QUESTIONS[0]) else {
        panic!("question fixture")
    };
    question.task.title = f::task::document_words(b"Keep task history");
    let question = f::home::need_row(QUESTIONS[0], c::ReadValue::Question(question));
    let mut person = f::needs::person();
    person.requester = c::Requester::Task(REQUESTER);
    person.contract = c::TaskContractDocument::Report { words: 4096 };
    let person_task = person.task.task;
    let person = f::home::need_row(c::ObjectKey::PersonTask(person_task), c::ReadValue::PersonTask(Box::new(person)));
    let mut draw = |mut row: c::InboxEntry, part: &w::NeedPart, from: &str, milestone: bool| {
        row.parts = List::from_boxed(Box::new([c::RowPart::Value(jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: part.encode(&w::CEILINGS).unwrap(),
        })]));
        assert!(page.deliver(page.needs, List::from_boxed(Box::new([row])), 1).is_empty());
        let mut view = f::browser_page_view(&page.root);
        let line = styled(view.tree(), crate::look::NEED_FROM);
        contains(&f::nodes_text(subtree(view.tree(), line.id)), from);
        if milestone {
            assert_action(
                &mut view,
                Role::Link,
                b"Store shape",
                d::pages::Act::Go { address: Address::Task { task: MILESTONE } },
            );
        } else {
            absent(&f::nodes_text(subtree(view.tree(), line.id)), "Store shape");
        }
    };
    draw(question, &part, "Store shape › S7 task logs › Keep task history", true);
    part.requester = Some(w::ChangeFrom { task: REQUESTER, title: b"Review records".as_slice().into() });
    draw(person.clone(), &part, "Store shape › S7 task logs › Review records", true);
    part.goal.as_mut().unwrap().task = person_task;
    draw(person, &part, "Review records", false);
}

#[test]
fn parsed_home_card_prints_choices_and_opens_needs_for_words() {
    use d::pages::needs::Act as N;
    let root = everyday(false, &[PARSED, QUESTIONS[0]], true);
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        main_find(view.tree(), Role::Paragraph, b"Which license?");
        assert_eq!(styled(view.tree(), crate::look::RECOMMENDED).name.as_deref(), Some(b"MIT".as_slice()));
        main_find(view.tree(), Role::Text, b"recommended");
        assert_action(
            &mut view,
            Role::Button,
            b"MIT",
            d::pages::Act::Needs(N::Choose { object: PARSED, words: b"MIT".as_slice().into() }),
        );
        assert_action(
            &mut view,
            Role::Button,
            b"Apache",
            d::pages::Act::Needs(N::Choose { object: PARSED, words: b"Apache".as_slice().into() }),
        );
        assert_first_card_action(
            &mut view,
            b"Tell it something else",
            d::pages::Act::Needs(N::Open { object: PARSED }),
        );
        assert!(f::find(view.tree(), Role::Button, b"Later").is_none());
        assert!(f::find(view.tree(), Role::Disclosure, b"What the agent saw").is_none());
    }
    let print = printed(&f::page_view(&root));
    for words in
        ["Which license?", "MIT", "Apache", "Tell it something else", "Add a README · a question · under 1 min"]
    {
        contains(&print, words);
    }
}
#[test]
#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic subtrees and public action deliveries")]
fn home_answered_lines_precede_card_count_falls_and_undo_restores_it() {
    use d::pages::needs::Act as N;
    let mut root = everyday(false, &[PARSED, QUESTIONS[0]], true);
    needs_act(&mut root, N::Choose { object: PARSED, words: b"MIT".as_slice().into() });
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        main_find(view.tree(), Role::Heading { level: 1 }, b"One thing needs you.");
        main_find(view.tree(), Role::Heading { level: 2 }, "Needs you · 1".as_bytes());
        let parts = children(subtree(view.tree(), styled(view.tree(), crate::look::HOME_NEEDS).id));
        assert_eq!(parts[0].styles.as_slice(), &[crate::look::HOME_HEAD]);
        assert_eq!(parts[1].styles.as_slice(), &[crate::look::ANSWERED]);
        assert_eq!(parts[2].styles.as_slice(), &[crate::look::NEED_CARD]);
        assert_action(
            &mut view,
            Role::Button,
            b"Undo",
            d::pages::Act::Needs(N::Undo { subject: d::pages::needs::Subject::Object(PARSED) }),
        );
    }
    contains(&printed(&f::page_view(&root)), "Add a README: MIT");
    needs_act(&mut root, N::Undo { subject: d::pages::needs::Subject::Object(PARSED) });
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        main_find(view.tree(), Role::Heading { level: 1 }, b"Two things need you.");
        assert!(!main_nodes(view.tree()).iter().any(|n| n.styles.as_slice().contains(&crate::look::ANSWERED)));
    }
}
#[test]
#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic subtrees and public action deliveries")]
fn home_answered_window_expires_and_sets_the_next_change() {
    use d::pages::needs::{ANSWERED_ON_HOME, Act as N};
    let mut root = everyday(false, &[PARSED, QUESTIONS[0]], true);
    needs_act(&mut root, N::Choose { object: PARSED, words: b"MIT".as_slice().into() });
    let end = skein_lib::Wall::from_nanos(f::NOW.as_nanos().checked_add(ANSWERED_ON_HOME.as_nanos()).unwrap());
    for browser in [false, true] {
        let mut view = f::view_of(if browser { f::browser_words() } else { f::words() });
        crate::build(&mut view, &root, skein_lib::Wall::from_nanos(end.as_nanos() - 1), &mut Queue::uncapped());
        styled(view.tree(), crate::look::ANSWERED);
        assert_eq!(view.next_change(), Some(end));
        crate::build(&mut view, &root, end, &mut Queue::uncapped());
        assert!(!main_nodes(view.tree()).iter().any(|n| n.styles.as_slice().contains(&crate::look::ANSWERED)));
    }
}
#[test]
fn later_need_keeps_its_line_or_its_full_card_meta() {
    use d::pages::needs::Act as N;
    for objects in [&[PARSED][..], &[PARSED, QUESTIONS[0]][..]] {
        let mut root = everyday(false, objects, true);
        needs_act(&mut root, N::Later { object: PARSED });
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let card = styled(view.tree(), crate::look::NEED_CARD);
            let text = f::nodes_text(subtree(view.tree(), card.id));
            contains(&text, "Which license?");
            if objects.len() == 1 {
                contains(&text, "later");
            } else {
                absent(&text, "later");
                let line = styled(view.tree(), crate::look::HOME_LINE);
                contains(&f::nodes_text(subtree(view.tree(), line.id)), "Which license?");
            }
        }
    }
}
#[test]
fn phone_cards_keep_recommended_act_and_more() {
    for objects in [&[PARSED][..], &[PARSED, QUESTIONS[0]][..]] {
        let root = everyday(false, objects, true);
        let mut view = f::browser_page_view(&root);
        let card = styled(view.tree(), crate::look::NEED_CARD);
        let nodes = subtree(view.tree(), card.id);
        let mut primary = false;
        let mut more = false;
        for node in nodes {
            primary |= node.styles.as_slice().contains(&crate::look::RECOMMENDED);
            more |= node.styles.as_slice().contains(&crate::look::NEED_MORE);
        }
        assert!(primary);
        assert!(more);
        assert_first_card_action(
            &mut view,
            b"More",
            d::pages::Act::Needs(d::pages::needs::Act::Open { object: PARSED }),
        );
        absent(&f::main_text(view.tree()), "Answer, one at a time");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic subtrees and public action deliveries")]
fn home_refusal_reopens_the_card_with_the_engines_words() {
    use d::pages::needs::{Act as N, HOLD};
    let mut root = everyday(false, &[PARSED], true);
    needs_act(&mut root, N::Choose { object: PARSED, words: b"MIT".as_slice().into() });
    let env = skein_lib::Env { now: skein_lib::Time::ZERO.saturating_add(HOLD), wall: f::NOW, limits: home_limits() };
    let attempt = super::toast::sent_answer(&mut root, &env);
    super::toast::refuse_answer(&mut root, &env, attempt, c::Refusal::NotOffered);
    for view in [f::page_view(&root), f::browser_page_view(&root)] {
        let card = styled(view.tree(), crate::look::NEED_CARD);
        let nodes = subtree(view.tree(), card.id);
        let question =
            nodes.iter().position(|node| node.styles.as_slice().contains(&crate::look::ASK_QUESTION)).unwrap();
        let refusal =
            nodes.iter().position(|node| node.name.as_deref() == Some(b"This act is not offered".as_slice())).unwrap();
        let acts = nodes.iter().position(|node| node.styles.as_slice().contains(&crate::look::NEED_ACTS)).unwrap();
        assert!(question < refusal && refusal < acts);
        main_find(view.tree(), Role::Heading { level: 1 }, b"One thing needs you.");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic subtrees")]
fn a_compact_home_line_keeps_its_refusal_after_its_text() {
    use d::pages::needs::{Act as N, HOLD};
    let mut root = everyday(false, &[QUESTIONS[0], PARSED], true);
    needs_act(&mut root, N::Choose { object: PARSED, words: b"MIT".as_slice().into() });
    let env = skein_lib::Env { now: skein_lib::Time::ZERO.saturating_add(HOLD), wall: f::NOW, limits: home_limits() };
    let attempt = super::toast::sent_answer(&mut root, &env);
    super::toast::refuse_answer(&mut root, &env, attempt, c::Refusal::NotOffered);
    for (view, browser) in [(f::page_view(&root), false), (f::browser_page_view(&root), true)] {
        let line = styled(view.tree(), crate::look::HOME_LINE);
        let nodes = subtree(view.tree(), line.id);
        let refusal = nodes.iter().find(|node| node.styles.as_slice().contains(&crate::look::REFUSAL)).unwrap();
        assert_eq!(refusal.states.as_slice().contains(&skein_ui::State::ShownFolded), browser);
        let text = f::nodes_text(nodes);
        let question = skein_lib::bytes::find(&text, b"Which license?").unwrap();
        let refusal = skein_lib::bytes::find(&text, b"This act is not offered").unwrap();
        assert!(question < refusal);
    }
}
#[test]
#[expect(clippy::disallowed_methods, reason = "test assertions inspect semantic subtrees and public action deliveries")]
fn home_funds_and_proposal_keep_decisions_confirmation_and_short_lines() {
    let proposal = c::ObjectKey::Proposal(c::ProposalKey {
        proposer: c::Proposer::Task(f::INBOX_TASK),
        number: f::INBOX_QUESTION,
    });
    let funds = c::ObjectKey::Escalation(10);
    for (object, name, kind) in
        [(proposal, b"Accept".as_slice(), c::ActKind::Accept), (funds, b"Release", c::ActKind::Release)]
    {
        let mut root = everyday(false, &[object], true);
        for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
            let button = main_find(view.tree(), Role::Button, name);
            let Some(d::Action::Pages(action @ d::pages::Act::Decide { act, .. })) =
                crate::act(&mut view, button, Act::Press)
            else {
                panic!("decision")
            };
            assert_eq!(act, kind);
            if object == funds {
                main_find(view.tree(), Role::Paragraph, b"31 of 40 used.");
                main_find(view.tree(), Role::Disclosure, b"Leave held");
            }
            drive(&mut root, d::Event::Act { action: d::Action::Pages(action) });
            let mut confirmed = f::browser_page_view(&root);
            assert!(main_nodes(confirmed.tree()).iter().any(|node| node.role == Role::Dialog));
            assert_action(&mut confirmed, Role::Button, name, d::pages::Act::Confirm);
            drive(&mut root, d::Event::Act { action: d::Action::Pages(d::pages::Act::Cancel) });
        }
    }
    let mut root = everyday(false, &[PARSED, funds], true);
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        let line = styled(view.tree(), crate::look::HOME_LINE);
        contains(&f::nodes_text(subtree(view.tree(), line.id)), "31 of 40 used.");
        let release = main_find(view.tree(), Role::Button, b"Release");
        let Some(d::Action::Pages(action @ d::pages::Act::Decide { act: c::ActKind::Release, object, .. })) =
            crate::act(&mut view, release, Act::Press)
        else {
            panic!("release from the line")
        };
        assert_eq!(object, funds);
        drive(&mut root, d::Event::Act { action: d::Action::Pages(action) });
        let mut confirmed = f::browser_page_view(&root);
        main_find(confirmed.tree(), Role::Dialog, b"Release this task?");
        assert_action(&mut confirmed, Role::Button, b"Release", d::pages::Act::Confirm);
        drive(&mut root, d::Event::Act { action: d::Action::Pages(d::pages::Act::Cancel) });
    }
}

const STAND: &[u8] = b"Where things stand";
const AFTERNOON: u64 = STATUS_NOW + (15 * 60 + 3) * STATUS_MINUTE;

fn stand_home(goals: ChatFixture, changes: w::ChangesPanel, status: Option<w::ProjectStatus>) -> d::Domain {
    stand_home_with_changes_watch(goals, changes, status).0
}

fn stand_home_with_changes_watch(
    goals: ChatFixture,
    changes: w::ChangesPanel,
    status: Option<w::ProjectStatus>,
) -> (d::Domain, Token) {
    let fixture = StatusFixture {
        document: status,
        changes: Some(changes),
        answered: true,
        goals: true,
        shown: true,
        goal_rows: Some(goals),
        away: None,
    };
    let mut chats = chat_fixture(1, 0, false, false);
    let chat = chats.live.rows.get_mut(0).unwrap();
    chat.chip.task = 70;
    chat.chip.title = f::task::document_words(b"The comment is stale");
    chat.last_activity = skein_lib::Wall::from_nanos(AFTERNOON);
    let (root, _, changes) = f::home::home_documents_with_changes_watch(
        forge_rows(true),
        true,
        true,
        Some(NeedsFixture {
            objects: &[c::ObjectKey::Question { task: 9, message: 1 }, c::ObjectKey::Question { task: 9, message: 2 }],
            delivered: true,
            decided: true,
        }),
        Some(chats),
        Some(&[]),
        true,
        Some(&fixture),
    );
    (root, changes.expect("Where things stand watches changes"))
}

fn stand_view(root: &d::Domain, browser: bool) -> crate::View {
    home_view_at(root, browser, skein_lib::Wall::from_nanos(AFTERNOON + STATUS_MINUTE))
}

fn repair() -> w::Attention {
    w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci })
}

fn goal_line(task: u64, title: &[u8]) -> c::TaskLine {
    let mut goal = f::goals::line();
    goal.chip.task = task;
    goal.chip.title = f::goal::text(title);
    goal.tracked = Some(1);
    goal
}

fn stand_link(view: &mut crate::View, name: &[u8], address: Address) {
    let region = main_find(view.tree(), Role::Region, STAND);
    for node in subtree(view.tree(), region) {
        if node.role == Role::Link && node.name.as_deref() == Some(name) {
            let id = node.id;
            assert_eq!(crate::act(view, id, Act::Press), Some(d::Action::Pages(d::pages::Act::Go { address })));
            return;
        }
    }
    panic!("standing region has no link named {name:?}");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "inspect the order and semantics of Home's linked rows")]
fn where_things_stand_replaces_chats_and_links_attention_first() {
    let mut goals = chat_fixture(7, 0, false, false);
    for row in goals.live.rows.iter_mut() {
        row.tracked = Some(1);
        match row.chip.task {
            9 => {
                row.delegates_done = 5;
                row.delegates_total = 6;
                row.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::goal_part(
                    Some((b"A goal report.", f::NOW)),
                    None,
                )]));
            }
            10 => {
                row.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::goal_part_with_attention(
                    None,
                    None,
                    false,
                    Some(repair()),
                )]));
            }
            11 => {
                row.chip.phase = c::Phase::Waiting;
                row.chip.details.phase =
                    c::ChipPhase::Waiting { dependencies: List::with_capacity(0), more: false, holds: true };
            }
            12.. => row.last_activity = skein_lib::Wall::from_nanos(AFTERNOON),
            0..=8 => unreachable!("fixture starts at task 9"),
        }
    }
    let root = stand_home(goals, f::home::empty_changes(), Some(status_parts()));
    for browser in [false, true] {
        let mut view = stand_view(&root, browser);
        let region = main_find(view.tree(), Role::Region, STAND);
        let nodes = subtree(view.tree(), region);
        let head = &nodes[1];
        assert!(head.styles.as_slice().contains(&crate::look::HOME_HEAD));
        main_find(view.tree(), Role::Heading { level: 2 }, "Where things stand · 7 in flight".as_bytes());
        for name in [b"Goals".as_slice(), b"Chats"] {
            assert!(f::find(view.tree(), Role::Region, name).is_none());
        }
        let text = f::nodes_text(nodes);
        absent(&text, "A goal report.");
        let repair = skein_lib::bytes::find(&text, b"Repairing: CI failed at its updated head.").unwrap();
        let waits = skein_lib::bytes::find(&text, b"Waits on you: two questions.").unwrap();
        let ordinary = skein_lib::bytes::find(&text, b"Tests").unwrap();
        assert!(repair < waits && waits < ordinary);
        let names: Box<[_]> =
            nodes.iter().filter(|n| n.role == Role::Link).map(|n| n.name.as_deref().unwrap()).collect();
        assert_eq!(names.len(), 8, "one link a line plus Work");
        assert_eq!(names[0], b"Work");
        assert!(names[1].starts_with(b"! Rust"));
        assert_eq!(names[2], "! README · 5 / 6 · needs you".as_bytes());
        assert!(names[7].starts_with("· Repository".as_bytes()));
        assert_eq!(f::find(view.tree(), Role::Figure, b"5 done of 6").is_some(), browser);
        stand_link(&mut view, "! README · 5 / 6 · needs you".as_bytes(), Address::Task { task: 9 });
        stand_link(&mut view, b"Work", Address::Work { project: f::PROJECT, filter: d::WorkFilter::All });
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "inspect each waiting link and its following terminal line")]
fn where_things_stand_puts_the_wait_beneath_the_goal() {
    use crate::look;

    const FORK: u64 = 20;
    const TITLE: &[u8] = b"Fork core crash sweeps at their held prefixes and their journeys";
    const REPAIR: &str = "Repairing: CI failed at its updated head.";
    let waits = [
        (
            21,
            "Check replay",
            &[FORK][..],
            false,
            false,
            "Waits on Fork core crash sweeps at their held prefixes and their journeys",
        ),
        (22, "Check memory", &[][..], true, false, "Waits for its resources"),
        (23, "Check the release", &[20, 21, 22][..], false, false, "Waits on 3 tasks"),
        (24, "Repair the harness", &[99][..], false, true, REPAIR),
    ];
    let mut goals = chat_fixture(0, 0, false, false);
    goals.live.rows = List::with_capacity(5);
    let mut fork = goal_line(FORK, TITLE);
    fork.delegates_total = 2;
    fork.delegates_done = 1;
    goals.live.rows.push(fork).unwrap();
    for (task, title, dependencies, holds, attention, _) in waits {
        let mut row = goal_line(task, title.as_bytes());
        row.delegates_total = 0;
        row.delegates_done = 0;
        row.chip.phase = c::Phase::Waiting;
        row.chip.details.phase =
            c::ChipPhase::Waiting { dependencies: List::from_boxed(dependencies.into()), more: false, holds };
        if attention {
            row.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::goal_part_with_attention(
                None,
                None,
                false,
                Some(repair()),
            )]));
        }
        goals.live.rows.push(row).unwrap();
    }
    let panel = queued_panel(List::from_boxed(Box::new([w::ChangesQueued {
        task: 71,
        title: b"Queue cleanup".as_slice().into(),
        ready_since: AFTERNOON,
        goal: None,
        chat: None,
        milestone: None,
        checks_since: None,
    }])));
    let root = stand_home(goals, panel, Some(status_parts()));
    for browser in [true, false] {
        let mut view = stand_view(&root, browser);
        let terminal = if browser { Box::default() } else { printed(&view) };
        for (task, title, _, _, attention, detail) in waits {
            let mark = if attention { b"! " } else { "· ".as_bytes() };
            let name = skein_lib::bytes::concat(&[mark, title.as_bytes(), " · waiting".as_bytes()]);
            stand_link(&mut view, &name, Address::Task { task });
            if browser {
                let link = main_find(view.tree(), Role::Link, &name);
                let nodes = children(subtree(view.tree(), link));
                let state = nodes.iter().find(|node| node.styles.as_slice().contains(&look::HOME_STAND_STATE)).unwrap();
                assert!(state.styles.as_slice().contains(&look::GOALS_STATE_WAITS));
                assert_eq!(f::nodes_text(subtree(view.tree(), state.id)).as_ref(), b"waiting");
                let beneath = nodes.last().unwrap();
                let (style, absent) = if attention {
                    (look::HOME_STAND_REASON, look::HOME_STAND_WAIT)
                } else {
                    (look::HOME_STAND_WAIT, look::HOME_STAND_REASON)
                };
                assert!(beneath.styles.as_slice().contains(&style));
                assert_eq!(f::nodes_text(subtree(view.tree(), beneath.id)).as_ref(), detail.as_bytes());
                assert!(!nodes.iter().any(|node| node.styles.as_slice().contains(&absent)));
            } else {
                let mut lines = core::str::from_utf8(&terminal).unwrap().lines();
                let line = lines.find(|line| line.as_bytes().ends_with(&name)).expect("the link ends in waiting");
                assert!(line.trim_start().starts_with('['), "one numbered link");
                assert_eq!(lines.next().map(str::trim), Some(detail));
            }
        }
        let stand = main_find(view.tree(), Role::Region, STAND);
        absent(&f::nodes_text(subtree(view.tree(), stand)), "Waits on task 99");
        stand_link(
            &mut view,
            "▸ Fork core crash sweeps at their held prefixes and their journeys · 1 / 2 · running".as_bytes(),
            Address::Task { task: FORK },
        );
        stand_link(&mut view, "▸ Queue cleanup · checking".as_bytes(), Address::Task { task: 71 });
    }
}

fn queued_panel(changes: List<w::ChangesQueued>) -> w::ChangesPanel {
    w::ChangesPanel {
        queues: List::from_boxed(Box::new([w::ChangesQueue {
            way: w::Way::Queue,
            repository: b"owner/repo".as_slice().into(),
            branch: b"main".as_slice().into(),
            in_flight: None,
            red: false,
            changes,
        }])),
        ..f::home::empty_changes()
    }
}

#[test]
fn home_marks_a_lone_held_change_then_clears_it() {
    const TASK: u64 = 71;
    const UNRELATED_GOAL: u64 = 81;
    const TITLE: &[u8] = b"Budget figures";
    const HELD_AT: u64 = AFTERNOON + STATUS_MINUTE - 40 * STATUS_MINUTE;
    const REASON: &str = "Held 40 min: its repairs are spent.";
    let panel = w::ChangesPanel {
        attending: List::from_boxed(Box::new([w::ChangesAttending {
            task: TASK,
            title: TITLE.into(),
            since: HELD_AT,
            attention: w::Attention::ForgeHeld(w::AttentionForgeHeld { since: HELD_AT, hold: w::Hold::Repairs }),
        }])),
        ..f::home::empty_changes()
    };
    // A project with a goal gets Where things stand; this change does not belong to that goal.
    let mut goals = chat_fixture(0, 0, false, false);
    goals.live.rows = List::from_boxed(Box::new([goal_line(UNRELATED_GOAL, b"Store shape")]));
    let (mut root, watch) = stand_home_with_changes_watch(goals, panel, Some(status_parts()));
    for browser in [false, true] {
        let mut view = stand_view(&root, browser);
        stand_link(&mut view, b"! Budget figures", Address::Task { task: TASK });
        let region = main_find(view.tree(), Role::Region, STAND);
        assert!(skein_lib::bytes::find(&f::nodes_text(subtree(view.tree(), region)), REASON.as_bytes()).is_some());
    }

    let queued = queued_panel(List::from_boxed(Box::new([w::ChangesQueued {
        task: TASK,
        title: TITLE.into(),
        ready_since: AFTERNOON,
        checks_since: None,
        goal: None,
        chat: None,
        milestone: None,
    }])));
    f::home::deliver_changes(&mut root, watch, &queued);
    for browser in [false, true] {
        let mut view = stand_view(&root, browser);
        stand_link(&mut view, "▸ Budget figures · checking".as_bytes(), Address::Task { task: TASK });
        let region = main_find(view.tree(), Role::Region, STAND);
        absent(&f::nodes_text(subtree(view.tree(), region)), REASON);
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "set and count a window of 20 linked pieces")]
fn where_things_stand_caps_the_lines_and_links_to_work() {
    // Eight goals older than the chat keep the chat and the eleven lone changes in the first sixteen.
    let mut goals = chat_fixture(0, 0, false, false);
    goals.live.rows = List::with_capacity(8);
    for task in 50..58 {
        goals.live.rows.push(goal_line(task, b"A goal")).unwrap();
    }
    let mut changes = List::with_capacity(12);
    for task in 200..212 {
        let title = if task == 201 {
            "Queued work with a title that goes past the length that one task title on a line can occupy"
        } else {
            "In the queue"
        };
        changes
            .push(w::ChangesQueued {
                task,
                title: title.as_bytes().into(),
                ready_since: AFTERNOON,
                goal: None,
                milestone: None,
                checks_since: None,
                chat: (task == 200)
                    .then(|| w::ChangeFrom { task: 70, title: b"The comment is stale".as_slice().into() }),
            })
            .unwrap();
    }
    let root = stand_home(goals, queued_panel(changes), Some(status_parts()));
    for browser in [false, true] {
        let mut view = stand_view(&root, browser);
        main_find(view.tree(), Role::Heading { level: 2 }, "Where things stand · 20 in flight".as_bytes());
        let list = styled(view.tree(), crate::look::HOME_STAND);
        let links: Box<[_]> = subtree(view.tree(), list.id).iter().filter(|n| n.role == Role::Link).collect();
        assert_eq!(links.len(), 16);
        let chat = "▸ The comment is stale · checking".as_bytes();
        let change = links
            .iter()
            .find(|n| n.name.as_deref().unwrap().starts_with("· Queued work".as_bytes()))
            .unwrap()
            .name
            .clone()
            .unwrap();
        assert!(skein_lib::bytes::find(&change, "… · queued 2nd".as_bytes()).is_some());
        stand_link(&mut view, chat, Address::Chat { task: 70 });
        stand_link(&mut view, &change, Address::Task { task: 201 });
        stand_link(&mut view, b"Four more in Work", Address::Work { project: f::PROJECT, filter: d::WorkFilter::All });
    }
}

fn landed_change(task: u64, title: &[u8], at: u64) -> w::ChangesLanded {
    w::ChangesLanded {
        task,
        title: title.into(),
        at,
        commit: [0; 32],
        default_branch: true,
        goal: None,
        chat: None,
        milestone: None,
        signed: List::with_capacity(0),
    }
}

fn ended_line(mut line: c::TaskLine, at: u64, ending: c::ChipEnding) -> c::TaskLine {
    line.chip.phase = c::Phase::Ended;
    line.chip.details.phase = c::ChipPhase::Ended;
    line.chip.details.details.ending = Some(ending);
    line.ended_at = Some(skein_lib::Wall::from_nanos(at));
    line
}

#[test]
#[expect(clippy::disallowed_methods, reason = "compare the ended list's ordered links across status deliveries")]
fn where_things_stand_only_draws_ended_since_the_previous_look() {
    for status in [None, Some(status_parts())] {
        let delivered = status.is_some();
        let mut goals = chat_fixture(0, 0, false, false);
        let at = skein_lib::Wall::from_nanos(AFTERNOON);
        goals.ended.ended = c::EndedGroup::Rows {
            after: None,
            cut: false,
            rows: List::from_boxed(Box::new([
                ended_line(
                    goal_line(100, b"One failed goal"),
                    AFTERNOON,
                    c::ChipEnding::Failed(f::task::document_words(b"Failed.")),
                ),
                ended_line(
                    goal_line(101, b"One closed goal"),
                    AFTERNOON,
                    c::ChipEnding::Cancelled {
                        by: c::Requester::Person(73),
                        at,
                        reason: f::task::document_words(b"Closed."),
                        result: None,
                    },
                ),
                ended_line(
                    goal_line(102, b"Yesterday's goal"),
                    STATUS_NOW - 10 * 60 * STATUS_MINUTE,
                    c::ChipEnding::Done(c::ResultValue::Report(f::task::document_words(b"Landed."))),
                ),
            ])),
        };
        let changes = w::ChangesPanel {
            landed_default: List::from_boxed(Box::new([landed_change(103, b"Independent change", AFTERNOON)])),
            ..f::home::empty_changes()
        };
        let root = stand_home(goals, changes, status);
        assert!(root.has_goals(f::PROJECT));
        for browser in [false, true] {
            let mut view = stand_view(&root, browser);
            if delivered {
                main_find(view.tree(), Role::Heading { level: 2 }, STAND);
                let ended = styled(view.tree(), crate::look::HOME_ENDED);
                let links: Box<[_]> = subtree(view.tree(), ended.id)
                    .iter()
                    .filter(|n| n.role == Role::Link)
                    .map(|n| n.name.as_deref().unwrap())
                    .collect();
                assert_eq!(
                    links.as_ref(),
                    &[
                        "× One failed goal · failed 15:03".as_bytes(),
                        "– One closed goal · closed 15:03".as_bytes(),
                        "✓ Independent change · landed 15:03".as_bytes()
                    ]
                );
                stand_link(&mut view, "✓ Independent change · landed 15:03".as_bytes(), Address::Task { task: 103 });
            } else {
                assert!(
                    f::find(view.tree(), Role::Region, STAND).is_none(),
                    "ended work alone doesn't draw without status"
                );
            }
        }
    }
}

// temper/docs/design/client/pages/README.md: whole answers alone redraw a page.
fn home_delivery(root: &mut d::Domain, limits: &d::Limits, watch: Token, value: c::Delivery) -> Queue<d::Request> {
    f::milestones::event(
        root,
        limits,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched { watch, event: c::WatchEvent::Delivered(value) },
            },
        },
    )
}

fn no_inbox_reads(out: &Queue<d::Request>) {
    for request in out {
        if let d::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Read { what: jig_client::Readable::Jig(c::Read::Inbox { .. }), .. },
                },
        } = request
        {
            panic!("Home and Work read no needs page");
        }
    }
}

fn home_drawings(root: &d::Domain) -> [Box<[u8]>; 2] {
    [printed(&status_view(root, false)), printed(&status_view(root, true))]
}

#[expect(clippy::disallowed_methods, reason = "compare valid printed text byte for byte with readable failure diffs")]
fn same_home_drawings(root: &d::Domain, expected: &[Box<[u8]>; 2], turn: &str) {
    for ((actual, expected), shell) in home_drawings(root).iter().zip(expected).zip(["terminal", "browser"]) {
        assert_eq!(core::str::from_utf8(actual).unwrap(), core::str::from_utf8(expected).unwrap(), "{shell}: {turn}");
    }
}

fn busy_home_parts(lines: &[c::TaskLine]) -> Box<[c::TaskLine]> {
    let mut lines = Box::<[c::TaskLine]>::from(lines);
    for line in &mut lines {
        line.parts = List::from_boxed(Box::new([c::RowPart::Failed(c::PartFailure::Busy)]));
    }
    lines
}

struct MilestoneHome {
    root: d::Domain,
    limits: d::Limits,
    listed: Token,
    goals_watch: Token,
    inbox_watch: Token,
    inbox: c::Delivery,
}

fn milestone_home(
    milestone: &c::TaskLine,
    goals: &[c::TaskLine],
    needs: &NeedsFixture<'_>,
    status: &StatusFixture,
    ended: Option<&c::TaskLine>,
) -> MilestoneHome {
    let mut limits = home_limits();
    limits.client.domain.handles = 96;
    limits.client.domain.watches = 96;
    limits.client.domain.reads = 64;
    let (mut root, me_watch, _, settings, inbox_watch, _) =
        f::home_root(&limits, forge_rows(true), Some(&[f::PROJECT]), true);
    let mut me = root.pages().me(root.client()).unwrap().clone();
    let member = me.projects.get_mut(0).unwrap();
    let chat_source = f::chat::messaging_root();
    let mut templates = List::uncapped();
    for template in &chat_source.pages().me(chat_source.client()).unwrap().projects.get(0).unwrap().templates {
        templates.push(template.clone()).unwrap();
    }
    templates.push(f::goals::template(jig_client::shapes::GOAL, b"goal", true)).unwrap();
    member.templates = templates;
    f::deliver_me(&mut root, me_watch, me);
    let out = f::milestones::offer(&mut root, me_watch, &limits);
    let fact = f::milestones::watch(&out, Some(f::milestones::LABEL), None, 1);

    f::milestones::live(&mut root, &limits, fact, core::slice::from_ref(milestone), false);
    let mut out = f::milestones::event(
        &mut root,
        &limits,
        d::Event::Went { place: d::Place::Address(Address::Home { project: f::PROJECT }) },
    );
    let listed = f::milestones::watch(&out, Some(f::milestones::LABEL), None, limits.client.domain.rows);
    let goals_watch = f::milestones::watch(&out, Some(f::goals::LABEL), None, limits.client.domain.rows);
    let mut rest = Queue::uncapped();
    let mut ended_read = None;
    while let Some(request) = out.pop() {
        if let d::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Open { watch, .. } },
        } = &request
            && (*watch == goals_watch || *watch == listed)
        {
            continue; // These two lists are delivered explicitly, not by settle_home's default goals.
        }
        if ended.is_some()
            && let d::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, .. }) },
                    },
            } = &request
            && query.label == Some(f::milestones::LABEL)
        {
            ended_read = Some(*read);
            continue;
        }
        rest.push(request);
    }
    let mut delivered = home_delivery(
        &mut root,
        &limits,
        settings,
        c::Delivery::Settings(Box::new(c::SettingsDocument {
            newest: 0,
            settings: List::with_capacity(0),
            held: List::with_capacity(0),
            pending: List::with_capacity(0),
        })),
    );
    while let Some(request) = delivered.pop() {
        rest.push(request);
    }
    let inbox = c::Delivery::Inbox(Box::new(temper_fixtures::client_documents::inbox(
        List::with_capacity(0),
        0,
        c::Count { value: 0, limited: false },
        0,
        false,
    )));
    let mut delivered = home_delivery(&mut root, &limits, inbox_watch, inbox.clone());
    while let Some(request) = delivered.pop() {
        rest.push(request);
    }
    settle_home(&mut root, &mut rest, Some(needs), Some(&chat_fixture(0, 0, false, false)), Some(status));
    for (watch, rows) in [(goals_watch, goals), (listed, core::slice::from_ref(milestone))] {
        let mut out = f::milestones::live(&mut root, &limits, watch, rows, false);
        settle_home(&mut root, &mut out, Some(needs), None, Some(status));
    }

    if let Some(row) = ended {
        deliver_ended_milestone(&mut root, limits, ended_read.expect("Home reads the ended milestone group"), row);
    }
    MilestoneHome { root, limits, listed, goals_watch, inbox_watch, inbox }
}

fn deliver_ended_milestone(root: &mut d::Domain, limits: d::Limits, read: Token, row: &c::TaskLine) {
    d::step(
        root,
        &skein_lib::Env {
            now: skein_lib::Time::ZERO,
            wall: skein_lib::Wall::from_nanos(AFTERNOON + STATUS_MINUTE),
            limits,
        },
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(
                        c::TaskPage {
                            ended_mark: 0,
                            live: List::with_capacity(0),
                            live_after: None,
                            ended: c::EndedGroup::Rows {
                                rows: List::from_boxed(core::slice::from_ref(row).into()),
                                after: None,
                                cut: false,
                            },
                        },
                    )))),
                },
            },
        },
        &mut Queue::uncapped(),
    );
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary test assembles rows and inspects semantic cards and grouped rows"
)]
#[expect(clippy::too_many_lines, reason = "one Home drawing is compared after each interleaved delivery and answer")]
fn home_draws_the_same_when_unchanged_reads_answer_in_turns() {
    let mut goals = Vec::new();
    let mut embedded = Vec::new();
    for (task, title, headline) in [
        (3, "Codec shape K3", "K3 lands the codec's shape"),
        (4, "Codec shape K4", "K4 checks the codec's bytes"),
        (5, "Codec shape K5", "K5 bridges the codec's versions"),
        (6, "Codec shape K6", "K6 documents the codec's shape"),
        (7, "A plain goal", "The plain goal keeps its report"),
        (8, "Another plain goal", "The other goal keeps its report"),
    ] {
        let mut goal = f::goals::line();
        goal.chip.task = task;
        goal.chip.title = f::goal::text(title.as_bytes());
        // K3 has started; waiting milestone goals expose a dependency fallback if their parts are lost.
        if (4..=6).contains(&task) {
            goal.chip.phase = c::Phase::Waiting;
            goal.chip.details.phase =
                c::ChipPhase::Waiting { dependencies: List::from_boxed(Box::new([5])), more: false, holds: false };
        }
        let milestone = (task <= 6).then_some(f::milestones::TASK);
        goal.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::goal_part(
            Some((headline.as_bytes(), f::NOW)),
            milestone,
        )]));
        if milestone.is_some() {
            embedded.push((goal.clone(), Some(headline.as_bytes())));
        }
        goals.push(goal);
    }
    let mut milestone = f::goals::line();
    milestone.chip.task = f::milestones::TASK;
    milestone.chip.title = f::goal::text(b"Codec shape");
    milestone.parts = List::from_boxed(Box::new([f::milestones::part(
        None,
        w::MilestoneTotals {
            task: f::milestones::TASK,
            done: 2,
            failed: 0,
            closed: 0,
            live: 4,
            ended: None,
            last_landing: None,
            spent: 0,
            reds: 0,
        },
        &embedded,
        0,
    )]));
    let objects: Box<[_]> = (1..=4).map(|message| c::ObjectKey::Question { task: f::INBOX_TASK, message }).collect();
    let needs = NeedsFixture { objects: &objects, delivered: true, decided: true };
    let mut parts = status_parts();
    parts.main = parts.seen_main.saturating_add(15);
    parts.landed = parts.main;
    let status = StatusFixture {
        document: Some(parts),
        changes: None,
        answered: true,
        goals: true,
        shown: true,
        goal_rows: None,
        away: None,
    };
    let MilestoneHome { mut root, limits, listed, goals_watch, inbox_watch, inbox } =
        milestone_home(&milestone, &goals, &needs, &status, None);

    let first = home_drawings(&root);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        let text = printed(&view);
        contains(&text, "15 pieces of work landed since you last looked. Four things need you.");
        contains(&text, "Needs you · 4");
        contains(&text, "Codec shape");
        contains(&text, "2 / 6");
        contains(&text, "running");
        for headline in
            ["K3 lands the codec's shape", "The plain goal keeps its report", "The other goal keeps its report"]
        {
            absent(&text, headline);
        }
        absent(&text, "waits on Codec shape K5");
        main_find(view.tree(), Role::Heading { level: 2 }, "Where things stand · 3 in flight".as_bytes());
        let rows = styled(view.tree(), crate::look::HOME_STAND);
        assert_eq!(
            subtree(view.tree(), rows.id).iter().filter(|node| node.role == Role::Link).count(),
            3,
            "one milestone and two plain goals, no standalone K3–K6 rows"
        );
        for (style, count) in [(crate::look::NEED_CARD, 1), (crate::look::HOME_LINE, 3)] {
            assert_eq!(
                main_nodes(view.tree()).iter().filter(|node| node.styles.as_slice().contains(&style)).count(),
                count
            );
        }
    }
    assert_eq!(root.pages().inbox().unwrap().rows.len(), 4);
    assert_eq!(root.pages().inbox().unwrap().needs().filter(|card| card.page.is_some()).count(), 4);

    let out = home_delivery(&mut root, &limits, inbox_watch, inbox.clone());
    no_inbox_reads(&out);
    same_home_drawings(&root, &first, "rail delivery asks nothing of the project needs");
    for (watch, rows, turn) in [
        (goals_watch, goals.as_slice(), "goals' busy parts"),
        (listed, core::slice::from_ref(&milestone), "milestone's busy part"),
    ] {
        for (rows, stage) in [(busy_home_parts(rows), "busy"), (rows.into(), "whole")] {
            let mut out = f::milestones::live(&mut root, &limits, watch, &rows, false);
            same_home_drawings(&root, &first, turn);
            settle_home(&mut root, &mut out, Some(&needs), None, Some(&status));
            same_home_drawings(&root, &first, stage);
        }
    }

    // Both part refreshes overlap with the rail delivery.
    let out = home_delivery(&mut root, &limits, inbox_watch, inbox.clone());
    no_inbox_reads(&out);
    same_home_drawings(&root, &first, "together: rail delivered");
    for (watch, rows) in [(goals_watch, goals.as_slice()), (listed, core::slice::from_ref(&milestone))] {
        let mut out = f::milestones::live(&mut root, &limits, watch, &busy_home_parts(rows), false);
        settle_home(&mut root, &mut out, Some(&needs), None, Some(&status));
        same_home_drawings(&root, &first, "together: busy parts");
    }
    for (watch, rows) in [(listed, core::slice::from_ref(&milestone)), (goals_watch, goals.as_slice())] {
        let mut out = f::milestones::live(&mut root, &limits, watch, rows, false);
        settle_home(&mut root, &mut out, Some(&needs), None, Some(&status));
        same_home_drawings(&root, &first, "together: parts restored in reverse order");
    }
    let out = home_delivery(&mut root, &limits, inbox_watch, inbox);
    no_inbox_reads(&out);
    same_home_drawings(&root, &first, "together: rail delivered last");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "inspect numbered terminal link runs at a fixed clock")]
fn where_things_stand_terminal_numbers_each_milestone_once() {
    const M: u64 = f::milestones::TASK;
    const TITLE: &[u8] = b"jig's public API for its applications";
    let done = c::ChipEnding::Done(c::ResultValue::Report(f::task::document_words(b"Done.")));
    let mut live = goal_line(M, TITLE);
    let mut embedded = List::with_capacity(8);
    for task in 100..108 {
        let mut row = goal_line(task, b"API goal");
        row.requester = c::Requester::Task(M);
        if task < 104 {
            row = ended_line(row, AFTERNOON, done.clone());
        } else if task > 104 {
            row.chip.phase = c::Phase::Waiting;
            row.chip.details.phase =
                c::ChipPhase::Waiting { dependencies: List::with_capacity(0), more: false, holds: false };
        }
        embedded.push((row, Some(b"Agent-only headline".as_slice()))).unwrap();
    }
    let mut totals = w::MilestoneTotals {
        task: M,
        done: 4,
        failed: 0,
        closed: 0,
        live: 19,
        ended: None,
        last_landing: None,
        spent: 0,
        reds: 0,
    };
    live.parts = List::from_boxed(Box::new([temper_fixtures::milestones::part_with_attention(
        None,
        totals.clone(),
        embedded.as_slice(),
        15,
        Some(repair()),
    )]));
    let mut ended = ended_line(goal_line(M + 1, b"Look requests of 2026-11-29"), AFTERNOON, done);
    totals.task = M + 1;
    totals.live = 0;
    totals.ended = Some(AFTERNOON);
    ended.parts = List::from_boxed(Box::new([f::milestones::part(None, totals, &[], 0)]));
    let needs = NeedsFixture { objects: &[], delivered: true, decided: true };
    let expected = "! jig's public API for its applications +1 · ■■■■▒□□□ · 4 / 23 · running";
    let mut decisions = away_fixture(1);
    decisions.spell = None;
    decisions.rows.get_mut(0).unwrap().at = AFTERNOON - STATUS_MINUTE;
    let mut status = StatusFixture {
        document: Some(status_parts()),
        changes: None,
        answered: false,
        goals: true,
        shown: true,
        goal_rows: None,
        away: Some(decisions),
    };
    for (landed, suffix) in [(1, "+1"), (10, "9+")] {
        let mut landings = List::with_capacity(landed);
        for task in 1..=u64::from(landed) {
            let mut landing = landed_change(task + M, b"Landed task", AFTERNOON);
            landing.goal = Some(w::ChangeFrom { task, title: b"API goal".as_slice().into() });
            landing.milestone = Some(w::ChangeFrom { task: M, title: TITLE.into() });
            landings.push(landing).unwrap();
        }
        status.changes = Some(w::ChangesPanel { landed_default: landings, ..f::home::empty_changes() });
        let page = milestone_home(&live, &[], &needs, &status, Some(&ended));
        let mut view = stand_view(&page.root, false);
        let name = expected.replace("+1", suffix);
        let text = printed(&view);
        assert!(
            skein_lib::bytes::find(&text, b"Decided for you").unwrap() < skein_lib::bytes::find(&text, STAND).unwrap()
        );
        let mut lines = core::str::from_utf8(&text).unwrap().lines();
        let row = lines.find(|line| line.ends_with(&name)).expect("one milestone link with its strip");
        let number = row.trim_start().strip_prefix('[').expect("one link number, without a list mark");
        let (digits, _) = number.split_once(']').expect("link number closes");
        assert!(digits.parse::<u32>().unwrap() > 0);
        assert_eq!(lines.next().map(str::trim), Some("Repairing: CI failed at its updated head."));
        assert!(lines.any(|line| line.ends_with("✓ Look requests of 2026-11-29 · complete 15:03")));
        absent(&text, "Agent-only headline");
        stand_link(&mut view, name.as_bytes(), Address::Task { task: M });
        let mut browser = stand_view(&page.root, true);
        let name = name.replace(" · ■■■■▒□□□", "");
        stand_link(&mut browser, name.as_bytes(), Address::Task { task: M });
        let badge = styled(browser.tree(), crate::look::HOME_STAND_LANDED);
        assert_eq!(f::nodes_text(subtree(browser.tree(), badge.id)).as_ref(), suffix.as_bytes());
        assert!(f::find(browser.tree(), Role::Figure, b"4 done of 23").is_some());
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
        away: None,
    };
    home_documents_with_status(
        forge_rows(true),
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
                assert!(f::find(view.tree(), Role::Region, STAND).is_none());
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
                expected.extend([(Role::Link, Some(needs)), (Role::Link, Some(b"Work".as_slice()))]);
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
            assert_eq!(
                view.tree().nodes().iter().any(|node| node.styles.as_slice().contains(&crate::look::RAIL_NEW)),
                !cut
            );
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
                vec![b"Home".as_slice(), needs, b"Work", b"Ask temper"]
            },
            "{address:?}"
        );
        if cut {
            assert_eq!(f::nodes_text(subtree(view.tree(), links[1].id)).as_ref(), b"Ask");
        }
    }
}

const BRIEF_SENTENCE: &str = "41 changes landed overnight.";
const BRIEF_LEDE: &str =
    "first-run-projects is six of nine tasks in. Its store task hit the wasm size limit twice and was split in two.";

fn brief_words() -> Box<[u8]> {
    skein_lib::bytes::concat(&[BRIEF_SENTENCE.as_bytes(), b" ", BRIEF_LEDE.as_bytes()])
}

fn brief_parts(landed: u64, lede: &str, at: u64) -> w::ProjectStatus {
    let mut parts = status_parts();
    parts.brief = Some(w::StatusBrief {
        sentence: BRIEF_SENTENCE.as_bytes().into(),
        lede: lede.as_bytes().into(),
        at,
        landed,
        main: landed,
    });
    parts
}

fn no_brief_prose(view: &crate::View) {
    for style in [crate::look::HOME_LEDE, crate::look::HOME_BYLINE] {
        for node in main_nodes(view.tree()) {
            assert!(!node.styles.as_slice().contains(&style));
        }
    }
    let text = f::main_text(view.tree());
    absent(&text, BRIEF_SENTENCE);
    absent(&text, BRIEF_LEDE);
    absent(&text, "Written by the status agent");
}

#[test]
fn a_brief_above_seen_says_its_words_before_the_look_answers() {
    let mut parts = brief_parts(6, "L.", STATUS_NOW + (17 * 60 + 31) * STATUS_MINUTE);
    parts.main = 6;
    parts.brief.as_mut().unwrap().sentence = b"S.".as_slice().into();
    parts.unpaid = true;
    let now = parts.brief.as_ref().unwrap().at;
    let mut drawings = None;
    for look in [false, true] {
        let fixture = StatusFixture {
            document: Some(parts.clone()),
            changes: None,
            answered: look,
            goals: false,
            shown: false,
            goal_rows: None,
            away: None,
        };
        let (root, _) = home_documents_with_status(
            forge_rows(true),
            true,
            true,
            Some(NeedsFixture { objects: &QUESTIONS[..5], delivered: true, decided: true }),
            None,
            Some(&[]),
            true,
            Some(&fixture),
        );
        let expected = b"Five pieces of work landed since you last looked. Five things need you.";
        let mut drawn = List::with_capacity(2);
        for words in [f::words(), f::browser_words()] {
            let mut view = f::view_of(words);
            crate::build(&mut view, &root, skein_lib::Wall::from_nanos(now), &mut Queue::uncapped());
            main_find(view.tree(), Role::Heading { level: 1 }, expected);
            let lede = styled(view.tree(), crate::look::HOME_LEDE);
            let byline = styled(view.tree(), crate::look::HOME_BYLINE);
            assert_eq!(lede.name.as_deref(), Some(b"S. L.".as_slice()));
            assert_eq!(byline.name.as_deref(), Some(b"Written by the status agent at 17:31".as_slice()));
            let text = f::main_text(view.tree());
            absent(&text, "No brief: no account pays for your work here.");
            drawn.push(text).unwrap();
        }
        if look {
            assert_eq!(drawings.as_ref(), Some(&drawn));
        } else {
            drawings = Some(drawn);
        }
    }
}

#[test]
fn an_old_brief_with_new_landings_uses_the_computed_words() {
    for landed in [0, 1] {
        let root =
            status_home(brief_parts(landed, BRIEF_LEDE, STATUS_NOW - 10 * 60 * STATUS_MINUTE), true, false, false);
        for browser in [false, true] {
            let view = status_view(&root, browser);
            main_find(
                view.tree(),
                Role::Heading { level: 1 },
                b"Two pieces of work landed since you last looked. Nothing needs you.",
            );
            no_brief_prose(&view);
        }
    }
}

#[test]
fn unpaid_without_a_new_brief_links_accounts_before_the_look_answers() {
    for mut parts in [status_parts(), brief_parts(1, BRIEF_LEDE, STATUS_NOW - 10 * 60 * STATUS_MINUTE)] {
        parts.unpaid = true;
        let root = status_home(parts, false, false, false);
        for browser in [false, true] {
            let mut view = status_view(&root, browser);
            main_find(
                view.tree(),
                Role::Heading { level: 1 },
                b"Two pieces of work landed since you last looked. Nothing needs you.",
            );
            let lede = styled(view.tree(), crate::look::HOME_LEDE);
            assert_eq!(lede.name.as_deref(), Some(b"No brief: no account pays for your work here.".as_slice()));
            let lede_text = f::nodes_text(subtree(view.tree(), lede.id));
            assert_eq!(lede_text.as_ref(), b"No brief: no account pays for your work here. Accounts");
            for node in main_nodes(view.tree()) {
                assert!(!node.styles.as_slice().contains(&crate::look::HOME_BYLINE));
            }
            let text = f::main_text(view.tree());
            absent(&text, BRIEF_SENTENCE);
            absent(&text, BRIEF_LEDE);
            let link = main_find(view.tree(), Role::Link, b"Accounts");
            assert_eq!(crate::href(&mut view, link).as_deref(), Some(b"/accounts".as_slice()));
            assert_eq!(
                crate::act(&mut view, link, Act::Press),
                Some(d::Action::Pages(d::pages::Act::Go { address: Address::Accounts }))
            );
        }
    }
}

#[test]
fn no_brief_no_lede_no_byline() {
    let root = status_home(status_parts(), true, false, false);
    for browser in [false, true] {
        no_brief_prose(&status_view(&root, browser));
    }
}

#[test]
fn an_empty_lede_keeps_the_byline() {
    let root = status_home(brief_parts(2, "", STATUS_NOW), true, false, false);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        assert_eq!(styled(view.tree(), crate::look::HOME_LEDE).name.as_deref(), Some(BRIEF_SENTENCE.as_bytes()));
        assert_eq!(
            styled(view.tree(), crate::look::HOME_BYLINE).name.as_deref(),
            Some(b"Written by the status agent at 00:00".as_slice())
        );
    }
}

#[test]
fn the_byline_says_its_clock() {
    for (now, at, expected) in [
        (
            STATUS_NOW + 8 * 60 * STATUS_MINUTE,
            STATUS_NOW + (7 * 60 + 42) * STATUS_MINUTE,
            "Written by the status agent at 07:42",
        ),
        (
            STATUS_NOW + 8 * 60 * STATUS_MINUTE,
            STATUS_NOW - (24 * 60 - 7 * 60 - 42) * STATUS_MINUTE,
            "Written by the status agent at Sun 07:42",
        ),
    ] {
        let root = status_home(brief_parts(2, BRIEF_LEDE, at), true, false, false);
        for words in [f::words(), f::browser_words()] {
            let mut view = f::view_of(words);
            crate::build(&mut view, &root, skein_lib::Wall::from_nanos(now), &mut Queue::uncapped());
            assert_eq!(styled(view.tree(), crate::look::HOME_BYLINE).name.as_deref(), Some(expected.as_bytes()));
        }
    }
}

const COPY_ADDRESSES: [&[u8]; 2] = [b"https://github.com/acme/widget", b"https://github.com/acme/other"];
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

#[test]
fn the_kicker_reads_since_to_now() {
    let root = default_away(away_fixture(4));
    for browser in [false, true] {
        assert_eq!(kicker(&root, browser).as_ref(), "While you were away · Sun 23:10 to now".as_bytes());
    }
}
#[test]
fn the_kicker_reads_since_to_its_end_once_off() {
    for until in [false, true] {
        let mut away = away_fixture(1);
        let mut spell = away.spell.take().unwrap();
        let end = STATUS_NOW - 10 * STATUS_MINUTE;
        if until {
            spell.until = Some(end);
        } else {
            spell.off = Some(end);
        }
        away.spell = Some(spell);
        let root = default_away(away);
        for browser in [false, true] {
            assert_eq!(kicker(&root, browser).as_ref(), "While you were away · Sun 23:10 to Sun 23:50".as_bytes());
        }
    }
}
#[test]
fn the_everyday_kicker_with_rows_and_no_spell() {
    let mut away = away_fixture(1);
    away.spell = None;
    let root = default_away(away);
    for browser in [false, true] {
        assert_eq!(kicker(&root, browser).as_ref(), "Monday, 00:00 · you last looked 9 hours ago".as_bytes());
    }
}
#[test]
fn the_headline_says_landed_then_decided() {
    for (count, landed, headline) in [
        (4, 58, "57 pieces of work landed. Four things were decided for you."),
        (10, 2, "One piece of work landed. 10 things were decided for you."),
    ] {
        let mut parts = status_parts();
        parts.main = landed;
        parts.landed = landed.saturating_add(12);
        let root = away_home(away_fixture(count), false, &[], parts);
        for browser in [false, true] {
            main_find(status_view(&root, browser).tree(), Role::Heading { level: 1 }, headline.as_bytes());
        }
    }
}
#[test]
fn none_for_no_changes() {
    for delivered in [false, true] {
        let mut away = away_fixture(4);
        if !delivered {
            away.spell = None;
        }
        let mut parts = status_parts();
        parts.landed = 5;
        parts.main = 1;
        let root = away_home(away, false, &[], parts);
        main_find(
            status_view(&root, true).tree(),
            Role::Heading { level: 1 },
            if delivered {
                b"Four things were decided for you."
            } else {
                b"The last piece of work landed 6 minutes ago. Nothing needs you."
            },
        );
    }
}
#[test]
fn one_thing_was_decided() {
    let root = default_away(away_fixture(1));
    for browser in [false, true] {
        main_find(
            status_view(&root, browser).tree(),
            Role::Heading { level: 1 },
            b"2 pieces of work landed. One thing was decided for you.",
        );
    }
}
#[test]
fn lede_and_byline_stand() {
    let root = away_home(away_fixture(1), false, &[], brief_parts(2, BRIEF_LEDE, STATUS_NOW));
    for browser in [false, true] {
        let view = status_view(&root, browser);
        assert_eq!(styled(view.tree(), crate::look::HOME_LEDE).name.as_deref(), Some(brief_words().as_ref()));
        assert_eq!(
            styled(view.tree(), crate::look::HOME_BYLINE).name.as_deref(),
            Some(b"Written by the status agent at 00:00".as_slice())
        );
    }
}
#[test]
fn spell_intro_without_decisions_uses_the_needs_sentence() {
    for (landed, objects, off, headline, kicker_words) in [
        (
            58,
            &QUESTIONS[..1],
            false,
            "57 pieces of work landed. One thing needs you.",
            "While you were away · Sun 23:10 to now",
        ),
        (
            58,
            &QUESTIONS[..0],
            true,
            "57 pieces of work landed. Nothing needs you.",
            "While you were away · Sun 23:10 to Sun 23:50",
        ),
        (1, &QUESTIONS[..1], false, "One thing needs you.", "While you were away · Sun 23:10 to now"),
        (1, &QUESTIONS[..0], true, "Nothing needs you.", "While you were away · Sun 23:10 to Sun 23:50"),
    ] {
        let mut away = away_fixture(0);
        if off {
            let mut spell = away.spell.take().unwrap();
            spell.off = Some(STATUS_NOW - 10 * STATUS_MINUTE);
            away.spell = Some(spell);
        }
        let mut parts = status_parts();
        parts.main = landed;
        parts.landed = landed.saturating_add(12);
        let root = away_home(away, false, objects, parts);
        for browser in [false, true] {
            let view = status_view(&root, browser);
            assert_eq!(kicker(&root, browser).as_ref(), kicker_words.as_bytes());
            main_find(view.tree(), Role::Heading { level: 1 }, headline.as_bytes());
            for node in main_nodes(view.tree()) {
                assert!(!node.styles.as_slice().contains(&crate::look::HOME_DECIDED));
            }
        }
    }
}
#[test]
fn needs_head_is_still_during_the_spell_with_or_without_decisions() {
    for rows in [0, 1] {
        for (spell, heading) in [(true, "Still needs you · 2"), (false, "Needs you · 2")] {
            let mut away = away_fixture(rows);
            if !spell {
                away.spell = None;
            }
            let root = away_home_with_needs(
                away,
                false,
                NeedsFixture { objects: &QUESTIONS[..2], delivered: true, decided: true },
                status_parts(),
            );
            for browser in [false, true] {
                main_find(status_view(&root, browser).tree(), Role::Heading { level: 2 }, heading.as_bytes());
            }
        }
    }
}
#[test]
fn no_decided_region_with_no_row_or_to_begin() {
    for beginning in [false, true] {
        let root = away_home(away_fixture(u32::from(beginning)), beginning, &[], status_parts());
        let view = status_view(&root, true);
        absent(&f::main_text(view.tree()), "decided for you");
        for node in main_nodes(view.tree()) {
            assert!(!node.styles.as_slice().contains(&crate::look::HOME_DECIDED));
        }
    }
}
#[test]
fn the_section_comes_first_after_the_intro() {
    for objects in [&QUESTIONS[..0], &QUESTIONS[..1]] {
        let root = away_home(away_fixture(1), false, objects, status_parts());
        for browser in [false, true] {
            let view = status_view(&root, browser);
            let sections = children(main_nodes(view.tree()));
            assert!(sections[0].styles.as_slice().contains(&crate::look::HOME_INTRO));
            let decided = if objects.is_empty() { 1 } else { 2 };
            if !objects.is_empty() {
                assert_eq!(sections[1].name.as_deref(), Some(b"Needs you".as_slice()));
                let text = printed(&view);
                assert!(
                    skein_lib::bytes::find(&text, b"Still needs you").unwrap()
                        < skein_lib::bytes::find(&text, b"Decided for you").unwrap()
                );
            }
            assert_eq!(sections[decided].role, Role::Region);
            assert_eq!(sections[decided].name.as_deref(), Some("Decided for you · 1".as_bytes()));
        }
    }
}
#[expect(clippy::too_many_lines, reason = "the fixture joins Home entry, inbox and findings watch deliveries")]
fn finding_home(address: Address, counts: [u32; 3], cut: bool, question: bool, away: bool) -> d::Domain {
    use jig_client::{Down, Up, Watchable};
    use temper_client_protocol_wire as wire;
    let objects = if question { &QUESTIONS[..1] } else { &QUESTIONS[..0] };
    let mut spell = away_fixture(0);
    if !away {
        spell.spell = None;
    }
    let (mut root, standing) = if let Address::Home { .. } = address {
        let mut root = away_home(spell, false, objects, status_parts());
        let mut leaving =
            drive(&mut root, d::Event::Went { place: d::Place::Address(Address::Settings { project: f::PROJECT }) });
        settle_home(&mut root, &mut leaving, None, None, None);
        (root, None)
    } else {
        let (root, _, _, standing) = f::root_at_with_needs(Address::Settings { project: f::PROJECT }, &home_limits());
        (root, Some(standing))
    };
    let mut opening = drive(&mut root, d::Event::Went { place: d::Place::Address(address.clone()) });
    if let Some(watch) = standing {
        let mut entries = List::with_capacity(u32::from(question));
        for object in objects {
            entries.push(super::documents::entry(*object, f::PROJECT, 1, f::NOW, None)).unwrap();
        }
        let mut reads = drive(
            &mut root,
            d::Event::Client {
                event: jig_client::Event::Up {
                    up: Up::Watched {
                        watch,
                        event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(super::documents::inbox(
                            entries,
                            u32::from(question),
                            c::Count { value: 0, limited: false },
                            0,
                            false,
                        )))),
                    },
                },
            },
        );
        while let Some(request) = reads.pop() {
            opening.push(request);
        }
    }
    let mut delivered = false;
    for request in &opening {
        if let d::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Open { watch, subject: Watchable::Family { record, .. }, .. },
                },
        } = request
            && let Some(watching) = wire::decode_watching(&record.bytes, &w::CEILINGS)
            && let w::Watch::Findings(subject) = &watching.watch
        {
            let holder = w::Holder::Party(w::HolderParty { number: 1 });
            let mut capacity = 0_u32;
            for count in counts {
                capacity = capacity.checked_add(count).unwrap();
            }
            let mut rows = List::with_capacity(capacity);
            if subject.project == f::PROJECT {
                delivered = true;
                for (severity, count) in
                    [w::Severity::High, w::Severity::Medium, w::Severity::Low].into_iter().zip(counts)
                {
                    for _ in 0..count {
                        rows.push(w::FindingRow {
                            number: rows.len().checked_add(1).unwrap(),
                            at: 0,
                            kind: w::FindingKind::Review,
                            severity: severity.clone(),
                            area: None,
                            state: w::FindingState::New,
                            title: b"A finding".as_slice().into(),
                            holder: holder.clone(),
                            why: None,
                            hander: None,
                            goal: None,
                            reason: None,
                            cleared: None,
                            no_longer_run: None,
                            delivery: None,
                        })
                        .unwrap();
                    }
                }
            }
            let document = w::Findings {
                project: subject.project,
                rows,
                areas: List::with_capacity(0),
                triager: None,
                holder,
                cut,
                areas_from: None,
            };
            drive(
                &mut root,
                d::Event::Client {
                    event: jig_client::Event::Up {
                        up: Up::FamilyDelivered {
                            watch: *watch,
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
    }
    assert!(delivered, "findings watch for {address:?}: {opening:?}");
    settle_home(&mut root, &mut opening, Some(&NeedsFixture { objects, delivered: true, decided: true }), None, None);
    root
}

#[test]
fn finding_sentences_follow_the_open_cards_on_home_all_home_and_needs() {
    for (counts, cut, question, sentence) in [
        ([0, 0, 0], false, false, "Nothing needs you."),
        ([1, 0, 0], false, false, "One finding needs you."),
        ([1, 1, 0], false, false, "Two findings need you."),
        ([2, 4, 5], false, false, "11 findings need you."),
        ([1, 0, 0], false, true, "Two things need you."),
        ([2, 4, 5], true, false, "11+ things need you."),
    ] {
        for address in [
            Address::Home { project: f::PROJECT },
            Address::AllHome,
            Address::Inbox { filter: d::address::Filter::ALL },
        ] {
            let root = finding_home(address.clone(), counts, cut, question, false);
            for browser in [false, true] {
                if !browser && address == (Address::Inbox { filter: d::address::Filter::ALL }) {
                    continue; // The terminal's inbox keeps its own heading, not Needs you's intro.
                }
                let view = status_view(&root, browser);
                // Needs you's empty state has its own heading.
                if counts == [0, 0, 0] && address == (Address::Inbox { filter: d::address::Filter::ALL }) {
                    continue;
                }
                main_find(view.tree(), Role::Heading { level: 1 }, sentence.as_bytes());
            }
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "semantic tests locate head children by their roles and styles")]
fn needs_heads_count_findings_by_severity_in_both_shells_and_away() {
    assert_eq!(crate::look::NAMES.style(crate::look::HOME_SEVS), Some(b"temper-home-sevs".as_slice()));
    for (counts, labels, line) in [
        ([2, 4, 5], &["2 high", "4 medium", "5 low"][..], "2 high · 4 medium · 5 low"),
        ([0, 1, 0], &["1 medium"][..], "1 medium"),
        ([0, 0, 0], &[][..], ""),
    ] {
        for (address, away) in [
            (Address::Home { project: f::PROJECT }, false),
            (Address::AllHome, false),
            (Address::Home { project: f::PROJECT }, true),
        ] {
            let root = finding_home(address.clone(), counts, false, true, away);
            for browser in [false, true] {
                let view = status_view(&root, browser);
                assert!(
                    main_nodes(view.tree())
                        .iter()
                        .any(|node| node.styles.as_slice().contains(&crate::look::HOME_NEEDS)),
                    "needs region: {address:?} {counts:?} {away} {:?}",
                    d::pages::parts::needs_facts(&root, skein_lib::Wall::from_nanos(STATUS_NOW))
                );
                let region = styled(view.tree(), crate::look::HOME_NEEDS);
                let nodes = subtree(view.tree(), region.id);
                let sevs = nodes.iter().position(|node| node.styles.as_slice().contains(&crate::look::HOME_SEVS));
                assert_eq!(sevs.is_some(), !labels.is_empty());
                let Some(at) = sevs else { continue };
                let head = nodes.iter().position(|node| node.role == Role::Heading { level: 2 }).unwrap();
                let all = nodes.iter().position(|node| node.name.as_deref() == Some(b"All needs")).unwrap();
                assert!(head < at && at < all);
                assert_eq!(nodes[head].name.as_deref().unwrap().starts_with(b"Still needs you"), away);
                let sevs = subtree(view.tree(), nodes[at].id);
                if browser {
                    let counts = children(sevs);
                    assert_eq!(counts.len(), labels.len());
                    for (node, label) in counts.iter().zip(labels) {
                        let pair = children(subtree(view.tree(), node.id));
                        assert!(pair[0].styles.as_slice().contains(&crate::look::SEVERITY));
                        assert_eq!(
                            pair[0].name.as_deref().unwrap(),
                            skein_lib::bytes::concat(&[label.split_once(' ').unwrap().1.as_bytes(), b" severity"])
                                .as_ref()
                        );
                        assert_eq!(f::nodes_text(subtree(view.tree(), pair[1].id)).as_ref(), label.as_bytes());
                    }
                } else {
                    let text = f::nodes_text(sevs);
                    assert_eq!(text.as_ref(), line.as_bytes());
                    contains(&printed(&view), line);
                }
            }
        }
    }
}

#[test]
fn its_count_is_every_row_showing_and_the_newest_three_are_short() {
    let mut fixture = away_fixture(5);
    for (row, took) in
        fixture.rows.iter_mut().zip(["First", "Second", "Third. This stays in the full row.", "Fourth", "Fifth"])
    {
        row.took = took.as_bytes().into();
    }
    let root = default_away(fixture);
    for browser in [false, true] {
        let mut view = status_view(&root, browser);
        main_find(view.tree(), Role::Heading { level: 2 }, "Decided for you · 5".as_bytes());
        assert_action(&mut view, Role::Link, b"All decided", inbox_act());
        let list = styled(view.tree(), crate::look::HOME_DECIDED);
        let rows = children(subtree(view.tree(), list.id));
        assert_eq!(rows.len(), 3);
        for (row, took) in rows.iter().zip(["Third", "Fourth", "Fifth"]) {
            let nodes = subtree(view.tree(), row.id);
            let first = &nodes[1];
            if browser {
                assert_eq!(first.role, Role::Disclosure);
                let folded = &nodes[2];
                assert!(folded.states.as_slice().contains(&skein_ui::State::ShownFolded));
                let text = f::nodes_text(subtree(view.tree(), folded.id));
                contains(&text, "Sun 23:05");
                contains(&text, took);
                absent(&text, "Fix in the store or serve?");
                absent(&text, "This stays in the full row.");
            } else {
                assert_eq!(row.role, Role::Paragraph);
                contains(&f::nodes_text(nodes), took);
            }
            assert_eq!(nodes.last().unwrap().name.as_deref(), Some(b"Overturn".as_slice()));
        }
    }
}
#[test]
fn decided_row_names_its_tasks_milestone() {
    let mut away = away_fixture(1);
    away.rows.get_mut(0).unwrap().facts.as_mut().unwrap().milestone =
        Some(w::ChangeFrom { task: 700, title: b"Store shape".as_slice().into() });
    let root = default_away(away);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        let row = styled(view.tree(), crate::look::HOME_DECIDED_LINE);
        contains(&f::nodes_text(subtree(view.tree(), row.id)), "In serve · Store shape");
    }
}

#[test]
fn home_decided_names_the_goal_between_what_it_took_and_its_work() {
    const GOAL_TITLE: &[u8] = b"Repair 1 test failing in after";
    for (has_title, expected) in
        [(true, "A repair goal: Repair 1 test failing in after · Triager"), (false, "A repair goal · Triager")]
    {
        let mut away = away_fixture(1);
        let row = away.rows.get_mut(0).unwrap();
        row.goal = Some(700);
        row.goal_title = if has_title { Some(GOAL_TITLE.into()) } else { None };
        row.took = b"A repair goal".as_slice().into();
        row.facts.as_mut().unwrap().title = b"Triager".as_slice().into();
        let root = default_away(away);
        for browser in [false, true] {
            let view = status_view(&root, browser);
            let tree = view.tree();
            let line = styled(tree, crate::look::HOME_DECIDED_LINE);
            let nodes = subtree(tree, line.id);
            contains(&f::nodes_text(nodes), expected);
            for (style, words) in
                [(crate::look::DECISION_TOOK, "A repair goal"), (crate::look::HOME_DECIDED_WORK, " · Triager")]
            {
                let node = styled(tree, style);
                assert_eq!(f::nodes_text(subtree(tree, node.id)).as_ref(), words.as_bytes());
            }
            let mut shown = false;
            for node in nodes {
                if node.styles.as_slice().contains(&crate::look::HOME_DECIDED_GOAL_TITLE) {
                    assert_eq!(f::nodes_text(subtree(tree, node.id)).as_ref(), b": Repair 1 test failing in after");
                    shown = true;
                }
            }
            assert_eq!(shown, has_title);
            if !browser {
                contains(&printed(&view), expected);
            }
        }
    }
}

#[test]
fn a_row_says_title_and_clock() {
    for (kind, class, reason, away_on, allowed) in [
        (w::ReachKind::Tests, w::ReachClass::Decide, w::ReachReason::Kind, false, Some("Allowed: test-only changes.")),
        (w::ReachKind::Wording, w::ReachClass::Ask, w::ReachReason::Kind, true, Some("Allowed: wording choices.")),
        (
            w::ReachKind::Implementation,
            w::ReachClass::Decide,
            w::ReachReason::Set(w::ReachSet { number: 1 }),
            false,
            Some("Allowed: changes to a path set."),
        ),
        (w::ReachKind::Tests, w::ReachClass::Decide, w::ReachReason::Set(w::ReachSet { number: 0 }), false, None),
        (w::ReachKind::Retry, w::ReachClass::Ask, w::ReachReason::Kind, false, None),
    ] {
        let mut away = away_fixture(1);
        let mut parts = away.rows.get(0).unwrap().clone();
        let mut reach = parts.reach;
        reach.kind = kind;
        reach.class = class;
        reach.reason = reason;
        reach.away = away_on;
        reach.under = 2;
        parts.reach = reach;
        *away.rows.get_mut(0).unwrap() = parts;
        let root = default_away(away);
        for browser in [false, true] {
            let view = status_view(&root, browser);
            let row = styled(view.tree(), crate::look::HOME_DECIDED_LINE);
            let text = f::nodes_text(subtree(view.tree(), row.id));
            contains(&text, "In serve · welcome-stall");
            contains(&text, "Fix in the store or serve?");
            contains(&text, "In serve");
            absent(&text, "The store changes a record.");
            for node in subtree(view.tree(), row.id) {
                for style in node.styles.as_slice() {
                    assert_ne!(crate::look::NAMES.style(*style), Some(b"temper-decision-why".as_slice()));
                }
            }
            main_find(view.tree(), Role::Button, b"Overturn");
            match allowed {
                Some(allowed) => contains(&text, allowed),
                None => absent(&text, "Allowed:"),
            }
            if let Some(allowed) = allowed {
                let took = skein_lib::bytes::find(&text, b"In serve").unwrap();
                let allowed_at = skein_lib::bytes::find(&text, allowed.as_bytes()).unwrap();
                assert!(took < allowed_at);
            }
            if !browser {
                let printed = printed(&view);
                contains(&printed, "Sun 23:05 In serve · welcome-stall Fix in the store or serve?");
                if let Some(allowed) = allowed {
                    contains(&printed, allowed);
                }
                absent(&printed, "The store changes a record.");
            }
        }
    }
}
#[test]
fn a_row_without_facts_shows_task_number_and_no_action() {
    let mut away = away_fixture(1);
    let row = away.rows.get_mut(0).unwrap();
    row.facts = None;
    row.overturned = true;
    let root = default_away(away);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        let row = styled(view.tree(), crate::look::HOME_DECIDED_LINE);
        let nodes = subtree(view.tree(), row.id);
        contains(&f::nodes_text(nodes), "In serve · Task 99");
        for node in nodes {
            assert!(!node.styles.as_slice().contains(&crate::look::DECISION_LATE));
        }
        assert!(f::find(view.tree(), Role::Button, b"Overturn").is_none());
    }
}
fn assert_decision_end(ended: Option<w::DecidedEnd>, overturned: bool, late: &str) {
    let mut away = away_fixture(1);
    let row = away.rows.get_mut(0).unwrap();
    row.facts.as_mut().unwrap().ended = ended;
    row.overturned = overturned;
    let root = default_away(away);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        let row = styled(view.tree(), crate::look::HOME_DECIDED_LINE);
        contains(&f::nodes_text(subtree(view.tree(), row.id)), late);
        if !browser {
            let print = printed(&view);
            contains(&print, late);
            absent(&print, "a new goal can undo it");
            absent(&print, "✓");
        }
        assert_eq!(
            styled(view.tree(), crate::look::HOME_DECIDED_LINE)
                .styles
                .as_slice()
                .contains(&crate::look::DECISION_OVERTURNED),
            overturned
        );
        assert_eq!(styled(view.tree(), crate::look::DECISION_TOOK).name.as_deref(), Some(b"In serve".as_slice()));
    }
}
#[test]
fn done_says_landed() {
    for (at, late) in [
        (STATUS_NOW, "Its work landed 00:00."),
        (STATUS_NOW - (24 * 60 + 4 * 60 + 59) * STATUS_MINUTE, "Its work landed Sat 19:01."),
    ] {
        assert_decision_end(Some(w::DecidedEnd { at, done: true }), false, late);
    }
}
#[test]
fn ended_says_ended() {
    for (at, late) in [
        (STATUS_NOW, "Its work ended 00:00."),
        (STATUS_NOW - (24 * 60 + 2 * 60 + 38) * STATUS_MINUTE, "Its work ended Sat 21:22."),
    ] {
        assert_decision_end(Some(w::DecidedEnd { at, done: false }), false, late);
    }
}
#[test]
fn overturned_says_it_asks_again_and_strikes_took() {
    assert_decision_end(None, true, "Overturned: it asks you again.");
}
#[test]
fn ended_and_overturned_says_landed_and_strikes_took() {
    assert_decision_end(Some(w::DecidedEnd { at: STATUS_NOW, done: true }), true, "Its work landed 00:00.");
}
#[test]
fn away_needs_head_is_still_only_while_needs_show() {
    for objects in [&[][..], &QUESTIONS[..2]] {
        let root = away_home(away_fixture(1), false, objects, status_parts());
        let heading = "Still needs you · 2";
        for browser in [false, true] {
            let view = status_view(&root, browser);
            assert_eq!(
                f::find(view.tree(), Role::Heading { level: 2 }, heading.as_bytes()).is_some(),
                !objects.is_empty()
            );
        }
    }
}

#[test]
fn the_oldest_expiry_wakes_home() {
    let mut away = away_fixture(1);
    let mut row = away.rows.get(0).unwrap().clone();
    row.at = STATUS_NOW - 86_400_000_000_000 + 30_000_000_000;
    *away.rows.get_mut(0).unwrap() = row;
    let root = default_away(away);
    for browser in [false, true] {
        assert_eq!(
            status_view(&root, browser).next_change(),
            Some(skein_lib::Wall::from_nanos(STATUS_NOW + 30_000_000_000))
        );
    }
}

#[test]
fn a_live_row_offers_overturn() {
    let root = default_away(away_fixture(1));
    for browser in [false, true] {
        let mut view = status_view(&root, browser);
        let id = main_find(view.tree(), Role::Button, b"Overturn");
        assert_eq!(
            crate::act(&mut view, id, Act::Press),
            Some(d::Action::Pages(d::pages::Act::Away(d::pages::away::Act::Overturn {
                project: f::PROJECT,
                number: 1
            })))
        );
    }
}
#[test]
fn an_overturned_row_offers_none() {
    let mut away = away_fixture(1);
    let mut row = away.rows.get(0).unwrap().clone();
    row.overturned = true;
    *away.rows.get_mut(0).unwrap() = row;
    let root = default_away(away);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        assert!(f::find(view.tree(), Role::Button, b"Overturn").is_none());
    }
}
#[test]
fn only_live_rows_offer_overturn() {
    for facts in [
        None,
        Some(w::DecidedTask {
            title: b"welcome-stall".as_slice().into(),
            milestone: None,
            ended: Some(w::DecidedEnd { at: STATUS_NOW, done: true }),
        }),
        Some(w::DecidedTask {
            title: b"welcome-stall".as_slice().into(),
            milestone: None,
            ended: Some(w::DecidedEnd { at: STATUS_NOW, done: false }),
        }),
    ] {
        let mut away = away_fixture(1);
        away.rows.get_mut(0).unwrap().facts = facts;
        let root = default_away(away);
        for browser in [false, true] {
            assert!(f::find(status_view(&root, browser).tree(), Role::Button, b"Overturn").is_none());
        }
    }
}

#[test]
fn another_overturn_disables_the_button() {
    let root = overturn_answer(w::Outcome::Overturned, None);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        let at = main_find(view.tree(), Role::Button, b"Overturn");
        assert!(
            subtree(view.tree(), at)
                .first()
                .expect("decision button")
                .states
                .as_slice()
                .contains(&skein_ui::State::Disabled)
        );
    }
}

#[test]
fn a_brief_written_since_the_last_look_shows_with_nothing_new_landed() {
    let mut parts = brief_parts(1, BRIEF_LEDE, STATUS_NOW);
    parts.brief.as_mut().unwrap().main = 0;
    parts.main = parts.seen_main;
    let root = status_home(parts, true, false, false);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        contains(&f::main_text(view.tree()), BRIEF_SENTENCE);
        assert_eq!(styled(view.tree(), crate::look::HOME_LEDE).name.as_deref(), Some(brief_words().as_ref()));
        assert_eq!(
            styled(view.tree(), crate::look::HOME_BYLINE).name.as_deref(),
            Some(b"Written by the status agent at 00:00".as_slice())
        );
    }
}

#[test]
fn a_brief_covering_unseen_main_work_shows_even_if_written_before_the_look() {
    let mut parts = brief_parts(4, BRIEF_LEDE, STATUS_NOW - 10 * 60 * STATUS_MINUTE);
    parts.main = 4;
    parts.seen_main = 3;
    parts.landed = 9;
    parts.seen = 5;
    let root = status_home(parts, true, false, false);
    for browser in [false, true] {
        let view = status_view(&root, browser);
        contains(&f::main_text(view.tree()), BRIEF_SENTENCE);
        assert_eq!(styled(view.tree(), crate::look::HOME_LEDE).name.as_deref(), Some(brief_words().as_ref()));
    }
}

#[test]
fn an_old_brief_gives_way_to_the_last_landing() {
    for previous in [STATUS_NOW - STATUS_MINUTE, STATUS_NOW] {
        let mut parts = brief_parts(3, BRIEF_LEDE, STATUS_NOW - STATUS_MINUTE);
        parts.brief.as_mut().unwrap().main = 0;
        parts.main = parts.seen_main;
        parts.previous = Some(previous);
        let root = status_home(parts, true, false, false);
        for browser in [false, true] {
            let view = status_view(&root, browser);
            contains(&f::main_text(view.tree()), "The last piece of work landed 6 minutes ago. Nothing needs you.");
            no_brief_prose(&view);
        }
    }
}

#[test]
fn a_landing_never_stands_under_nothing_needs_you_alone() {
    for (landed, last, beginning, expected) in [
        (
            1,
            Some(STATUS_NOW - 6 * STATUS_MINUTE),
            false,
            "The last piece of work landed 6 minutes ago. Nothing needs you.",
        ),
        (1, Some(STATUS_NOW - STATUS_MINUTE), false, "The last piece of work landed a minute ago. Nothing needs you."),
        (1, Some(STATUS_NOW - 1), false, "The last piece of work landed just now. Nothing needs you."),
        (0, None, false, "Nothing needs you."),
        (1, Some(STATUS_NOW), true, "Shop is ready."),
    ] {
        let mut parts = status_parts();
        parts.main = landed;
        parts.seen_main = landed;
        parts.last_main = last;
        let root = status_home(parts, true, beginning, false);
        for browser in [false, true] {
            let mut view = status_view(&root, browser);
            main_find(view.tree(), Role::Heading { level: 1 }, expected.as_bytes());
            contains(&printed(&view), expected);
            if !beginning {
                no_brief_prose(&view);
            }
            if landed > 0 && !beginning {
                assert!(view.next_change().is_some());
                crate::build(
                    &mut view,
                    &root,
                    skein_lib::Wall::from_nanos(STATUS_NOW + STATUS_MINUTE),
                    &mut Queue::uncapped(),
                );
                let text = f::main_text(view.tree());
                if last == Some(STATUS_NOW - 6 * STATUS_MINUTE) {
                    contains(&text, "The last piece of work landed 7 minutes ago.");
                }
            }
        }
    }
}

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
struct WatchedHome {
    root: d::Domain,
    limits: d::Limits,
    needs: Token,
    rail: Token,
}
impl WatchedHome {
    fn new(window: u32) -> Self {
        let mut limits = home_limits();
        limits.client.domain.rows = window;
        let (mut root, _, _, _, rail, _) = f::home_root(&limits, forge_rows(true), Some(&[f::PROJECT]), false);
        let mut out = f::milestones::event(
            &mut root,
            &limits,
            d::Event::Went { place: d::Place::Address(Address::Home { project: f::PROJECT }) },
        );
        no_inbox_reads(&out);
        let mut watch = None;
        for request in &out {
            if let d::Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down:
                            jig_client::Down::Open {
                                watch: token,
                                subject: jig_client::Watchable::Jig(c::Subject::Inbox { project: Some(f::PROJECT), .. }),
                                ..
                            },
                    },
            } = request
            {
                watch = Some(*token);
            }
        }
        settle_home(
            &mut root,
            &mut out,
            Some(&NeedsFixture { objects: &[], delivered: false, decided: true }),
            None,
            None,
        );
        Self { root, limits, needs: watch.expect("project needs watch"), rail }
    }
    fn deliver(&mut self, watch: Token, rows: List<c::InboxEntry>, total: u32) -> Queue<d::Request> {
        let more = total > rows.len();
        home_delivery(
            &mut self.root,
            &self.limits,
            watch,
            c::Delivery::Inbox(Box::new(temper_fixtures::client_documents::inbox(
                rows,
                total,
                c::Count { value: 0, limited: false },
                0,
                more,
            ))),
        )
    }
}

#[test]
fn home_draws_the_exact_project_total_past_its_window() {
    const WINDOW: u32 = 16;
    const TOTAL: u32 = 40;
    let mut page = WatchedHome::new(WINDOW);
    let mut rows = List::with_capacity(WINDOW);
    for message in 1..=u64::from(WINDOW) {
        let object = c::ObjectKey::Question { task: f::INBOX_TASK, message };
        rows.push(f::home::need_row(object, f::home::home_need_page(object))).unwrap();
    }
    assert!(page.deliver(page.needs, rows, TOTAL).is_empty());
    for end in [false, true] {
        if end {
            f::milestones::event(
                &mut page.root,
                &page.limits,
                d::Event::Client {
                    event: jig_client::Event::Up {
                        up: jig_client::Up::WatchEnded { watch: page.needs, end: c::WatchEnd::NotAllowed },
                    },
                },
            );
        }
        for view in [f::page_view(&page.root), f::browser_page_view(&page.root)] {
            main_find(view.tree(), Role::Heading { level: 1 }, b"40 things need you.");
            main_find(view.tree(), Role::Heading { level: 2 }, "Needs you · 40".as_bytes());
            absent(&printed(&view), "40+");
        }
    }
}

#[test]
fn home_draws_a_replaced_project_need_past_the_rail_window_without_a_request() {
    const RAIL_WINDOW: u32 = 2;
    const OTHER_PROJECT: u32 = f::PROJECT + 1;
    let mut page = WatchedHome::new(RAIL_WINDOW);
    let mut rail = List::with_capacity(RAIL_WINDOW);
    for message in 1..=u64::from(RAIL_WINDOW) {
        let object = c::ObjectKey::Question { task: f::INBOX_TASK, message };
        rail.push(temper_fixtures::client_documents::entry(object, OTHER_PROJECT, 1, f::NOW, None)).unwrap();
    }
    let _rail = page.deliver(page.rail, rail, RAIL_WINDOW + 1);
    for (object, shown, absent_ask) in
        [(QUESTIONS[0], "Which license?", "Which wording?"), (PARSED, "Which wording?", "Which license?")]
    {
        let c::ReadValue::Question(mut card) = f::home::home_need_page(object) else { panic!("question fixture") };
        card.words = f::task::document_words(shown.as_bytes());
        let row = f::home::need_row(object, c::ReadValue::Question(card));
        assert!(page.deliver(page.needs, List::from_boxed(Box::new([row])), 1).is_empty());
        let tree = f::browser_page_view(&page.root);
        contains(&f::main_text(tree.tree()), shown);
        absent(&f::main_text(tree.tree()), absent_ask);
    }
}

#[test]
fn home_names_the_project_until_the_needs_watch_delivers() {
    let mut page = f::ReadPage::new(Address::Home { project: f::PROJECT });
    for refused in [false, true] {
        if refused {
            page.up(jig_client::Up::WatchEnded { watch: page.inbox.unwrap(), end: c::WatchEnd::NotAllowed });
        }
        for view in [f::page_view(&page.root), f::browser_page_view(&page.root)] {
            main_find(view.tree(), Role::Heading { level: 1 }, b"Shop");
            absent(&printed(&view), "needs you.");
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
    for view in [f::page_view(root), f::browser_page_view(root)] {
        let main = f::main_text(view.tree());
        assert_eq!(
            skein_lib::bytes::find(&main, b"No chats yet.").is_some(),
            expected,
            "{main:?} facts={:?}",
            d::pages::home::facts(root, f::PROJECT, f::NOW)
        );
        assert!(
            f::find(view.tree(), Role::Heading { level: 1 }, if expected { b"Nothing needs you." } else { b"Shop" })
                .is_some()
        );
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
    assert!(page.root.pages().inbox().unwrap().delivered(page.root.client()));
    home_empty(&page.root, true);
}
