//! Passive landing watches (temper/docs/design/domain/forge/warm-jobs.md, 2 and 8).
use super::*;
use skein_forge::api::{self, Answer, Error, Op, Read};
use skein_forge_client::Resource;

const LANDING: &[u8] = b"staging";
const OTHER_LANDING: &[u8] = b"release";
const OTHER_REPO: api::Repository = api::Repository { repository: 3, ..REPO };
const ADOPTION: Token = Token::new(71);
const PRESSURE: u32 = 1; // One distinct landing can fit.

fn context() -> Repository {
    Repository { role: Role::Context, home: false, landing: LANDING.into(), ..adopted() }
}

fn event(d: &mut Domain, clock: &Env<Limits>, event: Event) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    step(d, clock, event, &mut out);
    collected(out)
}

fn connected(clock: &Env<Limits>) -> Domain {
    let mut d = domain_with_limits(&clock.limits);
    fixtures::connection_at(&mut d, clock, fixtures::connected());
    d
}

fn start(d: &mut Domain, clock: &Env<Limits>) {
    event(d, clock, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    event(d, clock, Event::CatchUp);
}

fn restore(d: &mut Domain, clock: &Env<Limits>, record: Stored) {
    event(d, clock, Event::Restore { record });
}

fn call(d: &mut Domain, clock: &Env<Limits>, read: Read) -> Token {
    let mut out = Queue::uncapped();
    for _ in 0..clock.limits.client.pending {
        resume(d, clock, &mut out);
        while let Some(request) = out.pop() {
            if let Request::Call { call, op, .. } = request {
                assert_eq!(op, Op::Read(read));
                return call;
            }
        }
    }
    panic!("expected {read:?}")
}

fn adopt_context(d: &mut Domain, clock: &Env<Limits>, repository: api::Repository, branch: &[u8]) -> Box<[Request]> {
    let request = Adoption { role: Role::Context, home: false, landing: branch.into(), ..fixtures::adoption() };
    crate::adoption::making_asked(d, clock, ADOPTION, request, repository, &mut Queue::uncapped());
    let settings = adopted().settings;
    let mut out = Queue::uncapped();
    for (read, answer) in [
        (
            Read::Permission { user: 7 },
            Answer::Permission(api::UserPermission { user: 7, login: Box::new([]), permission: api::Permission::Read }),
        ),
        (Read::Settings, Answer::Settings(settings)),
        (Read::Protection { branch: branch.into() }, Answer::Protection(None)),
        (Read::Collaborators { page: 1 }, Answer::Collaborators { collaborators: Box::new([]), more: false }),
    ] {
        let call = call(d, clock, read);
        out = fixtures::answer_at(d, clock, call, Ok(answer));
    }
    collected(out)
}

fn tight() -> Env<Limits> {
    let mut clock = env();
    clock.limits.client.resources = PRESSURE;
    clock.limits.holds = PRESSURE;
    clock
}

fn resource(branch: &[u8]) -> Resource {
    Resource { repository: REPO, what: skein_forge_client::What::Branch(branch.into()) }
}

fn watched_move(d: &mut Domain, clock: &Env<Limits>, head: api::Commit) -> Queue<Request> {
    let call = call(d, clock, Read::Branch { branch: LANDING.into() });
    fixtures::answer_at(d, clock, call, Ok(Answer::Commit(head)))
}

fn restored(clock: &Env<Limits>) -> Domain {
    let mut d = connected(clock);
    d.restore_begin(clock.wall);
    restore(&mut d, clock, Stored::Repository(context()));
    d
}

#[test]
fn adopting_installs_the_landing_watch_without_live_work() {
    let clock = tight();
    let mut d = connected(&clock);
    start(&mut d, &clock);
    adopt_context(&mut d, &clock, REPO, LANDING);
    resume(&mut d, &clock, &mut Queue::uncapped());
    assert_eq!(d.client.live_keys().as_ref(), &[resource(LANDING)]);
}

#[test]
fn a_distinct_landing_cannot_overfill_the_watch_union() {
    let clock = tight();
    let mut d = restored(&clock);
    start(&mut d, &clock);
    watched_move(&mut d, &clock, fixtures::BASE);
    let refused = adopt_context(&mut d, &clock, OTHER_REPO, OTHER_LANDING);
    let limit = u64::from(PRESSURE);
    assert!(
        refused.contains(&Request::Adopted {
            reply_to: ADOPTION,
            result: Err(Error::TooLarge(api::Excess::exact(api::Bound::Forge, limit, limit + 1))),
        }),
        "{refused:?}"
    );
    assert_eq!(d.repository(OTHER_REPO), None);
}

#[test]
fn readoption_replaces_the_old_landing_in_the_union() {
    let clock = tight();
    let mut d = restored(&clock);
    start(&mut d, &clock);
    watched_move(&mut d, &clock, fixtures::BASE);
    adopt_context(&mut d, &clock, REPO, OTHER_LANDING);
    resume(&mut d, &clock, &mut Queue::uncapped());
    assert_eq!(d.client.live_keys().as_ref(), &[resource(OTHER_LANDING)]);
}

#[test]
fn a_tier_shares_the_adoptions_only_watch_slot() {
    let clock = tight();
    let mut d = restored(&clock);
    tiers::configure_tiers(&mut d, Box::new([tiers::browser_tier(Follows::Landing)]));
    start(&mut d, &clock);
    assert_eq!(d.client.live_keys().as_ref(), &[resource(LANDING)]);
}

#[test]
fn restart_reads_the_landing_afresh_without_task_names() {
    let clock = env();
    let mut d = restored(&clock);
    let name = crate::tiers::name(REPO, LANDING);
    restore(
        &mut d,
        &clock,
        Stored::BranchHead(BranchHead { name: name.clone(), commit: fixtures::BASE, owned: false }),
    );
    start(&mut d, &clock);
    watched_move(&mut d, &clock, fixtures::HEAD);
    assert_eq!(d.branch_head(&name), Some(fixtures::HEAD));
}

#[test]
fn a_passive_landing_move_needs_no_comparison_or_news() {
    let mut clock = env();
    let mut d = restored(&clock);
    start(&mut d, &clock);
    watched_move(&mut d, &clock, fixtures::BASE);
    let change = api::Change::Branch(LANDING.into());
    event(&mut d, &clock, Event::Hint { hint: api::Hint { repository: REPO, change, key: None } });
    fixtures::advance(&mut d, &mut clock, CLIENT.hinted);
    let mut out = watched_move(&mut d, &clock, fixtures::HEAD);
    for _ in 0..CLIENT.calls {
        resume(&mut d, &clock, &mut out);
    }
    let name = crate::tiers::name(REPO, LANDING);
    assert_eq!(d.branch_head(&name), Some(fixtures::HEAD));
    assert!(d.tiers.is_empty());
    for request in &out {
        assert!(!matches!(request, Request::News { .. } | Request::Call { op: Op::Read(Read::Compare { .. }), .. }));
    }
}

#[test]
fn releasing_the_last_adoption_removes_the_landing_watch() {
    let clock = env();
    let mut d = restored(&clock);
    start(&mut d, &clock);
    event(&mut d, &clock, Event::ForgetAdoption { repository: REPO, restore: None });
    assert!(d.client.live_keys().is_empty());
}
