//! How work runs' parts in both shells (temper/docs/design/client/pages/settings.md, 2).
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary tests inspect semantic drawings and terminal lines"
)]
use super::fixtures as f;
use crate::{look, paths};
use jig_client::{Down, Up, contract as c};
use skein_lib::{List, Queue, Token};
use skein_ui::{Act, Role, State};
use skein_ui::{Node, Style, Tree};
use temper_client_domain::{self as d, Address, pages};
use temper_client_protocol_wire::{self as wire, v1 as w};

mod ways_edit;

const CHANGE: &str =
    "Ask temper to change any of it, in words; an owner accepts its proposal, and new work follows it.";
const REVIEW: u32 = 3;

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
fn up(root: &mut d::Domain, up: Up) {
    event(root, d::Event::Client { event: jig_client::Event::Up { up } });
}
struct Case {
    name: &'static str,
    read: u8,
    heading: &'static str,
    lede: &'static str,
    may_change: bool,
    asking: bool,
    open: bool,
    roles: Option<bool>,
}
#[expect(clippy::too_many_lines, reason = "one fixture delivers the project, budget and ways watch for each state")]
fn fixture(case: &Case) -> (d::Domain, Token) {
    let (mut root, me, _, _, _, _, _, _) = f::root_at_with_values(
        Address::Home { project: f::PROJECT },
        &f::domain_limits(),
        b"Shop",
        None,
        None,
        None,
        Some(&[]),
        false,
    );
    let mut offered = root.pages().me(root.client()).unwrap().clone();
    if case.asking {
        offered = f::asking_me(offered);
    }
    let stock = f::chat::messaging_root();
    let mut goal = stock.pages().me(stock.client()).unwrap().projects.get(0).unwrap().templates.get(0).unwrap().clone();
    goal.number = 11;
    goal.tracked = Some(1);
    let mut templates = List::uncapped();
    for template in &offered.projects.get(0).unwrap().templates {
        templates.push(template.clone()).unwrap();
    }
    templates.push(goal).unwrap();
    offered.projects.get_mut(0).unwrap().templates = templates;
    f::deliver_me(&mut root, me, offered);
    up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
    let out = event(&mut root, d::Event::Went { place: d::Place::Address(Address::Settings { project: f::PROJECT }) });
    if let Some(populated) = case.roles {
        let read = out
            .iter()
            .find_map(|request| {
                if let d::Request::Unlinked {
                    request:
                        jig_client::UnlinkedRequest::Down {
                            down: Down::Read { read, what: jig_client::Readable::Family { record, .. } },
                        },
                } = request
                    && let w::Read::View(view) = &wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
                    && view.address.as_ref() == b"roles"
                {
                    Some(*read)
                } else {
                    None
                }
            })
            .expect("roles read on Settings");
        let roles = if populated {
            [
                (7, "Chat", "For each chat"),
                (2, "Coding agent", "For each change"),
                (9, "Status agent", "When you look at Home after landings or findings"),
            ]
            .into_iter()
            .map(|(charter, name, who)| {
                let mut facts = vec![("Can", "read; never merge"), ("Asked to", "Help the person.")];
                if charter != 2 {
                    facts.insert(0, ("Model", "The model · high"));
                }
                w::CharterView {
                    charter,
                    card: w::Card {
                        line: None,
                        name: name.as_bytes().into(),
                        who: who.as_bytes().into(),
                        facts: List::from_boxed(
                            facts
                                .into_iter()
                                .map(|(label, value)| w::Fact {
                                    label: label.as_bytes().into(),
                                    value: value.as_bytes().into(),
                                })
                                .collect(),
                        ),
                    },
                }
            })
            .collect()
        } else {
            Box::default()
        };
        let view = w::View::Roles(w::RolesView { roles: List::from_boxed(roles) });
        let answer = w::ViewAnswer { view };
        up(
            &mut root,
            Up::ReadDone {
                read,
                result: jig_client::Readout::Family { family: wire::FORGE, record: Some(wire::view_answer(&answer)) },
            },
        );
    }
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
        .expect("ways watch on Settings");
    if case.read == 1 {
        up(&mut root, Up::WatchEnded { watch, end: c::WatchEnd::Closed });
    } else if case.read == 2 {
        let panel = w::WaysPanel {
            rules: w::PathRules { rows: List::with_capacity(0), note: Box::new([]) },
            project: f::PROJECT,
            own: path(),
            may_change: case.may_change,
            files: List::with_capacity(0),
            offered: List::with_capacity(0),
            gallery: List::with_capacity(0),
            writing: None,
            own_ways: true,
            written_default: None,
            classes: None,
        };
        up(
            &mut root,
            Up::FamilyDelivered {
                watch,
                record: jig_client::Family {
                    family: wire::FORGE,
                    version: wire::CLIENT_VERSION,
                    bytes: wire::ways_panel(&panel),
                },
                digest: [0; 32],
            },
        );
        if case.open {
            event(
                &mut root,
                d::Event::Act { action: d::Action::Pages(pages::Act::WayStop { project: f::PROJECT, stop: REVIEW }) },
            );
        }
    }
    (root, watch)
}
fn path() -> w::BranchPath {
    use w::{
        Actor::{Agent, Bar, Code, Person},
        PathStep as S,
    };
    let rows = [
        (Person, S::Ask, "you ask", "the person"),
        (Agent, S::Produce, "produce", "the coding agent"),
        (Code, S::Check, "check", "CI"),
        (Agent, S::Review, "review", "the reviewer"),
        (Agent, S::Repair, "repair", "the coding agent"),
        (Code, S::Conflict, "conflict", "the queue"),
        (Bar, S::Branch, "main", ""),
        (Code, S::Verify, "verify", "slow"),
    ];
    let stops = rows
        .into_iter()
        .map(|(actor, step, words, name)| {
            let opens = if step == S::Review {
                w::Opens::Gate(w::OpensGate { number: 1, charter: 4 })
            } else {
                w::Opens::Nothing
            };
            let card = w::Card {
                line: None,
                who: b"from the engine".as_slice().into(),
                name: name.as_bytes().into(),
                facts: List::from_boxed(Box::new([w::Fact {
                    label: b"Can".as_slice().into(),
                    value: b"read, never merge".as_slice().into(),
                }])),
            };
            w::Stop {
                needed: step == S::Repair || step == S::Conflict,
                over: if step == S::Repair { b"tests, review".as_slice().into() } else { Box::default() },
                actor,
                step,
                words: words.as_bytes().into(),
                opens,
                card,
            }
        })
        .collect();
    w::BranchPath {
        gathered: None,
        repository: None,
        branch: b"main".as_slice().into(),
        stops: List::from_boxed(stops),
    }
}
fn view(root: &d::Domain, browser: bool) -> crate::View {
    let words = if browser { f::browser_words() } else { f::words() };
    let limits = crate::Limits::of(&f::domain_limits(), &words).unwrap();
    let mut view = crate::View::new(&limits, &f::domain_limits(), words, f::FORGE);
    f::build(&mut view, root);
    view
}

fn own_way() -> Case {
    Case {
        name: "own way",
        read: 2,
        heading: "A way of its own",
        lede: "Shop runs settings of its own, drawn below.",
        may_change: true,
        asking: true,
        open: false,
        roles: None,
    }
}

#[test]
fn settings_intro_uses_the_ways_dismissal_not_home_or_skip() {
    const OTHER_PROJECT: u32 = 95;
    let mut page = f::ReadPage::new(Address::Models { project: f::PROJECT });
    page.event(d::Event::Went { place: d::Place::Address(Address::Settings { project: f::PROJECT }) });
    let watch = f::home::ways_watch(&page.out).expect("Settings opens ways without Home");
    f::home::deliver_ways(&mut page.root, watch, &f::home::starter_ways(false));
    let skip = w::PersonFact::ToBegin(w::ToBegin { project: f::PROJECT });
    for kept in [false, true] {
        let project = if kept { f::PROJECT } else { OTHER_PROJECT };
        let dismissal = w::PersonFact::Ways(w::WaysKept { project });
        super::home::dismissals(&mut page, Box::new([skip.clone(), dismissal]));
        assert!(page.root.pages().home().is_none());
        assert_eq!(pages::home::project_ways_step(&page.root, f::PROJECT), Some(kept));
        let (heading, lede) = if kept {
            ("A way of its own", "Shop runs settings of its own, drawn below.")
        } else {
            (
                "Talk first, then pick how it runs",
                "Once a chat's work takes shape, it offers one of these ways; you accept, and code runs it. They're plain files you can keep, change or add to, now or any time.",
            )
        };
        for browser in [false, true] {
            let view = view(&page.root, browser);
            let intro = styled(view.tree(), look::SETTINGS_INTRO);
            named(intro, Role::Heading { level: 1 }, heading.as_bytes());
            named(intro, Role::Paragraph, lede.as_bytes());
            assert_eq!(intro.iter().any(|node| node.name.as_deref() == Some(b"Optional")), !kept);
            if !kept {
                named(intro, Role::Paragraph, "Shop · how work runs".as_bytes());
            }
            if !browser {
                let printed = super::home::printed(&view);
                assert!(skein_lib::bytes::find(&printed, heading.as_bytes()).is_some());
                assert!(skein_lib::bytes::find(&printed, lede.as_bytes()).is_some());
            }
        }
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one state table checks the page's heading, drawing, budget and shared controls in both shells"
)]
fn parts_draw_the_projects_own_way_and_path() {
    for case in [
        Case { name: "reading", read: 0, heading: "How work runs in Shop.", lede: "", ..own_way() },
        Case { name: "ended", read: 1, heading: "How work runs in Shop.", lede: "", ..own_way() },
        own_way(),
        Case { name: "roles", roles: Some(true), ..own_way() },
        Case { name: "empty roles", roles: Some(false), ..own_way() },
        Case { name: "open reviewer", open: true, ..own_way() },
        Case { name: "member", may_change: false, ..own_way() },
        Case { name: "Ask absent", asking: false, ..own_way() },
    ] {
        let (root, _) = fixture(&case);
        for (browser, mut view) in [view(&root, false), view(&root, true)].into_iter().enumerate() {
            let tree = view.tree();
            assert_eq!(skein_ui::outline::check(tree), None, "{}", case.name);
            let main = subtree(tree, tree.nodes().iter().find(|n| n.role == Role::Main).unwrap());
            named(main, Role::Heading { level: 1 }, case.heading.as_bytes());
            let lede = if case.lede.is_empty() { CHANGE } else { case.lede };
            named(styled(tree, look::SETTINGS_INTRO), Role::Paragraph, lede.as_bytes());
            assert!(styled(tree, look::SETTINGS_COL)[0].styles.as_slice().contains(&look::HOW_WIDE));
            assert_eq!(main.iter().any(|n| n.name.as_deref() == Some(b"Ask temper to change this")), case.asking);
            let headings: Vec<_> = main
                .iter()
                .filter(|n| n.role == Role::Heading { level: 2 })
                .map(|n| n.name.as_deref().unwrap())
                .collect();
            let mut expected = vec![b"The path of a change".as_slice(), b"What reaches you"];
            if case.roles == Some(true) {
                expected.push(b"Roles");
            }
            assert_eq!(headings, expected, "{}", case.name);
            for removed in
                [b"Status".as_slice(), b"Funds", b"Telling you", b"Not built yet: this is what temper does today."]
            {
                assert!(!main.iter().any(|n| n.name.as_deref() == Some(removed)));
            }
            let mut role_links = Vec::new();
            if case.roles == Some(true) {
                named(main, Role::Text, b"every agent Shop runs");
                let rows = children(styled(tree, look::HOW_ROLES));
                assert_eq!(
                    rows.iter().map(|row| row.name.as_deref().unwrap()).collect::<Vec<_>>(),
                    [b"Chat".as_slice(), b"Coding agent", b"Status agent"]
                );
                for (row, (charter, who, model)) in rows.into_iter().zip([
                    (7, "For each chat", true),
                    (2, "For each change", false),
                    (9, "When you look at Home after landings or findings", true),
                ]) {
                    assert_eq!(row.role, Role::Disclosure);
                    assert_eq!(row.description.as_deref(), Some(who.as_bytes()));
                    assert!(!row.states.as_slice().contains(&State::Expanded), "starts closed");
                    let opened = subtree(tree, row);
                    assert_eq!(
                        opened
                            .iter()
                            .filter(|node| node.role == Role::Term)
                            .map(|node| node.name.as_deref().unwrap())
                            .collect::<Vec<_>>(),
                        if model {
                            vec![b"Model".as_slice(), b"Can", b"Asked to"]
                        } else {
                            vec![b"Can".as_slice(), b"Asked to"]
                        }
                    );
                    named(opened, Role::Description, b"read; never merge");
                    named(opened, Role::Description, b"Help the person.");
                    if model {
                        named(opened, Role::Description, "The model · high".as_bytes());
                    }
                    let link = named(opened, Role::Link, "Read its instructions ›".as_bytes());
                    role_links.push((link.id, charter));
                }
            } else {
                assert!(!main.iter().any(|node| node.styles.as_slice().contains(&look::HOW_ROLES)));
            }
            if case.read < 2 {
                assert!(!main.iter().any(|n| n.role == Role::Table || n.role == Role::Tabs));
                assert_eq!(
                    main.iter().any(|n| n.name.as_deref() == Some(b"The ways can't be read now.")),
                    case.read == 1
                );
                continue;
            }
            assert_eq!(f::nodes_text(styled(tree, look::HOW_WAY)).as_ref(), b"the way: its own");
            assert!(!main.iter().any(|n| [Role::Tabs, Role::Tab, Role::Menu, Role::MenuItem].contains(&n.role)));
            assert!(!main.iter().any(|n| n.styles.as_slice().contains(&look::WAY_ASK)));
            for absent in [b"Keep it".as_slice(), b"Use this", b"Stock ways", b"Stock ways:"] {
                assert!(!main.iter().any(|n| n.name.as_deref() == Some(absent)), "absent: {absent:?}");
            }
            let line = b"Shop runs settings of its own.";
            let head = styled(tree, look::WAY_HEAD);
            assert_eq!(f::nodes_text(styled(tree, look::WAY_LINE)).as_ref(), line, "{}", case.name);
            let head_children = children(head);
            assert_eq!(head_children.len(), 1);
            assert!(head_children[0].styles.as_slice().contains(&look::WAY_LINE));
            let panel = styled(tree, look::WAYS_PANEL);
            assert_eq!(panel[0].name.as_deref(), Some(b"How work runs".as_slice()));
            assert!(!panel.iter().any(|n| n.role == Role::Table));
            assert!(!panel.iter().any(|n| n.role == Role::Button
                && (n.name.as_deref() == Some(b"Keep it") || n.name.as_deref() == Some(b"Use this"))));
            assert!(
                main.iter().position(|n| n.id == head[0].id).unwrap()
                    < main.iter().position(|n| n.id == panel[0].id).unwrap()
            );
            let drawing = panel
                .iter()
                .find(|n| n.drawing.as_ref().is_some_and(|d| d.kind == paths::KIND))
                .expect("shown way has a path drawing");
            let mut scene = skein_ui::scene::Scene::new(&view.limits().tree);
            assert!(paths::draw(paths::KIND, &drawing.drawing.as_ref().unwrap().data, 720, 0, &mut scene));
            assert_eq!(
                scene.height(),
                Some(if case.open { 154 } else { 140 }),
                "open card has 14 pixels for its caret"
            );
            assert_eq!(
                (0..scene.marks().len())
                    .any(|index| scene.styles(u32::try_from(index).unwrap()).contains(&look::WAYS_CARET)),
                case.open
            );
            let drawing_id = drawing.id;
            let fallback = subtree(tree, drawing);
            let expected = [
                "you ask, a person",
                "produce, an agent",
                "check, code",
                "review, an agent",
                "repair, an agent, when needed (tests, review)",
                "conflict, code, when needed",
                "main, a branch",
                "verify, code",
            ];
            assert_eq!(
                fallback
                    .iter()
                    .filter(|n| n.role == Role::Item)
                    .map(|n| core::str::from_utf8(n.name.as_deref().unwrap()).unwrap())
                    .collect::<Vec<_>>(),
                expected
            );
            let mut buttons = Vec::new();
            for (index, item) in fallback.iter().filter(|n| n.role == Role::Item).enumerate() {
                let content = children(subtree(tree, item));
                if index == 6 {
                    assert_eq!(content[0].role, Role::Text, "a branch bar has no act");
                } else {
                    let button = content[0];
                    assert_eq!(button.role, Role::Button);
                    assert_eq!(button.name, item.name);
                    assert_eq!(
                        button.states.as_slice().contains(&State::Expanded),
                        case.open && index == usize::try_from(REVIEW).unwrap()
                    );
                    buttons.push((button.id, u32::try_from(index).unwrap()));
                }
            }
            let foot = children(styled(tree, look::WAYS_FOOT));
            assert_eq!(foot.len(), 1, "the legend has no act beside it");
            assert!(foot[0].styles.as_slice().contains(&look::WAYS_LEGEND));
            assert_eq!(
                f::nodes_text(styled(tree, look::WAYS_LEGEND)).as_ref(),
                if browser == 1 {
                    b"agentwhen neededpersoncodeno merge tool above".as_slice()
                } else {
                    b"agent, when needed, person, code; no merge tool above".as_slice()
                }
            );
            let panel_children = children(panel);
            let drawing_at = panel_children.iter().position(|n| n.id == drawing.id).unwrap();
            assert!(
                panel_children[drawing_at + 1 + usize::from(case.open)].styles.as_slice().contains(&look::WAYS_FOOT)
            );
            if case.open {
                assert!(
                    panel_children[drawing_at + 1].styles.as_slice().contains(&look::WAYS_ZOOM),
                    "card follows drawing, leaving its caret's room"
                );
            }
            assert_eq!(main.iter().any(|n| n.styles.as_slice().contains(&look::WAYS_ZOOM)), case.open);
            if case.open {
                named(main, Role::Link, "Open the reviewer ›".as_bytes());
            }
            if browser == 0 {
                let mut print = skein_ui_text::Print::new(&view.limits().tree).unwrap();
                skein_ui_text::render(tree, b"temper", None, &mut print);
                let text = core::str::from_utf8(print.text.as_slice()).unwrap();
                let lines: Vec<_> = text.lines().collect();
                let actual: Vec<_> = lines
                    .iter()
                    .filter_map(|line| expected.iter().find(|words| line.contains(**words)).copied())
                    .collect();
                assert_eq!(actual, expected, "one fallback line per stop, in path order: {text}");
                if case.roles == Some(true) {
                    let mut after = 0;
                    for name in ["Chat", "Coding agent", "Status agent"] {
                        after += text[after..].find(name).expect("role prints in order") + name.len();
                    }
                    assert!(text.contains("Read its instructions ›"));
                }
                if case.open {
                    assert!(text.contains("Open the reviewer ›"));
                }
                let mut ordered = vec![core::str::from_utf8(line).unwrap(), expected[0]];
                if case.open {
                    ordered.push("Open the reviewer ›");
                }
                ordered.push("agent, when needed, person, code; no merge tool above");
                assert!(!text.contains("Stock ways:"));
                let mut after = text.find("The path of a change").unwrap();
                for part in ordered {
                    after += text[after..].find(part).unwrap_or_else(|| panic!("missing ordered {part}: {text}"))
                        + part.len();
                }
            }
            for (id, charter) in role_links {
                assert_eq!(
                    crate::act(&mut view, id, Act::Press),
                    Some(d::Action::Pages(pages::Act::Go { address: Address::Role { project: f::PROJECT, charter } }))
                );
            }
            assert_eq!(
                crate::act(&mut view, drawing_id, Act::Drawing { data: Box::new([u8::try_from(REVIEW).unwrap()]) }),
                Some(d::Action::Pages(pages::Act::WayStop { project: f::PROJECT, stop: REVIEW }))
            );
            for (id, stop) in buttons {
                assert_eq!(
                    crate::act(&mut view, id, Act::Press),
                    Some(d::Action::Pages(pages::Act::WayStop { project: f::PROJECT, stop }))
                );
            }
            if case.asking {
                let id = named(view.tree().nodes(), Role::Link, b"Ask temper to change this").id;
                assert_eq!(crate::href(&mut view, id).as_deref(), Some(b"/projects/1/ask".as_slice()));
                assert_eq!(
                    crate::act(&mut view, id, Act::Press),
                    Some(d::Action::Pages(pages::Act::Go { address: Address::Ask { project: f::PROJECT } }))
                );
            }
        }
    }
    // The shared page drawing and an unpressed reply read the same wire marks.
    let (mut root, _) = fixture(&own_way());
    event(&mut root, d::Event::Went { place: d::Place::Address(Address::Ask { project: f::PROJECT }) });
    for browser in [false, true] {
        let ask = view(&root, browser);
        let words = if browser { f::browser_words() } else { f::words() };
        let mut builder = skein_ui::Builder::new(&ask.limits().tree);
        let shown = pages::chat::Shown::Drawn(Box::new(w::View::Path(path())));
        crate::views::block(&mut builder, b"path main", Some(&shown), &words);
        let reply = builder.finish();
        for (nodes, pressed) in [(ask.tree().nodes(), true), (reply.nodes(), false)] {
            let drawing = nodes
                .iter()
                .find(|node| node.drawing.as_ref().is_some_and(|d| d.kind == paths::KIND))
                .expect("wire path drawn");
            assert_eq!(drawing.binding.is_some(), pressed);
            for line in [b"conflict, code, when needed".as_slice(), b"repair, an agent, when needed (tests, review)"] {
                named(nodes, Role::Item, line);
            }
        }
    }
}

#[test]
fn rules_draw_the_reads_words_between_reaches_and_roles() {
    let row = |paths: &[u8], review: &[u8], sign_off: &[u8], lands: &[u8]| w::PathRule {
        paths: paths.into(),
        review: review.into(),
        sign_off: sign_off.into(),
        lands: lands.into(),
    };
    let payments = row(b"payments/**", b"an agent", b"two of you", b"once two have signed this head");
    let bare = row(b"src/**", b"", b"", b"on its own");
    for asking in [false, true] {
        let (mut root, watch) = fixture(&Case {
            name: "rules",
            read: 2,
            heading: "",
            lede: "",
            may_change: false,
            asking,
            open: false,
            roles: Some(true),
        });
        for (rows, note, review) in [
            (vec![], b"not drawn without rows".as_slice(), false),
            (vec![bare.clone()], b"".as_slice(), false),
            (vec![bare.clone(), payments.clone()], b"The engine's note, unchanged.".as_slice(), true),
        ] {
            let panel = w::WaysPanel {
                project: f::PROJECT,
                own: path(),
                may_change: false,
                files: List::with_capacity(0),
                offered: List::with_capacity(0),
                gallery: List::with_capacity(0),
                writing: None,
                own_ways: false,
                written_default: None,
                classes: None,
                rules: w::PathRules { rows: List::from_boxed(rows.clone().into_boxed_slice()), note: note.into() },
            };
            up(
                &mut root,
                Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::ways_panel(&panel),
                    },
                    digest: [0; 32],
                },
            );
            for browser in [false, true] {
                let mut page = view(&root, browser);
                let tree = page.tree();
                assert_eq!(skein_ui::outline::check(tree), None);
                let headings: Vec<_> = tree
                    .nodes()
                    .iter()
                    .filter(|n| n.role == Role::Heading { level: 2 })
                    .map(|n| n.name.as_deref().unwrap())
                    .collect();
                if rows.is_empty() {
                    assert!(!headings.contains(&b"Rules by path".as_slice()));
                    assert!(!tree.nodes().iter().any(|n| n.role == Role::Table));
                    continue;
                }
                let at = headings.iter().position(|h| *h == b"Rules by path").unwrap();
                assert_eq!(&headings[at - 1..=at + 1], [b"What reaches you".as_slice(), b"Rules by path", b"Roles"]);
                let scroll = styled(tree, look::HOW_RULES);
                let table = scroll.iter().find(|n| n.role == Role::Table).unwrap();
                let table_nodes = subtree(tree, table);
                assert!(table.styles.as_slice().contains(&look::HOW_TABLE));
                let drawn = children(table_nodes);
                assert_eq!(drawn.len(), rows.len() + 1);
                let headers: Vec<_> = children(subtree(tree, drawn[0]))
                    .into_iter()
                    .map(|n| {
                        assert_eq!(n.role, Role::ColumnHeader);
                        n.name.as_deref().unwrap()
                    })
                    .collect();
                assert_eq!(
                    headers,
                    if review {
                        vec![b"Paths".as_slice(), b"Review", b"Sign-off", b"Lands"]
                    } else {
                        vec![b"Paths".as_slice(), b"Sign-off", b"Lands"]
                    }
                );
                for (drawn, row) in drawn.iter().skip(1).zip(&rows) {
                    assert_eq!(drawn.role, Role::Row);
                    let cells = children(subtree(tree, drawn));
                    assert!(cells.iter().all(|n| n.role == Role::Cell));
                    let mut expected = vec![row.paths.as_ref()];
                    if review {
                        expected.push(if row.review.is_empty() { "–".as_bytes() } else { row.review.as_ref() });
                    }
                    expected.push(if row.sign_off.is_empty() { "–".as_bytes() } else { row.sign_off.as_ref() });
                    expected.push(row.lands.as_ref());
                    assert_eq!(
                        cells.iter().map(|n| f::nodes_text(subtree(tree, n))).collect::<Vec<_>>(),
                        expected.iter().map(|w| Box::<[u8]>::from(*w)).collect::<Vec<_>>()
                    );
                    assert!(cells[0].styles.as_slice().contains(&look::HOW_PATHS));
                    let sign = subtree(tree, cells[if review { 2 } else { 1 }]);
                    assert_eq!(
                        sign.iter().any(|n| n.styles.as_slice().contains(&look::HOW_WHO_PERSON)),
                        !row.sign_off.is_empty()
                    );
                    for cell in &cells {
                        if f::nodes_text(subtree(tree, cell)).as_ref() == "–".as_bytes() {
                            assert!(subtree(tree, cell).iter().any(|n| n.styles.as_slice().contains(&look::HOW_EMPTY)));
                        }
                    }
                }
                let notes: Vec<_> =
                    tree.nodes().iter().filter(|n| n.styles.as_slice().contains(&look::HOW_RULES_NOTE)).collect();
                assert_eq!(notes.len(), usize::from(!note.is_empty()));
                if !note.is_empty() {
                    assert_eq!(notes[0].role, Role::Paragraph);
                    assert_eq!(notes[0].name.as_deref(), Some(note));
                    assert!(
                        tree.nodes().iter().position(|n| n.id == notes[0].id).unwrap()
                            > tree.nodes().iter().position(|n| n.id == table.id).unwrap()
                    );
                }
                let add = tree.nodes().iter().find(|n| n.role == Role::Link && n.name.as_deref() == Some(b"+ A rule"));
                assert_eq!(add.is_some(), asking);
                if let Some(add) = add {
                    let id = add.id;
                    assert!(add.styles.as_slice().contains(&look::HOW_ADD));
                    assert_eq!(crate::href(&mut page, id).as_deref(), Some(b"/projects/1/ask".as_slice()));
                    assert_eq!(
                        crate::act(&mut page, id, Act::Press),
                        Some(d::Action::Pages(pages::Act::Go { address: Address::Ask { project: f::PROJECT } }))
                    );
                }
            }
        }
        up(&mut root, Up::WatchEnded { watch, end: c::WatchEnd::Closed });
        assert!(!view(&root, true).tree().nodes().iter().any(|n| n.name.as_deref() == Some(b"Rules by path")));
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "both shells keep the sentences, markers and section order")]
fn follows_boxes_word_their_facts_and_mark_who_acts() {
    use d::pages::how::{Follow, Landed, Owner, Tier, Tiers};
    for browser in [false, true] {
        let words = if browser { f::browser_words() } else { f::words() };
        for (owner, code, paths, owned, start, touches) in [
            (
                Owner::Named(b"Pat".as_slice().into()),
                false,
                vec![b"src".as_slice(), b"include"],
                ", owned by Pat",
                "Each waits for Pat's word.",
                " that touches src or include",
            ),
            (
                Owner::You,
                false,
                vec![b"src".as_slice(), b"include", b"tests"],
                ", owned by you",
                "Each waits for your word.",
                " that touches src, include or tests",
            ),
            (Owner::Unknown, false, vec![], "", "Each waits for its owner's word.", ""),
            (
                Owner::Named(b"Prover".as_slice().into()),
                false,
                vec![],
                ", owned by Prover",
                "Each waits for Prover's word.",
                "",
            ),
            (
                Owner::Named(b"task 52".as_slice().into()),
                false,
                vec![],
                ", owned by task 52",
                "Each waits for task 52's word.",
                "",
            ),
            (
                Owner::Named(b"Pat".as_slice().into()),
                true,
                vec![b"src".as_slice()],
                ", owned by Pat",
                "Each starts once the one before it has landed.",
                " that touches src",
            ),
        ] {
            let landed = Landed {
                too_large: None,
                follows: Box::new([Follow {
                    source: b"cowsql/vsr".as_slice().into(),
                    source_branch: b"main".as_slice().into(),
                    target: b"cowsql/vsr-rs".as_slice().into(),
                    target_branch: b"main".as_slice().into(),
                    paths: paths.into_iter().map(Box::from).collect(),
                    owner,
                    code_starts: code,
                    workflow: b".forgejo/workflows/vsr-tests.yml".as_slice().into(),
                    lag: 2,
                    parity: b"check passes at abababababab".as_slice().into(),
                    stopped: Some(b"Check missing".as_slice().into()),
                }]),
                tiers: Some(Tiers {
                    branch: b"main".as_slice().into(),
                    tiers: Box::new([
                        Tier {
                            name: b"fuzz".as_slice().into(),
                            checks: Some(b"fuzzing for 6 hours".as_slice().into()),
                        },
                        Tier { name: b"msan".as_slice().into(), checks: None },
                    ]),
                }),
            };
            let mut builder = skein_ui::Builder::new(&f::tree_limits());
            crate::pages::how::draw_follows(&mut builder, &words, &landed);
            let tree = builder.finish();
            let nodes = tree.nodes();
            named(nodes, Role::Heading { level: 2 }, b"What follows a landing");
            named(nodes, Role::Text, b"code triggers, agents judge");
            named(nodes, Role::Heading { level: 3 }, b"cowsql/vsr-rs follows cowsql/vsr");
            named(nodes, Role::Paragraph, format!("Each landing on cowsql/vsr's main{touches} makes a change in cowsql/vsr-rs's main{owned}. {start} Its check: .forgejo/workflows/vsr-tests.yml.").as_bytes());
            named(nodes, Role::Paragraph, "2 behind · check passes at abababababab".as_bytes());
            named(nodes, Role::Paragraph, b"Stopped: Check missing.");
            named(nodes, Role::Heading { level: 3 }, b"Tiers on main");
            named(nodes, Role::Paragraph, b"Code runs each after landings on main: fuzz (fuzzing for 6 hours); msan. A red reaches the goals whose changes landed in it, and their agents repair it.");
            for name in [b"code hears the landing".as_slice(), b"code checks", b"code runs"] {
                assert!(named(nodes, Role::Text, name).styles.as_slice().contains(&look::HOW_WHO_CODE));
            }
            for name in [b"an agent ports".as_slice(), b"an agent repairs"] {
                assert!(named(nodes, Role::Text, name).styles.as_slice().contains(&look::HOW_WHO_AGENT));
            }
            assert_eq!(look::NAMES.style(look::HOW_WHO_CODE), Some(b"temper-how-who-code".as_slice()));
        }
        let mut b = skein_ui::Builder::new(&f::tree_limits());
        crate::pages::how::draw_follows(
            &mut b,
            &words,
            &Landed { too_large: None, follows: Box::default(), tiers: None },
        );
        assert_eq!((b.finish().nodes()).len(), 0);
    }
    let (mut root, ..) = f::root_at_with_values(
        Address::Home { project: f::PROJECT },
        &f::domain_limits(),
        b"Shop",
        None,
        None,
        None,
        Some(&[]),
        false,
    );
    up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
    let out = event(&mut root, d::Event::Went { place: d::Place::Address(Address::Settings { project: f::PROJECT }) });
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
        .unwrap();
    deliver_landing_panel(&mut root, watch, List::with_capacity(0));
    let view = view(&root, true);
    let nodes = view.tree().nodes();
    let headings: Vec<_> = nodes
        .iter()
        .filter(|node| node.role == Role::Heading { level: 2 })
        .map(|node| node.name.as_deref().unwrap())
        .collect();
    assert!(
        headings.iter().position(|name| *name == b"What reaches you").unwrap()
            < headings.iter().position(|name| *name == b"What follows a landing").unwrap()
    );
    named(nodes, Role::Text, b"code triggers, agents judge");
}

const FILES: &[u8] = b"Gates and tiers from files";
const FILES_HEAD: Role = Role::Heading { level: 2 };

fn deliver_landing_panel(root: &mut d::Domain, watch: Token, files: List<w::RepositoryFile>) {
    let mut own = path();
    own.stops.get_mut(7).unwrap().opens = w::Opens::Tier(w::OpensTier { name: b"slow".as_slice().into() });
    let panel = w::WaysPanel {
        project: f::PROJECT,
        own,
        rules: w::PathRules { rows: List::with_capacity(0), note: Box::default() },
        may_change: false,
        files,
        offered: List::with_capacity(0),
        gallery: List::with_capacity(0),
        writing: None,
        own_ways: false,
        written_default: None,
        classes: None,
    };
    up(
        root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::ways_panel(&panel),
            },
            digest: [0; 32],
        },
    );
}

#[test]
fn the_file_section_needs_rows_from_the_ways_read() {
    let (mut root, watch) = fixture(&Case { read: 0, ..own_way() });
    for browser in [false, true] {
        assert!(view(&root, browser).tree().nodes().iter().all(|n| n.name.as_deref() != Some(FILES)), "reading");
    }
    deliver_landing_panel(&mut root, watch, List::with_capacity(0));
    for browser in [false, true] {
        assert!(view(&root, browser).tree().nodes().iter().all(|n| n.name.as_deref() != Some(FILES)), "empty");
    }
}

#[test]
fn file_rows_explain_which_revision_runs_and_what_waits() {
    let (mut root, watch) = fixture(&Case { read: 0, ..own_way() });
    let taken = w::FileRevision { number: 1, commit: b"1111222233334444555566667777888899990000".as_slice().into() };
    let waiting = w::FileRevision { number: 2, commit: b"aaaabbbbccccddddeeeeffffaaaabbbbccccdddd".as_slice().into() };
    let removed = w::FileRevision { number: 3, commit: b"0123456789abcdef0123456789abcdef01234567".as_slice().into() };
    let refused = w::FileRefusal {
        commit: Some(b"feedbeeffeedbeeffeedbeeffeedbeeffeedbeef".as_slice().into()),
        words: b"unknown tier".as_slice().into(),
    };
    let by_file = "Its gates and tiers come from .temper/ci.toml at 111122223333.";
    let by_settings = "Its gates and tiers come from its settings.";
    let cases: [(_, _, _, _, &[&str]); 5] = [
        ("shop/tools", w::FileState::Held(taken.clone()), Some(taken.clone()), None, &[by_file]),
        (
            "shop/site",
            w::FileState::Held(waiting.clone()),
            None,
            None,
            &[by_settings, "aaaabbbbcccc waits for the next start."],
        ),
        (
            "shop/core",
            w::FileState::Absent(removed),
            Some(taken.clone()),
            None,
            &[by_file, "Its file was removed at 0123456789ab; its settings take over at the next start."],
        ),
        (
            "shop/app",
            w::FileState::Held(waiting),
            Some(taken),
            Some(refused.clone()),
            &[
                by_file,
                "aaaabbbbcccc waits for the next start.",
                "A read at feedbeeffeed was refused: unknown tier. The last good one holds.",
            ],
        ),
        (
            "shop/docs",
            w::FileState::Unread,
            None,
            Some(w::FileRefusal { commit: None, ..refused }),
            &[by_settings, "A read was refused"],
        ),
    ];
    let rows = cases
        .iter()
        .enumerate()
        .map(|(index, (name, stored, taken, refused, _))| w::RepositoryFile {
            forge: f::FORGE,
            repository: u32::try_from(index + 1).unwrap(),
            name: name.as_bytes().into(),
            stored: stored.clone(),
            taken: taken.clone(),
            refused: refused.clone(),
        })
        .collect();
    deliver_landing_panel(&mut root, watch, List::from_boxed(rows));
    for browser in [false, true] {
        let view = view(&root, browser);
        let tree = view.tree();
        let nodes = tree.nodes();
        let heading = named(nodes, FILES_HEAD, FILES);
        let follows = named(nodes, FILES_HEAD, b"What follows a landing");
        let headings: Vec<_> = nodes.iter().filter(|n| n.role == FILES_HEAD).map(|n| n.id).collect();
        assert!(headings.windows(2).any(|pair| pair == [follows.id, heading.id]));
        let note = named(nodes, Role::Text, b"a landing changes them, an owner signs");
        assert!(note.styles.as_slice().contains(&look::HOW_WAY));
        let rows: Vec<_> = nodes.iter().filter(|n| n.styles.as_slice().contains(&look::HOW_FILE)).collect();
        assert_eq!(rows.len(), cases.len());
        for ((name, _, _, _, expected), row) in cases.iter().zip(rows) {
            let parts = children(subtree(tree, row));
            let (title, lines) = parts.split_first().unwrap();
            assert_eq!(title.name.as_deref(), Some(name.as_bytes()));
            assert!(subtree(tree, title).iter().any(|node| {
                node.text.iter().any(|run| run.run == skein_ui::Run::Code && run.text.as_ref() == name.as_bytes())
            }));
            assert_eq!(lines.len(), expected.len());
            for (index, (line, expected)) in lines.iter().zip(*expected).enumerate() {
                assert_eq!(line.role, Role::Paragraph);
                assert_eq!(line.name.as_deref(), Some(expected.as_bytes()));
                assert_eq!(line.styles.as_slice().contains(&look::HOW_REACH_NOTE), index > 0);
            }
        }
    }
}

pub(crate) fn subtree<'a>(tree: &'a Tree, node: &Node) -> &'a [Node] {
    let at = tree.nodes().iter().position(|n| core::ptr::eq(n, node)).unwrap();
    &tree.nodes()[at..at.checked_add(usize::try_from(node.size).unwrap()).unwrap()]
}

pub(crate) fn styled(tree: &Tree, style: Style) -> &[Node] {
    subtree(tree, tree.nodes().iter().find(|n| n.styles.as_slice().contains(&style)).unwrap())
}

pub(crate) fn children(nodes: &[Node]) -> Vec<&Node> {
    let mut at = 1;
    let mut result = Vec::new();
    while at < nodes.len() {
        let node = &nodes[at];
        result.push(node);
        at = at.checked_add(usize::try_from(node.size).unwrap()).unwrap();
    }
    result
}

pub(crate) fn named<'a>(nodes: &'a [Node], role: Role, name: &[u8]) -> &'a Node {
    nodes
        .iter()
        .find(|n| n.role == role && n.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("missing {role:?}: {}", String::from_utf8_lossy(name)))
}

pub(super) fn with_dial_watch() -> (d::Domain, Token) {
    let (mut root, ..) = f::root_at_with_values(
        Address::Home { project: f::PROJECT },
        &f::domain_limits(),
        b"vsr",
        None,
        None,
        None,
        Some(&[]),
        false,
    );
    let out = event(&mut root, d::Event::Went { place: d::Place::Address(Address::Settings { project: f::PROJECT }) });
    let subject = d::forge::dial::watch(&f::domain_limits().forge).unwrap();
    let watch = out
        .iter()
        .find_map(|request| {
            if let d::Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject: opened, .. } },
            } = request
                && *opened == subject
            {
                Some(*watch)
            } else {
                None
            }
        })
        .expect("Settings watches the dial");
    up(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
    (root, watch)
}

pub(super) fn deliver_dial(root: &mut d::Domain, watch: Token, position: Option<w::ReachDial>) {
    let mut rows = List::with_capacity(1);
    if let Some(position) = position {
        rows.push(w::DialRow { project: f::PROJECT, position }).unwrap();
    }
    up(
        root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::dials(&w::Dials { rows }),
            },
            digest: [0; 32],
        },
    );
}

#[test]
fn how_work_runs_draws_the_dial_only_with_a_delivered_document() {
    for refused in [true, false] {
        let (mut root, watch) = with_dial_watch();
        let visible =
            |root: &d::Domain, browser| f::find(view(root, browser).tree(), Role::Select, b"Your dial").is_some();
        for browser in [true, false] {
            assert!(!visible(&root, browser), "no dial while the document is unread");
        }
        deliver_dial(&mut root, watch, None);
        for browser in [true, false] {
            assert!(visible(&root, browser));
        }
        let lost = if refused {
            let refused = c::TooLarge { field: "Dials.rows", bound: 1 };
            Up::Watched { watch, event: c::WatchEvent::TooLarge { refused, digest: Some([1; 32]) } }
        } else {
            Up::WatchEnded { watch, end: c::WatchEnd::SubjectEnded }
        };
        up(&mut root, lost);
        assert_eq!(pages::how::dial_choice(&root, f::PROJECT), None);
        for browser in [true, false] {
            assert!(!visible(&root, browser), "the dial's watch no longer has a document");
        }
    }
}
