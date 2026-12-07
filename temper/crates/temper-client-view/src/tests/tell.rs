//! Tell temper's two placements and single filing (temper/docs/design/client/pages/needs-you-tell.md, 1).
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "ordinary tests inspect semantic subtrees and hand-built deliveries"
)]
use super::fixtures as f;

use crate::look;

use jig_client::{Down, Readable, Up, Watchable, contract as c};

use skein_lib::{List, Queue, Token};

use skein_ui::{Act as UiAct, Role, State};

use temper_client_domain::{
    self as d, Action, Address, Event, Place, Request,
    pages::{self, Act},
};

use temper_client_protocol_wire::{self as wire, v1 as w};

// These navigation fixtures hold the rail, Team's card, and both Tell placements' reads.
fn limits() -> d::Limits {
    let mut limits = f::domain_limits();
    limits.client.domain.handles = 40;
    limits.client.domain.watches = 40;
    limits.client.domain.reads = 12;
    limits
}

fn event(root: &mut d::Domain, event: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    d::step(root, &skein_lib::Env { now: skein_lib::Time::ZERO, wall: f::NOW, limits: limits() }, event, &mut out);
    out
}

fn go(root: &mut d::Domain, address: Address) -> Queue<Request> {
    event(root, Event::Went { place: Place::Address(address) })
}

fn act(root: &mut d::Domain, act: Act) -> Queue<Request> {
    event(root, Event::Act { action: Action::Pages(act) })
}

fn task() -> c::Task {
    let mut task = super::chat::asking_task();
    task.chip.task = 52;
    task.project = 1;
    task.label = 3;
    task.chip.title = c::DocumentText::complete(c::Text::new(b"Prover".as_slice().into(), 32).unwrap());
    task
}

fn findings() -> w::Findings {
    let mut areas = List::with_capacity(2);
    for (name, number) in [(b"docs".as_slice(), 40), (b"tests", 52)] {
        areas
            .push(w::AreaRow {
                name: name.into(),
                words: name.into(),
                owner: Some(w::AreaOwner::Task(w::AreaTask { number })),
                holder: Some(w::Holder::Task(w::HolderTask { number })),
            })
            .unwrap();
    }
    w::Findings {
        reds_owed: 0,
        project: 1,
        areas,
        rows: List::with_capacity(0),
        cut: false,
        triager: Some(w::AreaOwner::Task(w::AreaTask { number: 52 })),
        holder: w::Holder::Task(w::HolderTask { number: 52 }),
        areas_from: None,
        roles_from: None,
    }
}

fn deliver(root: &mut d::Domain, watch: Token, delivery: c::Delivery) -> Queue<Request> {
    event(
        root,
        Event::Client {
            event: jig_client::Event::Up { up: Up::Watched { watch, event: c::WatchEvent::Delivered(delivery) } },
        },
    )
}

fn family(root: &mut d::Domain, watch: Token, bytes: Box<[u8]>) -> Queue<Request> {
    event(
        root,
        Event::Client {
            event: jig_client::Event::Up {
                up: Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
                    digest: [0; 32],
                },
            },
        },
    )
}

fn fill(root: &mut d::Domain, out: Queue<Request>) {
    fill_documents(root, out, &findings(), &task());
}

fn fill_documents(root: &mut d::Domain, mut out: Queue<Request>, findings: &w::Findings, task: &c::Task) {
    while let Some(request) = out.pop() {
        let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request else { continue };
        let mut more = match down {
            Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { task: 52 }), .. } => {
                deliver(root, watch, c::Delivery::Task(Box::new(task.clone())))
            }
            Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. }
                if query.label == Some(3) =>
            {
                let mut line = super::chats::line();
                line.chip = task.chip.clone();
                line.project = 1;
                line.label = 3;
                deliver(
                    root,
                    watch,
                    c::Delivery::Tasks(Box::new(c::Tasks {
                        live_tail: None,
                        ended_mark: 0,
                        rows: List::from_boxed(Box::new([line])),
                        more: false,
                    })),
                )
            }
            Down::Open { watch, subject: Watchable::Family { record, .. }, .. } => {
                match wire::decode_watching(&record.bytes, &w::CEILINGS).map(|w| w.watch.clone()) {
                    Some(w::Watch::Findings(_)) => family(root, watch, wire::findings(findings)),
                    Some(w::Watch::Decided(_)) => {
                        let row = w::Decision {
                            goal: None,
                            goal_title: None,
                            number: 1,
                            task: 99,
                            at: 0,
                            question: b"Which tests?".as_slice().into(),
                            took: b"The focused suite".as_slice().into(),
                            why: b"It covers the rule.".as_slice().into(),
                            overturned: false,
                            reach: temper_protocol_reaches::reach_record(&temper_protocol_reaches::Reach {
                                kind: temper_protocol_reaches::Kind::Tests,
                                class: temper_protocol_reaches::Class::Decide,
                                reason: temper_protocol_reaches::Reason::Kind,
                                under: 0,
                                sets: 0,
                                matched: 0,
                                dial: temper_protocol_reaches::Dial::AsSet,
                                words: None,
                            }),
                            facts: None,
                            answered: None,
                        };
                        family(
                            root,
                            watch,
                            wire::decisions(&w::Decisions {
                                project: 1,
                                rows: List::from_boxed(Box::new([row])),
                                asked: List::with_capacity(0),
                                cut: false,
                            }),
                        )
                    }
                    _ => Queue::uncapped(),
                }
            }
            Down::Read { read, what: Readable::Jig(_) } => event(
                root,
                Event::Client {
                    event: jig_client::Event::Up {
                        up: Up::ReadDone {
                            read,
                            result: jig_client::Readout::Jig(c::ReadResult::None(c::ReadNone::Unreachable)),
                        },
                    },
                },
            ),
            Down::Save { .. }
            | Down::Erase { .. }
            | Down::Send { .. }
            | Down::Open { .. }
            | Down::Continue { .. }
            | Down::Close { .. }
            | Down::Read { .. } => Queue::uncapped(),
        };
        while let Some(request) = more.pop() {
            out.push(request);
        }
    }
}

fn fixture(address: Address) -> d::Domain {
    fixture_with_findings(address, &findings())
}

fn fixture_with_findings(address: Address, findings: &w::Findings) -> d::Domain {
    let task = task();
    fixture_from(address, Address::Talk { project: task.project, task: task.chip.task }, findings, &task)
}

fn fixture_from(address: Address, previous: Address, findings: &w::Findings, task: &c::Task) -> d::Domain {
    let (mut root, watch, _, _, _) = f::root_at_full(Address::Changes { project: 2 }, &limits(), b"shop");
    let me = f::asking_me(root.pages().me(root.client()).unwrap().clone());
    f::deliver_me(&mut root, watch, me);
    let out = go(&mut root, previous);
    fill_documents(&mut root, out, findings, task);
    let out = go(&mut root, address);
    fill_documents(&mut root, out, findings, task);
    root
}

fn filtered() -> Address {
    Address::Inbox { filter: d::address::Filter { project: Some(1), ..d::address::Filter::ALL } }
}

fn named(view: &crate::View, role: Role, name: &str) -> skein_ui::NodeId {
    f::find(view.tree(), role, name.as_bytes()).unwrap_or_else(|| panic!("missing {role:?}: {name}"))
}

fn has_text(view: &crate::View, expected: &str) {
    let text = f::text(view.tree());
    let text = core::str::from_utf8(&text).unwrap();
    assert!(text.contains(expected), "missing {expected:?}: {text}");
}

fn write(view: &mut crate::View, root: &mut d::Domain, words: &[u8]) {
    let field = view.tree().nodes().iter().find(|node| node.styles.as_slice().contains(&look::TELL_FIELD)).unwrap().id;
    let action = crate::act(view, field, UiAct::Input { value: words.into() }).unwrap();
    event(root, Event::Act { action });
    f::build(view, root);
    let field = view.tree().nodes().iter().find(|node| node.styles.as_slice().contains(&look::TELL_FIELD)).unwrap();
    assert_eq!(field.value.as_ref().unwrap().text.as_ref(), words, "redraw keeps the complete field");
}

#[test]
fn tell_region_follows_decided_and_files_the_kept_page() {
    let mut root = fixture(filtered());
    let mut view = f::browser_page_view(&root);
    let region = named(&view, Role::Region, "Tell temper");
    let heading = named(&view, Role::Heading { level: 2 }, "Tell temper");
    let meta = named(&view, Role::Paragraph, "About shop · the page you were on, Prover · goes to tests's owner");
    let nodes = view.tree().nodes();
    let decided = nodes.iter().position(|n| n.styles.as_slice().contains(&look::DECIDED)).unwrap();
    let at = nodes.iter().position(|n| n.id == region).unwrap();
    assert!(at > decided, "Tell temper follows Decided for you");
    let tell = &nodes[at..at + usize::try_from(nodes[at].size).unwrap()];
    let head = &tell[1];
    assert!(head.styles.as_slice().contains(&look::WORK_SECTION_HEAD));
    assert_eq!(tell[2].id, heading);
    let hint = &tell[2 + usize::try_from(tell[2].size).unwrap()];
    assert_eq!(hint.name.as_deref(), Some(b"feedback becomes a finding".as_slice()));
    let field_at = 1 + usize::try_from(head.size).unwrap();
    let field = &tell[field_at];
    assert_eq!(field.id, named(&view, Role::TextArea, "Something off?"), "the field is not inside a card");
    let foot_at = field_at + usize::try_from(field.size).unwrap();
    assert!(tell[foot_at].styles.as_slice().contains(&look::TELL_FOOT));
    let foot = &tell[foot_at..foot_at + usize::try_from(tell[foot_at].size).unwrap()];
    assert_eq!(foot[1].id, meta);
    assert_eq!(tell.iter().filter(|n| n.role == Role::Paragraph).count(), 2, "the hint and one metadata line");
    assert_eq!(
        foot.iter().filter(|n| n.role == Role::Button).map(|n| n.name.as_deref().unwrap()).collect::<Vec<_>>(),
        [b"Ask temper instead".as_slice(), b"File it".as_slice()],
    );
    let file = foot.last().unwrap();
    assert!(file.states.as_slice().contains(&State::Disabled));
    assert!(!file.styles.as_slice().contains(&look::RECOMMENDED));
    write(&mut view, &mut root, b"The flake is back");
    let file = named(&view, Role::Button, "File it");
    assert!(!view.tree().nodes().iter().find(|n| n.id == file).unwrap().states.as_slice().contains(&State::Disabled));
    assert_eq!(
        crate::act(&mut view, file, UiAct::Press),
        Some(Action::Pages(Act::Tell {
            project: 1,
            words: b"The flake is back".as_slice().into(),
            about: root.pages().was_on().cloned(),
        }))
    );
    let ask = named(&view, Role::Button, "Ask temper instead");
    let action = crate::act(&mut view, ask, UiAct::Press).unwrap();
    assert_eq!(action, Action::Pages(Act::AskWith { words: b"The flake is back".as_slice().into() }));
    let out = event(&mut root, Event::Act { action });
    assert!(out.iter().any(|r| *r == Request::Show { address: Address::Ask { project: 1 }, replace: false }));
    go(&mut root, Address::Ask { project: 1 });
    assert_eq!(root.pages().address(), &Address::Ask { project: 1 });
    assert_eq!(root.pages().chats().unwrap().words.as_ref(), b"The flake is back");
    assert_eq!(root.pages().chats().unwrap().start, None, "words stay unsent");
    let root = fixture(Address::Inbox { filter: d::address::Filter::ALL });
    let view = f::browser_page_view(&root);
    assert_eq!(f::find(view.tree(), Role::Region, b"Tell temper"), None);
}

#[test]
fn tell_displays_and_files_the_same_task_title() {
    let mut task = task();
    task.chip.title = f::delegation::document(b"CI investigation");
    for (previous, address, line, filed) in [
        (
            Address::Task { task: task.chip.task },
            filtered(),
            "About shop · the page you were on, CI investigation · goes to tests's owner",
            b"The flake is back\n\nPage: /tasks/52 (CI investigation)".as_slice(),
        ),
        (
            Address::Talk { project: task.project, task: task.chip.task },
            Address::Tell { project: task.project },
            "About shop · the page you were on, CI investigation",
            b"The flake is back\n\nPage: /shop/talk/52 (CI investigation)".as_slice(),
        ),
    ] {
        let mut root = fixture_from(address, previous, &findings(), &task);
        let mut view = f::browser_page_view(&root);
        named(&view, Role::Paragraph, line);
        write(&mut view, &mut root, b"The flake is back");
        let file = named(&view, Role::Button, "File it");
        let action = crate::act(&mut view, file, UiAct::Press).unwrap();
        let (_, finding) = sent(&event(&mut root, Event::Act { action }));
        assert_eq!(finding.body.as_ref(), filed);
    }
}

#[test]
fn tell_region_names_the_project_owners_when_no_triager_stands() {
    let mut findings = findings();
    findings.areas = List::from_boxed(Box::new([findings.areas.as_slice()[0].clone()]));
    findings.triager = None;
    findings.holder = w::Holder::Role(w::HolderRole { number: 0 });
    let root = fixture_with_findings(filtered(), &findings);
    let view = f::browser_page_view(&root);
    named(&view, Role::Paragraph, "About shop · the page you were on, Prover · goes to shop's owners");
}

#[test]
fn tell_page_is_on_ask_and_the_composer_links_to_it() {
    let mut root = fixture(Address::Tell { project: 1 });
    let mut view = f::browser_page_view(&root);
    for (role, words) in [
        (Role::Link, "‹ Back"),
        (Role::Heading { level: 1 }, "Something off?"),
        (Role::TextArea, "What you saw"),
        (Role::Button, "File it"),
        (Role::Button, "It's a question: ask temper instead"),
    ] {
        named(&view, role, words);
    }
    let file = named(&view, Role::Button, "File it");
    let nodes = view.tree().nodes();
    let file = nodes.iter().find(|n| n.id == file).unwrap();
    assert!(file.styles.as_slice().contains(&look::RECOMMENDED));
    named(&view, Role::Paragraph, "About shop · the page you were on, Prover");
    named(&view, Role::Paragraph, "Goes to Prover, tests's owner");
    has_text(
        &view,
        "Say it in your words. temper files it as a finding and sends it to the area's owner, who answers on it.",
    );
    let back = named(&view, Role::Link, "‹ Back");
    assert_eq!(crate::href(&mut view, back, root.pages().me(root.client())).as_deref(), Some(b"/shop/ask".as_slice()));
    let nodes = view.tree().nodes();
    let at = nodes.iter().position(|node| node.styles.as_slice().contains(&look::TABBAR_ASK)).unwrap();
    let tabs = &nodes[at..at + usize::try_from(nodes[at].size).unwrap()];
    let tab =
        tabs.iter().find(|n| n.role == Role::Link && n.name.as_deref() == Some(b"Ask temper".as_slice())).unwrap();
    assert!(tab.states.as_slice().contains(&State::Current));
    write(&mut view, &mut root, b"Unsent question");
    let ask = named(&view, Role::Button, "It's a question: ask temper instead");
    let action = crate::act(&mut view, ask, UiAct::Press).unwrap();
    let out = event(&mut root, Event::Act { action });
    assert!(out.iter().any(|r| *r == Request::Show { address: Address::Ask { project: 1 }, replace: false }));
    go(&mut root, Address::Ask { project: 1 });
    assert_eq!(root.pages().chats().unwrap().words.as_ref(), b"Unsent question");
    f::build(&mut view, &root);
    let link = named(&view, Role::Link, "Tell temper");
    assert_eq!(crate::href(&mut view, link, root.pages().me(root.client())).as_deref(), Some(b"/shop/tell".as_slice()));
    let nodes = view.tree().nodes();
    let composer = nodes.iter().position(|n| n.role == Role::TextArea).unwrap();
    assert!(nodes.iter().position(|n| n.id == link).unwrap() > composer);
    for (address, title) in [
        (Address::Team { project: 1, role: None }, "Team"),
        (Address::Settings { project: 1 }, "How work runs"),
        (Address::Changes { project: 1 }, "Changes"),
        (Address::Talk { project: 1, task: 53 }, "Task 53"),
    ] {
        let mut root = fixture(address);
        let out = go(&mut root, Address::Tell { project: 1 });
        fill(&mut root, out);
        let view = f::browser_page_view(&root);
        has_text(&view, &format!("About shop · the page you were on, {title}"));
    }
}

#[test]
fn tell_ignores_a_kept_page_of_another_project_and_keeps_overlong_words() {
    for (address, line) in
        [(Address::Tell { project: 1 }, "About shop"), (filtered(), "About shop · goes to shop's triager")]
    {
        let mut root = fixture(address.clone());
        let out = go(&mut root, Address::Team { project: 2, role: None });
        fill(&mut root, out);
        let out = go(&mut root, address);
        fill(&mut root, out);
        let mut tree = f::tree_limits();
        tree.text_per_node = 8192;
        let mut view = crate::View::new(&crate::Limits { tree }, &limits(), f::browser_words(), f::FORGE);
        f::build(&mut view, &root);
        named(&view, Role::Paragraph, line);
        assert!(!core::str::from_utf8(&f::text(view.tree())).unwrap().contains("the page you were on"));
        write(&mut view, &mut root, b"Wrong project");
        let file = named(&view, Role::Button, "File it");
        assert_eq!(
            crate::act(&mut view, file, UiAct::Press),
            Some(Action::Pages(Act::Tell { project: 1, words: b"Wrong project".as_slice().into(), about: None }))
        );
        write(&mut view, &mut root, " \u{2003} ".as_bytes());
        let file = named(&view, Role::Button, "File it");
        assert!(
            view.tree().nodes().iter().find(|n| n.id == file).unwrap().states.as_slice().contains(&State::Disabled)
        );
        let long = vec![b'x'; 4097];
        write(&mut view, &mut root, &long);
        assert_eq!(root.pages().tell_words(), long);
        let file = named(&view, Role::Button, "File it");
        assert!(
            view.tree().nodes().iter().find(|n| n.id == file).unwrap().states.as_slice().contains(&State::Disabled)
        );
        has_text(&view, "1 byte over the 4,096-byte limit.");
        write(&mut view, &mut root, &long[..4096]);
        let file = named(&view, Role::Button, "File it");
        assert!(
            !view.tree().nodes().iter().find(|n| n.id == file).unwrap().states.as_slice().contains(&State::Disabled)
        );
    }
}

fn sent(out: &Queue<Request>) -> (Token, w::FileFinding) {
    let mut sends = Vec::new();
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Send { attempt, request: jig_client::Ask::Family { record, .. }, .. },
                },
        } = request
            && let w::Request::FileFinding(file) =
                &wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request
        {
            sends.push((*attempt, file.clone()));
        }
    }
    assert_eq!(sends.len(), 1, "one FileFinding");
    sends.pop().unwrap()
}

fn answer(root: &mut d::Domain, attempt: Token, outcome: w::Outcome) {
    event(
        root,
        Event::Client {
            event: jig_client::Event::Up {
                up: Up::Answer {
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
fn tell_filing_is_once_refusal_keeps_words_and_filed_clears_with_a_toast() {
    let mut root = fixture(filtered());
    let mut view = f::browser_page_view(&root);
    write(&mut view, &mut root, b"The flake is back");
    let file = named(&view, Role::Button, "File it");
    let action = crate::act(&mut view, file, UiAct::Press).unwrap();
    let (attempt, filing) = sent(&event(&mut root, Event::Act { action: action.clone() }));
    assert_eq!(filing.body.as_ref(), b"The flake is back\n\nPage: /shop/talk/52 (Prover)");
    let again = event(&mut root, Event::Act { action });
    let mut sends = 0_usize;
    for request in &again {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Send { .. } } } = request {
            sends += 1;
        }
    }
    assert_eq!(sends, 0);
    f::build(&mut view, &root);
    let file = named(&view, Role::Button, "File it");
    assert!(view.tree().nodes().iter().find(|n| n.id == file).unwrap().states.as_slice().contains(&State::Disabled));
    let reason = w::FindingRefusal::Full(w::FindingsFull { count: 128 });
    answer(&mut root, attempt, w::Outcome::FindingRefused(w::FindingRefused { reason: reason.clone() }));
    f::build(&mut view, &root);
    assert_eq!(root.pages().tell_words(), b"The flake is back");
    let refusal = crate::shared::finding_refusal(&f::browser_words(), &reason);
    named(&view, Role::Paragraph, core::str::from_utf8(&refusal).unwrap());
    let field = named(&view, Role::TextArea, "Something off?");
    let nodes = view.tree().nodes();
    let at = nodes.iter().position(|n| n.id == field).unwrap();
    assert!(nodes.iter().position(|n| n.name.as_deref() == Some(refusal.as_ref())).unwrap() > at);
    let file = named(&view, Role::Button, "File it");
    let action = crate::act(&mut view, file, UiAct::Press).unwrap();
    let (attempt, _) = sent(&event(&mut root, Event::Act { action }));
    let filed = w::Outcome::Filed(w::Filed { number: 12 });
    answer(&mut root, attempt, filed.clone());
    f::build(&mut view, &root);
    assert_eq!(root.pages().tell_words(), b"");
    has_text(&view, "Filed for Prover.");
    act(&mut root, Act::Needs(pages::needs::Act::Dismiss));
    write(&mut view, &mut root, b"Next finding");
    answer(&mut root, attempt, filed);
    f::build(&mut view, &root);
    assert_eq!(root.pages().tell_words(), b"Next finding");
    assert_eq!(root.pages().needs().toast(), None, "serial's outcome was said once");
}
