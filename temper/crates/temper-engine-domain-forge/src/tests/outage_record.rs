//! Forge-wide outage edges, seen through the client and the connector's connection events.
use super::*;
use crate::domain::outage::{behind, since, within, within_wall};
use jig_domain_core_vocabulary::waits::Unbounded;
use skein_forge::api::{Answer, Error, Op, Read};
use temper_client_protocol_wire::waits::THING_FORGE;

const SECOND: Duration = Duration::from_secs(1);
const SECOND_FORGE: skein_forge::api::Repository = skein_forge::api::Repository { forge: 2, ..REPO };

fn send(d: &mut Domain, clock: &Env<Limits>, event: Event) {
    let mut out = Queue::uncapped();
    step(d, clock, event, &mut out);
}

fn connection(d: &mut Domain, clock: &Env<Limits>, state: Connection) {
    send(d, clock, Event::Connection { forge: REPO.forge, state });
}

fn connected() -> Connection {
    Connection::Connected { id: 7, login: b"bot".as_slice().into() }
}

fn read(d: &mut Domain, clock: &Env<Limits>, repository: skein_forge::api::Repository) -> Token {
    let read = Read::Branch { branch: b"main".as_slice().into() };
    send(d, clock, Event::Client(skein_forge_client::Event::Read { owner: Token::new(17), repository, read }));
    let (call, op) = fixtures::next_at(d, clock);
    assert!(matches!(op, Op::Read(Read::Branch { .. })), "{op:?}");
    call
}

#[test]
fn away_starts_when_fresh_read_attempts_are_spent_and_counts_until_the_answer() {
    for error in [Error::Unavailable, Error::Timeout] {
        let mut d = fixtures::connected_domain();
        let mut clock = env();
        clock.wall = fixtures::wall_after(&clock, Duration::from_secs(100));
        let (before, wall_before) = (clock.now, clock.wall);
        let mut call = read(&mut d, &clock, REPO);
        for _ in 1..clock.limits.client.read_attempts {
            fixtures::answer_at(&mut d, &clock, call, Err(error));
            assert_eq!(since(&d, 1), None, "the client still has attempts");
            let backoff = clock.limits.client.backoff_max;
            fixtures::advance(&mut d, &mut clock, backoff);
            call = fixtures::next_at(&mut d, &clock).0;
        }
        fixtures::answer_at(&mut d, &clock, call, Err(error));
        assert_eq!(since(&d, 1), Some((clock.now, clock.wall)));
        assert_eq!(d.inspection_outage(1), Some(clock.wall));
        let gap = Duration::from_secs(6);
        assert_eq!(within(&d, 1, before, clock.now.saturating_add(gap)), gap, "an open outage runs to `to`");
        assert_eq!(within_wall(&d, 1, wall_before, fixtures::wall_after(&clock, gap)), gap);

        fixtures::advance(&mut d, &mut clock, gap);
        let call = read(&mut d, &clock, REPO);
        fixtures::answer_at(&mut d, &clock, call, Ok(Answer::Commit(fixtures::BASE)));
        assert_eq!(since(&d, 1), None);
        assert_eq!(d.inspection_outage(1), None);
        assert_eq!(within(&d, 1, before, clock.now.saturating_add(SECOND)), gap);
        assert_eq!(within_wall(&d, 1, wall_before, fixtures::wall_after(&clock, SECOND)), gap);
        assert_eq!(within(&d, 1, clock.now, before), Duration::ZERO);
    }
}

#[test]
fn only_the_same_forges_answer_ends_away_and_rate_refusal_does_not_start_it() {
    for refusal in [Error::Missing, Error::Forbidden] {
        let mut d = setup_domain(&configured(), false);
        let mut clock = env();
        clock.limits.client.read_attempts = 1;
        connection(&mut d, &clock, connected());
        send(&mut d, &clock, Event::Connection { forge: 2, state: connected() });
        let call = read(&mut d, &clock, REPO);
        fixtures::answer_at(&mut d, &clock, call, Err(Error::RateLimited { after: SECOND }));
        assert_eq!(since(&d, 1), None);
        fixtures::advance(&mut d, &mut clock, SECOND);
        let call = fixtures::next_at(&mut d, &clock).0;
        fixtures::answer_at(&mut d, &clock, call, Err(Error::Unavailable));
        let start = Some((clock.now, clock.wall));
        assert_eq!(since(&d, 1), start);

        let call = read(&mut d, &clock, SECOND_FORGE);
        fixtures::answer_at(&mut d, &clock, call, Ok(Answer::Commit(fixtures::BASE)));
        assert_eq!(since(&d, 1), start, "another forge answering does not end the outage");
        let call = read(&mut d, &clock, REPO);
        fixtures::answer_at(&mut d, &clock, call, Err(refusal));
        assert_eq!(since(&d, 1), None, "{refusal:?} is an answer");
    }
}

#[test]
fn connection_loss_and_not_connected_start_an_outage_but_connecting_is_not_one() {
    let mut d = domain();
    let mut clock = env();
    assert_eq!(since(&d, 1), None, "never connected is not evidence by itself");
    let call = read(&mut d, &clock, REPO);
    fixtures::answer_at(&mut d, &clock, call, Err(Error::NotConnected));
    assert_eq!(since(&d, 1), Some((clock.now, clock.wall)));

    fixtures::advance(&mut d, &mut clock, SECOND);
    connection(&mut d, &clock, connected());
    assert_eq!(since(&d, 1), None);

    let call = read(&mut d, &clock, REPO);
    connection(&mut d, &clock, Connection::NotConnected);
    let lost = Some((clock.now, clock.wall));
    assert_eq!(since(&d, 1), lost);
    fixtures::advance(&mut d, &mut clock, SECOND);
    fixtures::answer_at(&mut d, &clock, call, Ok(Answer::Commit(fixtures::BASE)));
    assert_eq!(since(&d, 1), lost, "a reply to a call already out does not restore access");

    connection(&mut d, &clock, Connection::Connecting);
    assert_eq!(since(&d, 1), None);
    let call = read(&mut d, &clock, REPO);
    fixtures::answer_at(&mut d, &clock, call, Err(Error::NotConnected));
    assert_eq!(since(&d, 1), None, "a caller can time out while the connection is still being set up");
    connection(&mut d, &clock, Connection::Stopped { reason: b"connect failed".as_slice().into() });
    assert_eq!(since(&d, 1), Some((clock.now, clock.wall)));
    connection(&mut d, &clock, connected());
    assert_eq!(since(&d, 1), None);
}

#[test]
fn the_thirty_third_outage_joins_only_the_two_oldest() {
    let mut d = fixtures::connected_domain();
    let mut clock = env();
    let (first, wall_first) = (clock.now, clock.wall);
    for _ in 0_u32..33 {
        connection(&mut d, &clock, Connection::NotConnected);
        fixtures::advance(&mut d, &mut clock, SECOND);
        connection(&mut d, &clock, connected());
        fixtures::advance(&mut d, &mut clock, SECOND);
    }
    assert_eq!(within(&d, 1, first, clock.now), Duration::from_secs(34));
    assert_eq!(within_wall(&d, 1, wall_first, clock.wall), Duration::from_secs(34));
    let at = |seconds| first.saturating_add(Duration::from_secs(seconds));
    assert_eq!(within(&d, 1, at(1), at(2)), SECOND, "the oldest gap is counted too");
    assert_eq!(within(&d, 1, at(3), at(4)), Duration::ZERO, "no other gap is counted");
    assert_eq!(within(&d, 1, at(65), at(66)), Duration::ZERO, "the record ends with the last outage");
}

#[test]
fn a_restored_connector_has_no_outage_until_it_observes_its_own() {
    let mut before = fixtures::adopted_domain();
    let mut clock = env();
    connection(&mut before, &clock, Connection::NotConnected);
    assert_eq!(since(&before, 1), Some((clock.now, clock.wall)));

    clock.now = clock.now.saturating_add(SECOND);
    clock.wall = fixtures::wall_after(&clock, SECOND);
    let mut d = domain();
    d.restore_begin(clock.wall);
    send(&mut d, &clock, Event::Restore { record: Stored::Repository(adopted()) });
    send(&mut d, &clock, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    send(&mut d, &clock, Event::CatchUp);
    assert_eq!(since(&d, 1), None);
    assert_eq!(within(&d, 1, Time::from_nanos(0), clock.now), Duration::ZERO);
    let call = read(&mut d, &clock, REPO);
    fixtures::answer_at(&mut d, &clock, call, Err(Error::NotConnected));
    assert_eq!(since(&d, 1), Some((clock.now, clock.wall)));
}

#[test]
fn a_wait_behind_an_outage_names_the_forge_and_the_later_start() {
    let mut d = fixtures::connected_domain();
    let clock = env();
    let step = 42;
    assert_eq!(behind(&d, 1, step, Wall::EPOCH), None);
    connection(&mut d, &clock, Connection::NotConnected);
    let later = fixtures::wall_after(&clock, SECOND);
    for (own, start) in [(Wall::EPOCH, clock.wall), (later, later)] {
        let report = step_wait(step, start, ReportedBound::None(Unbounded::Outage), &[wait_thing(THING_FORGE, 1)]);
        assert_eq!(behind(&d, 1, step, own), Some(report));
    }
    connection(&mut d, &clock, connected());
    assert_eq!(behind(&d, 1, step, later), None);
}

#[test]
fn an_unanswered_repository_scan_records_an_outage_without_a_procedure() {
    let mut d = fixtures::adopted_domain();
    let clock = env();
    let item = Name { what: What::Issue(1), ..branch() };
    send(&mut d, &clock, Event::Names { task: 1, resources: Box::new([item]) });
    let (mut call, mut op) = fixtures::next_at(&mut d, &clock);
    if matches!(op, Op::Read(Read::Item { .. })) {
        fixtures::answer_at(&mut d, &clock, call, Err(Error::Missing));
        (call, op) = fixtures::next_at(&mut d, &clock);
    }
    assert!(matches!(op, Op::Read(Read::Items { .. })), "{op:?}");
    fixtures::answer_at(&mut d, &clock, call, Err(Error::Unavailable));
    assert_eq!(since(&d, 1), Some((clock.now, clock.wall)));
}
