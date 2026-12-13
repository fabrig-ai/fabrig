//! Job logs follow listed and learned origins, without carrying the forge's access.
use skein_forge::{
    api::{self, Answer, Error, Op, Read},
    github::redirect::{Family, Origin, RESULTS},
};
use skein_forge_connection::seam::Access;
use skein_forge_connection::{Event, Fact, Request, settings::LogOrigin};
use skein_forge_machine_world::hand::{self as f, FORGE, Harness, REPO};
use skein_lib::{Duration, List};
use std::boxed::Box;

const LOG_ENDPOINT: u16 = 2;
const LOG_PORT: u16 = 8080;
const LOG_HOST: &[u8] = b"logs.example.test";
// The fixture's log retention, independent of the component's bound.
const TAIL_BYTES: u32 = 4;
const METADATA: &[u8] =
    br#"{"id":11,"run_id":22,"run_attempt":2,"head_sha":"0000000000000000000000000000000000000000","steps":[]}"#;
fn attempt() -> api::JobAttempt {
    api::JobAttempt { head: [0; 32], run: 22, job: 11, attempt: 2 }
}
fn job() -> Op {
    Op::Read(Read::Job { part: api::LogPart::End, attempt: attempt(), max_bytes: TAIL_BYTES })
}
fn origin(host: &[u8]) -> Origin {
    Origin { tls: false, host: Box::from(host), port: LOG_PORT }
}
fn configured() -> LogOrigin {
    LogOrigin { origin: origin(LOG_HOST), address: skein_io::Addr::Ip(([127, 0, 0, 1], LOG_PORT).into()) }
}
fn settings() -> skein_forge_connection::Settings {
    let mut settings = f::github_settings();
    let forge = settings.forges.get_mut(0).expect("forge");
    forge.access = None;
    forge.log_origins = List::with_capacity(f::limits().log_origins);
    forge.log_origins.push(configured()).expect("origin bound");
    settings
}
fn harness(settings: skein_forge_connection::Settings) -> Harness {
    ready(Harness::new(settings))
}
fn added_harness(origins: List<LogOrigin>) -> Harness {
    let mut h = Harness::new(settings());
    let mut forge = settings().forges.into_boxed().into_iter().next().expect("forge");
    forge.log_origins = origins;
    h.send(Request::Remove { forge: FORGE });
    h.send(Request::Add(forge));
    ready(h)
}
fn ready(mut h: Harness) -> Harness {
    let api = *h.endpoints.get(0).expect("API endpoint");
    // The API and the distinct addresses of the origins used by each scenario.
    h.endpoints = List::with_capacity(5);
    h.endpoints.push(api).expect("API endpoint");
    h.endpoints.push((configured().address, LOG_ENDPOINT)).expect("log endpoint");
    h.component.test_calls_ready(f::app_access(skein_fake_forge_github::keys::KEYS.first().expect("test key"), 7, 9));
    f::github_account(&mut h, 1, 22, b"acme", b"artificial-full-one");
    f::github_repository(&mut h, REPO, 22);
    h
}
fn redirect(host: &[u8]) -> Box<[u8]> {
    let mut fields = skein_lib::Writer::new(
        b"Location: http://"
            .len()
            .checked_add(host.len())
            .expect("fixture host")
            .checked_add(b":8080/job.txt?signature=artificial\r\n".len())
            .expect("fixture fields"),
    );
    fields.put(b"Location: http://").expect("fixture head");
    fields.put(host).expect("fixture head");
    fields.put(b":8080/job.txt?signature=artificial\r\n").expect("fixture head");
    f::response_with_fields(302, b"", &fields.finish())
}
fn log_read(h: &mut Harness, call: u64) {
    h.call(call, REPO, job());
    h.run(Duration::ZERO);
    if h.connections_for(FORGE) == 1 && h.request_lines(FORGE).is_empty() {
        h.connected(FORGE);
    }
    h.answer(FORGE, &f::ok(METADATA));
    h.run(Duration::ZERO);
}
fn follow(h: &mut Harness) {
    log_read(h, 1);
    h.answer(FORGE, &redirect(b"LOGS.EXAMPLE.TEST"));
    h.run(Duration::ZERO);
    h.connected(LOG_ENDPOINT);
}
fn followed() -> Harness {
    let mut h = harness(settings());
    follow(&mut h);
    h
}
#[expect(clippy::needless_pass_by_value, reason = "the scripted scenario consumes its expected answer")]
fn terminal(h: &mut Harness, call: u64, cost: u32, result: Result<Answer, Error>) {
    h.run(Duration::ZERO);
    let answer = h.answered(call).expect("one terminal");
    assert_eq!((answer.cost, &answer.result), (cost, &result));
}
fn origins(h: &Harness) -> List<Origin> {
    let mut said = List::with_capacity(32);
    for event in h.facts.as_ref().expect("facts") {
        if let Event::Fact { fact: Fact::Origin { origin }, .. } = event {
            said.push(origin.clone()).expect("fixture facts");
        }
    }
    said
}
#[test]
fn configured_origin_matches_case_and_keeps_only_tail() {
    let mut h = followed();
    assert!(f::contains(&h.request_bytes(LOG_ENDPOINT), b"GET /job.txt?signature=artificial HTTP/1.1\r\n"));
    assert!(f::contains(&h.request_bytes(LOG_ENDPOINT), b"Host: logs.example.test:8080\r\n"));
    h.answer(LOG_ENDPOINT, &f::ok(b"0123456789"));
    terminal(
        &mut h,
        1,
        3,
        Ok(Answer::Job { attempt: attempt(), step: None, log: Box::from(*b"6789"), truncated: true }),
    );
    assert!(origins(&h).is_empty());
}
#[test]
fn appended_origin_follows_without_retrying_an_earlier_refusal() {
    let mut h = added_harness(List::with_capacity(0));
    h.call(1, REPO, job());
    terminal(&mut h, 1, 0, Err(Error::Refused));
    h.send(Request::LogOrigin { forge: FORGE, origin: configured() });
    log_read(&mut h, 2);
    h.answer(FORGE, &redirect(b"LOGS.EXAMPLE.TEST"));
    h.run(Duration::ZERO);
    h.connected(LOG_ENDPOINT);
    h.answer(LOG_ENDPOINT, &f::ok(b"0123456789"));
    terminal(
        &mut h,
        2,
        3,
        Ok(Answer::Job { attempt: attempt(), step: None, log: Box::from(*b"6789"), truncated: true }),
    );
    let deadline = h.env.limits.deadline;
    h.run(deadline);
    terminal(&mut h, 1, 0, Err(Error::Refused));
    assert!(origins(&h).is_empty());
}

#[test]
fn appended_origin_keeps_the_first_origins_pool_and_index() {
    const SECOND_ENDPOINT: u16 = 3;
    let mut initial = List::with_capacity(1);
    initial.push(configured()).expect("first origin");
    let mut h = added_harness(initial);
    follow(&mut h);
    h.answer(LOG_ENDPOINT, &f::ok(b"log"));
    h.run(Duration::ZERO);
    let opened = h.connections_opened();
    let second = LogOrigin {
        origin: origin(b"other.example.test"),
        address: skein_io::Addr::Ip(([127, 0, 0, 2], LOG_PORT).into()),
    };
    h.endpoints.push((second.address, SECOND_ENDPOINT)).expect("second endpoint");
    h.send(Request::LogOrigin { forge: FORGE, origin: second });
    log_read(&mut h, 2);
    h.answer(FORGE, &redirect(LOG_HOST));
    h.run(Duration::ZERO);
    h.answer(LOG_ENDPOINT, &f::ok(b"log"));
    terminal(
        &mut h,
        2,
        3,
        Ok(Answer::Job { attempt: attempt(), step: None, log: Box::from(*b"log"), truncated: false }),
    );
    assert_eq!(h.connections_opened(), opened);
    assert_eq!(h.connections_for(LOG_ENDPOINT), 1);
    log_read(&mut h, 3);
    h.answer(FORGE, &redirect(b"other.example.test"));
    h.run(Duration::ZERO);
    h.connected(SECOND_ENDPOINT);
    assert!(f::contains(&h.request_bytes(SECOND_ENDPOINT), b"Host: other.example.test:8080\r\n"));
    h.answer(SECOND_ENDPOINT, &f::ok(b"next"));
    terminal(
        &mut h,
        3,
        3,
        Ok(Answer::Job { attempt: attempt(), step: None, log: Box::from(*b"next"), truncated: false }),
    );
}

#[test]
fn appending_preserves_the_said_origins_queue_and_its_order() {
    let mut h = harness(settings());
    for (call, host) in [(1, b"one.test".as_slice()), (2, b"two.test")] {
        log_read(&mut h, call);
        h.answer(FORGE, &redirect(host));
        terminal(&mut h, call, 2, Err(Error::Refused));
    }
    let mut appended = configured();
    appended.origin = origin(b"ONE.TEST");
    h.send(Request::LogOrigin { forge: FORGE, origin: appended });
    let remembered = h.component.test_github().said_origins.iter().cloned().collect::<Box<[_]>>();
    assert_eq!(remembered.as_ref(), &[origin(b"one.test"), origin(b"two.test")]);
    for (call, host) in [(3, b"two.test".as_slice()), (4, b"three.test"), (5, b"two.test")] {
        log_read(&mut h, call);
        h.answer(FORGE, &redirect(host));
        terminal(&mut h, call, 2, Err(Error::Refused));
    }
    log_read(&mut h, 6);
    h.answer(FORGE, &redirect(b"one.test"));
    h.run(Duration::ZERO);
    h.connected(LOG_ENDPOINT);
    h.answer(LOG_ENDPOINT, &f::ok(b"log"));
    terminal(
        &mut h,
        6,
        3,
        Ok(Answer::Job { attempt: attempt(), step: None, log: Box::from(*b"log"), truncated: false }),
    );
    assert_eq!(origins(&h).as_slice(), &[origin(b"one.test"), origin(b"two.test"), origin(b"three.test")]);
}

#[test]
fn followed_bytes_carry_no_authorization_range_or_forge_secret() {
    let mut h = harness(settings());
    // All values are public fixture material: no deployed credential is read.
    let key = skein_fake_forge_github::keys::KEYS.first().expect("public test key");
    let jwt = h
        .component
        .test_github_bearer(
            7,
            &skein_lib::Secret::new(Box::from(*key)),
            skein_lib::Wall::EPOCH,
            Duration::from_secs(10),
        )
        .expect("fixture JWT")
        .clone();
    follow(&mut h);
    // Calibration: the API's own requests carry the installation token.
    let api = h.request_bytes(FORGE);
    assert!(f::contains(&api, b"Authorization: "));
    assert!(f::contains(&api, b"artificial-full-one"));
    let bytes = h.request_bytes(LOG_ENDPOINT);
    for secret in [b"Authorization:".as_slice(), b"Range:", b"artificial-full-one", key, jwt.expose()] {
        assert!(!f::contains(&bytes, secret));
    }
    assert!(f::contains(&bytes, b"User-Agent: "));
    assert!(f::contains(&bytes, b"Accept: "));
}
#[test]
fn api_and_origin_connections_return_to_separate_pools() {
    let mut h = followed();
    h.answer(LOG_ENDPOINT, &f::ok(b"log"));
    h.run(Duration::ZERO);
    let opened = h.connections_opened();
    log_read(&mut h, 2);
    h.answer(FORGE, &redirect(LOG_HOST));
    h.run(Duration::ZERO);
    h.answer(LOG_ENDPOINT, &f::ok(b"log"));
    terminal(
        &mut h,
        2,
        3,
        Ok(Answer::Job { attempt: attempt(), step: None, log: Box::from(*b"log"), truncated: false }),
    );
    assert_eq!(h.connections_opened(), opened);
    assert_eq!(h.connections_for(FORGE), 1);
    assert_eq!(h.connections_for(LOG_ENDPOINT), 1);
}
const SA1: &[u8] = b"productionresultssa1.blob.core.windows.net";
const SA2: &[u8] = b"productionresultssa2.blob.core.windows.net";
const SA3: &[u8] = b"productionresultssa3.blob.core.windows.net";
const SA1_ENDPOINT: u16 = 3;
const SA2_ENDPOINT: u16 = 4;
const SA3_ENDPOINT: u16 = 5;

fn family_harness(listed: bool) -> Harness {
    let mut settings = settings();
    let forge = settings.forges.get_mut(0).expect("GitHub fixture");
    if !listed {
        forge.log_origins.clear();
    }
    forge.log_family = Some(Family { tls: false, port: LOG_PORT, ..RESULTS });
    // One API connection and room for two origin connections (or three live calls).
    let mut shared = f::shared();
    shared.calls = 3;
    let mut limits = f::limits();
    limits.connections = shared.calls;
    limits.kept_bytes = u64::from(shared.calls) * u64::from(shared.answer_bytes);
    let mut h = ready(Harness::with(limits, shared, settings));
    for (endpoint, octet) in [(SA1_ENDPOINT, 2), (SA2_ENDPOINT, 3), (SA3_ENDPOINT, 4)] {
        let address = skein_io::Addr::Ip(([127, 0, 0, octet], LOG_PORT).into());
        h.endpoints.push((address, endpoint)).expect("family endpoints");
    }
    h
}

fn redirect_job(h: &mut Harness, call: u64, host: &[u8]) {
    log_read(h, call);
    h.answer(FORGE, &redirect(host));
    h.run(Duration::ZERO);
}

fn resolve_job(h: &mut Harness, endpoint: u16, host: &[u8]) {
    let (address, _) = h.endpoints.iter().find(|(_, id)| *id == endpoint).expect("origin address");
    h.send(Request::LogOrigin { forge: FORGE, origin: LogOrigin { origin: origin(host), address: *address } });
    h.run(Duration::ZERO);
    h.connected(endpoint);
}

fn log_answer(h: &mut Harness, call: u64, endpoint: u16) {
    h.answer(endpoint, &f::ok(b"log"));
    terminal(h, call, 3, Ok(Answer::Job { attempt: attempt(), step: None, log: Box::from(*b"log"), truncated: false }));
}

#[test]
fn learning_evicts_the_origin_least_recently_named_and_closes_its_pool() {
    let mut h = family_harness(false);
    for (call, host, endpoint) in [(1, SA1, SA1_ENDPOINT), (2, SA2, SA2_ENDPOINT)] {
        redirect_job(&mut h, call, host);
        resolve_job(&mut h, endpoint, host);
        log_answer(&mut h, call, endpoint);
    }
    let opened = h.connections_opened();
    redirect_job(&mut h, 3, SA1);
    log_answer(&mut h, 3, SA1_ENDPOINT);
    assert_eq!(h.connections_opened(), opened);

    redirect_job(&mut h, 4, SA3);
    assert_eq!(h.connections_for(SA2_ENDPOINT), 0, "evicted origin's idle connection closed");
    assert_eq!(h.connections_for(SA1_ENDPOINT), 1, "retouched origin's connection kept");
    resolve_job(&mut h, SA3_ENDPOINT, SA3);
    log_answer(&mut h, 4, SA3_ENDPOINT);

    redirect_job(&mut h, 5, SA1);
    log_answer(&mut h, 5, SA1_ENDPOINT);
    redirect_job(&mut h, 6, SA2);
    assert!(h.answered(6).is_none());
    assert_eq!(
        h.resolves.as_slice(),
        &[(FORGE, origin(SA1)), (FORGE, origin(SA2)), (FORGE, origin(SA3)), (FORGE, origin(SA2))]
    );
    h.send(Request::Unresolved { forge: FORGE, origin: origin(SA2) });
    terminal(&mut h, 6, 2, Err(Error::Refused));
    assert!(origins(&h).is_empty());
}

#[test]
fn learning_evicts_only_learned_origins_not_listed_ones() {
    let mut h = family_harness(true);
    for (call, host, endpoint) in [(1, SA1, SA1_ENDPOINT), (2, SA2, SA2_ENDPOINT)] {
        redirect_job(&mut h, call, host);
        resolve_job(&mut h, endpoint, host);
        log_answer(&mut h, call, endpoint);
    }
    assert_eq!(h.connections_for(SA1_ENDPOINT), 0);
    redirect_job(&mut h, 3, LOG_HOST);
    h.connected(LOG_ENDPOINT);
    log_answer(&mut h, 3, LOG_ENDPOINT);
    redirect_job(&mut h, 4, SA1);
    assert_eq!(h.resolves.as_slice(), &[(FORGE, origin(SA1)), (FORGE, origin(SA2)), (FORGE, origin(SA1))]);
    h.send(Request::Unresolved { forge: FORGE, origin: origin(SA1) });
    terminal(&mut h, 4, 2, Err(Error::Refused));
    assert!(origins(&h).is_empty());
}

#[test]
fn learning_refuses_when_following_and_waiting_calls_hold_all_slots() {
    let mut h = family_harness(false);
    redirect_job(&mut h, 1, SA1);
    resolve_job(&mut h, SA1_ENDPOINT, SA1);
    redirect_job(&mut h, 2, SA2);
    assert!(h.answered(1).is_none() && h.answered(2).is_none());

    redirect_job(&mut h, 3, SA3);
    terminal(&mut h, 3, 2, Err(Error::Refused));
    assert_eq!(h.resolves.as_slice(), &[(FORGE, origin(SA1)), (FORGE, origin(SA2))]);
    assert!(origins(&h).is_empty());
    log_answer(&mut h, 1, SA1_ENDPOINT);
    resolve_job(&mut h, SA2_ENDPOINT, SA2);
    log_answer(&mut h, 2, SA2_ENDPOINT);
}

#[test]
fn said_origins_forget_the_oldest_first() {
    let mut h = harness(settings());
    for (call, host) in
        [(1, b"one.test".as_slice()), (2, b"two.test"), (3, b"three.test"), (4, b"two.test"), (5, b"one.test")]
    {
        log_read(&mut h, call);
        h.answer(FORGE, &redirect(host));
        terminal(&mut h, call, 2, Err(Error::Refused));
    }
    assert_eq!(
        origins(&h).as_slice(),
        &[origin(b"one.test"), origin(b"two.test"), origin(b"three.test"), origin(b"one.test")]
    );
}
#[test]
fn original_deadline_covers_follow_before_and_after_its_write() {
    for (connected, cost) in [(false, 2), (true, 3)] {
        let mut h = harness(settings());
        log_read(&mut h, 1);
        h.run(Duration::from_secs(1));
        h.answer(FORGE, &redirect(LOG_HOST));
        h.run(Duration::ZERO);
        if connected {
            h.connected(LOG_ENDPOINT);
        }
        let deadline = h.env.limits.deadline;
        h.run(Duration::from_nanos(deadline.as_nanos().saturating_sub(Duration::from_secs(1).as_nanos())));
        terminal(&mut h, 1, cost, Err(Error::Timeout));
    }
}
#[test]
fn an_empty_origin_list_reads_no_job_log() {
    let mut settings = settings();
    settings.forges.get_mut(0).expect("forge").log_origins.clear();
    let mut h = harness(settings);
    h.call(1, REPO, job());
    terminal(&mut h, 1, 0, Err(Error::Refused));
    assert_eq!(h.connections_opened(), 0);
}

#[test]
fn unconfigured_origin_fails_before_its_api_body_arrives() {
    let mut h = harness(settings());
    log_read(&mut h, 1);
    h.answer(FORGE, b"HTTP/1.1 302 Found\r\nLocation: http://other.test:8080/job\r\nContent-Length: 1000\r\n\r\n");
    terminal(&mut h, 1, 2, Err(Error::Refused));
    assert_eq!(origins(&h).as_slice(), &[origin(b"other.test")]);
    let deadline = h.env.limits.deadline;
    h.run(deadline);
    assert_eq!(h.connections_for(FORGE), 0);
}

#[test]
fn said_origin_keeps_the_dialects_complete_bounded_host() {
    // The landed redirect parser bounds host by Location, not DNS's 253 bytes.
    const HOST_BYTES: usize = 254;
    let host = [b'a'; HOST_BYTES];
    let mut h = harness(settings());
    log_read(&mut h, 1);
    h.answer(FORGE, &redirect(&host));
    terminal(&mut h, 1, 2, Err(Error::Refused));
    assert_eq!(origins(&h).as_slice(), &[origin(&host)]);
}
