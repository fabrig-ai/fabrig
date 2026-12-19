//! The forge's warm scheduling and projection.
use super::*;
use fixtures::{BASE, HEAD};
use skein_forge::api::{self, Answer, Commit, Op, Read};
use skein_lib::List;

pub(super) const LANDING: &[u8] = b"staging";
pub(super) const OTHER_BRANCH: &[u8] = b"release";
const OTHER_REPO: api::Repository = api::Repository { repository: 3, ..REPO };
pub(super) const UNADOPTED: api::Repository = api::Repository { repository: 4, ..REPO };
pub(super) const FIRST: u32 = 1;
pub(super) const SECOND: u32 = 2;
pub(super) const WITHOUT_KIND: u32 = 3;
const NEWEST: Commit = [16; 32];
const NAMING: u64 = 90;

pub(super) fn repository() -> Repository {
    Repository { home: false, ci: false, landing: LANDING.into(), ..adopted() }
}

pub(super) fn with_repositories(rows: &[Repository]) -> Domain {
    let mut d = fixtures::connected_domain();
    for row in rows {
        outputs(&mut d, Event::Restore { record: Stored::Repository(row.clone()) });
    }
    d
}

/// A change into the landing branch names it, so the forge watches it.
fn named_landing(d: &mut Domain) {
    let resources = Box::new([crate::tiers::name(REPO, LANDING)]);
    outputs(d, Event::Restore { record: Stored::Names { task: NAMING, resources } });
}

fn watch(d: &mut Domain) -> Box<[Request]> {
    outputs(d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(d, Event::CatchUp)
}

fn read_landing(d: &mut Domain, commit: Commit) -> Queue<Request> {
    let (call, op) = fixtures::next_at(d, &env());
    assert_eq!(op, Op::Read(Read::Branch { branch: LANDING.into() }));
    fixtures::answer_at(d, &env(), call, Ok(Answer::Commit(commit)))
}

pub(super) fn pushed(d: &mut Domain, repository: api::Repository, branch: &[u8], commit: Commit) -> Queue<Request> {
    let mut out = Queue::uncapped();
    domain::record_branch_tip(
        d,
        &env(),
        crate::tiers::name(repository, branch),
        &skein_forge_client::Resource { repository, what: skein_forge_client::What::Branch(branch.into()) },
        commit,
        &mut out,
    );
    out
}

pub(super) fn hello(d: &mut Domain, worker: u32, covers: bool, bases: &[(api::Repository, Commit)]) -> Queue<Request> {
    let mut out = Queue::uncapped();
    d.warm_worker_admitted(worker, covers, bases, &mut out);
    out
}

fn report(d: &mut Domain, worker: u32, head: Commit, report: WarmReport) -> Queue<Request> {
    let mut out = Queue::uncapped();
    d.warm_report(worker, REPO, head, env().now, report, &mut out);
    out
}

pub(super) fn target(
    worker: u32,
    repository: api::Repository,
    project: u32,
    branch: &[u8],
    head: Commit,
) -> WarmTarget {
    WarmTarget { worker, repository, project, branch: branch.into(), head }
}

pub(super) fn jobs(out: &Queue<Request>) -> Box<[WarmTarget]> {
    let mut jobs = List::with_capacity(out.len());
    for request in out {
        if let Request::WarmJob(target) = request {
            jobs.push(target.clone()).unwrap();
        }
    }
    jobs.into_boxed()
}

fn marked(out: &Queue<Request>) -> bool {
    for request in out {
        if *request == Request::MarkedBases {
            return true;
        }
    }
    false
}

#[test]
fn moves_only_send_to_eligible_workers_and_coalesce_by_pair() {
    let row = Repository { contexts: Box::new([1]), ..repository() };
    let other = Repository { provider: OTHER_REPO, landing: OTHER_BRANCH.into(), ..repository() };
    let mut d = with_repositories(&[row.clone(), other]);
    for (worker, covers) in [(FIRST, true), (SECOND, true), (WITHOUT_KIND, false)] {
        assert_eq!(jobs(&hello(&mut d, worker, covers, &[])).as_ref(), []);
    }
    assert_eq!(jobs(&pushed(&mut d, REPO, OTHER_BRANCH, BASE)).as_ref(), [], "not the landing branch");
    assert_eq!(
        jobs(&pushed(&mut d, REPO, LANDING, BASE)).as_ref(),
        [target(FIRST, REPO, row.project, LANDING, BASE), target(SECOND, REPO, row.project, LANDING, BASE)]
    );
    assert!(d.warm_rows().is_empty(), "flights alone don't show a row");
    d.warm_worker_lost(SECOND);
    assert_eq!(jobs(&pushed(&mut d, REPO, LANDING, HEAD)).as_ref(), []);
    assert_eq!(
        jobs(&pushed(&mut d, OTHER_REPO, OTHER_BRANCH, HEAD)).as_ref(),
        [target(FIRST, OTHER_REPO, row.project, OTHER_BRANCH, HEAD)],
        "a different repository can run beside one already out; the lost link gets nothing"
    );
    assert_eq!(jobs(&pushed(&mut d, REPO, LANDING, NEWEST)).as_ref(), []);
    let ended = report(&mut d, FIRST, BASE, WarmReport::Warmed(BASE));
    assert_eq!(jobs(&ended).as_ref(), [target(FIRST, REPO, row.project, LANDING, NEWEST)]);
    assert!(marked(&ended));
    assert!(report(&mut d, FIRST, BASE, WarmReport::NoHook).is_empty(), "a late end at an older head");
    assert_eq!(jobs(&report(&mut d, SECOND, BASE, WarmReport::Warmed(BASE))).as_ref(), [], "still unlinked");
    assert_eq!(
        jobs(&hello(&mut d, SECOND, true, &[(REPO, BASE)])).as_ref(),
        [target(SECOND, REPO, row.project, LANDING, NEWEST)],
        "a returning worker catches up its old base"
    );
    assert_eq!(jobs(&report(&mut d, FIRST, NEWEST, WarmReport::Warmed(NEWEST))).as_ref(), []);
    assert_eq!(jobs(&pushed(&mut d, REPO, LANDING, NEWEST)).as_ref(), [], "an unchanged poll is not a move");
}

#[test]
fn hello_replaces_bases_and_catches_up_behind_or_hooked_repositories() {
    let row = Repository { role: Role::Context, contexts: Box::new([2]), ..repository() };
    let mut d = with_repositories(&[row]);
    pushed(&mut d, REPO, LANDING, HEAD);
    let heard = hello(&mut d, FIRST, true, &[(REPO, BASE), (UNADOPTED, BASE)]);
    assert!(marked(&heard));
    assert_eq!(jobs(&heard).as_ref(), [target(FIRST, REPO, 2, LANDING, HEAD)]);
    assert_eq!(
        d.warm_rows().as_slice(),
        &[WarmRow { worker: FIRST, repository: REPO, base: Some(BASE), failure: None }]
    );
    assert!(hello(&mut d, FIRST, true, &[(REPO, BASE)]).is_empty(), "same base, with a job still out");
    assert_eq!(jobs(&hello(&mut d, SECOND, true, &[])).as_ref(), [target(SECOND, REPO, 2, LANDING, HEAD)]);
    assert_eq!(jobs(&hello(&mut d, WITHOUT_KIND, false, &[])).as_ref(), []);
    let retired = report(&mut d, FIRST, HEAD, WarmReport::NoHook);
    assert!(marked(&retired));
    assert!(d.warm_rows().is_empty(), "no_hook retires the only base");
    assert!(hello(&mut d, FIRST, true, &[]).is_empty(), "nothing to warm once the hook is gone");
    assert!(marked(&report(&mut d, SECOND, HEAD, WarmReport::Warmed(HEAD))));
    assert!(hello(&mut d, SECOND, true, &[(REPO, HEAD)]).is_empty(), "already at the tip");
    assert_eq!(jobs(&hello(&mut d, FIRST, true, &[])).as_ref(), [target(FIRST, REPO, 2, LANDING, HEAD)]);
    assert!(marked(&hello(&mut d, SECOND, false, &[])), "its new hello no longer lists the base");
    assert_eq!(d.warm_rows().as_slice(), []);
}

#[test]
fn retry_keeps_the_flight_and_hold_cancels_without_chasing_an_earlier_move() {
    let row = repository();
    let mut d = with_repositories(core::slice::from_ref(&row));
    hello(&mut d, FIRST, true, &[(REPO, BASE)]);
    pushed(&mut d, REPO, LANDING, HEAD);
    let words = format!("{}é!", "a".repeat(511));
    let retry = report(&mut d, FIRST, HEAD, WarmReport::Retry(words.into_bytes().into()));
    assert!(marked(&retry));
    assert_eq!(jobs(&retry).as_ref(), []);
    let rows = d.warm_rows();
    let entry = rows.as_slice().first().unwrap();
    assert_eq!(entry.base, Some(BASE));
    let failure = entry.failure.as_ref().unwrap();
    assert_eq!((failure.head, failure.at), (HEAD, env().now));
    assert_eq!(failure.words.as_ref(), &[b'a'; 511]);
    assert_eq!(jobs(&pushed(&mut d, REPO, LANDING, NEWEST)).as_ref(), [], "retry keeps the job out");
    let held = report(&mut d, FIRST, HEAD, WarmReport::Held(b"tries spent".as_slice().into()));
    assert!(marked(&held));
    assert_eq!(jobs(&held).as_ref(), []);
    let rows = d.warm_rows();
    assert!(report(&mut d, FIRST, HEAD, WarmReport::EndedAfterHold).is_empty());
    assert_eq!(d.warm_rows(), rows);
    assert_eq!(rows.as_slice()[0].failure.as_ref().unwrap().words.as_ref(), b"tries spent");
    assert_eq!(
        jobs(&hello(&mut d, FIRST, true, &[(REPO, BASE)])).as_ref(),
        [target(FIRST, REPO, row.project, LANDING, NEWEST)]
    );
    assert!(marked(&report(&mut d, FIRST, NEWEST, WarmReport::Warmed(NEWEST))));
    let rows = d.warm_rows();
    assert_eq!(rows.as_slice()[0].base, Some(NEWEST));
    assert_eq!(rows.as_slice()[0].failure.as_ref().unwrap().head, HEAD, "success doesn't clear the failure");
}

#[test]
fn a_move_after_the_hold_waits_for_the_cancellation_to_finish() {
    let row = repository();
    let mut d = with_repositories(core::slice::from_ref(&row));
    hello(&mut d, FIRST, true, &[]);
    pushed(&mut d, REPO, LANDING, BASE);
    report(&mut d, FIRST, BASE, WarmReport::Held(b"worker never took it".as_slice().into()));
    assert_eq!(jobs(&pushed(&mut d, REPO, LANDING, HEAD)).as_ref(), [], "the held job is still live");
    let ended = report(&mut d, FIRST, BASE, WarmReport::EndedAfterHold);
    assert_eq!(jobs(&ended).as_ref(), [target(FIRST, REPO, row.project, LANDING, HEAD)]);
    assert!(!marked(&ended), "the hold is still the last failure");
}

#[test]
fn terminal_failures_keep_the_base_and_use_their_own_words() {
    let mut d = with_repositories(&[repository()]);
    hello(&mut d, FIRST, true, &[(REPO, BASE)]);
    for (head, outcome, words) in [
        (HEAD, WarmReport::Refused(b"policy\xff".as_slice().into()), b"couldn't be made: policy?".as_slice()),
        (NEWEST, WarmReport::Unreadable, b"its answer didn't read"),
        (HEAD, WarmReport::Cancelled, b"cancelled"),
    ] {
        assert_eq!(jobs(&pushed(&mut d, REPO, LANDING, head)).len(), 1);
        let refused = report(&mut d, FIRST, head, outcome);
        assert!(marked(&refused));
        assert_eq!(jobs(&refused).as_ref(), []);
        assert_eq!(
            d.warm_rows().as_slice(),
            &[WarmRow {
                worker: FIRST,
                repository: REPO,
                base: Some(BASE),
                failure: Some(WarmFailure { head, at: env().now, words: words.into() }),
            }]
        );
    }
}

#[test]
fn an_adoption_alone_keeps_no_watch_of_its_landing_branch() {
    let mut d = with_repositories(&[repository()]);
    watch(&mut d);
    let landing =
        skein_forge_client::Resource { repository: REPO, what: skein_forge_client::What::Branch(LANDING.into()) };
    assert!(!d.client.live_keys().contains(&landing), "warm jobs keep no watch of their own");
    outputs(&mut d, Event::Names { task: NAMING, resources: Box::new([crate::tiers::name(REPO, LANDING)]) });
    assert!(d.client.live_keys().contains(&landing), "a change into it keeps the one watch");
    hello(&mut d, FIRST, true, &[]);
    assert_eq!(jobs(&read_landing(&mut d, HEAD)).as_ref(), [target(FIRST, REPO, repository().project, LANDING, HEAD)]);
}

fn saved_landing() -> Box<[Stored]> {
    let mut d = with_repositories(&[repository()]);
    named_landing(&mut d);
    let kept = watch(&mut d);
    let read = read_landing(&mut d, HEAD);
    let mut saved = List::with_capacity(3);
    for request in &kept {
        if let Request::Save { record: record @ Stored::Client(skein_forge_client::Stored::Repository(_)), .. } =
            request
        {
            saved.push(record.clone()).unwrap();
        }
    }
    for request in &read {
        if let Request::Save {
            record: record @ (Stored::Client(skein_forge_client::Stored::Live(_)) | Stored::BranchHead(_)),
            ..
        } = request
        {
            saved.push(record.clone()).unwrap();
        }
    }
    saved.into_boxed()
}

fn restoring() -> Domain {
    let mut d = with_repositories(&[repository()]);
    named_landing(&mut d);
    for record in saved_landing() {
        outputs(&mut d, Event::Restore { record });
    }
    assert_eq!(d.branch_head(&crate::tiers::name(REPO, LANDING)), Some(HEAD));
    d
}

#[test]
fn unchanged_fresh_answer_enables_catch_up_without_using_the_stored_tip() {
    let mut d = restoring();
    watch(&mut d);
    assert_eq!(jobs(&hello(&mut d, FIRST, true, &[(REPO, BASE)])).as_ref(), [], "the restored tip is not ready");
    assert_eq!(jobs(&hello(&mut d, SECOND, true, &[(REPO, HEAD)])).as_ref(), []);
    let mut out = Queue::uncapped();
    let name = crate::tiers::name(REPO, LANDING);
    domain::record_owned_head(&mut d, &env(), &name, HEAD, None, &mut out);
    assert_eq!(jobs(&out).as_ref(), [], "mirroring a kept owned head isn't a fresh read");
    assert_eq!(jobs(&read_landing(&mut d, HEAD)).as_ref(), [], "the client fences the read sent before the mirror");
    assert_eq!(jobs(&read_landing(&mut d, HEAD)).as_ref(), [target(FIRST, REPO, repository().project, LANDING, HEAD)]);
}

#[test]
fn a_restart_move_without_workers_is_offered_once_per_covering_worker() {
    let mut d = restoring();
    watch(&mut d);
    assert_eq!(jobs(&read_landing(&mut d, NEWEST)).as_ref(), [], "workers have not dialled yet");
    assert_eq!(jobs(&hello(&mut d, FIRST, false, &[])).as_ref(), []);
    assert_eq!(
        jobs(&hello(&mut d, FIRST, true, &[])).as_ref(),
        [target(FIRST, REPO, repository().project, LANDING, NEWEST)]
    );
    report(&mut d, FIRST, NEWEST, WarmReport::NoHook);
    d.warm_worker_lost(FIRST);
    assert_eq!(jobs(&hello(&mut d, FIRST, true, &[])).as_ref(), [], "another hello shouldn't replay the move");
    assert_eq!(
        jobs(&hello(&mut d, SECOND, true, &[])).as_ref(),
        [target(SECOND, REPO, repository().project, LANDING, NEWEST)]
    );
}

#[test]
fn a_recovered_flight_blocks_catch_up_until_it_ends() {
    let mut d = restoring();
    assert!(d.warm_restored(FIRST, REPO, HEAD));
    assert!(!d.warm_restored(FIRST, REPO, BASE), "only one live warm task per pair");
    watch(&mut d);
    assert_eq!(jobs(&hello(&mut d, FIRST, true, &[(REPO, BASE)])).as_ref(), []);
    assert_eq!(jobs(&read_landing(&mut d, NEWEST)).as_ref(), []);
    assert_eq!(
        jobs(&report(&mut d, FIRST, HEAD, WarmReport::Warmed(HEAD))).as_ref(),
        [target(FIRST, REPO, repository().project, LANDING, NEWEST)]
    );
}

#[test]
fn an_unowned_observation_of_an_owned_branch_does_not_warm() {
    let mut d = restoring();
    watch(&mut d);
    read_landing(&mut d, HEAD);
    let name = crate::tiers::name(REPO, LANDING);
    domain::record_owned_head(&mut d, &env(), &name, HEAD, None, &mut Queue::uncapped());
    assert_eq!(jobs(&hello(&mut d, FIRST, true, &[(REPO, HEAD)])).as_ref(), []);
    let mut clock = env();
    outputs(
        &mut d,
        Event::Hint { hint: api::Hint { repository: REPO, change: api::Change::Branch(LANDING.into()), key: None } },
    );
    let delay = clock.limits.client.hinted;
    fixtures::advance(&mut d, &mut clock, delay);
    let (call, op) = fixtures::next_at(&mut d, &clock);
    assert_eq!(op, Op::Read(Read::Branch { branch: LANDING.into() }));
    assert_eq!(jobs(&fixtures::answer_at(&mut d, &clock, call, Ok(Answer::Commit(BASE)))).as_ref(), []);
    assert_eq!(d.branch_head(&name), Some(HEAD));
    let mut out = Queue::uncapped();
    domain::record_owned_head(&mut d, &clock, &name, NEWEST, None, &mut out);
    assert_eq!(jobs(&out).as_ref(), [target(FIRST, REPO, repository().project, LANDING, NEWEST)]);
}

#[test]
fn loss_keeps_rows_withdrawal_and_unadoption_erase_them_and_ignore_ends() {
    let mut d = with_repositories(&[repository()]);
    hello(&mut d, FIRST, true, &[(REPO, BASE)]);
    hello(&mut d, SECOND, true, &[(REPO, BASE)]);
    pushed(&mut d, REPO, LANDING, HEAD);
    d.warm_worker_lost(FIRST);
    assert_eq!(d.warm_rows().len(), 2);
    let mut out = Queue::uncapped();
    d.warm_worker_withdrawn(FIRST, &mut out);
    assert!(marked(&out));
    assert_eq!(d.warm_rows().len(), 1);
    assert!(report(&mut d, FIRST, HEAD, WarmReport::Warmed(HEAD)).is_empty());
    assert!(outputs(&mut d, Event::ForgetAdoption { repository: REPO, restore: None }).contains(&Request::MarkedBases));
    assert_eq!(d.warm_rows().as_slice(), []);
    assert!(report(&mut d, SECOND, HEAD, WarmReport::Warmed(HEAD)).is_empty());
    assert!(hello(&mut d, SECOND, true, &[(REPO, BASE)]).is_empty());
}

#[test]
fn replacing_the_landing_branch_retires_its_observed_tip() {
    let row = repository();
    let mut d = with_repositories(core::slice::from_ref(&row));
    pushed(&mut d, REPO, LANDING, HEAD);
    let replacement = Repository { landing: OTHER_BRANCH.into(), ..row.clone() };
    for adoption in [replacement, row.clone()] {
        let replaced = outputs(&mut d, Event::ForgetAdoption { repository: REPO, restore: Some(adoption) });
        for request in replaced {
            assert!(!matches!(request, Request::WarmJob(_)));
        }
    }
    assert_eq!(
        jobs(&hello(&mut d, FIRST, true, &[(REPO, BASE)])).as_ref(),
        [],
        "the old watch's tip is not known anew"
    );
    assert_eq!(jobs(&pushed(&mut d, REPO, LANDING, HEAD)).as_ref(), [target(FIRST, REPO, row.project, LANDING, HEAD)]);
}

#[test]
fn warm_rows_sort_by_worker_then_owner_slash_name_and_include_failure_only() {
    let earlier = Repository { provider: OTHER_REPO, owner: b"org-base".as_slice().into(), ..repository() };
    let mut d = with_repositories(&[repository(), earlier]);
    hello(&mut d, SECOND, true, &[(OTHER_REPO, BASE), (REPO, HEAD)]);
    hello(&mut d, FIRST, true, &[]);
    pushed(&mut d, REPO, LANDING, HEAD);
    report(&mut d, FIRST, HEAD, WarmReport::Cancelled);
    let rows = d.warm_rows();
    let mut actual = List::with_capacity(rows.len());
    for row in &rows {
        actual.push((row.worker, row.repository, row.base)).unwrap();
    }
    assert_eq!(actual.as_slice(), [(FIRST, REPO, None), (SECOND, OTHER_REPO, Some(BASE)), (SECOND, REPO, Some(HEAD))]);
}
