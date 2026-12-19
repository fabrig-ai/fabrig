mod timeline;

use super::{
    fixtures as f,
    how::{children, styled, subtree},
};
use crate::look;

use jig_client::{Down, Readout, UnlinkedRequest, Up};
use skein_lib::{Env, Queue, Time, Token};
use skein_ui::{Node, Role, Run, Shortcut, State, Style, Tree};

use temper_client_domain::ChatsFilter;

use temper_client_domain::{Action, Address, Domain, Event, Place, PlaygroundAct, Request, Step, pages::Act};
use temper_client_protocol_wire::{self as wire, v1 as w};

pub(super) const HEAD: &[u8] = b"Playground: scripted model, in-memory forge. About the playground";
const ARRIVAL: &[u8] = b"This is the playground";
const CLOSE: &[u8] = b"Close playground guide";
const START_PAIR: &[u8] = b"Start Pair on a change";
const START_MILESTONE: &[u8] = b"Start Run a milestone";
const HOME: Address = Address::Home { project: f::PROJECT };

#[test]
fn suggestions_show_only_in_the_playground_project() {
    for (row, project, model, playground, shown) in [
        ("playground project", f::PROJECT, true, true, true),
        ("other project", f::SECOND_PROJECT, true, true, false),
        ("no playground", f::PROJECT, true, false, false),
    ] {
        let root = if playground {
            f::playground_root(Address::NewChat, project, model)
        } else {
            let mut root = f::chats_root();
            f::root_event(&mut root, Event::Went { place: Place::Address(Address::NewChat) });
            root
        };
        let view = f::page_view(&root);
        assert_eq!(f::find(view.tree(), Role::List, b"Suggested requests").is_some(), shown, "{row}");
        assert!(f::find(view.tree(), Role::Heading { level: 1 }, b"New chat").is_some(), "{row}");
        if shown {
            let mut heading = None;
            let mut suggestion = None;
            for (index, node) in view.tree().nodes().iter().enumerate() {
                if node.role == (Role::Heading { level: 1 }) {
                    heading = Some(index);
                }
                if node.role == Role::List && node.name.as_deref() == Some(b"Suggested requests") {
                    suggestion = Some(index);
                }
            }
            assert!(heading.unwrap() < suggestion.unwrap(), "{row}");
        }
    }
}

#[test]
fn suggestion_buttons_and_send_wait_for_a_suggestion_to_start() {
    for (row, pending) in [("ready", false), ("start pending", true)] {
        let mut root = f::playground_root(Address::NewChat, f::PROJECT, true);
        f::root_event(
            &mut root,
            Event::Act { action: Action::Pages(Act::ChatWords { words: b"My draft".as_slice().into() }) },
        );
        if pending {
            f::root_event(&mut root, Event::Act { action: Action::Pages(Act::Suggest { cue: 0 }) });
            assert!(root.pages().chats().unwrap().start.is_some());
        }
        let mut view = f::page_view(&root);
        let send = f::find(view.tree(), Role::Button, b"Send").expect("send button");
        assert_eq!(
            crate::act(&mut view, send, skein_ui::Act::Press),
            if pending { None } else { Some(Action::Pages(Act::StartChat)) },
            "{row}"
        );
        for (cue, name) in [(0, f::PLAYGROUND_CUE), (1, f::PLAYGROUND_OTHER_CUE)] {
            let button = f::find(view.tree(), Role::Button, name).expect("suggestion");
            let mut node = None;
            for candidate in view.tree().nodes() {
                if candidate.role == Role::Button && candidate.name.as_deref() == Some(name) {
                    node = Some(candidate);
                }
            }
            let node = node.expect("suggestion node");
            assert_eq!(node.states.as_slice().contains(&State::Disabled), pending, "{row}");
            assert_eq!(
                crate::act(&mut view, button, skein_ui::Act::Press),
                if pending { None } else { Some(Action::Pages(Act::Suggest { cue })) },
                "{row}"
            );
        }
    }
}

#[test]
fn the_playground_chooser_names_the_provider_and_model_but_keeps_the_configured_choice() {
    let mut root = f::playground_root(Address::NewChat, f::PROJECT, true);
    let mut view = f::page_view(&root);
    assert!(skein_lib::bytes::find(&f::text(view.tree()), b"Playground").is_some());
    assert!(f::find(view.tree(), Role::Button, crate::words::SCRIPTED_MODEL).is_none());
    let model = f::find(view.tree(), Role::Button, b"Scripted model").expect("scripted model");
    let action = crate::act(&mut view, model, skein_ui::Act::Press).expect("model choice");
    assert_eq!(
        action,
        Action::Pages(Act::Choice(temper_client_domain::pages::choice::Act::Model { index: 0, account: None }))
    );
    f::root_event(&mut root, Event::Act { action });
    assert_eq!(
        root.pages()
            .choice()
            .chosen(temper_client_domain::pages::accounts::current_me(root.client()).unwrap())
            .unwrap()
            .main
            .as_ref()
            .unwrap()
            .model
            .bytes(),
        crate::words::SCRIPTED_MODEL
    );
}

#[test]
fn the_playground_account_is_in_its_own_folded_section() {
    // The fixture supplies no provider name and an old display name: the playground's
    // public provider number alone identifies the playground's account.
    let root = f::playground_root(Address::Accounts, f::PROJECT, true);
    let view = f::page_view(&root);
    let nodes = view.tree().nodes();
    let mut counted = false;
    for node in nodes {
        if node.role == (Role::Heading { level: 2 }) && node.name.as_deref() == Some("Your accounts · 0".as_bytes()) {
            counted = true;
        }
    }
    assert!(counted);
    assert!(f::find(view.tree(), Role::Paragraph, b"No model of yours yet.").is_some());
    assert!(
        f::find(view.tree(), Role::Disclosure, "Scripted model · the playground’s · held by the deployment".as_bytes())
            .is_some()
    );
}

#[test]
fn the_accounts_banner_is_hidden_on_every_page_while_the_playground_runs() {
    for (address, project, leaving) in [
        (Address::Chats { filter: ChatsFilter::All }, f::PROJECT, false),
        (Address::Chat { task: 1 }, f::PROJECT, false),
        (Address::Chats { filter: ChatsFilter::All }, f::SECOND_PROJECT, false),
        (Address::Chat { task: 1 }, f::SECOND_PROJECT, false),
        (Address::Chats { filter: ChatsFilter::All }, f::PROJECT, true),
        (Address::Chat { task: 1 }, f::PROJECT, true),
    ] {
        let (mut root, _, _, _, watch) =
            f::root_at_with_playground(address, &f::domain_limits(), b"Shop", Some((f::PROJECT, true)));
        let mut doc = temper_client_domain::pages::accounts::document(root.client()).unwrap().clone();
        doc.usable = false;
        f::root_event(
            &mut root,
            Event::Client {
                event: jig_client::Event::Up {
                    up: Up::Watched {
                        watch: watch.unwrap(),
                        event: jig_client::contract::WatchEvent::Delivered(jig_client::contract::Delivery::Accounts(
                            Box::new(doc),
                        )),
                    },
                },
            },
        );
        f::root_event(&mut root, Event::Act { action: Action::Pages(Act::Project { project }) });
        if leaving {
            f::root_event(
                &mut root,
                Event::Act { action: Action::Forge(temper_client_domain::forge::Act::EndPlayground) },
            );
        }
        let view = f::browser_page_view(&root);
        assert!(f::find(view.tree(), Role::Region, b"LLM account").is_none());
        assert_eq!(panel_node(view.tree()).is_some(), project == f::PROJECT);
    }
}

fn step(root: &mut Domain, event: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    let env = Env { now: Time::ZERO, wall: f::NOW, limits: f::domain_limits() };
    temper_client_domain::step(root, &env, event, &mut out);
    out
}

fn up(root: &mut Domain, up: Up) -> Queue<Request> {
    step(root, Event::Client { event: jig_client::Event::Up { up } })
}

#[expect(clippy::disallowed_methods, reason = "the fixture locates the styled panel in the semantic tree")]
fn panel_node(tree: &Tree) -> Option<&Node> {
    tree.nodes().iter().find(|node| node.styles.as_slice().contains(&look::PLAYGROUND_PANEL))
}

fn button(view: &mut crate::View, name: &[u8]) -> Action {
    let node = f::find(view.tree(), Role::Button, name).expect("named guide control");
    crate::act(view, node, skein_ui::Act::Press).expect("guide control has a client act")
}

#[expect(clippy::disallowed_methods, reason = "the dialog assertion checks ordered descendants")]
fn assert_guide(view: &crate::View, title: &[u8]) {
    use crate::look::PLAYGROUND_GUIDE;
    let tree = view.tree();
    assert_eq!(skein_ui::outline::check(tree), None);
    let dialog = f::find(tree, Role::Dialog, title).and_then(|id| tree.find(id)).expect("named dialog");
    assert!(dialog.styles.as_slice().contains(&PLAYGROUND_GUIDE));
    assert!(dialog.states.as_slice().contains(&State::FoldsAway));
    let at = tree.nodes().iter().position(|node| node.id == dialog.id).unwrap();
    let end = at.checked_add(usize::try_from(dialog.size).unwrap()).unwrap();
    let mut contents = tree.nodes()[at.checked_add(1).unwrap()..end].iter();
    let first = contents.next().unwrap();
    assert_eq!(dialog.focus, None, "the dialog takes its own opening focus");
    assert_eq!(first.role, Role::Button, "Tab from the dialog reaches Close first");
    assert_eq!(first.name.as_deref(), Some(CLOSE));
    assert_eq!(first.shortcut, Some(Shortcut::ESCAPE), "native cancel uses the Close binding");
    assert!(contents.any(|node| node.role == (Role::Heading { level: 2 }) && node.name.as_deref() == Some(title)));
}

fn assert_arrival_order(tree: &Tree, tours: bool, refused: bool) {
    let mut nodes = children(styled(tree, look::PLAYGROUND_GUIDE)).into_iter();
    assert_part(nodes.next(), Role::Button, &[look::PLAYGROUND_CLOSE]);
    assert_part(nodes.next(), Role::Slot, &[look::PLAYGROUND_HEAD]);
    if tours {
        assert_part(nodes.next(), Role::Paragraph, &[look::PLAYGROUND_LABEL]);
        assert_part(nodes.next(), Role::List, &[look::PLAYGROUND_TOURS]);
    }
    if refused {
        assert_part(nodes.next(), Role::Status, &[]);
    }
    assert_part(nodes.next(), Role::Paragraph, &[look::PLAYGROUND_TERMINAL]);
    assert_part(nodes.next(), Role::Slot, &[look::PLAYGROUND_FOOT]);
    assert!(nodes.next().is_none());
}

fn assert_part(node: Option<&Node>, role: Role, styles: &[Style]) {
    let node = node.expect("next part of the guide");
    assert_eq!(node.role, role);
    assert_eq!(node.styles.as_slice(), styles);
}

fn assert_card(
    tree: &Tree,
    item: &Node,
    tint: Style,
    start: Option<&[u8]>,
    title: &[u8],
    length: &[u8],
) -> skein_ui::NodeId {
    assert_eq!(item.role, Role::Item);
    let cards = children(subtree(tree, item));
    let [card] = cards.as_slice() else { panic!("one card per item") };
    if let Some(name) = start {
        assert_eq!(card.role, Role::Button);
        assert_eq!(card.name.as_deref(), Some(name));
        assert_eq!(card.styles.as_slice(), [tint]);
        assert!(!card.states.as_slice().contains(&State::Disabled));
    } else {
        assert_eq!(card.role, Role::Slot);
        assert!(card.binding.is_none());
        assert_eq!(card.styles.as_slice(), [look::PLAYGROUND_CARD_STARTED, tint]);
    }
    let contents = children(subtree(tree, card));
    let [icon, shown_title, shown_length] = contents.as_slice() else { panic!("icon, title and length") };
    assert_eq!(icon.role, Role::Text);
    assert_eq!(icon.styles.as_slice(), [look::PLAYGROUND_CARD_ICON]);
    assert!(icon.name.is_none() && icon.text.is_empty() && icon.size == 1);
    for (node, style, value) in
        [(shown_title, look::PLAYGROUND_CARD_TITLE, title), (shown_length, look::PLAYGROUND_CARD_LENGTH, length)]
    {
        assert_eq!(node.role, Role::Text);
        assert_eq!(node.styles.as_slice(), [style]);
        assert_eq!(node.text.len(), 1);
        assert_eq!(node.text.as_slice()[0].text.as_ref(), value);
    }
    card.id
}

fn toured() -> (Domain, Token) {
    let (mut root, _, _, _, _, forges) = f::root_at_with_forges(
        HOME,
        &f::domain_limits(),
        b"Whiteboard",
        None,
        None,
        Some(skein_lib::List::with_capacity(0)),
    );
    let forges = forges.unwrap();
    f::playground::refresh(&mut root, &f::domain_limits(), forges, 1, &f::playground::answer(None, false));
    (root, forges)
}

#[test]
fn arriving_home_auto_opens_the_arrival_layout_and_its_acts() {
    let mut root = f::welcome_root(Step::Welcome, false);
    let attempt = f::playground_start_attempt(&mut root);
    let read = f::playground_start_after_restart(&mut root, attempt).expect("running read");
    let answer = f::playground::answer(None, false);
    let arrived = up(
        &mut root,
        Up::ReadDone {
            read,
            result: Readout::Family { family: wire::FORGE, record: Some(wire::playground_answer(&answer)) },
        },
    );
    let mut home = false;
    for request in &arrived {
        if let Request::Show { address, .. } = request {
            home |= *address == HOME;
        }
    }
    assert!(home);
    f::root_event(&mut root, Event::Went { place: Place::Address(HOME) });
    let mut view = f::browser_page_view(&root);
    assert_guide(&view, ARRIVAL);
    let tree = view.tree();
    assert_arrival_order(tree, true, false);
    let head = children(styled(tree, look::PLAYGROUND_HEAD));
    let [mark, heading, intro] = head.as_slice() else { panic!("arrival head") };
    assert_eq!(mark.role, Role::Text);
    assert_eq!(mark.styles.as_slice(), [look::PLAYGROUND_MARK]);
    assert!(mark.name.is_none() && mark.text.is_empty() && mark.size == 1);
    assert_eq!(heading.role, Role::Heading { level: 2 });
    assert_eq!(heading.name.as_deref(), Some(ARRIVAL));
    assert_eq!(intro.role, Role::Paragraph);
    assert_eq!(
        intro.name.as_deref(),
        Some(b"A scripted model and an in-memory forge are used as backends. Nothing here is real work.".as_slice()),
    );
    assert_eq!(f::nodes_text(styled(tree, look::PLAYGROUND_LABEL)).as_ref(), b"Take a tour");
    let list = styled(tree, look::PLAYGROUND_TOURS);
    assert_eq!(list[0].name.as_deref(), Some(b"Tours".as_slice()));
    let items = children(list);
    let [pair, milestone] = items.as_slice() else { panic!("two tours in read order") };
    assert_card(
        tree,
        pair,
        look::PLAYGROUND_CARD_PAIR,
        Some(START_PAIR),
        f::playground::PAIR_TITLE,
        b"About two minutes",
    );
    assert_card(
        tree,
        milestone,
        look::PLAYGROUND_CARD_MILESTONE,
        Some(START_MILESTONE),
        f::playground::MILESTONE_TITLE,
        b"About three minutes",
    );
    let terminal = styled(tree, look::PLAYGROUND_TERMINAL);
    let line = b"All of this is in your terminal too: run temper.";
    assert_eq!(terminal[0].name.as_deref(), Some(line.as_slice()));
    assert_eq!(f::nodes_text(terminal).as_ref(), line);
    let runs = terminal[1].text.as_slice();
    assert_eq!(runs[1].run, Run::Code);
    assert_eq!(runs[1].text.as_ref(), b"temper");
    let foot = children(styled(tree, look::PLAYGROUND_FOOT));
    let [start_over, set_up] = foot.as_slice() else { panic!("two foot buttons") };
    assert_eq!((start_over.role, start_over.name.as_deref()), (Role::Button, Some(b"Start over".as_slice())));
    assert_eq!(start_over.styles.as_slice(), [look::PLAYGROUND_QUIET]);
    assert_eq!((set_up.role, set_up.name.as_deref()), (Role::Button, Some(b"Exit playground".as_slice())));
    assert!(set_up.styles.is_empty());
    for (label, action) in [
        (HEAD, Action::Playground(PlaygroundAct::OpenGuide)),
        (CLOSE, Action::Playground(PlaygroundAct::CloseGuide)),
        (START_PAIR, Action::Playground(PlaygroundAct::SelectTour { name: f::playground::PAIR.into() })),
        (START_MILESTONE, Action::Playground(PlaygroundAct::SelectTour { name: f::playground::MILESTONE.into() })),
        (b"Start over", Action::Playground(PlaygroundAct::StartOver)),
        (b"Exit playground", Action::Forge(temper_client_domain::forge::Act::EndPlayground)),
    ] {
        assert_eq!(button(&mut view, label), action);
    }
    let rail = f::find(view.tree(), Role::Link, b"Exit playground").unwrap();
    assert_eq!(
        crate::act(&mut view, rail, skein_ui::Act::Press),
        Some(Action::Forge(temper_client_domain::forge::Act::EndPlayground))
    );

    let mut hosted = f::view_of(f::browser_words());
    hosted.standalone_playground();
    f::build(&mut hosted, &root);
    let tree = hosted.tree();
    assert!(f::find(tree, Role::Button, b"Exit playground").is_none());
    for style in [look::PLAYGROUND_FOOT, look::PLAYGROUND_PANEL_ACTS] {
        let controls = children(styled(tree, style));
        let [start_over] = controls.as_slice() else { panic!("standalone foot has only Start over") };
        assert_eq!((start_over.role, start_over.name.as_deref()), (Role::Button, Some(b"Start over".as_slice())));
    }
}

#[test]
fn the_arrival_keeps_a_started_card_and_uses_pair_tint_for_another_name() {
    let (mut root, forges) = toured();
    let mut answer = f::playground::answer(None, true);
    let review = answer.tours.get_mut(0).expect("first tour");
    review.name = b"review".as_slice().into();
    review.title = b"Review the change".as_slice().into();
    f::playground::refresh(&mut root, &f::domain_limits(), forges, 2, &answer);
    let mut view = f::browser_page_view(&root);
    let tree = view.tree();
    let items = children(styled(tree, look::PLAYGROUND_TOURS));
    let [review, milestone] = items.as_slice() else { panic!("both cards stay visible") };
    assert_card(
        tree,
        review,
        look::PLAYGROUND_CARD_PAIR,
        Some(b"Start Review the change"),
        b"Review the change",
        b"About two minutes",
    );
    let started = assert_card(
        tree,
        milestone,
        look::PLAYGROUND_CARD_MILESTONE,
        None,
        f::playground::MILESTONE_TITLE,
        b"About three minutes",
    );
    assert_eq!(crate::act(&mut view, started, skein_ui::Act::Press), None);
    assert_eq!(
        button(&mut view, b"Start Review the change"),
        Action::Playground(PlaygroundAct::SelectTour { name: b"review".as_slice().into() }),
    );
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test checks sibling order in the semantic tree")]
fn the_browser_panel_is_scoped_to_the_live_playground_project() {
    let (mut root, _) = toured();
    let mut view = f::view_of(f::browser_words());
    for (address, on_project) in [
        (HOME, true),
        (Address::Goals { project: f::PROJECT, filter: temper_client_domain::GoalsFilter::All }, true),
        (Address::Forges, true),
        (Address::Accounts, true),
        (Address::Chats { filter: ChatsFilter::All }, true),
        (Address::Home { project: f::SECOND_PROJECT }, false),
    ] {
        f::root_event(&mut root, Event::Went { place: Place::Address(address) });
        let tree = f::build(&mut view, &root);
        assert_eq!(panel_node(tree).is_some(), on_project, "{:?}", root.pages().address());
        assert_eq!(f::find(tree, Role::Button, HEAD).is_some(), on_project);
        assert_eq!(f::find(tree, Role::Dialog, ARRIVAL).is_some(), on_project);
        if let Some(panel) = panel_node(tree) {
            assert_eq!(panel.role, Role::Complementary);
            let root_children = children(tree.nodes());
            assert!(root_children.iter().any(|node| node.id == panel.id));
            let main = root_children.iter().position(|node| node.role == Role::Main).unwrap();
            let panel = root_children.iter().position(|node| node.id == panel.id).unwrap();
            let guide = root_children.iter().position(|node| node.role == Role::Dialog).unwrap();
            assert!(main < panel && panel < guide);
        }
    }
    f::root_event(&mut root, Event::Went { place: Place::Address(HOME) });
    up(&mut root, Up::SignedOut);
    let tree = f::build(&mut view, &root);
    assert!(panel_node(tree).is_none());
    assert!(f::find(tree, Role::Dialog, ARRIVAL).is_none());
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test checks the leaving panel subtree")]
fn the_tourless_guide_reopens_from_the_panel_and_leaving_has_no_button() {
    let mut root = f::playground_root(HOME, f::PROJECT, true);
    let mut view = f::browser_page_view(&root);
    assert_guide(&view, ARRIVAL);
    assert_arrival_order(view.tree(), false, false);
    let action = button(&mut view, CLOSE);
    f::root_event(&mut root, Event::Act { action });
    f::build(&mut view, &root);
    assert!(f::find(view.tree(), Role::Dialog, ARRIVAL).is_none());
    let action = button(&mut view, HEAD);
    f::root_event(&mut root, Event::Act { action });
    f::build(&mut view, &root);
    assert_guide(&view, ARRIVAL);
    let action = button(&mut view, b"Exit playground");
    f::root_event(&mut root, Event::Act { action });
    let tree = f::build(&mut view, &root);
    let panel = panel_node(tree).expect("leaving panel");
    let panel = subtree(tree, panel);
    assert!(panel.iter().all(|node| node.binding.is_none() && node.link.is_none()));
    assert!(panel.iter().any(|node| node.states.as_slice().contains(&State::Inert)));
    assert!(f::find(tree, Role::Status, "Leaving the playground…".as_bytes()).is_some());
    let head = f::find(tree, Role::Button, HEAD).unwrap();
    assert_eq!(crate::act(&mut view, head, skein_ui::Act::Press), None);
    let tree = view.tree();
    assert!(f::find(tree, Role::Dialog, ARRIVAL).is_none());
    assert!(f::find(tree, Role::Link, b"Exit playground").is_none());
}

#[test]
fn a_refused_tour_leaves_the_guide_with_a_quiet_reason() {
    let (mut root, _) = toured();
    let mut view = f::browser_page_view(&root);
    let mut attempt = None;
    let action = button(&mut view, b"Send it in a new chat");
    for event in [Event::Act { action }, Event::Client { event: jig_client::Event::Stored }] {
        for request in &step(&mut root, event) {
            if let Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Send { attempt: sent, request: jig_client::Ask::Family { record, .. }, .. },
                    },
            } = request
                && wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request
                    == w::Request::StartTour(w::StartTour { project: f::PROJECT, name: f::playground::PAIR.into() })
            {
                assert!(attempt.replace(*sent).is_none());
            }
        }
    }
    up(
        &mut root,
        Up::Answer {
            attempt: attempt.expect("keyed tour send"),
            envelope: skein_lib::RequestEnvelope::Final,
            why: None,
            answer: Some(jig_client::Answered::Family(jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::answer(&w::Answer { outcome: w::Outcome::TourRefused }),
            })),
        },
    );
    f::build(&mut view, &root);
    assert_guide(&view, ARRIVAL);
    assert_arrival_order(view.tree(), true, true);
    assert!(
        f::find(view.tree(), Role::Status, "That tour couldn’t be started. You can still look around.".as_bytes())
            .is_some()
    );
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test reads the panel's subtree and names a missing button"
)]
fn a_running_playground_offers_a_way_out_and_nothing_to_add_on_each_page() {
    for address in [Address::Forges, Address::Accounts, Address::Chats { filter: ChatsFilter::All }] {
        let root = f::playground_root(address.clone(), f::PROJECT, true);
        assert!(root.forge().playground_running(), "the shared read says running");
        let view = f::browser_page_view(&root);
        let tree = view.tree();
        let panel = subtree(tree, panel_node(tree).expect("the browser's Playground panel"));
        for name in [HEAD, b"Exit playground".as_slice()] {
            assert!(
                panel.iter().any(|node| node.role == Role::Button && node.name.as_deref() == Some(name)),
                "{address:?}: missing panel button {}",
                String::from_utf8_lossy(name)
            );
        }
        assert!(
            f::find(tree, Role::Link, b"Exit playground").is_some(),
            "{address:?}: the rail also provides a way out"
        );
        for name in
            [b"Connect a forge".as_slice(), b"+ Connect a forge", b"Connect GitHub", b"Add key", b"Add an account"]
        {
            for role in [Role::Button, Role::Link] {
                assert!(
                    f::find(tree, role, name).is_none(),
                    "{address:?}: playground offers {}",
                    String::from_utf8_lossy(name)
                );
            }
        }
    }
}
