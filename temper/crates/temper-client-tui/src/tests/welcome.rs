//! The welcome's states and hand-written frames (temper/docs/design/client/tui/box.md).
use super::{fixtures as f, goldens};
use crate::{BoxLine, Local, Scheme, Told, Tui, look};
use jig_client::{Up, contract as c};
use skein_lib::{List, Queue, Secret, Wall};
use skein_ui::{Role, Style};
use temper_client_domain::{self as d, Address, Domain, Event, Request};
use temper_client_protocol_wire::{self as wire, v1 as w};

mod download;

// The request's review size; the secret is thirty-two zero bytes, never a credential.
const FULL: skein_ui_screen::Size = skein_ui_screen::Size { columns: 80, rows: 24 };
const PRINTED: &[u8] = b"http://127.0.0.1:8367/sign-in?secret=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const OPEN: &str = "Welcome. Set temper up in your browser: open this link on this machine.";
const PENDING: &str = "Welcome. Set temper up in your browser: its link comes once the box starts.";
const STARTING: &str = "Starting the box…";
const ONCE: &str = "It signs you in as this temper's owner, once, within 2 hours.";
const FOLLOW: &str = "Setting temper up in your browser";
const FOLLOWED: &str = "The steps are the browser's; this screen follows them.";
const LABELS: [&str; 4] = ["1 Welcome", "2 Forge", "3 Model", "4 Ready"];
const AHEAD: [Style; 4] = [look::STEP_AHEAD; 4];
const WELCOME: [Style; 4] = [look::STEP_NOW, look::STEP_AHEAD, look::STEP_AHEAD, look::STEP_AHEAD];
const FORGE: [Style; 4] = [look::STEP_DONE, look::STEP_NOW, look::STEP_AHEAD, look::STEP_AHEAD];
const MODEL: [Style; 4] = [look::STEP_DONE, look::STEP_DONE, look::STEP_NOW, look::STEP_AHEAD];
const READY: [Style; 4] = [look::STEP_DONE, look::STEP_DONE, look::STEP_DONE, look::STEP_NOW];

fn front(link: Option<&[u8]>) -> Tui {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Front { set_up: false, box_log: Box::default(), site: b"fabrig.ai".as_slice().into() });
    tui.step(Told::Stage { stage: crate::BoxStage::Running, at: f::NOW });
    if let Some(link) = link {
        tui.step(Told::BoxLine { line: BoxLine::Link { url: Secret::new(link.into()) } });
    }
    tui
}
fn build(root: &Domain, tui: &Tui) -> crate::View {
    build_with_words(root, tui, f::words())
}
fn build_with_words(root: &Domain, tui: &Tui, words: crate::words::Words) -> crate::View {
    let mut view = f::view_of(words);
    f::build(&mut view, tui, root);
    view
}
fn at(view: &mut crate::View, root: &Domain, tui: &Tui, wall: Wall) {
    let mut out = Queue::with_capacity(crate::limits(&f::limits(), &skein_ui::Limits::EMPTY, 512).unwrap().patches);
    crate::build(view, tui, root, wall, &mut out);
}
fn frame(view: &crate::View, size: skein_ui_screen::Size) -> skein_ui_screen::Frame {
    let mut frame = skein_ui_screen::Frame::new(size);
    skein_ui_screen::render(
        view.tree(),
        &crate::theme(Scheme::Dark, None),
        size,
        &mut skein_ui_screen::Focus::default(),
        &mut frame,
    );
    frame
}
fn body(tree: &skein_ui::Tree) -> List<Box<[u8]>> {
    let mut result = List::with_capacity(tree.len());
    for region in tree.nodes() {
        if region.region != Some(look::TOP) && region.region != Some(look::SECTIONS) {
            continue;
        }
        let start = f::index(tree, region.id);
        let end = start.checked_add(usize::try_from(region.size).unwrap()).unwrap();
        for node in &tree.nodes()[start..end] {
            if node.role == (Role::Heading { level: 1 })
                || node.role == Role::Paragraph
                || node.role == Role::Alert
                || node.role == Role::Item
            {
                let text = f::text(tree, node);
                if !text.is_empty() {
                    result.push(text).unwrap();
                }
            }
        }
    }
    result
}
#[derive(Debug)]
enum Expect {
    Before,
    After { marks: [Style; 4], forge: Option<&'static str> },
    Elsewhere { words: &'static str },
}
#[test]
fn welcome_commands_before_the_sign_in_lands() {
    let signed_out = f::signed_out();
    let (starting, _) = f::starting();
    let (live, _) = f::live(Some(f::me(&[])));
    let mut tui = front(None);
    tui.step(Told::Local { local: Local::Signing });
    tui.step(Told::CommandWords { value: Box::from(*b"/") });
    for (root, before_landing) in [(&signed_out, true), (&starting, true), (&live, false)] {
        let view = build(root, &tui);
        let link = root.client().link().state;
        assert_eq!(f::count(view.tree(), Role::Menu), 1, "link {link:?}");
        if before_landing {
            let list = crate::view::foot::read(root, &tui, view.words(), f::NOW).list.expect("command list");
            let expected = ["/theme", "/help", "/log", "/quit"];
            assert_eq!(list.items.len(), expected.len(), "link {link:?}");
            for (item, name) in list.items.iter().zip(expected) {
                assert_eq!(item.name.as_ref(), name.as_bytes(), "link {link:?}");
            }
        }
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table checks welcome dispatch, link, step facts, words, tokens and bounds"
)]
#[expect(
    clippy::large_stack_arrays,
    reason = "the fixed state table holds Tui values with talk prompts and terminal-login facts"
)]
fn the_welcome_says_each_state() {
    let mut vocabulary = f::words();
    let empty = welcome_root(&[], false, Some(false), None);
    let linked = welcome_root(&[], true, Some(false), None);
    let pending = welcome_root(&[], true, None, None);
    let connected = row(w::Kind::Forgejo, connected());
    let model = welcome_root(core::slice::from_ref(&connected), false, Some(false), None);
    let ready = welcome_root(&[connected], false, Some(true), None);
    let connecting = welcome_root(&[row(w::Kind::Github, w::Connection::Connecting)], false, Some(false), None);
    let fetching = welcome_root(&[row(w::Kind::Forgejo, setting(Some(w::SetUpStep::Fetch)))], false, Some(false), None);
    let setting_up = welcome_root(&[row(w::Kind::Forgejo, setting(None))], false, Some(false), None);
    let forgejo = welcome_root(&[row(w::Kind::Forgejo, w::Connection::Connecting)], false, Some(false), None);
    let github_setup = welcome_root(&[row(w::Kind::Github, setting(None))], false, Some(false), None);
    let unaccepted = welcome_root(&[row(w::Kind::Github, self::connected())], false, Some(false), None);
    let mut making = row(w::Kind::Forgejo, w::Connection::Connecting);
    making.first = Some(w::FirstRepository {
        org: b"work".as_slice().into(),
        repository: b"hello".as_slice().into(),
        state: w::FirstState::Making,
        label: Box::new([]),
        playground: false,
        sample: false,
    });
    // A connected Forgejo counts as connected in the domain, including while its first repository is made.
    making.connection = self::connected();
    making.number = 1;
    let making = welcome_root(&[making], false, Some(false), None);
    let failed = welcome_root(
        &[row(
            w::Kind::Forgejo,
            w::Connection::SetUpFailed(w::SetUpFailed { why: b"stopped".as_slice().into(), at: None }),
        )],
        false,
        Some(false),
        None,
    );
    let mut fake = row(w::Kind::Forgejo, self::connected());
    fake.mode = w::Mode::Fake;
    fake.number = 7;
    let fake = welcome_root(&[fake], true, Some(false), Some(7));
    let mut skipped = row(w::Kind::Forgejo, w::Connection::Connecting);
    skipped.number = 1;
    let skipped =
        welcome_root(&[skipped, row(w::Kind::Github, w::Connection::Connecting)], false, Some(false), Some(1));
    let quiet_first = welcome_root(
        &[row(w::Kind::Forgejo, w::Connection::NotSetUp), {
            let mut second = row(w::Kind::Github, w::Connection::Connecting);
            second.number = 3;
            second
        }],
        false,
        Some(false),
        None,
    );
    let first_failed = welcome_root(
        &[{
            let mut failed = row(w::Kind::Forgejo, w::Connection::NotSetUp);
            failed.first = Some(w::FirstRepository {
                org: b"work".as_slice().into(),
                repository: b"hello".as_slice().into(),
                state: w::FirstState::Failed(w::CreateFailed { step: w::CreateStep::Repository }),
                label: Box::new([]),
                playground: false,
                sample: false,
            });
            failed
        }],
        false,
        Some(false),
        None,
    );
    let fake_first = welcome_root(
        &[
            {
                let mut fake = row(w::Kind::Forgejo, setting(Some(w::SetUpStep::Fetch)));
                fake.number = 1;
                fake.mode = w::Mode::Fake;
                fake
            },
            row(w::Kind::Github, w::Connection::Connecting),
        ],
        false,
        Some(false),
        None,
    );
    let (unread, _) = f::starting();
    let mut stale = welcome_root(&[], false, Some(false), None);
    f::client(&mut stale, jig_client::Event::Up { up: Up::Served { served: false } });
    let project = super::launchpad::home(None, &[]);
    let chat = super::launchpad::question_root();
    let mut signing = front(Some(PRINTED));
    signing.step(Told::Local { local: Local::Signing });
    let mut latest = front(Some(b"the previous printed link"));
    latest.step(Told::BoxLine { line: BoxLine::Link { url: Secret::new(PRINTED.into()) } });
    let mut unkept = front(None);
    unkept.step(Told::Kept { written: false });
    let mut noted = front(None);
    noted.step(Told::Notice { notice: Some(crate::Notice::Unknown { words: b"/unknown".as_slice().into() }) });
    let long = [b'x'; 4096];
    let rows = [
        ("outside front", &empty, Tui::new(f::ADDRESS), Expect::Elsewhere { words: "No project yet" }),
        ("connecting from the first frame", &f::signed_out(), signing, Expect::Before),
        ("no printed link yet", &empty, front(None), Expect::Before),
        ("the printed link whole", &empty, front(Some(PRINTED)), Expect::Before),
        ("the latest printed link", &empty, latest, Expect::Before),
        ("linked before facts", &pending, front(None), Expect::After { marks: AHEAD, forge: None }),
        ("me unread", &unread, front(None), Expect::Before),
        (
            "sign-in fallback",
            &f::signed_out(),
            front(None),
            Expect::Elsewhere { words: "Sign in this terminal to 127.0.0.1:8367" },
        ),
        ("first row alone decides its words", &quiet_first, front(None), Expect::After { marks: FORGE, forge: None }),
        (
            "fake forge excluded",
            &fake_first,
            front(None),
            Expect::After { marks: FORGE, forge: Some("connecting GitHub…") },
        ),
        (
            "first repository failed",
            &first_failed,
            front(None),
            Expect::After { marks: FORGE, forge: Some("stopped: the browser says why") },
        ),
        ("empty store", &linked, front(None), Expect::After { marks: WELCOME, forge: None }),
        (
            "GitHub connecting",
            &connecting,
            front(None),
            Expect::After { marks: FORGE, forge: Some("connecting GitHub…") },
        ),
        ("Forgejo fetching", &fetching, front(None), Expect::After { marks: FORGE, forge: Some("fetching Forgejo…") }),
        (
            "Forgejo setting up",
            &setting_up,
            front(None),
            Expect::After { marks: FORGE, forge: Some("setting up Forgejo…") },
        ),
        (
            "Forgejo connecting",
            &forgejo,
            front(None),
            Expect::After { marks: FORGE, forge: Some("connecting Forgejo…") },
        ),
        (
            "GitHub setting up",
            &github_setup,
            front(None),
            Expect::After { marks: FORGE, forge: Some("connecting GitHub…") },
        ),
        (
            "GitHub not accepted",
            &unaccepted,
            front(None),
            Expect::After { marks: FORGE, forge: Some("connecting GitHub…") },
        ),
        ("first repository making", &making, front(None), Expect::After { marks: MODEL, forge: None }),
        (
            "set up failed",
            &failed,
            front(None),
            Expect::After { marks: FORGE, forge: Some("stopped: the browser says why") },
        ),
        ("playground fake alone", &fake, front(None), Expect::After { marks: WELCOME, forge: None }),
        (
            "playground forge excluded",
            &skipped,
            front(None),
            Expect::After { marks: FORGE, forge: Some("connecting GitHub…") },
        ),
        ("model remains", &model, front(None), Expect::After { marks: MODEL, forge: None }),
        ("Ready remains", &ready, front(None), Expect::After { marks: READY, forge: None }),
        ("project launchpad", &project, front(None), Expect::Elsewhere { words: "  No open chats  ·  c shows closed" }),
        ("out of date", &stale, front(None), Expect::Before),
        ("chat in front", &chat, front(None), Expect::Elsewhere { words: "" }),
        ("long printed link", &empty, front(Some(&long)), Expect::Before),
        ("non UTF-8 link", &empty, front(Some(b"link\xff")), Expect::Before),
        ("credential not kept", &empty, unkept, Expect::Before),
        ("terminal notes", &empty, noted, Expect::Before),
    ];
    for (name, root, tui, expected) in rows {
        if name == "first repository making" {
            // Check the drawing at the Forge boundary too: the domain's connected row decides Model.
            let mut part = crate::view::welcome::read(root, &tui, &vocabulary, f::NOW);
            let forge = part.steps.get_mut(1).unwrap();
            assert_eq!(forge.detail.as_deref(), Some("making its first repository…".as_bytes()));
            for (step, style) in part.steps.iter_mut().zip(FORGE) {
                step.style = style;
            }
            let foot = crate::view::foot::read(root, &tui, &vocabulary, f::NOW);
            let mut drawn = f::view_of(vocabulary);
            crate::view::signed(
                &mut drawn,
                &crate::view::Signed { body: crate::view::Body::Welcome(part), foot },
                root,
                &mut Queue::uncapped(),
            );
            f::find(drawn.tree(), Role::Text, "making its first repository…".as_bytes());
            super::limits::fits(drawn.tree(), &crate::limits(&f::limits(), &skein_ui::Limits::EMPTY, 512).unwrap());
            vocabulary = drawn.into_words();
        }
        if name == "the latest printed link" || name == "the printed link whole" {
            assert!(tui.printed().unwrap().expose() == PRINTED, "{name}: the fixture's printed link");
        }
        let view = build_with_words(root, &tui, vocabulary);
        let tree = view.tree();
        let lines = body(tree);
        let mut want = List::with_capacity(16);
        match expected {
            Expect::Before | Expect::After { .. } => {
                if root.client().link().state == jig_client::Link::OutOfDate {
                    want.push(view.words().view().say(temper_client_view_words::words::Word::OutOfDateMain, &[]))
                        .unwrap();
                }
                if tui.unkept() {
                    want.push(view.words().say(crate::words::Word::NotKept, &[])).unwrap();
                }
            }
            Expect::Elsewhere { .. } => {}
        }
        match expected {
            Expect::Before => {
                if let Some(link) = tui.printed() {
                    want.push(OPEN.as_bytes().into()).unwrap();
                    let printed =
                        if name == "non UTF-8 link" { "link�".as_bytes().into() } else { link.expose().into() };
                    want.push(printed).unwrap();
                } else {
                    want.push(PENDING.as_bytes().into()).unwrap();
                }
                want.push(ONCE.as_bytes().into()).unwrap();
                want.push("In the browser  1 Welcome · 2 Forge · 3 Model · 4 Ready".as_bytes().into()).unwrap();
            }
            Expect::After { marks, forge } => {
                want.push(FOLLOW.as_bytes().into()).unwrap();
                want.push(b"Signed in as the owner".as_slice().into()).unwrap();
                for (index, label) in LABELS.iter().enumerate() {
                    let words = if index == 1
                        && let Some(forge) = forge
                    {
                        skein_lib::bytes::concat(&[label.as_bytes(), " · ".as_bytes(), forge.as_bytes()])
                    } else if index == 2 && name == "Ready remains" {
                        "3 Model · OpenAI API key".as_bytes().into()
                    } else {
                        label.as_bytes().into()
                    };
                    want.push(words).unwrap();
                }
                want.push(FOLLOWED.as_bytes().into()).unwrap();
                let mut items = List::with_capacity(5);
                for node in tree.nodes() {
                    if node.role == Role::Item {
                        items.push(node).unwrap();
                    }
                }
                assert_eq!(items.len(), 5, "{name}: owner and four steps");
                for (node, style) in items.iter().zip([look::STEP_DONE].into_iter().chain(marks)) {
                    assert!(node.styles.as_slice().contains(&style), "{name}: step marker");
                }
                if let Some(forge) = forge {
                    let node = f::find(tree, Role::Text, forge.as_bytes());
                    assert!(node.styles.as_slice().contains(&look::HINT), "{name}: forge hint");
                }
            }
            Expect::Elsewhere { words } => {
                let mut found = false;
                for line in &lines {
                    assert!(
                        line.as_ref() != OPEN.as_bytes() && line.as_ref() != FOLLOW.as_bytes(),
                        "{name}: no welcome"
                    );
                    found |= line.as_ref() == words.as_bytes();
                }
                if words.is_empty() {
                    assert_eq!(root.pages().address(), &Address::Chat { task: 9 }, "{name}: chat");
                    assert_eq!(f::count(tree, Role::Log), 1, "{name}: conversation");
                } else {
                    assert!(found, "{name}: other screen");
                }
                vocabulary = view.into_words();
                continue;
            }
        }
        if tui.notice().is_some() {
            let notice = f::find(tree, Role::Text, "Unknown command /unknown · /help lists them".as_bytes());
            assert_eq!(notice.styles.as_slice(), &[look::SIGNAL]);
        }
        super::limits::fits(tree, &crate::limits(&f::limits(), &skein_ui::Limits::EMPTY, 512).unwrap());
        // Equality without dumping the printed link in a failed assertion.
        assert!(lines == want, "{name}: the welcome's complete text, including the printed link");
        assert_eq!(view.tick(), None, "{name}: no welcome tick");
        for region in tree.nodes() {
            if region.region != Some(look::TOP) && region.region != Some(look::SECTIONS) {
                continue;
            }
            let start = f::index(tree, region.id);
            let end = start + usize::try_from(region.size).unwrap();
            for node in &tree.nodes()[start..end] {
                assert!(node.binding.is_none(), "{name}: read only");
            }
        }
        if name == "connecting from the first frame" {
            let (left, _) = f::bottom_halves(tree);
            assert_eq!(f::text(tree, left).as_ref(), "● Connecting".as_bytes());
            assert_eq!(f::find(tree, Role::Text, "● Connecting".as_bytes()).styles.as_slice(), &[look::WAITING]);
        }
        vocabulary = view.into_words();
    }
    for (root, state, style) in [(&empty, "● Live", look::LIVE), (&stale, "● Out of date", look::DOWN)] {
        let view = build_with_words(root, &front(None), vocabulary);
        let (left, right) = f::bottom_halves(view.tree());
        assert_eq!(f::text(view.tree(), left).as_ref(), state.as_bytes());
        assert!(f::text(view.tree(), right).is_empty());
        assert_eq!(f::find(view.tree(), Role::Text, state.as_bytes()).styles.as_slice(), &[style]);
        vocabulary = view.into_words();
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the frame print is validated UTF-8 for row comparisons")]
fn the_welcome_link_wraps_at_the_welcomes_column() {
    let root = welcome_root(&[], false, Some(false), None);
    let view = build(&root, &front(Some(PRINTED)));
    let mut frame = skein_ui_screen::Frame::new(FULL);
    skein_ui_screen::render(
        view.tree(),
        &crate::theme(Scheme::Dark, None),
        FULL,
        &mut skein_ui_screen::Focus::default(),
        &mut frame,
    );
    let printed = frame.print();
    let printed = core::str::from_utf8(&printed).unwrap();
    let mut lines = printed.lines().skip(4);
    assert_eq!(lines.next().unwrap(), " Welcome. Set temper up in your browser: open this link on this machine.");
    assert_eq!(lines.next().unwrap(), "");
    let mut joined = List::with_capacity(u32::try_from(PRINTED.len()).unwrap());
    let mut wrapped = 0_u16;
    for line in &mut lines {
        if line.is_empty() {
            break;
        }
        let link = line.strip_prefix(' ').expect("each link row starts at column 1");
        assert!(!link.starts_with(' '), "no description indent on a wrapped row");
        for byte in link.as_bytes() {
            joined.push(*byte).unwrap();
        }
        wrapped += 1;
    }
    assert_eq!(wrapped, 2);
    assert_eq!(joined.as_slice(), PRINTED);
    assert_eq!(lines.next().unwrap(), " It signs you in as this temper's owner, once, within 2 hours.");
    assert_eq!(lines.next().unwrap(), "");
    assert_eq!(lines.next().unwrap(), " In the browser  1 Welcome · 2 Forge · 3 Model · 4 Ready");
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden table embeds its hand-written frames")]
fn the_welcomes_are_their_goldens() {
    let before = welcome_root(&[], false, Some(false), None);
    let after = welcome_root(&[row(w::Kind::Github, w::Connection::Connecting)], true, Some(false), None);
    let printed = front(Some(PRINTED));
    let following = front(None);
    let first = build(&before, &printed);
    let second = build(&after, &following);
    let signing = f::signed_out();
    let mut typed = front(Some(PRINTED));
    typed.step(Told::Local { local: Local::Signing });
    typed.step(Told::CommandWords { value: Box::from(*b"fa") });
    let third = build(&signing, &typed);
    let mut request = front(Some(PRINTED));
    request.header(false, b"0.0.0 (b948f40d6df1)".as_slice().into());
    let request = build(&before, &request);
    let rows = [
        goldens::Golden {
            name: "welcome-150x39-dark",
            tree: request.tree(),
            scheme: Scheme::Dark,
            background: None,
            size: skein_ui_screen::Size { columns: 150, rows: 39 },
            focus: skein_ui_screen::Focus::default(),
            want: include_bytes!("golden/welcome-150x39-dark.txt"),
        },
        goldens::Golden {
            name: "welcome-80x24-light",
            tree: first.tree(),
            scheme: Scheme::Light,
            background: Some(crate::theme::palette(Scheme::Light)[0].1),
            size: FULL,
            focus: skein_ui_screen::Focus::default(),
            want: include_bytes!("golden/welcome-80x24-light.txt"),
        },
        goldens::Golden {
            name: "welcome-80x24-dark",
            tree: first.tree(),
            scheme: Scheme::Dark,
            background: Some(crate::theme::palette(Scheme::Dark)[0].1),
            size: FULL,
            focus: skein_ui_screen::Focus::default(),
            want: include_bytes!("golden/welcome-80x24-dark.txt"),
        },
        goldens::Golden {
            name: "welcome-steps-80x24-dark",
            tree: second.tree(),
            scheme: Scheme::Dark,
            background: Some(crate::theme::palette(Scheme::Dark)[0].1),
            size: FULL,
            focus: skein_ui_screen::Focus::default(),
            want: include_bytes!("golden/welcome-steps-80x24-dark.txt"),
        },
        goldens::Golden {
            name: "welcome-typed-80x24-dark",
            tree: third.tree(),
            scheme: Scheme::Dark,
            background: Some(crate::theme::palette(Scheme::Dark)[0].1),
            size: FULL,
            focus: skein_ui_screen::Focus::default(),
            want: include_bytes!("golden/welcome-typed-80x24-dark.txt"),
        },
    ];
    goldens::check(&rows);
}

fn starting_tui() -> Tui {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Front {
        set_up: true,
        box_log: b"/srv/temper/box/logs/box.log".as_slice().into(),
        site: b"fabrig.ai".as_slice().into(),
    });
    tui.step(Told::Local { local: Local::Signing });
    tui.header(false, b"0.0.0 (b948f40d6df1)".as_slice().into());
    tui
}
fn starting_root(live: bool) -> Domain {
    use jig_client_protocol_wire::{self as j, SignInAnswer};
    if live {
        return f::live(None).0;
    }
    let (mut root, exchange) = f::asking();
    f::answer(
        &mut root,
        exchange,
        SignInAnswer::SignedIn(j::SignedIn {
            token: Some(Secret::new(Box::new([7; 40]))),
            party: 73,
            expires: 600_000_000_000,
        }),
    );
    assert!(root.pages().me(root.client()).is_none());
    root
}
enum StartingRoot {
    SignedOut,
    Refused(jig_client_protocol_wire::SignInAnswer),
    Signing,
    Offline,
    SignedIn,
}
impl StartingRoot {
    fn domain(self) -> Domain {
        match self {
            Self::SignedOut => f::signed_out(),
            Self::Refused(answer) => f::refused(answer),
            Self::Signing => starting_root(false),
            Self::Offline => {
                let (mut root, watch) = f::live(None);
                f::client(&mut root, jig_client::Event::Up { up: Up::WatchEnded { watch, end: c::WatchEnd::Dropped } });
                root
            }
            Self::SignedIn => starting_root(true),
        }
    }
}
#[test]
#[expect(clippy::too_many_lines, reason = "one fact table checks the starting steps, tokens, failure and quiet line")]
fn the_starting_steps_follow_the_facts() {
    use crate::BoxStage;
    use jig_client_protocol_wire::SignInAnswer;
    let rows = [
        (
            BoxStage::Finding,
            StartingRoot::SignedOut,
            [STARTING, "temper starting", "Signing in", "Your projects"],
            [look::BOX_STEP, look::STEP_AHEAD, look::STEP_AHEAD, look::STEP_AHEAD],
        ),
        (
            BoxStage::Running,
            StartingRoot::SignedOut,
            [
                "The box started · its log in /srv/temper/box/logs/box.log",
                "temper starting…",
                "Signing in",
                "Your projects",
            ],
            [look::STEP_DONE, look::STEP_NOW, look::STEP_AHEAD, look::STEP_AHEAD],
        ),
        (
            BoxStage::Running,
            StartingRoot::Refused(SignInAnswer::NotReady),
            [
                "The box started · its log in /srv/temper/box/logs/box.log",
                "temper starting…",
                "Signing in",
                "Your projects",
            ],
            [look::STEP_DONE, look::STEP_NOW, look::STEP_AHEAD, look::STEP_AHEAD],
        ),
        (
            BoxStage::Running,
            StartingRoot::Refused(SignInAnswer::Busy),
            [
                "The box started · its log in /srv/temper/box/logs/box.log",
                "temper starting…",
                "Signing in",
                "Your projects",
            ],
            [look::STEP_DONE, look::STEP_NOW, look::STEP_AHEAD, look::STEP_AHEAD],
        ),
        (
            BoxStage::Running,
            StartingRoot::Refused(SignInAnswer::LinkUsed),
            [
                "The box started · its log in /srv/temper/box/logs/box.log",
                "temper started",
                "Signing in…",
                "Your projects",
            ],
            [look::STEP_DONE, look::STEP_DONE, look::STEP_NOW, look::STEP_AHEAD],
        ),
        (
            BoxStage::Running,
            StartingRoot::Signing,
            [
                "The box started · its log in /srv/temper/box/logs/box.log",
                "temper started",
                "Signing in…",
                "Your projects",
            ],
            [look::STEP_DONE, look::STEP_DONE, look::STEP_NOW, look::STEP_AHEAD],
        ),
        (
            BoxStage::Running,
            StartingRoot::Offline,
            [
                "The box started · its log in /srv/temper/box/logs/box.log",
                "temper started",
                "Signing in…",
                "Your projects",
            ],
            [look::STEP_DONE, look::STEP_DONE, look::STEP_NOW, look::STEP_AHEAD],
        ),
        (
            BoxStage::Running,
            StartingRoot::SignedIn,
            [
                "The box started · its log in /srv/temper/box/logs/box.log",
                "temper started",
                "Signed in",
                "Your projects…",
            ],
            [look::STEP_DONE, look::STEP_DONE, look::STEP_DONE, look::STEP_NOW],
        ),
    ];
    for (stage, root, labels, marks) in rows {
        let root = root.domain();
        let mut tui = starting_tui();
        tui.step(Told::Stage { stage, at: f::NOW });
        tui.step(Told::BoxLine { line: BoxLine::Starting { name: b"Forgejo".as_slice().into() } });
        tui.step(Told::BoxLine { line: BoxLine::Log { line: b"00:00:00Z Not on the quiet line".as_slice().into() } });
        let view = build(&root, &tui);
        let tree = view.tree();
        assert_eq!(f::find(tree, Role::Paragraph, b"Starting temper").styles.as_slice(), &[look::HEAD]);
        assert_eq!(
            f::find(tree, Role::Paragraph, b"This screen follows the box as it starts. /log shows its log.")
                .styles
                .as_slice(),
            &[look::HINT]
        );
        let mut steps = List::with_capacity(4);
        for node in tree.nodes() {
            if node.role == Role::Item {
                steps.push(node).unwrap();
            }
        }
        assert_eq!(steps.len(), 4);
        for ((node, label), mark) in steps.iter().zip(labels).zip(marks) {
            assert_eq!(
                f::text(tree, node).as_ref(),
                label.as_bytes(),
                "stage {:?}, link {:?}",
                tui.box_stage(),
                root.client().link().state
            );
            assert_eq!(node.styles.as_slice(), &[mark], "{label}");
        }
        if tui.box_stage() == &BoxStage::Running {
            assert_eq!(
                f::find(tree, Role::Text, " · its log in /srv/temper/box/logs/box.log".as_bytes()).styles.as_slice(),
                &[look::HINT]
            );
        }
        let (left, right) = f::bottom_halves(tree);
        assert_eq!(f::text(tree, left).as_ref(), "● Connecting".as_bytes());
        assert_eq!(f::find(tree, Role::Text, "● Connecting".as_bytes()).styles.as_slice(), &[look::WAITING]);
        assert_eq!(f::text(tree, right).as_ref(), "Forgejo starting…".as_bytes());
        super::limits::fits(tree, &crate::limits(&f::limits(), &skein_ui::Limits::EMPTY, 512).unwrap());
    }
    let mut tui = starting_tui();
    tui.step(Told::Stage { stage: BoxStage::Failed { why: b"fetch failed".as_slice().into() }, at: f::NOW });
    let root = f::signed_out();
    let view = build(&root, &tui);
    let tree = view.tree();
    let failed = body(tree);
    let expected = [
        b"Starting temper".as_slice(),
        b"temper-box could not start: fetch failed",
        b"Ctrl+C closes; temper then says what to do.",
        b"temper starting",
        b"Signing in",
        b"Your projects",
    ];
    assert_eq!(failed.len(), u32::try_from(expected.len()).unwrap());
    for (line, expected) in failed.iter().zip(expected) {
        assert_eq!(line.as_ref(), expected);
    }
    assert_eq!(
        f::find(tree, Role::Paragraph, b"temper-box could not start: fetch failed").styles.as_slice(),
        &[look::REFUSED]
    );
    assert_eq!(
        f::find(tree, Role::Paragraph, b"Ctrl+C closes; temper then says what to do.").styles.as_slice(),
        &[look::HINT]
    );
    for node in tree.nodes() {
        if node.role == Role::Item {
            assert_eq!(node.styles.as_slice(), &[look::STEP_AHEAD]);
        }
    }
}

#[test]
fn the_starting_screen_gives_way_once() {
    let root = f::signed_out();
    let mut tui = starting_tui();
    assert!(crate::view::starting::shown(&root, &tui));
    assert!(!crate::view::welcome::shown(&root, &tui));
    tui.step(Told::Front { set_up: false, box_log: Box::default(), site: b"fabrig.ai".as_slice().into() });
    assert!(!crate::view::starting::shown(&root, &tui));
    assert!(crate::view::welcome::shown(&root, &tui));
    tui.step(Told::Front { set_up: true, box_log: Box::default(), site: b"fabrig.ai".as_slice().into() });
    tui.step(Told::Local { local: Local::Ended });
    assert!(crate::sign_in_drawn(&root, &tui));
    assert!(!crate::view::starting::shown(&root, &tui));
    tui.step(Told::Local { local: Local::Signing });
    let (mut stale, _) = f::starting();
    f::client(&mut stale, jig_client::Event::Up { up: Up::Served { served: false } });
    assert!(!crate::view::starting::shown(&stale, &tui));
    assert!(crate::view::welcome::shown(&stale, &tui));
    let cases: [&[&[u8]]; 2] = [&[], &[b"project"]];
    for projects in cases {
        let mut tui = starting_tui();
        let (mut live, _) = f::live(Some(f::me(projects)));
        assert!(!crate::view::starting::shown(&live, &tui));
        assert_eq!(crate::view::welcome::shown(&live, &tui), projects.is_empty());
        tui.step(Told::MeRead);
        let revision = tui.revision();
        tui.step(Told::MeRead);
        assert_eq!(tui.revision(), revision);
        f::client(&mut live, jig_client::Event::Unwatch { handle: d::pages::me_handle() });
        assert!(live.pages().me(live.client()).is_none());
        assert!(!crate::view::starting::shown(&live, &tui));
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test reads the rendered frame as UTF-8")]
fn the_starting_path_is_lossy_whole_and_wrapped() {
    let root = f::signed_out();
    let mut tui = starting_tui();
    let path = b"/srv/temper/a-long-directory/another-long-directory/box/logs/box-\xff.log";
    tui.step(Told::Front { set_up: true, box_log: path.as_slice().into(), site: b"fabrig.ai".as_slice().into() });
    tui.step(Told::Stage { stage: crate::BoxStage::Running, at: f::NOW });
    let view = build(&root, &tui);
    let detail = " · its log in /srv/temper/a-long-directory/another-long-directory/box/logs/box-�.log";
    f::find(view.tree(), Role::Text, detail.as_bytes());
    let size = skein_ui_screen::Size { columns: 40, rows: 24 };
    let mut frame = skein_ui_screen::Frame::new(size);
    skein_ui_screen::render(
        view.tree(),
        &crate::theme(Scheme::Dark, None),
        size,
        &mut skein_ui_screen::Focus::default(),
        &mut frame,
    );
    let text = frame.text();
    let text = core::str::from_utf8(&text).unwrap();
    assert!(text.contains("/srv/temper/a-long-directory/"), "{text}");
    let mut joined = List::with_capacity(u32::try_from(text.len()).unwrap());
    for line in text.lines() {
        for byte in line.trim().as_bytes() {
            joined.push(*byte).unwrap();
        }
    }
    assert!(
        skein_lib::bytes::find(
            joined.as_slice(),
            "/srv/temper/a-long-directory/another-long-directory/box/logs/box-�.log".as_bytes()
        )
        .is_some(),
        "the whole path wraps rather than cuts: {text}"
    );
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden table embeds its generated frames")]
fn the_starting_screens_are_their_goldens() {
    let root = f::signed_out();
    let mut fetching = starting_tui();
    fetching.step(Told::Stage {
        stage: crate::BoxStage::Fetching { done: 12_300_000, total: Some(24_100_000) },
        at: f::NOW,
    });
    let mut running = starting_tui();
    running.step(Told::Stage { stage: crate::BoxStage::Running, at: f::NOW });
    running.step(Told::BoxLine { line: BoxLine::Starting { name: b"Forgejo".as_slice().into() } });
    let mut failed = starting_tui();
    failed.step(Told::Stage { stage: crate::BoxStage::Failed { why: b"fetch failed".as_slice().into() }, at: f::NOW });
    fetching.step(Told::Size { columns: FULL.columns });
    let mut download = f::view_of(f::words());
    at(&mut download, &root, &fetching, Wall::from_nanos(10_000_000_000));
    let views = [download, build(&root, &running), build(&root, &failed)];
    let mut rows = List::with_capacity(3);
    for ((name, want), view) in [
        ("starting-fetching-80x24-dark", include_bytes!("golden/starting-fetching-80x24-dark.txt").as_slice()),
        ("starting-temper-80x24-dark", include_bytes!("golden/starting-temper-80x24-dark.txt").as_slice()),
        ("starting-failed-80x24-dark", include_bytes!("golden/starting-failed-80x24-dark.txt").as_slice()),
    ]
    .into_iter()
    .zip(&views)
    {
        rows.push(goldens::Golden {
            name,
            tree: view.tree(),
            scheme: Scheme::Dark,
            background: Some(crate::theme::palette(Scheme::Dark)[0].1),
            size: FULL,
            focus: skein_ui_screen::Focus::default(),
            want,
        })
        .unwrap();
    }
    goldens::check(rows.as_slice());
}

fn connected() -> w::Connection {
    w::Connection::Connected(w::Connected { id: 1, login: b"temper".as_slice().into() })
}
fn setting(step: Option<w::SetUpStep>) -> w::Connection {
    w::Connection::SettingUp(w::SettingUp { step, fetched: None })
}
fn row(kind: w::Kind, connection: w::Connection) -> w::ForgeRow {
    w::ForgeRow {
        catching_up: None,
        number: 2,
        host: b"git.example".as_slice().into(),
        kind,
        mode: w::Mode::Owned,
        connection,
        offer: w::Offer::NotOffered,
        first: None,
        starts_with: w::StartsWith::Repository,
        installations: List::with_capacity(0),
        ended: None,
        app: None,
        web: None,
        repositories: List::with_capacity(0),
        owned: None,
        admin: false,
        ended_stop: None,
        read_only: false,
        makings: List::with_capacity(0),
    }
}
fn append(out: &mut Queue<Request>, mut more: Queue<Request>) {
    while let Some(request) = more.pop() {
        out.push(request);
    }
}
pub(super) fn accounts(usable: bool) -> c::Accounts {
    let mut accounts = List::with_capacity(1);
    if usable {
        accounts
            .push(c::AccountLine {
                list: None,
                number: 1,
                place: 1,
                uses: None,
                plan: false,
                provider: Some(18),
                provider_name: Some(c::DocumentText::complete(c::Text::new(b"openai".as_slice().into(), 32).unwrap())),
                manage_usage: None,
                display: c::DocumentText::complete(c::Text::new(b"Model".as_slice().into(), 32).unwrap()),
                holder: c::AccountHolder::Party(73),
                sources: List::from_boxed(Box::new([c::AccountSource {
                    name: None,
                    number: 1,
                    place: 1,
                    kind: c::AccountKind::Key,
                    state: c::AccountState::Granted,
                    usable,
                    expiring: false,
                    attention: false,
                    spent_until: None,
                }])),
                facts: List::with_capacity(0),
                cut: false,
            })
            .unwrap();
    }
    c::Accounts {
        program_hosts: List::with_capacity(0),
        accounts,
        signing: List::with_capacity(0),
        lendable: false,
        lending: None,
        lent_end: None,
        last_end: None,
        usable,
        settled: true,
        cut: false,
        readiness: List::with_capacity(0),
        readiness_cut: false,
    }
}
// Watches and reads are answered only through the root's public deliveries.
fn welcome_root(rows: &[w::ForgeRow], linked: bool, model: Option<bool>, playground: Option<u16>) -> Domain {
    if let Some(usable) = model {
        return welcome_read(rows, linked, Some(accounts(usable)), playground);
    }
    welcome_read(rows, linked, None, playground)
}

pub(super) fn lending_root(kind: Option<c::AccountKind>) -> Domain {
    let mut document = accounts(kind.is_some());
    if let Some(kind) = kind {
        for row in document.accounts.iter_mut() {
            row.plan = kind == c::AccountKind::SignIn;
            let provider = if kind == c::AccountKind::Program { b"anthropic".as_slice() } else { b"openai" };
            row.provider_name = Some(c::DocumentText::complete(c::Text::new(provider.into(), 32).unwrap()));
            for source in row.sources.iter_mut() {
                source.kind = kind;
                source.name = Some(b"work".as_slice().into());
            }
        }
    }
    welcome_read(&[row(w::Kind::Forgejo, connected())], false, Some(document), None)
}

fn welcome_read(rows: &[w::ForgeRow], linked: bool, model: Option<c::Accounts>, playground: Option<u16>) -> Domain {
    welcome_read_with_watches(rows, linked, model, playground).0
}

struct WelcomeWatches {
    accounts: skein_lib::Token,
    forges: skein_lib::Token,
    deployment: Option<skein_lib::Token>,
}

#[expect(clippy::manual_map, reason = "the fixture answers the optional playground without a closure")]
#[expect(clippy::too_many_lines, reason = "the welcome fixture answers its independent reads and watches together")]
fn welcome_read_with_watches(
    rows: &[w::ForgeRow],
    linked: bool,
    model: Option<c::Accounts>,
    playground: Option<u16>,
) -> (Domain, WelcomeWatches) {
    let mut root = f::signed_out();
    let mut accounts_watch = None;
    let mut out = f::event(
        &mut root,
        Event::Start {
            address: Address::Welcome { step: d::Step::WelcomeAsked },
            kept: List::with_capacity(0),
            with: Some(jig_client::With::Transport),
        },
    );
    append(&mut out, f::client(&mut root, jig_client::Event::Up { up: Up::Served { served: true } }));
    let me_opened = {
        let mut me = f::me(&[]);
        me.deployment_role = Some(c::HeldRole::Owner);
        Up::Watched { watch: skein_lib::Token::new(0), event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))) }
    };
    let mut me_output = f::client(&mut root, jig_client::Event::Up { up: me_opened });
    while let Some(request) = me_output.pop() {
        out.push(request);
    }
    let mut forges = None;
    let mut deployment = None;
    while let Some(request) = out.pop() {
        let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request else { continue };
        let up = match down {
            jig_client::Down::Open { watch, subject: jig_client::Watchable::Jig(c::Subject::Accounts), .. } => {
                accounts_watch = Some(watch);
                let Some(accounts) = &model else { continue };
                Up::Watched {
                    watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Accounts(Box::new(accounts.clone()))),
                }
            }
            jig_client::Down::Open { watch, subject: jig_client::Watchable::Jig(c::Subject::Deployment), .. } => {
                deployment = Some(watch);
                continue;
            }
            jig_client::Down::Open { watch, subject, .. }
                if Some(&subject) == d::forge::forges::watch(&f::limits().forge).as_ref() =>
            {
                forges = Some(watch);
                Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::forges(&w::Forges {
                            playground_revision: 0,
                            forges: List::from_boxed(rows.into()),
                            full: List::with_capacity(0),
                            linked,
                        }),
                    },
                    digest: [0; 32],
                }
            }
            jig_client::Down::Read { read, what: jig_client::Readable::Family { record, .. } } => {
                let Some(_) = model else { continue };
                let record = match &wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read {
                    w::Read::Deployment => Some(wire::deployment_answer(&w::DeploymentAnswer {
                        push: None,
                        welcome: true,
                        owned: true,
                        program_login: None,
                    })),
                    w::Read::Playground => match playground {
                        Some(forge) => Some(wire::playground_answer(&w::PlaygroundAnswer {
                            tours: List::with_capacity(0),
                            state: w::PlaygroundState::Running,
                            project: None,
                            forge,
                            provider: 17,
                            owner: b"demo".as_slice().into(),
                            name: b"demo".as_slice().into(),
                            cues: List::with_capacity(0),
                        })),
                        None => None,
                    },
                    w::Read::Restart => {
                        Some(wire::restart_answer(&w::RestartAnswer { rows: List::with_capacity(0), more: 0 }))
                    }
                    w::Read::Limits(_)
                    | w::Read::LimitHolds(_)
                    | w::Read::Setting(_)
                    | w::Read::Finding(_)
                    | w::Read::History(_)
                    | w::Read::Milestone(_)
                    | w::Read::ProposalItems(_)
                    | w::Read::RevisionSetting(_)
                    | w::Read::ProgramEnvironment
                    | w::Read::View(_)
                    | w::Read::Ways(_)
                    | w::Read::TaskDetails(_)
                    | w::Read::DocumentsShow(_)
                    | w::Read::DocumentsVersions(_)
                    | w::Read::HandedFile(_)
                    | w::Read::CopyChanges(_)
                    | w::Read::WaysBatch(_)
                    | w::Read::Chats(_)
                    | w::Read::Copy(_) => continue,
                };
                Up::ReadDone { read, result: jig_client::Readout::Family { family: wire::FORGE, record } }
            }
            jig_client::Down::Open { watch, .. } => Up::WatchEnded { watch, end: c::WatchEnd::Unknown },
            jig_client::Down::Save { .. }
            | jig_client::Down::Erase { .. }
            | jig_client::Down::Send { .. }
            | jig_client::Down::Continue { .. }
            | jig_client::Down::Close { .. }
            | jig_client::Down::Read { .. } => continue,
        };
        append(&mut out, f::client(&mut root, jig_client::Event::Up { up }));
    }
    assert_eq!(root.forge().linked(), Some(linked), "the fixture delivered the forges document");
    (
        root,
        WelcomeWatches {
            accounts: accounts_watch.expect("account watch opened"),
            forges: forges.expect("forges watch"),
            deployment,
        },
    )
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the stage golden table embeds its frames")]
fn the_starting_box_welcomes_are_their_goldens() {
    use crate::BoxStage;
    const WIDE: skein_ui_screen::Size = skein_ui_screen::Size { columns: 150, rows: 39 };
    let fetching = BoxStage::Fetching { done: 15_400_000, total: Some(24_100_000) };
    let waiting = BoxStage::Fetching { done: 5_000_000, total: Some(24_100_000) };
    let without_size = BoxStage::Fetching { done: 12_300_000, total: None };
    let root = f::signed_out();
    let rows = [
        (
            "welcome-finding-80x24-dark",
            BoxStage::Finding,
            (0, 0),
            FULL,
            include_bytes!("golden/welcome-finding-80x24-dark.txt").as_slice(),
        ),
        (
            "welcome-fetching-80x24-dark",
            fetching.clone(),
            (17_600, 17_600),
            FULL,
            include_bytes!("golden/welcome-fetching-80x24-dark.txt").as_slice(),
        ),
        (
            "welcome-fetching-150x39-dark",
            fetching,
            (17_600, 17_600),
            WIDE,
            include_bytes!("golden/welcome-fetching-150x39-dark.txt").as_slice(),
        ),
        (
            "welcome-waiting-80x24-dark",
            waiting,
            (2_000, 17_100),
            FULL,
            include_bytes!("golden/welcome-waiting-80x24-dark.txt").as_slice(),
        ),
        (
            "welcome-fetching-unsized-80x24-dark",
            without_size,
            (1_000, 1_000),
            FULL,
            include_bytes!("golden/welcome-fetching-unsized-80x24-dark.txt").as_slice(),
        ),
        (
            "welcome-starting-80x24-dark",
            BoxStage::Starting,
            (0, 0),
            FULL,
            include_bytes!("golden/welcome-starting-80x24-dark.txt").as_slice(),
        ),
        (
            "welcome-failed-80x24-dark",
            BoxStage::Failed { why: b"WHY".as_slice().into() },
            (0, 0),
            FULL,
            include_bytes!("golden/welcome-failed-80x24-dark.txt").as_slice(),
        ),
    ];
    let mut views = List::with_capacity(u32::try_from(rows.len()).unwrap());
    for (_, stage, (reported, drawn), size, _) in &rows {
        let mut tui = front(None);
        tui.step(Told::Size { columns: size.columns });
        tui.step(Told::Local { local: Local::Signing });
        if let BoxStage::Fetching { total, .. } = stage {
            download::fetch(&mut tui, 0, *total, 0);
            if total.is_some() {
                download::fetch(&mut tui, 241_000, *total, 0);
            }
        }
        tui.step(Told::Stage { stage: stage.clone(), at: download::wall(*reported) });
        if *stage == BoxStage::Starting {
            tui.step(Told::BoxLine { line: BoxLine::Log { line: b"23:32:06Z Starting serve".as_slice().into() } });
        }
        let mut view = f::view_of(f::words());
        at(&mut view, &root, &tui, download::wall(*drawn));
        super::limits::fits(view.tree(), &crate::limits(&f::limits(), &skein_ui::Limits::EMPTY, 512).unwrap());
        views.push(view).unwrap();
    }
    let mut checks = List::with_capacity(u32::try_from(rows.len()).unwrap());
    for ((name, _, _, size, want), view) in rows.iter().zip(&views) {
        checks
            .push(goldens::Golden {
                name,
                tree: view.tree(),
                scheme: Scheme::Dark,
                background: Some(crate::theme::palette(Scheme::Dark)[0].1),
                size: *size,
                focus: skein_ui_screen::Focus::default(),
                want,
            })
            .unwrap();
    }
    goldens::check(checks.as_slice());
    startup_details();
}

fn startup_details() {
    let signed_out = f::signed_out();
    let mut tui = front(None);
    tui.step(Told::Local { local: Local::Signing });
    tui.step(Told::Stage { stage: crate::BoxStage::Failed { why: b"\xff\x80".as_slice().into() }, at: f::NOW });
    let view = build(&signed_out, &tui);
    f::find(view.tree(), Role::Paragraph, "temper-box could not start: ��".as_bytes());
    let mut tui = front(None);
    tui.step(Told::Local { local: Local::Signing });
    tui.step(Told::Stage { stage: crate::BoxStage::Failed { why: Box::new([0xff; 513]) }, at: f::NOW });
    let view = build(&signed_out, &tui);
    super::limits::fits(view.tree(), &crate::limits(&f::limits(), &skein_ui::Limits::EMPTY, 512).unwrap());
}

const PART_NOTICE: &[u8] = b"This couldn't be shown: it's too large to read.";

fn terminal_watch_event(root: &mut Domain, watch: skein_lib::Token, event: c::WatchEvent) {
    f::client(root, jig_client::Event::Up { up: Up::Watched { watch, event } });
}
fn terminal_receiving_limit(root: &mut Domain, watch: skein_lib::Token, field: &'static str) {
    terminal_watch_event(
        root,
        watch,
        c::WatchEvent::TooLarge { refused: jig_client::TooLarge { field, bound: 16 }, digest: Some([9; 32]) },
    );
}
fn terminal_notice(tree: &skein_ui::Tree, detail: &[u8]) {
    let status = f::find(tree, Role::Paragraph, PART_NOTICE);
    let reason = f::find(tree, Role::Paragraph, detail);
    assert_eq!(
        f::index(tree, reason.id),
        f::index(tree, status.id).checked_add(usize::try_from(status.size).unwrap()).unwrap()
    );
    for node in tree.nodes() {
        assert!(node.role != Role::Disclosure || node.name.as_deref() != Some(b"Details"));
    }
    f::find(tree, Role::Status, "● Live".as_bytes());
}

fn welcome_item<'a>(tree: &'a skein_ui::Tree, label: &[u8]) -> &'a skein_ui::Node {
    for node in tree.nodes() {
        if node.role == Role::Item && f::text(tree, node).starts_with(label) {
            return node;
        }
    }
    panic!("welcome step {label:?} not found");
}

#[test]
fn welcome_prints_the_model_refusal_under_its_step_and_heals() {
    let (mut root, watches) =
        welcome_read_with_watches(&[row(w::Kind::Forgejo, connected())], true, Some(accounts(true)), None);
    welcome_model_refusal(
        &mut root,
        watches.accounts,
        "Accounts.accounts",
        b"Model: Accounts.accounts passes its bound of 16.",
        c::Delivery::Accounts(Box::new(accounts(true))),
    );
}

#[test]
fn welcome_prints_and_heals_the_owner_deployment_refusal() {
    let forge = row(w::Kind::Forgejo, connected());
    let playground = Some(forge.number);
    let (mut root, watches) = welcome_read_with_watches(&[forge], true, Some(accounts(true)), playground);
    let bounds = jig_client_protocol_link::Limits::new(f::limits().client.domain, 8).unwrap();
    let deployment = jig_client_protocol_link::translate::documents::deployment(
        jig_client_test_records::owner_deployment_record(),
        &bounds,
    )
    .unwrap();
    welcome_model_refusal(
        &mut root,
        watches.deployment.expect("owner's deployment watch"),
        "Deployment.accounts",
        b"Model: Deployment.accounts passes its bound of 16.",
        c::Delivery::Deployment(Box::new(deployment)),
    );
}

fn welcome_model_refusal(
    root: &mut Domain,
    watch: skein_lib::Token,
    field: &'static str,
    detail: &[u8],
    delivery: c::Delivery,
) {
    let tui = front(Some(PRINTED));
    let before = build(root, &tui);
    let model = welcome_item(before.tree(), b"3 Model");
    assert!(model.styles.as_slice().contains(&look::STEP_DONE));
    terminal_receiving_limit(root, watch, field);
    let refused = build(root, &tui);
    let tree = refused.tree();
    terminal_notice(tree, detail);
    let model = welcome_item(tree, b"3 Model");
    let line = f::find(tree, Role::Paragraph, PART_NOTICE);
    let start = f::index(tree, model.id);
    let through = start.checked_add(usize::try_from(model.size).unwrap()).unwrap();
    assert_eq!(f::index(tree, line.id), through);
    assert!(!model.styles.as_slice().contains(&look::STEP_DONE));
    assert!(welcome_item(tree, b"2 Forge").styles.as_slice().contains(&look::STEP_DONE));
    terminal_watch_event(root, watch, c::WatchEvent::Delivered(delivery));
    let healed = build(root, &tui);
    assert!(welcome_item(healed.tree(), b"3 Model").styles.as_slice().contains(&look::STEP_DONE));
    for node in healed.tree().nodes() {
        assert_ne!(node.name.as_deref(), Some(PART_NOTICE));
    }
}

#[test]
fn the_offered_terminal_prints_its_login_refusal_even_before_a_delivery() {
    const OFFER: u64 = 91;
    let mut root = welcome_root(&[row(w::Kind::Forgejo, connected())], true, Some(true), None);
    let down = f::event(&mut root, Event::Lends { terminal: OFFER });
    let mut watch = None;
    for request in &down {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        jig_client::Down::Open {
                            watch: opened,
                            subject: jig_client::Watchable::Jig(c::Subject::Terminal { terminal: OFFER }),
                            ..
                        },
                },
        } = request
        {
            watch = Some(*opened);
        }
    }
    let watch = watch.expect("opened Terminal watch");
    let tui = front(Some(PRINTED));
    terminal_receiving_limit(&mut root, watch, "Terminal.login");
    let refused = build(&root, &tui);
    terminal_notice(refused.tree(), b"Sign in to Claude Code: Terminal.login passes its bound of 16.");
    assert!(welcome_item(refused.tree(), b"3 Model").styles.as_slice().contains(&look::STEP_DONE));

    let login = c::TerminalLogin { number: 1, provider: 18, name: b"work".as_slice().into(), cancelled: false };
    let document = c::Delivery::Terminal(Box::new(c::Terminal { login: Some(login.clone()) }));
    terminal_watch_event(&mut root, watch, c::WatchEvent::Delivered(document.clone()));
    assert_eq!(root.terminal_login(), Some(&login));
    let healed = build(&root, &tui);
    for node in healed.tree().nodes() {
        assert_ne!(node.name.as_deref(), Some(PART_NOTICE));
    }

    terminal_receiving_limit(&mut root, watch, "Terminal.login");
    assert_eq!(root.terminal_login(), Some(&login), "the watch still holds the accepted login");
    terminal_notice(build(&root, &tui).tree(), b"Sign in to Claude Code: Terminal.login passes its bound of 16.");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test compares the rendered lines and their order")]
fn welcome_replaces_the_forge_progress_with_two_lines_and_heals_in_place() {
    let rows = [row(w::Kind::Forgejo, setting(Some(w::SetUpStep::Fetch)))];
    let (mut root, watches) = welcome_read_with_watches(&rows, false, Some(accounts(true)), None);
    let watch = watches.forges;
    let tui = front(None);
    let mut view = build(&root, &tui);
    let fetching = crate::words::Word::Fetching;
    let words = f::words();
    let expected = words.say(fetching, &[]);
    f::find(view.tree(), Role::Text, &expected);

    let up = temper_client_view_kit::oversized_family(watch, 16);
    f::client(&mut root, jig_client::Event::Up { up });
    at(&mut view, &root, &tui, f::NOW);
    let line = b"This couldn't be shown: it's too large to read.";
    let details = b"Forge: Owned.record passes its bound of 16.";
    let lines = body(view.tree());
    assert!(lines.as_slice().windows(2).any(|p| p[0].as_ref() == line && p[1].as_ref() == details));
    assert!(!view.tree().nodes().iter().any(|node| f::text(view.tree(), node).as_ref() == expected.as_ref()));
    assert!(lines.as_slice().iter().any(|s| s.starts_with(b"3 Model")), "the next step still draws");

    let up = Up::FamilyDelivered {
        watch,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::forges(&w::Forges {
                playground_revision: 0,
                forges: List::from_boxed(Box::new(rows)),
                full: List::with_capacity(0),
                linked: false,
            }),
        },
        digest: [2; 32],
    };
    f::client(&mut root, jig_client::Event::Up { up });
    at(&mut view, &root, &tui, f::NOW);
    assert!(!body(view.tree()).as_slice().iter().any(|s| s.as_ref() == line));
    f::find(view.tree(), Role::Text, &expected);
}
