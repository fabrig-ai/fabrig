use super::fixtures;

use jig_client::contract::*;

use skein_lib::{Env, List, Queue, Time, Token, Wall};

use skein_ui::{Builder, Role};

use temper_client_domain::ChatsFilter;

use temper_client_domain::{Domain, Request};

pub(super) use super::fixtures::chats::{
    HELD_STATUSES, TASK, deliver_live, deployment_chats_root, line, listed, listed_root, no_project_root, open_chats,
    row_status_styles, status_rows,
};

pub(super) fn tree(line: &TaskLine) -> (skein_ui::Tree, crate::frame::Bindings) {
    tree_at(line, fixtures::NOW)
}

fn tree_at(line: &TaskLine, now: Wall) -> (skein_ui::Tree, crate::frame::Bindings) {
    let mut b = Builder::new(&fixtures::tree_limits());
    let mut bindings = crate::frame::Bindings::new(fixtures::tree_limits().bindings);
    crate::pages::chats::row(
        &mut b,
        &fixtures::root_in_project(Some(fixtures::PROJECT)),
        line,
        &fixtures::words(),
        &mut bindings,
        &mut crate::words::Times::new(now),
    );
    (b.finish(), bindings)
}

fn style_index(tree: &skein_ui::Tree, style: skein_ui::Style) -> usize {
    for (index, node) in tree.nodes().iter().enumerate() {
        if node.styles.as_slice().contains(&style) {
            return index;
        }
    }
    panic!("missing style {style:?}");
}

fn role_count(tree: &skein_ui::Tree, role: Role) -> usize {
    let mut count = 0_usize;
    for node in tree.nodes() {
        if node.role == role {
            count = count.checked_add(1).unwrap();
        }
    }
    count
}

#[test]
fn a_chats_row_links_to_its_chat_by_number() {
    let (tree, bindings) = tree(&line());
    let mut bound = None;
    for node in tree.nodes() {
        if node.role == Role::Link && node.name.as_deref() == Some(b"T9") {
            bound = node.binding;
        }
    }
    assert_eq!(role_count(&tree, Role::Link), 1);
    let mut view = fixtures::page_view(&listed_root());
    let id = fixtures::find(view.tree(), Role::Link, b"T9").unwrap();
    assert_eq!(crate::href(&mut view, id, None).as_deref(), Some(b"/chats/9".as_slice()));
    let binding = bound.expect("bound link");
    assert_eq!(
        bindings.decode(binding.token, skein_ui::Act::Press),
        Some(temper_client_domain::Action::Pages(temper_client_domain::pages::Act::Go {
            address: temper_client_domain::Address::Chat { task: TASK }
        }))
    );
}

#[test]
fn chats_have_one_list_or_the_empty_sentence() {
    let empty = fixtures::page_view(&fixtures::chats_root());
    assert!(fixtures::find(empty.tree(), Role::Heading { level: 1 }, b"Talk to an agent.").is_some());
    assert!(fixtures::styles(empty.tree(), Role::List).is_empty());
    assert!(fixtures::find(empty.tree(), Role::Paragraph, b"None.").is_some());
    let view = fixtures::page_view(&listed_root());
    assert_eq!(fixtures::styles(view.tree(), Role::List).as_ref(), [Box::from([crate::look::CHATS_ROWS])]);
    let list = fixtures::find(view.tree(), Role::List, b"Your chats").expect("named chats list");
    let nodes = view.tree().nodes();
    for (index, node) in nodes.iter().enumerate() {
        if node.id == list {
            assert_eq!(node.role, Role::List);
            let end = index.checked_add(usize::try_from(node.size).expect("list size")).expect("list end");
            let mut child = index + 1;
            for task in [8, 9] {
                assert_eq!(nodes[child].role, Role::Item);
                assert_eq!(nodes[child].key.expect("chat line key").a, task);
                child = child.checked_add(usize::try_from(nodes[child].size).expect("line size")).expect("next line");
            }
            assert_eq!(child, end, "both lines belong to the named list");
        }
    }
}

#[test]
fn playground_chats_show_the_list_without_the_start() {
    let root = fixtures::playground_root(
        temper_client_domain::Address::Chats { filter: ChatsFilter::All },
        fixtures::PROJECT,
        true,
    );
    let view = fixtures::page_view(&root);
    assert!(fixtures::find(view.tree(), Role::Heading { level: 2 }, b"Live chats").is_none());
    assert!(fixtures::find(view.tree(), Role::Heading { level: 2 }, b"Closed chats").is_none());
    assert!(fixtures::find(view.tree(), Role::Heading { level: 1 }, b"Talk to an agent about acme/shop.").is_some());
    assert!(fixtures::find(view.tree(), Role::Paragraph, b"None.").is_some());
    let mut heading = None;
    for node in view.tree().nodes() {
        if node.role == (Role::Heading { level: 1 }) {
            assert!(heading.is_none(), "one level-1 heading");
            heading = node.name.as_deref();
        }
    }
    assert_eq!(heading, Some(b"Talk to an agent about acme/shop.".as_slice()));
    assert!(fixtures::find(view.tree(), Role::List, b"Suggested requests").is_none());
    assert!(fixtures::find(view.tree(), Role::Status, b"Ready").is_none());
    assert!(fixtures::find(view.tree(), Role::Text, b"acme/shop").is_none());
    assert!(fixtures::find(view.tree(), Role::Button, b"Try again").is_none());
}

fn open_playground_chats() -> (Domain, Env<temper_client_domain::Limits>, Queue<Request>, Token) {
    use temper_client_domain::Address;
    let mut root = fixtures::playground_root(
        Address::Inbox { filter: temper_client_domain::address::Filter::ALL },
        fixtures::PROJECT,
        true,
    );
    let limits = fixtures::domain_limits();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    let (watch, _) = open_chats(&mut root, &env, &mut out);
    (root, env, out, watch)
}

#[test]
fn a_live_playground_chat_is_listed_under_your_chats() {
    let (mut root, env, mut out, watch) = open_playground_chats();
    let mut rows = List::with_capacity(1);
    rows.push(line()).expect("live row");
    deliver_live(&mut root, &env, &mut out, watch, rows);
    let view = fixtures::page_view(&root);
    assert!(fixtures::find(view.tree(), Role::Heading { level: 1 }, b"Talk to an agent about acme/shop.").is_some());
    assert!(fixtures::find(view.tree(), Role::Link, b"T9").is_some());
    assert!(fixtures::find(view.tree(), Role::Paragraph, b"Hello").is_some());
    assert!(fixtures::find(view.tree(), Role::Heading { level: 2 }, b"Closed chats").is_none());
    assert!(fixtures::find(view.tree(), Role::Button, b"More closed chats").is_none());
}

#[test]
fn a_refused_chats_list_keeps_the_rail_and_link_word() {
    // The test delivery exceeds the 4 KiB whole-record receiving bound.
    const BOUND: u64 = 4096;
    let (mut root, env, mut out, watch) = open_playground_chats();
    temper_client_domain::step(
        &mut root,
        &env,
        temper_client_domain::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch,
                    event: WatchEvent::TooLarge {
                        refused: TooLarge { field: "Owned.record", bound: BOUND },
                        digest: Some([1; 32]),
                    },
                },
            },
        },
        &mut out,
    );
    let view = fixtures::browser_page_view(&root);
    assert!(fixtures::find(view.tree(), Role::Status, b"This couldn't be shown: it's too large to read.").is_some());
    assert!(fixtures::find(view.tree(), Role::Status, b"Live").is_some());
    assert!(fixtures::find(view.tree(), Role::Link, b"Home").is_some());
}

fn filter(root: &mut Domain, filter: ChatsFilter) {
    fixtures::root_event(
        root,
        temper_client_domain::Event::Went {
            place: temper_client_domain::Place::Address(temper_client_domain::Address::Chats { filter }),
        },
    );
}

fn numbers(tree: &skein_ui::Tree) -> Box<[u64]> {
    let mut numbers = List::with_capacity(u32::try_from(tree.nodes().len()).expect("tree nodes fit"));
    for node in tree.nodes() {
        if node.role == Role::Item
            && let Some(key) = node.key
        {
            numbers.push(key.a).expect("one key per node");
        }
    }
    numbers.into_boxed()
}

fn timed(task: u64, activity: u64, ended: Option<u64>) -> TaskLine {
    let mut line = line();
    line.chip.task = task;
    line.last_activity = Wall::from_nanos(activity);
    if let Some(ended) = ended {
        line.ended_at = Some(Wall::from_nanos(ended));
    }
    line
}

#[test]
fn one_list_merges_activity_and_end_times_with_lower_numbers_first_on_a_tie() {
    // Closed T8's activity is newer than everything, but its end is the tie.
    let root =
        listed(&[timed(9, 90, None), timed(6, 40, None)], &[timed(8, 200, Some(40)), timed(7, 0, Some(100))], false);
    let view = fixtures::page_view(&root);
    assert_eq!(numbers(view.tree()).as_ref(), [7, 9, 6, 8]);
    assert_eq!(fixtures::styles(view.tree(), Role::List).as_ref(), [Box::from([crate::look::CHATS_ROWS])]);
}

#[test]
fn browser_chats_put_personal_waits_first_and_keep_closed_by_end_time() {
    use skein_ui::State;
    for waiting_on_words in [false, true] {
        let mut personal = timed(9, 40, None);
        personal.waits_on = if waiting_on_words {
            personal.chip.details.details.live_delegates = 0;
            personal.chip.details.details.wake.words = WakeRule::Immediate;
            WaitsOn::News
        } else {
            WaitsOn::Party { whom: Whom::Person(73), entries: 1, task: 9, kind: WaitedFor::Question }
        };
        let mut delegates = timed(6, 90, None);
        delegates.waits_on = WaitsOn::Delegates;
        let closed = [timed(8, 200, Some(40)), timed(7, 0, Some(100))];
        let mut root = listed(&[delegates, personal], &closed, true);
        for (selected, expected, chip) in [
            (ChatsFilter::All, [9, 6, 7, 8].as_slice(), b"All".as_slice()),
            (ChatsFilter::Live, [9, 6].as_slice(), "Live · 2".as_bytes()),
            (ChatsFilter::Closed, [7, 8].as_slice(), b"Closed".as_slice()),
        ] {
            filter(&mut root, selected);
            let mut view = fixtures::browser_page_view(&root);
            let tree = view.tree();
            assert_eq!(numbers(tree).as_ref(), expected, "person waits first, then latest in each section");
            assert!(fixtures::find(tree, Role::Heading { level: 1 }, b"Two chats live. One waits on you.").is_some());
            assert_eq!(fixtures::find(tree, Role::List, b"Live chats").is_some(), selected != ChatsFilter::Closed);
            assert_eq!(fixtures::find(tree, Role::List, b"Closed chats").is_some(), selected != ChatsFilter::Live);
            let pressed = fixtures::find(tree, Role::Button, chip).expect("selected chip");
            assert!(tree.find(pressed).unwrap().states.as_slice().contains(&State::Pressed));
            let link = &tree.nodes()[style_index(tree, crate::look::CHATS_LINE)];
            let (id, href) = (link.id, if selected == ChatsFilter::Closed { b"/chats/7" } else { b"/chats/9" });
            assert!(fixtures::find(tree, Role::Link, b"T9").is_none());
            assert!(fixtures::find(tree, Role::Status, b"Closed").is_none());
            if selected != ChatsFilter::Closed {
                let waits = if waiting_on_words { b"waiting on your words".as_slice() } else { b"needs you" };
                for (state, signal) in [(waits, true), (b"waiting on 3", false)] {
                    let id = fixtures::find(tree, Role::Status, state).expect("live status");
                    assert_eq!(tree.find(id).unwrap().styles.as_slice().contains(&crate::look::STATE_NEEDS), signal);
                }
            }
            assert_eq!(crate::href(&mut view, id, None).as_deref(), Some(href.as_slice()));
        }
    }
}

#[test]
fn browser_chats_use_the_shared_work_chip_row() {
    use crate::look;
    let root = listed_root();
    let view = fixtures::browser_page_view(&root);
    let tree = view.tree();
    let all = fixtures::find(tree, Role::Button, b"All").expect("first filter button");
    let row = index_of(tree.nodes(), all) - 1;
    assert_eq!(tree.nodes()[row].styles.as_slice(), [look::WORK_FILTERS]);
}

#[test]
fn each_filter_selects_its_lines_and_presses_its_bound_button() {
    use temper_client_domain::{Action, address::ChatsFilter as Filter, pages::Act};
    for (selected, name, expected) in [
        (Filter::All, b"All".as_slice(), [8, 9].as_slice()),
        (Filter::Live, b"Live", [9].as_slice()),
        (Filter::Closed, b"Closed", [8].as_slice()),
    ] {
        let mut root = listed_root();
        filter(&mut root, selected);
        let mut view = fixtures::page_view(&root);
        assert_eq!(numbers(view.tree()).as_ref(), expected);
        for (filter, label) in [(Filter::All, b"All".as_slice()), (Filter::Live, b"Live"), (Filter::Closed, b"Closed")]
        {
            let id = fixtures::find(view.tree(), Role::Button, label).expect("filter button");
            for node in view.tree().nodes() {
                if node.id == id {
                    assert_eq!(node.states.as_slice().contains(&skein_ui::State::Pressed), label == name);
                }
            }
            assert_eq!(
                crate::act(&mut view, id, skein_ui::Act::Press),
                Some(Action::Pages(Act::ChatFilter { filter }))
            );
        }
        for task in expected {
            let label = match *task {
                8 => b"T8",
                9 => b"T9",
                _ => panic!("fixture task"),
            };
            let id = fixtures::find(view.tree(), Role::Link, label).expect("TN link");
            assert_eq!(
                crate::act(&mut view, id, skein_ui::Act::Press),
                Some(Action::Pages(Act::Go { address: temper_client_domain::Address::Chat { task: *task } }))
            );
        }
    }
}

#[test]
fn empty_filters_all_say_none() {
    use temper_client_domain::address::ChatsFilter as Filter;
    for (selected, words) in [(Filter::All, b"None.".as_slice()), (Filter::Live, b"None."), (Filter::Closed, b"None.")]
    {
        let mut root = listed(&[], &[], false);
        filter(&mut root, selected);
        let view = fixtures::page_view(&root);
        assert!(fixtures::find(view.tree(), Role::Paragraph, words).is_some());
        assert!(fixtures::styles(view.tree(), Role::List).is_empty());
    }
    for (selected, live, ended, words) in
        [(Filter::Live, false, true, b"None.".as_slice()), (Filter::Closed, true, false, b"None.")]
    {
        let active = [line()];
        let closed = [timed(8, 0, Some(0))];
        let mut root = listed(if live { &active } else { &[] }, if ended { &closed } else { &[] }, false);
        filter(&mut root, selected);
        assert!(fixtures::find(fixtures::page_view(&root).tree(), Role::Paragraph, words).is_some());
    }
}

#[test]
fn more_closed_chats_is_bound_only_under_all_or_closed_with_an_older_page() {
    use temper_client_domain::{Action, address::ChatsFilter as Filter, pages::Act};
    for more in [false, true] {
        for selected in [Filter::All, Filter::Live, Filter::Closed] {
            let mut root = listed(&[line()], &[timed(8, 0, Some(0))], more);
            filter(&mut root, selected);
            let mut view = fixtures::page_view(&root);
            let button = fixtures::find(view.tree(), Role::Button, b"More closed chats");
            assert_eq!(button.is_some(), more && selected != Filter::Live);
            if let Some(id) = button {
                assert_eq!(crate::act(&mut view, id, skein_ui::Act::Press), Some(Action::Pages(Act::ClosedChats)));
            }
        }
    }
}

#[test]
fn an_accepted_start_draws_no_applied_status() {
    use temper_client_domain::{self as d, Action, Event, pages::Act};
    let mut root = fixtures::playground_root(d::Address::NewChat, fixtures::PROJECT, true);
    let limits = fixtures::domain_limits();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    for act in [Act::ChatWords { words: Box::from(b"Hello".as_slice()) }, Act::StartChat] {
        d::step(&mut root, &env, Event::Act { action: Action::Pages(act) }, &mut out);
    }
    assert!(root.pages().chats().unwrap().start.is_some());
    d::step(
        &mut root,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
        Event::Client { event: jig_client::Event::Stored },
        &mut out,
    );
    let mut attempt = None;
    for request in &out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { attempt: token, .. } },
        } = request
        {
            attempt = Some(*token);
        }
    }
    let attempt = attempt.unwrap();
    fixtures::root_event(
        &mut root,
        Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    answer: Some(jig_client::Answered::Family(jig_client::Family {
                        family: temper_client_protocol_wire::FORGE,
                        version: temper_client_protocol_wire::CLIENT_VERSION,
                        bytes: temper_client_protocol_wire::answer(&temper_client_protocol_wire::v1::Answer {
                            outcome: temper_client_protocol_wire::v1::Outcome::Started(
                                temper_client_protocol_wire::v1::Started {
                                    task: 1,
                                    way: b"chat".as_slice().into(),
                                    source: b"stock".as_slice().into(),
                                    ignored: List::with_capacity(0),
                                },
                            ),
                        }),
                    })),
                    why: None,
                },
            },
        },
    );
    assert!(root.pages().chats().unwrap().start.is_none());
    assert!(root.pages().chats().unwrap().outcome.is_none());
    let view = fixtures::page_view(&root);
    assert!(fixtures::find(view.tree(), Role::Status, b"Applied").is_none());
}

fn index_of(nodes: &[skein_ui::Node], id: skein_ui::NodeId) -> usize {
    let mut at = None;
    for (index, node) in nodes.iter().enumerate() {
        if node.id == id {
            at = Some(index);
        }
    }
    at.expect("node in the tree")
}

fn main_of(nodes: &[skein_ui::Node]) -> usize {
    let mut main = None;
    for (index, node) in nodes.iter().enumerate() {
        if node.role == Role::Main {
            main = Some(index);
        }
    }
    main.expect("a main")
}

#[test]
fn the_chats_page_opens_with_its_head_band_and_section() {
    use crate::look;
    for root in fixtures::pair(
        fixtures::chats_root(),
        fixtures::playground_root(
            temper_client_domain::Address::Chats { filter: ChatsFilter::All },
            fixtures::PROJECT,
            true,
        ),
    ) {
        let mut view = fixtures::page_view(&root);
        let nodes = view.tree().nodes();
        let main = main_of(nodes);
        assert_eq!(nodes[main].styles.as_slice(), [look::MAIN, look::CHATS_PAGE]);
        let intro = main + 1;
        assert_eq!(nodes[intro].styles.as_slice(), [look::CHATS_INTRO]);
        for node in nodes {
            assert_ne!(node.role, Role::Complementary);
        }
        let section = style_index(view.tree(), look::CHATS_SECTION);
        assert!(intro < section);
        assert_eq!(nodes[section + 1].styles.as_slice(), [look::CHATS_SECTION_HEAD]);
        let end = section + 1 + usize::try_from(nodes[section + 1].size).unwrap();
        for name in [b"All".as_slice(), b"Live", b"Closed"] {
            let button = index_of(nodes, fixtures::find(view.tree(), Role::Button, name).unwrap());
            assert!(section < button && button < end);
        }
        let link = fixtures::find(view.tree(), Role::Link, b"+ New chat").expect("new chat link");
        assert!(index_of(nodes, link) < end);
        assert_eq!(nodes[end].styles.as_slice(), [look::EMPTY]);
        assert_eq!(
            crate::href(&mut view, link, root.pages().me(root.client())).as_deref(),
            Some(b"/chats/new".as_slice())
        );
    }
}

#[test]
fn the_repository_context_links_into_its_project() {
    use temper_client_domain::{self as d, forge::forges};
    use temper_client_protocol_wire::v1 as w;
    for adopted in [false, true] {
        let mut parts = super::connect_forge::row(
            2,
            w::Kind::Forgejo,
            w::Mode::Owned,
            super::connect_forge::connected(),
            w::Offer::NotOffered,
        );
        parts.repositories = List::with_capacity(1);
        if adopted {
            parts
                .repositories
                .push(w::Adoption {
                    owner: b"work".as_slice().into(),
                    name: b"hello".as_slice().into(),
                    project: fixtures::PROJECT,
                    landing: Some(b"main".as_slice().into()),
                })
                .unwrap();
        }
        let mut rows = List::with_capacity(1);
        rows.push(parts).unwrap();
        let address = d::Address::Chats { filter: ChatsFilter::All };
        let root = fixtures::forge_root(address, rows);
        let mut view = fixtures::page_view(&root);
        let mut context = None;
        for node in view.tree().nodes() {
            if node.styles.as_slice().contains(&crate::look::CHATS_BAND) {
                context = Some(node.id);
            }
        }
        assert_eq!(context.is_some(), !adopted);
        let headline: &[u8] = if adopted { b"Talk to an agent about work/hello." } else { b"Talk to an agent." };
        assert!(fixtures::find(view.tree(), Role::Heading { level: 1 }, headline).is_some());
        assert!(fixtures::find(view.tree(), Role::Paragraph, "Shop · chats".as_bytes()).is_some());
        assert!(
            fixtures::find(view.tree(), Role::Paragraph, b"A chat answers a question or changes the code.").is_some()
        );
        if let Some(context) = context {
            let nodes = view.tree().nodes();
            let at = index_of(nodes, context);
            assert_eq!(nodes[at].role, Role::Slot);
            let end = at + usize::try_from(nodes[at].size).unwrap();
            assert!(
                skein_lib::bytes::find(
                    &fixtures::node_text(view.tree(), at),
                    b"A chat in Shop starts once a repository is in, in its own copy of it."
                )
                .is_some()
            );
            let link = fixtures::find(view.tree(), Role::Link, b"Adopt a repository").unwrap();
            assert!(index_of(nodes, link) < end);
            assert_eq!(
                crate::href(&mut view, link, root.pages().me(root.client())).as_deref(),
                Some(b"/Shop/adopt".as_slice())
            );
            assert_eq!(
                crate::act(&mut view, link, skein_ui::Act::Press),
                Some(d::Action::Pages(d::pages::Act::Go { address: d::Address::Adopt { project: fixtures::PROJECT } }))
            );
        }
        assert_eq!(d::forge::listed::without_repository(root.forges(), None, fixtures::PROJECT), Some(!adopted));
        assert_eq!(d::forge::listed::without_repository(&forges::State::Unknown, None, fixtures::PROJECT), None);
    }
}

#[test]
fn browser_chats_links_to_the_adoption_sheet_for_a_project_without_a_repository() {
    use temper_client_domain as d;
    let root = fixtures::forge_root(d::Address::Chats { filter: ChatsFilter::All }, List::with_capacity(0));
    let mut view = fixtures::browser_page_view(&root);
    let link =
        fixtures::find(view.tree(), Role::Link, b"Adopt a repository").expect("Chats offers repository adoption");
    assert_eq!(
        crate::href(&mut view, link, root.pages().me(root.client())).as_deref(),
        Some(b"/Shop/adopt".as_slice())
    );
    assert_eq!(
        crate::act(&mut view, link, skein_ui::Act::Press),
        Some(d::Action::Pages(d::pages::Act::Go { address: d::Address::Adopt { project: fixtures::PROJECT } }))
    );
}

#[test]
fn an_ended_or_refused_forges_watch_says_nothing_about_a_repository() {
    use temper_client_domain as d;
    for end in [WatchEnd::NotAllowed, WatchEnd::SubjectEnded] {
        let (mut root, watch) =
            fixtures::forge_root_watch(d::Address::Chats { filter: ChatsFilter::All }, List::with_capacity(0));
        fixtures::root_event(
            &mut root,
            d::Event::Client { event: jig_client::Event::Up { up: jig_client::Up::WatchEnded { watch, end } } },
        );
        let view = fixtures::page_view(&root);
        for node in view.tree().nodes() {
            assert!(!node.styles.as_slice().contains(&crate::look::CHATS_BAND));
        }
    }
}

#[test]
fn the_playgrounds_project_keeps_its_context_instead_of_no_repository() {
    use temper_client_domain as d;
    for start in [false, true] {
        let root = fixtures::playground_root(
            if start { d::Address::NewChat } else { d::Address::Chats { filter: ChatsFilter::All } },
            fixtures::PROJECT,
            true,
        );
        let view = fixtures::page_view(&root);
        for node in view.tree().nodes() {
            assert!(!node.styles.as_slice().contains(&crate::look::CHATS_BAND));
        }
        assert_eq!(
            d::forge::listed::without_repository(root.forges(), root.forge().playground(), fixtures::PROJECT),
            None
        );
    }
}

#[test]
fn chats_offers_no_first_chat_under_any_filter_even_while_starting() {
    use temper_client_domain::{Action, Event, pages::Act};
    for selected in [ChatsFilter::All, ChatsFilter::Live, ChatsFilter::Closed] {
        let mut root = listed(&[], &[], false);
        filter(&mut root, selected);
        fixtures::root_event(
            &mut root,
            Event::Act { action: Action::Pages(Act::ChatWords { words: b"draft".as_slice().into() }) },
        );
        for pending in [false, true] {
            if pending {
                fixtures::root_event(&mut root, Event::Act { action: Action::Pages(Act::StartChat) });
            }
            let view = fixtures::page_view(&root);
            assert!(fixtures::find(view.tree(), Role::Button, b"Tell temper how you work").is_none());
        }
    }
}

#[test]
fn no_welcome_and_no_project_says_so() {
    use temper_client_domain::{
        Action, Address, Event, Place,
        pages::{Act, switcher},
    };
    let mut root = no_project_root(Some(false));
    for address in [
        Address::Chats { filter: ChatsFilter::All },
        Address::NewChat,
        Address::Inbox { filter: temper_client_domain::address::Filter::ALL },
        Address::Accounts,
        Address::Settings { project: fixtures::PROJECT },
    ] {
        fixtures::root_event(&mut root, Event::Went { place: Place::Address(address) });
        for words in [fixtures::words(), fixtures::browser_words()] {
            let shell = words.shell;
            let mut view = fixtures::view_of(words);
            fixtures::build(&mut view, &root);
            let tree = view.tree();
            assert_eq!(
                fixtures::main_text(tree).as_ref(),
                b"No project yetMake your first one, or ask an owner to add you to theirs."
            );
            assert_eq!(fixtures::styles(tree, Role::Main).as_ref(), [Box::from([crate::look::OUTSIDE])]);
            let form = fixtures::find(tree, Role::Form, b"New project").expect("first project form");
            let field = fixtures::person_find(tree, Role::TextField, b"Project name").expect("project name");
            let button = fixtures::person_find(tree, Role::Button, b"Create").expect("create");
            let mut form_end = None;
            for (index, node) in tree.nodes().iter().enumerate() {
                if node.id == form {
                    form_end = Some(index.checked_add(usize::try_from(node.size).unwrap()).unwrap());
                }
                if node.id == field {
                    assert!(node.states.as_slice().contains(&skein_ui::State::SubmitsOnEnter));
                    assert!(index < form_end.expect("field in the form"));
                }
                if node.id == button {
                    assert!(index < form_end.expect("create in the form"));
                }
            }
            if shell == crate::words::Shell::Browser {
                assert_eq!(
                    fixtures::styles(tree, Role::Button).as_ref(),
                    [Box::from([]), Box::from([crate::look::NIGHT_SWITCH]), Box::from([crate::look::OUTSIDE_PRIMARY])]
                );
            } else {
                assert_eq!(
                    fixtures::styles(tree, Role::Button).as_ref(),
                    [Box::from([]), Box::from([crate::look::OUTSIDE_PRIMARY])]
                );
            }
            assert!(fixtures::find(tree, Role::Region, b"LLM account").is_none());
            assert_eq!(
                crate::act(&mut view, field, skein_ui::Act::Input { value: b"First".as_slice().into() }),
                Some(Action::Pages(Act::Switcher(switcher::Act::NewWords { words: b"First".as_slice().into() })))
            );
            for (node, act) in [(field, skein_ui::Act::Submit), (button, skein_ui::Act::Press)] {
                assert_eq!(crate::act(&mut view, node, act), Some(Action::Pages(Act::Switcher(switcher::Act::Create))));
            }
        }
    }
}

#[test]
fn the_chats_page_offers_nothing_of_the_welcome() {
    let root = no_project_root(Some(false));
    for words in [fixtures::words(), fixtures::browser_words()] {
        let mut view = fixtures::view_of(words);
        let tree = fixtures::build(&mut view, &root);
        for node in tree.nodes() {
            for forbidden in [b"Set up temper".as_slice(), b"Try the playground"] {
                for value in [node.name.as_deref(), node.description.as_deref()].into_iter().flatten() {
                    assert!(skein_lib::bytes::find(value, forbidden).is_none(), "{forbidden:?}");
                }
                for run in &node.text {
                    assert!(skein_lib::bytes::find(&run.text, forbidden).is_none(), "{forbidden:?}");
                }
            }
        }
    }
}

#[test]
fn welcome_or_unknown_deployments_choose_their_no_project_page() {
    use temper_client_domain::{Action, Address, Event, Place, Step, pages::Act};
    let (mut offered, watch, _, _, _) =
        fixtures::root_at_full(Address::Welcome { step: Step::Welcome }, &fixtures::domain_limits(), b"Shop");
    let mut me = offered.pages().me(offered.client()).unwrap().clone();
    me.projects.clear();
    fixtures::deliver_me(&mut offered, watch, me);
    fixtures::root_event(
        &mut offered,
        Event::Went { place: Place::Address(Address::Chats { filter: ChatsFilter::All }) },
    );
    let setup = Action::Pages(Act::Go { address: Address::Welcome { step: Step::Forge { forge: None } } });
    let cases = [
        (
            Box::new(no_project_root(None)),
            b"Talk to an agent.".as_slice(),
            b"No chats live.".as_slice(),
            None,
            None,
            None,
        ),
        (
            Box::new(no_project_root(Some(true))),
            b"No project yet",
            b"No project yet",
            Some(b"Setting temper up makes your first project.".as_slice()),
            Some(setup.clone()),
            None,
        ),
        (
            Box::new(offered),
            b"No project yet",
            b"No project yet",
            Some(b"Setting temper up makes your first project.".as_slice()),
            Some(setup),
            Some(Action::Pages(Act::Playground)),
        ),
    ];
    for (root, terminal, browser, line, setup, playground) in cases {
        for (mut view, heading) in
            [(fixtures::page_view(&root), terminal), (fixtures::browser_page_view(&root), browser)]
        {
            assert!(fixtures::find(view.tree(), Role::Heading { level: 1 }, heading).is_some());
            assert!(fixtures::find(view.tree(), Role::Form, b"New project").is_none());
            let paragraph =
                fixtures::find(view.tree(), Role::Paragraph, b"Setting temper up makes your first project.");
            assert_eq!(paragraph.is_some(), line.is_some());
            let primary = fixtures::person_find(view.tree(), Role::Link, b"Set up temper");
            let secondary = fixtures::person_find(view.tree(), Role::Button, b"Try the playground");
            for (node, expected) in [(primary, setup.clone()), (secondary, playground.clone())] {
                let action = match node {
                    Some(id) => crate::act(&mut view, id, skein_ui::Act::Press),
                    None => None,
                };
                assert_eq!(action, expected);
            }
        }
    }
}

#[test]
fn a_known_empty_project_list_is_required_for_no_project() {
    let template = fixtures::root_in_project(None);
    let me = template.pages().me(template.client()).unwrap().clone();
    for me in [None, Some(me)] {
        let root = deployment_chats_root(Some(false), me);
        let view = fixtures::page_view(&root);
        assert!(fixtures::find(view.tree(), Role::Complementary, b"Project").is_none());
        assert!(fixtures::find(view.tree(), Role::Heading { level: 1 }, b"No project yet").is_none());
    }
}

#[test]
fn chats_keeps_its_list_without_playground_suggestions_or_composer() {
    use crate::look;
    use temper_client_domain::Address;
    for root in fixtures::pair(
        fixtures::chats_root(),
        fixtures::playground_root(Address::Chats { filter: ChatsFilter::All }, fixtures::PROJECT, true),
    ) {
        for view in [fixtures::page_view(&root), fixtures::browser_page_view(&root)] {
            let tree = view.tree();
            assert_eq!(role_count(tree, Role::Heading { level: 1 }), 1);
            for node in tree.nodes() {
                assert_ne!(node.role, Role::TextArea, "Chats has no composer");
                for style in [look::ENTRY, look::HINT, look::CHOICE] {
                    assert!(!node.styles.as_slice().contains(&style), "Chats has no composer parts");
                }
                for name in [b"Start".as_slice(), b"Start chat"] {
                    assert!(node.role != Role::Button || node.name.as_deref() != Some(name));
                }
            }
            assert!(fixtures::find(tree, Role::List, b"Suggested requests").is_none());
        }
    }
}

const DRAFT_GOAL: u64 = 42;

struct DraftsPage {
    root: Domain,
    out: Queue<Request>,
    goal_watch: Option<Token>,
}

impl DraftsPage {
    fn new(offered: bool, asking: bool, linked: bool) -> Self {
        Self::named(offered, asking, linked, None)
    }
    #[expect(clippy::too_many_lines, reason = "the fixture answers Chats through the public client events")]
    fn named(_offered: bool, asking: bool, linked: bool, title: Option<&[u8]>) -> Self {
        use jig_client::{Down, Readable, Up, Watchable};
        use temper_client_domain::{Address, Event};
        use temper_client_protocol_wire::{self as wire, v1 as w};
        let mut limits = fixtures::domain_limits();
        limits.client.domain.text = 256;
        limits.client.domain.long_text = 256;
        limits.client.domain.turn_text = 256;
        let env = Env { now: Time::ZERO, wall: fixtures::NOW, limits };
        let source = fixtures::chat::messaging_root();
        let mut me = source.pages().me(source.client()).unwrap().clone();
        if asking {
            me = fixtures::asking_me(me);
        }
        let mut page = Self {
            root: temper_client_domain::unlinked(&limits, fixtures::SEED),
            out: Queue::uncapped(),
            goal_watch: None,
        };
        for event in [
            Event::Client { event: jig_client::Event::StartUnlinked { kept: List::with_capacity(0) } },
            Event::Start {
                address: Address::Chats { filter: ChatsFilter::All },
                kept: List::with_capacity(0),
                with: Some(jig_client::With::Transport),
            },
            Event::Client { event: jig_client::Event::Up { up: Up::Served { served: true } } },
        ] {
            temper_client_domain::step(&mut page.root, &env, event, &mut page.out);
        }
        let me_opened =
            { Up::Watched { watch: Token::new(0), event: WatchEvent::Delivered(Delivery::Me(Box::new(me.clone()))) } };
        temper_client_domain::step(
            &mut page.root,
            &env,
            Event::Client { event: jig_client::Event::Up { up: me_opened } },
            &mut page.out,
        );
        for _ in 0_u32..128 {
            let Some(request) = page.out.pop() else { break };
            let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request else { continue };
            let up = match down {
                Down::Open { watch, subject: Watchable::Jig(Subject::Settings), .. } => Up::Watched {
                    watch,
                    event: WatchEvent::Delivered(Delivery::Settings(Box::new(SettingsDocument {
                        newest: 0,
                        settings: List::with_capacity(0),
                        held: List::with_capacity(0),
                        pending: List::with_capacity(0),
                    }))),
                },
                Down::Open { watch, subject: Watchable::Jig(Subject::Tasks { .. }), .. } => {
                    let mut rows = List::with_capacity(2);
                    let mut chat = line();
                    if let Some(title) = title {
                        chat.chip.title = DocumentText::complete(Text::new(title.into(), 256).unwrap());
                    }
                    chat.last_activity = Wall::from_nanos(1);
                    chat.parts =
                        List::from_boxed(Box::new([temper_fixtures::client_documents::chat_part(Some(b"Away mode"))]));
                    if asking {
                        chat.chip.executor = ChipExecutor::Agent { charter: 37, scope: None, kind: None };
                    }
                    rows.push(chat).unwrap();
                    rows.push(timed(7, 0, None)).unwrap();
                    Up::Watched {
                        watch,
                        event: WatchEvent::Delivered(Delivery::Tasks(Box::new(Tasks {
                            live_tail: None,
                            ended_mark: 0,
                            rows,
                            more: false,
                        }))),
                    }
                }
                Down::Open { watch, subject: Watchable::Jig(Subject::Chips { tasks }), .. } => {
                    assert_eq!(tasks.as_slice(), [DRAFT_GOAL], "one newest goal, rows only");
                    assert!(page.goal_watch.is_none(), "one chips watch for the rows");
                    page.goal_watch = Some(watch);
                    let mut chip = line().chip;
                    chip.task = DRAFT_GOAL;
                    chip.title =
                        DocumentText::complete(Text::new(title.unwrap_or(b"Keep working").into(), 256).unwrap());
                    Up::Watched {
                        watch,
                        event: WatchEvent::Delivered(Delivery::Chips(List::from_boxed(Box::new([chip])))),
                    }
                }
                Down::Open { watch, subject: Watchable::Family { record, .. }, .. }
                    if wire::decode_watching(&record.bytes, &w::CEILINGS).unwrap().watch == w::Watch::Dismissed =>
                {
                    let mut dismissed = List::with_capacity(4);
                    if linked {
                        // Newer clock, then higher goal, win; another chat isn't watched.
                        for (chat, goal, at) in [(TASK, 40, 1), (TASK, 41, 2), (TASK, DRAFT_GOAL, 2), (99, 43, 3)] {
                            dismissed
                                .push(w::PersonFact::GoalFrom(w::GoalFrom {
                                    project: fixtures::PROJECT,
                                    chat,
                                    goal,
                                    at,
                                }))
                                .unwrap();
                        }
                    }
                    Up::FamilyDelivered {
                        watch,
                        record: jig_client::Family {
                            family: wire::FORGE,
                            version: wire::CLIENT_VERSION,
                            bytes: wire::dismissals(&w::Dismissals { dismissed }),
                        },
                        digest: [0; 32],
                    }
                }
                Down::Read { read, what: Readable::Family { record, .. } } => {
                    let reading = wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap();
                    let w::Read::Setting(_) = &reading.read else { continue };
                    Up::ReadDone {
                        read,
                        result: jig_client::Readout::Family {
                            family: wire::FORGE,
                            record: Some(wire::setting_answer(&w::SettingAnswer {
                                areas_from: None,
                                combine_from: None,
                                files: List::with_capacity(0),
                                revision: None,
                                value: None,
                                stock: None,
                                inactive: List::with_capacity(0),
                            })),
                        },
                    }
                }
                Down::Read { what: Readable::Jig(Read::Notes { .. }), .. } => panic!("Chats reads no notes"),
                Down::Read { read, what: Readable::Jig(Read::Tasks { .. }) } => Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(ReadResult::Value(ReadValue::Tasks(Box::new(TaskPage {
                        ended_mark: 0,
                        live: List::with_capacity(0),
                        live_after: None,
                        ended: EndedGroup::Rows {
                            rows: List::from_boxed(Box::new([{
                                let mut row = timed(8, 0, Some(0));
                                row.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::chat_part(
                                    Some(b"Away mode"),
                                )]));
                                row
                            }])),
                            after: None,
                            cut: false,
                        },
                    })))),
                },
                Down::Save { .. }
                | Down::Erase { .. }
                | Down::Send { .. }
                | Down::Open { .. }
                | Down::Continue { .. }
                | Down::Close { .. }
                | Down::Read { .. } => continue,
            };
            temper_client_domain::step(
                &mut page.root,
                &env,
                Event::Client { event: jig_client::Event::Up { up } },
                &mut page.out,
            );
        }
        assert!(page.out.is_empty(), "fixture settled");
        page
    }
}

#[test]
fn a_row_says_what_it_writes() {
    let page = DraftsPage::new(true, false, false);
    for view in [fixtures::page_view(&page.root), fixtures::browser_page_view(&page.root)] {
        assert!(skein_lib::bytes::find(&fixtures::text(view.tree()), b"writes away-mode.md").is_some());
    }
}

#[test]
fn a_row_says_which_goal_it_started() {
    use temper_client_domain::{Action, Address, pages::Act};
    let page = DraftsPage::new(true, false, true);
    for (mut view, href, address) in [
        (fixtures::page_view(&page.root), b"/tasks/42".as_slice(), Address::Task { task: DRAFT_GOAL }),
        (fixtures::browser_page_view(&page.root), b"/work/42".as_slice(), Address::Work { task: DRAFT_GOAL }),
    ] {
        let goal = fixtures::find(view.tree(), Role::Link, b"Keep working").unwrap();
        assert_eq!(crate::href(&mut view, goal, None).as_deref(), Some(href));
        assert_eq!(crate::act(&mut view, goal, skein_ui::Act::Press), Some(Action::Pages(Act::Go { address })));
        let mut print = skein_ui_text::Print::new(&fixtures::tree_limits()).unwrap();
        skein_ui_text::render(view.tree(), b"temper", None, &mut print);
        assert!(skein_lib::bytes::find(print.text.as_slice(), b"started goal").is_some());
        assert!(skein_lib::bytes::find(print.text.as_slice(), b"Keep working").is_some());
    }
}

#[test]
fn the_chats_filters_ignore_kind_seven_drafts() {
    for offered in [false, true] {
        let page = DraftsPage::new(offered, false, false);
        for (view, live) in [
            (fixtures::page_view(&page.root), b"Live".as_slice()),
            (fixtures::browser_page_view(&page.root), "Live · 2".as_bytes()),
        ] {
            assert!(fixtures::find(view.tree(), Role::Button, b"Drafts").is_none());
            for filter in [b"All".as_slice(), live, b"Closed"] {
                assert!(fixtures::find(view.tree(), Role::Button, filter).is_some());
            }
            assert_eq!(numbers(view.tree()).as_ref(), [TASK, 7, 8]);
        }
    }
}

#[test]
fn an_asking_chat_keeps_its_document_and_kind() {
    let page = DraftsPage::new(true, true, false);
    for (view, kind, browser) in [
        (fixtures::page_view(&page.root), "T9 · Ask temper".as_bytes(), false),
        (fixtures::browser_page_view(&page.root), b"Ask".as_slice(), true),
    ] {
        let mut asked = None;
        for (index, node) in view.tree().nodes().iter().enumerate() {
            if let Some(key) = node.key
                && key.a == TASK
                && node.styles.as_slice().contains(&crate::look::CHATS_ROW)
            {
                asked = Some(index);
                break;
            }
        }
        let index = asked.expect("asked chat");
        let text = fixtures::node_text(view.tree(), index);
        assert!(skein_lib::bytes::find(&text, kind).is_some());
        assert!(skein_lib::bytes::find(&text, b"writes away-mode.md").is_some());
        if browser {
            assert_eq!(
                view.tree().nodes()[index + 1].styles.as_slice(),
                [crate::look::FLIGHT_TAG, crate::look::FLIGHT_WAY_3]
            );
        }
    }
}

#[test]
fn behind_with_unanswered_reads_chats_claims_no_empty() {
    for selected in [ChatsFilter::All, ChatsFilter::Live, ChatsFilter::Closed] {
        let mut page = fixtures::ReadPage::new(temper_client_domain::Address::Chats { filter: selected });
        page.drop_inbox();
        for view in [fixtures::page_view(&page.root), fixtures::browser_page_view(&page.root)] {
            assert!(fixtures::find(view.tree(), Role::Status, b"Behind").is_some());
            assert!(fixtures::find(view.tree(), Role::Paragraph, b"None.").is_none());
        }
    }
}

#[test]
fn chats_rows_keep_delegates_but_no_spend_or_empty_detail_with_budgets_off() {
    let mut page = fixtures::ReadPage::new(temper_client_domain::Address::Chats { filter: ChatsFilter::All });
    let live = timed(9, 90, None);
    let mut ended = timed(8, 200, Some(40));
    ended.flags.retention = Retention::ForgottenOnceRead;
    page.live_chats(&[live]);
    page.closed(&[ended]);
    for budgets in [Budgets::On, Budgets::Off] {
        fixtures::set_budgets(&mut page.root, page.me.unwrap(), budgets);
        for view in [fixtures::page_view(&page.root), fixtures::browser_page_view(&page.root)] {
            let tree = view.tree();
            assert_eq!(numbers(tree).as_ref(), [9, 8]);
            let expected: &[&[u8]] = match budgets {
                Budgets::On => &["7 spent · 3 delegates".as_bytes(), b"7 spent"],
                Budgets::Off => &[b"3 delegates"],
            };
            let mut shown = List::uncapped();
            for (index, node) in tree.nodes().iter().enumerate() {
                if node.styles.as_slice().contains(&crate::look::DETAILS) {
                    shown.push(fixtures::node_text(tree, index)).unwrap();
                }
            }
            assert_eq!(shown.as_slice().len(), expected.len());
            for (said, expected) in shown.iter().zip(expected) {
                assert_eq!(said.as_ref(), *expected);
            }
        }
    }
}

#[test]
fn a_lost_closed_read_keeps_the_closed_rows() {
    let mut page = fixtures::ReadPage::new(temper_client_domain::Address::Chats { filter: ChatsFilter::All });
    let ended = timed(8, 0, Some(0));
    page.live_chats(&[]);
    page.closed(core::slice::from_ref(&ended));
    page.live_chats(&[]);
    let read = page.reads.last().unwrap().0;
    page.answer(read, ReadResult::None(ReadNone::Unreachable));
    for view in [fixtures::page_view(&page.root), fixtures::browser_page_view(&page.root)] {
        assert!(skein_lib::bytes::find(&fixtures::main_text(view.tree()), ended.chip.title.bytes()).is_some());
    }
}

#[test]
fn chats_empty_is_known_with_the_row_answers() {
    let mut page = fixtures::ReadPage::new(temper_client_domain::Address::Chats { filter: ChatsFilter::All });
    page.live_chats(&[]);
    page.closed(&[]);
    for (_, what) in &page.reads {
        if let Read::Notes { .. } = what {
            panic!("no notes read is needed for Chats");
        }
    }
    for view in [fixtures::page_view(&page.root), fixtures::browser_page_view(&page.root)] {
        assert!(fixtures::find(view.tree(), Role::Paragraph, b"None.").is_some());
    }
}

#[test]
fn chats_rows_cut_the_chat_and_linked_goal_titles_in_both_shells() {
    for (title, cut) in fixtures::row_titles() {
        let page = DraftsPage::named(true, false, true, Some(title));
        for words in [fixtures::words(), fixtures::browser_words()] {
            let browser = words.shell == crate::words::Shell::Browser;
            let mut view = fixtures::view_of(words);
            let tree = fixtures::build(&mut view, &page.root);
            let title_role = if browser { Role::Link } else { Role::Paragraph };
            assert!(fixtures::find(tree, title_role, cut).is_some());
            let goal = if browser {
                let mut goal = None;
                for node in tree.nodes() {
                    if node.role == Role::Link
                        && node.name.as_deref() == Some(cut)
                        && !node.styles.as_slice().contains(&crate::look::CHATS_LINE)
                    {
                        goal = Some(node.id);
                        break;
                    }
                }
                goal.expect("goal link")
            } else {
                fixtures::find(tree, Role::Link, cut).expect("cut goal link name")
            };
            assert_eq!(tree.nodes()[index_of(tree.nodes(), goal)].name.as_deref(), Some(cut));
            assert_eq!(skein_lib::bytes::count(&fixtures::text(tree), cut, 3), 2);
            if title != cut {
                assert!(skein_lib::bytes::find(&fixtures::text(tree), title).is_none());
            }
            let href = if browser { b"/work/42".as_slice() } else { b"/tasks/42".as_slice() };
            assert_eq!(crate::href(&mut view, goal, None).as_deref(), Some(href));
        }
    }
}
