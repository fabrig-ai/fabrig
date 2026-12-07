//! Session settings, project reads and immediate edits (client/pages/settings.md, 2).
use super::fixtures as f;
use crate::{
    Address, Domain, Event, Place, Request,
    forge::{
        self,
        ways::{self, Act, Route},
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
fn value(route: Route) -> Box<[u8]> {
    value_at(route, None)
}
fn value_at(route: Route, revision: Option<u32>) -> Box<[u8]> {
    wire::setting_answer(&w::SettingAnswer {
        areas_from: None,
        combine_from: None,
        files: List::with_capacity(0),
        value: Some(questions_bytes(route)),
        revision,
        stock: None,
    })
}
fn page(root: &mut Domain, read: Token, record: Option<Box<[u8]>>) -> Queue<Request> {
    up(root, Up::ReadDone { read, result: Readout::Family { family: wire::FORGE, record } })
}
fn none() -> Box<[u8]> {
    none_at(None)
}
fn none_at(revision: Option<u32>) -> Box<[u8]> {
    wire::setting_answer(&w::SettingAnswer {
        areas_from: None,
        combine_from: None,
        files: List::with_capacity(0),
        value: None,
        revision,
        stock: None,
    })
}
fn set(root: &mut Domain, route: Route) -> Queue<forge::Request> {
    let mut out = Queue::uncapped();
    forge::step(
        &mut root.forge,
        &f::env(&f::limits()).with(f::limits().forge),
        forge::Event::Act { act: forge::Act::Ways(Act::Set { project: f::PROJECT, route }) },
        &mut out,
    );
    out
}
fn sent(out: &mut Queue<forge::Request>) -> (jig_client::Key, c::ChangeSettings) {
    let Some(forge::Request::Send { request, name: None, ask: jig_client::Ask::Jig(ask) }) = out.pop() else {
        panic!("one settings request")
    };
    let c::Ask::ChangeSettings(change) = *ask else { panic!("change settings") };
    (jig_client::Key { asker: f::FORGE_ASKER, number: request.raw() }, change)
}
fn answered(root: &mut Domain, key: jig_client::Key, answer: c::Answer) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::route::told(
        root,
        &f::env(&f::limits()),
        Told::Answered { key, outcome: jig_client::Outcome::Answered(jig_client::Answered::Jig(answer)) },
        &mut out,
    );
    out
}
fn stale() -> c::Answer {
    c::Answer::Refused { refusal: c::Refusal::Stale(c::RefusalStale { newest: NEXT }), at: None }
}

fn initial_read(f: &mut Fixture) -> Token {
    let out = go(&mut f.root, Address::Settings { project: f::PROJECT });
    reads(&out, 6)[0].0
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
fn kind_six_is_read_on_the_tab_alone() {
    let (mut f, out) = opened();
    assert!(reads(&out, 6).is_empty());
    for project in [f::PROJECT, OTHER] {
        let out = go(&mut f.root, Address::Settings { project });
        let found = reads(&out, 6);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, project);
        page(&mut f.root, found[0].0, Some(value(Route::Up)));
        assert_eq!(f.root.forge().questions(project), Some(Route::Up));
        assert!(reads(&go(&mut f.root, Address::Repositories { project }), 6).is_empty());
        assert!(reads(&go(&mut f.root, Address::Settings { project }), 6).is_empty(), "the tab keeps its read");
    }
}
#[test]
fn no_value_is_the_stock() {
    let mut f = fixture();

    let out = go(&mut f.root, Address::Settings { project: f::PROJECT });
    page(&mut f.root, reads(&out, 6)[0].0, Some(none()));
    assert_eq!(f.root.forge().questions(f::PROJECT), Some(Route::None));
}
#[test]
fn a_refused_read_hides_and_a_malformed_value_too() {
    let malformed = wire::setting_answer(&w::SettingAnswer {
        areas_from: None,
        combine_from: None,
        files: List::with_capacity(0),
        revision: None,
        value: Some(b"bad".as_slice().into()),
        stock: None,
    });
    for result in [
        Readout::Limit,
        Readout::NotServed { family: Some(wire::FORGE) },
        Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)),
        Readout::Jig(c::ReadResult::None(c::ReadNone::Refused)),
        Readout::Family { family: wire::FORGE, record: None },
        Readout::Family { family: wire::FORGE, record: Some(malformed) },
    ] {
        let mut f = fixture();
        let read = initial_read(&mut f);
        up(&mut f.root, Up::ReadDone { read, result: result.clone() });
        assert_eq!(f.root.forge().questions(f::PROJECT), None, "{result:?}");
    }
}
#[test]
fn a_line_reads_again_only_for_a_newer_revision_or_a_reset() {
    let kind = 6;
    for line_first in [false, true] {
        for (read_revision, last, count) in [
            (Some(4), Some(4), 0),
            (Some(4), Some(3), 0),
            (Some(4), Some(5), 1),
            (Some(4), None, 1),
            (None, None, 0),
            (None, Some(4), 1),
        ] {
            let (mut f, _) = opened();
            let read = initial_read(&mut f);
            let lines = [(kind, f::PROJECT, last, c::SettingFollows::Change)];
            let out = if line_first {
                assert!(reads(&document(&mut f, NEXT, &lines), kind).is_empty(), "read pending");
                page(&mut f.root, read, Some(none_at(read_revision)))
            } else {
                assert!(reads(&page(&mut f.root, read, Some(none_at(read_revision))), kind).is_empty());
                document(&mut f, NEXT, &lines)
            };
            let found = reads(&out, kind);
            assert_eq!(
                found.len(),
                count,
                "kind {kind}, line first {line_first}, read {read_revision:?}, line {last:?}"
            );
            if let Some((read, _)) = found.first() {
                assert!(reads(&page(&mut f.root, *read, Some(none_at(last))), kind).is_empty());
            }
            assert!(reads(&document(&mut f, NEXT, &lines), kind).is_empty(), "unchanged line");
        }
    }
}
#[test]
fn a_follows_only_change_does_not_read_again() {
    let (mut f, _) = opened();
    let read = initial_read(&mut f);
    assert!(reads(&page(&mut f.root, read, Some(value_at(Route::Up, Some(4)))), 6).is_empty());
    for follows in [c::SettingFollows::Change, c::SettingFollows::Default] {
        assert!(reads(&document(&mut f, NEXT, &[(6, f::PROJECT, Some(4), follows)]), 6).is_empty());
    }
    assert_eq!(f.root.forge().questions(f::PROJECT), Some(Route::Up));
    let found = reads(&document(&mut f, NEXT, &[]), 6);
    assert_eq!(found.len(), 1, "a missing line resets to the stock");
    assert!(reads(&page(&mut f.root, found[0].0, Some(none())), 6).is_empty());
}
#[test]
fn a_default_answer_consumes_the_line_its_read_was_asked_for() {
    let (mut f, _) = opened();
    let read = initial_read(&mut f);
    document(&mut f, NEXT, &[(6, f::PROJECT, Some(4), c::SettingFollows::Change)]);
    let found = reads(&page(&mut f.root, read, Some(none())), 6);
    assert_eq!(found.len(), 1, "the line arrived while the first read was pending");
    assert!(reads(&page(&mut f.root, found[0].0, Some(none())), 6).is_empty(), "one read for that line");
    assert!(reads(&document(&mut f, NEXT, &[(6, f::PROJECT, None, c::SettingFollows::Default)]), 6).is_empty());
    assert_eq!(reads(&document(&mut f, NEXT, &[(6, f::PROJECT, Some(5), c::SettingFollows::Change)]), 6).len(), 1);
}
#[test]
fn one_read_at_a_time() {
    let kind = 6;
    let asked = Route::Up;
    let mut f = fixture();
    let read = initial_read(&mut f);
    for last in [NEWEST, NEXT] {
        assert!(
            reads(&document(&mut f, last, &[(kind, f::PROJECT, Some(last), c::SettingFollows::Change)]), kind)
                .is_empty()
        );
    }
    let out = page(&mut f.root, read, Some(none()));
    let found = reads(&out, kind);
    assert_eq!(found.len(), 1, "one follow-up for all changes");
    assert!(reads(&page(&mut f.root, found[0].0, Some(value_at(asked, Some(NEXT)))), kind).is_empty());
    assert_eq!(f.root.forge().questions(f::PROJECT), Some(asked));
    let mut f = fixture();
    let read = initial_read(&mut f);
    assert!(reads(&go(&mut f.root, Address::Settings { project: OTHER }), kind).is_empty());
    let out = page(&mut f.root, read, Some(value(asked)));
    assert_eq!(f.root.forge().questions(f::PROJECT), None, "the old project's late answer is dropped");
    let found = reads(&out, kind);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, OTHER);
}
#[test]
fn the_link_back_reads_again() {
    for (address, six) in
        [(Address::Repositories { project: f::PROJECT }, 0), (Address::Settings { project: f::PROJECT }, 1)]
    {
        let mut f = fixture();
        let out = go(&mut f.root, address);
        for request in &out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Family { record, .. } } },
            } = request
                && let w::Read::View(_) = &wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
            {
                page(&mut f.root, *read, None);
            }
        }

        for (read, _) in &*reads(&out, 6) {
            page(&mut f.root, *read, Some(none()));
        }
        for request in &out {
            if let Request::Unlinked {
                request:
                    jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Family { record, .. } } },
            } = request
                && let w::Read::View(_) = &wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
            {
                page(&mut f.root, *read, None);
            }
        }
        let mut out = Queue::uncapped();
        for link in [Link::Offline, Link::Live] {
            crate::route::told(&mut f.root, &f::env(&f::limits()), Told::Link { link }, &mut out);
        }
        crate::route::ways_progress(&mut f.root, &f::env(&f::limits()), &mut out);
        assert!(reads(&out, 8).is_empty());
        assert_eq!(reads(&out, 6).len(), six);
    }
}
#[test]
fn a_set_sends_one_change_of_one_item_against_the_newest() {
    for asked in [Route::Up, Route::None] {
        let mut f = fixture();
        let mut out = set(&mut f.root, asked);
        let (_, change) = sent(&mut out);
        assert!(out.is_empty());
        assert_eq!(change.against, NEWEST);
        assert_eq!(change.running, c::Running::Stays);
        assert_eq!(change.items.len(), 1);
        let item = change.items.get(0).unwrap();
        assert_eq!(item.setting, c::Setting::Application { kind: 6, scope: f::PROJECT, number: 1 });
        let c::SettingEdit::Set(c::SettingSet { value: c::SettingValue::Application(bytes) }) = &item.edit else {
            panic!("set application")
        };
        let envelope = wire::decode_setting_answer(&value(asked), &w::CEILINGS).unwrap();
        assert_eq!(Some(bytes), envelope.value.as_ref());
    }
}
#[test]
fn a_second_set_of_a_control_sends_nothing_while_one_is_out() {
    for asked in [Route::Up, Route::None] {
        let mut f = fixture();
        set(&mut f.root, asked);
        assert!(set(&mut f.root, asked).is_empty());
        assert_eq!(f.root.forge().ways_asked(), Some(asked));
    }
}
#[test]
fn a_stale_refusal_is_sent_once_more_against_its_newest() {
    let asked = Route::Up;
    let mut f = fixture();
    let (key, _) = sent(&mut set(&mut f.root, asked));
    let mut child = Queue::uncapped();
    assert!(ways::told(
        &mut f.root.forge,
        skein_lib::Time::ZERO,
        &f.root.client,
        &Told::Answered { key, outcome: jig_client::Outcome::Answered(jig_client::Answered::Jig(stale())) },
        f::limits().forge,
        &mut child
    ));
    let (next, change) = sent(&mut child);
    assert_eq!(change.against, NEXT);
    assert_ne!(key, next);
    assert_eq!(f.root.forge().ways_refused(), None);
    assert_eq!(f.root.forge().ways_asked(), Some(asked));
}
#[test]
fn a_second_stale_is_said() {
    let asked = Route::Up;
    let mut f = fixture();
    let (key, _) = sent(&mut set(&mut f.root, asked));
    let mut child = Queue::uncapped();
    ways::told(
        &mut f.root.forge,
        skein_lib::Time::ZERO,
        &f.root.client,
        &Told::Answered { key, outcome: jig_client::Outcome::Answered(jig_client::Answered::Jig(stale())) },
        f::limits().forge,
        &mut child,
    );
    let (key, _) = sent(&mut child);
    assert!(answered(&mut f.root, key, stale()).is_empty());
    assert_eq!(f.root.forge().ways_asked(), None);
    assert_eq!(f.root.forge().ways_refused(), Some(&c::Refusal::Stale(c::RefusalStale { newest: NEXT })));
}
#[test]
fn a_refusal_is_kept_until_the_next_act() {
    let asked = Route::Up;
    let mut f = fixture();
    let read = initial_read(&mut f);
    let (key, _) = sent(&mut set(&mut f.root, asked));
    answered(
        &mut f.root,
        key,
        c::Answer::Refused { refusal: c::Refusal::Role { held: Some(c::HeldRole::Member) }, at: None },
    );
    let refusal = c::Refusal::Role { held: Some(c::HeldRole::Member) };
    assert_eq!(f.root.forge().ways_refused(), Some(&refusal));
    page(&mut f.root, read, Some(none()));
    assert_eq!(f.root.forge().ways_refused(), Some(&refusal));
    set(&mut f.root, asked);
    assert_eq!(f.root.forge().ways_refused(), None);
}
#[test]
fn an_answer_holds_the_value_asked() {
    let kind = 6;
    let asked = Route::Up;
    let stock = Route::None;
    let mut f = fixture();
    let read = initial_read(&mut f);
    page(&mut f.root, read, Some(none()));
    let (key, _) = sent(&mut set(&mut f.root, asked));
    let out = answered(
        &mut f.root,
        key,
        c::Answer::Done(c::Outcome::SettingsChanged(c::OutcomeSettingsChanged { revision: NEXT })),
    );
    assert_eq!(f.root.forge().questions(f::PROJECT), Some(asked));
    assert_eq!(f.root.forge().ways_asked(), None);
    let found = reads(&out, kind);
    assert_eq!(found.len(), 1);
    page(&mut f.root, found[0].0, Some(none()));
    assert_eq!(f.root.forge().questions(f::PROJECT), Some(stock));
}
#[test]
fn a_read_started_before_the_set_cannot_replace_its_answer() {
    let kind = 6;
    let asked = Route::Up;
    let mut f = fixture();
    let prior = initial_read(&mut f);
    let (key, _) = sent(&mut set(&mut f.root, asked));
    let out = answered(
        &mut f.root,
        key,
        c::Answer::Done(c::Outcome::SettingsChanged(c::OutcomeSettingsChanged { revision: NEXT })),
    );
    assert!(reads(&out, kind).is_empty(), "the prior read still owns the kind");
    let out = page(&mut f.root, prior, Some(none()));
    assert_eq!(f.root.forge().questions(f::PROJECT), Some(asked), "a prior read cannot undo the accepted setting");
    assert_eq!(reads(&out, kind).len(), 1, "the answer starts one fresh read");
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
    ways::told(&mut root.forge, skein_lib::Time::ZERO, &root.client, &told, f::limits().forge, &mut out);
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

#[test]
fn a_transient_settings_read_backs_off_and_recovers_without_a_revision_change() {
    use skein_lib::{Duration, Time};
    let kind = 6;
    for failure in [
        Readout::Limit,
        Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)),
        Readout::Jig(c::ReadResult::None(c::ReadNone::Unreachable)),
        Readout::Jig(c::ReadResult::None(c::ReadNone::SignedOut)),
    ] {
        let mut f = fixture();
        let mut read = initial_read(&mut f);
        let limits = f::limits();
        let mut env = f::env(&limits);
        for seconds in [1, 2, 4, 8, 16, 30, 30] {
            let mut out = Queue::uncapped();
            crate::step(
                &mut f.root,
                &env,
                Event::Client { event: jig_client::Event::Up { up: Up::ReadDone { read, result: failure.clone() } } },
                &mut out,
            );
            assert!(reads(&out, kind).is_empty(), "no immediate retry loop");
            let due = env.now.saturating_add(Duration::from_secs(seconds));
            assert_eq!(forge::next_deadline(f.root.forge()), Some(due), "retry must wake the shell");
            crate::fire(&mut f.root, &env, &mut out);
            assert!(reads(&out, kind).is_empty(), "wait until due");
            env.now = due;
            crate::fire(&mut f.root, &env, &mut out);
            let retry = reads(&out, kind);
            assert_eq!(retry.len(), 1, "one retry of the missing setting");
            read = retry[0].0;
        }
        let asked = Route::None;
        let mut out = Queue::uncapped();
        crate::step(
            &mut f.root,
            &env,
            Event::Client {
                event: jig_client::Event::Up {
                    up: Up::ReadDone { read, result: Readout::Family { family: wire::FORGE, record: Some(none()) } },
                },
            },
            &mut out,
        );
        assert_eq!(forge::next_deadline(f.root.forge()), None);
        assert!(reads(&out, kind).is_empty());
        assert_eq!(f.root.forge().questions(f::PROJECT), Some(asked));
        assert!(!set(&mut f.root, asked).is_empty(), "the recovered control can send its change");
        assert!(env.now > Time::ZERO);
    }
}
#[test]
fn leaving_the_settings_scope_cancels_its_read_retry() {
    let mut f = fixture();
    let read = initial_read(&mut f);
    up(&mut f.root, Up::ReadDone { read, result: Readout::Limit });
    assert!(forge::next_deadline(f.root.forge()).is_some());
    go(&mut f.root, Address::Home { project: f::PROJECT });
    assert_eq!(forge::next_deadline(f.root.forge()), None);
}
