//! The request's Ask temper page in both shells (temper/docs/design/client/pages/README.md).
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary tests compare semantic subtrees and terminal text"
)]
use super::fixtures as f;
use crate::look;
use jig_client::contract as c;
use skein_ui::{Act, Node, Role, State, Style, Tree};
use temper_client_domain::{
    self as d, Address,
    pages::{self, chats::Question},
};

const ENTRY: &[u8] = b"Ask temper, or tell it how you work";
const LINE: &str = "Ask how temper works, or tell it how to set itself up for fabrig.";
const EXPLAIN: &[u8] = b"How does temper work?";
const CONFIGURE: &[u8] = b"What can I configure here?";
const QUESTIONS: [(Question, &[u8]); 2] = [(Question::Explain, EXPLAIN), (Question::Configure, CONFIGURE)];
const DRAFT: &[u8] = b"My way of working";
const UNKNOWN: u32 = 99;
use jig_client::{Down, Up};
use skein_lib::{List, Queue, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};

fn root() -> d::Domain {
    f::playground_root(Address::Ask { project: f::PROJECT }, f::PROJECT, true)
}
fn input(root: &mut d::Domain, act: pages::Act) {
    f::root_event(root, d::Event::Act { action: d::Action::Pages(act) });
}
fn named<'a>(tree: &'a Tree, role: Role, name: &[u8]) -> &'a Node {
    tree.nodes().iter().find(|n| n.role == role && n.name.as_deref() == Some(name)).expect("named node")
}
fn styled(tree: &Tree, style: Style) -> &[Node] {
    let at = tree.nodes().iter().position(|n| n.styles.as_slice().contains(&style)).expect("styled node");
    let end = at.checked_add(usize::try_from(tree.nodes()[at].size).unwrap()).unwrap();
    &tree.nodes()[at..end]
}
fn children(nodes: &[Node]) -> Vec<&Node> {
    let mut out = Vec::new();
    let mut at = 1_usize;
    while at < nodes.len() {
        out.push(&nodes[at]);
        at = at.checked_add(usize::try_from(nodes[at].size).unwrap()).unwrap();
    }
    out
}
fn parts(tree: &Tree, style: Style) -> Vec<(Role, Vec<Style>)> {
    children(styled(tree, style)).into_iter().map(|n| (n.role, n.styles.as_slice().to_vec())).collect()
}
fn print(view: &crate::View) -> skein_ui_text::Print {
    let mut out = skein_ui_text::Print::new(&view.limits().tree).unwrap();
    skein_ui_text::render(view.tree(), b"temper", None, &mut out);
    out
}
fn disabled(node: &Node) -> bool {
    node.states.as_slice().contains(&State::Disabled)
}

fn subtree<'a>(tree: &'a Tree, node: &Node) -> &'a [Node] {
    let at = tree.nodes().iter().position(|n| n.id == node.id).unwrap();
    let end = at.checked_add(usize::try_from(node.size).unwrap()).unwrap();
    &tree.nodes()[at..end]
}
fn leaves(tree: &Tree, node: &Node) -> Vec<Vec<u8>> {
    children(subtree(tree, node))
        .iter()
        .map(|n| {
            assert_eq!(n.role, Role::Text);
            n.text.iter().flat_map(|run| run.text.iter().copied()).collect()
        })
        .collect()
}

struct Ways {
    root: d::Domain,
    watch: Token,
}
fn event(root: &mut d::Domain, event: d::Event) -> Queue<d::Request> {
    let mut out = Queue::uncapped();
    d::step(
        root,
        &skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits: f::domain_limits() },
        event,
        &mut out,
    );
    out
}
fn up(root: &mut d::Domain, up: Up) -> Queue<d::Request> {
    event(root, d::Event::Client { event: jig_client::Event::Up { up } })
}
fn loading_fixture(project_name: &[u8]) -> Ways {
    let (mut root, me, _, _, _, _, _, _) = f::root_at_with_values(
        Address::Team { project: f::PROJECT, role: None },
        &f::domain_limits(),
        project_name,
        None,
        None,
        None,
        Some(&[]),
        false,
    );
    let asking = f::asking_me(root.pages().me(root.client()).unwrap().clone());
    f::deliver_me(&mut root, me, asking);
    up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
    let out = event(&mut root, d::Event::Went { place: d::Place::Address(Address::Ask { project: f::PROJECT }) });
    let wanted = pages::project_ways::watch(f::PROJECT, &f::domain_limits().forge).unwrap();
    let watch = out
        .iter()
        .find_map(|r| {
            if let d::Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
            } = r
                && *subject == wanted
            {
                Some(*watch)
            } else {
                None
            }
        })
        .expect("ways watch");
    Ways { root, watch }
}
fn show(f: &mut Ways, panel: &w::WaysPanel) {
    up(
        &mut f.root,
        Up::FamilyDelivered {
            watch: f.watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::ways_panel(panel),
            },
            digest: [0; 32],
        },
    );
}
#[test]
fn requested_opening_keeps_order_roles_and_tokens() {
    let f = loading_fixture(b"fabrig");
    let view = f::browser_page_view(&f.root);
    let tree = view.tree();
    assert_eq!(
        parts(tree, look::STARTER),
        [(Role::Paragraph, vec![look::ASK_LINE]), (Role::List, vec![look::ASK_CARDS])]
    );
    let line = &styled(tree, look::ASK_LINE)[0];
    assert_eq!(line.name.as_deref(), Some(LINE.as_bytes()));
    assert_eq!(leaves(tree, line), [LINE.as_bytes()]);
    let cards = styled(tree, look::ASK_CARDS);
    assert_eq!(cards[0].name.as_deref(), Some(b"Suggested questions".as_slice()));
    let items = children(cards);
    let expected = [
        (
            look::ASK_EXPLAIN,
            EXPLAIN,
            b"Its path from your ask to main, briefly.".as_slice(),
            b"Sends: Briefly, how does temper work, from my ask to main?".as_slice(),
        ),
        (
            look::ASK_CONFIGURE,
            CONFIGURE,
            b"What temper changes for you, and what lives in .temper/.",
            b"Sends: What can I configure through you, and what is set in fabrig's .temper/ files instead?",
        ),
    ];
    assert_eq!(items.len(), expected.len());
    for (item, (style, question, detail, hint)) in items.into_iter().zip(expected) {
        assert_eq!(item.role, Role::Item);
        let buttons = children(subtree(tree, item));
        assert_eq!(buttons.len(), 1);
        let button = buttons[0];
        assert_eq!(button.role, Role::Button);
        assert_eq!(button.styles.as_slice(), &[style]);
        assert_eq!(button.name.as_deref(), Some(question));
        assert_eq!(button.hint.as_deref(), Some(hint));
        assert_eq!(parts(tree, style), [look::ASK_ICON, look::ASK_Q, look::ASK_D].map(|s| (Role::Text, vec![s])));
        assert_eq!(leaves(tree, button), [b"".as_slice(), question, detail]);
    }
}

#[test]
fn opening_does_not_draw_the_ways_in_any_watch_state() {
    enum Read {
        Loading,
        Shown,
        Oversized,
        Ended,
    }
    let mut f = loading_fixture(b"fabrig");
    for state in [Read::Loading, Read::Shown, Read::Oversized, Read::Ended] {
        match state {
            Read::Loading => {
                assert_eq!(f.root.pages().project_ways().unwrap().state(), &pages::project_ways::State::Loading);
            }
            Read::Shown => {
                show(
                    &mut f,
                    &w::WaysPanel {
                        rules: w::PathRules { rows: List::with_capacity(0), note: Box::new([]) },
                        project: f::PROJECT,
                        own: w::BranchPath {
                            branch: b"main".as_slice().into(),
                            repository: None,
                            stops: List::with_capacity(0),
                            gathered: None,
                        },
                        may_change: false,
                        files: List::with_capacity(0),
                        offered: List::with_capacity(0),
                        gallery: List::with_capacity(0),
                        writing: None,
                        own_ways: false,
                        written_default: None,
                        classes: None,
                        stock: None,
                    },
                );
                assert!(f.root.pages().project_ways().unwrap().path().is_some());
            }
            Read::Oversized => {
                up(
                    &mut f.root,
                    Up::Watched {
                        watch: f.watch,
                        event: c::WatchEvent::TooLarge {
                            refused: jig_client::TooLarge { field: "Owned.record", bound: 4096 },
                            digest: Some([1; 32]),
                        },
                    },
                );
                assert!(f.root.pages().project_ways().unwrap().too_large(f.root.client()).is_some());
            }
            Read::Ended => {
                up(&mut f.root, Up::WatchEnded { watch: f.watch, end: c::WatchEnd::SubjectEnded });
                assert_eq!(f.root.pages().project_ways().unwrap().state(), &pages::project_ways::State::Ended);
            }
        }
        for view in [f::page_view(&f.root), f::browser_page_view(&f.root)] {
            let tree = view.tree();
            assert_eq!(leaves(tree, &styled(tree, look::ASK_LINE)[0]), [LINE.as_bytes()]);
            assert!(tree.nodes().iter().all(|n| n.role != Role::Region || n.name.as_deref() != Some(b"How work runs")));
            for style in tree.nodes().iter().flat_map(|node| node.styles.iter()) {
                let Some(name) = look::NAMES.style(*style) else { continue };
                assert!(
                    ![b"temper-starter-lede".as_slice(), b"temper-starter-ways", b"temper-ways", b"temper-way"]
                        .contains(&name)
                );
                assert!(!name.starts_with(b"temper-way-") && !name.starts_with(b"temper-ways-"));
            }
            let text = f::text(tree);
            let text = String::from_utf8_lossy(&text);
            assert!(!text.contains("The ways can't be read now.") && !text.contains("too large to read"));
            named(tree, Role::TextArea, ENTRY);
        }
    }
}

#[test]
fn questions_follow_chat_readiness_not_composer_words() {
    let mut root = root();
    for words in [b"".as_slice(), DRAFT, &[b'x'; 1024]] {
        input(&mut root, pages::Act::ChatWords { words: words.into() });
        for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
            for (question, label) in QUESTIONS {
                let button = named(view.tree(), Role::Button, label);
                assert!(!disabled(button));
                let id = button.id;
                assert_eq!(
                    crate::act(&mut view, id, Act::Press),
                    Some(d::Action::Pages(pages::Act::AskQuestion(question)))
                );
            }
        }
    }
    input(&mut root, pages::Act::AskQuestion(Question::Explain));
    assert!(root.pages().chats().unwrap().start.is_some());
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        for (_, label) in QUESTIONS {
            let button = named(view.tree(), Role::Button, label);
            assert!(disabled(button));
            let id = button.id;
            assert_eq!(crate::act(&mut view, id, Act::Press), None);
        }
    }
}

#[test]
fn terminal_prints_line_then_two_pickable_questions_then_the_composer() {
    let f = loading_fixture(b"fabrig");
    let mut view = f::page_view(&f.root);
    let out = print(&view);
    let text = String::from_utf8_lossy(out.text.as_slice());
    let mut rest = text.as_ref();
    for word in [LINE.as_bytes(), EXPLAIN, CONFIGURE, ENTRY, b"Send"] {
        let word = core::str::from_utf8(word).unwrap();
        let at = rest.find(word).unwrap_or_else(|| panic!("missing or out of order {word}: {text}"));
        rest = &rest[at + word.len()..];
    }
    assert!(!text.contains("Its path from your ask to main, briefly."), "{text}");
    assert!(!text.contains("What temper changes for you"), "{text}");
    for (question, label) in QUESTIONS {
        let id = named(view.tree(), Role::Button, label).id;
        assert!(out.numbers.as_slice().contains(&id));
        assert_eq!(crate::act(&mut view, id, Act::Press), Some(d::Action::Pages(pages::Act::AskQuestion(question))));
    }
}

#[test]
fn a_long_project_name_is_whole_in_both_line_and_configure_hint() {
    let project = "A".repeat(60);
    let (mut root, watch, _, _, _) =
        f::root_at_full(Address::Ask { project: f::PROJECT }, &f::domain_limits(), b"fabrig");
    let mut me = f::asking_me(root.pages().me(root.client()).unwrap().clone());
    me.projects.get_mut(0).expect("project").name =
        c::DocumentText::complete(c::Text::new(project.as_bytes().into(), 60).expect("project name fits"));
    f::deliver_me(&mut root, watch, me);
    let view = f::browser_page_view(&root);
    let tree = view.tree();
    let line = format!("Ask how temper works, or tell it how to set itself up for {project}.");
    let hint =
        format!("Sends: What can I configure through you, and what is set in {project}'s .temper/ files instead?");
    assert_eq!(leaves(tree, &styled(tree, look::ASK_LINE)[0]), [line.as_bytes()]);
    assert_eq!(named(tree, Role::Button, CONFIGURE).hint.as_deref(), Some(hint.as_bytes()));
}

#[test]
fn asking_composer_uses_the_message_bound_for_send_and_enter() {
    let mut f = loading_fixture(b"Shop");
    let bound = usize::try_from(f.root.pages().me(f.root.client()).unwrap().words_bytes).unwrap();
    let mut limits = f::domain_limits();
    limits.client.domain.long_text = 10_000;
    for browser in [false, true] {
        let words = if browser { f::browser_words() } else { f::words() };
        let envelope = crate::Limits::of(&limits, &words).unwrap();
        let mut view = crate::View::new(&envelope, &limits, words, f::FORGE);
        for length in [257, bound, bound + 1, 10_001, 257] {
            let words = vec![b'a'; length].into_boxed_slice();
            d::step(
                &mut f.root,
                &skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits },
                d::Event::Act { action: d::Action::Pages(pages::Act::ChatWords { words: words.clone() }) },
                &mut Queue::uncapped(),
            );
            f::build(&mut view, &f.root);
            let entry = named(view.tree(), Role::TextArea, ENTRY);
            assert_eq!(entry.value.as_ref().unwrap().text.as_ref(), &words[..length.min(10_000)]);
            assert_eq!(entry.states.as_slice().contains(&State::SubmitsOnEnter), length <= bound);
            let entry = entry.id;
            let send = named(view.tree(), Role::Button, b"Send");
            assert_eq!(disabled(send), length > bound);
            let send = send.id;
            let expected = (length <= bound).then_some(d::Action::Pages(pages::Act::StartChat));
            assert_eq!(crate::act(&mut view, entry, Act::Submit), expected);
            assert_eq!(crate::act(&mut view, send, Act::Press), expected);
            let line = format!(
                "That's {} character{} over what one message holds.",
                String::from_utf8_lossy(&crate::words::grouped(u64::try_from(length.saturating_sub(bound)).unwrap())),
                if length == bound + 1 { "" } else { "s" }
            );
            if length > bound {
                named(view.tree(), Role::Status, line.as_bytes());
            } else {
                assert!(!String::from_utf8_lossy(&f::text(view.tree())).contains("over what one message holds"));
            }
        }
    }
}

#[test]
fn pending_start_disables_send_and_keeps_words() {
    let mut root = root();
    input(&mut root, pages::Act::ChatWords { words: DRAFT.into() });
    input(&mut root, pages::Act::StartChat);
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        let send = named(view.tree(), Role::Button, b"Send");
        assert!(disabled(send));
        let id = send.id;
        assert_eq!(crate::act(&mut view, id, Act::Press), None);
        let entry = named(view.tree(), Role::TextArea, ENTRY);
        assert_eq!(entry.value.as_ref().unwrap().text.as_ref(), DRAFT);
        let id = entry.id;
        assert_eq!(crate::act(&mut view, id, Act::Submit), None);
    }
}

#[test]
fn empty_composer_is_focused_with_send_disabled() {
    let root = root();
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        let entry = named(view.tree(), Role::TextArea, ENTRY);
        assert_eq!(entry.placeholder.as_deref(), Some(ENTRY));
        assert_eq!(entry.focus, Some(0));
        assert_eq!(entry.value.as_ref().unwrap().text.as_ref(), b"");
        assert!(entry.states.as_slice().contains(&State::SubmitsOnEnter));
        let send = named(view.tree(), Role::Button, b"Send");
        assert!(disabled(send));
        let id = send.id;
        assert_eq!(crate::act(&mut view, id, Act::Press), None);
    }
}

#[test]
fn refused_start_keeps_words_and_puts_refusal_under_composer() {
    for start in [
        pages::Act::StartChat,
        pages::Act::AskQuestion(Question::Explain),
        pages::Act::AskQuestion(Question::Configure),
    ] {
        let mut root = root();
        input(&mut root, pages::Act::ChatWords { words: DRAFT.into() });
        let mut out = Queue::uncapped();
        d::step(
            &mut root,
            &skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits: f::domain_limits() },
            d::Event::Act { action: d::Action::Pages(start) },
            &mut out,
        );
        d::step(
            &mut root,
            &skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits: f::domain_limits() },
            d::Event::Client { event: jig_client::Event::Stored },
            &mut out,
        );
        let mut sent = None;
        for request in &out {
            if let d::Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Send { attempt, .. } },
            } = request
            {
                sent = Some(*attempt);
            }
        }
        let attempt = sent.expect("sent start");
        f::root_event(
            &mut root,
            d::Event::Client {
                event: jig_client::Event::Up {
                    up: Up::Answer {
                        attempt,
                        envelope: skein_lib::RequestEnvelope::Final,
                        why: None,
                        answer: Some(jig_client::Answered::Jig(c::Answer::Refused {
                            refusal: c::Refusal::NotOffered,
                            at: None,
                        })),
                    },
                },
            },
        );
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let entry = named(view.tree(), Role::TextArea, ENTRY);
            assert_eq!(entry.value.as_ref().unwrap().text.as_ref(), DRAFT);
            assert!(!disabled(named(view.tree(), Role::Button, b"Send")));
            let foot = children(styled(view.tree(), look::SESSION_FOOT));
            assert_eq!(foot.last().unwrap().role, Role::Status);
            assert!(String::from_utf8_lossy(&f::main_text(view.tree())).contains("not offered"));
        }
    }
}

#[test]
fn settings_is_current_in_the_rail_and_phone_tabs() {
    let root = root();
    for (view, tabs) in [(f::page_view(&root), false), (f::browser_page_view(&root), true)] {
        assert_eq!(view.tree().nodes().iter().any(|node| node.styles.as_slice().contains(&look::TABBAR)), tabs);
        for style in [look::RAIL, look::TABBAR] {
            // The terminal has no tab bar.
            if let Some(at) = view.tree().nodes().iter().position(|n| n.styles.as_slice().contains(&style)) {
                let end = at.checked_add(usize::try_from(view.tree().nodes()[at].size).unwrap()).unwrap();
                let current: Vec<_> = view.tree().nodes()[at..end]
                    .iter()
                    .filter(|n| n.states.as_slice().contains(&State::Current))
                    .map(|n| n.name.as_deref())
                    .collect();
                assert_eq!(current, [Some(b"Ask temper".as_slice())]);
                if style == look::TABBAR {
                    let tabs = styled(view.tree(), style);
                    assert_eq!(tabs.iter().filter(|node| node.role == Role::Link).count(), 4);
                    let ask = tabs
                        .iter()
                        .find(|node| node.role == Role::Link && node.name.as_deref() == Some(b"Ask temper"))
                        .unwrap();
                    let at = view.tree().nodes().iter().position(|node| node.id == ask.id).unwrap();
                    assert_eq!(f::node_text(view.tree(), at).as_ref(), b"Ask");
                }
            }
        }
    }
}

#[test]
fn an_unlisted_ask_opens_home_in_both_shells() {
    let (root, _, _) = f::root_at(Address::Ask { project: UNKNOWN }, &f::domain_limits());
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        assert_eq!(root.pages().address(), &Address::AllHome);
        let node = named(view.tree(), Role::Link, b"Home").id;
        assert_eq!(
            crate::act(&mut view, node, Act::Press),
            Some(d::Action::Pages(pages::Act::Go { address: Address::AllHome }))
        );
        assert!(f::find(view.tree(), Role::TextArea, ENTRY).is_none());
        assert!(!view.tree().nodes().iter().any(|n| n.styles.as_slice().contains(&look::STARTER)));
    }
}

// The offer crosses three accounts: two providers, with both a plan and a key at OpenAI.
const CLAUDE: u32 = 18;
const PLAN: u32 = 17;
const KEY: u32 = 19;

fn ask_root(offers: &[(u32, &[u32])], held: &[u32], preview: &[u8]) -> d::Domain {
    let (sample, _) = super::choice::provider_byline_root(
        Address::NewChat,
        [c::Readiness::Usable, c::Readiness::Usable],
        [true, true],
        true,
    );
    let mut me = f::asking_me(sample.pages().me(sample.client()).unwrap().clone());
    let mut document = sample.pages().accounts_document(sample.client()).unwrap().clone();
    let mut key = document.accounts.iter().find(|row| row.number == PLAN).unwrap().clone();
    key.number = KEY;
    key.plan = false;
    key.sources.get_mut(0).unwrap().kind = c::AccountKind::Key;
    let mut accounts = document.accounts.as_slice().to_vec();
    accounts.push(key);
    document.accounts = List::from_boxed(accounts.into_iter().filter(|row| held.contains(&row.number)).collect());
    let project = me.projects.get_mut(0).unwrap();
    for template in project.templates.iter_mut() {
        template.llm = None;
    }
    let sample_model = project.models.get(0).unwrap().clone();
    project.models = List::with_capacity(u32::try_from(offers.len()).unwrap());
    for (provider, accounts) in offers {
        let mut model = sample_model.clone();
        let (name, shown) = if *provider == CLAUDE {
            (b"claude-opus-5-5".as_slice(), b"Opus 5.5".as_slice())
        } else {
            (b"gpt-6-astra".as_slice(), b"Astra 6".as_slice())
        };
        model.name = f::first_run::text(name);
        model.shown = Some(f::first_run::text(shown));
        model.provider = Some(*provider);
        model.accounts = List::from_boxed(accounts.to_vec().into_boxed_slice());
        model.efforts = List::from_boxed(Box::new([f::first_run::text(b"low"), f::first_run::text(b"high")]));
        model.effort = Some(f::first_run::text(b"high"));
        project.models.push(model).unwrap();
    }
    project.defaults = List::from_boxed(Box::new([
        c::MeDefault {
            template: jig_client::shapes::CHAT,
            choice: c::LlmChoice {
                later: None,
                account: None,
                main: Some(c::ModelEffort { model: f::first_run::text(b"ordinary-chat"), effort: None, speed: None }),
                subagents: Some(List::with_capacity(0)),
            },
        },
        c::MeDefault {
            template: 5,
            choice: c::LlmChoice {
                later: None,
                account: None,
                main: Some(c::ModelEffort {
                    model: f::first_run::text(preview),
                    effort: Some(f::first_run::text(b"high")),
                    speed: None,
                }),
                subagents: Some(List::with_capacity(0)),
            },
        },
    ]));
    let (mut root, me_watch, _, _, accounts_watch) =
        f::root_at_full(Address::Ask { project: f::PROJECT }, &f::domain_limits(), b"Shop");
    f::deliver_me(&mut root, me_watch, me);
    f::root_event(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: Up::Watched {
                    watch: accounts_watch.unwrap(),
                    event: c::WatchEvent::Delivered(c::Delivery::Accounts(Box::new(document))),
                },
            },
        },
    );
    root
}

#[test]
fn ask_temper_says_its_own_default() {
    for (offers, held, preview, expected) in [
        (
            vec![(CLAUDE, &[CLAUDE][..]), (PLAN, &[PLAN][..])],
            vec![CLAUDE, PLAN],
            b"claude-opus-5-5".as_slice(),
            "Claude Opus 5.5 · high",
        ),
        (vec![(PLAN, &[PLAN][..])], vec![PLAN], b"gpt-6-astra", "Astra 6 · high"),
    ] {
        let root = ask_root(&offers, &held, preview);
        assert!(root.pages().chat().is_none());
        assert!(root.pages().choice().requested.is_none(), "a preview stays out of the draft");
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            let byline = named(view.tree(), Role::Disclosure, b"Model");
            assert_eq!(byline.description.as_deref(), Some(expected.as_bytes()));
            assert!(byline.states.as_slice().contains(&State::FoldsAway));
            assert!(byline.styles.as_slice().contains(&look::MODEL));
        }
    }
}

#[test]
fn ask_picker_buttons_edit_the_draft() {
    use pages::choice::Act as Choice;
    for browser in [false, true] {
        let mut root = ask_root(&[(CLAUDE, &[CLAUDE]), (PLAN, &[PLAN])], &[CLAUDE, PLAN], b"claude-opus-5-5");
        for (label, expected) in
            [(b"Astra 6".as_slice(), Choice::Model { index: 1, account: None }), (b"low", Choice::Effort { index: 0 })]
        {
            let mut view = if browser { f::browser_page_view(&root) } else { f::page_view(&root) };
            let node = named(view.tree(), Role::Button, label).id;
            let action = crate::act(&mut view, node, Act::Press).expect("model choice");
            assert_eq!(action, d::Action::Pages(pages::Act::Choice(expected)));
            f::root_event(&mut root, d::Event::Act { action });
        }
        let choice = root.pages().choice().requested.as_ref().unwrap();
        assert_eq!(choice.main.as_ref().unwrap().model.bytes(), b"gpt-6-astra");
        assert_eq!(choice.main.as_ref().unwrap().effort.as_ref().unwrap().bytes(), b"low");
        assert!(root.pages().chat().is_none());
    }
}

#[test]
fn asking_chat_picker_applies_to_its_next_run() {
    use pages::choice::Act as Choice;
    let mut task = super::chat::asking_task();
    task.llm = Some(c::LlmChoice {
        later: None,
        account: None,
        main: Some(c::ModelEffort { model: f::first_run::text(b"chosen"), effort: None, speed: None }),
        subagents: Some(List::with_capacity(0)),
    });
    let mut acts = task.acts.as_slice().to_vec();
    acts.push(c::Offered { act: c::ActKind::Amend, admission: c::Admission::Allowed, effect: None });
    task.acts = List::from_boxed(acts.into_boxed_slice());
    for browser in [false, true] {
        let mut root = super::chat::asking_task_root(task.clone(), true, 37);
        let mut view = if browser { f::browser_page_view(&root) } else { f::page_view(&root) };
        let byline = named(view.tree(), Role::Disclosure, b"Model");
        assert_eq!(byline.description.as_deref(), Some(b"chosen".as_slice()));
        assert!(byline.styles.as_slice().contains(&look::MODEL));
        let settings = named(view.tree(), Role::Link, b"How work runs").id;
        assert_eq!(
            crate::href(&mut view, settings, root.pages().me(root.client())).as_deref(),
            Some(b"/Shop/settings".as_slice())
        );
        let id = named(view.tree(), Role::Button, b"second").id;
        let action = crate::act(&mut view, id, Act::Press).expect("picker action");
        assert_eq!(action, d::Action::Pages(pages::Act::Choice(Choice::Model { index: 1, account: None })));
        f::root_event(&mut root, d::Event::Act { action });
        assert_eq!(root.pages().choice().requested.as_ref().unwrap().main.as_ref().unwrap().model.bytes(), b"second");
        assert!(root.pages().choice().pending.is_some(), "the next-run amendment was sent");
    }
}

#[test]
fn composer_and_breadcrumbs_emit_the_requested_acts() {
    let mut root = root();
    input(&mut root, pages::Act::ChatWords { words: DRAFT.into() });
    for mut view in [f::page_view(&root), f::browser_page_view(&root)] {
        let entry = named(view.tree(), Role::TextArea, ENTRY).id;
        assert_eq!(
            crate::act(&mut view, entry, Act::Input { value: b"Changed".as_slice().into() }),
            Some(d::Action::Pages(pages::Act::ChatWords { words: b"Changed".as_slice().into() }))
        );
        assert_eq!(crate::act(&mut view, entry, Act::Submit), Some(d::Action::Pages(pages::Act::StartChat)));
        let send = named(view.tree(), Role::Button, b"Send").id;
        assert_eq!(crate::act(&mut view, send, Act::Press), Some(d::Action::Pages(pages::Act::StartChat)));
        let trail = children(styled(view.tree(), look::TRAIL));
        assert_eq!(trail.len(), 1, "Ask before its first message keeps the project alone");
        assert_eq!(trail[0].name.as_deref(), Some(b"Shop".as_slice()));
        let links: Vec<_> = trail.into_iter().map(|n| n.id).collect();
        let back = styled(view.tree(), look::BACK)[0].id;
        for (node, address) in
            [(back, Address::Home { project: f::PROJECT }), (links[0], Address::Home { project: f::PROJECT })]
        {
            assert_eq!(
                crate::href(&mut view, node, root.pages().me(root.client())).as_deref(),
                Some(d::address::print(&address, root.pages().me(root.client())).expect("listed page path").as_ref())
            );
            assert_eq!(crate::act(&mut view, node, Act::Press), Some(d::Action::Pages(pages::Act::Go { address })));
        }
    }
}

#[test]
fn absent_asking_template_disables_the_composer() {
    let (mut absent, watch, _) = f::root_at(Address::Ask { project: f::PROJECT }, &f::domain_limits());
    let mut me = absent.pages().me(absent.client()).unwrap().clone();
    let project = me.projects.get_mut(0).unwrap();
    project.templates =
        List::from_boxed(project.templates.iter().filter(|template| template.number != 5).cloned().collect());
    f::deliver_me(&mut absent, watch, me);
    input(&mut absent, pages::Act::ChatWords { words: b"How does temper work?".as_slice().into() });
    for view in [f::page_view(&absent), f::browser_page_view(&absent)] {
        let tree = view.tree();
        assert!(disabled(named(tree, Role::Button, b"Send")));
        assert!(disabled(named(tree, Role::TextArea, ENTRY)));
        for (_, label) in QUESTIONS {
            assert!(disabled(named(tree, Role::Button, label)));
        }
        assert!(String::from_utf8_lossy(&f::text(tree)).contains("Ask temper isn't set up in this project."));
    }
}
