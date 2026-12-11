//! How work runs' shared parts (temper/docs/design/client/pages/settings.md, 2).
use super::fixtures as f;
use crate::{
    Action, Address, Domain, Event, Place, Request,
    pages::{
        Act,
        how::{self, Facts, Line, Parts, Path, Reaches, Read},
        project_ways::Act as WaysAct,
        status_agent,
    },
};
use jig_client::{Down, Readable, Readout, Up, contract as c};
use skein_lib::{List, Queue, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_protocol_reaches::{Class, Classes, Item, Kind, PathSet, Subject};
use w::Record;

enum ClassesRead {
    Unread,
    Stock,
    Given(Classes),
}
type ReachesRow = (&'static str, Classes, Box<[Line]>, Box<[Line]>);

const OTHER: u32 = 17;
const FIRST: u32 = 2;
const SELECTED: u32 = 4;
const AMOUNT: u64 = 77;
const CAP: u64 = 9;
// A person, agent and code on each side of the goal branch's bar, then main's bar.
const STOPS: u32 = 8;
// Two tracked templates and Ask temper, where listed.
const TEMPLATES: u32 = 3;

fn event(root: &mut Domain, event: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::step(root, &f::env(&f::limits()), event, &mut out);
    out
}
fn up(root: &mut Domain, up: Up) -> Queue<Request> {
    event(root, Event::Client { event: jig_client::Event::Up { up } })
}
fn opened(out: &Queue<Request>) -> Token {
    let wanted = crate::pages::project_ways::watch(f::PROJECT, &f::limits().forge).unwrap();
    for request in out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
        } = request
            && *subject == wanted
        {
            return *watch;
        }
    }
    panic!("project ways watch")
}
fn me(asking: bool, tracked: bool, several: bool) -> c::Me {
    let mut me = f::chats::me();
    let member = me.projects.get_mut(0).unwrap();
    let mut template = member.templates.get(0).unwrap().clone();
    member.templates = List::with_capacity(TEMPLATES);
    // Selection differs from the lowest template, and delivery order differs from number order.
    for (number, budget) in
        [(SELECTED, c::TemplateBudget::Amount(AMOUNT)), (FIRST, c::TemplateBudget::AsAllowed { cap: Some(CAP) })]
    {
        template.number = number;
        template.budget = budget;
        template.tracked = tracked.then_some(1);
        member.templates.push(template.clone()).unwrap();
    }
    if asking {
        template.number = crate::pages::chats::ASKING_TEMPLATE;
        template.tracked = None;
        member.templates.push(template).unwrap();
    }
    if several {
        let mut other = me.projects.get(0).unwrap().clone();
        other.project = OTHER;
        other.templates = List::with_capacity(0);
        me.projects = List::from_boxed(Box::new([me.projects.get(0).unwrap().clone(), other]));
    }
    me
}
fn fixture(
    asking: bool,
    tracked: bool,
    read: Read,
    roles: Option<w::View>,
    classes: ClassesRead,
    several: bool,
) -> Domain {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let me_watch = f::start(&mut root, List::with_capacity(0));
    up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
    up(
        &mut root,
        Up::Watched {
            watch: me_watch,
            event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me(asking, tracked, several)))),
        },
    );
    let classes = match classes {
        ClassesRead::Unread => None,
        ClassesRead::Stock => Some(Classes::stock()),
        ClassesRead::Given(table) => Some(table),
    };
    let out = event(&mut root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    if let Some(view) = roles {
        let mut read = None;
        for request in &out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: Down::Read { read: token, what: Readable::Family { record, .. } },
                    },
            } = request
                && let w::Read::View(view) = &wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
                && view.address.as_ref() == b"roles"
            {
                read = Some(*token);
            }
        }
        let read = read.expect("roles read");
        let answer = w::ViewAnswer { view };
        up(
            &mut root,
            Up::ReadDone {
                read,
                result: Readout::Family { family: wire::FORGE, record: Some(wire::view_answer(&answer)) },
            },
        );
    }
    let watch = opened(&out);
    up(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
    match read {
        Read::Reading => {}
        Read::TooLarge(refused) => {
            up(&mut root, Up::Watched { watch, event: c::WatchEvent::TooLarge { refused, digest: Some([1; 32]) } });
        }
        Read::Ended => {
            up(&mut root, Up::WatchEnded { watch, end: c::WatchEnd::SubjectEnded });
        }
        Read::Shown => {
            deliver_ways(&mut root, watch, List::with_capacity(0), classes.as_ref());
        }
    }
    root
}
fn deliver_ways(root: &mut Domain, watch: Token, rows: List<w::PathRule>, classes: Option<&Classes>) {
    publish_ways(root, watch, &ways_panel(rows, classes));
}

fn ways_panel(rows: List<w::PathRule>, classes: Option<&Classes>) -> w::WaysPanel {
    w::WaysPanel {
        rules: w::PathRules { rows, note: Box::default() },
        project: f::PROJECT,
        own: path(),
        may_change: false,
        files: List::with_capacity(0),
        offered: List::with_capacity(0),
        gallery: List::with_capacity(0),
        writing: None,
        own_ways: false,
        written_default: None,
        classes: match classes {
            Some(table) => temper_protocol_reaches::classes_record(table),
            None => None,
        },
        stock: None,
    }
}

fn publish_ways(root: &mut Domain, watch: Token, panel: &w::WaysPanel) {
    up(
        root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::ways_panel(panel),
            },
            digest: [0; 32],
        },
    );
}
fn path() -> w::BranchPath {
    let mut stops = List::with_capacity(STOPS);
    for (actor, step, words) in [
        (w::Actor::Person, w::PathStep::Draft, b"draft".as_slice()),
        (w::Actor::Agent, w::PathStep::Produce, b"produce".as_slice()),
        (w::Actor::Code, w::PathStep::Check, b"CI".as_slice()),
        (w::Actor::Bar, w::PathStep::Branch, b"goal branch".as_slice()),
        (w::Actor::Person, w::PathStep::Approve, b"you approve".as_slice()),
        (w::Actor::Agent, w::PathStep::Resolve, b"resolve".as_slice()),
        (w::Actor::Code, w::PathStep::Merge, b"queue".as_slice()),
        (w::Actor::Bar, w::PathStep::Branch, b"main".as_slice()),
    ] {
        stops
            .push(w::Stop {
                needed: false,
                over: Box::default(),
                actor,
                step,
                words: words.into(),
                opens: w::Opens::Nothing,
                card: w::Card {
                    line: None,
                    who: b"Actor".as_slice().into(),
                    name: Box::default(),
                    facts: List::with_capacity(0),
                },
            })
            .unwrap();
    }
    w::BranchPath { gathered: None, repository: None, branch: b"main".as_slice().into(), stops }
}

const LAND: &[u8] = b"land";
const OLD_DRAFT: &[u8] = b"A different draft";
const DESCRIBE: &[u8] =
    b"Help me add a way of working to .temper/, and show it to me before it lands. Here is how I want work to run: ";
const CHANGE: &[u8] = b"Help me change the land way in .temper/. Show it to me as it runs now and as you change it.";

fn drafting_home(adopted: Option<bool>, may_change: bool, written_default: bool) -> Domain {
    let (mut root, me_watch, forges_watch) = super::super::connect::opened(false);
    up(
        &mut root,
        Up::Watched {
            watch: me_watch,
            event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me(false, false, true)))),
        },
    );
    if let Some(adopted) = adopted {
        let mut row = super::super::forges::wire_connection_row(
            2,
            w::Kind::Forgejo,
            w::Mode::Connected,
            w::Connection::NotConnected,
            w::Offer::NotOffered,
            None,
        );
        if adopted {
            row.repositories.get_mut(0).expect("an adoption").project = f::PROJECT;
        } else {
            row.repositories = List::with_capacity(0);
        }
        super::super::forges::deliver_forges(
            &mut root,
            forges_watch,
            jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::forges(&w::Forges {
                    forges: List::from_boxed(Box::new([row])),
                    full: List::with_capacity(0),
                    linked: true,
                    playground_revision: 0,
                }),
            },
        );
    }
    let watch =
        opened(&event(&mut root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) }));
    let panel = w::WaysPanel {
        may_change,
        written_default: written_default.then_some(w::WrittenDefault { key: None }),
        offered: List::from_boxed(Box::new([w::WayRow {
            name: LAND.into(),
            headline: LAND.into(),
            line: None,
            exit: Some(w::ExitKind::Landing),
            takes: List::with_capacity(0),
            path: None,
            faults: List::with_capacity(0),
        }])),
        ..ways_panel(List::with_capacity(0), None)
    };
    publish_ways(&mut root, watch, &panel);
    root
}

const RULE: &[u8] = b"Help me change the project's landing rules in .temper/landing.toml.";

fn hand_offs() -> [(Act, &'static [u8]); 3] {
    [
        (Act::WaysEdit { project: f::PROJECT, act: WaysAct::Describe { words: DESCRIBE.into() } }, DESCRIBE),
        (
            Act::WaysEdit { project: f::PROJECT, act: WaysAct::Change { name: LAND.into(), words: CHANGE.into() } },
            CHANGE,
        ),
        (Act::ChatWith { project: f::PROJECT, words: RULE.into() }, RULE),
    ]
}

fn draft_event(root: &mut Domain, event: Event) -> Queue<Request> {
    let mut limits = f::limits();
    // Use a composer that can hold either full prompt.
    limits.client.domain.long_text = u32::try_from(DESCRIBE.len().max(CHANGE.len())).expect("short prompts");
    let mut out = Queue::uncapped();
    crate::step(root, &f::env(&limits), event, &mut out);
    out
}

fn draft_act(root: &mut Domain, act: Act) -> Queue<Request> {
    draft_event(root, Event::Act { action: Action::Pages(act) })
}

fn assert_unsent(out: &Queue<Request>) {
    for request in out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Send { .. } } } = request {
            panic!("a prefilled composer sent a request");
        }
    }
}

#[test]
fn a_prepared_chat_opens_with_its_words_unsent() {
    for (draft, words) in hand_offs() {
        let mut root = drafting_home(Some(true), true, true);
        draft_act(&mut root, Act::ChatWords { words: OLD_DRAFT.into() });
        let mut out = draft_act(&mut root, draft);
        assert_eq!(out.pop(), Some(Request::Show { address: Address::NewChat, replace: false }));
        assert!(out.is_empty());
        assert_eq!(root.pages().chats().unwrap().words.as_ref(), OLD_DRAFT, "wait for navigation");
        let out = draft_event(&mut root, Event::Went { place: Place::Address(Address::NewChat) });
        let composer = root.pages().chats().unwrap();
        assert_eq!(composer.words.as_ref(), words, "replace the old draft");
        assert!(composer.start.is_none());
        assert_unsent(&out);
    }
}

#[test]
fn a_prepared_chat_drops_held_words_when_navigation_is_interrupted() {
    for (draft, _) in hand_offs() {
        for (interruption, project) in [
            (Event::Went { place: Place::Address(Address::Accounts) }, f::PROJECT),
            (Event::Returned { place: Place::Address(Address::NewChat) }, f::PROJECT),
            (Event::Went { place: Place::Address(Address::Settings { project: OTHER }) }, OTHER),
        ] {
            let mut root = drafting_home(Some(true), true, true);
            let mut out = draft_act(&mut root, draft.clone());
            assert_eq!(out.pop(), Some(Request::Show { address: Address::NewChat, replace: false }));
            draft_event(&mut root, interruption);
            let out = draft_event(&mut root, Event::Went { place: Place::Address(Address::NewChat) });
            assert_eq!(root.pages().project(), Some(project));
            assert!(root.pages().chats().unwrap().words.is_empty());
            assert_unsent(&out);
        }
    }
}

#[test]
fn drafting_a_way_requires_a_home_and_changing_one_requires_edits() {
    for (adopted, may_change, written_default, describe) in [
        (None, true, true, false),
        (Some(false), true, true, false),
        (Some(true), false, true, true),
        (Some(true), true, false, true),
    ] {
        let [add, change, rule] = hand_offs();
        for ((draft, _), shown) in [(add, describe), (change, false), (rule, describe)] {
            let mut root = drafting_home(adopted, may_change, written_default);
            let mut out = draft_act(&mut root, draft);
            assert_eq!(out.pop(), shown.then_some(Request::Show { address: Address::NewChat, replace: false }));
            assert!(out.is_empty());
        }
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table covers the independent page facts, their reads and reaches columns"
)]
fn parts_and_facts_follow_the_project_rules() {
    let mut project = super::team::project(Box::default(), false);
    let began = skein_lib::Wall::from_nanos(10);
    for (next, week) in
        [(Some(604_800_000_000_010), true), (Some(2_592_000_000_000_010), false), (None, false), (Some(9), false)]
    {
        let next = match next {
            Some(next) => Some(skein_lib::Wall::from_nanos(next)),
            None => None,
        };
        project.current_period = Some(c::PoolLedger {
            source: c::Funder::Period { project: f::PROJECT, period: 1 },
            parent: None,
            numbers: c::Numbers { budget: 100, spent: 0, spent_below: 0, reserved: 0 },
            left: 100,
            closed: false,
            began: Some(began),
            next,
        });
        assert_eq!(how::period(&project), Some(how::Period { week, next }));
    }
    project.current_period = None;
    assert_eq!(how::period(&project), None);
    let mut task = super::chats::chat_line();
    task.label = 3;
    task.chip.task = 9;
    task.budget.left = 28;
    task.budget.numbers.budget = 40;
    let mut first = task.clone();
    first.chip.task = 2;
    let mut ended = task.clone();
    ended.chip.task = 1;
    ended.ended_at = Some(began);
    let rows = how::standing(&[task.clone(), ended, first.clone()], f::PROJECT);
    assert_eq!(
        rows.as_ref(),
        &[
            how::Standing { number: 2, title: first.chip.title.bytes().into(), left: 28, budget: 40 },
            how::Standing { number: 9, title: task.chip.title.bytes().into(), left: 28, budget: 40 }
        ]
    );
    let facts = Facts {
        standing_too_large: None,
        rules: List::with_capacity(0),
        period: Some(how::Period { week: true, next: Some(began) }),
        standing: rows,
        roles: false,
        home_repository: false,
        read: Read::Reading,
        classes: false,
        several: false,
    };
    let parts = how::parts(&facts);
    assert_eq!(parts.period, facts.period);
    assert_eq!(parts.standing, facts.standing);

    for (read, path) in [(Read::Reading, Path::Reading), (Read::Ended, Path::Ended), (Read::Shown, Path::Shown)] {
        // With no rules, home availability cannot change these parts.
        for roles in [false, true] {
            for (classes, several) in [(false, false), (true, false), (false, true), (true, true)] {
                assert_eq!(
                    how::parts(&Facts {
                        standing_too_large: None,
                        rules: List::with_capacity(0),
                        period: None,
                        standing: Box::default(),
                        roles,
                        home_repository: false,
                        read,
                        classes,
                        several
                    }),
                    Parts {
                        standing_too_large: None,
                        rules: None,
                        period: None,
                        standing: Box::default(),
                        roles,
                        path,
                        reaches: classes,
                        several
                    },
                    "{read:?}, roles={roles}, classes={classes}, several={several}"
                );
            }
        }
    }
    for (asking, tracked, read, expected) in [
        (
            false,
            true,
            Read::Reading,
            Facts {
                standing_too_large: None,
                rules: List::with_capacity(0),
                period: None,
                standing: Box::default(),
                roles: false,
                home_repository: false,
                read: Read::Reading,
                classes: false,
                several: false,
            },
        ),
        (
            true,
            true,
            Read::Shown,
            Facts {
                standing_too_large: None,
                rules: List::with_capacity(0),
                period: None,
                standing: Box::default(),
                roles: false,
                home_repository: false,
                read: Read::Shown,
                classes: false,
                several: false,
            },
        ),
        (
            false,
            true,
            Read::Shown,
            Facts {
                standing_too_large: None,
                rules: List::with_capacity(0),
                period: None,
                standing: Box::default(),
                roles: false,
                home_repository: false,
                read: Read::Shown,
                classes: false,
                several: false,
            },
        ),
        (
            true,
            true,
            Read::Ended,
            Facts {
                standing_too_large: None,
                rules: List::with_capacity(0),
                period: None,
                standing: Box::default(),
                roles: false,
                home_repository: false,
                read: Read::Ended,
                classes: false,
                several: false,
            },
        ),
        (
            true,
            true,
            Read::Reading,
            Facts {
                standing_too_large: None,
                rules: List::with_capacity(0),
                period: None,
                standing: Box::default(),
                roles: false,
                home_repository: false,
                read: Read::Reading,
                classes: false,
                several: false,
            },
        ),
        (
            false,
            false,
            Read::Reading,
            Facts {
                standing_too_large: None,
                rules: List::with_capacity(0),
                period: None,
                standing: Box::default(),
                roles: false,
                home_repository: false,
                read: Read::Reading,
                classes: false,
                several: false,
            },
        ),
    ] {
        for (classes, several) in [
            (ClassesRead::Unread, false),
            (ClassesRead::Stock, false),
            (ClassesRead::Given(Classes::stock()), false),
            (ClassesRead::Unread, true),
            (ClassesRead::Stock, true),
        ] {
            let mut expected = expected.clone();
            expected.classes = read == Read::Shown
                && match &classes {
                    ClassesRead::Unread => false,
                    ClassesRead::Stock | ClassesRead::Given(_) => true,
                };
            expected.several = several;
            let mut root = fixture(asking, tracked, read, None, classes, several);
            assert_eq!(how::facts(&root, f::PROJECT), expected);
            assert_eq!(
                how::facts(&root, OTHER),
                Facts {
                    standing_too_large: None,
                    rules: List::with_capacity(0),
                    period: None,
                    standing: Box::default(),
                    roles: false,
                    home_repository: false,
                    read: Read::Reading,
                    classes: false,
                    several
                }
            );
            event(&mut root, Event::Went { place: Place::Address(Address::Repositories { project: f::PROJECT }) });
            assert!(!how::facts(&root, f::PROJECT).classes, "classes are for How work runs only");
            assert_eq!(how::facts(&root, f::PROJECT).several, several, "project count needs no How page");
        }
    }
    let kind_line = |kind, item, class| Line { subject: Subject::Kind(kind), item, class };
    let set_line = |number, item, class| Line { subject: Subject::Set(number), item, class };
    let item = |subject, words: &[u8], class| Item { subject, words: words.into(), class, act: None };
    let set =
        |number| PathSet { number, name: b"Core".as_slice().into(), patterns: Box::new([b"src/*".as_slice().into()]) };
    let movable = [
        Kind::Wording,
        Kind::Retry,
        Kind::Implementation,
        Kind::Tests,
        Kind::Dependency,
        Kind::Departure,
        Kind::Findings,
    ];
    let must_ask: Box<[_]> = movable.map(|kind| kind_line(kind, 0, Class::MustAsk)).into();
    let all_decide = Classes {
        items: movable.map(|kind| item(Subject::Kind(kind), b"", Class::Decide)).into(),
        sets: Box::default(),
    };
    let mut decide_lines = List::uncapped();
    for (index, kind) in movable.into_iter().enumerate() {
        decide_lines.push(kind_line(kind, u8::try_from(index + 1).unwrap(), Class::Decide)).unwrap();
    }
    let decide_lines = decide_lines.into_boxed();
    let mixed = Classes {
        items: Box::new([
            item(Subject::Kind(Kind::Implementation), b"", Class::Ask),
            item(Subject::Kind(Kind::Dependency), b"", Class::MustAsk),
            item(Subject::Kind(Kind::Wording), b"within the spec", Class::Ask),
            item(Subject::Set(1), b"", Class::Ask),
            item(Subject::Kind(Kind::Retry), b"one retry", Class::MustAsk),
            item(Subject::Set(1), b"test fixes", Class::Decide),
        ]),
        // The bare set comes first here, but follows the table's items in settings order.
        sets: Box::new([set(2), set(1)]),
    };
    mixed.check().unwrap();
    let unchecked = Classes {
        items: Box::new([
            item(Subject::Kind(Kind::Money), b"within budget", Class::Decide),
            item(Subject::Kind(Kind::Retry), b"", Class::Wait),
            item(Subject::Set(3), b"", Class::Ask),
        ]),
        sets: Box::default(),
    };
    let mut oversized_items = List::uncapped();
    for _ in 0..u8::MAX {
        oversized_items.push(item(Subject::Kind(Kind::Money), b"", Class::Decide)).unwrap();
    }
    oversized_items.push(item(Subject::Kind(Kind::Retry), b"one retry", Class::Ask)).unwrap();
    let reaches_rows: [ReachesRow; 6] = [
        (
            "Agents review",
            Classes::stock(),
            Box::new([
                kind_line(Kind::Wording, 1, Class::Decide),
                kind_line(Kind::Retry, 2, Class::Decide),
                kind_line(Kind::Tests, 3, Class::Decide),
                kind_line(Kind::Findings, 8, Class::Decide),
            ]),
            Box::new([
                kind_line(Kind::Implementation, 4, Class::Ask),
                kind_line(Kind::Dependency, 5, Class::Ask),
                kind_line(Kind::Departure, 6, Class::Ask),
                kind_line(Kind::Findings, 7, Class::Ask),
            ]),
        ),
        ("You approve", Classes::default(), Box::default(), must_ask.clone()),
        (
            "mixed",
            mixed,
            Box::new([set_line(1, 6, Class::Decide)]),
            Box::new([
                kind_line(Kind::Wording, 0, Class::MustAsk),
                kind_line(Kind::Retry, 0, Class::MustAsk),
                kind_line(Kind::Tests, 0, Class::MustAsk),
                kind_line(Kind::Dependency, 2, Class::MustAsk),
                kind_line(Kind::Departure, 0, Class::MustAsk),
                kind_line(Kind::Findings, 0, Class::MustAsk),
                kind_line(Kind::Retry, 5, Class::MustAsk),
                set_line(2, 0, Class::MustAsk),
                kind_line(Kind::Implementation, 1, Class::Ask),
                kind_line(Kind::Wording, 3, Class::Ask),
                set_line(1, 4, Class::Ask),
            ]),
        ),
        ("all decide", all_decide, decide_lines, Box::default()),
        (
            "unchecked",
            unchecked,
            Box::default(),
            Box::new([
                kind_line(Kind::Wording, 0, Class::MustAsk),
                kind_line(Kind::Implementation, 0, Class::MustAsk),
                kind_line(Kind::Tests, 0, Class::MustAsk),
                kind_line(Kind::Dependency, 0, Class::MustAsk),
                kind_line(Kind::Departure, 0, Class::MustAsk),
                kind_line(Kind::Findings, 0, Class::MustAsk),
            ]),
        ),
        (
            "item number does not fit",
            Classes { items: oversized_items.into_boxed(), sets: Box::default() },
            Box::default(),
            must_ask,
        ),
    ];
    for (name, classes, decide, ask) in reaches_rows {
        assert_eq!(
            how::reaches(&classes, c::Budgets::On),
            Reaches {
                decide,
                ask,
                wait: Box::new([
                    kind_line(Kind::Money, 0, Class::Wait),
                    kind_line(Kind::Irreversible, 0, Class::Wait),
                    kind_line(Kind::Rules, 0, Class::Wait),
                    kind_line(Kind::Other, 0, Class::Wait),
                ]),
            },
            "{name}: columns keep settings order and omit unchecked entries"
        );
    }
    let card = w::Card {
        line: None,
        name: b"Chat".as_slice().into(),
        who: b"For each chat".as_slice().into(),
        facts: List::with_capacity(0),
    };
    let charter = w::CharterView { charter: 2, card };
    let roles = |rows| w::View::Roles(w::RolesView { roles: List::from_boxed(rows) });
    for (answer, expected) in [
        (None, false),
        (Some(roles(Box::default())), false),
        (Some(roles(Box::new([charter.clone()]))), true),
        (Some(w::View::Charter(charter)), false),
        (Some(w::View::NotDrawn(w::NotDrawn { words: b"Not drawn".as_slice().into() })), false),
    ] {
        let mut root = fixture(true, false, Read::Reading, answer, ClassesRead::Unread, false);
        assert_eq!(how::facts(&root, f::PROJECT).roles, expected);
        assert_eq!(how::parts(&how::facts(&root, f::PROJECT)).roles, expected);
        assert!(!how::facts(&root, OTHER).roles);
        event(&mut root, Event::Went { place: Place::Address(Address::Repositories { project: f::PROJECT }) });
        assert!(root.pages().roles().is_none(), "Repositories reads no roles");
        assert!(!how::facts(&root, f::PROJECT).roles);
    }
    let root = crate::unlinked(&f::limits(), f::SEED);
    assert_eq!(
        how::facts(&root, f::PROJECT),
        Facts {
            standing_too_large: None,
            rules: List::with_capacity(0),
            period: None,
            standing: Box::default(),
            roles: false,
            home_repository: false,
            read: Read::Reading,
            classes: false,
            several: false
        }
    );
}

#[test]
fn rules_follow_the_shown_rows_and_home_repository() {
    for adopted in [None, Some(false), Some(true)] {
        let mut root = drafting_home(adopted, false, false);
        event(&mut root, Event::Went { place: Place::Address(Address::Repositories { project: f::PROJECT }) });
        let out = event(&mut root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
        let watch = opened(&out);
        up(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
        assert_eq!(how::parts(&how::facts(&root, f::PROJECT)).rules, None, "reading");
        for (reviews, review_column) in
            [(&[][..], false), (&[b"".as_slice()][..], false), (&[b"".as_slice(), b"an agent"][..], true)]
        {
            let mut rows = List::with_capacity(u32::try_from(reviews.len()).unwrap());
            for review in reviews {
                rows.push(w::PathRule {
                    paths: b"payments/**".as_slice().into(),
                    review: (*review).into(),
                    sign_off: b"two of you".as_slice().into(),
                    lands: b"once two have signed this head".as_slice().into(),
                })
                .unwrap();
            }
            deliver_ways(&mut root, watch, rows, None);
            let facts = how::facts(&root, f::PROJECT);
            assert_eq!(facts.rules.len(), u32::try_from(reviews.len()).unwrap());
            let parts = how::parts(&facts);
            let expected = if reviews.is_empty() {
                None
            } else {
                Some(how::Rules { add: adopted == Some(true), review: review_column })
            };
            assert_eq!(parts.rules, expected);
            assert_eq!(how::parts(&Facts { read: Read::Reading, ..facts.clone() }).rules, None);
            assert_eq!(how::parts(&Facts { read: Read::Ended, ..facts }).rules, None);
        }
        up(&mut root, Up::WatchEnded { watch, end: c::WatchEnd::SubjectEnded });
        let facts = how::facts(&root, f::PROJECT);
        assert!(facts.rules.is_empty());
        assert_eq!(how::parts(&facts).rules, None, "ended after rows were shown");
    }
}

#[expect(clippy::disallowed_methods, reason = "ordinary fixture maps owned wire fields")]
pub(super) fn follow_row(
    paths: &[&[u8]],
    start: w::FollowStart,
    lag: u32,
    verdict: Option<w::FollowVerdict>,
) -> w::FollowView {
    let repo = w::FollowRepository { forge: 1, repository: 7 };
    let setting = w::Follow {
        source: w::FollowSource {
            repository: repo.clone(),
            branch: b"main".as_slice().into(),
            paths: List::from_boxed(paths.iter().map(|p| Box::from(*p)).collect()),
        },
        target: w::FollowTarget { repository: repo, branch: b"main".as_slice().into() },
        owner: w::FollowOwner::Person(w::FollowPerson { person: 4 }),
        start,
        way: None,
        verification: w::FollowCheck {
            workflow: b".forgejo/workflows/vsr-tests.yml".as_slice().into(),
            artifact: b"results".as_slice().into(),
            format: w::FollowFormat::Junit,
        },
    };
    let parity = verdict.map(|verdict| w::FollowParity {
        source: [0xab; 32],
        head: [0xcd; 32],
        verdict,
        run: b"check".as_slice().into(),
    });
    w::FollowView {
        number: 1,
        setting,
        source: b"cowsql/vsr".as_slice().into(),
        source_branch: b"main".as_slice().into(),
        target: b"cowsql/vsr-rs".as_slice().into(),
        target_branch: b"main".as_slice().into(),
        task: None,
        stopped: None,
        lag,
        entries: List::with_capacity(0),
        skips: List::with_capacity(0),
        parity,
    }
}
fn tier_stop(name: &[u8], checks: Option<&[u8]>, step: w::PathStep) -> w::Stop {
    let mut facts = List::with_capacity(1);
    if let Some(checks) = checks {
        facts.push(w::Fact { label: b"Checks".as_slice().into(), value: checks.into() }).unwrap();
    }
    w::Stop {
        step,
        actor: w::Actor::Code,
        words: b"verify".as_slice().into(),
        needed: false,
        over: Box::default(),
        opens: w::Opens::Tier(w::OpensTier { name: name.into() }),
        card: w::Card { line: None, name: name.into(), who: Box::default(), facts },
    }
}
#[test]
#[expect(clippy::disallowed_macros, clippy::disallowed_types, reason = "ordinary table varies optional member lists")]
#[expect(clippy::too_many_lines, reason = "one table checks owners, paths, parity and tier selection")]
fn follows_boxes_follow_only_the_read_documents() {
    use how::{Follow, Landed, Owner, Tier, Tiers};
    let pat = super::team::member(4, c::PartyKind::Person, b"Pat", c::HeldRole::Member);
    let login = super::team::member(4, c::PartyKind::Person, b"", c::HeldRole::Member);
    let main = w::BranchPath {
        gathered: None,
        repository: None,
        branch: b"main".as_slice().into(),
        stops: List::from_boxed(Box::new([
            tier_stop(b"fuzz", Some(b"fuzzing for 6 hours"), w::PathStep::Verify),
            tier_stop(b"msan", None, w::PathStep::Verify),
            tier_stop(b"goal-check", None, w::PathStep::Check),
        ])),
    };
    let tiers = Tiers {
        branch: b"main".as_slice().into(),
        tiers: Box::new([
            Tier { name: b"fuzz".as_slice().into(), checks: Some(b"fuzzing for 6 hours".as_slice().into()) },
            Tier { name: b"msan".as_slice().into(), checks: None },
        ]),
    };
    let base = Follow {
        source: b"cowsql/vsr".as_slice().into(),
        source_branch: b"main".as_slice().into(),
        target: b"cowsql/vsr-rs".as_slice().into(),
        target_branch: b"main".as_slice().into(),
        paths: Box::new([b"src".as_slice().into(), b"include".as_slice().into()]),
        owner: Owner::Named(b"Pat".as_slice().into()),
        code_starts: false,
        workflow: b".forgejo/workflows/vsr-tests.yml".as_slice().into(),
        lag: 2,
        parity: b"check passes at abababababab".as_slice().into(),
        stopped: None,
    };
    let passed = follow_row(&[b"src", b"include"], w::FollowStart::Owner, 2, Some(w::FollowVerdict::Passed));
    let code = follow_row(&[], w::FollowStart::Code, 0, None);
    let failing = follow_row(
        &[b"src", b"include", b"tests"],
        w::FollowStart::Owner,
        1,
        Some(w::FollowVerdict::Failing(w::FollowFailing { count: 7 })),
    );
    let mut stopped = follow_row(&[], w::FollowStart::Owner, 0, Some(w::FollowVerdict::Many));
    stopped.stopped = Some(b"Check is missing".as_slice().into());
    let stopped = stopped;
    let panel = |row| w::FollowsPanel {
        project: f::PROJECT,
        follows: List::from_boxed(Box::new([row])),
        dependencies: List::with_capacity(0),
    };
    for (name, panel, path, members, reader, expected) in [
        (
            "Pat and tiers",
            Some(panel(passed.clone())),
            Some(&main),
            Some(vec![pat.clone()]),
            2,
            Landed { too_large: None, follows: Box::new([base.clone()]), tiers: Some(tiers.clone()) },
        ),
        (
            "reader owns",
            Some(panel(passed.clone())),
            None,
            None,
            4,
            Landed { too_large: None, follows: Box::new([Follow { owner: Owner::You, ..base.clone() }]), tiers: None },
        ),
        (
            "login",
            Some(panel(passed.clone())),
            None,
            Some(vec![login]),
            2,
            Landed {
                too_large: None,
                follows: Box::new([Follow { owner: Owner::Named(b"login".as_slice().into()), ..base.clone() }]),
                tiers: None,
            },
        ),
        (
            "members unread",
            Some(panel(passed.clone())),
            None,
            None,
            2,
            Landed {
                too_large: None,
                follows: Box::new([Follow { owner: Owner::Unknown, ..base.clone() }]),
                tiers: None,
            },
        ),
        (
            "owner absent",
            Some(panel(passed)),
            None,
            Some(vec![]),
            2,
            Landed {
                too_large: None,
                follows: Box::new([Follow { owner: Owner::Unknown, ..base.clone() }]),
                tiers: None,
            },
        ),
        (
            "code, no paths, no parity",
            Some(panel(code)),
            None,
            Some(vec![pat.clone()]),
            2,
            Landed {
                too_large: None,
                follows: Box::new([Follow {
                    paths: Box::default(),
                    code_starts: true,
                    lag: 0,
                    parity: b"no check yet".as_slice().into(),
                    ..base.clone()
                }]),
                tiers: None,
            },
        ),
        (
            "three paths, failing",
            Some(panel(failing)),
            None,
            Some(vec![pat.clone()]),
            2,
            Landed {
                too_large: None,
                follows: Box::new([Follow {
                    paths: Box::new([
                        b"src".as_slice().into(),
                        b"include".as_slice().into(),
                        b"tests".as_slice().into(),
                    ]),
                    lag: 1,
                    parity: b"7 failing at abababababab".as_slice().into(),
                    ..base.clone()
                }]),
                tiers: None,
            },
        ),
        (
            "stopped, many",
            Some(panel(stopped)),
            None,
            Some(vec![pat]),
            2,
            Landed {
                too_large: None,
                follows: Box::new([Follow {
                    paths: Box::default(),
                    lag: 0,
                    parity: b"many failing at abababababab".as_slice().into(),
                    stopped: Some(b"Check is missing".as_slice().into()),
                    ..base
                }]),
                tiers: None,
            },
        ),
        (
            "no follows read",
            None,
            Some(&main),
            None,
            2,
            Landed { too_large: None, follows: Box::default(), tiers: Some(tiers) },
        ),
        ("neither read", None, None, None, 2, Landed { too_large: None, follows: Box::default(), tiers: None }),
    ] {
        assert_eq!(how::follows(panel.as_ref(), path, members.as_deref(), reader, &[]), expected, "{name}");
    }
}

#[test]
fn task_follow_owner_uses_the_roles_title_else_its_number_never_you() {
    let mut row = follow_row(&[], w::FollowStart::Owner, 0, None);
    let mut setting = row.setting;
    setting.owner = w::FollowOwner::Task(w::FollowOwnerTask { task: 52 });
    row.setting = setting;
    let panel = w::FollowsPanel {
        project: f::PROJECT,
        follows: List::from_boxed(Box::new([row])),
        dependencies: List::with_capacity(0),
    };
    let roles = [how::Standing { number: 52, title: b"Prover".as_slice().into(), left: 0, budget: 0 }];
    for (roles, expected) in [(roles.as_slice(), b"Prover".as_slice()), ([].as_slice(), b"task 52".as_slice())] {
        let landed = how::follows(Some(&panel), None, None, 52, roles);
        assert_eq!(landed.follows.first().unwrap().owner, how::Owner::Named(expected.into()));
    }
}

fn dial_root() -> Domain {
    config_session(me(false, false, true)).0
}

fn config_session(me: c::Me) -> (Domain, Queue<Request>) {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let me_watch = f::start(&mut root, List::with_capacity(0));
    up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
    let out =
        up(&mut root, Up::Watched { watch: me_watch, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))) });
    (root, out)
}

fn dial_fixture() -> (Domain, Token) {
    let mut root = dial_root();
    let out = event(&mut root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    let watch = dial_opened(&out).expect("How work runs opens the dial watch");
    up(&mut root, Up::Watched { watch, event: c::WatchEvent::Opened });
    (root, watch)
}

fn launchpad_dial_root() -> (Domain, Queue<Request>) {
    let mut root = dial_root();
    let out = enter_config_launchpad(&mut root);
    (root, out)
}

fn enter_config_launchpad(root: &mut Domain) -> Queue<Request> {
    event(root, Event::Launchpad);
    event(root, Event::Went { place: Place::Address(Address::Home { project: f::PROJECT }) })
}

fn open_config(root: &mut Domain) -> Token {
    let watch = dial_opened(&event(root, Event::Config)).expect("the first Config frame opens the dial");
    up(root, Up::Watched { watch, event: c::WatchEvent::Opened });
    watch
}

fn dial_opened(out: &Queue<Request>) -> Option<Token> {
    let mut opened = None;
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Open { watch, subject: jig_client::Watchable::Family { scope, window, record }, .. },
                },
        } = request
            && let Some(watching) = wire::decode_watching(&record.bytes, &w::CEILINGS)
            && watching.watch == w::Watch::Dial
        {
            assert_eq!(*scope, c::Scope::Own);
            assert_eq!(*window, c::Window { rows: 0, after: None });
            assert!(opened.replace(*watch).is_none(), "one dial watch");
        }
    }
    opened
}

fn deliver_dials(root: &mut Domain, watch: Token, document: &w::Dials, digest: u8) {
    up(
        root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::dials(document),
            },
            digest: [digest; 32],
        },
    );
}

fn dial_row(project: u32, position: w::ReachDial) -> w::DialRow {
    w::DialRow { project, position }
}

#[test]
fn how_work_runs_holds_the_own_dial_and_reads_each_project() {
    let (mut root, watch) = dial_fixture();
    assert_eq!(how::dial_choice(&root, f::PROJECT), None);
    let document = w::Dials {
        rows: List::from_boxed(Box::new([
            dial_row(f::PROJECT, w::ReachDial::HandsOn),
            dial_row(OTHER, w::ReachDial::HandsOff),
        ])),
    };
    deliver_dials(&mut root, watch, &document, 3);
    assert_eq!(how::dial(&document, f::PROJECT), w::ReachDial::HandsOn);
    assert_eq!(how::dial(&document, OTHER), w::ReachDial::HandsOff);
    assert_eq!(how::dial(&document, 3), w::ReachDial::AsSet);
    assert_eq!(
        how::dial_choice(&root, f::PROJECT),
        Some(how::DialChoice { position: w::ReachDial::HandsOn, sending: false })
    );
    let out = event(&mut root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    assert!(dial_opened(&out).is_none());
    let out = event(&mut root, Event::Went { place: Place::Address(Address::Ask { project: f::PROJECT }) });
    assert!(dial_opened(&out).is_none());
    assert!(dial_closed(&out, watch), "leaving How work runs closes the dial watch");
    assert_eq!(how::dial_choice(&root, f::PROJECT), None);
}

fn dial_closed(out: &Queue<Request>, watch: Token) -> bool {
    for request in out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch: number } } } =
            request
            && *number == watch
        {
            return true;
        }
    }
    false
}

#[test]
fn config_opens_its_dial_once_and_keeps_it_away() {
    let (mut root, initial) = launchpad_dial_root();
    assert!(dial_opened(&initial).is_none());
    let watch = open_config(&mut root);
    let left = event(&mut root, Event::Went { place: Place::Address(Address::Chat { task: f::acts::TASK }) });
    deliver_dials(
        &mut root,
        watch,
        &w::Dials { rows: List::from_boxed(Box::new([dial_row(f::PROJECT, w::ReachDial::HandsOn)])) },
        1,
    );
    let returned = event(&mut root, Event::Returned { place: Place::Address(Address::Home { project: f::PROJECT }) });
    for out in [&left, &returned, &event(&mut root, Event::Config)] {
        assert!(dial_opened(out).is_none());
        assert!(!dial_closed(out, watch));
    }
    assert_eq!(
        how::dial_choice(&root, f::PROJECT),
        Some(how::DialChoice { position: w::ReachDial::HandsOn, sending: false }),
    );
    let switched = event(&mut root, Event::Went { place: Place::Address(Address::Home { project: OTHER }) });
    assert!(dial_closed(&switched, watch));
    assert!(dial_opened(&switched).is_none());
    up(&mut root, Up::WatchEnded { watch, end: c::WatchEnd::Closed });
    assert_ne!(open_config(&mut root), watch);
}

#[test]
fn config_reads_each_delivery_only_while_the_watch_is_available() {
    for end in [c::WatchEnd::NotAllowed, c::WatchEnd::SubjectEnded] {
        let (mut root, _) = launchpad_dial_root();
        let watch = open_config(&mut root);
        assert_eq!(how::dial_choice(&root, f::PROJECT), None);
        for (project, position, want, digest) in [
            (OTHER, w::ReachDial::HandsOn, w::ReachDial::AsSet, 1),
            (f::PROJECT, w::ReachDial::HandsOff, w::ReachDial::HandsOff, 2),
        ] {
            let document = w::Dials { rows: List::from_boxed(Box::new([dial_row(project, position)])) };
            deliver_dials(&mut root, watch, &document, digest);
            assert_eq!(how::dial_choice(&root, f::PROJECT), Some(how::DialChoice { position: want, sending: false }));
        }
        up(&mut root, Up::WatchEnded { watch, end });
        assert_eq!(how::dial_choice(&root, f::PROJECT), None);
    }
}

#[test]
fn config_writes_once_then_reports_the_answer_and_follows_the_document() {
    use crate::pages::needs::Toasted;
    for (outcome, want) in [
        (w::Outcome::Dial, Toasted::DialSaved { project: f::PROJECT, position: w::ReachDial::HandsOff }),
        (w::Outcome::ForgeRefused(w::ForgeRefused { reason: w::ForgeReason::TooLarge }), Toasted::DialUnchanged),
        (w::Outcome::Unknown, Toasted::DialUnchanged),
    ] {
        let (mut root, _) = launchpad_dial_root();
        let watch = open_config(&mut root);
        deliver_dials(&mut root, watch, &w::Dials { rows: List::with_capacity(0) }, 1);
        assert!(set_dial(&mut root, OTHER, w::ReachDial::HandsOff).is_empty());
        let out = set_dial(&mut root, f::PROJECT, w::ReachDial::HandsOff);
        let attempt = dial_send(&out);
        assert_eq!(
            how::dial_choice(&root, f::PROJECT),
            Some(how::DialChoice { position: w::ReachDial::HandsOff, sending: true })
        );
        assert!(set_dial(&mut root, f::PROJECT, w::ReachDial::HandsOn).is_empty());
        dial_answer(&mut root, attempt, outcome);
        assert_eq!(root.pages().needs().toast(), Some(&want));
        assert_eq!(
            how::dial_choice(&root, f::PROJECT),
            Some(how::DialChoice { position: w::ReachDial::AsSet, sending: false })
        );
    }
}

fn set_dial(root: &mut Domain, project: u32, position: w::ReachDial) -> Queue<Request> {
    event(root, Event::Act { action: Action::Pages(Act::SetDial { project, position }) })
}

fn dial_send(out: &Queue<Request>) -> Token {
    let mut sends = List::with_capacity(1);
    for request in out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Send { attempt, request, .. } },
        } = request
        {
            sends.push((*attempt, request)).expect("only one dial request");
        }
    }
    let [(attempt, jig_client::Ask::Family { scope, record })] = sends.as_slice() else {
        panic!("one family send: {sends:?}")
    };
    assert_eq!(*scope, c::Scope::Project(f::PROJECT));
    assert_eq!(
        wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request,
        w::Request::SetDial(w::SetDial { project: f::PROJECT, position: w::ReachDial::HandsOff })
    );
    *attempt
}

fn dial_answer(root: &mut Domain, attempt: Token, outcome: w::Outcome) {
    up(
        root,
        Up::Answer {
            attempt,
            envelope: skein_lib::RequestEnvelope::Final,
            answer: Some(jig_client::Answered::Family(jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::answer(&w::Answer { outcome }),
            })),
            why: None,
        },
    );
}

#[test]
fn set_dial_writes_once_and_falls_back_to_the_watched_row_on_failure() {
    use crate::pages::needs::Toasted;
    for (outcome, saved) in [
        (w::Outcome::Dial, true),
        (w::Outcome::ForgeRefused(w::ForgeRefused { reason: w::ForgeReason::TooLarge }), false),
        (w::Outcome::Unknown, false),
    ] {
        let (mut root, watch) = dial_fixture();
        assert!(set_dial(&mut root, f::PROJECT, w::ReachDial::HandsOff).is_empty());
        deliver_dials(&mut root, watch, &w::Dials { rows: List::with_capacity(0) }, 1);
        assert!(set_dial(&mut root, OTHER, w::ReachDial::HandsOff).is_empty());
        let out = set_dial(&mut root, f::PROJECT, w::ReachDial::HandsOff);
        let attempt = dial_send(&out);
        assert_eq!(
            how::dial_choice(&root, f::PROJECT),
            Some(how::DialChoice { position: w::ReachDial::HandsOff, sending: true })
        );
        assert!(set_dial(&mut root, f::PROJECT, w::ReachDial::HandsOn).is_empty());
        if saved {
            let document =
                w::Dials { rows: List::from_boxed(Box::new([dial_row(f::PROJECT, w::ReachDial::HandsOff)])) };
            deliver_dials(&mut root, watch, &document, 2);
        }
        dial_answer(&mut root, attempt, outcome);
        let (toast, position) = if saved {
            (Toasted::DialSaved { project: f::PROJECT, position: w::ReachDial::HandsOff }, w::ReachDial::HandsOff)
        } else {
            (Toasted::DialUnchanged, w::ReachDial::AsSet)
        };
        assert_eq!(root.pages().needs().toast(), Some(&toast));
        assert_eq!(how::dial_choice(&root, f::PROJECT), Some(how::DialChoice { position, sending: false }));
    }
}

const STATUS_AGENT_KIND: u32 = 23;
const NEWEST_SETTINGS: u32 = 7;
const STALE_NEWEST: u32 = 8;

fn status_agent_setting() -> c::Setting {
    c::Setting::Application { kind: STATUS_AGENT_KIND, scope: f::PROJECT, number: 1 }
}

fn status_agent_read(out: &Queue<Request>) -> Token {
    let mut reads = List::with_capacity(1);
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Read { read, what: Readable::Family { scope, record, .. } },
                },
        } = request
        {
            if record.family != wire::FORGE {
                continue;
            }
            let query = wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap();
            let w::Read::Setting(setting) = query.read else { continue };
            assert_eq!(*scope, c::Scope::Project(f::PROJECT));
            assert_eq!(setting, w::SettingRead { kind: STATUS_AGENT_KIND, scope: f::PROJECT, number: 1 });
            reads.push(*read).expect("one status agent setting read");
        }
    }
    reads.get(0).copied().expect("status agent setting read")
}

fn deliver_status_agent(root: &mut Domain, read: Token, on: Option<bool>) {
    let (revision, value) = match on {
        Some(on) => (Some(NEWEST_SETTINGS), Some(w::StatusAgent { on }.encode(&w::CEILINGS).unwrap())),
        None => (None, None),
    };
    let answer = w::SettingAnswer {
        revision,
        value,
        files: List::with_capacity(0),
        areas_from: None,
        combine_from: None,
        stock: None,
        inactive: List::with_capacity(0),
    };
    let result = Readout::Family { family: wire::FORGE, record: Some(wire::setting_answer(&answer)) };
    up(root, Up::ReadDone { read, result });
}

fn no_status_or_look(out: &Queue<Request>, root: &Domain) {
    let status = crate::forge::status::watch(f::PROJECT, &f::limits().forge).unwrap();
    for request in out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
            if let Down::Open { subject, .. } = down {
                assert_ne!(*subject, status, "Config must not open the status document");
            }
            if let Down::Send { request: jig_client::Ask::Family { record, .. }, .. } = down
                && let w::Request::Looked(look) = wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request
            {
                panic!("Config sent Looked for {}", look.project);
            }
        }
    }
    assert!(root.pages().launchpad_status_tab().is_none());
}

#[test]
fn config_reads_the_setting_on_every_show_without_looking() {
    let (mut root, _) = launchpad_dial_root();
    let first = event(&mut root, Event::Config);
    deliver_status_agent(&mut root, status_agent_read(&first), Some(true));
    let later = event(&mut root, Event::Config);
    assert_ne!(status_agent_read(&first), status_agent_read(&later));
    for out in [&first, &later] {
        no_status_or_look(out, &root);
    }
}

#[test]
fn config_reads_an_absent_or_false_setting_as_off() {
    for value in [None, Some(false)] {
        let (mut root, _) = launchpad_dial_root();
        let read = status_agent_read(&event(&mut root, Event::Config));
        deliver_status_agent(&mut root, read, value);
        assert_eq!(status_agent::choice(&root, f::PROJECT), Some(status_agent::Choice { on: false, sending: false }));
    }
}

fn status_agent_fixture(watch_settings: bool) -> Domain {
    let mut me = me(false, false, true);
    if !watch_settings {
        me.deployment_role = None;
    }
    let (mut root, opened) = config_session(me);
    if watch_settings {
        let mut settings = None;
        for request in &opened {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: jig_client::Watchable::Jig(c::Subject::Settings), .. },
                    },
            } = request
            {
                settings = Some(*watch);
            }
        }
        let settings = settings.expect("deployment role has a settings watch");
        let document = |newest| c::SettingsDocument {
            newest,
            settings: List::uncapped(),
            held: List::uncapped(),
            pending: List::uncapped(),
        };
        for newest in [NEWEST_SETTINGS - 1, NEWEST_SETTINGS] {
            up(
                &mut root,
                Up::Watched {
                    watch: settings,
                    event: c::WatchEvent::Delivered(c::Delivery::Settings(Box::new(document(newest)))),
                },
            );
        }
    }
    enter_config_launchpad(&mut root);
    let read = status_agent_read(&event(&mut root, Event::Config));
    deliver_status_agent(&mut root, read, None);
    root
}

fn set_status_agent(root: &mut Domain) -> Queue<Request> {
    event(root, Event::Act { action: Action::Pages(Act::SetStatusAgent { project: f::PROJECT, on: true }) })
}

fn status_agent_sends(out: &Queue<Request>) -> List<(Token, c::ChangeSettings)> {
    let mut sends = List::uncapped();
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down { down: Down::Send { attempt, request: jig_client::Ask::Jig(ask), .. } },
        } = request
            && let c::Ask::ChangeSettings(change) = ask.as_ref()
        {
            sends.push((*attempt, change.clone())).unwrap();
        }
    }
    sends
}

fn status_agent_send(out: &Queue<Request>, against: u32) -> Token {
    let sends = status_agent_sends(out);
    let [(attempt, change)] = sends.as_slice() else { panic!("one status agent change: {sends:?}") };
    assert_eq!(change.against, against);
    assert_eq!(change.running, c::Running::Stays);
    assert_eq!(
        change.items.as_slice(),
        [c::SettingItem {
            setting: status_agent_setting(),
            edit: c::SettingEdit::Set(c::SettingSet { value: c::SettingValue::Application(Box::from([1_u8])) }),
        }]
    );
    *attempt
}

#[test]
fn status_agent_writes_against_the_newest_settings_revision() {
    let mut root = status_agent_fixture(true);
    status_agent_send(&set_status_agent(&mut root), NEWEST_SETTINGS);
}

#[test]
fn status_agent_writes_against_zero_without_a_settings_watch() {
    let mut root = status_agent_fixture(false);
    status_agent_send(&set_status_agent(&mut root), 0);
}

fn stale_status_agent(root: &mut Domain, attempt: Token, newest: u32) -> Queue<Request> {
    up(
        root,
        Up::Answer {
            attempt,
            envelope: skein_lib::RequestEnvelope::Final,
            answer: Some(jig_client::Answered::Jig(c::Answer::Refused {
                refusal: c::Refusal::Stale(c::RefusalStale { newest }),
                at: None,
            })),
            why: None,
        },
    )
}

#[test]
fn status_agent_retries_stale_only_once_against_its_revision() {
    let mut root = status_agent_fixture(true);
    let first = status_agent_send(&set_status_agent(&mut root), NEWEST_SETTINGS);
    let out = stale_status_agent(&mut root, first, STALE_NEWEST);
    let retry = status_agent_send(&out, STALE_NEWEST);
    let out = stale_status_agent(&mut root, retry, STALE_NEWEST + 1);
    assert!(status_agent_sends(&out).is_empty());
    status_agent_read(&out);
    assert_eq!(root.take_status_agent_answer(), Some(status_agent::Answer::Unchanged));
}

#[test]
fn status_agent_refreshes_when_an_unanswered_change_expires() {
    // Me offers 1000 seconds of retention; the unresolved answer becomes Unknown.
    const PAST_RETENTION: skein_lib::Duration = skein_lib::Duration::from_secs(1001);
    let mut root = status_agent_fixture(false);
    let out = set_status_agent(&mut root);
    let attempt = status_agent_send(&out, 0);
    up(&mut root, Up::Answer { attempt, envelope: skein_lib::RequestEnvelope::Lost, answer: None, why: None });
    let mut env = f::env(&f::limits());
    env.now = env.now.saturating_add(PAST_RETENTION);
    env.wall = skein_lib::Wall::from_nanos(env.wall.as_nanos().saturating_add(PAST_RETENTION.as_nanos()));
    let mut out = Queue::uncapped();
    crate::fire(&mut root, &env, &mut out);
    status_agent_read(&out);
    assert_eq!(root.take_status_agent_answer(), Some(status_agent::Answer::Unchanged));
}
