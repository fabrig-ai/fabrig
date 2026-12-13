//! Installation reconciliation through the component boundary and the landed page plan.
use super::{github_installation_loss::public_ready, puller as log};
use skein_forge::github::request::Scope;
use skein_forge_connection::{Account, Change, Event, Limits, Request, seam::Access, start::Start};
use skein_forge_machine_world::hand::{self as fixtures, FORGE, Harness, tokens};
use skein_lib::{Duration, List, Time};
use std::boxed::Box;

const SECOND: Duration = Duration::from_secs(1);
const LIVE: &[u8] = br#"[{"id":1,"account":{"id":22,"login":"acme","type":"Organization"},"created_at":"1970-01-01T00:00:01Z","suspended_at":null}]"#;
pub(super) const WORKFLOWS: &[u8] = br#"[{"id":1,"account":{"id":22,"login":"acme","type":"Organization"},"created_at":"1970-01-01T00:00:01Z","suspended_at":null,"permissions":{"workflows":"write"}}]"#;
const WORKFLOWS_READ: &[u8] = br#"[{"id":1,"account":{"id":22,"login":"acme","type":"Organization"},"created_at":"1970-01-01T00:00:01Z","suspended_at":null,"permissions":{"workflows":"read"}}]"#;
pub(super) const WORKFLOWS_BODY: &[u8] = br#"{"permissions":{"contents":"write","workflows":"write"}}"#;
pub(super) const CONTENTS_BODY: &[u8] = br#"{"permissions":{"contents":"write"}}"#;
const INSTALLATION: u64 = 1;
const INITIAL_GIT_TOKEN: usize = 1;
const AFTER_GRANT: usize = INITIAL_GIT_TOKEN + 1;
const LOG_POLL: Duration = Duration::from_secs(60);
const LOG_BASELINE: u8 = 1;
const GRANT: u8 = 2;
const UNCHANGED: u8 = 3;
const REVOKE: u8 = 4;
const SUSPENDED: &[u8] = br#"[{"id":1,"account":{"id":22,"login":"acme","type":"Organization"},"created_at":"1970-01-01T00:00:01Z","suspended_at":"1970-01-01T00:00:02Z"}]"#;
const OTHER: &[u8] = br#"[{"id":2,"account":{"id":23,"login":"other","type":"User"},"created_at":"1970-01-01T00:00:01Z","suspended_at":"1970-01-01T00:00:02Z"}]"#;
const NEXT_PAGE: &[u8] = b"Link: <https://api.github.test/app/installations?per_page=100&page=2>; rel=\"next\"\r\n";
const FULL: &[u8] = br#"{"token":"artificial-full","expires_at":"1970-01-01T01:00:00Z"}"#;
const MISSING: u64 = 9;
const ALSO_MISSING: u64 = 10;
const PAGE_CAP: u32 = skein_forge::github::pin::PAGE_CAP;
fn accepted(h: &mut Harness, ids: &[u64]) {
    h.send(Request::Installations { forge: FORGE, accepted: Box::from(ids) });
}
fn harness(cap: u32, ids: &[u64]) -> Harness {
    with_limits(Limits { installations: cap, ..fixtures::limits() }, ids)
}
fn with_limits(limits: Limits, ids: &[u64]) -> Harness {
    let mut h = Harness::with(limits, fixtures::shared(), fixtures::github_settings());
    accepted(&mut h, ids);
    h.connected(FORGE);
    h
}
pub(super) fn minting_git(limits: Limits, listed: &[u8], full_expiry: &[u8]) -> Harness {
    let mut h = with_limits(limits, &[INSTALLATION]);
    h.answer(FORGE, &fixtures::ok(listed));
    h.answer(FORGE, &fixtures::mint(fixtures::FULL, full_expiry));
    h
}
pub(super) fn assert_git_mint(h: &Harness, scope: Scope, body: &[u8]) {
    assert_eq!(h.component.test_github().mint, Some((INSTALLATION, scope)));
    assert!(h.request_bytes(FORGE).ends_with(body), "mint's permissions body");
}
pub(super) fn assert_git_token(h: &Harness, count: usize, value: &[u8]) {
    assert_eq!(tokens(h).len(), count);
    let Some(Event::GitToken { forge, installation, account, token, .. }) = tokens(h).last() else {
        unreachable!("git token");
    };
    assert_eq!((*forge, *installation), (FORGE, INSTALLATION));
    assert_eq!(*account, self::account());
    assert!(token.expose() == value, "git token value");
}

#[test]
fn startup_mints_git_in_the_installations_scope() {
    skein_rows::check(
        [
            ("write", (WORKFLOWS, Scope::Workflows, WORKFLOWS_BODY)),
            ("read", (WORKFLOWS_READ, Scope::Contents, CONTENTS_BODY)),
            ("absent", (LIVE, Scope::Contents, CONTENTS_BODY)),
        ],
        |(listed, scope, body)| {
            let mut h = minting_git(fixtures::limits(), listed, fixtures::EXPIRES);
            assert_git_mint(&h, scope, body);
            fixtures::contents(&mut h);
            h.answer(FORGE, &fixtures::ok(fixtures::VIEWER));
            h.run(Duration::ZERO);
            assert_git_token(&h, INITIAL_GIT_TOKEN, fixtures::CONTENTS);
            public_ready(&h);
        },
    );
}

fn reread(h: &mut Harness, current: u8, previous: u8, listed: &[u8]) {
    h.run(LOG_POLL);
    h.connected(FORGE);
    let delivery = log::row_with_action(current, b"installation", br#""new_permissions_accepted""#, false);
    h.answer(FORGE, &log::page(&[delivery, log::row(previous, b"ping", false)], b""));
    h.answer(FORGE, &fixtures::ok(listed));
    h.run(Duration::ZERO);
}

#[test]
fn installation_deliveries_mint_only_for_changed_workflows() {
    let mut h = minting_git(Limits { log_poll: LOG_POLL, ..fixtures::limits() }, LIVE, fixtures::EXPIRES);
    fixtures::contents(&mut h);
    h.answer(FORGE, &fixtures::ok(fixtures::VIEWER));
    h.run(LOG_POLL);
    h.connected(FORGE);
    h.answer(FORGE, &log::page(&[log::row(LOG_BASELINE, b"ping", false)], b""));
    h.run(Duration::ZERO);

    reread(&mut h, GRANT, LOG_BASELINE, WORKFLOWS);
    assert_git_mint(&h, Scope::Workflows, WORKFLOWS_BODY);
    h.answer(FORGE, &fixtures::mint(fixtures::NEW_CONTENTS, fixtures::LATER));
    h.run(Duration::ZERO);
    assert_git_token(&h, AFTER_GRANT, fixtures::NEW_CONTENTS);

    reread(&mut h, UNCHANGED, GRANT, WORKFLOWS);
    assert_eq!(h.component.test_github().mint, None, "an unchanged row does not mint");
    assert_git_token(&h, AFTER_GRANT, fixtures::NEW_CONTENTS);

    reread(&mut h, REVOKE, UNCHANGED, LIVE);
    assert_git_mint(&h, Scope::Contents, CONTENTS_BODY);
    fixtures::contents(&mut h);
    h.run(Duration::ZERO);
    assert_git_token(&h, AFTER_GRANT + 1, fixtures::CONTENTS);
    let row = h.component.test_github().rows.get(&INSTALLATION).expect("accepted row");
    assert_eq!(row.token_revision, 1, "rereads leave the Full mint alone");
    assert!(row.credential(h.env.now).expect("Full credential").expose() == fixtures::FULL);
    public_ready(&h);
}

fn changes(h: &mut Harness) -> Box<[(u64, Option<Account>, Change)]> {
    h.run(Duration::ZERO);
    let events = h.installation_events.as_mut().expect("GitHub fixture");
    let mut out = List::with_capacity(events.len());
    for event in events.as_slice() {
        match event {
            Event::Installation { installation, account, change, .. } => {
                out.push((*installation, account.clone(), *change)).expect("measured changes");
            }
            Event::Fact { .. }
            | Event::Resolve { .. }
            | Event::GitToken { .. }
            | Event::Answered(_)
            | Event::Hint(_)
            | Event::Listening { .. }
            | Event::ListenerLost
            | Event::Connected { .. }
            | Event::Stopped { .. }
            | Event::Closed => unreachable!("installation collection"),
        }
    }
    events.clear();
    out.into_boxed()
}
fn account() -> Account {
    Account { id: 22, login: Box::from(b"acme".as_slice()) }
}
fn reconnect(h: &mut Harness) {
    h.send(Request::Connect {
        forge: FORGE,
        access: fixtures::app_access(skein_fake_forge_github::keys::KEYS.first().expect("public key"), 7, 9),
    });
    h.run(Duration::ZERO);
    h.connected(FORGE);
}
#[test]
fn failed_first_read_keeps_the_baseline() {
    let mut h = harness(3, &[1, MISSING]);
    h.answer(FORGE, &fixtures::response_with_fields(200, LIVE, NEXT_PAGE));
    h.answer(FORGE, &fixtures::status(503));
    h.run(SECOND);
    h.connected(FORGE);
    h.answer(FORGE, &fixtures::ok(SUSPENDED));
    assert_eq!(changes(&mut h).as_ref(), [(1, Some(account()), Change::Suspended), (MISSING, None, Change::Deleted)]);
}
#[test]
fn reconnect_compares_tables_instead_of_repeating_the_baseline() {
    let mut h = harness(3, &[1, MISSING]);
    h.answer(FORGE, &fixtures::ok(SUSPENDED));
    drop(changes(&mut h));
    reconnect(&mut h);
    h.answer(FORGE, &fixtures::ok(SUSPENDED));
    assert!(changes(&mut h).is_empty());
    assert_eq!(h.connected_count, 2);
}
#[test]
fn missing_accepted_ids_share_one_reread() {
    let mut h = harness(3, &[]);
    h.answer(FORGE, &fixtures::ok(b"[]"));
    drop(changes(&mut h));
    accepted(&mut h, &[1, MISSING, ALSO_MISSING]);
    h.run(Duration::ZERO);
    h.answer(FORGE, &fixtures::ok(SUSPENDED));
    assert_eq!(
        changes(&mut h).as_ref(),
        [
            (1, Some(account()), Change::Created),
            (MISSING, None, Change::Deleted),
            (ALSO_MISSING, None, Change::Deleted)
        ]
    );
    let count = h.request_lines(FORGE).len();
    accepted(&mut h, &[ALSO_MISSING, MISSING, 1]);
    h.run(Duration::from_secs(100));
    assert_eq!(count, 2);
    assert_eq!(h.connections_opened(), 1);
    assert!(changes(&mut h).is_empty());
    assert_eq!(h.connected_count, 1);
}
#[test]
fn failed_missing_read_retries_without_marking_absence() {
    let mut h = harness(3, &[]);
    h.answer(FORGE, &fixtures::ok(b"[]"));
    drop(changes(&mut h));
    accepted(&mut h, &[MISSING]);
    h.run(Duration::ZERO);
    h.answer(FORGE, &fixtures::response_with_fields(429, b"{}", b"Retry-After: 3\r\n"));
    assert_eq!(h.start(FORGE), Start::Ready { cap: PAGE_CAP });
    assert!(changes(&mut h).is_empty());
    h.run(Duration::from_secs(3));
    h.connected(FORGE);
    h.answer(FORGE, &fixtures::ok(b"[]"));
    assert_eq!(changes(&mut h).as_ref(), [(MISSING, None, Change::Deleted)]);
    assert_eq!(h.connected_count, 1);
}
#[test]
fn baseline_and_missing_id_rule_emit_one_deleted() {
    let mut h = harness(3, &[MISSING]);
    h.answer(FORGE, &fixtures::ok(b"[]"));
    drop(changes(&mut h));
    accepted(&mut h, &[MISSING]);
    h.run(Duration::ZERO);
    assert_eq!(h.request_lines(FORGE).len(), 1);
    assert!(changes(&mut h).is_empty());
}
#[test]
fn accepting_only_present_rows_schedules_no_read() {
    let mut h = harness(3, &[]);
    h.answer(FORGE, &fixtures::ok(SUSPENDED));
    drop(changes(&mut h));
    accepted(&mut h, &[1]);
    assert!(changes(&mut h).is_empty());
    assert_eq!(h.request_lines(FORGE).len(), 1);
}
#[test]
fn new_accepted_set_discards_stale_read() {
    let mut h = harness(3, &[1]);
    h.run(Duration::from_secs(2));
    h.answer(FORGE, &fixtures::response_with_fields(200, SUSPENDED, NEXT_PAGE));
    accepted(&mut h, &[2, MISSING]);
    h.answer(FORGE, &fixtures::ok(OTHER));
    assert!(changes(&mut h).is_empty());
    h.run(SECOND);
    h.answer(FORGE, &fixtures::ok(OTHER));
    assert_eq!(
        changes(&mut h).as_ref(),
        [
            (2, Some(Account { id: 23, login: Box::from(b"other".as_slice()) }), Change::Suspended),
            (MISSING, None, Change::Deleted)
        ]
    );
    assert_eq!(
        h.request_lines(FORGE).as_slice(),
        [
            Box::from(b"GET /app/installations?per_page=100&page=1 HTTP/1.1".as_slice()),
            Box::from(b"GET /app/installations?per_page=100&page=2 HTTP/1.1".as_slice()),
            Box::from(b"GET /app/installations?per_page=100&page=1 HTTP/1.1".as_slice()),
        ]
    );
    assert_eq!(h.connected_count, 1);
}
#[test]
fn installation_login_bounds_accept_exactly_the_permitted_width() {
    skein_rows::check(
        [
            ("installation_login_at_name_bound_succeeds", (4, true)),
            ("installation_login_past_name_bound_fails_without_unkept", (5, false)),
        ],
        |(v0, v1)| name_bound(v0, v1),
    );
}

fn name_bound(width: usize, succeeds: bool) {
    let mut h = Harness::with(
        fixtures::limits(),
        skein_forge_connection::Shared { name_bytes: 4, ..fixtures::shared() },
        fixtures::github_settings(),
    );
    h.connected(FORGE);
    let head = br#"[{"id":1,"account":{"id":22,"login":""#;
    let tail = br#"","type":"Organization"},"created_at":"1970-01-01T00:00:01Z","suspended_at":null}]"#;
    let mut body = skein_lib::Writer::new(
        head.len().checked_add(width).expect("login length").checked_add(tail.len()).expect("JSON framing"),
    );
    body.put(head).expect("head");
    body.put(&fixtures::filled(width, b'x')).expect("name");
    body.put(tail).expect("tail");
    h.answer(FORGE, &fixtures::ok(&body.finish()));
    let events = changes(&mut h);
    assert_eq!(!events.is_empty(), succeeds);
    assert!(h.facts.as_ref().expect("facts").is_empty());
    assert_eq!(h.start(FORGE) == Start::Ready { cap: PAGE_CAP }, succeeds);
}
#[test]
fn failed_page_restarts_at_one_with_a_new_send_deadline() {
    let mut h = harness(3, &[]);
    h.run(SECOND);
    h.answer(FORGE, &fixtures::response_with_fields(200, LIVE, NEXT_PAGE));
    assert_eq!(h.component.next_deadline(), Some(Time::from_nanos(11_000_000_000)));
    h.answer(FORGE, &fixtures::status(503));
    h.run(SECOND);
    h.connected(FORGE);
    assert_eq!(
        h.request_lines(FORGE).as_slice(),
        [Box::from(b"GET /app/installations?per_page=100&page=1 HTTP/1.1".as_slice())]
    );
    assert_eq!(h.component.next_deadline(), Some(Time::from_nanos(12_000_000_000)));
}

#[test]
fn changed_acceptance_during_startup_mint_reads_the_latest_set() {
    let mut h = harness(3, &[1]);
    h.answer(FORGE, &fixtures::ok(LIVE));
    accepted(&mut h, &[2, MISSING]);
    h.answer(FORGE, &fixtures::response(201, FULL));
    h.answer(FORGE, &fixtures::ok(OTHER));
    assert_eq!(h.start(FORGE), Start::Ready { cap: PAGE_CAP });
    assert_eq!(
        changes(&mut h).as_ref(),
        [
            (1, Some(account()), Change::Deleted),
            (2, Some(Account { id: 23, login: Box::from(b"other".as_slice()) }), Change::Created),
            (MISSING, None, Change::Deleted),
        ]
    );
    assert!(h.git_tokens.as_ref().expect("tokens").is_empty());
    assert_eq!(h.connected_count, 1);
}
#[test]
fn ready_read_refusal_stops_once_per_connect() {
    let mut h = harness(3, &[]);
    h.answer(FORGE, &fixtures::ok(b"[]"));
    drop(changes(&mut h));
    accepted(&mut h, &[MISSING]);
    h.answer(FORGE, &fixtures::status(401));
    h.run(Duration::ZERO);
    assert_eq!(h.connected_count, 1);
    assert_eq!(h.stopped(), Some((FORGE, skein_forge_connection::Stopped::KeyRefused)));
    h.run(Duration::from_secs(100));
    assert!(changes(&mut h).is_empty());
}
