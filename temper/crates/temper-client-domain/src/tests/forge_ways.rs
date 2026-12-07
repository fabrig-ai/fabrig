//! Session settings and proposal reads (client/pages/settings.md, 2).
use super::fixtures as f;
use crate::{
    Address, Domain, Event, Place, Request,
    forge::{
        self,
        ways::{self, Route},
    },
};
use jig_client::{Down, Link, Readable, Readout, Told, Up, Watchable, contract as c};
use skein_lib::{List, Queue, Token};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_protocol_reaches::Classes;
const OTHER: u32 = 17;
const NEWEST: u32 = 8;
const NEXT: u32 = 9;

fn event(root: &mut Domain, event: Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::step(root, &f::env(&f::limits()), event, &mut out);
    out
}
fn up(root: &mut Domain, up: Up) -> Queue<Request> {
    event(root, Event::Client { event: jig_client::Event::Up { up } })
}
fn go(root: &mut Domain, address: Address) -> Queue<Request> {
    event(root, Event::Went { place: Place::Address(address) })
}
fn opening(out: &Queue<Request>) -> Option<Token> {
    for request in out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
        } = request
            && *subject == Watchable::Jig(c::Subject::Settings)
        {
            return Some(*watch);
        }
    }
    None
}
fn reads(out: &Queue<Request>, kind: u32) -> Box<[(Token, u32)]> {
    let mut reads = List::with_capacity(f::limits().client.domain.reads);
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Read { read, what: Readable::Family { scope, record, window } },
                },
        } = request
            && let w::Read::Setting(value) = &wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
            && value.kind == kind
        {
            assert_eq!(*scope, c::Scope::Project(value.scope));
            assert_eq!(*window, c::Window { rows: 0, after: None });
            assert_eq!((record.family, record.version, value.number), (wire::FORGE, wire::CLIENT_VERSION, 1));
            reads.push((*read, value.scope)).unwrap();
        }
    }
    reads.into_boxed()
}
fn me() -> c::Me {
    let mut me = f::chats::me();
    let mut other = me.projects.get(0).unwrap().clone();
    other.project = OTHER;
    let mut projects = List::with_capacity(2);
    projects.push(me.projects.get(0).unwrap().clone()).unwrap();
    projects.push(other).unwrap();
    me.projects = projects;
    me
}
struct Fixture {
    root: Domain,
    settings: Token,
    me: Token,
}
fn opened() -> (Fixture, Queue<Request>) {
    let mut root = crate::unlinked(&f::limits(), f::SEED);
    let me_watch = f::start(&mut root, List::with_capacity(0));
    up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
    let out = up(
        &mut root,
        Up::Watched { watch: me_watch, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me()))) },
    );
    let settings = opening(&out).expect("session settings");
    (Fixture { root, settings, me: me_watch }, out)
}
fn fixture() -> Fixture {
    let (mut f, _) = opened();
    document(&mut f, NEWEST, &[]);
    f
}
fn document(f: &mut Fixture, newest: u32, lines: &[(u32, u32, Option<u32>, c::SettingFollows)]) -> Queue<Request> {
    let mut settings = List::with_capacity(u32::try_from(lines.len()).unwrap());
    for (kind, project, last, follows) in lines {
        settings
            .push(c::SettingLine {
                name: None,
                setting: c::Setting::Application { kind: *kind, scope: *project, number: 1 },
                shown: None,
                last: *last,
                follows: follows.clone(),
                application: None,
            })
            .unwrap();
    }
    up(
        &mut f.root,
        Up::Watched {
            watch: f.settings,
            event: c::WatchEvent::Delivered(c::Delivery::Settings(Box::new(c::SettingsDocument {
                newest,
                settings,
                held: List::with_capacity(0),
                pending: List::with_capacity(0),
            }))),
        },
    )
}
fn questions_bytes(route: Route) -> Box<[u8]> {
    let route = match route {
        Route::None => w::QuestionsRoute::None,
        Route::Up => w::QuestionsRoute::Up,
    };
    w::ProjectQuestions { route }.encode(&w::CEILINGS).unwrap()
}
#[test]
fn the_watch_is_held_for_the_session_and_home_reads_it() {
    let (mut f, _) = opened();
    let settings = f.root.forge().settings_handle();
    for address in [
        Address::Home { project: f::PROJECT },
        Address::Settings { project: f::PROJECT },
        Address::Home { project: OTHER },
    ] {
        let out = go(&mut f.root, address);
        assert!(opening(&out).is_none());
        assert!(f.root.client().document(settings).is_some());
        if let Some(home) = f.root.pages().home() {
            assert_eq!(home.settings, settings);
        }
        for request in &out {
            if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
                request
            {
                assert_ne!(*watch, f.settings);
            }
        }
    }
    for end in [c::WatchEnd::NotAllowed, c::WatchEnd::SubjectEnded] {
        let mut f = fixture();
        up(&mut f.root, Up::WatchEnded { watch: f.settings, end });
        assert!(
            opening(&up(
                &mut f.root,
                Up::Watched { watch: f.me, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me()))) }
            ))
            .is_none()
        );
        let mut out = Queue::uncapped();
        for link in [Link::Offline, Link::Live] {
            crate::route::told(&mut f.root, &f::env(&f::limits()), Told::Link { link }, &mut out);
        }
        assert!(opening(&out).is_none(), "ended until next sign-in");
        up(&mut f.root, Up::SignedOut);
        let out = up(&mut f.root, Up::SignedIn);
        let mut next = opening(&out);
        let me_watch = f.me;
        let out = up(
            &mut f.root,
            Up::Watched { watch: me_watch, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me()))) },
        );
        next = next.or(opening(&out));
        assert_ne!(next.expect("next sign-in reopens settings"), f.settings);
    }
}
#[test]
fn opening_a_project_or_showing_another_projects_card_reads_no_kind_eight() {
    let (mut f, out) = opened();
    assert!(reads(&out, 8).is_empty());
    for address in [Address::Home { project: OTHER }, Address::Settings { project: f::PROJECT }] {
        assert!(reads(&go(&mut f.root, address), 8).is_empty());
    }
    let (mut root, watch) = f::inbox_home(crate::address::Filter::ALL);
    up(&mut root, Up::FamilyServed { family: wire::FORGE, served: true });
    let out = up(
        &mut root,
        Up::Watched { watch: Token::new(0), event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me()))) },
    );
    assert!(reads(&out, 8).is_empty());
    let rows = List::from_boxed(Box::new([f::inbox_entry(f::acts::QUESTION, c::InboxGroup::Questions, OTHER, 0)]));
    let inbox = crate::tests::documents::inbox(rows, 1, c::Count { value: 0, limited: false }, 0, false);
    let out =
        up(&mut root, Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(inbox))) });
    assert!(reads(&out, 8).is_empty());
    let mut read = None;
    for request in &out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Read { read: token, what: Readable::Jig(c::Read::Question { .. }) },
                },
        } = request
        {
            read = Some(*token);
        }
    }
    let out = up(
        &mut root,
        Up::ReadDone {
            read: read.expect("other project's question"),
            result: Readout::Jig(c::ReadResult::Value(f::acts::question())),
        },
    );
    let inbox = root.pages().inbox().unwrap();
    let shown = root.pages().needs().shown(inbox, root.forge().approvals()).unwrap();
    assert_eq!(shown.project(), Some(OTHER));
    assert!(reads(&out, 8).is_empty());
}
#[test]
fn how_work_runs_neither_reads_nor_writes_project_questions() {
    let (mut f, out) = opened();
    let tab = Address::Settings { project: f::PROJECT };
    for out in [
        out,
        go(&mut f.root, tab),
        document(&mut f, NEWEST, &[]),
        document(&mut f, NEXT, &[(6, f::PROJECT, Some(NEXT), c::SettingFollows::Change)]),
        event(&mut f.root, Event::Client { event: jig_client::Event::Stored }),
        go(&mut f.root, Address::Repositories { project: f::PROJECT }),
    ] {
        assert!(reads(&out, 6).is_empty(), "the retired select does not read kind 6");
        for request in &out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down { down: Down::Send { request: jig_client::Ask::Jig(ask), .. } },
            } = request
                && let c::Ask::ChangeSettings(_) = ask.as_ref()
            {
                panic!("the page sent ChangeSettings");
            }
        }
    }
    assert_eq!(f.root.forge().settings_newest(), Some(NEXT), "the session still hears revisions");
}

const PROPOSAL: u64 = 91;
fn proposal_cards(key: u64, kind: u32) -> List<crate::pages::inbox::Card> {
    let items = List::with_capacity(0);
    let key = c::ProposalKey { proposer: c::Proposer::Task(12), number: key };
    let mut cards = List::with_capacity(1);
    cards
        .push(crate::pages::inbox::Card {
            launchpad: None,
            withdraw_unread: false,
            whole: None,
            task: None,
            object: c::ObjectKey::Proposal(key),
            group: c::InboxGroup::Proposals,
            project: Some(f::PROJECT),
            position: None,
            unread: None,
            handle: jig_client::Handle { asker: f::FORGE_ASKER, number: 0 },
            page: Some(c::ReadValue::Proposal(Box::new(c::Proposal {
                projects: List::with_capacity(0),
                key,
                project: f::PROJECT,
                reason: c::DocumentText::complete(c::Text::new(Box::from(*b"How I work"), 32).unwrap()),
                action: c::ProposalAction::Settings(Box::new(c::ProposalActionSettings {
                    against: 0,
                    items,
                    review: Some(c::SettingsReview {
                        key: Some(key.number.checked_add(1000).unwrap()),
                        newest: 0,
                        items: List::from_boxed(Box::new([c::ReviewItem {
                            setting: c::Setting::Application { kind, scope: f::PROJECT, number: 1 },
                            edit: c::RevisionItemEdit::Set,
                            now: c::ReviewValue::None,
                            origin: c::SettingOrigin::NotOffered,
                            would_be: c::ReviewValue::None,
                            application: None,
                        }])),
                        cut: false,
                    }),
                    made: None,
                })),
                as_holder: true,
                waiting: c::ProposalWaiting { holder: c::HistoryHolder::Person(73), since: skein_lib::Wall::EPOCH },
                funding: List::with_capacity(0),
                acts: List::with_capacity(0),
            }))),
            words: None,
            key: None,
            outcome: None,
        })
        .unwrap();
    cards
}
fn proposal_read(root: &mut Domain, key: u64) -> Queue<forge::Request> {
    proposal_read_kind(root, key, 6)
}
#[expect(
    clippy::disallowed_methods,
    reason = "map lends each card read value without a list (client/domain-crates.md, 3.1)"
)]
fn proposal_read_kind(root: &mut Domain, key: u64, kind: u32) -> Queue<forge::Request> {
    let mut out = Queue::uncapped();
    ways::proposals(
        &mut root.forge,
        &mut proposal_cards(key, kind).iter().map(|card| card.page.as_ref()),
        f::limits().forge,
        &mut out,
    );
    out
}
fn proposal_handle(out: &Queue<forge::Request>, key: u64) -> jig_client::Handle {
    let mut found = List::with_capacity(1);
    for request in out {
        if let forge::Request::Client {
            asked: jig_client::Event::Read { handle, read: Readable::Family { scope, window, record } },
        } = request
        {
            assert_eq!(*scope, c::Scope::Deployment);
            assert_eq!(*window, c::Window { rows: 1, after: None });
            assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
            let reading = wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap();
            let w::Read::ProposalItems(read) = &reading.read else { panic!("proposal items") };
            assert_eq!(read.key, key.checked_add(1000).unwrap());
            found.push(*handle).unwrap();
        }
    }
    assert_eq!(found.len(), 1);
    *found.get(0).unwrap()
}
fn proposed_page(kind: u32, value: Box<[u8]>) -> Readout {
    edited_page(kind, w::SettingEdit::Set(w::SettingValue { value }), false)
}
fn proposal_told(root: &mut Domain, told: Told) {
    let mut out = Queue::uncapped();
    ways::told(&mut root.forge, &root.client, &told, f::limits().forge, &mut out);
}
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "map lends each card read value without a list (client/domain-crates.md, 3.1)"
)]
fn a_proposals_items_are_read_once_and_bounded() {
    let mut f = fixture();
    let handle = proposal_handle(&proposal_read(&mut f.root, PROPOSAL), PROPOSAL);
    assert!(proposal_read(&mut f.root, PROPOSAL).is_empty());
    proposal_told(&mut f.root, Told::Page { handle, page: proposed_page(6, questions_bytes(Route::Up)) });
    assert_eq!(
        f.root.forge.proposed(PROPOSAL),
        Some([ways::Proposed::Questions { project: f::PROJECT, route: Route::Up }].as_slice())
    );
    assert!(proposal_read(&mut f.root, PROPOSAL).is_empty());
    let mut ended = proposal_cards(PROPOSAL, 6);
    let card = ended.get_mut(0).unwrap();
    card.page = Some(c::ReadValue::Ended(Box::new(c::Ended {
        key: card.object,
        at: None,
        by: None,
        value: c::EndedValue::Proposal(c::ProposalHistory {
            number: PROPOSAL,
            proposer: 12,
            as_holder: true,
            reason: c::DocumentText::complete(c::Text::new(b"How I work".as_slice().into(), 32).unwrap()),
            state: c::ProposalHistoryState::Accepted { by: c::Requester::Person(73) },
            action: c::RetainedAction::Settings(c::RetainedActionSettings {
                projects: List::with_capacity(0),
                against: 0,
                items: List::with_capacity(0),
                made: Some(1),
            }),
        }),
    })));
    let mut out = Queue::uncapped();
    ways::proposals(&mut f.root.forge, &mut ended.iter().map(|card| card.page.as_ref()), f::limits().forge, &mut out);
    assert!(out.is_empty(), "decided proposals ask nothing");
    proposal_told(&mut f.root, Told::Link { link: Link::Offline });
    proposal_told(&mut f.root, Told::Link { link: Link::Live });
    ways::proposals(&mut f.root.forge, &mut ended.iter().map(|card| card.page.as_ref()), f::limits().forge, &mut out);
    assert!(out.is_empty(), "a decided proposal is not read after reconnection");
    assert_eq!(
        f.root.forge.proposed(PROPOSAL),
        Some([ways::Proposed::Questions { project: f::PROJECT, route: Route::Up }].as_slice()),
        "a decided proposal keeps the values it read"
    );
    proposal_handle(&proposal_read(&mut f.root, PROPOSAL), PROPOSAL);
    // Fill the bound, then admit one beyond it: the oldest is evicted.
    for offset in 1..forge::forges::ROWS {
        let key = PROPOSAL.checked_add(u64::from(offset)).unwrap();
        let handle = proposal_handle(&proposal_read(&mut f.root, key), key);
        proposal_told(&mut f.root, Told::Page { handle, page: proposed_page(6, questions_bytes(Route::Up)) });
    }
    assert!(proposal_read(&mut f.root, PROPOSAL).is_empty(), "oldest remains at the bound");
    let beyond = PROPOSAL.checked_add(u64::from(forge::forges::ROWS)).unwrap();
    proposal_handle(&proposal_read(&mut f.root, beyond), beyond);
    proposal_handle(&proposal_read(&mut f.root, PROPOSAL), PROPOSAL);
    proposal_told(&mut f.root, Told::Page { handle, page: proposed_page(6, questions_bytes(Route::Up)) });
    assert_eq!(f.root.forge.proposed(PROPOSAL), None, "an evicted read cannot publish into its replacement");
}
fn rule_page(owned_approval: bool) -> Readout {
    edited_page(2, w::SettingEdit::Removed, owned_approval)
}
fn edited_page(kind: u32, edit: w::SettingEdit, owned_approval: bool) -> Readout {
    let items = List::from_boxed(Box::new([w::ProposalItem { kind, scope: f::PROJECT, number: 1, edit }]));
    let answer = w::ProposalItemsAnswer { items, owned_approval };
    Readout::Family { family: wire::FORGE, record: Some(wire::proposal_items_answer(&answer)) }
}
#[test]
fn proposal_reads_keep_owned_approval_and_refusals() {
    for (kind, page, expected, owned) in [
        (2, rule_page(true), Some(Box::<[ways::Proposed]>::from([])), true),
        (2, rule_page(false), Some(Box::<[ways::Proposed]>::from([])), false),
        (1, rule_page(true), Some(Box::<[ways::Proposed]>::from([])), true),
        (
            8,
            proposed_page(
                8,
                temper_protocol_reaches::classes_record(&Classes::stock()).unwrap().encode(&w::CEILINGS).unwrap(),
            ),
            Some(Box::<[ways::Proposed]>::from([ways::Proposed::Classes {
                project: f::PROJECT,
                classes: Classes::stock(),
            }])),
            false,
        ),
        (
            8,
            edited_page(8, w::SettingEdit::Removed, false),
            Some(Box::<[ways::Proposed]>::from([ways::Proposed::Classes {
                project: f::PROJECT,
                classes: Classes::stock(),
            }])),
            false,
        ),
        (
            8,
            edited_page(8, w::SettingEdit::Reset, false),
            Some(Box::<[ways::Proposed]>::from([ways::Proposed::Classes {
                project: f::PROJECT,
                classes: Classes::stock(),
            }])),
            false,
        ),
        (7, Readout::Limit, None, false),
    ] {
        let mut f = fixture();
        assert!(!f.root.forge().owned_approval(PROPOSAL));
        let handle = proposal_handle(&proposal_read_kind(&mut f.root, PROPOSAL, kind), PROPOSAL);
        assert!(!f.root.forge().owned_approval(PROPOSAL));
        proposal_told(&mut f.root, Told::Page { handle, page });
        assert_eq!(f.root.forge.proposed(PROPOSAL), expected.as_deref());
        assert_eq!(f.root.forge().owned_approval(PROPOSAL), owned);
        assert!(proposal_read_kind(&mut f.root, PROPOSAL, kind).is_empty(), "read once, including a refusal");
    }
}
