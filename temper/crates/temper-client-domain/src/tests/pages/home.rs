//! Home's pure reading and owned watches (temper/docs/design/client/pages/README.md).
use super::welcome::{default_answer, deliver, event, press_default, ready_default_with_forges};
use crate::tests::fixtures as f;
use crate::{
    Action, Address, Domain, Event, Place, Request, forge,
    pages::{
        self, Act,
        home::{self, Facts, Repository, Skip},
        project_ways,
        welcome::First,
    },
};
use jig_client::{Down, Readout, Told, Up, Watchable, contract as c};
use skein_lib::{Duration, List, Queue, Time, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};

const OTHER_PROJECT: u32 = 91;
const FORGE: u16 = 3;
const OTHER_FORGE: u16 = 5;
const CHAT: u64 = 9;
const NAME_BYTES: u32 = 64;
const EMPTY: u32 = 0;
const ONE: u32 = 1;
// The chats' two handles and the project watch.
// The ordered repository fixture holds three adoptions on its lower forge.
const REPOSITORIES: u32 = 3;
// To begin has three independently completed steps (client/pages/home-to-begin.md, 1).
const TWO_STEPS: u8 = 2;
const ONE_STEP: u8 = 1;
const NO_STEPS: u8 = 0;

fn go(root: &mut Domain, project: u32) -> Queue<Request> {
    event(root, Event::Went { place: Place::Address(Address::Home { project }) })
}
fn up(root: &mut Domain, up: Up) -> Queue<Request> {
    event(root, Event::Client { event: jig_client::Event::Up { up } })
}
fn opened(out: &Queue<Request>, subject: &Watchable) -> Option<Token> {
    for request in out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject: found, .. } },
        } = request
            && found == subject
        {
            return Some(*watch);
        }
    }
    None
}
struct Fixture {
    root: Domain,
    settings: Token,
    ways: Token,
    live: Token,
    closed: Token,
    forges: Token,
    inbox: Token,
    rail: Option<Token>,
    dismissed: Token,
    status: Token,
    decided: Token,
    changes: Token,
    summary: Token,
}
fn open_home_watches(f: &mut Fixture) {
    for watch in [f.status, f.live, f.inbox, f.summary, f.ways] {
        up(&mut f.root, Up::Watched { watch, event: c::WatchEvent::Opened });
    }
}
fn fixture() -> Fixture {
    fixture_with_me(f::chats::me())
}
fn fixture_with_me(frame: c::Me) -> Fixture {
    fixture_with_limits(frame, &f::limits())
}
fn fixture_with_limits(frame: c::Me, limits: &crate::Limits) -> Fixture {
    opening_fixture(frame, limits).0
}
fn opening_fixture(frame: c::Me, limits: &crate::Limits) -> (Fixture, Queue<Request>) {
    let mut root = crate::unlinked(limits, f::SEED);
    let me = f::start(&mut root, List::with_capacity(EMPTY));
    let out = deliver(&mut root, me, c::Delivery::Me(Box::new(frame)));
    let dismissed = opened(&out, &forge::dismissed::watch(&f::limits().forge).unwrap()).unwrap();
    let forges = opened(&out, &forge::forges::watch(&f::limits().forge).unwrap()).unwrap();
    let settings = opened(&out, &Watchable::Jig(c::Subject::Settings)).unwrap();
    let standing = opened(
        &out,
        &Watchable::Jig(c::Subject::Inbox {
            window: f::limits().client.domain.rows,
            project: None,
            parts: List::with_capacity(0),
        }),
    );
    let mut out = Queue::uncapped();
    crate::step(
        &mut root,
        &f::env(limits),
        Event::Went { place: Place::Address(Address::Home { project: f::PROJECT }) },
        &mut out,
    );
    let status = opened(&out, &forge::status::watch(f::PROJECT, &f::limits().forge).unwrap()).unwrap();
    let decided = opened(&out, &forge::decided::watch(f::PROJECT, &limits.forge).unwrap()).unwrap();
    let changes = opened(&out, &forge::changes::watch(f::PROJECT, &limits.forge).unwrap()).unwrap();
    let inbox = opened(
        &out,
        &Watchable::Jig(c::Subject::Inbox {
            window: limits.client.domain.rows,
            project: Some(f::PROJECT),
            parts: List::from_boxed(Box::new([temper_client_domain_forge::parts::asks(wire::NEED_PART)])),
        }),
    )
    .expect("project inbox opened");
    let mut live = None;
    let mut closed = None;
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
            if let Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. } = down
                && query.requester.is_some()
                && query.phase.is_none()
            {
                live = Some(*watch);
            }
            if let Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, .. }) } = down
                && query.requester.is_some()
            {
                closed = Some(*read);
            }
        }
    }
    (
        Fixture {
            root,
            settings,
            ways: opened(&out, &project_ways::watch(f::PROJECT, &limits.forge).unwrap()).unwrap(),
            live: live.unwrap(),
            closed: closed.unwrap(),
            forges,
            inbox,
            rail: standing,
            dismissed,
            status,
            decided,
            changes,
            summary: opened(&out, &Watchable::Jig(c::Subject::Summary { project: f::PROJECT })).unwrap(),
        },
        out,
    )
}
fn settings(fixture: &mut Fixture, follows: c::SettingFollows) -> Queue<Request> {
    setting(fixture, c::Setting::Application { kind: 2, scope: f::PROJECT, number: 1 }, follows)
}
fn setting(fixture: &mut Fixture, setting: c::Setting, follows: c::SettingFollows) -> Queue<Request> {
    let mut lines = List::with_capacity(ONE);
    lines.push(c::SettingLine { name: None, setting, shown: None, follows, last: None, application: None }).unwrap();
    deliver(
        &mut fixture.root,
        fixture.settings,
        c::Delivery::Settings(Box::new(c::SettingsDocument {
            newest: 0,
            settings: lines,
            held: List::with_capacity(EMPTY),
            pending: List::with_capacity(EMPTY),
        })),
    )
}
fn row(number: u16) -> w::ForgeRow {
    w::ForgeRow {
        installation_revision: 0,
        catching_up: None,
        starts_with: w::StartsWith::Repository,
        host: b"git.example:3000".as_slice().into(),
        number,
        kind: w::Kind::Forgejo,
        mode: w::Mode::Owned,
        connection: w::Connection::Connected(w::Connected { id: 1, login: b"temper".as_slice().into() }),
        offer: w::Offer::Offered,
        first: None,
        installations: List::with_capacity(EMPTY),
        ended: None,
        app: None,
        web: None,
        repositories: List::with_capacity(EMPTY),
        owned: None,
        admin: false,
        read_only: false,
        ended_stop: None,
        makings: List::with_capacity(EMPTY),
    }
}
fn first() -> First {
    First {
        forge: FORGE,
        owner: b"work".as_slice().into(),
        name: b"hello".as_slice().into(),
        source: pages::welcome::FirstSource::Made,
    }
}
fn with_first(mut row: w::ForgeRow) -> w::ForgeRow {
    row.first = Some(w::FirstRepository {
        playground: false,
        sample: false,
        org: b"work".as_slice().into(),
        repository: b"hello".as_slice().into(),
        state: w::FirstState::Made(w::Made { id: 1 }),
        label: b"main".as_slice().into(),
    });
    row
}
fn adopted(mut row: w::ForgeRow, project: u32, name: &[u8]) -> w::ForgeRow {
    row.repositories = List::with_capacity(REPOSITORIES);
    row.repositories
        .push(w::Adoption {
            owner: b"work".as_slice().into(),
            name: name.into(),
            project,
            landing: Some(b"main".as_slice().into()),
        })
        .unwrap();
    row
}
pub(super) fn adopted_repository(root: &mut Domain, watch: Token, project: u32) {
    rows(root, watch, Box::new([adopted(row(FORGE), project, b"hello")]));
}
fn rows(root: &mut Domain, watch: Token, parts: Box<[w::ForgeRow]>) {
    let mut forges = List::with_capacity(wire::FORGES);
    for row in parts {
        forges.push(row).unwrap();
    }
    up(
        root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::forges(&w::Forges {
                    playground_revision: 0,
                    forges,
                    full: List::with_capacity(0),
                    linked: false,
                }),
            },
            digest: [0; 32],
        },
    );
}
fn adopting() -> (Domain, Token) {
    let (mut root, _, forges) = ready_default_with_forges();
    press_default(&mut root);
    default_answer(
        &mut root,
        jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
            c::DocumentOutcome::ProjectMade { project: f::PROJECT },
        )))),
    );
    go(&mut root, f::PROJECT);
    (root, forges)
}
fn adoption_answer(root: &mut Domain, outcome: jig_client::Outcome) {
    let key = root.pages().adopting(f::PROJECT).unwrap().out.unwrap();
    crate::route::told(root, &f::env(&f::limits()), Told::Answered { key, outcome }, &mut Queue::uncapped());
}
fn refusal() -> jig_client::Outcome {
    jig_client::Outcome::Answered(jig_client::Answered::Family(jig_client::Family {
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        bytes: wire::answer(&w::Answer {
            outcome: w::Outcome::ForgeRefused(w::ForgeRefused { reason: w::ForgeReason::HomeHeld }),
        }),
    }))
}
#[test]
fn the_two_steps_count_only_what_is_left() {
    let in_project = || Repository::In { owner: b"work".as_slice().into(), name: b"hello".as_slice().into() };
    for (chat, repository, left) in [
        (false, Repository::None, TWO_STEPS),
        (true, Repository::None, ONE_STEP),
        (false, in_project(), ONE_STEP),
        (true, in_project(), NO_STEPS),
        (true, Repository::Unknown, ONE_STEP),
        (true, Repository::Add { forge: FORGE }, ONE_STEP),
        (true, Repository::Adopting(first()), ONE_STEP),
        (true, Repository::Offer { first: first(), refused: None }, ONE_STEP),
        (true, Repository::GitHub { account: None }, ONE_STEP),
    ] {
        let facts = Facts {
            decided: None,
            chat: Some(chat),
            repository,
            mode: home::Mode::Brief,
            refreshing_from: None,
            delivered: true,
            skip: Skip::NotSkipped,
            skip_refused: false,
            status: home::Status::Unknown,
            landing_queue: Ok(None),
        };
        assert_eq!(facts.left(), left);
    }
}
fn shown_ways(project: u32, writing: Option<w::WaysWriting>, own_ways: bool) -> project_ways::State {
    project_ways::State::Shown(Box::new(w::WaysPanel {
        project,
        own: w::BranchPath {
            gathered: None,
            repository: None,
            branch: b"main".as_slice().into(),
            stops: List::with_capacity(EMPTY),
        },
        rules: w::PathRules { rows: List::with_capacity(EMPTY), note: Box::default() },
        may_change: false,
        files: List::with_capacity(EMPTY),
        offered: List::with_capacity(EMPTY),
        gallery: List::with_capacity(EMPTY),
        writing,
        own_ways,
        written_default: None,
        classes: None,
        stock: None,
    }))
}

#[test]
fn a_written_change_or_own_ways_counts_as_configured() {
    const WRITTEN_CHANGE: u64 = 10;
    for (writing, own_ways) in
        [(Some(w::WaysWriting { task: WRITTEN_CHANGE, title: b"Write ways".as_slice().into() }), false), (None, true)]
    {
        let state = shown_ways(f::PROJECT, writing, own_ways);
        assert_eq!(project_ways::configured_from(f::PROJECT, &state, Some(false)), Some(true), "own_ways={own_ways}");
    }
}

#[test]
fn kept_ways_count_as_configured_regardless_of_the_document() {
    for state in [
        project_ways::State::Loading,
        project_ways::State::Ended,
        shown_ways(f::PROJECT, None, false),
        shown_ways(OTHER_PROJECT, None, false),
    ] {
        assert_eq!(project_ways::configured_from(f::PROJECT, &state, Some(true)), Some(true));
    }
}

#[test]
fn a_document_without_own_ways_waits_for_dismissals_unless_writing() {
    let idle = shown_ways(f::PROJECT, None, false);
    assert_eq!(project_ways::configured_from(f::PROJECT, &idle, None), None);
    assert_eq!(project_ways::configured_from(f::PROJECT, &project_ways::State::Ended, None), None);
    let writing = w::WaysWriting { task: 10, title: b"Write ways".as_slice().into() };
    let active = shown_ways(f::PROJECT, Some(writing), false);
    assert_eq!(project_ways::configured_from(f::PROJECT, &active, None), Some(true));
}

#[test]
fn stock_ways_with_no_kept_choice_are_not_configured() {
    let state = shown_ways(f::PROJECT, None, false);
    assert_eq!(project_ways::configured_from(f::PROJECT, &state, Some(false)), Some(false));
}

#[test]
fn ways_configuration_waits_for_its_document() {
    assert_eq!(project_ways::configured_from(f::PROJECT, &project_ways::State::Loading, Some(false)), None);
}

#[test]
fn returning_from_a_full_piece_opens_home_after_its_watches_close() {
    let mut limits = f::limits();
    // Match the browser's watch cap; the piece spends its spare slots on findings.
    limits.client.domain.watches = 31;
    limits.client.domain.handles = 33;
    let (mut f, opening) = opening_fixture(asking_me(), &limits);
    admit_watches(&mut f, &opening);
    answer_project_members(&mut f.root, &opening);
    ready(&mut f);
    adopted_repository(&mut f.root, f.forges, f::PROJECT);
    live_chats(&mut f, chat_rows(), false);
    ways(&mut f, true);
    let status = crate::tests::fixtures::status::document(0, 0, None);
    status_document(&mut f, &status);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).mode, home::Mode::Dashboard);

    let piece = event(&mut f.root, Event::Went { place: Place::Address(Address::Work { task: CHAT }) });
    close_watches(&mut f.root, &piece);
    let document = opened(&piece, &Watchable::Jig(c::Subject::Task { task: CHAT })).unwrap();
    let mut task = f::chat::task();
    task.chip.task = CHAT;
    task.work = CHAT;
    let detail = deliver(&mut f.root, document, c::Delivery::Task(Box::new(task)));
    admit_watches(&mut f, &detail);
    let ways_subject = project_ways::watch(f::PROJECT, &limits.forge).unwrap();
    let piece_ways = opened(&detail, &ways_subject).expect("the piece opens its own ways watch");
    let project_ways::State::Shown(panel) = shown_ways(f::PROJECT, None, true) else { panic!("a ways panel") };
    ways_delivery(&mut f.root, piece_ways, &panel);

    fill_piece_watches(&mut f, &detail, limits.client.domain.rows);
    event_at(&mut f.root, minute(1), Event::Visibility { shown: false });
    event_at(&mut f.root, minute(5), Event::Visibility { shown: true });
    let back =
        event_at(&mut f.root, minute(5), Event::Went { place: Place::Address(Address::Home { project: f::PROJECT }) });
    let mut closed_ways = false;
    for request in &back {
        closed_ways |= down(request) == Some(&Down::Close { watch: piece_ways });
        if let Some(Down::Open { .. }) = down(request) {
            panic!("the closing piece watches still occupy the cap");
        }
    }
    assert!(closed_ways);
    for request in &back {
        if let Some(Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, .. }) }) = down(request)
            && query.requester == Some(c::Requester::Person(f::PARTY))
        {
            answer_chats(&mut f.root, *read, chat_rows(), false, None);
        }
    }
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).chat, Some(true));
    answer_project_members(&mut f.root, &back);
    assert_everyday_rail(&f.root);

    let reopened = close_watches(&mut f.root, &back);
    for subject in [
        forge::changes::watch(f::PROJECT, &limits.forge).unwrap(),
        Watchable::Jig(c::Subject::Summary { project: f::PROJECT }),
        Watchable::Jig(c::Subject::Inbox {
            window: limits.client.domain.rows,
            project: Some(f::PROJECT),
            parts: List::from_boxed(Box::new([crate::parts::asks(wire::NEED_PART)])),
        }),
    ] {
        assert!(opened(&reopened, &subject).is_some(), "Home reopens {subject:?}");
    }
    f.ways = opened(&reopened, &ways_subject).expect("Home opens ways when the piece's closes free room");
    f.status = opened(&reopened, &forge::status::watch(f::PROJECT, &limits.forge).unwrap())
        .expect("Home also opens status when there is room");
    status_document(&mut f, &status);
    assert_eq!(project_ways::configured(&f.root, f::PROJECT), None, "ways is still opening");
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).mode, home::Mode::Dashboard);
    assert_everyday_rail(&f.root);
    ways(&mut f, true);
    assert_everyday_rail(&f.root);
}

fn answer_project_members(root: &mut Domain, opening: &Queue<Request>) {
    for request in opening {
        if let Some(Down::Read { read, what: jig_client::Readable::Jig(c::Read::Project { project }) }) = down(request)
        {
            assert_eq!(*project, f::PROJECT);
            let mut document = super::team::project(
                Box::new([
                    super::team::member(f::PARTY, c::PartyKind::Person, b"Owner", c::HeldRole::Owner),
                    super::team::member(f::PARTY + 1, c::PartyKind::Person, b"Other", c::HeldRole::Member),
                ]),
                false,
            );
            document.number = *project;
            up(
                root,
                Up::ReadDone {
                    read: *read,
                    result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Project(Box::new(document)))),
                },
            );
        }
    }
}

fn assert_everyday_rail(root: &Domain) {
    use pages::rail;
    let rail = rail::parts(&rail::facts(root, f::PROJECT, Wall::EPOCH));
    assert!(rail.needs_you, "Needs you remains on the rail");
    assert!(rail.team, "Team remains on the rail");
    assert_eq!(rail.new, rail::New::Change);
}

fn fill_piece_watches(f: &mut Fixture, opening: &Queue<Request>, window: u32) {
    const FIRST: u64 = 100;
    const END: u64 = 132;
    let mut read = piece_delegates(opening, None);
    // Full cursor pages of parts make the piece use the watch cap before leaving.
    for first in (FIRST..END).step_by(usize::try_from(window).unwrap()) {
        let next = first.checked_add(u64::from(window)).unwrap();
        let mut parts = List::with_capacity(window);
        for number in first..next {
            let mut line = super::chats::chat_line();
            line.chip.task = number;
            line.requester = c::Requester::Task(CHAT);
            parts.push(line).unwrap();
        }
        let after =
            if next < END { Some(c::Cursor::new(first.to_be_bytes().into(), NAME_BYTES).unwrap()) } else { None };
        let more = answer_chats(&mut f.root, read, parts, false, after.clone());
        admit_watches(f, &more);
        if let Some(after) = after {
            read = piece_delegates(&more, Some(&after));
        }
    }
}

fn piece_delegates(out: &Queue<Request>, after: Option<&c::Cursor>) -> Token {
    for request in out {
        if let Some(Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, ended, .. }) }) =
            down(request)
            && query.parent == Some(CHAT)
            && query.phase == Some(c::PhaseClass::Ended)
            && ended.as_ref() == after
        {
            return *read;
        }
    }
    panic!("the piece reads its ended delegates");
}

fn down(request: &Request) -> Option<&Down> {
    if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
        Some(down)
    } else {
        None
    }
}

fn close_watches(root: &mut Domain, out: &Queue<Request>) -> Queue<Request> {
    let mut next = Queue::uncapped();
    for request in out {
        if let Some(Down::Close { watch }) = down(request) {
            let mut answered = up(root, Up::WatchEnded { watch: *watch, end: c::WatchEnd::Closed });
            while let Some(request) = answered.pop() {
                next.push(request);
            }
        }
    }
    next
}

#[test]
fn onboarding_ignores_loading_and_ended_ways_while_home_can_retry_the_read() {
    let limits = f::limits();
    let subject = project_ways::watch(f::PROJECT, &limits.forge).unwrap();
    for end in [c::WatchEnd::NotAllowed, c::WatchEnd::SubjectEnded, c::WatchEnd::NotServed, c::WatchEnd::Unknown] {
        let mut f = fixture_with_me(asking_me());
        ready(&mut f);
        adopted_repository(&mut f.root, f.forges, f::PROJECT);
        let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert!(facts.to_begin(), "the loading ways watch does not hide To begin");
        assert_eq!(facts.left(), ONE_STEP);
        let ended = up(&mut f.root, Up::WatchEnded { watch: f.ways, end });
        assert!(opened(&ended, &subject).is_none());
        let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert!(facts.to_begin(), "{end:?} does not hide To begin");
        assert_eq!(facts.left(), ONE_STEP);
        live_chats(&mut f, chat_rows(), false);
        status_document(&mut f, &crate::tests::fixtures::status::document(0, 0, None));
        let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert!(!facts.to_begin(), "the two steps are complete without a ways read");
        assert_eq!(facts.mode, home::Mode::Dashboard);
        let early = fire_at(&mut f.root, Time::ZERO);
        assert!(opened(&early, &subject).is_none());
        let retry = fire_at(&mut f.root, Time::ZERO.saturating_add(limits.client.domain.backoff.first));
        let next = opened(&retry, &subject).expect("still on Home with a fresh ways watch");
        assert_ne!(next, f.ways);
        assert_eq!(project_ways::configured(&f.root, f::PROJECT), None);
        f.ways = next;
        ways(&mut f, true);
        assert_eq!(project_ways::configured(&f.root, f::PROJECT), Some(true));
    }
}

#[test]
fn another_projects_document_does_not_configure_ways() {
    let state = shown_ways(OTHER_PROJECT, None, true);
    assert_eq!(project_ways::configured_from(f::PROJECT, &state, Some(false)), None);
}

#[test]
fn old_settings_revisions_do_not_complete_either_step() {
    let mut f = fixture();
    ready(&mut f);
    for follows in [c::SettingFollows::Default, c::SettingFollows::Change] {
        settings(&mut f, follows);
        let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert_eq!(facts.chat, Some(false));
        assert_eq!(facts.left(), TWO_STEPS);
    }
}

fn ways(f: &mut Fixture, own_ways: bool) -> Queue<Request> {
    let project_ways::State::Shown(panel) = shown_ways(f::PROJECT, None, own_ways) else { panic!("a ways panel") };
    ways_delivery(&mut f.root, f.ways, &panel)
}
fn ways_delivery(root: &mut Domain, watch: Token, panel: &w::WaysPanel) -> Queue<Request> {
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
    )
}
#[test]
fn home_shares_settings_and_releases_its_chat_reads() {
    let mut f = fixture();
    up(&mut f.root, Up::Watched { watch: f.settings, event: c::WatchEvent::Opened });
    let settings = f.root.pages().home().unwrap().settings;
    let chats = f.root.pages().chats().unwrap();
    assert_eq!(settings, f.root.forge().settings_handle());
    let handles = [chats.live, chats.closed];
    assert_eq!(chats.filter, crate::ChatsFilter::All);
    let repeat = go(&mut f.root, f::PROJECT);
    assert!(opened(&repeat, &Watchable::Jig(c::Subject::Settings)).is_none());
    let out = event(&mut f.root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    for handle in handles {
        assert!(f.root.client().document(handle).is_none(), "released {handle:?}");
    }
    assert!(f.root.pages().home().is_none());
    let chats = f.root.pages().chats().expect("Settings holds its own chats");
    assert_ne!(chats.live, handles[0]);
    assert!(f.root.client().document(chats.live).is_some());
    let mut closed = false;
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
            request
        {
            closed |= *watch == f.settings;
        }
    }
    assert!(!closed, "the session keeps its settings watch");
    assert!(f.root.client().document(settings).is_some());
}
#[test]
fn unknown_and_ended_forges_never_invent_a_repository() {
    let mut f = fixture();
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository, Repository::Unknown);
    up(&mut f.root, Up::WatchEnded { watch: f.forges, end: c::WatchEnd::NotAllowed });
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository, Repository::None);
}
#[test]
fn the_first_project_repository_uses_forge_then_repository_order() {
    let mut f = fixture();
    let mut lower = adopted(row(FORGE), OTHER_PROJECT, b"another-project");
    lower
        .repositories
        .push(w::Adoption {
            owner: b"work".as_slice().into(),
            name: b"first".as_slice().into(),
            project: f::PROJECT,
            landing: Some(b"main".as_slice().into()),
        })
        .unwrap();
    // Two repositories on the lower forge precede the higher forge's row.
    lower
        .repositories
        .push(w::Adoption {
            owner: b"work".as_slice().into(),
            name: b"second".as_slice().into(),
            project: f::PROJECT,
            landing: Some(b"main".as_slice().into()),
        })
        .unwrap();
    rows(&mut f.root, f.forges, Box::new([lower, adopted(row(OTHER_FORGE), f::PROJECT, b"higher")]));
    assert_eq!(
        home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository,
        Repository::In { owner: b"work".as_slice().into(), name: b"first".as_slice().into() }
    );
    assert_eq!(
        forge::listed::held(f.root.forges(), None, f::PROJECT),
        forge::listed::Held::Several {
            forge: match f.root.forges() {
                forge::forges::State::Rows(rows) => rows.first(),
                forge::forges::State::Unknown | forge::forges::State::Ended => None,
            },
            owner: b"work",
            name: b"first",
            more: 2
        }
    );
}
#[test]
fn a_first_repository_is_offered_until_it_is_adopted_anywhere() {
    let mut f = fixture();
    rows(&mut f.root, f.forges, Box::new([with_first(row(FORGE))]));
    assert_eq!(
        home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository,
        Repository::Offer { first: first(), refused: None }
    );
    rows(&mut f.root, f.forges, Box::new([adopted(with_first(row(FORGE)), OTHER_PROJECT, b"hello")]));
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository, Repository::Add { forge: FORGE });
}
#[test]
fn adoption_out_precedes_an_offer_and_refusal_is_kept() {
    let (mut root, forges) = adopting();
    assert_eq!(home::facts(&root, f::PROJECT, Wall::EPOCH).repository, Repository::Adopting(first()));
    adoption_answer(&mut root, refusal());
    assert_eq!(
        home::facts(&root, f::PROJECT, Wall::EPOCH).repository,
        Repository::Offer { first: first(), refused: Some(forge::Answer::ForgeRefused(forge::Reason::HomeHeld)) }
    );
    assert_eq!(
        home::facts(&root, OTHER_PROJECT, Wall::EPOCH).repository,
        Repository::Offer { first: first(), refused: None }
    );
    rows(&mut root, forges, Box::new([adopted(with_first(row(FORGE)), OTHER_PROJECT, b"hello")]));
    assert_eq!(
        home::facts(&root, f::PROJECT, Wall::EPOCH).repository,
        Repository::FirstEnded {
            first: first(),
            refused: Some(forge::Answer::ForgeRefused(forge::Reason::HomeHeld)),
            recovery: home::Recovery::Form,
        },
        "the refusal remains, but the stale offer opens the ordinary form"
    );
}
#[test]
fn adopted_rows_win_in_either_order_of_rows_and_answers() {
    for (answer_first, answer) in [
        (false, refusal()),
        (true, refusal()),
        (false, jig_client::Outcome::Answered(jig_client::Answered::Family(f::adopted_bytes()))),
        (true, jig_client::Outcome::Answered(jig_client::Answered::Family(f::adopted_bytes()))),
    ] {
        let (mut root, forges) = adopting();
        if answer_first {
            adoption_answer(&mut root, answer.clone());
        }
        rows(&mut root, forges, Box::new([adopted(with_first(row(FORGE)), f::PROJECT, b"hello")]));
        if !answer_first {
            assert_eq!(
                home::facts(&root, f::PROJECT, Wall::EPOCH).repository,
                Repository::In { owner: b"work".as_slice().into(), name: b"hello".as_slice().into() },
                "rows override an outstanding adoption"
            );
            adoption_answer(&mut root, answer);
        }
        assert_eq!(
            home::facts(&root, f::PROJECT, Wall::EPOCH).repository,
            Repository::In { owner: b"work".as_slice().into(), name: b"hello".as_slice().into() },
            "answer_first={answer_first}"
        );
    }
}
#[test]
fn github_uses_the_first_accepted_usable_installations_account() {
    const INSTALLATIONS: u32 = 4;
    for with_account in [false, true] {
        let mut f = fixture();
        let mut github = row(FORGE);
        github.kind = w::Kind::Github;
        github.installations = List::with_capacity(INSTALLATIONS);
        for (id, stray, suspended, login) in [
            (1, true, false, Some(b"stray".as_slice())),
            (2, false, true, Some(b"suspended".as_slice())),
            (3, false, false, if with_account { Some(b"accepted".as_slice()) } else { None }),
            (4, false, false, Some(b"later".as_slice())),
        ] {
            let mut account = None;
            if let Some(login) = login {
                account = Some(w::Account { id, login: login.into() });
            }
            github.installations.push(w::Installation { id, suspended, stray, account }).unwrap();
        }
        rows(&mut f.root, f.forges, Box::new([github]));
        assert_eq!(
            home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository,
            Repository::GitHub { account: if with_account { Some(b"accepted".as_slice().into()) } else { None } }
        );
    }
}
fn chat_rows() -> List<c::TaskLine> {
    let mut rows = List::with_capacity(ONE);
    rows.push(super::chats::chat_line()).unwrap();
    rows
}
#[test]
fn another_persons_project_cannot_start_an_asking_chat() {
    let mut f = fixture();
    event(&mut f.root, Event::Went { place: Place::Address(Address::Ask { project: OTHER_PROJECT }) });
    event(&mut f.root, Event::Act { action: Action::Pages(Act::ChatWords { words: b"My change".as_slice().into() }) });
    let out = event(&mut f.root, Event::Act { action: Action::Pages(Act::StartChat) });
    assert!(f.root.pages().chats().unwrap().start.is_none());
    let mut sent = false;
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Send { .. } } } = request {
            sent = true;
        }
    }
    assert!(!sent, "Ask temper's address never falls back to another project");
}

#[test]
fn playground_repository_comes_from_its_own_read() {
    let playground = forge::Playground {
        tours: Box::new([]),
        state: forge::PlaygroundState::Running,
        forge: FORGE,
        project: Some(f::PROJECT),
        provider: 1,
        owner: b"playground".as_slice().into(),
        name: b"widget".as_slice().into(),
        cues: Box::default(),
    };
    for state in [forge::forges::State::Unknown, forge::forges::State::Ended] {
        assert_eq!(
            forge::listed::held(&state, Some(&playground), f::PROJECT),
            forge::listed::Held::One { forge: None, owner: b"playground", name: b"widget" }
        );
    }
}

fn inbox_reads(out: &Queue<Request>) -> Box<[(Token, c::Read)]> {
    let mut reads = List::with_capacity(out.len());
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down { down: Down::Read { read, what: jig_client::Readable::Jig(what) } },
        } = request
        {
            reads.push((*read, what.clone())).unwrap();
        }
    }
    reads.into_boxed()
}
fn deliver_needs(f: &mut Fixture, rows: List<c::InboxEntry>, total: u32) -> Queue<Request> {
    let more = total > rows.len();
    deliver(
        &mut f.root,
        f.inbox,
        c::Delivery::Inbox(Box::new(temper_fixtures::client_documents::inbox(
            rows,
            total,
            c::Count { value: 0, limited: false },
            0,
            more,
        ))),
    )
}

fn question_row() -> c::InboxEntry {
    let c::ReadValue::Question(question) = f::acts::question() else { panic!("question fixture") };
    let mut row = f::inbox_entry(f::acts::QUESTION, c::InboxGroup::Questions, f::PROJECT, 0);
    row.card = Some(c::Card::Question(question));
    row
}

#[test]
fn home_releases_its_project_needs_without_closing_the_rail() {
    for place in [Place::Address(Address::Settings { project: f::PROJECT }), Place::Missing] {
        let mut f = fixture();
        assert!(f.root.pages().inbox().is_none());
        let settings = f.root.pages().home().unwrap().settings;
        let chats = f.root.pages().chats().unwrap();
        assert_eq!(chats.live.asker, crate::owner::Owner::Pages.asker());
        assert_eq!(chats.closed.number, chats.live.number + 1);
        let rail = f.rail.expect("party-wide watch");
        up(&mut f.root, Up::Watched { watch: rail, event: c::WatchEvent::Opened });
        let mut left_off = question_row();
        left_off.card = Some(c::Card::LeftOff);
        let out = deliver_needs(&mut f, List::from_boxed(Box::new([left_off])), ONE);
        assert!(inbox_reads(&out).is_empty(), "the rail does not fetch left-off Home cards");
        let chats = f.root.pages().chats().unwrap();
        let handles = [chats.live, chats.closed];
        let last = chats.closed.number;
        let keeps_chats = place == Place::Address(Address::Settings { project: f::PROJECT });
        let missing = place == Place::Missing;
        let out = event(&mut f.root, Event::Went { place });
        if missing {
            assert_eq!(f.root.pages().address(), &Address::AllHome);
            assert_eq!(f.root.pages().inbox().unwrap().filter, crate::address::Filter::ALL);
            let mut replaced = false;
            for request in &out {
                replaced |= *request == Request::Show { address: Address::Home { project: f::PROJECT }, replace: true };
            }
            assert!(replaced);
        } else {
            assert!(f.root.pages().inbox().is_none());
        }
        assert_eq!(f.root.pages().chats().is_some(), keeps_chats);
        for handle in &handles {
            assert!(f.root.client().document(*handle).is_none(), "released {handle:?}");
        }
        let mut project_closed = false;
        for request in &out {
            if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
                request
            {
                project_closed |= *watch == f.inbox;
                assert_ne!(*watch, rail, "rail stays open");
            }
        }
        assert!(project_closed, "leaving Home closes its project watch");
        assert!(f.root.client().document(pages::needs::handle()).is_some());
        go(&mut f.root, f::PROJECT);
        assert_eq!(f.root.pages().home().unwrap().settings, settings, "settings is the session handle");
        assert!(f.root.pages().chats().unwrap().live.number > last, "no page handle is reused");
    }
}
const ASKING: u32 = 5;
const TWO_TEMPLATES: u32 = 2;
const FACTS: u32 = 4;
const DISMISSALS: u32 = 3;
// Live watch, read page's live rows, read page's ended rows.
const CHAT_SOURCES: u32 = 3;

fn asking_me() -> c::Me {
    let mut me = f::chats::me();
    let project = me.projects.get_mut(0).unwrap();
    let stock = project.templates.get(0).unwrap().clone();
    let mut asking = stock.clone();
    asking.number = ASKING;
    asking.executor = c::TemplateExecutor::Charter(ASKING);
    project.templates = List::with_capacity(TWO_TEMPLATES);
    project.templates.push(stock).unwrap();
    project.templates.push(asking).unwrap();
    me
}
fn chat_page(f: &mut Fixture, rows: List<c::TaskLine>, live: bool, after: Option<c::Cursor>) -> Queue<Request> {
    answer_chats(&mut f.root, f.closed, rows, live, after)
}
fn answer_chats(
    root: &mut Domain,
    read: Token,
    rows: List<c::TaskLine>,
    live: bool,
    after: Option<c::Cursor>,
) -> Queue<Request> {
    let (live, ended) = if live {
        (rows, c::EndedGroup::None)
    } else {
        (List::with_capacity(EMPTY), c::EndedGroup::Rows { rows, after: after.clone(), cut: false })
    };
    up(
        root,
        Up::ReadDone {
            read,
            result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(c::TaskPage {
                ended_mark: 0,
                live,
                live_after: after,
                ended,
            })))),
        },
    )
}
fn dismissal_rows(f: &mut Fixture, projects: &[u32]) {
    let mut dismissed = List::with_capacity(wire::DISMISSED);
    for project in projects {
        dismissed.push(w::PersonFact::ToBegin(w::ToBegin { project: *project })).unwrap();
    }
    up(
        &mut f.root,
        Up::FamilyDelivered {
            watch: f.dismissed,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::dismissals(&w::Dismissals { dismissed }),
            },
            digest: [0; 32],
        },
    );
}
fn ready(f: &mut Fixture) {
    rows(&mut f.root, f.forges, Box::default());
    chat_page(f, List::with_capacity(EMPTY), false, None);
    deliver(
        &mut f.root,
        f.live,
        c::Delivery::Tasks(Box::new(c::Tasks {
            live_tail: None,
            ended_mark: 0,
            rows: List::with_capacity(EMPTY),
            more: false,
        })),
    );
    dismissal_rows(f, &[]);
    assert!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).to_begin());
}
fn skip(f: &mut Fixture) -> (jig_client::Key, Queue<Request>) {
    let serial = f.root.pages().serial;
    let out = event(&mut f.root, Event::Act { action: Action::Pages(Act::SkipToBegin) });
    let key = jig_client::Key { asker: crate::owner::Owner::Pages.asker(), number: serial.checked_add(1).unwrap() };
    (key, out)
}
fn skip_answer(f: &mut Fixture, key: jig_client::Key, outcome: jig_client::Outcome) {
    crate::route::told(&mut f.root, &f::env(&f::limits()), Told::Answered { key, outcome }, &mut Queue::uncapped());
}
fn family_answer(outcome: w::Outcome) -> jig_client::Outcome {
    jig_client::Outcome::Answered(jig_client::Answered::Family(jig_client::Family {
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        bytes: wire::answer(&w::Answer { outcome }),
    }))
}
fn asking_row() -> c::TaskLine {
    let mut row = super::chats::chat_line();
    row.chip.executor = c::ChipExecutor::Agent { charter: ASKING, scope: None, kind: None };
    row
}

fn live_chats(f: &mut Fixture, rows: List<c::TaskLine>, more: bool) -> Queue<Request> {
    deliver(&mut f.root, f.live, c::Delivery::Tasks(Box::new(c::Tasks { live_tail: None, ended_mark: 0, rows, more })))
}

#[test]
fn only_an_ordinary_chat_for_this_person_and_project_counts() {
    let mut stranger = super::chats::chat_line();
    stranger.requester = c::Requester::Person(f::PARTY + 1);
    let mut elsewhere = super::chats::chat_line();
    elsewhere.project = OTHER_PROJECT;
    for (row, done) in [(asking_row(), false), (stranger, false), (elsewhere, false), (super::chats::chat_line(), true)]
    {
        for source in 0..CHAT_SOURCES {
            let mut f = fixture_with_me(asking_me());
            ready_facts_except_chats(&mut f);
            let rows = List::from_boxed(Box::new([row.clone()]));
            if source == 0 {
                chat_page(&mut f, List::with_capacity(EMPTY), false, None);
                live_chats(&mut f, rows, false);
            } else {
                live_chats(&mut f, List::with_capacity(EMPTY), false);
                chat_page(&mut f, rows, source == 1, None);
            }
            assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).chat, Some(done), "source={source}, row={row:?}");
        }
    }
}

fn ready_facts_except_chats(f: &mut Fixture) {
    rows(&mut f.root, f.forges, Box::default());
    ways(f, false);
    dismissal_rows(f, &[]);
}

fn continuation(out: &Queue<Request>, after: &c::Cursor) -> Option<Token> {
    for request in out {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        Down::Read {
                            read,
                            what: jig_client::Readable::Jig(c::Read::Tasks { query, ended: Some(asked), live: None }),
                        },
                },
        } = request
            && asked == after
            && query.project == Some(f::PROJECT)
            && query.requester == Some(c::Requester::Person(f::PARTY))
            && query.phase == Some(c::PhaseClass::Ended)
        {
            return Some(*read);
        }
    }
    None
}

#[test]
fn chat_search_crosses_closed_pages_without_moving_the_list() {
    for found in [true, false] {
        let mut f = fixture_with_me(asking_me());
        ready_facts_except_chats(&mut f);
        live_chats(&mut f, List::from_boxed(Box::new([asking_row()])), false);
        let first = c::Cursor::new(b"first".as_slice().into(), NAME_BYTES).unwrap();
        let second = c::Cursor::new(b"second".as_slice().into(), NAME_BYTES).unwrap();
        let out = chat_page(&mut f, List::from_boxed(Box::new([asking_row()])), false, Some(first.clone()));
        let read = continuation(&out, &first).expect("first closed continuation");
        let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert_eq!(facts.chat, None);
        assert!(!facts.to_begin());
        let status = crate::tests::fixtures::status::document(3, 1, None);
        status_document(&mut f, &status);
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, home::Status::Shown(Box::new(status)));
        let out = answer_chats(&mut f.root, read, List::with_capacity(EMPTY), false, Some(second.clone()));
        let read = continuation(&out, &second).expect("second closed continuation");
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).chat, None);
        let displayed = f.root.pages().chats().unwrap().page.clone();
        if found {
            let out = answer_chats(&mut f.root, read, chat_rows(), false, Some(first.clone()));
            assert!(continuation(&out, &first).is_none(), "a match ends the walk");
        } else {
            up(&mut f.root, Up::ReadDone { read, result: Readout::Limit });
        }
        assert_eq!(f.root.pages().chats().unwrap().page, displayed);
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).chat, Some(found));
        live_chats(&mut f, chat_rows(), false);
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).chat, Some(true), "a later live chat counts");
    }
}

#[test]
fn a_refused_live_continuation_does_not_leave_the_chat_step_unknown() {
    let mut f = fixture();
    ready_facts_except_chats(&mut f);
    chat_page(&mut f, List::with_capacity(EMPTY), false, None);
    let mut out = live_chats(&mut f, List::with_capacity(EMPTY), true);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).chat, None);
    let read = loop {
        let request = out.pop().expect("cut watch requests its working rows");
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, .. }) },
                },
        } = request
            && query.phase == Some(c::PhaseClass::Working)
            && query.requester == Some(c::Requester::Person(f::PARTY))
        {
            break read;
        }
    };
    up(&mut f.root, Up::ReadDone { read, result: Readout::Limit });
    let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
    assert_eq!(facts.chat, Some(false));
    assert!(facts.to_begin());
}

#[test]
fn leaving_home_releases_the_independent_chat_search() {
    for address in [Address::Changes { project: f::PROJECT }, Address::Home { project: OTHER_PROJECT }] {
        let mut me = asking_me();
        me.projects =
            List::from_boxed(Box::new([me.projects.get(0).unwrap().clone(), f::project(OTHER_PROJECT, b"other")]));
        let mut f = fixture_with_me(me);
        let cursor = c::Cursor::new(b"next".as_slice().into(), NAME_BYTES).unwrap();
        let out = chat_page(&mut f, List::with_capacity(EMPTY), false, Some(cursor.clone()));
        let read = continuation(&out, &cursor).expect("scoped continuation");
        event(&mut f.root, Event::Went { place: Place::Address(address.clone()) });
        let out = answer_chats(&mut f.root, read, chat_rows(), false, Some(cursor.clone()));
        assert!(continuation(&out, &cursor).is_none(), "the prior page cannot continue the search");
        go(&mut f.root, f::PROJECT);
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).chat, None, "after {address:?}");
    }
}

#[test]
fn to_begin_waits_for_every_fact() {
    for withheld in 0..FACTS {
        let mut f = fixture();
        for fact in 0..FACTS {
            if fact != withheld {
                deliver_fact(&mut f, fact);
            }
        }
        let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert!(!facts.to_begin(), "withheld={withheld}");
        assert_eq!(facts.delivered, withheld == DISMISSALS, "withheld={withheld}");
        deliver_fact(&mut f, withheld);
        assert!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).to_begin());
    }
    for ended in [c::WatchEnd::NotAllowed, c::WatchEnd::SubjectEnded] {
        let mut f = fixture();
        for watch in [f.live, f.forges] {
            up(&mut f.root, Up::WatchEnded { watch, end: ended });
        }
        up(&mut f.root, Up::ReadDone { read: f.closed, result: Readout::Limit });
        dismissal_rows(&mut f, &[]);
        let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert!(facts.delivered);
        assert_eq!(facts.left(), TWO_STEPS);
        assert!(facts.to_begin());
        up(&mut f.root, Up::WatchEnded { watch: f.dismissed, end: ended });
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).skip, Skip::Unknown);
        assert!(!home::facts(&f.root, f::PROJECT, Wall::EPOCH).to_begin());
    }
    let mut f = fixture_with_me(asking_me());
    ready(&mut f);
    live_chats(&mut f, chat_rows(), false);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).chat, Some(true));
    up(&mut f.root, Up::WatchEnded { watch: f.live, end: c::WatchEnd::SubjectEnded });
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).chat, Some(false), "ended live read leaves its step");
    let mut facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
    facts.chat = Some(true);
    facts.repository = Repository::In { owner: b"work".as_slice().into(), name: b"hello".as_slice().into() };
    assert!(!facts.to_begin(), "nothing left");
    for (address, skipped, started, repository_in, beginning) in [
        (Address::Home { project: f::PROJECT }, false, false, false, true),
        (Address::Ask { project: f::PROJECT }, false, false, true, true),
        (Address::Ask { project: f::PROJECT }, true, false, true, false),
        (Address::Chats { filter: crate::ChatsFilter::All }, false, false, false, false),
        (Address::Ask { project: f::PROJECT }, false, true, false, true),
        (Address::Ask { project: f::PROJECT }, false, true, true, false),
    ] {
        let mut f = fixture();
        ready(&mut f);
        let mut out = event(&mut f.root, Event::Went { place: Place::Address(address.clone()) });
        while let Some(request) = out.pop() {
            if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
                match down {
                    Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. }
                        if query.phase.is_none() =>
                    {
                        f.live = watch;
                    }
                    Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { .. }) } => f.closed = read,
                    Down::Close { watch } => {
                        let mut closed = up(&mut f.root, Up::WatchEnded { watch, end: c::WatchEnd::Closed });
                        while let Some(next) = closed.pop() {
                            out.push(next);
                        }
                    }
                    Down::Save { .. }
                    | Down::Erase { .. }
                    | Down::Send { .. }
                    | Down::Open { .. }
                    | Down::Continue { .. }
                    | Down::Read { .. } => {}
                }
            }
        }
        if let Address::Ask { .. } = address {
            ready(&mut f);
        }
        if skipped {
            dismissal_rows(&mut f, &[f::PROJECT]);
        }
        if repository_in {
            adopted_repository(&mut f.root, f.forges, f::PROJECT);
        }
        if started {
            live_chats(&mut f, chat_rows(), false);
        }
        assert_eq!(
            home::beginning(&f.root, f::PROJECT, Wall::EPOCH),
            beginning,
            "{address:?}, skipped={skipped}, started={started}"
        );
    }
}
fn deliver_fact(f: &mut Fixture, fact: u32) {
    match fact {
        0 => rows(&mut f.root, f.forges, Box::default()),
        1 => {
            let out = deliver(
                &mut f.root,
                f.live,
                c::Delivery::Tasks(Box::new(c::Tasks {
                    live_tail: None,
                    ended_mark: 0,
                    rows: List::with_capacity(EMPTY),
                    more: false,
                })),
            );
            for request in &out {
                if let Request::Unlinked {
                    request: jig_client::UnlinkedRequest::Down { down: Down::Read { read, .. } },
                } = request
                {
                    f.closed = *read;
                }
            }
        }
        2 => {
            chat_page(f, List::with_capacity(EMPTY), false, None);
        }
        DISMISSALS => dismissal_rows(f, &[]),
        _ => panic!("four facts"),
    }
}
#[test]
fn a_skipped_project_hides_to_begin_and_a_refused_skip_brings_it_back() {
    let refusals = [
        refusal(),
        family_answer(w::Outcome::CoreRefused(w::CoreRefused { refusal: Box::default() })),
        family_answer(w::Outcome::Removed),
        jig_client::Outcome::Answered(jig_client::Answered::Family(jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: Box::default(),
        })),
        jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
            refusal: c::Refusal::NotOffered,
            at: None,
        })),
        jig_client::Outcome::Limit,
        jig_client::Outcome::Lost,
        jig_client::Outcome::NotKept,
        jig_client::Outcome::Unconfirmed,
        jig_client::Outcome::Held,
        jig_client::Outcome::Unsent,
        jig_client::Outcome::Full { held: ONE, room_at: Wall::EPOCH },
    ];
    for outcome in refusals {
        let mut f = fixture();
        ready(&mut f);
        let (key, out) = skip(&mut f);
        let mut sends = 0_u32;
        for request in &out {
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: Down::Send { request, .. } },
            } = request
            {
                if *request == forge::status::ask(f::PROJECT, &f::limits().forge).unwrap() {
                    continue;
                }
                assert_eq!(
                    *request,
                    forge::dismissed::ask(
                        forge::dismissed::PersonFact::ToBegin { project: f::PROJECT },
                        &f::limits().forge
                    )
                    .unwrap()
                );
                sends += 1;
            }
        }
        assert_eq!(sends, 1);
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).skip, Skip::Skipped);
        assert!(event(&mut f.root, Event::Act { action: Action::Pages(Act::SkipToBegin) }).is_empty());
        assert_eq!(f.root.pages().serial, key.number + 1, "one skip and one look key");
        skip_answer(&mut f, jig_client::Key { number: key.number + 2, ..key }, outcome.clone());
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).skip, Skip::Skipped, "only our answer");
        skip_answer(&mut f, key, outcome);
        let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert!(facts.skip_refused);
        assert_eq!(facts.skip, Skip::NotSkipped);
        assert!(facts.to_begin());
        let (next, _) = skip(&mut f);
        assert_ne!(next, key);
        assert!(!home::facts(&f.root, f::PROJECT, Wall::EPOCH).skip_refused);
        dismissal_rows(&mut f, &[f::PROJECT]);
        skip_answer(&mut f, next, jig_client::Outcome::Unknown);
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).skip, Skip::Skipped, "subject answers unknown");
    }
}
#[test]
fn a_skip_answered_before_its_row_arrives_stays_hidden() {
    let mut f = fixture();
    ready(&mut f);
    let (key, _) = skip(&mut f);
    let before = pages::shown(f.root.pages());
    skip_answer(&mut f, key, family_answer(w::Outcome::Dismissed));
    assert!(pages::shown(f.root.pages()) > before);
    dismissal_rows(&mut f, &[]);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).skip, Skip::Skipped);
    assert!(!home::facts(&f.root, f::PROJECT, Wall::EPOCH).to_begin());
    event(&mut f.root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    assert!(event(&mut f.root, Event::Act { action: Action::Pages(Act::SkipToBegin) }).is_empty());
    go(&mut f.root, f::PROJECT);
    assert_eq!(
        home::facts(&f.root, f::PROJECT, Wall::EPOCH).skip,
        Skip::NotSkipped,
        "acknowledgement lasts until leaving Home"
    );
    for outcome in [jig_client::Outcome::Unknown, family_answer(w::Outcome::Unknown)] {
        let mut f = fixture();
        ready(&mut f);
        let (key, _) = skip(&mut f);
        skip_answer(&mut f, key, outcome);
        let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert_eq!(facts.skip, Skip::NotSkipped, "unknown follows the subject");
        assert!(!facts.skip_refused);
        let (next, _) = skip(&mut f);
        skip_answer(&mut f, next, jig_client::Outcome::Unknown);
        assert_ne!(key, next, "unknown ends the request");
    }
}
#[test]
fn another_projects_dismissal_leaves_to_begin() {
    let mut f = fixture();
    ready(&mut f);
    dismissal_rows(&mut f, &[OTHER_PROJECT]);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).skip, Skip::NotSkipped);
    assert!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).to_begin());
    dismissal_rows(&mut f, &[f::PROJECT]);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).skip, Skip::Skipped);
    assert!(!home::facts(&f.root, f::PROJECT, Wall::EPOCH).to_begin());
}

#[test]
fn skip_respects_its_page_and_request_bounds() {
    let mut f = fixture();
    ready(&mut f);
    let serial = f.root.pages().serial;
    let mut limits = f::limits();
    limits.forge.field_bytes = u32::MAX;
    assert!(
        forge::dismissed::ask(forge::dismissed::PersonFact::ToBegin { project: f::PROJECT }, &limits.forge).is_none()
    );
    let mut out = Queue::uncapped();
    pages::step(
        &mut f.root.pages,
        &f::env(&limits),
        &f.root.client,
        pages::Event::Act { act: Act::SkipToBegin },
        &mut out,
    );
    assert!(out.is_empty());
    assert_eq!(f.root.pages().serial, serial);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).skip, Skip::NotSkipped);
    pages::step(
        &mut f.root.pages,
        &f::env(&f::limits()),
        &f.root.client,
        pages::Event::Act { act: Act::SkipToBegin },
        &mut out,
    );
    let key = jig_client::Key { asker: crate::owner::Owner::Pages.asker(), number: serial + 1 };
    assert_eq!(
        out.pop(),
        Some(pages::Request::Client(jig_client::Event::Send {
            key,
            name: None,
            request: forge::dismissed::ask(
                forge::dismissed::PersonFact::ToBegin { project: f::PROJECT },
                &f::limits().forge
            )
            .unwrap(),
        }))
    );
    assert!(out.is_empty());
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).skip, Skip::Skipped);
    for address in [Address::Settings { project: f::PROJECT }, Address::Chats { filter: crate::ChatsFilter::All }] {
        event(&mut f.root, Event::Went { place: Place::Address(address) });
        let serial = f.root.pages().serial;
        assert!(event(&mut f.root, Event::Act { action: Action::Pages(Act::SkipToBegin) }).is_empty());
        assert_eq!(f.root.pages().serial, serial);
    }
}

fn status_document(f: &mut Fixture, document: &w::ProjectStatus) -> Queue<Request> {
    up(
        &mut f.root,
        Up::FamilyDelivered {
            watch: f.status,
            record: crate::tests::fixtures::status::record(document),
            digest: [0; 32],
        },
    )
}
fn look_requests(out: &Queue<Request>) -> (u32, Option<(Token, [u8; 16])>) {
    let expected = forge::status::ask(f::PROJECT, &f::limits().forge).unwrap();
    let mut sends = 0_u32;
    let mut first = None;
    for request in out {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Send { attempt, key, request, .. } },
        } = request
            && *request == expected
        {
            sends = sends.checked_add(1).unwrap();
            first.get_or_insert((*attempt, *key));
        }
    }
    (sends, first)
}
fn look_sends(out: &Queue<Request>) -> u32 {
    look_requests(out).0
}
fn look_key(f: &Fixture) -> jig_client::Key {
    jig_client::Key { asker: crate::owner::Owner::Pages.asker(), number: f.root.pages().serial }
}
fn looked(f: &mut Fixture, key: jig_client::Key, outcome: jig_client::Outcome) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::route::told(&mut f.root, &f::env(&f::limits()), Told::Answered { key, outcome }, &mut out);
    out
}
fn enter_skipped() -> Fixture {
    enter_skipped_with_look().0
}
fn enter_skipped_with_look() -> (Fixture, Queue<Request>) {
    let mut f = fixture();
    let out = settle_skipped(&mut f);
    (f, out)
}
fn settle_skipped(f: &mut Fixture) -> Queue<Request> {
    dismissal_rows(f, &[f::PROJECT]);
    rows(&mut f.root, f.forges, Box::default());
    chat_page(f, List::with_capacity(EMPTY), false, None);
    deliver(
        &mut f.root,
        f.live,
        c::Delivery::Tasks(Box::new(c::Tasks {
            live_tail: None,
            ended_mark: 0,
            rows: List::with_capacity(EMPTY),
            more: false,
        })),
    )
}
fn minute(minutes: u64) -> Time {
    Time::ZERO.saturating_add(Duration::from_secs(minutes.checked_mul(60).unwrap()))
}
fn event_at(root: &mut Domain, now: Time, event: Event) -> Queue<Request> {
    let mut env = f::env(&f::limits());
    env.now = now;
    let mut out = Queue::uncapped();
    crate::step(root, &env, event, &mut out);
    out
}
fn fire_at(root: &mut Domain, now: Time) -> Queue<Request> {
    let mut env = f::env(&f::limits());
    env.now = now;
    let mut out = Queue::uncapped();
    crate::fire(root, &env, &mut out);
    out
}
fn one_look(out: &Queue<Request>) -> (Token, [u8; 16]) {
    let (sends, first) = look_requests(out);
    assert_eq!(sends, 1, "expected a look on the keyed send route: {out:?}");
    first.unwrap()
}
fn answer_look(f: &mut Fixture, at: Time, attempt: Token, outcome: jig_client::Outcome) {
    let jig_client::Outcome::Answered(answer) = outcome else { panic!("an answer on the wire") };
    let out = event_at(
        &mut f.root,
        at,
        Event::Client {
            event: jig_client::Event::Up {
                up: Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    answer: Some(answer),
                    why: None,
                },
            },
        },
    );
    assert_eq!(look_sends(&out), 0);
}

#[test]
fn shown_home_looks_every_ten_minutes_until_it_is_left() {
    let (mut f, out) = enter_skipped_with_look();
    let (entry, first_key) = one_look(&out);
    answer_look(&mut f, Time::ZERO, entry, family_answer(w::Outcome::Looked));
    assert_eq!(pages::next_deadline(f.root.pages()), Some(minute(10)));
    let just_before = Time::from_nanos(minute(10).as_nanos() - 1);
    assert_eq!(look_sends(&fire_at(&mut f.root, just_before)), 0);

    let (again, second_key) = one_look(&fire_at(&mut f.root, minute(10)));
    assert_ne!(second_key, first_key);
    assert_eq!(look_sends(&fire_at(&mut f.root, minute(10))), 0);
    answer_look(&mut f, minute(11), again, family_answer(w::Outcome::Looked));
    assert_eq!(pages::next_deadline(f.root.pages()), Some(minute(20)));
    let (again, third_key) = one_look(&fire_at(&mut f.root, minute(20)));
    assert!(third_key != second_key && third_key != first_key);
    answer_look(&mut f, minute(20), again, family_answer(w::Outcome::Looked));
    assert_eq!(pages::next_deadline(f.root.pages()), Some(minute(30)));

    event_at(&mut f.root, minute(21), Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    assert_eq!(pages::next_deadline(f.root.pages()), None);
    assert_eq!(look_sends(&fire_at(&mut f.root, minute(30))), 0);
}

#[test]
fn hidden_home_looks_once_on_show_and_keeps_its_entry_sitting() {
    let (mut f, out) = enter_skipped_with_look();
    let (entry, entry_key) = one_look(&out);
    answer_look(&mut f, Time::ZERO, entry, family_answer(w::Outcome::Looked));
    let mut first = crate::tests::fixtures::status::document(3, 1, None);
    first.previous = Some(50);
    status_document(&mut f, &first);
    let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
    assert_eq!(look_sends(&event_at(&mut f.root, minute(5), Event::Visibility { shown: false })), 0);
    assert_eq!(pages::next_deadline(f.root.pages()), None);
    for minutes in [10, 40] {
        assert_eq!(look_sends(&fire_at(&mut f.root, minute(minutes))), 0);
    }
    let at = minute(41);
    let shown = crate::shown(&f.root);
    let (again, key) = one_look(&event_at(&mut f.root, at, Event::Visibility { shown: true }));
    assert_ne!(key, entry_key);
    assert_eq!(look_sends(&event_at(&mut f.root, at, Event::Visibility { shown: true })), 0);
    assert_eq!(pages::next_deadline(f.root.pages()), Some(minute(51)));
    assert_eq!(crate::shown(&f.root), shown, "sending does not dirty the view");
    answer_look(&mut f, at, again, family_answer(w::Outcome::Looked));
    assert_eq!(crate::shown(&f.root), shown, "answering does not dirty the view");
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH), facts);

    let mut next = first;
    next.previous = Some(150);
    next.seen = next.landed;
    next.seen_main = next.main;
    status_document(&mut f, &next);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH), facts, "new sitting waits for the next entry");

    assert_eq!(look_sends(&fire_at(&mut f.root, minute(50))), 0);
    let shown = crate::shown(&f.root);
    let (again, _) = one_look(&fire_at(&mut f.root, minute(51)));
    answer_look(&mut f, minute(51), again, refusal());
    assert_eq!(crate::shown(&f.root), shown);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH), facts);
    assert_eq!(pages::next_deadline(f.root.pages()), Some(minute(61)));
}

#[test]
fn to_begin_stays_quiet_even_on_show_and_starts_the_clock_when_skipped() {
    let mut f = fixture();
    ready(&mut f);
    assert_eq!(pages::next_deadline(f.root.pages()), None);
    assert_eq!(look_sends(&event_at(&mut f.root, minute(5), Event::Visibility { shown: false })), 0);
    assert_eq!(look_sends(&event_at(&mut f.root, minute(6), Event::Visibility { shown: true })), 0);
    assert_eq!(look_sends(&fire_at(&mut f.root, minute(10))), 0);
    assert_eq!(pages::next_deadline(f.root.pages()), None);

    let at = minute(12);
    let out = event_at(&mut f.root, at, Event::Act { action: Action::Pages(Act::SkipToBegin) });
    let (entry, entry_key) = one_look(&out);
    answer_look(&mut f, at, entry, family_answer(w::Outcome::Looked));
    assert_eq!(pages::next_deadline(f.root.pages()), Some(minute(22)));
    assert_eq!(look_sends(&fire_at(&mut f.root, minute(21))), 0);
    let (_, key) = one_look(&fire_at(&mut f.root, minute(22)));
    assert_ne!(key, entry_key);
}

#[test]
fn a_watch_opens_with_the_page_and_closes_with_it() {
    let mut f = fixture();
    let settings = f.root.pages().home().unwrap().settings;
    for watch in [f.status, f.settings] {
        up(&mut f.root, Up::Watched { watch, event: c::WatchEvent::Opened });
    }
    let out = event(&mut f.root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    let mut closes = 0_u32;
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
            request
            && *watch == f.status
        {
            closes = closes.checked_add(1).unwrap();
        }
    }
    assert_eq!(closes, 1);
    assert!(f.root.client().document(settings).is_some(), "session settings survives Home");
    let out = go(&mut f.root, f::PROJECT);
    assert_ne!(opened(&out, &forge::status::watch(f::PROJECT, &f::limits().forge).unwrap()), Some(f.status));
}
#[test]
fn a_look_goes_once_when_the_facts_are_delivered() {
    for last in 0..FACTS {
        let mut f = fixture();
        let serial = f.root.pages().serial;
        for fact in 0..FACTS {
            if fact != last {
                deliver_fact(&mut f, fact);
            }
        }
        if last != DISMISSALS {
            dismissal_rows(&mut f, &[f::PROJECT]);
        }
        assert_eq!(f.root.pages().serial, serial, "withheld fact {last}");
        if last == DISMISSALS {
            dismissal_rows(&mut f, &[f::PROJECT]);
        } else {
            deliver_fact(&mut f, last);
        }
        let key = look_key(&f);
        assert_eq!(key.number, serial + 1, "last fact {last} sends one look");
        assert!(f.root.client().pending(key).is_some(), "Pages owns the look key");
        let document = crate::tests::fixtures::status::document(3, 1, None);
        assert_eq!(look_sends(&status_document(&mut f, &document)), 0, "not resent while out");
        assert_eq!(look_sends(&looked(&mut f, key, family_answer(w::Outcome::Looked))), 0);
        assert_eq!(look_sends(&status_document(&mut f, &document)), 0, "not resent after the answer");
        assert_eq!(f.root.pages().serial, key.number);
    }
    let mut f = fixture();
    let serial = f.root.pages().serial;
    for fact in 0..DISMISSALS {
        deliver_fact(&mut f, fact);
    }
    assert_eq!(f.root.pages().serial, serial);
    let out = up(&mut f.root, Up::WatchEnded { watch: f.dismissed, end: c::WatchEnd::NotAllowed });
    assert_eq!(look_sends(&out), 1, "ended dismissals settle To begin too");
}
#[test]
fn no_look_goes_while_to_begin_shows() {
    let mut f = fixture();
    let serial = f.root.pages().serial;
    ready(&mut f);
    assert!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).to_begin());
    assert_eq!(f.root.pages().serial, serial);
    let document = crate::tests::fixtures::status::document(3, 1, None);
    assert_eq!(look_sends(&status_document(&mut f, &document)), 0);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, home::Status::Unknown);
}
#[test]
fn a_skip_sends_the_look() {
    let mut f = fixture();
    ready(&mut f);
    let document = crate::tests::fixtures::status::document(3, 1, None);
    assert_eq!(look_sends(&status_document(&mut f, &document)), 0);
    let (skip_key, out) = skip(&mut f);
    assert_eq!(look_sends(&out), 1);
    assert_eq!(look_key(&f).number, skip_key.number + 1);
    assert_eq!(look_key(&f).asker, crate::owner::Owner::Pages.asker());
    let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
    assert!(!facts.to_begin());
    assert_eq!(facts.status, home::Status::Shown(Box::new(document)));
    skip_answer(&mut f, skip_key, family_answer(w::Outcome::Dismissed));
    assert_eq!(look_sends(&ways(&mut f, true)), 0);
}
#[test]
fn a_last_step_sends_the_look() {
    let mut f = fixture();
    let serial = f.root.pages().serial;
    ready(&mut f);
    adopted_repository(&mut f.root, f.forges, f::PROJECT);
    assert!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).to_begin());
    let out = deliver(
        &mut f.root,
        f.live,
        c::Delivery::Tasks(Box::new(c::Tasks { live_tail: None, ended_mark: 0, rows: chat_rows(), more: false })),
    );
    assert!(!home::facts(&f.root, f::PROJECT, Wall::EPOCH).to_begin());
    assert_eq!(look_sends(&out), 1);
    assert_eq!(look_sends(&ways(&mut f, true)), 0);
    assert_eq!(f.root.pages().serial, serial + 1);
}
#[test]
fn a_second_entry_looks_again() {
    let (mut f, opening) = opening_fixture(f::chats::me(), &f::limits());
    admit_watches(&mut f, &opening);
    settle_skipped(&mut f);
    let first = look_key(&f);
    assert!(f.root.client().pending(first).is_some());
    let document = crate::tests::fixtures::status::document(3, 1, None);
    status_document(&mut f, &document);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).landed_since(), 2);
    let leaving = event(&mut f.root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    let out = looked(&mut f, first, family_answer(w::Outcome::Looked));
    assert_eq!(look_sends(&out), 0, "an answer after leaving sends nothing");
    finish_closes(&mut f, &leaving);
    admit_watches(&mut f, &leaving);
    let ways_subject = project_ways::watch(f::PROJECT, &f::limits().forge).unwrap();
    f.ways = opened(&leaving, &ways_subject).expect("Settings opens the project's ways");
    let out = go(&mut f.root, f::PROJECT);
    assert!(opened(&out, &Watchable::Jig(c::Subject::Settings)).is_none(), "settings stays with the session");
    assert_eq!(look_sends(&out), 0, "the new facts must settle");
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, home::Status::Unknown);
    let watch = opened(&out, &forge::status::watch(f::PROJECT, &f::limits().forge).unwrap()).unwrap();
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
            match down {
                Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. }
                    if query.requester.is_some() && query.phase.is_none() =>
                {
                    f.live = *watch;
                }
                Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, .. }) }
                    if query.requester.is_some() =>
                {
                    f.closed = *read;
                }
                Down::Open { .. }
                | Down::Read { .. }
                | Down::Save { .. }
                | Down::Erase { .. }
                | Down::Send { .. }
                | Down::Continue { .. }
                | Down::Close { .. } => {}
            }
        }
    }
    assert!(opened(&out, &ways_subject).is_none(), "Home keeps Settings' ways watch");
    ways(&mut f, false);
    chat_page(&mut f, List::with_capacity(EMPTY), false, None);
    let out = deliver(
        &mut f.root,
        f.live,
        c::Delivery::Tasks(Box::new(c::Tasks {
            live_tail: None,
            ended_mark: 0,
            rows: List::with_capacity(EMPTY),
            more: false,
        })),
    );
    assert_eq!(look_sends(&out), 1, "facts={:?}; output={out:?}", home::facts(&f.root, f::PROJECT, Wall::EPOCH));
    assert_eq!(look_sends(&ways(&mut f, false)), 0);
    assert_ne!(look_key(&f), first);
    assert_eq!(look_sends(&status_document(&mut f, &document)), 0, "a delivery to the old watch changes nothing");
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, home::Status::Unknown);
    f.status = watch;
    let mut next = crate::tests::fixtures::status::document(4, 3, None);
    next.previous = Some(150);
    status_document(&mut f, &next);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, home::Status::Shown(Box::new(next)));
}
#[test]
fn a_refused_watch_leaves_status_unknown() {
    for end in [c::WatchEnd::NotAllowed, c::WatchEnd::SubjectEnded] {
        let mut f = enter_skipped();
        let key = look_key(&f);
        looked(&mut f, key, family_answer(w::Outcome::Looked));
        let document = crate::tests::fixtures::status::document(3, 1, None);
        status_document(&mut f, &document);
        assert_eq!(
            home::facts(&f.root, f::PROJECT, Wall::EPOCH).status,
            home::Status::Shown(Box::new(document.clone()))
        );
        let out = up(&mut f.root, Up::WatchEnded { watch: f.status, end });
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, home::Status::Unknown);
        assert!(opened(&out, &forge::status::watch(f::PROJECT, &f::limits().forge).unwrap()).is_none());
        let out = status_document(&mut f, &document);
        assert_eq!(
            home::facts(&f.root, f::PROJECT, Wall::EPOCH).status,
            home::Status::Unknown,
            "late documents stay ended"
        );
        assert!(opened(&out, &forge::status::watch(f::PROJECT, &f::limits().forge).unwrap()).is_none());
    }
}
#[test]
fn status_draws_from_the_first_sitting_in_either_answer_order() {
    for document_first in [true, false] {
        let mut f = enter_skipped();
        let key = look_key(&f);
        let mut first = crate::tests::fixtures::status::document(3, 2, None);
        first.seen_main = 1;
        let expected = home::Status::Shown(Box::new(first.clone()));
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, home::Status::Unknown);
        if document_first {
            status_document(&mut f, &first);
            assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, expected);
        }
        looked(&mut f, key, family_answer(w::Outcome::Looked));
        if !document_first {
            assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, home::Status::Unknown);
            status_document(&mut f, &first);
        }
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, expected);

        let mut next = first.clone();
        next.previous = Some(150);
        next.seen = 3;
        next.seen_main = 3;
        status_document(&mut f, &next);
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, expected);

        next.main = 4;
        next.last_main = Some(200);
        next.queued = 1;
        status_document(&mut f, &next);
        let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert_eq!(facts.landed_since(), 3);
        assert_eq!(facts.last_landed(), Some(Wall::from_nanos(200)));
        first.main = 4;
        first.last_main = Some(200);
        first.queued = 1;
        assert_eq!(facts.status, home::Status::Shown(Box::new(first)));
        assert_eq!(home::facts(&f.root, OTHER_PROJECT, Wall::EPOCH).status, home::Status::Unknown);
    }
}
#[test]
fn a_refused_look_still_shows_the_document() {
    for answer in
        [refusal(), jig_client::Outcome::Unknown, family_answer(w::Outcome::Unknown), jig_client::Outcome::Lost]
    {
        let mut f = enter_skipped();
        let key = look_key(&f);
        let document = crate::tests::fixtures::status::document(3, 1, None);
        status_document(&mut f, &document);
        let before = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert_eq!(before.status, home::Status::Shown(Box::new(document)));
        assert_eq!(look_sends(&looked(&mut f, key, answer)), 0);
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH), before);
    }
}
#[test]
fn landed_since_saturates() {
    let mut facts = home::facts(&fixture().root, f::PROJECT, Wall::EPOCH);
    assert_eq!(facts.landed_since(), 0);
    for (landed, seen, expected) in [(4, 2, 2), (2, 2, 0), (1, 2, 0), (u64::MAX, 0, u64::MAX)] {
        facts.status = home::Status::Shown(Box::new(crate::tests::fixtures::status::document(landed, seen, None)));
        assert_eq!(facts.landed_since(), expected);
    }
}
#[test]
fn a_brief_can_be_new_by_landing_or_by_when_it_was_written() {
    let mut facts = home::facts(&fixture().root, f::PROJECT, Wall::EPOCH);
    assert!(facts.brief().is_none());
    for (main, previous, shown) in [
        (None, Some(50), false),
        (Some(0), None, false),
        (Some(0), Some(99), true),
        (Some(0), Some(100), false),
        (Some(0), Some(101), false),
        (Some(4), Some(101), true),
        (Some(4), None, true),
    ] {
        let landed = match main {
            None => None,
            Some(0) => Some(9),
            Some(count) => Some(count),
        };
        let mut parts = crate::tests::fixtures::status::document(9, 5, landed);
        parts.main = 4;
        parts.seen_main = 3;
        parts.previous = previous;
        if let Some(brief) = &mut parts.brief {
            brief.main = main.unwrap();
        }
        let document = parts;
        facts.status = home::Status::Shown(Box::new(document.clone()));
        assert_eq!(facts.brief(), if shown { document.brief.as_ref() } else { None });
    }
}

#[test]
fn a_watch_that_cannot_be_made_waits_for_reentry() {
    let mut f = fixture();
    let out = event(&mut f.root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, .. } } } =
            request
        {
            up(&mut f.root, Up::Watched { watch: *watch, event: c::WatchEvent::Opened });
        }
    }
    finish_closes(&mut f, &out);
    let mut limits = f::limits();
    limits.forge.field_bytes = u32::MAX;
    let mut out = Queue::uncapped();
    crate::step(
        &mut f.root,
        &f::env(&limits),
        Event::Went { place: Place::Address(Address::Home { project: f::PROJECT }) },
        &mut out,
    );
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, .. } } } =
            request
        {
            up(&mut f.root, Up::Watched { watch: *watch, event: c::WatchEvent::Opened });
        }
    }
    finish_closes(&mut f, &out);
    let subject = forge::status::watch(f::PROJECT, &f::limits().forge).unwrap();
    assert!(opened(&out, &subject).is_none());
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, home::Status::Unknown);
    assert!(opened(&out, &Watchable::Jig(c::Subject::Settings)).is_none(), "settings stays with the session");
    assert!(
        opened(&settings(&mut f, c::SettingFollows::Default), &subject).is_none(),
        "a later step cannot retry the watch"
    );
    let out = event(&mut f.root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    assert!(opened(&out, &subject).is_none());
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, .. } } } =
            request
        {
            up(&mut f.root, Up::Watched { watch: *watch, event: c::WatchEvent::Opened });
        }
    }
    finish_closes(&mut f, &out);
    let out = go(&mut f.root, f::PROJECT);
    assert!(opened(&out, &subject).is_some(), "the next page entry opens status: {out:?}");
}
#[test]
fn a_status_document_must_name_this_project() {
    let mut f = enter_skipped();
    let key = look_key(&f);
    looked(&mut f, key, family_answer(w::Outcome::Looked));
    let document = crate::tests::fixtures::status::document(3, 1, None);
    let mut other = document.clone();
    other.project = OTHER_PROJECT;
    status_document(&mut f, &other);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, home::Status::Unknown);
    status_document(&mut f, &document);
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).status, home::Status::Shown(Box::new(document)));
}
#[test]
fn a_refused_goal_from_changes_no_page() {
    let mut f = fixture();
    ready(&mut f);
    let before = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
    let key = jig_client::Key { asker: crate::owner::Owner::Pages.asker(), number: CHAT };
    let fact = forge::dismissed::PersonFact::GoalFrom { project: f::PROJECT, chat: CHAT, goal: CHAT + 1, at: 0 };
    event(
        &mut f.root,
        Event::Client {
            event: jig_client::Event::Send {
                key,
                name: None,
                request: forge::dismissed::ask(fact, &f::limits().forge).unwrap(),
            },
        },
    );
    for outcome in [
        family_answer(w::Outcome::ForgeRefused(w::ForgeRefused { reason: w::ForgeReason::TooLarge })),
        family_answer(w::Outcome::Dismissed),
    ] {
        skip_answer(&mut f, key, outcome);
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH), before);
    }
}

const COPY_ADDRESSES: [&[u8]; 2] = [b"https://github.com/acme/widget", b"https://github.com/acme/other"];
fn copy_row() -> w::ForgeRow {
    let mut row = row(FORGE);
    row.starts_with =
        w::StartsWith::Copies(w::CopyAddresses { addresses: List::from_boxed(COPY_ADDRESSES.map(Into::into).into()) });
    row
}
fn copy_making(address: &[u8], state: w::MakingState, project: Option<u32>) -> w::RepositoryMaking {
    let (org, name) = forge::making::target(address).unwrap();
    w::RepositoryMaking {
        org,
        name,
        from: w::MakeFrom::Copy(w::MakeCopy { address: address.into() }),
        into: match project {
            Some(project) => Some(w::MakeInto { project, home: address == COPY_ADDRESSES[0] }),
            None => None,
        },
        state,
    }
}
fn copy_adopted(address: &[u8], project: u32) -> w::Adoption {
    let (owner, name) = forge::making::target(address).unwrap();
    w::Adoption { owner, name, project, landing: Some(b"main".as_slice().into()) }
}
fn copy_failed() -> w::MakingState {
    w::MakingState::Failed(w::MakingFailed {
        step: w::MakeStep::Repository,
        reason: w::MakeFailure::Taken,
        words: b"name taken".as_slice().into(),
    })
}
fn copy_line(name: &[u8], state: home::CopyState) -> home::CopyLine {
    home::CopyLine { org: b"acme".as_slice().into(), name: name.into(), state }
}
#[test]
fn copy_states_follow_the_intent_before_repository_and_forge_key_order() {
    use home::CopyState::{Failed, In, Running, Waiting};
    type Case = (&'static str, Box<[(usize, w::MakingState)]>, Box<[usize]>, Repository);
    let cases: [Case; 5] = [
        (
            "one running, one waiting",
            Box::new([(0, w::MakingState::Making), (1, w::MakingState::Waiting)]),
            Box::new([]),
            Repository::Copying {
                lines: Box::new([
                    copy_line(b"widget", Running { host: b"github.com".as_slice().into() }),
                    copy_line(b"other", Waiting),
                ]),
            },
        ),
        (
            "one in, one failed",
            Box::new([(1, copy_failed())]),
            Box::new([0]),
            Repository::Copying {
                lines: Box::new([
                    copy_line(b"widget", In),
                    copy_line(
                        b"other",
                        Failed { words: b"acme/other failed at repository: name taken".as_slice().into() },
                    ),
                ]),
            },
        ),
        (
            "all in",
            Box::new([]),
            Box::new([1, 0]),
            Repository::CopiesIn {
                names: Box::new([b"acme/widget".as_slice().into(), b"acme/other".as_slice().into()]),
            },
        ),
        (
            "one left unasked",
            Box::new([]),
            Box::new([0]),
            Repository::CopyOffer { forge: FORGE, addresses: Box::new([COPY_ADDRESSES[1].into()]) },
        ),
        (
            "none asked",
            Box::new([]),
            Box::new([]),
            Repository::CopyOffer { forge: FORGE, addresses: COPY_ADDRESSES.map(Into::into).into() },
        ),
    ];
    for (label, makings, repositories, expected) in cases {
        let mut f = fixture();
        let mut row = copy_row();
        // The watch's keys sort other before widget; intent order is the reverse.
        row.makings = List::with_capacity(2);
        for (i, state) in makings.iter().rev() {
            row.makings.push(copy_making(COPY_ADDRESSES[*i], state.clone(), Some(f::PROJECT))).unwrap();
        }
        row.repositories = List::with_capacity(2);
        for i in repositories {
            row.repositories.push(copy_adopted(COPY_ADDRESSES[i], f::PROJECT)).unwrap();
        }
        rows(&mut f.root, f.forges, Box::new([row]));
        let facts = home::facts(&f.root, f::PROJECT, Wall::EPOCH);
        assert_eq!(facts.repository, expected, "{label}");
        assert_eq!(facts.left(), if label == "all in" { ONE_STEP } else { TWO_STEPS }, "{label}");
    }
}
#[test]
fn copies_elsewhere_are_asked_but_have_no_line_and_renamed_destinations_are_not_ready_copies() {
    let mut f = fixture();
    let mut row = copy_row();
    row.makings = List::from_boxed(Box::new([
        copy_making(COPY_ADDRESSES[0], w::MakingState::Making, Some(OTHER_PROJECT)),
        copy_making(COPY_ADDRESSES[1], w::MakingState::Waiting, None),
    ]));
    rows(&mut f.root, f.forges, Box::new([row.clone()]));
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository, Repository::Add { forge: FORGE });
    row.makings = List::with_capacity(0);
    row.repositories = List::from_boxed(Box::new([
        copy_adopted(COPY_ADDRESSES[0], OTHER_PROJECT),
        copy_adopted(COPY_ADDRESSES[1], f::PROJECT),
    ]));
    rows(&mut f.root, f.forges, Box::new([row.clone()]));
    assert_eq!(
        home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository,
        Repository::CopiesIn { names: Box::new([b"acme/other".as_slice().into()]) }
    );
    let renamed = row.repositories.get(0).unwrap().clone();
    *row.repositories.get_mut(0).unwrap() = w::Adoption { name: b"renamed".as_slice().into(), ..renamed };
    rows(&mut f.root, f.forges, Box::new([row]));
    assert_eq!(
        home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository,
        Repository::CopyOffer { forge: FORGE, addresses: Box::new([COPY_ADDRESSES[0].into()]) }
    );
}
#[test]
fn made_and_adopting_copies_share_the_adopting_line_and_other_rows_follow_intent() {
    let made = w::MakingMade { id: 1, branch: b"main".as_slice().into() };
    let mut f = fixture();
    let mut row = copy_row();
    row.makings = List::from_boxed(Box::new([
        copy_making(COPY_ADDRESSES[1], w::MakingState::Adopting(made.clone()), Some(f::PROJECT)),
        copy_making(COPY_ADDRESSES[0], w::MakingState::Made(made), Some(f::PROJECT)),
    ]));
    let mut other = self::row(OTHER_FORGE);
    other.makings = List::from_boxed(Box::new([copy_making(
        b"https://code.example/else/last",
        w::MakingState::Making,
        Some(f::PROJECT),
    )]));
    rows(&mut f.root, f.forges, Box::new([row, other]));
    assert_eq!(
        home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository,
        Repository::Copying {
            lines: Box::new([
                copy_line(b"widget", home::CopyState::Adopting),
                copy_line(b"other", home::CopyState::Adopting),
                home::CopyLine {
                    org: b"else".as_slice().into(),
                    name: b"last".as_slice().into(),
                    state: home::CopyState::Running { host: b"code.example".as_slice().into() }
                },
            ])
        }
    );
}
fn copy_act(root: &mut Domain, act: Act) -> Queue<pages::Request> {
    let mut out = Queue::uncapped();
    pages::step(&mut root.pages, &f::env(&f::limits()), &root.client, pages::Event::Act { act }, &mut out);
    out
}
type CopySend = (jig_client::Key, skein_lib::RequestKey, w::MakeRepository);
fn copy_sends(out: Queue<pages::Request>) -> Box<[CopySend]> {
    let mut sends = List::uncapped();
    for request in &out {
        if let pages::Request::Client(jig_client::Event::Send {
            key,
            name,
            request: jig_client::Ask::Family { record, .. },
        }) = request
        {
            let request = wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request;
            let w::Request::MakeRepository(ask) = request else { panic!("copy request") };
            sends.push((*key, name.unwrap(), ask)).unwrap();
        }
    }
    sends.into_boxed()
}
#[test]
fn restarting_offers_only_unasked_copies_under_the_ready_keys_once_while_out() {
    let mut f = fixture();
    let mut row = copy_row();
    row.repositories = List::from_boxed(Box::new([copy_adopted(COPY_ADDRESSES[0], f::PROJECT)]));
    rows(&mut f.root, f.forges, Box::new([row]));
    let sends = copy_sends(copy_act(&mut f.root, Act::CopyOffered));
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].1, forge::copy_key(2));
    assert_eq!(sends[0].2.org.as_ref(), b"acme");
    assert_eq!(sends[0].2.name.as_ref(), b"other");
    assert_eq!((sends[0].2).into.as_ref().unwrap().project, f::PROJECT);
    assert!(!(sends[0].2).into.as_ref().unwrap().home);
    assert!(copy_sends(copy_act(&mut f.root, Act::CopyOffered)).is_empty());
    crate::route::told(
        &mut f.root,
        &f::env(&f::limits()),
        Told::Answered { key: sends[0].0, outcome: jig_client::Outcome::Unknown },
        &mut Queue::uncapped(),
    );
    assert_eq!(copy_sends(copy_act(&mut f.root, Act::CopyOffered))[0].1, forge::copy_key(2));
}
#[test]
fn copy_actions_still_use_held_forge_rows_when_the_watch_refuses() {
    let mut f = fixture();
    let mut row = copy_row();
    row.repositories = List::from_boxed(Box::new([copy_adopted(COPY_ADDRESSES[0], f::PROJECT)]));
    rows(&mut f.root, f.forges, Box::new([row]));
    let refusal = jig_client::TooLarge { field: "Owned.record", bound: 16 };
    up(
        &mut f.root,
        Up::Watched { watch: f.forges, event: c::WatchEvent::TooLarge { refused: refusal, digest: Some([1; 32]) } },
    );
    assert_eq!(f.root.forge().forges_too_large(f.root.client()), Some(refusal));
    let sends = copy_sends(copy_act(&mut f.root, Act::CopyOffered));
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].1, forge::copy_key(2));
    assert_eq!(sends[0].2.name.as_ref(), b"other");
}
#[test]
fn retry_copies_the_failed_rows_source_and_into_under_its_own_key_once_while_out() {
    let mut f = fixture();
    let mut row = copy_row();
    let making = copy_making(COPY_ADDRESSES[0], copy_failed(), Some(f::PROJECT));
    row.makings = List::from_boxed(Box::new([making.clone()]));
    rows(&mut f.root, f.forges, Box::new([row]));
    let act = Act::CopyAgain { org: b"acme".as_slice().into(), name: b"widget".as_slice().into() };
    let sends = copy_sends(copy_act(&mut f.root, act.clone()));
    assert_eq!(sends.len(), 1);
    assert_eq!(&sends[0].2.from, &making.from);
    assert_eq!(&(sends[0].2).into, &(making).into);
    let number = skein_lib::Decimal::of(sends[0].0.number);
    let label = skein_lib::bytes::concat(&[b"home-copy-again-", number.as_bytes()]);
    assert_eq!(sends[0].1, crate::key::named(crate::key::TOOLS, &crate::key::Name::new(&label).unwrap()));
    assert!(copy_sends(copy_act(&mut f.root, act.clone())).is_empty());
    crate::route::told(
        &mut f.root,
        &f::env(&f::limits()),
        Told::Answered { key: sends[0].0, outcome: jig_client::Outcome::Unknown },
        &mut Queue::uncapped(),
    );
    let again = copy_sends(copy_act(&mut f.root, act.clone()));
    assert_eq!(again.len(), 1);
    assert_ne!(again[0].1, sends[0].1);
    go(&mut f.root, OTHER_PROJECT);
    assert!(copy_sends(copy_act(&mut f.root, act)).is_empty());
}

fn add_act(root: &mut Domain, act: Act) -> Queue<Request> {
    event(root, Event::Act { action: Action::Pages(act) })
}
fn add_fixture(start: forge::forges::Start) -> Fixture {
    let mut f = fixture();
    let mut forge = row(FORGE);
    forge.starts_with = w::StartsWith::Nothing;
    rows(&mut f.root, f.forges, Box::new([forge]));
    add_act(&mut f.root, Act::AddOpen { start });
    f
}
#[test]
fn add_is_for_the_lowest_connected_owned_or_managed_real_forgejo() {
    for (kind, mode, connected, expected) in [
        (w::Kind::Forgejo, w::Mode::Owned, true, Repository::Add { forge: FORGE }),
        (w::Kind::Forgejo, w::Mode::Managed, true, Repository::Add { forge: FORGE }),
        (w::Kind::Forgejo, w::Mode::Connected, true, Repository::None),
        (w::Kind::Forgejo, w::Mode::Fake, true, Repository::None),
        (w::Kind::Forgejo, w::Mode::Owned, false, Repository::None),
        (w::Kind::Github, w::Mode::Owned, true, Repository::GitHub { account: None }),
    ] {
        let mut f = fixture();
        let mut forge = row(FORGE);
        forge.kind = kind;
        forge.mode = mode;
        if !connected {
            forge.connection = w::Connection::NotConnected;
        }
        rows(&mut f.root, f.forges, Box::new([forge]));
        assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository, expected);
    }
    let mut f = fixture();
    rows(&mut f.root, f.forges, Box::new([row(FORGE), row(OTHER_FORGE)]));
    assert_eq!(home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository, Repository::Add { forge: FORGE });
    rows(&mut f.root, f.forges, Box::new([row(FORGE), with_first(row(OTHER_FORGE))]));
    assert_eq!(
        home::facts(&f.root, f::PROJECT, Wall::EPOCH).repository,
        Repository::Offer { first: First { forge: OTHER_FORGE, ..first() }, refused: None }
    );
}
fn add_sends(f: &mut Fixture) -> Box<[(jig_client::Key, skein_lib::RequestKey, jig_client::Ask)]> {
    let mut sends = List::uncapped();
    let mut out = Queue::uncapped();
    pages::step(
        &mut f.root.pages,
        &f::env(&f::limits()),
        &f.root.client,
        pages::Event::Act { act: Act::AddSubmit },
        &mut out,
    );
    while let Some(request) = out.pop() {
        if let pages::Request::Client(jig_client::Event::Send { key, name: Some(name), request }) = request {
            sends.push((key, name, request)).unwrap();
        }
    }
    sends.into_boxed()
}
#[test]
fn add_copies_send_together_in_order_with_only_the_first_home() {
    let mut f = add_fixture(forge::forges::Start::Copies);
    add_act(
        &mut f.root,
        Act::AddWrite {
            field: home::AddField::Addresses,
            words: b"acme/widget\nhttps://github.com/acme/other.git".as_slice().into(),
        },
    );
    let serial = f.root.pages().serial;
    let sends = add_sends(&mut f);
    assert_eq!(sends.len(), COPY_ADDRESSES.len());
    for (index, ((key, name, request), address)) in sends.iter().zip(COPY_ADDRESSES).enumerate() {
        let number = serial + u64::try_from(index).unwrap() + 1;
        assert_eq!(key.number, number);
        let number_words = skein_lib::Decimal::of(number);
        let label = skein_lib::bytes::concat(&[b"home-add-", number_words.as_bytes()]);
        assert_eq!(*name, crate::key::named(crate::key::TOOLS, &crate::key::Name::new(&label).unwrap()));
        let (org, target) = forge::making::target(address).unwrap();
        let into = w::MakeInto { project: f::PROJECT, home: index == 0 };
        assert_eq!(
            *request,
            forge::make_repository(
                &forge::making::ask(FORGE, &org, &target, Some(address), Some(into)).unwrap(),
                &f::limits().forge
            )
            .unwrap()
        );
    }
    assert!(add_sends(&mut f).is_empty(), "a pending sheet sends once");
    add_act(&mut f.root, Act::AddClose);
    assert!(f.root.pages().home().unwrap().add.is_some(), "a pending sheet stays");
    skip_answer(&mut f, sends[1].0, family_answer(w::Outcome::MakeKept));
    assert!(f.root.pages().home().unwrap().add.as_ref().unwrap().out.is_some());
    skip_answer(&mut f, sends[0].0, family_answer(w::Outcome::MakeKept));
    assert!(f.root.pages().home().unwrap().add.is_none(), "all accepted closes the sheet");
}
#[test]
fn add_empty_checks_fields_and_sends_into_this_project() {
    let mut f = add_fixture(forge::forges::Start::Empty);
    add_act(&mut f.root, Act::AddWrite { field: home::AddField::Org, words: Box::default() });
    assert!(add_sends(&mut f).is_empty());
    assert_eq!(f.root.pages().home().unwrap().add.as_ref().unwrap().refused, Some(home::AddRefused::Blank));
    add_act(&mut f.root, Act::AddWrite { field: home::AddField::Org, words: b" team ".as_slice().into() });
    add_act(&mut f.root, Act::AddWrite { field: home::AddField::Name, words: b" fresh ".as_slice().into() });
    let sends = add_sends(&mut f);
    assert_eq!(sends.len(), 1);
    let into = w::MakeInto { project: f::PROJECT, home: true };
    assert_eq!(
        sends[0].2,
        forge::make_repository(
            &forge::making::ask(FORGE, b"team", b"fresh", None, Some(into)).unwrap(),
            &f::limits().forge
        )
        .unwrap()
    );
}
#[test]
fn add_refusals_stay_in_the_sheet_and_leaving_drops_it() {
    for why in [
        w::MakeRefusal::NoSuchForge,
        w::MakeRefusal::NotOffered,
        w::MakeRefusal::NotOwner,
        w::MakeRefusal::Invalid,
        w::MakeRefusal::HomeHeld,
        w::MakeRefusal::Full,
    ] {
        let mut f = add_fixture(forge::forges::Start::Empty);
        let sends = add_sends(&mut f);
        let refused = w::MakeRefused { why: why.clone() };
        skip_answer(&mut f, sends[0].0, family_answer(w::Outcome::MakeRefused(refused)));
        let sheet = f.root.pages().home().unwrap().add.as_ref().unwrap();
        assert_eq!(sheet.refused, Some(home::AddRefused::Make(why)));
        assert!(sheet.out.is_none());
        event(&mut f.root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
        go(&mut f.root, f::PROJECT);
        assert!(f.root.pages().home().unwrap().add.is_none());
    }
}

const DAY: u64 = 86_400_000_000_000;
use crate::tests::decided::decision;
use skein_lib::Wall;
fn decisions(f: &mut Fixture, values: &[w::Decision]) -> Queue<Request> {
    up(
        &mut f.root,
        Up::FamilyDelivered { watch: f.decided, record: crate::tests::decided::record(values), digest: [0; 32] },
    )
}
fn dashboard_landing(task: u64, title: &[u8], at: u64, work: Option<w::WorkLanding>) -> w::ChangesLanded {
    w::ChangesLanded {
        work,
        task,
        title: title.into(),
        at,
        goal: None,
        chat: None,
        milestone: None,
        signed: List::with_capacity(EMPTY),
        default_branch: true,
        commit: [0; 32],
    }
}

fn dashboard_changes(f: &mut Fixture, main: &[w::ChangesLanded], other: &[w::ChangesLanded]) {
    let panel = w::ChangesPanel {
        project: f::PROJECT,
        landing: b"main".as_slice().into(),
        queues: List::with_capacity(EMPTY),
        more: 0,
        landed: List::from_boxed(other.into()),
        landed_more: 0,
        landed_default: List::from_boxed(main.into()),
        landed_default_more: 0,
        landed_signoffs: None,
        catching_up: None,
        attending: List::with_capacity(EMPTY),
        attending_more: 0,
    };
    up(
        &mut f.root,
        Up::FamilyDelivered {
            watch: f.changes,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::changes_panel(&panel),
            },
            digest: [0; 32],
        },
    );
}

fn decided_form(f: &Fixture, wall: u64) -> Option<pages::decided::Shown> {
    home::facts(&f.root, f::PROJECT, Wall::from_nanos(wall)).decided
}
use super::all_home::task_reads;
#[test]
fn home_watches_decided_while_open() {
    use crate::address::Filter;
    use pages::decided::Document;
    const PROJECTS: [u32; 5] = [f::PROJECT, 91, 92, 93, 94];
    for (address, shown, expected) in [
        (Address::Home { project: f::PROJECT }, None, &[f::PROJECT][..]),
        (Address::Inbox { filter: Filter { project: Some(91), kind: None, goal: None } }, None, &[91][..]),
        (
            Address::Inbox { filter: Filter { project: None, kind: None, goal: None } },
            None,
            &[f::PROJECT, 91, 92, 93][..],
        ),
        (
            Address::Inbox { filter: Filter { project: None, kind: None, goal: None } },
            Some(94),
            &[94, f::PROJECT, 91, 92][..],
        ),
        (
            Address::InboxDetail {
                filter: Filter::ALL,
                detail: crate::address::InboxDetail::Decided { project: Some(94), number: 1 },
            },
            None,
            &[94, f::PROJECT, 91, 92][..],
        ),
        (Address::Settings { project: f::PROJECT }, None, &[][..]),
    ] {
        let mut me = f::chats::me();
        let template = me.projects.get(0).unwrap().clone();
        me.projects = List::with_capacity(5);
        for project in PROJECTS {
            me.projects.push(c::MeProject { project, ..template.clone() }).unwrap();
        }
        let mut f = fixture_with_me(me);
        open_home_watches(&mut f);
        let out = event(&mut f.root, Event::Went { place: Place::Address(address.clone()) });
        finish_closes(&mut f, &out);
        if let Some(project) = shown {
            let watch = opened(
                &out,
                &Watchable::Jig(c::Subject::Inbox {
                    window: f.root.pages().inbox().unwrap().window,
                    project: None,
                    parts: List::from_boxed(Box::new([temper_client_domain_forge::parts::asks(wire::NEED_PART)])),
                }),
            )
            .expect("party-wide card watch with need parts");
            let mut rows = List::with_capacity(1);
            rows.push(f::inbox_entry(f::acts::QUESTION, c::InboxGroup::Questions, project, 0)).unwrap();
            let out = f::inbox_entries(&mut f.root, watch, rows);
            let reads = inbox_reads(&out);
            up(
                &mut f.root,
                Up::ReadDone { read: reads[0].0, result: Readout::Jig(c::ReadResult::Value(f::acts::question())) },
            );
        }
        for project in PROJECTS {
            let watched = match f.root.pages().decisions(project) {
                Document::Unwatched => false,
                Document::Unknown | Document::Delivered(_) => true,
                Document::TooLarge(_) => panic!("wanted project {project} was too large"),
                Document::Ended => panic!("wanted project {project} was refused"),
            };
            assert_eq!(watched, expected.contains(&project), "{address:?}: project {project}");
        }
    }
    for address in [
        Address::Inbox { filter: Filter { project: Some(f::PROJECT), kind: None, goal: None } },
        Address::Inbox { filter: Filter { project: None, kind: None, goal: None } },
    ] {
        let (mut f, opening) = opening_fixture(f::chats::me(), &f::limits());
        admit_watches(&mut f, &opening);
        decisions(&mut f, &[decision(1, 100)]);
        let delivery = decisions(&mut f, &[decision(2, 100)]);
        assert!(task_reads(&delivery).is_empty());
        let out = event(&mut f.root, Event::Went { place: Place::Address(address) });
        assert!(opened(&out, &forge::decided::watch(f::PROJECT, &f::limits().forge).unwrap()).is_none());
        assert!(task_reads(&out).is_empty(), "the shown row needs no read");
        for request in &out {
            if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
                request
            {
                assert_ne!(*watch, f.decided, "wanted project keeps its watch");
            }
        }
        admit_watches(&mut f, &out);
        finish_closes(&mut f, &out);
        assert_eq!(
            f.root.pages().decided(None, Wall::from_nanos(100)).unwrap().rows[0].state,
            pages::decided::DecisionTask::Live
        );
        let out = event(&mut f.root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
        assert!(f.root.pages().decided(None, Wall::from_nanos(100)).is_none());
        admit_watches(&mut f, &out);
        finish_closes(&mut f, &out);
        let out = go(&mut f.root, f::PROJECT);
        let Some(next) = opened(&out, &forge::decided::watch(f::PROJECT, &f::limits().forge).unwrap()) else {
            panic!("Home reopens decided: {out:?}");
        };
        assert_ne!(next, f.decided);
    }
}
#[test]
fn rows_show_for_twenty_four_hours() {
    let mut f = fixture();
    decisions(&mut f, &[decision(1, 100)]);
    assert!(decided_form(&f, 99).is_some(), "a clock behind still shows it");
    assert!(decided_form(&f, 100).is_some());
    assert!(decided_form(&f, DAY + 99).is_some());
    assert!(decided_form(&f, DAY + 100).is_none());
    decisions(&mut f, &[decision(2, u64::MAX)]);
    assert!(decided_form(&f, u64::MAX).is_some(), "expiry arithmetic cannot wrap");
}
#[test]
fn the_decision_detail_reads_older_rows_until_their_expiry() {
    use crate::address::{Filter, InboxDetail};
    const OLDEST: u32 = 1;
    const AT: u64 = 10;
    let filter = Filter { project: Some(f::PROJECT), kind: Some(crate::address::Kind::Question), goal: None };
    let detail = Address::InboxDetail { filter, detail: InboxDetail::Decided { number: OLDEST, project: None } };
    let mut f = fixture();
    let mut rows = List::with_capacity(8);
    for number in OLDEST..=8 {
        rows.push(decision(number, u64::from(number) * AT)).unwrap();
    }
    decisions(&mut f, rows.as_slice());
    assert!(!decision_numbers(&decided_form(&f, AT).unwrap().rows).contains(&OLDEST));
    let out = event(&mut f.root, Event::Went { place: Place::Address(detail.clone()) });
    assert!(task_reads(&out).is_empty());
    assert_eq!(f.root.pages().address(), &detail);
    let until = DAY + AT;
    let row = f.root.pages().decision_at(filter, None, OLDEST, Wall::from_nanos(until - 1)).unwrap();
    assert_eq!(row.task, u64::from(OLDEST));
    let limits = f::limits();
    let env = skein_lib::Env { wall: Wall::from_nanos(until), ..f::env(&limits) };
    let mut out = Queue::uncapped();
    crate::fire(&mut f.root, &env, &mut out);
    assert!(f.root.pages().decision_at(filter, None, OLDEST, env.wall).is_none());
    let returned = Request::Show { address: Address::Inbox { filter }, replace: true };
    let mut replaced = 0_u32;
    for request in &out {
        if *request == returned {
            replaced += 1;
        }
    }
    assert_eq!(replaced, 1, "expiry replaces with the unchanged filter: {out:?}");
    assert!(task_reads(&out).is_empty());
}

#[test]
#[expect(clippy::too_many_lines, reason = "one ordering test covers project merges and the rows' decoded reaches")]
fn the_seven_newest_are_kept_oldest_first() {
    let mut f = fixture();
    let values = [
        decision(2, 20),
        decision(8, 80),
        decision(1, 10),
        decision(9, 90),
        decision(3, 30),
        decision(7, 70),
        decision(4, 40),
        decision(6, 60),
        decision(5, 50),
    ];
    decisions(&mut f, &values);
    let form = decided_form(&f, 100).unwrap();
    assert_eq!(decision_numbers(&form.rows).as_ref(), [3, 4, 5, 6, 7, 8, 9]);
    let row = &form.rows[0];
    assert_eq!(row.task, 3);
    assert_eq!(row.at, Wall::from_nanos(30));
    assert_eq!(row.question.as_ref(), b"Which approach?");
    assert_eq!(row.took.as_ref(), b"The smaller change");
    assert_eq!(row.why.as_ref(), b"It fits the goal.");
    assert!(!row.overturned);
    let mut parts = decision(10, 100);
    parts.overturned = true;
    decisions(&mut f, &[parts]);
    assert!(decided_form(&f, 100).unwrap().rows[0].overturned);
    for (reason, expected) in
        [(w::ReachReason::Kind, true), (w::ReachReason::Set(w::ReachSet { number: 0, name: Box::default() }), false)]
    {
        let mut parts = decision(1, 100);
        let mut reach = parts.reach.clone();
        reach.reason = reason;
        parts.reach = reach;
        decisions(&mut f, &[parts.clone()]);
        assert_eq!(
            decided_form(&f, 100).unwrap().rows[0].reach,
            if expected {
                Some(temper_protocol_reaches::Reach {
                    kind: temper_protocol_reaches::Kind::Wording,
                    class: temper_protocol_reaches::Class::Decide,
                    reason: temper_protocol_reaches::Reason::Kind,
                    under: 0,
                    sets: 0,
                    matched: 0,
                    dial: temper_protocol_reaches::Dial::AsSet,
                    words: None,
                })
            } else {
                None
            }
        );
        assert_eq!(decided_form(&f, 100).unwrap().rows[0].reach.is_some(), expected);
    }
    let mut me = f::chats::me();
    let mut other = me.projects.get(0).unwrap().clone();
    other.project = OTHER_PROJECT;
    me.projects = List::from_boxed(Box::new([me.projects.get(0).unwrap().clone(), other]));
    let mut f = fixture_with_me(me);
    let out = event(
        &mut f.root,
        Event::Went { place: Place::Address(Address::Inbox { filter: crate::address::Filter::ALL }) },
    );
    finish_closes(&mut f, &out);
    let watch = opened(&out, &forge::decided::watch(OTHER_PROJECT, &f::limits().forge).unwrap()).unwrap();
    decisions(&mut f, &values);
    let mut document = w::Decisions {
        project: OTHER_PROJECT,
        rows: List::from_boxed(Box::new([decision(1, 95), decision(2, 96)])),
        asked: List::with_capacity(0),
        cut: true,
    };
    up(
        &mut f.root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::decisions(&document),
            },
            digest: [0; 32],
        },
    );
    let form = f.root.pages().decided(None, Wall::from_nanos(100)).unwrap();
    assert_eq!(form.showing, 11);
    assert!(form.more);
    let mut pairs = List::uncapped();
    for row in &form.rows {
        pairs.push((row.project, row.number)).unwrap();
    }
    assert_eq!(
        pairs.as_slice(),
        &[
            (f::PROJECT, 5),
            (f::PROJECT, 6),
            (f::PROJECT, 7),
            (f::PROJECT, 8),
            (f::PROJECT, 9),
            (OTHER_PROJECT, 1),
            (OTHER_PROJECT, 2)
        ]
    );
    let mut parts = document;
    parts.cut = false;
    document = parts;
    up(
        &mut f.root,
        Up::FamilyDelivered {
            watch,
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::decisions(&document),
            },
            digest: [0; 32],
        },
    );
    assert!(!f.root.pages().decided(None, Wall::from_nanos(100)).unwrap().more);
}
#[test]
fn showing_counts_past_seven() {
    let mut f = fixture();
    let values = nine_decisions();
    decisions(&mut f, &values);
    assert_eq!(decided_form(&f, 100).unwrap().showing, 9);
    assert_eq!(decided_form(&f, DAY + 1).unwrap().showing, 8);
}
#[test]
fn expires_is_when_the_oldest_stops_showing() {
    let mut f = fixture();
    let values = nine_decisions();
    decisions(&mut f, &values);
    assert_eq!(decided_form(&f, 100).unwrap().expires, Wall::from_nanos(DAY + 1));
    assert_eq!(decided_form(&f, DAY + 1).unwrap().expires, Wall::from_nanos(DAY + 2));
}
#[test]
fn no_form_while_to_begin_shows() {
    let mut f = fixture();
    ready(&mut f);
    let out = decisions(&mut f, &[decision(1, 100)]);
    assert!(decided_form(&f, 100).is_none());
    assert!(task_reads(&out).is_empty());
    let (_, out) = skip(&mut f);
    assert!(decided_form(&f, 100).is_some());
    assert!(task_reads(&out).is_empty());
}
#[test]
fn a_decision_row_uses_its_milestone_fact() {
    const MILESTONE: u64 = 700;
    let mut f = enter_skipped();
    let mut value = decision(1, 10);
    value.facts.as_mut().unwrap().milestone =
        Some(w::ChangeFrom { task: MILESTONE, title: b"Store shape".as_slice().into() });
    decisions(&mut f, &[value]);
    assert_eq!(decided_form(&f, 100).unwrap().rows[0].milestone.as_deref(), Some(b"Store shape".as_slice()));
}

#[test]
fn showing_or_replacing_decisions_sends_no_task_reads() {
    let mut limits = f::limits();
    limits.client.domain.reads = 32;
    let mut bounded = fixture_with_limits(f::chats::me(), &limits);
    assert!(bounded.root.pages().inbox().is_none());
    let mut out = Queue::uncapped();
    let values = nine_decisions();
    crate::step(
        &mut bounded.root,
        &f::env(&limits),
        Event::Client {
            event: jig_client::Event::Up {
                up: Up::FamilyDelivered {
                    watch: bounded.decided,
                    record: crate::tests::decided::record(&values),
                    digest: [0; 32],
                },
            },
        },
        &mut out,
    );
    assert!(task_reads(&out).is_empty(), "bounded Home rows come complete in the document");
    assert_eq!(
        decision_numbers(&bounded.root.pages().decided(Some(f::PROJECT), Wall::from_nanos(100)).unwrap().rows).as_ref(),
        [3, 4, 5, 6, 7, 8, 9]
    );
    let mut f = enter_skipped();
    let many = nine_decisions();
    for rows in [many.as_ref(), &many[1..3], &many[..1]] {
        let out = decisions(&mut f, rows);
        assert!(task_reads(&out).is_empty(), "rows come complete in the document");
        for row in &decided_form(&f, 100).unwrap().rows {
            assert_eq!(row.title.as_deref(), Some(b"A useful task title".as_slice()));
            assert_eq!(row.state, pages::decided::DecisionTask::Live);
        }
    }
}

#[test]
fn a_new_decision_document_gives_the_row_its_ending() {
    use pages::decided::DecisionTask;
    const ENDED_AT: u64 = 30;
    for (done, state) in [
        (false, DecisionTask::Ended(Wall::from_nanos(ENDED_AT))),
        (true, DecisionTask::Done(Wall::from_nanos(ENDED_AT))),
    ] {
        let mut f = enter_skipped();
        let mut row = decision(1, 10);
        decisions(&mut f, &[row.clone()]);
        row.facts.as_mut().unwrap().ended = Some(w::DecidedEnd { at: ENDED_AT, done });
        decisions(&mut f, &[row]);
        assert_eq!(decided_form(&f, 100).unwrap().rows[0].state, state);
    }
}

#[test]
fn a_decision_without_facts_has_no_title_or_ending() {
    let mut f = enter_skipped();
    let mut row = decision(1, 10);
    row.facts = None;
    let out = decisions(&mut f, &[row]);
    let form = decided_form(&f, 100).unwrap();
    assert_eq!(form.rows[0].state, pages::decided::DecisionTask::Unknown);
    assert_eq!(form.rows[0].title, None);
    assert_eq!(form.rows[0].milestone, None);
    assert!(task_reads(&out).is_empty());
}

// A watch admitted by the peer can close on departure, freeing its wire slot.
fn admit_watches(f: &mut Fixture, opening: &Queue<Request>) {
    for request in opening {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, .. } } } =
            request
        {
            up(&mut f.root, Up::Watched { watch: *watch, event: c::WatchEvent::Opened });
        }
    }
}

fn finish_closes(f: &mut Fixture, out: &Queue<Request>) {
    for request in out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
            request
        {
            up(&mut f.root, Up::WatchEnded { watch: *watch, end: c::WatchEnd::Closed });
        }
    }
}

fn nine_decisions() -> Box<[w::Decision]> {
    let mut values = List::with_capacity(9);
    for n in 1..=9 {
        values.push(decision(n, u64::from(n))).unwrap();
    }
    values.into_boxed()
}
fn decision_numbers(rows: &[pages::decided::DecisionLine]) -> Box<[u32]> {
    let mut values = List::uncapped();
    for row in rows {
        values.push(row.number).unwrap();
    }
    values.into_boxed()
}
fn overturn_limits() -> crate::Limits {
    let mut limits = f::limits();
    limits.client.domain.text = 512;
    limits
}
fn overturn_fixture() -> Fixture {
    let mut f = enter_skipped();
    let mut second = decision(2, 0);
    second.question = b"Which retry?".as_slice().into();
    second.took = b"Split it".as_slice().into();
    decisions(&mut f, &[decision(1, 0), second]);
    f
}
fn overturn_act(f: &mut Fixture, number: u32) -> (jig_client::Key, Queue<Request>) {
    let key = jig_client::Key {
        asker: crate::owner::Owner::Pages.asker(),
        number: f.root.pages().serial.checked_add(1).unwrap(),
    };
    let mut out = Queue::uncapped();
    crate::step(
        &mut f.root,
        &f::env(&overturn_limits()),
        Event::Act {
            action: Action::Pages(Act::Decided(pages::decided::Act::Overturn { project: f::PROJECT, number })),
        },
        &mut out,
    );
    (key, out)
}
fn overturn_answer(f: &mut Fixture, key: jig_client::Key, outcome: jig_client::Outcome) -> Queue<Request> {
    let mut out = Queue::uncapped();
    crate::route::told(&mut f.root, &f::env(&overturn_limits()), Told::Answered { key, outcome }, &mut out);
    out
}
fn sent(out: &Queue<Request>) -> Box<[jig_client::Ask]> {
    let mut sends = List::uncapped();
    for request in out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Send { request, .. } } } =
            request
        {
            sends.push(request.clone()).unwrap();
        }
    }
    sends.into_boxed()
}
fn overturn_message(f: &mut Fixture, key: jig_client::Key) -> (jig_client::Key, Queue<Request>) {
    let next = jig_client::Key { asker: key.asker, number: f.root.pages().serial.checked_add(1).unwrap() };
    (next, overturn_answer(f, key, family_answer(w::Outcome::Overturned)))
}
#[test]
fn overturn_sends_the_request_then_the_message() {
    for address in [
        Address::Home { project: f::PROJECT },
        Address::Inbox { filter: crate::address::Filter { project: Some(f::PROJECT), ..crate::address::Filter::ALL } },
        Address::Inbox { filter: crate::address::Filter::ALL },
    ] {
        let mut f = overturn_fixture();
        let out = event(&mut f.root, Event::Went { place: Place::Address(address) });
        finish_closes(&mut f, &out);
        let (key, out) = overturn_act(&mut f, 1);
        assert_eq!(sent(&out).as_ref(), [forge::decided::overturn(f::PROJECT, 1, &f::limits().forge).unwrap()]);
        let (message, out) = overturn_message(&mut f, key);
        assert_eq!(sent(&out).len(), 1);
        assert_ne!(key, message);
        assert!(f.root.pages().overturn_busy());
        assert!(f.root.pages().decided(None, Wall::EPOCH).unwrap().rows[0].overturned);
        overturn_answer(
            &mut f,
            message,
            jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(
                c::DocumentOutcome::Said { task: 1, message: 9 },
            )))),
        );
        assert!(!f.root.pages().overturn_busy());
        assert_eq!(f.root.pages().needs().toast(), Some(&pages::needs::Toasted::Overturned));
    }
}
#[test]
fn the_message_says_question_and_took() {
    let mut f = overturn_fixture();
    let original = decision(1, 0);
    let (key, _) = overturn_act(&mut f, 1);
    decisions(&mut f, &[decision(2, 0)]);
    let (_, out) = overturn_message(&mut f, key);
    assert_eq!(
        sent(&out).as_ref(),
        [jig_client::Ask::Jig(Box::new(c::Ask::Message {
            project: f::PROJECT,
            task: 1,
            words: c::Text::new(
                skein_lib::bytes::concat(&[
                    b"I overturn your decision. ",
                    &original.question,
                    b" You took ",
                    &original.took,
                    b". Ask me again with message, as a question, and wait for my answer.",
                ]),
                512
            )
            .unwrap(),
        }))]
    );
    let question = [b'q'; 400];
    let took = [b't'; 120];
    let mut row =
        w::Decision { question: question.as_slice().into(), took: took.as_slice().into(), goal: None, ..original };
    let words = forge::decided::overturn_words(&row);
    assert_eq!(words.len(), 512);
    c::Text::new(words, 512).expect("maximum overturn fits the deployed message bound");
    let unicode = "é".repeat(200);
    row.question = unicode.as_bytes().into();
    let words = forge::decided::overturn_words(&row);
    assert!(words.len() <= 512);
    assert!(skein_lib::bytes::is_utf8(&words));
    assert!(words.ends_with(&skein_lib::bytes::concat(&[
        &took,
        b". Ask me again with message, as a question, and wait for my answer."
    ])));
}
#[test]
fn overturning_a_titled_repair_quotes_its_question() {
    const GOAL: u64 = 41;
    let words = forge::decided::overturn_words(&w::Decision {
        question: b"Repair 10 tests that broke when handed-work tracking landed?".as_slice().into(),
        took: b"A repair goal".as_slice().into(),
        goal: Some(GOAL),
        ..decision(1, 0)
    });
    assert_eq!(
        words.as_ref(),
        b"I overturn your decision. Repair 10 tests that broke when handed-work tracking landed? You took A repair goal. Cancel task 41 if it is still live; its findings come back to you, and their next repair asks me."
    );
}

#[test]
fn overturning_a_goal_decision_sends_the_cancel_instruction_whole() {
    const GOAL: u64 = u64::MAX;
    const LIMIT: usize = 512;
    const LEAD: &[u8] = b"I overturn your decision. ";
    const BETWEEN: &[u8] = b" You took ";
    const END: &[u8] = b". Cancel task 18446744073709551615 if it is still live; its findings come back to you, and their next repair asks me.";
    const QUESTION: [u8; 400] = [b'q'; 400];
    const TOOK: [u8; 120] = [b't'; 120];
    const QUESTION_ROOM: usize = LIMIT - LEAD.len() - BETWEEN.len() - TOOK.len() - END.len();
    let unicode = "é".repeat(QUESTION.len() / "é".len());
    let unicode_prefix = "é".repeat(QUESTION_ROOM / "é".len());
    for (question, took, prefix) in [
        (b"Which approach?".as_slice(), b"The smaller change".as_slice(), b"Which approach?".as_slice()),
        (QUESTION.as_slice(), TOOK.as_slice(), &QUESTION[..QUESTION_ROOM]),
        (unicode.as_bytes(), TOOK.as_slice(), unicode_prefix.as_bytes()),
    ] {
        let mut f = enter_skipped();
        decisions(
            &mut f,
            &[w::Decision { goal: Some(GOAL), question: question.into(), took: took.into(), ..decision(1, 0) }],
        );
        let (key, _) = overturn_act(&mut f, 1);
        let (_, out) = overturn_message(&mut f, key);
        assert_eq!(
            sent(&out).as_ref(),
            [jig_client::Ask::Jig(Box::new(c::Ask::Message {
                project: f::PROJECT,
                task: 1,
                words: c::Text::new(
                    skein_lib::bytes::concat(&[LEAD, prefix, BETWEEN, took, END]),
                    u32::try_from(LIMIT).unwrap(),
                )
                .unwrap(),
            }))]
        );
    }
}

#[test]
fn a_refused_message_leaves_the_row_and_toasts() {
    let mut f = overturn_fixture();
    let (key, _) = overturn_act(&mut f, 1);
    let (message, _) = overturn_message(&mut f, key);
    overturn_answer(&mut f, message, jig_client::Outcome::NotKept);
    assert!(decided_form(&f, 0).unwrap().rows[0].overturned);
    assert_eq!(f.root.pages().needs().toast(), Some(&pages::needs::Toasted::OverturnEnded));
    assert!(sent(&overturn_act(&mut f, 1).1).is_empty());
}
#[test]
fn a_refused_overturn_sends_no_message() {
    for outcome in [
        family_answer(w::Outcome::OverturnRefused(w::OverturnRefused { reason: w::OverturnRefusal::Already })),
        family_answer(w::Outcome::OverturnRefused(w::OverturnRefused { reason: w::OverturnRefusal::Unknown })),
        family_answer(w::Outcome::Unknown),
        jig_client::Outcome::Unknown,
    ] {
        let mut f = overturn_fixture();
        let (key, _) = overturn_act(&mut f, 1);
        assert!(sent(&overturn_answer(&mut f, key, outcome)).is_empty());
        assert!(!f.root.pages().overturn_busy());
        assert_eq!(f.root.pages().needs().toast(), Some(&pages::needs::Toasted::OverturnAlready));
    }
}
#[test]
fn a_second_act_waits() {
    let mut f = overturn_fixture();
    let (key, _) = overturn_act(&mut f, 1);
    for number in [1, 2] {
        assert!(sent(&overturn_act(&mut f, number).1).is_empty());
    }
    let (message, _) = overturn_message(&mut f, key);
    assert!(sent(&overturn_act(&mut f, 2).1).is_empty());
    overturn_answer(&mut f, message, jig_client::Outcome::NotKept);
    assert_eq!(sent(&overturn_act(&mut f, 2).1).len(), 1);
}
#[test]
fn leaving_home_still_sends_it() {
    let mut f = overturn_fixture();
    let (key, _) = overturn_act(&mut f, 1);
    event(&mut f.root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    assert!(f.root.pages().home().is_none());
    let (message, out) = overturn_message(&mut f, key);
    assert_eq!(sent(&out).len(), 1);
    overturn_answer(&mut f, message, jig_client::Outcome::NotKept);
    assert_eq!(f.root.pages().needs().toast(), Some(&pages::needs::Toasted::OverturnEnded));
}

const PROGRESS_MILESTONE: u64 = 812;
const PROGRESS_ACTIVE: u64 = 845;
const PROGRESS_DONE: u64 = 900;
const PROGRESS_LANDED: u64 = 950;
const PROGRESS_QUEUED: u64 = 951;
const PROGRESS_UNKNOWN: u64 = 999;
const PROGRESS_NEWER: u64 = 952;
const PROGRESS_NEWEST: u64 = 953;
const PROGRESS_TITLES: [&[u8]; 3] = [b"Fix font", b"Fix alignment", b"Fix colour"];
const PROGRESS_WALL: Wall = Wall::from_nanos(Duration::from_secs(8 * 86_400).as_nanos());

fn progress_goal(task: u64, title: &[u8]) -> c::TaskLine {
    let mut line = super::goals::line(task, PROGRESS_WALL);
    line.chip.title = f::chat::document_text(title);
    line
}

fn progress_opening_with_limits(limits: &crate::Limits) -> (Fixture, Queue<Request>, u32) {
    let mut me = f::chats::me();
    let member = me.projects.get_mut(0).unwrap();
    let chat = member.templates.get(0).unwrap().clone();
    let mut goal = chat.clone();
    goal.number = jig_client::shapes::GOAL;
    goal.tracked = Some(1);
    goal.label = goal.label.checked_add(1).unwrap();
    let mut milestone = goal.clone();
    milestone.number = crate::milestones::TEMPLATE;
    milestone.label = milestone.label.checked_add(1).unwrap();
    let label = milestone.label;
    member.templates = List::from_boxed(Box::new([chat, goal, milestone]));
    let (fixture, opened) = opening_fixture(me, limits);
    (fixture, opened, label)
}

fn progress_changes(queued: usize) -> w::ChangesPanel {
    let landed = w::ChangesLanded {
        work: None,
        task: PROGRESS_LANDED,
        title: b"Fix fit".as_slice().into(),
        at: PROGRESS_WALL.as_nanos(),
        commit: [1; 32],
        default_branch: true,
        goal: None,
        chat: None,
        milestone: None,
        signed: List::with_capacity(0),
    };
    let mut changes = List::uncapped();
    for (task, title) in
        [PROGRESS_QUEUED, PROGRESS_NEWER, PROGRESS_NEWEST].into_iter().zip(PROGRESS_TITLES).take(queued)
    {
        changes
            .push(w::ChangesQueued {
                task,
                title: title.into(),
                goal: None,
                chat: None,
                milestone: None,
                ready_since: PROGRESS_WALL.as_nanos(),
                checks_since: None,
            })
            .unwrap();
    }
    let mut attending = List::with_capacity(ONE);
    if queued != 0 {
        attending
            .push(w::ChangesAttending {
                task: PROGRESS_QUEUED,
                title: PROGRESS_TITLES[0].into(),
                since: PROGRESS_WALL.as_nanos(),
                attention: progress_hold(),
            })
            .unwrap();
    }
    w::ChangesPanel {
        project: f::PROJECT,
        landing: b"main".as_slice().into(),
        queues: List::from_boxed(Box::new([w::ChangesQueue {
            batch: List::with_capacity(0),
            waiting: 0,
            home: false,
            way: w::Way::Queue,
            in_flight: None,
            repository: b"owner/repo".as_slice().into(),
            branch: b"main".as_slice().into(),
            red: false,
            changes,
        }])),
        more: 0,
        landed: List::with_capacity(0),
        landed_more: 0,
        landed_default: List::from_boxed(Box::new([landed])),
        landed_default_more: 0,
        landed_signoffs: None,
        catching_up: None,
        attending,
        attending_more: 0,
    }
}

fn progress_hold() -> w::Attention {
    w::Attention::ForgeHeld(w::AttentionForgeHeld { since: PROGRESS_WALL.as_nanos(), hold: w::Hold::Repairs })
}

fn deliver_progress_changes(fixture: &mut Fixture, opening: &Queue<Request>, panel: &w::ChangesPanel) {
    let watch = opened(opening, &forge::changes::watch(f::PROJECT, &f::limits().forge).unwrap()).unwrap();
    let bytes = wire::changes_panel(panel);
    let digest = skein_lib::sha256::digest(&bytes);
    up(
        &mut fixture.root,
        Up::FamilyDelivered {
            watch,
            digest,
            record: jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
        },
    );
}

fn deliver_progress_lists(
    fixture: &mut Fixture,
    opening: &Queue<Request>,
    milestone_label: u32,
    goals: bool,
    chat: Option<&c::TaskLine>,
) {
    let mut milestone = progress_goal(PROGRESS_MILESTONE, b"Preferences");
    let child = progress_goal(813, b"Preferences layout");
    let totals = w::MilestoneTotals {
        task: PROGRESS_MILESTONE,
        done: 3,
        failed: 0,
        closed: 1,
        live: 2,
        ended: None,
        last_landing: None,
        spent: 0,
        reds: 0,
    };
    milestone.parts =
        List::from_boxed(Box::new([temper_fixtures::milestones::part(None, totals, &[(child, None)], 1)]));
    let mut done = progress_goal(PROGRESS_DONE, b"Sign-in flow");
    done.chip.phase = c::Phase::Ended;
    done.chip.details.phase = c::ChipPhase::Ended;
    temper_fixtures::client_documents::way_root(&mut done, b"goal");
    done.chip.details.details.ending = Some(c::ChipEnding::Done(f::chat::change_value(b"Landed into main.")));
    let mut active = progress_goal(PROGRESS_ACTIVE, b"Settings links");
    active.delegates_done = 1;
    active.delegates_total = 3;
    active.parts = List::from_boxed(Box::new([temper_fixtures::client_documents::goal_part_with_closing(
        None,
        None,
        true,
        None,
        w::GoalClosing::Landing,
    )]));
    for request in opening {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
            match down {
                Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. }
                    if query.phase.is_none() =>
                {
                    let rows = if let Some(chat) = chat
                        && query.parts.get(0) == Some(&temper_client_domain_forge::parts::asks(wire::CHAT_PART))
                    {
                        List::from_boxed(Box::new([chat.clone()]))
                    } else if !goals || query.tracked != Some(true) {
                        List::with_capacity(0)
                    } else if query.label == Some(milestone_label) {
                        List::from_boxed(Box::new([milestone.clone()]))
                    } else {
                        List::from_boxed(Box::new([active.clone()]))
                    };
                    deliver(
                        &mut fixture.root,
                        *watch,
                        c::Delivery::Tasks(Box::new(c::Tasks { live_tail: None, ended_mark: 0, rows, more: false })),
                    );
                }
                Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, .. }) } => {
                    let ended = if goals && query.tracked == Some(true) && query.label != Some(milestone_label) {
                        c::EndedGroup::Rows {
                            rows: List::from_boxed(Box::new([done.clone()])),
                            after: None,
                            cut: false,
                        }
                    } else {
                        c::EndedGroup::None
                    };
                    up(
                        &mut fixture.root,
                        Up::ReadDone {
                            read: *read,
                            result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(c::TaskPage {
                                ended_mark: 0,
                                live: List::with_capacity(0),
                                live_after: None,
                                ended,
                            })))),
                        },
                    );
                }
                Down::Open { .. }
                | Down::Read { .. }
                | Down::Continue { .. }
                | Down::Close { .. }
                | Down::Save { .. }
                | Down::Erase { .. }
                | Down::Send { .. } => {}
            }
        }
    }
    deliver_needs(fixture, List::with_capacity(0), 0);
}

fn progress_project(queued: usize, goals: bool) -> Fixture {
    let (mut fixture, opening, milestone_label) = work_opening();
    let panel = progress_changes(queued);
    deliver_progress_lists(&mut fixture, &opening, milestone_label, goals, None);
    deliver_progress_changes(&mut fixture, &opening, &panel);
    let roots = progress_roots(&panel, goals);
    work_list_at(&mut fixture, task_list_watch(&opening, wire::WORK_PART), Time::ZERO, roots.as_slice());
    fixture
}

fn progress_roots(panel: &w::ChangesPanel, goals: bool) -> List<c::TaskLine> {
    let mut roots = List::uncapped();
    if goals {
        let mut milestone = progress_goal(PROGRESS_MILESTONE, b"Preferences");
        temper_fixtures::client_documents::way_root(&mut milestone, b"gather");
        roots.push(milestone).unwrap();
        let mut active = progress_goal(PROGRESS_ACTIVE, b"Settings links");
        work_goal(&mut active, w::GoalClosing::None, None);
        active.ordinary_delegates = c::OrdinaryDelegates { done: 1, running: 1, waiting: 1, total: 3 };
        roots.push(active).unwrap();
    }
    for queue in &panel.queues {
        for change in &queue.changes {
            let mut line = progress_goal(change.task, &change.title);
            temper_fixtures::client_documents::way_root(&mut line, b"change");
            line.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
            roots.push(line).unwrap();
        }
    }
    roots
}

fn progress_status(fixture: &mut Fixture, brief: Option<u64>, writing: bool) {
    let mut status = f::status::document(5, 5, brief);
    status.writing = writing;
    status_document(fixture, &status);
}

fn progress_at(fixture: &Fixture, project: u32, now: Wall) -> home::Progress {
    let facts = home::facts(&fixture.root, project, now);
    home::progress(&fixture.root, project, now, &facts)
}

#[test]
fn progress_waits_for_in_flight_to_be_placed() {
    let (mut fixture, opening, _) = work_opening();
    deliver_progress_changes(&mut fixture, &opening, &progress_changes(1));
    progress_status(&mut fixture, Some(5), true);
    assert_eq!(progress_at(&fixture, f::PROJECT, PROGRESS_WALL), home::Progress::Unknown);
}

#[test]
fn progress_knows_when_nothing_is_in_flight() {
    let fixture = progress_project(0, false);
    assert_eq!(progress_at(&fixture, f::PROJECT, PROGRESS_WALL), home::Progress::Nothing);
}

#[test]
fn progress_pieces_keep_work_order_and_facts_without_status() {
    for (queued, goals, expected) in [
        (1, false, &[PROGRESS_QUEUED][..]),
        (2, true, &[PROGRESS_QUEUED, PROGRESS_NEWER, PROGRESS_ACTIVE, PROGRESS_MILESTONE][..]),
    ] {
        let mut fixture = progress_project(queued, goals);
        for writing in [false, true] {
            if writing {
                progress_status(&mut fixture, None, true);
            }
            let state = progress_at(&fixture, f::PROJECT, PROGRESS_WALL);
            let home::Progress::Pieces { rows, more } = state else { panic!("expected pieces: {state:?}") };
            let flight = pages::work::flight(&fixture.root, f::PROJECT).unwrap();
            assert_eq!(rows, flight.pieces);
            assert_eq!(more, 0);
            assert_eq!(usize::try_from(rows.len()).unwrap(), expected.len());
            for (row, task) in rows.iter().zip(expected) {
                assert_eq!(row.task, *task);
            }
        }
    }
}

#[test]
fn progress_resolves_the_root_named_by_a_landing() {
    const LANDED_WAY: u64 = 915;
    const LANDED_WAY_TITLE: &[u8] = b"Appearance";
    let (mut fixture, opening, label) = work_opening();
    let mut panel = progress_changes(3);
    let landing = panel.landed_default.get_mut(0).unwrap();
    landing.work = Some(w::WorkLanding {
        piece: w::ChangeFrom { task: LANDED_WAY, title: LANDED_WAY_TITLE.into() },
        inside: None,
    });
    deliver_progress_lists(&mut fixture, &opening, label, true, None);
    deliver_progress_changes(&mut fixture, &opening, &panel);
    let roots = progress_roots(&panel, true);
    work_list_at(&mut fixture, task_list_watch(&opening, wire::WORK_PART), Time::ZERO, roots.as_slice());
    set_progress_purposes(&mut fixture, &[progress_purpose(b"Larger type", &[LANDED_WAY])]);

    let rows = purpose_rows(&fixture, PROGRESS_WALL);
    let purpose = rows.get(0).unwrap();
    let [home::ProgressPiece::Ended(piece)] = purpose.pieces.as_slice() else { panic!("one ended piece") };
    assert_eq!(
        (piece.task, piece.title.as_ref(), piece.outcome),
        (LANDED_WAY, LANDED_WAY_TITLE, pages::work::Outcome::Landed)
    );
    assert_eq!(purpose.shares, home::ProgressShares { done: 1, underway: 0, total: 1 });
}

#[test]
fn progress_past_four_waits_for_status() {
    let fixture = progress_project(3, true);
    assert_eq!(progress_at(&fixture, f::PROJECT, PROGRESS_WALL), home::Progress::Unknown);
}

#[test]
fn progress_without_purposes_keeps_three_pieces_and_the_rest() {
    let mut fixture = progress_project(3, true);
    for brief in [None, Some(5)] {
        progress_status(&mut fixture, brief, false);
        let state = progress_at(&fixture, f::PROJECT, PROGRESS_WALL);
        let home::Progress::Pieces { rows, more } = state else { panic!("expected pieces: {state:?}") };
        assert_eq!(more, 2);
        assert_eq!(rows.len(), 3);
        for (row, title) in rows.iter().zip([PROGRESS_TITLES[0], PROGRESS_TITLES[2], PROGRESS_TITLES[1]]) {
            assert_eq!(row.title.as_ref(), title);
        }
    }
}

#[test]
fn progress_waits_for_purposes_while_a_brief_is_written() {
    let mut fixture = progress_project(3, true);
    for brief in [None, Some(5)] {
        progress_status(&mut fixture, brief, true);
        assert_eq!(progress_at(&fixture, f::PROJECT, PROGRESS_WALL), home::Progress::BeingGrouped);
    }
}

#[test]
fn progress_starts_grouping_before_refresh_status_arrives() {
    let mut fixture = progress_project(3, true);
    let mut status = f::status::document(6, 4, Some(5));
    status.previous = Some(100);
    status.brief.as_mut().unwrap().at = 120;
    status.read = Some(150);
    status.read_main = 5;
    status_document(&mut fixture, &status);
    choose(&mut fixture, 170, home::Act::Choose(home::Mode::Brief));
    choose(&mut fixture, 170, home::Act::Refresh);
    assert_eq!(progress_at(&fixture, f::PROJECT, PROGRESS_WALL), home::Progress::BeingGrouped);
}

fn progress_purpose(name: &[u8], pieces: &[u64]) -> w::StatusPurpose {
    w::StatusPurpose { name: name.into(), pieces: List::from_boxed(pieces.into()) }
}

fn set_progress_purposes(fixture: &mut Fixture, purposes: &[w::StatusPurpose]) {
    let mut status = f::status::document(5, 5, Some(5));
    status.previous = Some(101);
    status.brief.as_mut().unwrap().purposes = List::from_boxed(purposes.into());
    status_document(fixture, &status);
}

fn purpose_rows(fixture: &Fixture, at: Wall) -> List<home::ProgressPurpose> {
    let made = progress_at(fixture, f::PROJECT, at);
    let home::Progress::Purposes { rows, .. } = made else { panic!("expected purposes: {made:?}") };
    rows
}

#[test]
fn progress_counts_only_work_pieces_read_for_this_project() {
    let mut fixture = progress_project(3, true);
    set_progress_purposes(
        &mut fixture,
        &[
            progress_purpose(
                b"Settings page",
                &[PROGRESS_MILESTONE, PROGRESS_UNKNOWN, PROGRESS_ACTIVE, PROGRESS_ACTIVE],
            ),
            progress_purpose(b"Sign-in", &[PROGRESS_DONE]),
            progress_purpose(b"Fixes", &[PROGRESS_LANDED, PROGRESS_QUEUED]),
            progress_purpose(b"No pieces", &[PROGRESS_UNKNOWN]),
        ],
    );
    let rows = purpose_rows(&fixture, PROGRESS_WALL);
    for (purpose, (names, shares)) in rows.iter().zip([
        (&[b"Preferences".as_slice(), b"Settings links"][..], home::ProgressShares { done: 3, underway: 2, total: 6 }),
        (&[b"Sign-in flow".as_slice()][..], home::ProgressShares { done: 1, underway: 0, total: 1 }),
        (&[b"Fix fit".as_slice(), b"Fix font"][..], home::ProgressShares { done: 1, underway: 1, total: 2 }),
        (&[][..], home::ProgressShares { done: 0, underway: 0, total: 0 }),
    ]) {
        assert_eq!(usize::try_from(purpose.pieces.len()).unwrap(), names.len());
        for (piece, title) in purpose.pieces.iter().zip(names) {
            assert_eq!(piece.title(), *title);
        }
        assert_eq!(purpose.shares, shares);
    }
    assert_eq!(rows.len(), 4);
    assert_eq!(progress_at(&fixture, OTHER_PROJECT, PROGRESS_WALL), home::Progress::Unknown);
}

#[test]
fn purpose_state_precedes_moving_without_reordering_the_tally() {
    use WorkState::{Landing, Moving, NeedsYou, Waiting};
    use home::{ProgressShares, PurposeState::InFlight, PurposeTally};
    use pages::work::Outcome;
    const READY: u64 = 846;
    const WAITING: u64 = 847;
    const ASKED: u64 = 848;
    let (mut fixture, opening, label) = work_opening();
    let panel = progress_changes(0);
    deliver_progress_lists(&mut fixture, &opening, label, true, None);
    deliver_progress_changes(&mut fixture, &opening, &panel);
    let mut roots = progress_roots(&panel, true);
    let mut ready = progress_goal(READY, b"Search");
    let mut waiting = progress_goal(WAITING, b"Filters");
    let mut asked = progress_goal(ASKED, b"Export");
    for (line, closing) in [
        (&mut ready, w::GoalClosing::Landing),
        (&mut waiting, w::GoalClosing::None),
        (&mut asked, w::GoalClosing::None),
    ] {
        work_goal(line, closing, None);
        line.label = label.checked_sub(1).unwrap();
    }
    waiting.chip.phase = c::Phase::Waiting;
    waiting.chip.details.phase =
        c::ChipPhase::Waiting { dependencies: List::from_boxed(Box::new([READY])), more: false, holds: false };
    for line in [ready, waiting, asked] {
        roots.push(line).unwrap();
    }
    work_list_at(&mut fixture, task_list_watch(&opening, wire::WORK_PART), Time::ZERO, roots.as_slice());
    let need =
        f::inbox_entry(c::ObjectKey::Question { task: ASKED, message: 1 }, c::InboxGroup::Questions, f::PROJECT, 0);
    deliver_needs(&mut fixture, List::from_boxed(Box::new([need])), ONE);
    set_progress_purposes(
        &mut fixture,
        &[
            progress_purpose(b"Settings page", &[PROGRESS_DONE, PROGRESS_ACTIVE, READY]),
            progress_purpose(b"Filtering", &[PROGRESS_ACTIVE, WAITING]),
            progress_purpose(b"Sign-in", &[PROGRESS_DONE]),
            progress_purpose(b"Export", &[WAITING, READY, ASKED]),
        ],
    );
    let rows = purpose_rows(&fixture, PROGRESS_WALL);
    assert_eq!(rows.len(), 4);
    for (row, (shares, state, tally)) in rows.iter().zip([
        (
            ProgressShares { done: 1, underway: 2, total: 3 },
            InFlight(Landing),
            &[
                PurposeTally::InFlight(Landing, ONE),
                PurposeTally::InFlight(Moving, ONE),
                PurposeTally::Ended(Outcome::Landed, ONE),
            ][..],
        ),
        (
            ProgressShares { done: 0, underway: 1, total: 2 },
            InFlight(Waiting),
            &[PurposeTally::InFlight(Moving, ONE), PurposeTally::InFlight(Waiting, ONE)][..],
        ),
        (
            ProgressShares { done: 1, underway: 0, total: 1 },
            home::PurposeState::Landed,
            &[PurposeTally::Ended(Outcome::Landed, ONE)][..],
        ),
        (
            ProgressShares { done: 0, underway: 2, total: 3 },
            InFlight(NeedsYou),
            &[
                PurposeTally::InFlight(NeedsYou, ONE),
                PurposeTally::InFlight(Landing, ONE),
                PurposeTally::InFlight(Waiting, ONE),
            ][..],
        ),
    ]) {
        assert_eq!(row.shares, shares);
        assert_eq!(row.state, Some(state));
        assert_eq!(row.tally.as_slice(), tally);
    }
}

#[test]
fn progress_drops_landings_outside_works_recent_window() {
    let mut fixture = progress_project(3, true);
    set_progress_purposes(&mut fixture, &[progress_purpose(b"Fixes", &[PROGRESS_LANDED, PROGRESS_QUEUED])]);
    // The fixture's landing is at a UTC hour boundary; the 24th following hour excludes it.
    let old = Wall::from_nanos(PROGRESS_WALL.as_nanos() + Duration::from_secs(86_400).as_nanos());
    let rows = purpose_rows(&fixture, old);
    assert_eq!(rows.get(0).unwrap().shares, home::ProgressShares { done: 0, underway: 1, total: 1 });
}

#[test]
fn named_dashboard_entries_keep_their_mode_when_an_unread_brief_arrives() {
    use home::{Mode, Status};
    let mut me = super::me_named(b"fabrig");
    me.projects.get_mut(0).unwrap().project = f::PROJECT;
    let href = crate::address::print_dashboard(f::PROJECT, Some(&me)).unwrap();
    let address = Address::Home { project: f::PROJECT };
    let subject = forge::status::watch(f::PROJECT, &f::limits().forge).unwrap();
    let read = forge::status::ask_act(f::PROJECT, w::LookAct::Read, &f::limits().forge).unwrap();
    let status = crate::tests::fixtures::status::document(6, 3, Some(6));
    for (path, expected) in [
        (b"/Fabrig?view=dashboard&show=drafts".as_slice(), Mode::Dashboard),
        (href.as_ref(), Mode::Dashboard),
        (b"/Fabrig", Mode::Brief),
        (b"/nonmember?view=dashboard", Mode::Brief),
        (b"/stale/work", Mode::Brief),
    ] {
        for (waiting, returning) in [(true, false), (false, false), (false, true)] {
            let mut root = crate::unlinked(&f::limits(), f::SEED);
            let watch = f::start(&mut root, List::uncapped());
            if !waiting {
                deliver(&mut root, watch, c::Delivery::Me(Box::new(me.clone())));
            }
            let place = crate::address::parse(path);
            let mut out = event(&mut root, if returning { Event::Returned { place } } else { Event::Went { place } });
            if waiting {
                assert!(root.pages().root_pending());
                assert_eq!(opened(&out, &subject), None, "no project opens before me");
                for request in &out {
                    if let Request::Show { .. } = request {
                        panic!("a name must wait for me");
                    }
                }
                out = deliver(&mut root, watch, c::Delivery::Me(Box::new(me.clone())));
            }
            assert_eq!(root.pages().address(), &address);
            super::assert_replacement(&out, address.clone());
            assert_eq!(
                crate::address::print(&address, root.pages().me(root.client())).as_deref(),
                Some(b"/fabrig".as_slice())
            );
            assert_eq!(home::facts(&root, f::PROJECT, Wall::EPOCH).mode, expected, "before status: {path:?}");
            let watch = opened(&out, &subject).expect("Home opens status");
            let delivered =
                up(&mut root, Up::FamilyDelivered { watch, record: f::status::record(&status), digest: [0; 32] });
            let facts = home::facts(&root, f::PROJECT, Wall::EPOCH);
            assert_eq!(facts.mode, expected, "after status: {path:?}");
            let Status::Shown(shown) = facts.status else { panic!("the first status was delivered") };
            assert_eq!(shown.read, None, "entering does not mark the brief read");
            for queue in [&out, &delivered] {
                for request in queue {
                    if let Request::Unlinked {
                        request: jig_client::UnlinkedRequest::Down { down: Down::Send { request, .. } },
                    } = request
                    {
                        assert_ne!(request, &read, "an entry cannot send Looked(Read)");
                    }
                }
            }
        }
    }
}

#[test]
fn home_mode_is_taken_on_the_first_status_of_each_entry() {
    use home::Mode::{Brief, Dashboard};
    let mode = |f: &Fixture| home::facts(&f.root, f::PROJECT, Wall::EPOCH).mode;
    for (previous, read, main, writing, expected) in [
        (100, Some(150), 6, false, Dashboard),
        (100, None, 6, false, Brief),
        (100, Some(90), 6, false, Brief),
        (200, Some(150), 5, false, Dashboard),
        (200, Some(150), 6, false, Brief),
        (200, Some(150), 5, true, Brief),
    ] {
        let mut f = enter_skipped();
        assert_eq!(mode(&f), Brief);
        let mut status = crate::tests::fixtures::status::document(main, 5, None);
        status.previous = Some(previous);
        status.read = read;
        status.writing = writing;
        status_document(&mut f, &status);
        assert_eq!(mode(&f), expected, "first: {previous}, {read:?}, {main}, {writing}");
        status.read = if expected == Brief { Some(250) } else { None };
        status.main = 7;
        status_document(&mut f, &status);
        assert_eq!(mode(&f), expected, "later deliveries do not set mode");

        event(&mut f.root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
        let out = go(&mut f.root, f::PROJECT);
        f.status = opened(&out, &forge::status::watch(f::PROJECT, &f::limits().forge).unwrap()).unwrap();
        assert_eq!(mode(&f), Brief);
        status_document(&mut f, &status);
        assert_eq!(mode(&f), if expected == Brief { Dashboard } else { Brief }, "new entry takes the new mark");
        for end in [c::WatchEnd::SubjectEnded, c::WatchEnd::NotAllowed] {
            up(&mut f.root, Up::WatchEnded { watch: f.status, end });
            assert_eq!(mode(&f), Brief);
        }
    }
}

fn refresh_status() -> w::ProjectStatus {
    let mut status = f::status::document(6, 3, Some(5));
    status.previous = Some(100);
    status.brief.as_mut().unwrap().at = 120;
    status
}

#[test]
fn a_status_agent_off_delivery_takes_dashboard_for_the_entry() {
    use home::{
        Act::Choose,
        Mode::{Brief, Dashboard},
        Status,
    };
    let facts = |f: &Fixture| home::facts(&f.root, f::PROJECT, Wall::EPOCH);
    let mut status = refresh_status();
    status.status_agent = false;
    let mut f = fixture();
    assert_eq!(facts(&f).mode, Brief);
    status_document(&mut f, &status);
    one_look(&settle_skipped(&mut f));
    assert_eq!(facts(&f).mode, Dashboard, "off overrides an unread brief");
    assert!(facts(&f).brief().is_none());

    let mut f = enter_skipped();
    status.status_agent = true;
    status.read = Some(150);
    status_document(&mut f, &status);
    assert_eq!(facts(&f).mode, Dashboard);
    status.status_agent = false;
    status_document(&mut f, &status);
    assert_eq!(facts(&f).mode, Dashboard);
    status.status_agent = true;
    status.previous = Some(200);
    status_document(&mut f, &status);
    assert_eq!(facts(&f).mode, Dashboard, "back on does not take a new mode");
    let Status::Shown(shown) = facts(&f).status else { panic!("status shown") };
    assert_eq!((shown.previous, shown.read, &shown.brief), (Some(100), Some(150), &status.brief));

    event(&mut f.root, Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) });
    let out = go(&mut f.root, f::PROJECT);
    f.status = opened(&out, &forge::status::watch(f::PROJECT, &f::limits().forge).unwrap()).unwrap();
    status_document(&mut f, &status);
    assert_eq!(facts(&f).mode, Brief, "the next entry takes its mode by the new sitting");

    status_act(&mut f, 210, Choose(Dashboard), w::LookAct::Read);
    assert!(choose(&mut f, 220, Choose(Brief)).is_empty());
    assert_eq!(facts(&f).mode, Brief);
    status.status_agent = false;
    status_document(&mut f, &status);
    assert_eq!(facts(&f).mode, Dashboard, "off overrides an explicit Brief press");
}

fn choose(f: &mut Fixture, wall: u64, act: home::Act) -> Queue<Request> {
    let mut out = Queue::uncapped();
    let mut env = f::env(&f::limits());
    env.wall = Wall::from_nanos(wall);
    crate::step(&mut f.root, &env, Event::Act { action: Action::Pages(Act::Home(act)) }, &mut out);
    out
}

fn status_act(f: &mut Fixture, wall: u64, act: home::Act, expected: w::LookAct) -> Token {
    let out = choose(f, wall, act);
    let mut sent = out.iter();
    let Some(Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Save { .. } } }) =
        sent.next()
    else {
        panic!("the act is kept on its own route")
    };
    let Request::Unlinked {
        request:
            jig_client::UnlinkedRequest::Down {
                down: Down::Send { attempt, request: jig_client::Ask::Family { scope, record }, .. },
            },
    } = sent.next().expect("own route for status act")
    else {
        panic!("expected a send: {out:?}")
    };
    assert!(sent.next().is_none(), "acts send no page reads: {out:?}");
    assert_eq!(*scope, c::Scope::Project(f::PROJECT));
    assert_eq!(record.family, temper_client_protocol_wire::FORGE);
    assert_eq!(
        temper_client_protocol_wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request,
        w::Request::Looked(w::Looked { project: f::PROJECT, act: expected }),
    );
    *attempt
}

#[test]
fn home_read_and_refresh_are_optimistic_on_separate_look_routes() {
    use home::{
        Act::{Choose, Refresh},
        Mode::{Brief, Dashboard},
        Status,
    };
    let mut f = enter_skipped();
    let mut status = refresh_status();
    status_document(&mut f, &status);
    let first = status_act(&mut f, 150, Choose(Dashboard), w::LookAct::Read);
    let second = status_act(&mut f, 160, Choose(Dashboard), w::LookAct::Read);
    assert_ne!(first, second);
    let facts = |f: &Fixture| home::facts(&f.root, f::PROJECT, Wall::EPOCH);
    let Status::Shown(shown) = facts(&f).status else { panic!("status shown") };
    assert_eq!((shown.read, shown.read_main), (Some(160), 6));
    assert_eq!(facts(&f).mode, Dashboard);
    status.main = 7;
    status.previous = Some(140);
    status.seen_main = 5;
    status.read = Some(150);
    status.read_main = 5;
    status_document(&mut f, &status);
    let Status::Shown(shown) = facts(&f).status else { panic!("status shown") };
    assert_eq!((shown.read, shown.read_main, shown.previous, shown.seen_main), (Some(160), 6, Some(100), 3));
    status.read = Some(160);
    status.read_main = 7;
    status_document(&mut f, &status);
    let Status::Shown(shown) = facts(&f).status else { panic!("status shown") };
    assert_eq!((shown.read, shown.read_main), (Some(160), 7));
    assert!(choose(&mut f, 170, Choose(Brief)).is_empty());
    let refreshed = status_act(&mut f, 170, Refresh, w::LookAct::Refresh);
    assert_ne!(refreshed, second);
    let refreshed = facts(&f);
    assert_eq!(refreshed.mode, Brief);
    assert!(refreshed.brief().is_none());
    assert_eq!(refreshed.refreshing_from, Some(120));
    let Status::Shown(shown) = refreshed.status else { panic!("status shown") };
    assert_eq!((shown.previous, shown.seen_main, shown.seen), (Some(160), 7, status.seen));
    status_document(&mut f, &status);
    assert!(facts(&f).brief().is_none());
    let brief = status.brief.as_mut().unwrap();
    brief.at = 180;
    brief.main = 7;
    status_document(&mut f, &status);
    assert_eq!(facts(&f).brief().unwrap().at, 180);
    assert!(facts(&f).refreshing_from.is_none());
}

#[test]
fn status_agent_off_discards_the_taken_refresh_and_drops_stale_acts() {
    use home::{
        Act::{Choose, Refresh},
        Mode::{Brief, Dashboard},
        Status,
    };
    let (mut f, opening) = enter_skipped_with_look();
    one_look(&opening);
    let mut status = refresh_status();
    status.read = Some(150);
    status.read_main = 5;
    status_document(&mut f, &status);
    choose(&mut f, 160, Choose(Brief));
    status_act(&mut f, 160, Refresh, w::LookAct::Refresh);
    let facts = |f: &Fixture| home::facts(&f.root, f::PROJECT, Wall::EPOCH);
    assert_eq!(facts(&f).refreshing_from, Some(120));

    status.status_agent = false;
    status.previous = status.read;
    status.seen_main = status.read_main;
    status.seen = 20;
    status_document(&mut f, &status);
    let off = facts(&f);
    assert_eq!(off.mode, Dashboard);
    assert_eq!(off.refreshing_from, None);
    let Status::Shown(shown) = &off.status else { panic!("status shown") };
    assert_eq!((shown.previous, shown.seen_main, shown.seen), (Some(100), 3, 3));
    let serial = f.root.pages().serial;
    for act in [Choose(Brief), Choose(Dashboard), Refresh] {
        assert!(choose(&mut f, 170, act).is_empty(), "{act:?} is inert");
        assert_eq!(f.root.pages().serial, serial);
        assert_eq!(facts(&f), off);
    }
}

use home::dashboard::WorkState;

fn work_opening() -> (Fixture, Queue<Request>, u32) {
    let mut limits = f::limits();
    // Leave room for Home Progress's ended lists while the opening fixture holds its other reads unanswered.
    limits.client.domain.reads = 12;
    let (mut f, opening, label) = progress_opening_with_limits(&limits);
    let ways = project_ways::watch(f::PROJECT, &limits.forge);
    let mut name = None;
    for request in &opening {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { watch, subject, .. } },
        } = request
            && Some(subject) == ways.as_ref()
        {
            name = Some(*watch);
        }
    }
    up(
        &mut f.root,
        Up::FamilyDelivered {
            watch: name.expect("Home's project ways watch"),
            record: jig_client::Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::ways_panel(&temper_fixtures::client_documents::offered_ways(
                    f::PROJECT,
                    &[b"goal", b"gather", b"change"],
                )),
            },
            digest: [0; 32],
        },
    );
    (f, opening, label)
}

fn task_list_watch(opening: &Queue<Request>, part: u32) -> Token {
    for request in opening {
        if let Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Tasks { query, .. }), .. },
                },
        } = request
            && query.parts.get(0) == Some(&temper_client_domain_forge::parts::asks(part))
        {
            return *watch;
        }
    }
    panic!("Home did not open list part {part}");
}

fn work_watch_at(f: &mut Fixture, watch: Token, now: Time, event: c::WatchEvent) -> Queue<Request> {
    event_at(&mut f.root, now, Event::Client { event: jig_client::Event::Up { up: Up::Watched { watch, event } } })
}

fn work_list_at(f: &mut Fixture, watch: Token, now: Time, rows: &[c::TaskLine]) {
    let tasks = c::Tasks { live_tail: None, ended_mark: 0, rows: List::from_boxed(rows.into()), more: false };
    let out = work_watch_at(f, watch, now, c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(tasks))));
    assert!(out.is_empty(), "a list replacement asks nothing else: {out:?}");
}

#[expect(clippy::disallowed_methods, reason = "the fixture compares positive states in display order")]
fn check_work_tile(fixture: &Fixture, count: u32, states: &[(WorkState, u32)], reds: u32) {
    let flight = pages::work::flight(&fixture.root, f::PROJECT).expect("complete Work flight");
    assert!(flight.usable);
    let tile = tile_facts(fixture, PROGRESS_WALL).work.unwrap().expect("usable Work sources");
    assert_eq!(tile.count, flight.pieces.len(), "the tile counts Work lines, not source rows");
    assert_eq!(tile.count, count);
    assert_eq!(
        tile.rows.iter().filter(|row| row.count > 0).map(|row| (row.state, row.count)).collect::<Box<[_]>>().as_ref(),
        states,
    );
    assert_eq!(tile.reds.map_or(0, |row| row.count), reds);
}

fn check_work_piece(fixture: &Fixture, task: u64, state: WorkState, reds: u32) {
    let flight = pages::work::flight(&fixture.root, f::PROJECT).unwrap();
    for piece in &flight.pieces {
        if piece.task == task {
            assert_eq!(piece.reds_owed, reds, "task {task}");
            assert_eq!(piece.state, state, "task {task}");
            return;
        }
    }
    unreachable!("no piece for task {task}");
}

const REDS_OWED: u32 = 2; // Two findings blamed on one piece of work.

fn work_goal(line: &mut c::TaskLine, closing: w::GoalClosing, attention: Option<w::Attention>) {
    work_goal_with_reds(line, closing, attention, 0);
}

fn work_goal_with_reds(line: &mut c::TaskLine, closing: w::GoalClosing, attention: Option<w::Attention>, reds: u32) {
    temper_fixtures::client_documents::way_root(line, b"goal");
    set_work_part(line, closing, attention, None, reds);
}

fn set_work_part(
    line: &mut c::TaskLine,
    closing: w::GoalClosing,
    attention: Option<w::Attention>,
    live_tasks: Option<w::MilestoneLiveGoals>,
    reds_owed: u32,
) {
    use w::Record;
    line.parts = List::from_boxed(Box::new([c::RowPart::Value(jig_client::Family {
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        bytes: w::WorkPart { source_chat: None, attention, reds_owed, closing, live_tasks, waiting_tasks: 0 }
            .encode(&w::CEILINGS)
            .unwrap(),
    })]));
}

fn held_part(task: u64, category: jig_client_protocol_wire::HoldCategory) -> w::Attention {
    use jig_client_protocol_wire::{CEILINGS, Record as _};
    w::Attention::Held(w::AttentionHeld {
        task,
        since: PROGRESS_WALL.as_nanos(),
        hold: category.encode(&CEILINGS).unwrap(),
    })
}

fn hold_goal(goal: &mut c::TaskLine, reason: c::HoldCategory) {
    let task = goal.chip.task;
    let mut held = f::chat::paused_task();
    let mut detail = held.chip.details.details.hold.take().unwrap();
    let placed = detail.placed.as_mut().unwrap();
    placed.scope = c::HoldScope::Subtree { task };
    placed.number = TILE_WORK;
    detail.reason = reason;
    detail.revision = 1;
    goal.chip.details.details.hold = Some(detail);
    goal.chip.phase = c::Phase::Held;
    goal.chip.details.phase = c::ChipPhase::Held { reason, revision: 1 };
}

#[test]
fn dashboard_work_counts_the_same_way_roots_as_work() {
    use WorkState::{Failed, Landing, Moving, Repairing, Waiting};
    use temper_fixtures::client_documents::way_root;
    let (mut f, opening, label) = work_opening();
    deliver_progress_lists(&mut f, &opening, label, false, None);
    // A conversation with recipes and a nested member are not Work lines.
    let mut chat = super::chats::chat_line();
    way_root(&mut chat, b"chat");
    chat.flags.conversation = true;
    let mut member = progress_goal(PROGRESS_DONE, b"Preferences layout");
    way_root(&mut member, b"gather");
    member.work = PROGRESS_MILESTONE;
    let mut lone = progress_goal(PROGRESS_ACTIVE, b"Settings links");
    way_root(&mut lone, b"goal");
    lone.chip.phase = c::Phase::Waiting;
    lone.chip.details.phase = c::ChipPhase::Waiting { dependencies: List::uncapped(), more: false, holds: true };
    let mut change = progress_goal(PROGRESS_QUEUED, b"Fix links");
    way_root(&mut change, b"change");
    change.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
    change.ordinary_delegates = c::OrdinaryDelegates { done: 0, running: ONE, waiting: 0, total: ONE };
    let mut panel = progress_changes(1);
    panel.attending.clear();
    deliver_progress_changes(&mut f, &opening, &panel);

    let roots = task_list_watch(&opening, wire::WORK_PART);
    let mut gathering = progress_goal(PROGRESS_MILESTONE, b"Preferences");
    way_root(&mut gathering, b"gather");
    for (state, expected, attention, summary) in [
        (
            Failed,
            &[(Failed, 1), (Landing, 1), (Waiting, 1)][..],
            Some(w::Attention::Failed(w::AttentionFailed { at: None })),
            Some(w::MilestoneLiveGoals::Landing),
        ),
        (
            Repairing,
            &[(Repairing, 1), (Landing, 1), (Waiting, 1)][..],
            Some(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci })),
            Some(w::MilestoneLiveGoals::Landing),
        ),
        (Landing, &[(Landing, 2), (Waiting, 1)][..], None, Some(w::MilestoneLiveGoals::Landing)),
        (Waiting, &[(Landing, 1), (Waiting, 2)][..], None, Some(w::MilestoneLiveGoals::Waiting)),
        (Moving, &[(Landing, 1), (Moving, 1), (Waiting, 1)][..], None, None),
    ] {
        for (owed, red_pieces) in [(0, 0), (REDS_OWED, ONE)] {
            set_work_part(&mut gathering, w::GoalClosing::None, attention.clone(), summary.clone(), owed);
            work_list_at(
                &mut f,
                roots,
                Time::ZERO,
                &[gathering.clone(), lone.clone(), change.clone(), member.clone(), chat.clone()],
            );
            check_work_tile(&f, 3, expected, red_pieces);
            check_work_piece(&f, PROGRESS_MILESTONE, state, owed);
        }
    }
}

fn work_with_live_goal() -> (Fixture, Token, c::TaskLine) {
    let (mut f, opening, label) = work_opening();
    deliver_progress_lists(&mut f, &opening, label, false, None);
    deliver_progress_changes(&mut f, &opening, &progress_changes(0));
    let goals = task_list_watch(&opening, wire::WORK_PART);
    let goal = progress_goal(PROGRESS_ACTIVE, b"Settings links");
    (f, goals, goal)
}

#[test]
fn dashboard_work_counts_an_unheld_closing_goal_as_moving() {
    let (mut f, goals, mut goal) = work_with_live_goal();
    goal.chip.phase = c::Phase::Idle;
    goal.chip.details.phase = c::ChipPhase::Active(c::RunStage::Idle);
    work_goal(&mut goal, w::GoalClosing::Closing, None);
    work_list_at(&mut f, goals, Time::ZERO, core::slice::from_ref(&goal));
    check_work_tile(&f, ONE, &[(WorkState::Moving, ONE)], 0);
}

#[test]
fn dashboard_work_counts_a_named_moving_piece_as_moving() {
    use w::Record;

    let (mut f, roots, mut goal) = work_with_live_goal();
    temper_fixtures::client_documents::way_root(&mut goal, b"translate");
    let word = b"translating".as_slice();
    let part = w::ChangePart {
        recipe: None,
        attention: None,
        step: None,
        goal_branch_landing: None,
        doing: Some(word.into()),
    };
    goal.parts = List::from_boxed(Box::new([
        c::RowPart::Nothing,
        c::RowPart::Value(jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: part.encode(&w::CEILINGS).unwrap(),
        }),
    ]));
    work_list_at(&mut f, roots, Time::ZERO, core::slice::from_ref(&goal));
    check_work_tile(&f, ONE, &[(WorkState::Moving, ONE)], 0);
    let flight = pages::work::flight(&f.root, f::PROJECT).unwrap();
    let [piece] = flight.pieces.as_slice() else { panic!("one piece in flight") };
    assert_eq!(piece.word.as_deref(), Some(word));
    assert_eq!(piece.doing, None);

    hold_goal(&mut goal, c::HoldCategory::Placed { hold: TILE_WORK });
    work_list_at(&mut f, roots, Time::ZERO, &[goal]);
    check_work_tile(&f, ONE, &[(WorkState::Paused, ONE)], 0);
    let flight = pages::work::flight(&f.root, f::PROJECT).unwrap();
    let [piece] = flight.pieces.as_slice() else { panic!("one piece in flight") };
    assert_eq!(piece.word, None);
}

#[test]
fn dashboard_work_uses_goal_closer_waits_and_the_exact_hold_category() {
    use jig_client_protocol_wire::{HoldCategory, HoldCategoryPlaced};
    let (mut f, goals, mut goal) = work_with_live_goal();
    let waiting =
        c::ChipPhase::Waiting { dependencies: List::from_boxed(Box::new([PROGRESS_DONE])), more: false, holds: false };
    let placed = c::HoldCategory::Placed { hold: TILE_WORK };
    let failed_landing = w::AttentionForgeHeld { since: PROGRESS_WALL.as_nanos(), hold: w::Hold::Failed };
    for (phase, closing, attention, expected) in [
        (waiting.clone(), w::GoalClosing::Landing, None, WorkState::Landing),
        (waiting, w::GoalClosing::Closing, None, WorkState::Waiting),
        (
            c::ChipPhase::Held { reason: placed, revision: 1 },
            w::GoalClosing::None,
            Some(held_part(PROGRESS_ACTIVE, HoldCategory::Placed(HoldCategoryPlaced { hold: TILE_WORK }))),
            WorkState::Paused,
        ),
        (
            c::ChipPhase::Held { reason: c::HoldCategory::EffectFailed, revision: 1 },
            w::GoalClosing::None,
            Some(held_part(PROGRESS_ACTIVE, HoldCategory::EffectFailed)),
            WorkState::Stuck,
        ),
        (
            c::ChipPhase::Held { reason: c::HoldCategory::EffectFailed, revision: 1 },
            w::GoalClosing::None,
            Some(w::Attention::ForgeHeld(failed_landing.clone())),
            WorkState::Stuck,
        ),
        (
            c::ChipPhase::Held { reason: c::HoldCategory::EffectFailed, revision: 1 },
            w::GoalClosing::None,
            Some(w::Attention::ForgeHeldRepairing(failed_landing)),
            WorkState::Repairing,
        ),
    ] {
        if let c::ChipPhase::Held { reason, .. } = phase {
            hold_goal(&mut goal, reason);
        }
        goal.chip.phase = phase.compact();
        goal.chip.details.phase = phase;
        for (owed, red_pieces) in [(0, 0), (REDS_OWED, ONE)] {
            let attention = attention.clone().or((owed > 0).then_some(w::Attention::Reds(w::AttentionReds { owed })));
            work_goal_with_reds(&mut goal, closing.clone(), attention, owed);
            work_list_at(&mut f, goals, Time::ZERO, core::slice::from_ref(&goal));
            check_work_tile(&f, ONE, &[(expected, ONE)], red_pieces);
            check_work_piece(&f, PROGRESS_ACTIVE, expected, owed);
        }
    }
}

#[test]
fn home_work_states_take_precedence_over_a_change_step() {
    use WorkState::{Failed, Landing, NeedsYou, Paused, Repairing, Stuck, Waiting};
    use w::Record;

    let (mut f, roots, mut change) = work_with_live_goal();
    temper_fixtures::client_documents::way_root(&mut change, b"change");
    change.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
    let moving = change.chip.details.phase.clone();
    let part = w::ChangePart {
        recipe: None,
        attention: None,
        step: Some(w::ChangeStep::Building),
        goal_branch_landing: None,
        doing: None,
    };
    let building = c::RowPart::Value(jig_client::Family {
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        bytes: part.encode(&w::CEILINGS).unwrap(),
    });
    for (state, phase, closing, attention) in [
        (Stuck, c::ChipPhase::Held { reason: c::HoldCategory::EffectFailed, revision: 1 }, w::GoalClosing::None, None),
        (Failed, moving.clone(), w::GoalClosing::None, Some(w::Attention::Failed(w::AttentionFailed { at: None }))),
        (
            Repairing,
            moving.clone(),
            w::GoalClosing::None,
            Some(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci })),
        ),
        (Landing, moving.clone(), w::GoalClosing::Landing, None),
        (
            Waiting,
            c::ChipPhase::Waiting {
                dependencies: List::from_boxed(Box::new([PROGRESS_DONE])),
                more: false,
                holds: false,
            },
            w::GoalClosing::None,
            None,
        ),
        (
            Paused,
            c::ChipPhase::Held { reason: c::HoldCategory::Placed { hold: TILE_WORK }, revision: 1 },
            w::GoalClosing::None,
            None,
        ),
        (NeedsYou, moving, w::GoalClosing::None, None),
    ] {
        if state == NeedsYou {
            let need = f::inbox_entry(
                c::ObjectKey::Question { task: PROGRESS_ACTIVE, message: 1 },
                c::InboxGroup::Questions,
                f::PROJECT,
                0,
            );
            deliver_needs(&mut f, List::from_boxed(Box::new([need])), ONE);
        }
        change.chip.phase = phase.compact();
        change.chip.details.phase = phase;
        set_work_part(&mut change, closing, attention, None, 0);
        change.parts = List::from_boxed(Box::new([change.parts.get(0).unwrap().clone(), building.clone()]));
        work_list_at(&mut f, roots, Time::ZERO, core::slice::from_ref(&change));
        let flight = pages::work::flight(&f.root, f::PROJECT).unwrap();
        let [piece] = flight.pieces.as_slice() else { panic!("one change root") };
        assert_eq!((piece.state, piece.doing), (state, None));
        check_work_tile(&f, ONE, &[(state, ONE)], 0);
    }
}

#[test]
fn a_reader_need_takes_precedence_without_hiding_owed_reds() {
    let (mut f, goals, mut goal) = work_with_live_goal();
    let need = f::inbox_entry(
        c::ObjectKey::Question { task: PROGRESS_ACTIVE, message: 1 },
        c::InboxGroup::Questions,
        f::PROJECT,
        0,
    );
    deliver_needs(&mut f, List::from_boxed(Box::new([need])), ONE);
    for (owed, attention, red_pieces) in [(0, None, 0), (REDS_OWED, Some(progress_hold()), ONE)] {
        work_goal_with_reds(&mut goal, w::GoalClosing::None, attention, owed);
        work_list_at(&mut f, goals, Time::ZERO, core::slice::from_ref(&goal));
        check_work_tile(&f, ONE, &[(WorkState::NeedsYou, ONE)], red_pieces);
        check_work_piece(&f, PROGRESS_ACTIVE, WorkState::NeedsYou, owed);
    }
}

#[test]
fn reds_change_moving_to_repairing_only_after_goal_work_is_done() {
    use WorkState::{Moving, Repairing};
    // Two delegates were made. A plan with none is not evidence of completion.
    const DELEGATES: u32 = 2;
    let (mut f, goals, mut goal) = work_with_live_goal();
    let reds = Some(w::Attention::Reds(w::AttentionReds { owed: REDS_OWED }));
    for (done, total, closing, owed, attention, red_pieces, expected) in [
        (0, 0, w::GoalClosing::None, 0, None, 0, Moving),
        (0, 0, w::GoalClosing::None, REDS_OWED, reds.clone(), ONE, Moving),
        (ONE, DELEGATES, w::GoalClosing::None, REDS_OWED, reds.clone(), ONE, Moving),
        (DELEGATES, DELEGATES, w::GoalClosing::Closing, REDS_OWED, reds.clone(), ONE, Moving),
        (DELEGATES, DELEGATES, w::GoalClosing::None, 0, None, 0, Moving),
        (DELEGATES, DELEGATES, w::GoalClosing::None, REDS_OWED, reds, ONE, Repairing),
    ] {
        goal.delegates_done = done;
        goal.delegates_total = total;
        goal.chip.details.details.live_delegates = total.checked_sub(done).expect("done delegates were made");
        work_goal_with_reds(&mut goal, closing, attention, owed);
        work_list_at(&mut f, goals, Time::ZERO, core::slice::from_ref(&goal));
        check_work_tile(&f, ONE, &[(expected, ONE)], red_pieces);
        check_work_piece(&f, PROGRESS_ACTIVE, expected, owed);
    }
}

#[test]
fn a_whole_gathering_with_finished_goals_repairs_its_reds() {
    use WorkState::{Moving, Repairing};
    let (mut f, roots, mut gathering) = work_with_live_goal();
    temper_fixtures::client_documents::way_root(&mut gathering, b"gather");
    for (done, live, reds, red_pieces, expected) in [
        (0, 0, REDS_OWED, ONE, Moving),
        (ONE, ONE, REDS_OWED, ONE, Moving),
        (2, 0, 0, 0, Moving),
        (2, 0, REDS_OWED, ONE, Repairing),
    ] {
        gathering.delegates_total = 2;
        gathering.delegates_done = done;
        gathering.chip.details.details.live_delegates = live;
        set_work_part(&mut gathering, w::GoalClosing::None, None, None, reds);
        work_list_at(&mut f, roots, Time::ZERO, core::slice::from_ref(&gathering));
        check_work_tile(&f, ONE, &[(expected, ONE)], red_pieces);
        check_work_piece(&f, PROGRESS_ACTIVE, expected, reds);
    }
}

#[test]
fn dashboard_work_does_not_fade_on_refusal_and_expires_on_its_monotonic_deadline() {
    let (mut f, opening, label) = work_opening();
    assert_eq!(tile_facts(&f, PROGRESS_WALL).work, Ok(None), "unanswered lists don't count as zero");
    deliver_progress_lists(&mut f, &opening, label, false, None);
    deliver_progress_changes(&mut f, &opening, &progress_changes(0));
    let goals = task_list_watch(&opening, wire::WORK_PART);
    let mut goal = progress_goal(PROGRESS_ACTIVE, b"Settings links");
    work_goal_with_reds(&mut goal, w::GoalClosing::None, Some(progress_hold()), REDS_OWED);
    let rows = core::slice::from_ref(&goal);
    work_list_at(&mut f, goals, Time::ZERO, rows);
    let refused = jig_client::TooLarge { field: "Tasks.rows", bound: 16 };
    work_watch_at(&mut f, goals, minute(1), c::WatchEvent::TooLarge { refused, digest: None });
    assert_eq!(tile_facts(&f, PROGRESS_WALL).work, Err(refused));
    assert_ne!(pages::next_deadline(f.root.pages()), Some(minute(2)), "refusal doesn't start fading");

    work_list_at(&mut f, goals, minute(2), &[]);
    assert_eq!(pages::next_deadline(f.root.pages()), Some(minute(3)));
    let tile = tile_facts(&f, PROGRESS_WALL).work.unwrap().unwrap();
    assert_eq!((tile.count, tile.signal, tile.rows.get(0).unwrap().count), (0, false, 0));
    assert_eq!(tile.reds, Some(home::dashboard::RedsRow { count: 0, wide_only: false }));
    let just_before = Time::from_nanos(minute(3).as_nanos() - 1);
    let shown = pages::shown(f.root.pages());
    assert!(fire_at(&mut f.root, just_before).is_empty());
    assert_eq!(pages::shown(f.root.pages()), shown);
    work_list_at(&mut f, goals, just_before, rows);
    check_work_tile(&f, ONE, &[(WorkState::Stuck, ONE)], ONE);
    assert!(tile_facts(&f, PROGRESS_WALL).work.unwrap().unwrap().signal);
    assert_ne!(pages::next_deadline(f.root.pages()), Some(minute(3)), "restoring cancels the old expiry");

    work_list_at(&mut f, goals, minute(4), &[]);
    let expires = minute(5);
    assert_eq!(pages::next_deadline(f.root.pages()), Some(expires));
    work_list_at(&mut f, goals, Time::from_nanos(expires.as_nanos() - 1), &[]);
    assert_eq!(pages::next_deadline(f.root.pages()), Some(expires), "another zero doesn't reset the deadline");
    let shown = pages::shown(f.root.pages());
    assert!(fire_at(&mut f.root, expires).is_empty());
    assert!(pages::shown(f.root.pages()) > shown, "expiry wakes the view");
    let tile = tile_facts(&f, PROGRESS_WALL).work.unwrap().unwrap();
    assert_eq!(tile.count, 0);
    assert!(tile.rows.is_empty());
    assert_eq!(tile.reds, None);
}

const TILE_WORK: u64 = 100;
const TILE_MINUTE: u64 = 60_000_000_000;
const TILE_DAY: u64 = 24 * 60 * TILE_MINUTE;
const TILE_NOW: u64 = 6 * TILE_DAY;

fn tile_facts(f: &Fixture, now: Wall) -> home::dashboard::Tiles {
    let clock = pages::work::recent::Clock::new(now, f.root.zone_minutes());
    let home = home::facts(&f.root, f::PROJECT, now);
    let selected = pages::work::recent::dashboard_window(&f.root, f::PROJECT, &clock);
    let landed = match &selected {
        Some(window) => Some(home::dashboard::landed(window, &clock, &home.status)),
        None => None,
    };
    home::dashboard::facts(&f.root, f::PROJECT, landed)
}

#[test]
fn dashboard_reads_the_whole_home_train_not_listed_rows() {
    use home::dashboard::{LandingActivity, LandingQueue};

    const ROW_LIMIT: u32 = 32; // ChangesPanel's row limit in small (forge/records.md, 9).
    const WAITING: u32 = 40;
    const MEMBERS: u16 = 3;
    const SINCE: u64 = TILE_NOW - 12 * TILE_MINUTE;
    let (mut f, opening) = opening_fixture(f::chats::me(), &f::limits());
    let mut panel = progress_changes(1);
    let mut goal = panel.queues.get(0).unwrap().clone();
    goal.branch = b"goal/fit".as_slice().into();
    goal.waiting = 1;
    let mut train = goal.clone();
    train.home = true;
    train.branch = b"main".as_slice().into();
    train.way = w::Way::Turn;
    train.waiting = WAITING;
    train.in_flight = Some(w::TrainLanding {
        task: TILE_WORK,
        member: PROGRESS_QUEUED,
        members: MEMBERS,
        since: SINCE,
        step: w::LandingStep::Proving,
        round: 1,
        title: b"Fix font".as_slice().into(),
        ready_since: SINCE,
        probe: None,
        goal: None,
        chat: None,
        milestone: None,
    });
    let mut rows = List::with_capacity(ROW_LIMIT);
    for number in 0..ROW_LIMIT - 1 {
        let mut row = goal.changes.get(0).unwrap().clone();
        row.task = TILE_WORK + u64::from(number) + 1;
        rows.push(row).unwrap();
    }
    train.changes = rows;
    panel.more = WAITING - (ROW_LIMIT - 1);
    panel.queues = List::from_boxed(Box::new([goal, train]));
    deliver_progress_changes(&mut f, &opening, &panel);

    let queue = home::facts(&f.root, f::PROJECT, Wall::from_nanos(TILE_NOW)).landing_queue.unwrap().unwrap();
    assert_eq!(queue.count(), 43);
    assert_eq!(
        queue,
        LandingQueue {
            waiting: WAITING,
            activity: Some(LandingActivity::Batch {
                members: MEMBERS,
                step: w::LandingStep::Proving,
                since: Some(Wall::from_nanos(SINCE)),
            }),
        },
    );
}

fn deliver_summary(f: &mut Fixture, doc: c::ProjectSummary) {
    deliver(&mut f.root, f.summary, c::Delivery::Summary(doc));
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture counts opens and finds the matching close")]
fn dashboard_summary_follows_home_and_stays_ended_until_return() {
    let (mut f, requests) = opening_fixture(f::chats::me(), &f::limits());
    let mut summaries = 0;
    for request in &requests {
        if let Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: Down::Open { subject: Watchable::Jig(subject), .. } },
        } = request
        {
            match subject {
                c::Subject::Summary { project } => {
                    assert_eq!(*project, f::PROJECT);
                    summaries = u32::checked_add(summaries, 1).unwrap();
                }
                c::Subject::Tasks { query, .. } => assert!(query.phase.is_none(), "no phase-class watches on Home"),
                c::Subject::Settings
                | c::Subject::Me
                | c::Subject::Task { .. }
                | c::Subject::Tree { .. }
                | c::Subject::Chips { .. }
                | c::Subject::Inbox { .. }
                | c::Subject::Run { .. }
                | c::Subject::Deployment
                | c::Subject::Accounts
                | c::Subject::Terminal { .. } => {}
            }
        }
    }
    assert_eq!(summaries, 1);
    open_home_watches(&mut f);
    let out = event(&mut f.root, Event::Went { place: Place::Address(Address::Changes { project: f::PROJECT }) });
    assert!(out.iter().any(|request| {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down: Down::Close { watch } } } =
            request
        {
            *watch == f.summary
        } else {
            false
        }
    }));
    let subject = Watchable::Jig(c::Subject::Summary { project: f::PROJECT });
    let returned = opened(&go(&mut f.root, f::PROJECT), &subject).unwrap();
    assert_ne!(returned, f.summary);
    f.summary = returned;
    let empty = c::ProjectSummary {
        names: List::with_capacity(0),
        queued: 0,
        idle: 0,
        waiting: 0,
        closing: 0,
        paused: 0,
        stuck: 0,
    };
    deliver_summary(&mut f, empty.clone());
    assert!(tile_facts(&f, Wall::EPOCH).running.is_some());
    let ended = up(&mut f.root, Up::WatchEnded { watch: f.summary, end: c::WatchEnd::SubjectEnded });
    assert!(opened(&ended, &subject).is_none());
    deliver_summary(&mut f, empty);
    assert!(tile_facts(&f, Wall::EPOCH).running.is_none(), "an ended watch cannot supply a late count");
}

fn running_summary(names: &[(&str, u32, u8)], queued: u32, idle: u32) -> c::ProjectSummary {
    let mut rows = List::uncapped();
    for (name, count, mark) in names {
        rows.push(c::SummaryName { name: name.as_bytes().into(), count: *count, mark: *mark }).unwrap();
    }
    c::ProjectSummary { names: rows, queued, idle, waiting: 0, closing: 0, paused: 0, stuck: 0 }
}

fn summary_event(f: &mut Fixture, now: Time, delivery: c::WatchEvent) -> Queue<Request> {
    let up = Up::Watched { watch: f.summary, event: delivery };
    event_at(&mut f.root, now, Event::Client { event: jig_client::Event::Up { up } })
}

fn summary_at(f: &mut Fixture, now: Time, summary: c::ProjectSummary) {
    summary_event(f, now, c::WatchEvent::Delivered(c::Delivery::Summary(summary)));
}

fn running_at(f: &mut Fixture, now: Time, names: &[(&str, u32, u8)]) {
    summary_at(f, now, running_summary(names, 0, 0));
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture compares the names of each cut in display order")]
fn dashboard_selects_ranked_running_names_but_displays_them_in_fixed_order() {
    let names = [("job", 9, 0), ("zed", 5, 5), ("goal", 4, 1), ("agent", 2, 3), ("review", 2, 2), ("triager", 1, 4)];
    let tied_at_wide_cut = [names[0], names[1], names[3], names[4], names[5]];
    let mut f = fixture();
    for (ranked, count, wide, narrow, wide_other, narrow_other, queued, idle, shown_queued, shown_idle) in [
        (&names[..0], 0, &[][..], &[][..], 0, 0, 0, 0, None, None),
        (&names[..3], 18, &[2, 1, 0][..], &[2, 1, 0][..], 0, 0, 0, 0, None, None),
        (&names[..4], 20, &[3, 2, 1, 0][..], &[1, 0][..], 0, 6, 0, 3, None, Some(3)),
        (&names[..5], 22, &[2, 1, 0][..], &[1, 0][..], 4, 8, 1, 3, Some(1), Some(3)),
        (&names[..], 23, &[2, 1, 0][..], &[1, 0][..], 5, 9, 2, 0, Some(2), Some(0)),
        (&tied_at_wide_cut[..], 19, &[2, 1, 0][..], &[1, 0][..], 3, 5, 2, 0, Some(2), Some(0)),
    ] {
        deliver_summary(&mut f, running_summary(ranked, queued, idle));
        let running = tile_facts(&f, Wall::EPOCH).running.unwrap();
        assert_eq!(
            (running.count, running.wide_other, running.narrow_other, running.queued, running.idle),
            (count, wide_other, narrow_other, shown_queued, shown_idle),
        );
        let drawn = |row: &home::dashboard::NameRow| {
            (core::str::from_utf8(&row.name.name).unwrap().to_owned(), row.name.count, row.name.mark)
        };
        let indices = |order: &[usize]| {
            order.iter().map(|&i| (ranked[i].0.to_owned(), ranked[i].1, ranked[i].2)).collect::<Box<[_]>>()
        };
        assert_eq!(running.names.iter().map(drawn).collect::<Box<[_]>>(), indices(wide));
        assert_eq!(running.names.iter().filter(|row| !row.wide_only).map(drawn).collect::<Box<[_]>>(), indices(narrow));
    }
}

#[test]
fn dashboard_running_rows_expire_without_another_delivery() {
    let mut f = fixture();
    running_at(&mut f, Time::ZERO, &[("agent", 3, 2)]);
    fire_at(&mut f.root, minute(1));
    assert_eq!(tile_facts(&f, Wall::EPOCH).running.unwrap().count, 3, "a live name has no timeout");
    running_at(&mut f, minute(2), &[]);
    running_at(&mut f, Time::from_nanos(minute(2).as_nanos() + 1), &[]);
    let expires = minute(3);
    assert_eq!(pages::next_deadline(f.root.pages()), Some(expires), "an unchanged absence cannot restart linger");
    let before = pages::shown(f.root.pages());
    fire_at(&mut f.root, Time::from_nanos(expires.as_nanos() - 1));
    assert_eq!(pages::shown(f.root.pages()), before);
    let running = tile_facts(&f, Wall::EPOCH).running.unwrap();
    assert_eq!(running.count, 0);
    let row = running.names.get(0).unwrap();
    assert_eq!(row.name, c::SummaryName { name: b"agent".as_slice().into(), count: 0, mark: 2 });
    assert!(!row.wide_only);
    assert!(fire_at(&mut f.root, expires).is_empty(), "expiry does not request anything");
    assert!(pages::shown(f.root.pages()) > before, "expiry wakes the view");
    assert!(tile_facts(&f, Wall::EPOCH).running.unwrap().names.is_empty());
    assert_ne!(pages::next_deadline(f.root.pages()), Some(expires));
}

#[test]
fn dashboard_running_zeros_yield_to_live_names_and_recover() {
    let mut f = fixture();
    let live = [("beta", 8, 2), ("gamma", 7, 3), ("zeta", 6, 1), ("job", 5, 0)];
    running_at(&mut f, Time::ZERO, &[("job", 2, 0), ("alpha", 1, 5)]);
    running_at(&mut f, minute(1), &live[..3]);
    let running = tile_facts(&f, Wall::EPOCH).running.unwrap();
    assert_eq!(running.count, 21);
    assert_eq!(running.names.len(), 4, "only one spare slot wide");
    let alpha = running.names.get(0).unwrap();
    assert_eq!((alpha.name.name.as_ref(), alpha.name.count, alpha.name.mark), (b"alpha".as_slice(), 0, 5));
    assert!(alpha.wide_only, "all three narrow slots are claimed by live names");
    assert_eq!(running.names.get(3).unwrap().name.name.as_ref(), b"zeta", "no room for the second zero");

    let before_expiry = Time::from_nanos(minute(2).as_nanos() - 1);
    running_at(&mut f, before_expiry, &live);
    let running = tile_facts(&f, Wall::EPOCH).running.unwrap();
    assert_eq!(running.names.len(), 4);
    assert_eq!(running.names.get(0).unwrap().name.name.as_ref(), b"beta", "no spare wide slot for alpha");
    let job = &running.names.get(3).unwrap().name;
    assert_eq!((job.name.as_ref(), job.count), (b"job".as_slice(), 5), "job is current again");
    running_at(&mut f, before_expiry, &[("alpha", 2, 4), ("job", 1, 0)]);
    assert_ne!(pages::next_deadline(f.root.pages()), Some(minute(2)), "the return cancelled alpha's old expiry");
    fire_at(&mut f.root, minute(2));
    let running = tile_facts(&f, Wall::EPOCH).running.unwrap();
    let alpha = running.names.get(0).unwrap();
    assert_eq!(alpha.name, c::SummaryName { name: b"alpha".as_slice().into(), count: 2, mark: 4 });
    assert!(!alpha.wide_only);
    assert!(!running.names.get(1).unwrap().wide_only, "the first spare narrow slot takes the first zero");
}

#[test]
fn dashboard_summary_refusal_is_not_a_zero_and_a_fresh_entry_forgets() {
    let (mut f, opening) = opening_fixture(f::chats::me(), &f::limits());
    admit_watches(&mut f, &opening);
    let name = [("agent", 6, 3)];
    summary_at(&mut f, Time::ZERO, running_summary(&name, 4, 0));
    let refused = jig_client::TooLarge { field: "Summary.names", bound: 16 };
    summary_event(&mut f, minute(1), c::WatchEvent::TooLarge { refused, digest: None });
    let tiles = tile_facts(&f, Wall::EPOCH);
    assert_eq!(tiles.running_too_large, Some(refused));
    assert!(tiles.running.is_none());
    assert_ne!(pages::next_deadline(f.root.pages()), Some(minute(2)), "a refusal is not an empty census");

    running_at(&mut f, minute(2), &[]);
    let running = tile_facts(&f, Wall::EPOCH).running.unwrap();
    assert_eq!(running.names.get(0).unwrap().name.count, 0, "start the linger on the next usable summary");
    assert_eq!(running.queued, Some(0));
    assert_eq!(pages::next_deadline(f.root.pages()), Some(minute(3)));
    let home = Place::Address(Address::Home { project: f::PROJECT });
    let left = event_at(
        &mut f.root,
        minute(2),
        Event::Went { place: Place::Address(Address::Settings { project: f::PROJECT }) },
    );
    finish_closes(&mut f, &left);
    let returned = event_at(&mut f.root, minute(2), Event::Went { place: home });
    let watch = opened(&returned, &Watchable::Jig(c::Subject::Summary { project: f::PROJECT })).unwrap();
    assert_ne!(watch, f.summary);
    f.summary = watch;
    running_at(&mut f, minute(2), &[]);
    let running = tile_facts(&f, Wall::EPOCH).running.unwrap();
    assert!(running.names.is_empty());
    assert_eq!(running.queued, None);
    assert_ne!(pages::next_deadline(f.root.pages()), Some(minute(3)));
}

#[test]
fn dashboard_phases_expire_independently_and_recovery_cancels_their_expiry() {
    let mut f = fixture();
    let summary = |queued, idle, paused| c::ProjectSummary { paused, ..running_summary(&[], queued, idle) };
    let check = |f: &Fixture, queued, idle, paused| {
        let running = tile_facts(f, Wall::EPOCH).running.unwrap();
        assert_eq!((running.queued, running.idle, running.paused), (queued, idle, paused));
        assert_eq!(running.count, 0, "phases never count as running");
    };
    summary_at(&mut f, Time::ZERO, summary(2, 7, 4));
    summary_at(&mut f, minute(1), summary(0, 7, 4));
    check(&f, Some(0), Some(7), Some(4));
    assert_eq!(pages::next_deadline(f.root.pages()), Some(minute(2)));

    let later = minute(1).saturating_add(Duration::from_secs(30));
    summary_at(&mut f, later, summary(0, 0, 0));
    check(&f, Some(0), Some(0), Some(0));
    assert_eq!(pages::next_deadline(f.root.pages()), Some(minute(2)), "another zero does not reset queued");
    let before = pages::shown(f.root.pages());
    assert!(fire_at(&mut f.root, minute(2)).is_empty(), "expiry does not request anything");
    assert!(pages::shown(f.root.pages()) > before, "expiry wakes the view");
    check(&f, None, Some(0), Some(0));

    let other_expiry = later.saturating_add(Duration::from_secs(60));
    let before_expiry = Time::from_nanos(other_expiry.as_nanos() - 1);
    summary_at(&mut f, before_expiry, summary(0, 7, 0));
    check(&f, None, Some(7), Some(0));
    assert_eq!(pages::next_deadline(f.root.pages()), Some(other_expiry), "paused still has its own expiry");
    assert!(fire_at(&mut f.root, other_expiry).is_empty());
    check(&f, None, Some(7), None);
    assert_ne!(pages::next_deadline(f.root.pages()), Some(other_expiry));
}

#[test]
fn dashboard_summary_loss_does_not_replace_phases_with_zeros() {
    let mut f = fixture();
    summary_at(&mut f, Time::ZERO, running_summary(&[], 3, 7));
    let end = Up::WatchEnded { watch: f.summary, end: c::WatchEnd::Dropped };
    event_at(&mut f.root, minute(1), Event::Client { event: jig_client::Event::Up { up: end } });
    let cached = tile_facts(&f, Wall::EPOCH).running.unwrap();
    assert_eq!((cached.queued, cached.idle), (Some(3), Some(7)));
    assert_ne!(pages::next_deadline(f.root.pages()), Some(minute(2)));

    let reopened = fire_at(&mut f.root, minute(2));
    f.summary = opened(&reopened, &Watchable::Jig(c::Subject::Summary { project: f::PROJECT })).unwrap();
    summary_at(&mut f, minute(2), running_summary(&[], 0, 7));
    let current = tile_facts(&f, Wall::EPOCH).running.unwrap();
    assert_eq!((current.queued, current.idle), (Some(0), Some(7)));
    assert_eq!(pages::next_deadline(f.root.pages()), Some(minute(3)));
}

#[test]
fn dashboard_keeps_the_running_total_separate_from_all_six_phases() {
    let mut f = enter_skipped();
    let summary = c::ProjectSummary {
        waiting: 3,
        closing: 4,
        paused: 5,
        stuck: 6,
        ..running_summary(&[("job", 7, 0), ("review", 2, 3)], 1, 2)
    };
    deliver_summary(&mut f, summary);
    let running = tile_facts(&f, Wall::from_nanos(TILE_NOW)).running.unwrap();
    assert_eq!(running.count, 9);
    assert_eq!(
        [running.queued, running.idle, running.waiting, running.closing, running.paused, running.stuck],
        [Some(1), Some(2), Some(3), Some(4), Some(5), Some(6)]
    );
}

#[test]
fn dashboard_bins_landings_in_the_viewers_last_24_clock_hours() {
    use home::dashboard::{Landed, Read};

    const ZONE: i32 = 330; // UTC+05:30, so an hour starts at :30 UTC.
    const HOUR: u64 = 60 * TILE_MINUTE;
    const CURRENT: u64 = TILE_NOW - 330 * TILE_MINUTE; // 00:00 local.
    const FIRST: u64 = CURRENT - 23 * HOUR;
    const NEXT: u64 = CURRENT + HOUR;
    const READ_AT: u64 = FIRST + 9 * HOUR + 40 * TILE_MINUTE;
    const PIECE: u64 = 30;
    const ALL_LANDINGS: u64 = 7;
    const IN_WINDOW: u32 = 5; // One landing leaves and one enters at the tick.
    const BEFORE: [u32; 24] = [1, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2];
    const AFTER: [u32; 24] = [0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 1];
    let mut fixture = enter_skipped();
    fixture.root.set_zone_minutes(ZONE);
    let mut status = crate::tests::fixtures::status::document(ALL_LANDINGS, 0, None);
    // The status counter is deliberately not the chart's input. A second landing
    // for the same piece is counted only at the newer landing.
    status.recent_main = List::from_boxed(Box::new([CURRENT]));
    let mut landings = List::uncapped();
    let work = w::WorkLanding {
        piece: w::ChangeFrom { task: PIECE, title: b"Finish the work".as_slice().into() },
        inside: None,
    };
    for (task, at) in
        [(1, FIRST - 1), (2, FIRST), (3, READ_AT - 1), (4, READ_AT), (5, CURRENT), (6, NEXT - 1), (7, NEXT)]
    {
        landings
            .push(dashboard_landing(task, b"Change", at, if task == 6 { Some(work.clone()) } else { None }))
            .unwrap();
    }
    landings.push(dashboard_landing(8, b"Earlier change", FIRST + 1, Some(work))).unwrap();
    dashboard_changes(&mut fixture, landings.as_slice(), &[]);
    for (read, [before_read, after_read]) in [
        (READ_AT, [Some(Read { hour: 9, since: 2 }), Some(Read { hour: 8, since: 3 })]),
        (FIRST - 1, [None, None]),
        (NEXT, [None, Some(Read { hour: 23, since: 0 })]),
    ] {
        status.read = Some(read);
        status_document(&mut fixture, &status);
        for (now, next, hours, read) in [(NEXT - 1, NEXT, BEFORE, before_read), (NEXT, NEXT + HOUR, AFTER, after_read)]
        {
            assert_eq!(
                tile_facts(&fixture, Wall::from_nanos(now)).landed,
                Some(Landed { count: IN_WINDOW, hours, read, next_hour: Some(Wall::from_nanos(next)) })
            );
        }
    }
}

#[test]
fn a_close_repair_changes_work_without_reclassifying_the_tasks_census() {
    let (mut f, goals, mut goal) = work_with_live_goal();
    let summary = running_summary(&[], 0, 0);
    deliver_summary(&mut f, c::ProjectSummary { stuck: 1, ..summary.clone() });
    let close_attention = temper_fixtures::client_documents::close_attention;
    for (attention, expected, stuck) in [
        (Some(close_attention(true)), WorkState::Repairing, Some(1)),
        (Some(close_attention(false)), WorkState::Repairing, Some(1)),
        (None, WorkState::Moving, Some(1)),
    ] {
        work_goal(&mut goal, w::GoalClosing::Closing, attention);
        work_list_at(&mut f, goals, Time::ZERO, core::slice::from_ref(&goal));
        check_work_tile(&f, 1, &[(expected, 1)], 0);
        assert_eq!(tile_facts(&f, PROGRESS_WALL).running.unwrap().stuck, stuck);
    }
    deliver_summary(&mut f, summary);
    assert_eq!(tile_facts(&f, PROGRESS_WALL).running.unwrap().stuck, Some(0));
}
