//! A refusal replaces only its watch's part (temper/docs/design/client/view.md, 4).
use super::{Fixture, NOW, ended_page, f, has, landed_draft, limits, line, list, milestone_line, subtree_text};
use crate::{
    bindings::Bindings,
    pages,
    words::{Shell, Times, Words},
};
use jig_client::{Down, TooLarge, Up, contract as c};
use skein_lib::{List, Queue, Token};
use skein_ui::{Builder, Role, Tree};
use temper_client_domain::{Address, ChatsFilter, Domain, GoalsFilter, Request, WorkFilter};
use temper_client_protocol_wire::{self as wire, v1 as w};

// A document refused at a 4 KiB whole-record receiving bound.
const BOUND: u64 = 4096;
const NOTICE: &str = "This couldn't be shown: it's too large to read.";
const ENDED_CHAT: u64 = 81;
const LIVE_CHAT: u64 = 82;
const MAIN: &[u8] = b"main";

#[derive(Clone, Copy)]
enum Part {
    Changes,
    Drafts,
    Ways,
    Goals,
    Milestones,
    Chats,
}

struct Case {
    part: Part,
    held_row: &'static str,
    other: &'static str,
    details: &'static str,
    ended_copy: Option<&'static str>,
}

const CASES: [Case; 6] = [
    Case {
        part: Part::Changes,
        held_row: "Handoff states",
        other: "Waits",
        details: "Changes: Owned.record passes its bound of 4096.",
        ended_copy: Some("Shown on the forge."),
    },
    Case {
        part: Part::Drafts,
        held_row: "Catch up",
        other: "Read barriers",
        details: "Drafts: Owned.record passes its bound of 4096.",
        ended_copy: Some("None."),
    },
    Case {
        part: Part::Ways,
        held_row: "Check the branch before landing.",
        other: "How a change is produced and lands in Shop.",
        details: "How work runs: Owned.record passes its bound of 4096.",
        ended_copy: Some("The ways can't be read now."),
    },
    Case {
        part: Part::Goals,
        held_row: "membership-handoff",
        other: "Start one",
        details: "Goals: Owned.record passes its bound of 4096.",
        ended_copy: None,
    },
    Case {
        part: Part::Milestones,
        held_row: "Store shape",
        other: "membership-handoff",
        details: "Work: Owned.record passes its bound of 4096.",
        ended_copy: None,
    },
    Case {
        part: Part::Chats,
        held_row: "Plan a first pass",
        other: "+ New chat",
        details: "Your chats: Owned.record passes its bound of 4096.",
        ended_copy: None,
    },
];

fn refuse(page: &mut Fixture, watch: Token) {
    page.up(Up::Watched {
        watch,
        event: c::WatchEvent::TooLarge {
            refused: TooLarge { field: "Owned.record", bound: BOUND },
            digest: Some([1; 32]),
        },
    });
}

fn draw(part: Part, root: &Domain, words: &Words) -> Tree {
    let limits = limits();
    let tree = f::tree_limits();
    let client = limits.client.domain;
    let mut b = Builder::new(&tree);
    let mut binds = Bindings::new(tree.bindings);
    let mut times = Times::new(NOW);
    let project = f::PROJECT;
    b.open(Role::Page);
    match part {
        Part::Changes => pages::changes::main(&mut b, root, words, &mut binds, project, &mut times),
        Part::Drafts | Part::Milestones => pages::work::main(&mut b, root, words, &mut binds, project, &mut times),
        Part::Goals => pages::goals::main(&mut b, root, words, &mut binds, project, &mut times),
        Part::Chats => pages::chats::main(
            &mut b,
            root,
            words,
            &mut binds,
            &mut crate::forge::bindings::Bindings::new(
                tree.bindings,
                limits.forge.checks,
                words.connector,
                tree.text_per_node,
            ),
            client.text,
            &mut times,
        ),
        Part::Ways => pages::ask_page::main(
            &mut b,
            root,
            words,
            &mut binds,
            &mut crate::accounts::Bindings::new(client.accounts, limits.row_uses, client.rows),
            project,
            client.text,
        ),
    }
    b.close();
    b.finish()
}

#[expect(clippy::disallowed_methods, reason = "the test checks adjacency in the terminal's rendered lines")]
fn notice(tree: &Tree, shell: Shell, details: &str) {
    match shell {
        Shell::Browser => {
            assert!(f::find(tree, Role::Status, NOTICE.as_bytes()).is_some(), "{details}");
            let mut shown = None;
            for node in tree.nodes() {
                if node.role == Role::Disclosure && node.name.as_deref() == Some(b"Details") {
                    shown = Some(subtree_text(tree, node));
                }
            }
            assert_eq!(shown.as_deref(), Some(details.as_bytes()));
        }
        Shell::Terminal => {
            let mut print = skein_ui_text::Print::new(&f::tree_limits()).unwrap();
            skein_ui_text::render(tree, b"temper", None, &mut print);
            assert!(f::find(tree, Role::Disclosure, b"Details").is_none());
            let mut next = false;
            for line in print.text.as_slice().split(|byte| *byte == b'\n') {
                let line = line.trim_ascii_start();
                if next && line == details.as_bytes() {
                    return;
                }
                next = line == NOTICE.as_bytes();
            }
            panic!("missing adjacent refusal lines for {details}");
        }
    }
}

fn open_ways(page: &mut Fixture) -> Token {
    page.out = Queue::uncapped();
    page.go(Address::Ask { project: f::PROJECT });
    let wanted = temper_client_domain::pages::stock_ways::watch(f::PROJECT, &limits().forge).unwrap();
    for request in &page.out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
        } = request
            && *subject == wanted
        {
            return *watch;
        }
    }
    panic!("stock ways watch")
}

fn show_way(page: &mut Fixture, watch: Token, line: &'static str) {
    let stop = w::Stop {
        actor: w::Actor::Bar,
        step: w::PathStep::Branch,
        words: MAIN.into(),
        needed: false,
        over: Box::default(),
        opens: w::Opens::Nothing,
        card: w::Card { line: None, who: Box::default(), name: Box::default(), facts: List::uncapped() },
    };
    let path = w::BranchPath { branch: MAIN.into(), repository: None, stops: list(&[stop]), gathered: None };
    let panel = w::WaysPanel {
        project: f::PROJECT,
        ways: list(&[w::StockWay {
            name: b"A checked change".as_slice().into(),
            headline: Box::default(),
            line: line.as_bytes().into(),
            path: path.clone(),
            items: List::uncapped(),
            delegation: false,
            roles: List::uncapped(),
        }]),
        current: Some(0),
        own: path,
        words: None,
        rules: w::PathRules { rows: List::uncapped(), note: Box::default() },
        may_change: false,
        files: List::uncapped(),
        offered: List::uncapped(),
        gallery: List::uncapped(),
        writing: None,
        own_ways: false,
    };
    page.up(Up::FamilyDelivered {
        watch,
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::ways_panel(&panel),
        },
        digest: [0; 32],
    });
}

fn open_chats(page: &mut Fixture, ended: &[c::TaskLine]) -> Token {
    page.out = Queue::uncapped();
    page.go(Address::Chats { filter: ChatsFilter::All });
    let mut opened = None;
    for request in &page.out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Open { watch, subject: jig_client::Watchable::Jig(c::Subject::Tasks { query, .. }), .. },
                },
        } = request
            && query.requester.is_some()
        {
            opened = Some(*watch);
        }
    }
    for (read, what) in page.reads() {
        if let c::Read::Tasks { query, .. } = what
            && query.requester.is_some()
        {
            page.answer(read, ended_page(ended));
            return opened.expect("chats watch");
        }
    }
    panic!("closed chats read");
}

fn fixture(case: &Case, shown: bool) -> (Fixture, Token) {
    let mut page = Fixture::new(None, false);
    match case.part {
        Part::Changes | Part::Drafts | Part::Goals | Part::Milestones => {
            if shown {
                page.populate(true);
            }
        }
        Part::Ways | Part::Chats => {}
    }
    let watch = match case.part {
        Part::Changes => {
            page.go(Address::Changes { project: f::PROJECT });
            page.changes
        }
        Part::Drafts => {
            if shown {
                page.drafts(&[landed_draft(b"catch-up.md", case.held_row.as_bytes())]);
            }
            page.go(Address::Work { project: f::PROJECT, filter: WorkFilter::Drafts });
            page.drafts
        }
        Part::Ways => {
            let watch = open_ways(&mut page);
            if shown {
                show_way(&mut page, watch, case.held_row);
            }
            watch
        }
        Part::Goals => {
            page.go(Address::Goals { project: f::PROJECT, filter: GoalsFilter::All });
            page.goals
        }
        Part::Milestones => {
            let watch = page.open_milestones();
            if shown {
                page.serve_milestone(&milestone_line(), &[], &[], false, None);
            }
            watch
        }
        Part::Chats => {
            let watch = open_chats(&mut page, &[]);
            if shown {
                page.live(watch, &[line(LIVE_CHAT, case.held_row.as_bytes())]);
            }
            watch
        }
    };
    (page, watch)
}

#[test]
fn oversized_watches_replace_only_their_own_list_rows() {
    for case in &CASES {
        let (mut page, watch) = fixture(case, true);
        refuse(&mut page, watch);
        for words in [f::browser_words(), f::words()] {
            let tree = draw(case.part, &page.root, &words);
            notice(&tree, words.shell, case.details);
            assert!(!has(&tree, case.held_row), "{} drew held rows", case.details);
            assert!(
                has(&tree, case.other) || f::find(&tree, Role::Button, case.other.as_bytes()).is_some(),
                "{} hid {}",
                case.details,
                case.other
            );
            if let Some(ended) = case.ended_copy {
                assert!(!has(&tree, ended), "{} drew the ended words", case.details);
            }
        }
    }
}

#[test]
fn an_opening_list_can_name_its_refusal_before_any_rows() {
    for case in &CASES {
        let (mut page, watch) = fixture(case, false);
        refuse(&mut page, watch);
        notice(&draw(case.part, &page.root, &f::browser_words()), Shell::Browser, case.details);
    }
}

#[test]
fn the_next_accepted_document_restores_each_refused_list() {
    for case in &CASES {
        let (mut page, watch) = fixture(case, true);
        let accepted = accepted(&page, watch);
        refuse(&mut page, watch);
        page.up(accepted);
        for words in [f::browser_words(), f::words()] {
            let tree = draw(case.part, &page.root, &words);
            assert!(has(&tree, case.held_row), "{} did not heal", case.details);
            assert!(!has(&tree, NOTICE), "{} kept the notice", case.details);
        }
    }
}

fn accepted(page: &Fixture, watch: Token) -> Up {
    for up in page.answers.iter().rev() {
        if let Up::Watched { watch: sent, event: c::WatchEvent::Delivered(_) } | Up::FamilyDelivered { watch: sent, .. } =
            up
            && *sent == watch
        {
            return up.clone();
        }
    }
    panic!("the list's accepted document");
}

#[test]
fn a_refused_live_list_keeps_the_ended_read_visible() {
    let mut page = Fixture::new(None, false);
    let mut ended = line(ENDED_CHAT, b"A finished chat");
    ended.chip.phase = c::Phase::Ended;
    ended.ended_at = Some(NOW);
    let watch = open_chats(&mut page, &[ended]);
    refuse(&mut page, watch);
    for words in [f::browser_words(), f::words()] {
        let tree = draw(Part::Chats, &page.root, &words);
        notice(&tree, words.shell, "Your chats: Owned.record passes its bound of 4096.");
        assert!(has(&tree, "A finished chat"));
    }
    page.go(Address::Chats { filter: ChatsFilter::Closed });
    let closed = draw(Part::Chats, &page.root, &f::browser_words());
    assert!(has(&closed, "A finished chat"));
    assert!(!has(&closed, NOTICE));
}
