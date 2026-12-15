use super::{fixtures as f, wall};
use crate::{
    delivery::Endpoint,
    service::{Outcome, Request, Service},
};
use skein_forge::github::{
    self,
    delivery::{Account, Change, Ci, Delivery, Pull},
    document::{Document, Kind, Row},
    log,
};
use skein_lib::{Duration, List, ReplyTo, Token};
fn request(
    service: &mut Service,
    target: &[u8],
    validator: Option<&[u8]>,
    now: skein_lib::Wall,
) -> crate::service::Response {
    let jwt = f::authorization(super::app().key, 1000, 1600);
    let Outcome::Reply(reply) = service.request(
        &Request {
            method: github::request::Method::Get,
            target,
            authorization: Some(jwt.expose()),
            version: Some(github::pin::API_VERSION.as_bytes()),
            agent: true,
            body: b"",
            validator,
        },
        now,
        ReplyTo::new(Token::new(1)),
    ) else {
        panic!("local log response")
    };
    reply
}
fn rows(reply: &crate::service::Response) -> List<log::Row> {
    assert_eq!(reply.status, 200);
    let mut bounds = f::limits().github;
    bounds.inner = 16;
    let (rows, doc) = f::decode_body(Kind::LogRows, &reply.body, &bounds);
    assert_eq!(doc, Document::Rows);
    let mut result = List::with_capacity(100);
    for row in &rows {
        let Row::Log(row) = row else { panic!("log row") };
        result.push(row.clone()).unwrap();
    }
    result
}
pub(super) fn values() -> List<Delivery> {
    let mut values = List::with_capacity(16);
    for value in [
        Delivery::Other,
        Delivery::Push {
            repository: 2,
            branch: f::boxed(b"main"),
            after: crate::reads::commit(1),
            deleted: false,
            sender: 9,
        },
        Delivery::Pull { repository: 2, number: 3, action: Pull { action: f::boxed(b"enqueued"), reason: None } },
        Delivery::Pull {
            repository: 2,
            number: 3,
            action: Pull { action: f::boxed(b"dequeued"), reason: Some(f::boxed(b"CI_FAILURE")) },
        },
    ] {
        values.push(value).unwrap();
    }
    for event in [Ci::ChecksRequested, Ci::Destroyed] {
        values.push(Delivery::Ci { repository: 2, commit: crate::reads::commit(1), event }).unwrap();
    }
    for change in [
        Change::Created,
        Change::Deleted,
        Change::Suspended,
        Change::Unsuspended,
        Change::Repositories,
        Change::Renamed { login: f::boxed(b"acme") },
    ] {
        values
            .push(Delivery::Installation {
                installation: 1,
                account: Account { id: 22, login: f::boxed(b"acme") },
                change,
            })
            .unwrap();
    }
    values
}
#[test]
fn github_fake_delivery_sources_render_signed_payloads_and_omit_global_ids() {
    let mut runs = List::with_capacity(2);
    for _ in 0_u32..2 {
        let mut config = f::config();
        config.deliveries.endpoint =
            Some(Endpoint { host: f::boxed(b"127.0.0.1:8080"), target: f::boxed(b"/hooks/1") });
        let mut limits = f::limits();
        limits.github.inner = 16;
        let mut service = Service::new(config, &limits, 17).unwrap();
        let mut seen = List::with_capacity(16);
        for value in &values() {
            let (id, post) = service.release(value.clone(), Some(1), wall(1200)).unwrap();
            let post = post.unwrap();
            assert!((1_000_000_000_000_000_000..=9_999_999_999_999_999_999).contains(&id));
            let signature = github::delivery::sign(super::app().webhook.expose(), &post.body);
            assert!(github::delivery::verify(super::app().webhook.expose(), &post.body, &signature));
            assert!(skein_lib::bytes::find(&post.head, &signature).is_some());
            seen.push((id, post.head, post.body)).unwrap();
        }
        let listed = rows(&request(&mut service, b"/app/hook/deliveries?per_page=16", None, wall(1203)));
        assert_eq!(listed.len(), 12);
        for row in &listed {
            if [b"ping".as_slice(), b"installation", b"installation_repositories"].contains(&row.event.as_ref()) {
                assert_eq!((row.installation_id, row.repository_id), (None, None));
            }
            let target = crate::answers::finish(
                128,
                &crate::answers::Body::Parts(&[b"/app/hook/deliveries/", skein_lib::Decimal::of(row.id).as_bytes()]),
            )
            .unwrap();
            let reply = request(&mut service, &target, None, wall(1203));
            let (_, doc) = f::decode_with(
                github::decode::log_delivery_decoder(&row.event, &f::limits().github),
                &reply.body,
                &f::limits().github,
            );
            let Document::Delivery(logged) = doc else { panic!("logged payload") };
            for (id, _, body) in &seen {
                if *id == row.id {
                    assert_eq!(
                        github::delivery::decode(&logged.event, body, &f::limits().github).unwrap(),
                        logged.delivery
                    );
                }
            }
        }
        runs.push(seen).unwrap();
    }
    assert_eq!(runs.get(0), runs.get(1));
}
#[test]
fn github_fake_log_pages_visibility_retention_and_validator() {
    let mut config = f::config();
    config.deliveries.log_entries = 3;
    config.deliveries.log_min = Duration::from_secs(2);
    config.deliveries.log_max = Duration::from_secs(2);
    config.deliveries.log_keep = Duration::from_secs(10);
    let mut service = Service::new(config, &f::limits(), 19).unwrap();
    let initial = request(&mut service, b"/app/hook/deliveries?per_page=1", None, wall(1200));
    assert!(rows(&initial).is_empty());
    let etag = initial.etag.unwrap();
    let (first, post) = service.release(Delivery::Other, None, wall(1200)).unwrap();
    assert!(post.is_none());
    assert_eq!(request(&mut service, b"/app/hook/deliveries?per_page=1", Some(&etag), wall(1201)).status, 304);
    let changed = request(&mut service, b"/app/hook/deliveries?per_page=1", Some(&etag), wall(1202));
    let listed = rows(&changed);
    assert_eq!(listed.get(0).unwrap().id, first);
    assert_eq!(listed.get(0).unwrap().status_code, 502);
    assert_eq!(listed.get(0).unwrap().delivered_at, wall(1200));
    let etag = changed.etag.unwrap();
    let hit = request(&mut service, b"/app/hook/deliveries?per_page=1", Some(&etag), wall(1202));
    assert_eq!(hit.status, 304);
    assert!(hit.body.is_empty());
    let (second, _) = service.redeliver(first, wall(1202)).unwrap();
    let page = request(&mut service, b"/app/hook/deliveries?per_page=1", None, wall(1204));
    assert_eq!(rows(&page).get(0).unwrap().id, second);
    assert!(rows(&page).get(0).unwrap().redelivery);
    let link = page.link.unwrap();
    let start = skein_lib::bytes::find(&link, b"?").unwrap();
    let end = skein_lib::bytes::find(&link, b">").unwrap();
    let target =
        crate::answers::finish(256, &crate::answers::Body::Parts(&[b"/app/hook/deliveries", &link[start..end]]))
            .unwrap();
    assert_eq!(rows(&request(&mut service, &target, None, wall(1204))).get(0).unwrap().id, first);
    for _ in 0_u32..8 {
        service.release(Delivery::Other, None, wall(1204)).unwrap();
    }
    assert_eq!(rows(&request(&mut service, b"/app/hook/deliveries?per_page=8", None, wall(1206))).len(), 3);
    assert!(rows(&request(&mut service, &target, None, wall(1206))).is_empty());
    assert!(rows(&request(&mut service, b"/app/hook/deliveries?per_page=8", None, wall(1214))).is_empty());
}
#[test]
fn shutdown_keeps_listed_rows_and_retires_pending_and_late_visibility() {
    let mut config = f::config();
    config.deliveries.log_entries = 2;
    config.deliveries.log_min = Duration::from_secs(2);
    config.deliveries.log_max = Duration::from_secs(2);
    config.deliveries.log_keep = Duration::from_secs(10);
    let mut service = Service::new(config, &f::limits(), 19).unwrap();
    let (listed, _) = service.release(Delivery::Other, None, wall(1200)).unwrap();
    let before = request(&mut service, b"/app/hook/deliveries?per_page=8", None, wall(1202));
    assert_eq!(rows(&before).get(0).unwrap().id, listed);
    service.release(Delivery::Other, None, wall(1202)).unwrap();
    assert_eq!(service.next_deadline(), Some(wall(1204)));
    service.shutdown();
    service.shutdown();
    assert_eq!(service.next_deadline(), None);
    // An accepted request can still produce a delivery; a full closed log keeps its listed rows.
    service.release(Delivery::Other, None, wall(1203)).unwrap();
    service.poll(wall(1215));
    assert_eq!(service.next_deadline(), None, "late records cannot rearm visibility");
    let after = request(&mut service, b"/app/hook/deliveries?per_page=8", None, wall(1215));
    assert_eq!(after.body, before.body, "listed rows stay, pending rows stay hidden after their due time");
    assert_eq!(after.etag, before.etag);
}

#[test]
fn github_fake_delivery_log_refuses_after_key_revocation() {
    let mut service = Service::new(f::config(), &f::limits(), 1).unwrap();
    let (id, _) = service.release(Delivery::Other, None, wall(1200)).unwrap();
    service.revoke_key();
    let target = github::request::encode(
        &github::request::Request::LogDelivery { id, event: Box::new([]) },
        &f::limits().github,
    )
    .unwrap()
    .target;
    for target in [f::boxed(b"/app/hook/deliveries?per_page=1"), target] {
        assert_eq!(request(&mut service, &target, None, wall(1203)).status, 401);
    }
}

#[test]
fn github_fake_delivery_choices_are_checked_before_allocation() {
    for case in 0_u32..10 {
        let mut config = f::config();
        match case {
            0 => config.deliveries.log_entries = 0,
            1 => config.deliveries.log_entries = 65,
            2 => config.deliveries.log_min = Duration::from_secs(3),
            3 => config.deliveries.payload_size = 32769,
            4 => {
                config.deliveries.endpoint =
                    Some(Endpoint { host: f::boxed(b"192.0.2.1:8080"), target: f::boxed(b"/hooks/1") });
            }
            5 => {
                config.deliveries.endpoint =
                    Some(Endpoint { host: f::boxed(b"127.0.0.1:8080"), target: f::boxed(b"/hooks/1\r\n") });
            }
            6 => config.deliveries.payload_size = 32768,
            7 => config.rate_quota = 0,
            8 => config.rate_window = Duration::ZERO,
            9 => config.deliveries.update_min = Duration::from_secs(3),
            _ => unreachable!("table cases"),
        }
        assert_eq!(Service::new(config, &f::limits(), 1).unwrap_err(), crate::Problem::Limits);
    }
}

#[test]
fn github_fake_delivery_payload_choice_reaches_the_dialects_oversize_path() {
    let mut config = f::config();
    config.deliveries.payload_size = 5000;
    let mut service = Service::new(config, &f::limits(), 1).unwrap();
    let (id, _) = service
        .release(
            Delivery::Issue { repository: 2, number: 3, body: skein_forge::text::Body::Kept(f::boxed(b"hello")) },
            Some(1),
            wall(1200),
        )
        .unwrap();
    let target = github::request::encode(
        &github::request::Request::LogDelivery { id, event: Box::new([]) },
        &f::limits().github,
    )
    .unwrap()
    .target;
    let response = request(&mut service, &target, None, wall(1203));
    assert_eq!(response.status, 200);
    assert!(response.body.len() > usize::try_from(f::limits().github.body_bytes).unwrap());
    let mut small = f::limits().github;
    small.writer.length = 8192;
    let sent = github::server::encode(
        &Delivery::Issue { repository: 2, number: 3, body: skein_forge::text::Body::Kept(f::boxed(&[b'x'; 5000])) },
        &github::limits::Limits { body_bytes: 6000, ..small },
    )
    .unwrap();
    let Delivery::Issue { body: skein_forge::text::Body::Long(_), .. } =
        github::delivery::decode(sent.event, &sent.body, &f::limits().github).unwrap()
    else {
        panic!("oversize issue body")
    };
}

#[test]
fn github_fake_installation_lifecycle_releases_events() {
    let mut service = Service::new(f::config(), &f::limits(), 23).unwrap();
    service.poll(wall(1200));
    let store = service.installations_mut();
    let id = store
        .install(22, b"acme", crate::installations::Kind::Organization, crate::installations::Reach::All, wall(1200))
        .unwrap();
    assert!(store.suspend(id, true));
    assert!(store.suspend(id, false));
    assert!(store.set_reach(id, crate::installations::Reach::Listed(List::with_capacity(0))));
    assert!(store.rename(id, b"widgets"));
    assert!(store.remove(id));
    let mut bounds = f::limits();
    bounds.github.inner = 16;
    service.poll(wall(1203));
    let page = request(&mut service, b"/app/hook/deliveries?per_page=8", None, wall(1203));
    let listed = rows(&page);
    assert_eq!(listed.len(), 6);
    let expected = [
        Change::Deleted,
        Change::Renamed { login: f::boxed(b"widgets") },
        Change::Repositories,
        Change::Unsuspended,
        Change::Suspended,
        Change::Created,
    ];
    for (row, change) in listed.iter().zip(&expected) {
        assert_eq!((row.installation_id, row.repository_id), (None, None));
        let target = github::request::encode(
            &github::request::Request::LogDelivery { id: row.id, event: row.event.clone() },
            &bounds.github,
        )
        .unwrap()
        .target;
        let reply = request(&mut service, &target, None, wall(1203));
        let (_, doc) = f::decode_with(
            github::decode::log_delivery_decoder(&row.event, &bounds.github),
            &reply.body,
            &bounds.github,
        );
        let Document::Delivery(logged) = doc else { panic!("whole delivery") };
        let Delivery::Installation { installation, account, change: found } = logged.delivery else {
            panic!("installation")
        };
        assert_eq!(installation, id);
        assert_eq!(account.id, 22);
        assert_eq!(&found, change);
        assert_eq!(row.delivered_at, wall(1200));
    }
}

#[test]
fn approval_is_logged_as_an_installation_delivery() {
    let mut h = f::Harness::with_workflows();
    let installation = 1; // The fixture's organization installation.
    h.service.withhold_permission(installation, b"workflows");
    h.service.poll(h.now);
    h.service.approve_permissions(installation);
    let visible = wall(1203); // Later than approval by more than the default visibility lag.
    let page = request(&mut h.service, b"/app/hook/deliveries?per_page=8", None, visible);
    let listed = rows(&page);
    let row = listed.as_slice().first().expect("approval delivery");
    assert_eq!(row.event.as_ref(), b"installation");
    assert_eq!(row.action.as_deref(), Some(b"new_permissions_accepted".as_slice()));
    assert_eq!((row.installation_id, row.repository_id), (None, None));
}

#[test]
fn github_fake_token_rates_distinguish_limited_crowded_and_free_304() {
    use github::request::Method;
    use skein_fake_forge_domain as domain;
    for crowded in [false, true] {
        let mut config = f::config();
        config.rate_quota = 2;
        config.rate_window = Duration::from_secs(60);
        let mut h = f::Harness::with(f::limits(), config);
        let token = f::bearer(h.mint(1, false).token.expose());
        assert!(h.app(Method::Get, b"/app", b"").rate.is_none());
        let first = request(&mut h.service, b"/app/hook/deliveries?per_page=1", None, wall(1203));
        let validator = first.etag.unwrap();
        let hit = request(&mut h.service, b"/app/hook/deliveries?per_page=1", Some(&validator), wall(1203));
        assert_eq!(hit.status, 304);
        assert!(hit.body.is_empty());
        assert!(hit.rate.is_none());
        if crowded {
            for user in 1..=h.env.limits.limits.users {
                domain::rate(&mut h.domain, &h.env, domain::RateKey::User(u64::from(user)), 2, Duration::from_secs(60))
                    .unwrap();
            }
        } else {
            // Local table reads pay the same admission as requests that call the domain.
            for used in 1..=2 {
                let response = h.ask(Method::Post, b"/graphql", Some(token.expose()), f::VIEWER);
                assert_eq!(response.status, 200);
                let heads = response.rate.unwrap();
                assert_eq!((heads.rate.limit, heads.rate.used), (2, used));
                assert_eq!(heads.rate.reset, wall(1260));
            }
        }
        let response = h.ask(Method::Post, b"/graphql", Some(token.expose()), f::VIEWER);
        assert_eq!(response.status, 403);
        let heads = response.rate.unwrap();
        assert_eq!(heads.rate.used, if crowded { 0 } else { 2 });
        assert_eq!(heads.after.is_some(), crowded);
        let mut fields = List::with_capacity(6);
        crate::rates::headers(heads, true, &mut fields);
        assert_eq!(fields.len(), 6);
        for field in &fields {
            if field.name.as_ref() == b"X-RateLimit-Remaining" {
                assert_eq!(field.value.as_ref(), if crowded { b"2" } else { b"0" });
            }
            if field.name.as_ref() == b"Retry-After" {
                assert_eq!(field.value.as_ref(), b"60");
            }
        }
        let message = if crowded { crate::texts::SECONDARY_RATE } else { crate::texts::PRIMARY_RATE };
        assert!(skein_lib::bytes::find(&response.body, message).is_some());
        assert_eq!(h.calls, 0);
        let tally = h.domain.tally();
        assert_eq!((tally.limited, tally.crowded), if crowded { (0, 1) } else { (1, 0) });
        h.env.now = h.env.now.saturating_add(Duration::from_secs(60));
        h.env.wall = wall(1260);
        assert_eq!(h.ask(Method::Post, b"/graphql", Some(token.expose()), f::VIEWER).rate.unwrap().rate.used, 1);
    }
    // A review traverses its author read and write under one quota unit.
    let mut config = f::config();
    config.rate_quota = 1;
    let mut h = f::Harness::with_domain(f::limits(), config, super::read_support::domain_config());
    domain::grant(&mut h.domain, b"acme/widgets", f::BOT, domain::api::Permission::Write);
    h.branch(b"feature");
    super::read_support::call(
        &mut h,
        domain::api::Op::Write(domain::api::Write::OpenPull {
            title: f::boxed(b"feature"),
            body: f::boxed(b"body"),
            head: f::boxed(b"feature"),
            base: f::boxed(b"trunk"),
            opens_empty: true,
        }),
    );
    let token = f::bearer(h.mint(1, false).token.expose());
    let before = h.calls;
    let response = h.ask(
        Method::Post,
        b"/repos/acme/widgets/pulls/1/reviews",
        Some(token.expose()),
        br#"{"event":"COMMENT","body":"review"}"#,
    );
    assert!(h.calls > before + 1, "the request needed multiple domain continuations");
    assert!(response.status < 300);
    assert_eq!(response.rate.unwrap().rate.used, 1);
    assert_eq!(h.domain.tally().limited, 0);
}

#[test]
fn a_deleted_branch_keeps_the_zero_after_sentinel() {
    use skein_fake_forge_domain::{Request, api::Change as DomainChange};
    let mut service = Service::new(f::config(), &f::limits(), 1).unwrap();
    let hook = Request::Hook {
        repository: f::boxed(b"acme/widgets"),
        change: DomainChange::Push,
        number: None,
        branch: Some(f::boxed(b"main")),
        commit: None,
        by: Some(9),
        body: None,
        ended: None,
        queue: None,
        head_moved: false,
    };
    for post in service.hook(&hook, wall(1200)).unwrap() {
        assert!(post.is_none());
    }
    let page = rows(&request(&mut service, b"/app/hook/deliveries?per_page=1", None, wall(1203)));
    let row = page.get(0).unwrap();
    let target = github::request::encode(
        &github::request::Request::LogDelivery { id: row.id, event: Box::new([]) },
        &f::limits().github,
    )
    .unwrap()
    .target;
    let response = request(&mut service, &target, None, wall(1203));
    let (_, doc) = f::decode_with(
        github::decode::log_delivery_decoder(&row.event, &f::limits().github),
        &response.body,
        &f::limits().github,
    );
    let Document::Delivery(logged) = doc else { panic!("whole delivery") };
    assert_eq!(
        logged.delivery,
        Delivery::Push { repository: 2, branch: f::boxed(b"main"), after: [0; 32], deleted: true, sender: 9 }
    );
}

#[test]
fn github_fake_queue_hooks_keep_enqueued_and_dequeued_reasons() {
    use skein_fake_forge_domain::{
        Request,
        api::{Change as DomainChange, QueueHook, QueueRemoval},
    };
    let mut service = Service::new(f::config(), &f::limits(), 1).unwrap();
    for (queue, action, reason) in [
        (QueueHook::Enqueued, b"enqueued".as_slice(), None),
        (QueueHook::Dequeued(QueueRemoval::CiFailure), b"dequeued", Some(b"CI_FAILURE".as_slice())),
        (QueueHook::Dequeued(QueueRemoval::MergeConflict), b"dequeued", Some(b"MERGE_CONFLICT".as_slice())),
    ] {
        let hook = Request::Hook {
            repository: f::boxed(b"acme/widgets"),
            change: DomainChange::Pull,
            number: Some(3),
            branch: None,
            commit: None,
            by: Some(9),
            body: None,
            ended: None,
            queue: Some(queue),
            head_moved: false,
        };
        for post in service.hook(&hook, wall(1200)).unwrap() {
            assert!(post.is_none());
        }
        let page = rows(&request(&mut service, b"/app/hook/deliveries?per_page=1", None, wall(1203)));
        let id = page.get(0).unwrap().id;
        let target = github::request::encode(
            &github::request::Request::LogDelivery { id, event: Box::new([]) },
            &f::limits().github,
        )
        .unwrap()
        .target;
        let response = request(&mut service, &target, None, wall(1203));
        let (_, doc) = f::decode_with(
            github::decode::log_delivery_decoder(&page.get(0).unwrap().event, &f::limits().github),
            &response.body,
            &f::limits().github,
        );
        let Document::Delivery(logged) = doc else { panic!("whole delivery") };
        let Delivery::Pull { repository, number, action: pull } = logged.delivery else { panic!("pull payload") };
        assert_eq!((repository, number), (2, 3));
        assert_eq!(pull.action.as_ref(), action);
        assert_eq!(pull.reason.as_deref(), reason);
    }
}

const REPOSITORY: &[u8] = b"acme/widgets";
const FEATURE: &[u8] = b"feature";
const TRUNK: &[u8] = b"trunk";
const START: u64 = 1200;

fn immediate_log() -> crate::Config {
    let mut config = f::config();
    config.deliveries.log_min = Duration::ZERO;
    config.deliveries.log_max = Duration::ZERO;
    config
}

fn log_limits() -> crate::Limits {
    let mut limits = f::limits();
    limits.github.inner = 16;
    limits
}

fn advance(h: &mut f::Harness, seconds: u64) {
    h.now = wall(seconds);
    h.env.now = skein_lib::Time::from_nanos(h.now.as_nanos());
    h.env.wall = h.now;
    crate::inline::release(&mut h.service, &mut h.domain, &h.env);
}

fn repository_rows(h: &mut f::Harness) -> List<log::Row> {
    let listed = rows(&h.app(github::request::Method::Get, b"/app/hook/deliveries?per_page=16", b""));
    let mut result = List::with_capacity(listed.len());
    for row in listed.into_boxed() {
        if row.repository_id == Some(2) {
            result.push(row).unwrap();
        }
    }
    result
}

fn whole(h: &mut f::Harness, row: &log::Row) -> log::Logged {
    let encoded = github::request::encode(
        &github::request::Request::LogDelivery { id: row.id, event: row.event.clone() },
        &h.limits.github,
    )
    .unwrap();
    let reply = h.app(encoded.method, &encoded.target, b"");
    assert_eq!(reply.status, 200);
    let (_, document) = f::decode_with(
        github::decode::log_delivery_decoder(&row.event, &h.limits.github),
        &reply.body,
        &h.limits.github,
    );
    let Document::Delivery(logged) = document else { panic!("whole delivery") };
    assert_eq!(logged.event, row.event);
    logged
}

fn assert_event(row: &log::Row, event: &[u8], action: Option<&[u8]>) {
    assert_eq!((row.event.as_ref(), row.action.as_deref()), (event, action));
}

fn push_child(h: &mut f::Harness, branch: &[u8], parent: u64, path: &[u8]) -> u64 {
    use skein_fake_forge_domain::{self as fake, api as a};
    let tree = Box::new([a::File { path: f::boxed(path), content: f::boxed(b"changed") }]);
    let commit = fake::commit(&mut h.domain, &h.env.limits, parent, tree, b"child").unwrap().unwrap();
    assert_eq!(
        super::read_support::call(h, a::Op::Git(a::Git::Push { branch: f::boxed(branch), commit, expected: None })),
        a::Answer::Pushed(a::Pushed::Pushed)
    );
    commit
}

#[test]
fn github_fake_push_logs_synchronize_after_push() {
    let mut h = f::Harness::with_domain(log_limits(), immediate_log(), super::read_support::domain_config());
    h.drain_timers = false;
    advance(&mut h, START);
    let (_, head) = super::read_support::pull(&mut h);
    advance(&mut h, START + 1);
    let opened = repository_rows(&mut h);
    let [pull, push] = opened.as_slice() else { panic!("branch creation and pull opening") };
    assert_event(pull, b"pull_request", Some(b"opened"));
    assert_event(push, b"push", None);

    push_child(&mut h, FEATURE, head, b"one");
    advance(&mut h, START + 1);
    let moved = repository_rows(&mut h);
    let [sync, push, rest @ ..] = moved.as_slice() else { panic!("head move delivers two events") };
    assert_event(sync, b"pull_request", Some(b"synchronize"));
    assert_event(push, b"push", None);
    assert!(sync.id > push.id, "newest first: push was recorded first");
    assert_eq!(rest, opened.as_slice());
}

#[test]
fn github_fake_job_ends_log_checks_and_suite_with_decodable_hints() {
    use skein_fake_forge_domain::{self as fake, api as a, lay};
    use skein_forge::api::{Change as HintChange, Hint, Repository};
    let one_second = Duration::from_secs(1);
    let mut config = super::read_support::domain_config();
    config.limits.contexts = 2;
    let checks = a::Checks {
        sequence: Some(Box::new([None, None])),
        contexts: Box::new([f::boxed(b"lint"), f::boxed(b"unit")]),
        head_pace: Box::new([]),
        cues: Box::new([]),
        latency_min: one_second,
        latency_max: one_second,
        silent: 0,
        passes: 1000,
        reruns: 0,
        cue: None,
    };
    let mut h = f::Harness::with_checks(log_limits(), immediate_log(), config, None, checks);
    h.drain_timers = false;
    advance(&mut h, START);
    let first = h.first;
    lay::branch(&mut h.domain, REPOSITORY, FEATURE, first).unwrap();
    let number = 1;
    lay::item(
        &mut h.domain,
        &h.env,
        REPOSITORY,
        lay::Item {
            number,
            author: 1,
            title: f::boxed(FEATURE),
            body: Box::new([]),
            ago: Duration::ZERO,
            pull: Some(lay::Pull { head: f::boxed(FEATURE), base: f::boxed(TRUNK), commit: first, merged: None }),
        },
    )
    .unwrap();
    let head = fake::commit_bytes(push_child(&mut h, FEATURE, first, b"one"));
    advance(&mut h, START);
    assert_eq!(repository_rows(&mut h).len(), 2, "push and synchronize, no job has ended");

    advance(&mut h, START + 1);
    let partial = repository_rows(&mut h);
    let [first_check, first_job, sync, push] = partial.as_slice() else {
        panic!("first job: check run, workflow job, no suite")
    };
    assert_event(first_check, b"check_run", Some(b"completed"));
    assert_event(first_job, b"workflow_job", Some(b"completed"));
    assert_event(sync, b"pull_request", Some(b"synchronize"));
    assert_event(push, b"push", None);

    advance(&mut h, START + 2);
    let finished = repository_rows(&mut h);
    let [suite, check, job, rest @ ..] = finished.as_slice() else { panic!("second job completes the suite") };
    assert_event(suite, b"check_suite", Some(b"completed"));
    assert_event(check, b"check_run", Some(b"completed"));
    assert_event(job, b"workflow_job", Some(b"completed"));
    assert_eq!(rest, partial.as_slice());
    let repository = Repository { forge: 1, repository: 2 };
    for (row, change) in [
        (suite, HintChange::Commit(head)),
        (check, HintChange::Commit(head)),
        (job, HintChange::Commit(head)),
        (first_check, HintChange::Commit(head)),
        (first_job, HintChange::Commit(head)),
        (sync, HintChange::Item(number)),
    ] {
        let logged = whole(&mut h, row);
        assert_eq!(
            github::delivery::hint(1, &logged.event, &logged.delivery),
            Some(Hint { repository, change, key: None })
        );
    }
}

fn accepted_update(delay: Option<Duration>) -> (f::Harness, skein_lib::Secret, u64, skein_forge::api::Commit) {
    use skein_fake_forge_domain::{self as fake, api as a};
    let mut config = immediate_log();
    if let Some(delay) = delay {
        config.deliveries.update_min = delay;
        config.deliveries.update_max = delay;
    }
    let mut h = f::Harness::with_domain(log_limits(), config, super::read_support::domain_config());
    h.drain_timers = false;
    advance(&mut h, START);
    fake::grant(&mut h.domain, REPOSITORY, f::BOT, a::Permission::Write);
    fake::settings(
        &mut h.domain,
        REPOSITORY,
        a::Settings { default: f::boxed(TRUNK), merge: true, squash: true, rebase: true },
    );
    let (number, original) = super::read_support::pull(&mut h);
    let first = h.first;
    push_child(&mut h, TRUNK, first, b"base");
    advance(&mut h, START);
    let token = super::read_support::token(&mut h);
    let head = fake::commit_bytes(original);
    let response = super::write_support::ask(
        &mut h,
        &token,
        &github::request::Request::Update { owner: f::boxed(b"acme"), name: f::boxed(b"widgets"), number, head },
    );
    assert_eq!(response.status, 202);
    (h, token, number, head)
}

fn pull_and_branch_head(h: &mut f::Harness, token: &skein_lib::Secret, number: u64) -> skein_forge::api::Commit {
    use super::read_support::read;
    use skein_forge::api::{Answer, Read};
    let Answer::Pull(pull) = read(h, token, Read::Pull { number, ci: false }).unwrap() else { panic!("pull") };
    assert_eq!(read(h, token, Read::Branch { branch: f::boxed(FEATURE) }), Ok(Answer::Commit(pull.commit)));
    pull.commit
}

fn assert_update_logged(h: &mut f::Harness, at: u64, head: skein_forge::api::Commit) {
    let after = repository_rows(h);
    let [sync, push, setup @ ..] = after.as_slice() else { panic!("update logs both moves") };
    assert_eq!(setup.len(), 3, "setup's two pushes and pull opening");
    assert_event(sync, b"pull_request", Some(b"synchronize"));
    assert_event(push, b"push", None);
    assert_eq!((push.delivered_at, sync.delivered_at), (wall(at), wall(at)));
    assert_eq!(
        whole(h, push).delivery,
        Delivery::Push { repository: 2, branch: f::boxed(FEATURE), after: head, deleted: false, sender: f::BOT }
    );
}

#[test]
fn github_fake_update_lands_after_202_at_the_configured_deadline() {
    let (mut h, token, number, old) = accepted_update(Some(Duration::from_secs(3)));
    assert_eq!(pull_and_branch_head(&mut h, &token, number), old, "202 does not move the head");
    let setup = repository_rows(&mut h);
    assert_eq!(setup.len(), 3);
    advance(&mut h, START + 2);
    assert_eq!(pull_and_branch_head(&mut h, &token, number), old, "before deadline");
    assert_eq!(repository_rows(&mut h), setup, "no update hooks yet");
    advance(&mut h, START + 3);
    let new = pull_and_branch_head(&mut h, &token, number);
    assert_ne!(new, old);
    assert_update_logged(&mut h, START + 3, new);
}

#[test]
fn github_fake_default_update_moves_the_head_by_its_202() {
    let (mut h, token, number, old) = accepted_update(None);
    let new = pull_and_branch_head(&mut h, &token, number);
    assert_ne!(new, old, "head has moved at the answer");
    advance(&mut h, START);
    assert_update_logged(&mut h, START, new);
}

#[test]
fn github_fake_restores_an_accepted_update_due_at_the_first_pass() {
    const RESTORED: u64 = START + 10;
    let (mut h, token, number, old) = accepted_update(Some(Duration::from_secs(3)));
    advance(&mut h, START + 1);
    assert_eq!(pull_and_branch_head(&mut h, &token, number), old);
    let image = h.domain.image().expect("accepted update holds no reply right");
    let service = h.service.image();
    h.domain = skein_fake_forge_domain::Domain::from_image(&h.env.limits, &image).unwrap();
    h.service.restore(&service).unwrap();
    advance(&mut h, RESTORED);
    let new = pull_and_branch_head(&mut h, &token, number);
    assert_ne!(new, old, "already accepted work is due on restore");
    assert_update_logged(&mut h, RESTORED, new);
}
