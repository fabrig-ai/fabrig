//! Tier lifecycle stories.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::wildcard_enum_match_arm,
    reason = "ordinary lifecycle stories collect and inspect requests outside the step implementation"
)]
use super::*;
use core::fmt::Write as _;
use fixtures::{BASE, CHANGE, HEAD, OPEN};
use skein_forge::api;
use temper_engine_domain_forge_landing as keys;
use temper_engine_domain_forge_tiers as p;
mod clock;
pub(crate) mod filing;
mod goals;
mod hold;
mod named_results;
mod post;
mod red;
mod specification;
mod unconfigured;
mod waits;

const TIER: &[u8] = b"browser";
const TIER_TASK: u64 = 61;
const NEXT_TASK: u64 = 62;
const DISPATCH: u64 = 21;
const RELEASE: u64 = 22;
const RUN: u64 = 71;
const JOB: u64 = 81;
const NEXT_TIP: api::Commit = [6; 32];
const LAST_TIP: api::Commit = [7; 32];
const READ: Token = Token::new(1_u64 << 59);
const RETRIES: u32 = 2; // The fixture's configured tier_retries.
const SMALL_RANGE: usize = 3; // 2 * one live change + 1.
pub(super) fn restoring(branch: Option<&[u8]>) -> Domain {
    restoring_following(match branch {
        Some(branch) => Follows::Branch(branch.into()),
        None => Follows::Landing,
    })
}
fn restoring_following(follows: Follows) -> Domain {
    restoring_in(domain(), follows)
}
fn restoring_in(mut d: Domain, follows: Follows) -> Domain {
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    configure_tiers(&mut d, Box::new([browser_tier(follows)]));
    d
}
fn browser_tier(follows: Follows) -> Tier {
    Tier {
        name: TIER.into(),
        workflow: b"tier.yml".as_slice().into(),
        ignored: Box::new([b"docs".as_slice().into()]),
        artifact: b"report".as_slice().into(),
        format: p::Format::Lines,
        results: None,
        follows,
        span: None,
        description: Box::default(),
    }
}
fn configure_tiers(d: &mut Domain, tiers: Box<[Tier]>) {
    assert!(d.project_landing(
        5,
        temper_engine_domain_forge_change::Way::Queue,
        Box::new([RepositoryGates { repository: REPO, gates: Box::new([]), tiers }]),
        temper_engine_domain_forge_landing::Project::DEFAULT,
        AfterLanding {
            wait: temper_engine_domain_forge_change::Wait::Cleared,
            verdict: p::Settings { retries: RETRIES, suspects: p::Suspects::Bisect },
            bound: Duration::from_secs(7200)
        }
    ));
}
/// Complete the restart's branch reads before exercising the restored tier's policy.
fn fresh_reads(d: &mut Domain, tip: api::Commit) {
    for _ in 0..LIMITS.client.pending {
        if domain::fresh_reads_in(d) {
            return;
        }
        let (call, op) = fixtures::next_at(d, &env());
        assert!(matches!(op, api::Op::Read(api::Read::Branch { .. })), "{op:?}");
        fixtures::answer(d, call, Ok(api::Answer::Commit(tip)));
    }
    assert!(domain::fresh_reads_in(d));
}

fn configured(branch: Option<&[u8]>) -> Domain {
    let mut d = restoring(branch);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    d
}
pub(super) fn row(d: &Domain) -> &TierRow {
    d.tiers.get(&(REPO, TIER.into())).expect("tier row")
}
fn main_name() -> Name {
    Name { forge: REPO.forge, repository: REPO.repository, what: What::Branch(Box::new([b"main".as_slice().into()])) }
}
fn seen(d: &mut Domain, before: Option<api::Commit>, after: api::Commit) -> Box<[Request]> {
    let name = main_name();
    d.heads.insert(name.clone(), BranchHead { name, commit: after, owned: false }).unwrap();
    let mut out = Queue::uncapped();
    crate::tiers::observed(d, &env(), REPO, b"main", before, after, &mut out);
    collect(out)
}
fn collect(mut out: Queue<Request>) -> Box<[Request]> {
    let mut values = Vec::new();
    while let Some(request) = out.pop() {
        values.push(request);
    }
    values.into_boxed_slice()
}
pub(super) fn key_trees(d: &mut Domain) -> Box<[Request]> {
    let mut all = Vec::new();
    // One branch watch, the baseline and at most the range's tips need answers.
    for _ in 0..LIMITS.changes * 2 + 3 {
        if d.tier_ops.reads.is_empty() {
            break;
        }
        let (call, op) = fixtures::next_call(d);
        let tip = match op {
            api::Op::Read(api::Read::Tree { object, .. }) => object,
            api::Op::Read(api::Read::Branch { branch }) => {
                let name = Name {
                    forge: REPO.forge,
                    repository: REPO.repository,
                    what: What::Branch(branch.split(|byte| *byte == b'/').map(Box::from).collect()),
                };
                let tip = d.heads.get(&name).map_or(BASE, |head| head.commit);
                all.extend(fixtures::answer(d, call, Ok(api::Answer::Commit(tip))));
                continue;
            }
            api::Op::Read(api::Read::Runs { .. }) if !d.tier_ops.follows.contains_key(&(REPO, TIER.into())) => {
                // A dropped run's listing can precede the new baseline's read.
                all.extend(fixtures::answer(d, call, Ok(api::Answer::Runs { runs: Box::new([]), more: false })));
                continue;
            }
            _ => panic!("key tree read: {op:?}"),
        };
        let source = if tip == HEAD { BASE } else { tip };
        let entries = Box::new([
            api::TreeEntry {
                name: b"docs".as_slice().into(),
                mode: 0o100_644,
                kind: api::TreeEntryKind::Blob,
                object: tip,
            },
            api::TreeEntry {
                name: b"src".as_slice().into(),
                mode: 0o100_644,
                kind: api::TreeEntryKind::Blob,
                object: source,
            },
        ]);
        all.extend(fixtures::answer(d, call, Ok(api::Answer::Tree { entries, more: false })));
    }
    all.into_boxed_slice()
}
fn baseline_tip(d: &mut Domain, tip: api::Commit) {
    assert_eq!(requests(&baseline_answer(d, Ok(api::Answer::Commit(tip)))).len(), 0);
}
fn baseline(d: &mut Domain) -> Box<[Request]> {
    seen(d, None, BASE);
    baseline_tip(d, BASE);
    key_trees(d)
}
fn attach(d: &mut Domain, number: u64, task: u64) {
    outputs(d, Event::TierTask { repository: REPO, tier: TIER.into(), number, task });
}
fn tier_step(d: &mut Domain, entry: u64, released: bool) -> Box<[Request]> {
    outputs(
        d,
        Event::StepTier {
            task: row(d).task.expect("tier task"),
            entry,
            heard: TierHeard { released, message_bytes: 4096 },
        },
    )
}
fn made(d: &mut Domain, entry: u64, made: skein_forge_client::Made) {
    outcome(d, entry, skein_forge_client::Outcome::Made { made, found: false });
}
fn outcome(d: &mut Domain, entry: u64, outcome: skein_forge_client::Outcome) {
    if let Some(kept) = d.entries.get_mut(&entry) {
        kept.entry.start = Some(skein_forge_client::Position { at: env().now, comment: 0, review: 0, review_page: 1 });
    }
    let mut out = Queue::uncapped();
    crate::tiers::outcome(d, &env(), entry, outcome, &mut out);
    d.entries.remove(&entry);
}
#[test]
fn a_tier_waits_when_a_call_has_reserved_the_last_room() {
    let mut d = configured(None);
    baseline(&mut d);
    attach(&mut d, 1, TIER_TASK);
    settled_step(&mut d, OPEN, false);
    made(&mut d, OPEN, skein_forge_client::Made::Branch(BASE));
    for number in 100..100 + u64::from(LIMITS.entries - 1) {
        outputs(&mut d, Event::Enqueue { entry: status(number, 7) });
    }
    let owner = Token::new(501);
    assert!(d.reserve_call(&env(), owner, 1));
    let waiting = tier_step(&mut d, DISPATCH, false);
    assert_eq!(choice(&waiting), Some(&TierDecision::Wait { until: None }));
    assert!(!d.entries.contains_key(&DISPATCH));
    d.unreserve_call(&env(), owner, 1, &mut Queue::uncapped());
    let sent = tier_step(&mut d, DISPATCH, false);
    assert!(sent.iter().any(|request| matches!(request, Request::Save { record: Stored::Entry { entry, .. }, .. } if entry.number == DISPATCH)));
    assert!(matches!(d.entries.get(&DISPATCH).unwrap().entry.effect.write, api::Write::Dispatch { .. }));
}

#[test]
fn a_tier_waits_for_a_gate_and_restored_tiers_reserve_the_workflow() {
    let mut d = configured(None);
    baseline(&mut d);
    attach(&mut d, 1, TIER_TASK);
    settled_step(&mut d, OPEN, false);
    made(&mut d, OPEN, skein_forge_client::Made::Branch(BASE));
    let gate_key =
        ReceiptKey { project: 5, repository: REPO, check: Check::Gate(b"gate".as_slice().into()), key: [8; 32] };
    let mut gate = runs::follow();
    gate.task = TIER_TASK + 100;
    gate.workflow = b"tier.yml".as_slice().into();
    gate.commit = BASE;
    gate.inputs = landing::inputs(BASE, gate_key.key, None, false);
    let gate_inputs = gate.inputs.clone();
    d.landing.flights.insert(gate_key.clone(), gate).unwrap();
    let out = tier_step(&mut d, DISPATCH, false);
    assert_eq!(choice(&out), Some(&TierDecision::Wait { until: None }));
    assert!(!d.entries.contains_key(&DISPATCH), "no dispatch effect while the gate is live");
    let poll = row(&d).flight.as_ref().unwrap().next.expect("the waiter has its own poll");
    assert!(!crate::runs::busy(&d, REPO, b"tier.yml", BASE, &gate_inputs), "an unsent tier reserves nothing");
    let mut later = env();
    later.now = poll;
    let mut out = Queue::uncapped();
    crate::tiers::fire(&mut d, &later, &mut out);
    assert!(out.iter().any(|request| matches!(request, Request::WakeProcedure { task } if *task == TIER_TASK)));
    d.landing.flights.get_mut(&gate_key).unwrap().outcome = Some(keys::Verdict::Passed);
    tier_step(&mut d, DISPATCH + 1, false);
    assert!(matches!(d.entries.get(&(DISPATCH + 1)).unwrap().entry.effect.write, api::Write::Dispatch { .. }));
    let saved = row(&d).clone();
    let mut restored = restoring(None);
    outputs(&mut restored, Event::Restore { record: Stored::Tier(saved) });
    assert!(restored.tier_ops.follows.is_empty());
    assert!(
        crate::runs::busy(&restored, REPO, b"tier.yml", BASE, &gate_inputs),
        "a restored dispatch counts before tier restart reconstructs its follower"
    );
    made(&mut d, DISPATCH + 1, skein_forge_client::Made::Set);
    completed(&mut d, api::Conclusion::Success, None);
    assert!(!crate::runs::busy(&d, REPO, b"tier.yml", BASE, &gate_inputs), "an ended tier releases its workflow");
}

fn dispatching() -> Domain {
    dispatching_in(configured(None))
}
fn dispatching_in(mut d: Domain) -> Domain {
    baseline(&mut d);
    attach(&mut d, 1, TIER_TASK);
    settled_step(&mut d, OPEN, false);
    made(&mut d, OPEN, skein_forge_client::Made::Branch(BASE));
    settled_step(&mut d, DISPATCH, false);
    d
}
pub(super) fn dispatched() -> Domain {
    let mut d = dispatching();
    made(&mut d, DISPATCH, skein_forge_client::Made::Set);
    d
}
fn workflow(d: &Domain, conclusion: api::Conclusion, failed_step: Option<u32>) -> api::Run {
    api::Run {
        id: RUN,
        number: 1,
        workflow: b"tier.yml".as_slice().into(),
        commit: d
            .tier_ops
            .follows
            .get(&(REPO, TIER.into()))
            .map_or(row(d).record.run.as_ref().unwrap().tip, |follow| follow.commit),
        event: api::Event::Dispatch,
        actor: 7,
        state: api::RunState::Completed,
        conclusion: Some(conclusion),
        url: b"https://forge.example/run/71".as_slice().into(),
        created: env().now,
        jobs: match failed_step {
            Some(number) => Box::new([api::RunJob {
                id: JOB,
                name: b"tests".as_slice().into(),
                attempt: 1,
                state: api::RunState::Completed,
                conclusion: Some(api::Conclusion::Failure),

                steps: 3,
                step: Some(api::Step { number, name: b"step".as_slice().into() }),
            }]),
            None => Box::new([]),
        },
    }
}
fn answer(d: &mut Domain, answer: api::Answer) -> Box<[Request]> {
    answer_at(d, &env(), answer)
}
fn answer_at(d: &mut Domain, clock: &Env<Limits>, answer: api::Answer) -> Box<[Request]> {
    d.tier_ops
        .reads
        .insert(READ, crate::tiers::Read { tier: (REPO, TIER.into()), baseline: false, job_state: false })
        .unwrap();
    let mut out = Queue::uncapped();
    crate::tiers::answered(d, clock, READ, Ok(answer), &mut out);
    collect(out)
}
fn completed(d: &mut Domain, conclusion: api::Conclusion, failed_step: Option<u32>) {
    let run = workflow(d, conclusion, failed_step);
    answer(d, api::Answer::Runs { runs: Box::new([run.clone()]), more: false });
    answer(d, api::Answer::Run(run));
}
fn finish(d: &mut Domain) -> Box<[Request]> {
    settled_step(d, RELEASE, false);
    made(d, RELEASE, skein_forge_client::Made::Set);
    let mut out = settled_step(d, RELEASE + 1, false);
    // Stories without log fixtures finish the disposable read as unavailable.
    if row(d).record.run.is_some() && row(d).result.is_some() {
        let owner = *d.tier_ops.reads.iter().next().expect("red run read").0;
        let mut reads = Queue::uncapped();
        crate::tiers::answered(d, &env(), owner, Err(api::Error::Missing), &mut reads);
        out = settled_step(d, RELEASE + 2, false);
    }
    posted(d, out)
}
fn posted(d: &mut Domain, out: Box<[Request]>) -> Box<[Request]> {
    let mut all = out.into_vec();
    for entry in 1000..1100 {
        let Some(posting) = &row(d).posting else { break };
        if posting.part != 0 && posting.next > u32::try_from(posting.comments.len()).unwrap() {
            break;
        }
        if let Some(entry) = posting.entry {
            made(d, entry, skein_forge_client::Made::Set);
        }
        all.extend(tier_step(d, entry, false));
        if row(d).task.is_none() {
            break;
        }
    }
    all.into_boxed_slice()
}
fn settled_step(d: &mut Domain, entry: u64, released: bool) -> Box<[Request]> {
    let out = tier_step(d, entry, released);
    posted(d, out)
}
fn requests(out: &[Request]) -> Vec<(u64, api::Commit)> {
    out.iter()
        .filter_map(|request| match request {
            Request::TierRun { number, tip, .. } => Some((*number, *tip)),
            _ => None,
        })
        .collect()
}
fn join_words(parts: &[&[u8]]) -> Box<[u8]> {
    parts.concat().into_boxed_slice()
}
fn choice(out: &[Request]) -> Option<&TierDecision> {
    out.iter().rev().find_map(|request| match request {
        Request::TierDecision { decision, .. } => Some(decision),
        _ => None,
    })
}
fn baseline_answer(d: &mut Domain, result: Result<api::Answer, api::Error>) -> Box<[Request]> {
    let (owner, read) = d.tier_ops.reads.iter().next().expect("tier-owned fresh baseline read");
    assert_eq!(read.tier, (REPO, TIER.into()));
    assert!(read.baseline);
    let owner = *owner;
    let expected = match &crate::tiers::configured_all(d, REPO).first().unwrap().follows {
        Follows::Landing => b"main".as_slice().into(),
        Follows::Branch(branch) => branch.clone(),
        Follows::Goals => panic!("goal tiers have no baseline"),
    };
    let mut out = Vec::new();
    // The branch watch can be served before the tier's own fresh read.
    for _ in 0_u8..2 {
        let (call, op) = fixtures::next_call(d);
        assert_eq!(op, api::Op::Read(api::Read::Branch { branch: expected.clone() }));
        out.extend(fixtures::answer(d, call, result.clone()));
        if !d.tier_ops.reads.contains_key(&owner) {
            return out.into_boxed_slice();
        }
    }
    panic!("the tier's baseline read must be answered")
}

#[test]
fn baseline_reads_past_a_stale_head_at_start_and_restart() {
    for restart in [false, true] {
        let mut d = restoring(None);
        let name = main_name();
        outputs(&mut d, Event::Restore { record: Stored::BranchHead(BranchHead { name, commit: BASE, owned: false }) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        let mut out = Queue::uncapped();
        if restart {
            crate::tiers::restart(&mut d, &env(), &mut out);
        } else {
            crate::tiers::start_due(&mut d, &env(), REPO, &mut out);
        }
        assert_eq!(requests(&collect(out)).len(), 0);
        assert!(row(&d).baseline.is_none(), "a restored head is not a baseline");
        assert_eq!(requests(&outputs(&mut d, Event::CatchUp)).len(), 0);
        assert_eq!(d.tier_ops.reads.len(), 1);
        let out = baseline_answer(&mut d, Ok(api::Answer::Commit(NEXT_TIP)));
        assert_eq!(requests(&out).len(), 0);
        assert_eq!(requests(&key_trees(&mut d)), [(1, NEXT_TIP)]);
        assert!(row(&d).record.run.as_ref().unwrap().landings.is_empty());
    }
}

#[test]
fn moves_before_the_baseline_answer_are_not_landings() {
    let mut d = configured(None);
    seen(&mut d, None, BASE);
    let out = seen(&mut d, Some(BASE), HEAD);
    assert_eq!(requests(&out).len(), 0);
    assert!(row(&d).baseline.is_none(), "a move cannot choose the baseline");
    assert!(row(&d).pending.is_empty());
    baseline_answer(&mut d, Ok(api::Answer::Commit(NEXT_TIP)));
    assert_eq!(requests(&key_trees(&mut d)), [(1, NEXT_TIP)]);
    assert!(row(&d).record.run.as_ref().unwrap().landings.is_empty());
    attach(&mut d, 1, TIER_TASK);
    settled_step(&mut d, OPEN, false);
    made(&mut d, OPEN, skein_forge_client::Made::Branch(NEXT_TIP));
    settled_step(&mut d, DISPATCH, false);
    made(&mut d, DISPATCH, skein_forge_client::Made::Set);
    completed(&mut d, api::Conclusion::Success, None);
    assert_eq!(requests(&finish(&mut d)).len(), 0);
    assert!(row(&d).pending.is_empty());
    assert!(row(&d).record.run.is_none());
    assert_eq!(row(&d).record.judged.unwrap().tip, NEXT_TIP);
    seen(&mut d, Some(NEXT_TIP), LAST_TIP);
    assert_eq!(requests(&key_trees(&mut d)), [(2, LAST_TIP)]);
    assert_eq!(row(&d).record.run.as_ref().unwrap().landings.len(), 1);
}

#[test]
fn a_missing_baseline_branch_waits_for_its_next_move() {
    let mut d = restoring(None);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let mut out = Queue::uncapped();
    crate::tiers::start_due(&mut d, &env(), REPO, &mut out);
    assert_eq!(requests(&collect(out)).len(), 0);
    assert_eq!(requests(&outputs(&mut d, Event::CatchUp)).len(), 0);
    let out = baseline_answer(&mut d, Err(api::Error::Missing));
    assert_eq!(requests(&out).len(), 0);
    assert!(row(&d).baseline.is_none());
    assert!(row(&d).record.run.is_none());
    assert!(d.tier_ops.reads.is_empty());
    seen(&mut d, None, BASE);
    baseline_answer(&mut d, Ok(api::Answer::Commit(BASE)));
    assert_eq!(requests(&key_trees(&mut d)), [(1, BASE)]);
    assert!(row(&d).record.run.as_ref().unwrap().landings.is_empty());
}

#[test]
fn a_baseline_waits_for_another_tier_read() {
    let mut d = restoring(None);
    d.tier_ops
        .reads
        .insert(READ, crate::tiers::Read { tier: (REPO, TIER.into()), baseline: false, job_state: false })
        .unwrap();
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    assert_eq!(requests(&outputs(&mut d, Event::CatchUp)).len(), 0);
    assert_eq!(d.tier_ops.reads.len(), 1, "wait for the occupied read slot");
    assert!(row(&d).baseline.is_none());
    let mut out = Queue::uncapped();
    crate::tiers::answered(&mut d, &env(), READ, Err(api::Error::Missing), &mut out);
    assert_eq!(requests(&collect(out)).len(), 0);
    assert_eq!(d.tier_ops.reads.len(), 1, "the baseline now owns the read slot");
    baseline_answer(&mut d, Ok(api::Answer::Commit(NEXT_TIP)));
    assert_eq!(requests(&key_trees(&mut d)), [(1, NEXT_TIP)]);
}

#[test]
fn a_late_baseline_answer_keeps_the_baseline_and_its_later_moves() {
    let mut d = configured(None);
    let owner = *d.tier_ops.reads.iter().next().expect("baseline read").0;
    // A baseline has started by another path while the read was in flight.
    d.tiers.get_mut(&(REPO, TIER.into())).unwrap().baseline = Some(TierLanding { commit: BASE, key: None });
    seen(&mut d, Some(BASE), LAST_TIP);
    let mut out = Queue::uncapped();
    crate::tiers::answered(&mut d, &env(), owner, Ok(api::Answer::Commit(NEXT_TIP)), &mut out);
    assert_eq!(requests(&collect(out)).len(), 0);
    assert_eq!(row(&d).baseline.unwrap().commit, BASE);
    assert_eq!(row(&d).pending.len(), 1);
    assert_eq!(row(&d).pending[0].commit, LAST_TIP);
    assert_eq!(requests(&key_trees(&mut d)), [(1, BASE)]);
    assert!(row(&d).record.run.as_ref().unwrap().landings.is_empty());
}

#[test]
fn first_tip_starts_a_baseline_with_no_landings() {
    let mut d = configured(None);
    let out = baseline(&mut d);
    assert_eq!(requests(&out), [(1, BASE)]);
    assert!(row(&d).record.run.as_ref().unwrap().landings.is_empty());
    let mut again = Queue::uncapped();
    crate::tiers::start_due(&mut d, &env(), REPO, &mut again);
    assert_eq!(requests(&collect(again)).len(), 0);
}
#[test]
fn green_run_releases_its_branch_and_makes_a_receipt() {
    let mut d = dispatched();
    completed(&mut d, api::Conclusion::Success, None);
    let out = settled_step(&mut d, RELEASE, false);
    let deleted = &d.entries.get(&RELEASE).unwrap().entry;
    assert_eq!(deleted.effect.write, api::Write::DeleteBranch { branch: b"temper/tier/browser.1".as_slice().into() });
    let mut released = false;
    for request in &out {
        if let Request::Save { release: Some(number), .. } = request {
            released |= *number == RELEASE;
        }
    }
    assert!(released);
    assert!(d.describe_tier_effect(TIER_TASK, RELEASE).is_none());
    made(&mut d, RELEASE, skein_forge_client::Made::Set);
    d.wait_tier(&env(), TIER_TASK, None);
    let out = settled_step(&mut d, RELEASE + 1, false);
    assert_eq!(
        choice(&out),
        Some(&TierDecision::Done { words: b"Tier browser run 1: green, cleared 0 landings".as_slice().into() })
    );
    assert!(row(&d).record.run.is_none());
    assert_eq!(d.next_wall_deadline(), None);
    assert!(row(&d).pending.is_empty());
    assert_eq!(row(&d).record.judged.unwrap().tip, BASE);
    assert!(d.landing.receipts.iter().any(|(key, receipt)| key.check == Check::Tier(TIER.into())
        && receipt.passed
        && receipt.failures == Some(p::Failures::Tests(Box::new([])))));
}
#[test]
fn two_moves_during_a_run_start_one_at_the_newest_tip() {
    let mut d = dispatched();
    seen(&mut d, Some(BASE), NEXT_TIP);
    seen(&mut d, Some(NEXT_TIP), LAST_TIP);
    key_trees(&mut d);
    completed(&mut d, api::Conclusion::Success, None);
    let out = finish(&mut d);
    assert_eq!(requests(&out), [(2, LAST_TIP)]);
    assert_eq!(
        row(&d).record.run.as_ref().unwrap().landings.iter().map(|landing| landing.commit).collect::<Vec<_>>(),
        [NEXT_TIP, LAST_TIP]
    );
    assert!(row(&d).pending.is_empty());
}
#[test]
fn ignored_documentation_is_judged_by_receipt_without_dispatch() {
    let mut d = dispatched();
    completed(&mut d, api::Conclusion::Success, None);
    finish(&mut d);
    seen(&mut d, Some(BASE), HEAD);
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::LandingLog(LandingLog {
                repository: REPO,
                landings: Box::new([LoggedLanding {
                    commit: HEAD,
                    branch: b"main".as_slice().into(),
                    at: env().wall,
                    changes: Box::new([]),
                    tiers: Box::new([LoggedTier { tier: TIER.into(), verdict: LoggedVerdict::Verifying }]),
                    checks: None,
                }]),
                recent_main: None,
                attempts: Box::new([]),
            }),
        },
    );
    let out = key_trees(&mut d);
    assert_eq!(requests(&out), [(2, HEAD)]);
    attach(&mut d, 2, NEXT_TASK);
    let out = outputs(
        &mut d,
        Event::StepTier {
            task: NEXT_TASK,
            entry: RELEASE + 2,
            heard: TierHeard { released: false, message_bytes: 4096 },
        },
    );
    let out = posted(&mut d, out);
    assert_eq!(
        choice(&out),
        Some(&TierDecision::Done { words: b"Tier browser run 2: green, cleared 1 landing".as_slice().into() })
    );
    assert!(d.entries.is_empty());
    assert_eq!(row(&d).record.judged.unwrap().tip, HEAD);
    // The receipt was for the same tree key at BASE, not for HEAD.
    assert_eq!(
        d.logged_tiers(REPO, HEAD),
        &[LoggedTier {
            tier: TIER.into(),
            verdict: LoggedVerdict::Cleared {
                run: 2,
                whole: Some(TierExecution {
                    run: ReceiptRun { id: RUN, number: 1, url: b"https://forge.example/run/71".as_slice().into() },
                    commit: BASE
                }),
            },
        }]
    );
}
#[test]
fn outside_push_is_kept_in_the_next_range() {
    let mut d = dispatched();
    seen(&mut d, Some(BASE), NEXT_TIP);
    key_trees(&mut d);
    completed(&mut d, api::Conclusion::Success, None);
    finish(&mut d);
    let run = row(&d).record.run.as_ref().unwrap();
    assert_eq!(run.landings.len(), 1);
    assert_eq!(run.landings[0].commit, NEXT_TIP);
    assert!(!d.landed.contains_key(&NEXT_TIP));
}
#[test]
fn setup_fault_is_retried_then_green() {
    let mut d = dispatched();
    completed(&mut d, api::Conclusion::Failure, Some(0));
    let out = settled_step(&mut d, DISPATCH + 1, false);
    assert_eq!(
        d.entries.get(&(DISPATCH + 1)).unwrap().entry.effect.write,
        api::Write::Rerun { attempt: api::JobAttempt { head: BASE, run: RUN, job: JOB, attempt: 1 } }
    );
    assert_eq!(choice(&out), Some(&TierDecision::Wait { until: None }));
    made(&mut d, DISPATCH + 1, skein_forge_client::Made::Set);
    completed(&mut d, api::Conclusion::Success, None);
    let out = finish(&mut d);
    assert_eq!(
        choice(&out),
        Some(&TierDecision::Done { words: b"Tier browser run 1: green, cleared 0 landings".as_slice().into() })
    );
}
#[test]
fn failed_run_without_a_report_is_a_fault() {
    let mut d = dispatched();
    completed(&mut d, api::Conclusion::Failure, Some(1));
    let mut out = Queue::uncapped();
    d.tier_ops
        .reads
        .insert(READ, crate::tiers::Read { tier: (REPO, TIER.into()), baseline: false, job_state: false })
        .unwrap();
    crate::tiers::answered(&mut d, &env(), READ, Err(api::Error::Missing), &mut out);
    let run = row(&d).record.run.as_ref().unwrap();
    assert_eq!((run.faults, &run.part), (1, &p::Part::Whole));
    assert!(row(&d).result.is_none());
    assert!(d.landing.receipts.is_empty());
}
#[test]
fn a_failed_run_whose_report_never_arrives_holds_as_a_runner_fault_after_its_retries() {
    let mut d = dispatched();
    for fault in 1..=RETRIES + 1 {
        completed(&mut d, api::Conclusion::Failure, Some(1));
        d.tier_ops
            .reads
            .insert(READ, crate::tiers::Read { tier: (REPO, TIER.into()), baseline: false, job_state: false })
            .unwrap();
        let mut out = Queue::uncapped();
        crate::tiers::answered(&mut d, &env(), READ, Err(api::Error::Missing), &mut out);
        let run = row(&d).record.run.as_ref().unwrap();
        assert_eq!((run.faults, &run.part), (fault, &p::Part::Whole));
        assert!(row(&d).result.is_none());
        if fault <= RETRIES {
            let entry = DISPATCH + u64::from(fault);
            settled_step(&mut d, entry, false);
            made(&mut d, entry, skein_forge_client::Made::Set);
        }
    }
    let out = settled_step(&mut d, RELEASE + 3, false);
    let Some(TierDecision::Held { words }) = choice(&out) else { panic!("held after its runner faults: {out:?}") };
    assert!(words.starts_with(b"Tier browser run 1 held after 3 runner faults"), "{}", String::from_utf8_lossy(words));
    assert!(row(&d).result.is_none());
    assert!(d.landing.receipts.is_empty());
}
#[test]
fn exhausted_faults_hold_until_released_then_run_green() {
    for held in [false, true] {
        let mut d = dispatched();
        if held {
            hold::act(&mut d, TierAct::Hold { reason: b"maintenance".as_slice().into() });
        }
        for fault in 0..=RETRIES {
            completed(&mut d, api::Conclusion::Cancelled, None);
            if fault < RETRIES {
                let entry = DISPATCH + u64::from(fault) + 1;
                settled_step(&mut d, entry, false);
                made(&mut d, entry, skein_forge_client::Made::Set);
            }
        }
        let out = settled_step(&mut d, RELEASE + 3, false);
        assert_eq!(
            choice(&out),
            Some(&TierDecision::Held {
                words: b"Tier browser run 1 held after 3 runner faults, last: cancelled".as_slice().into()
            })
        );
        assert_eq!(row(&d).hold.is_some(), held);
        settled_step(&mut d, RELEASE + 4, true);
        assert_eq!(row(&d).hold.is_some(), held);
        assert_eq!(row(&d).record.run.as_ref().unwrap().faults, 0);
        let api::Write::Dispatch { .. } = d.entries.get(&(RELEASE + 4)).unwrap().entry.effect.write else {
            panic!("released run dispatches afresh")
        };
        made(&mut d, RELEASE + 4, skein_forge_client::Made::Set);
        completed(&mut d, api::Conclusion::Success, None);
        let out = finish(&mut d);
        assert_eq!(
            choice(&out),
            Some(&TierDecision::Done { words: b"Tier browser run 1: green, cleared 0 landings".as_slice().into() })
        );
    }
}

#[test]
fn a_fault_hold_reads_pending_jobs_once_and_keeps_whole_clauses() {
    for (count, unread) in [(4, false), (1, true)] {
        let mut d = dispatched();
        d.tiers.get_mut(&(REPO, TIER.into())).unwrap().record.run.as_mut().unwrap().faults = RETRIES;
        let mut run = workflow(&d, api::Conclusion::Success, Some(1));
        run.state = api::RunState::Running;
        run.conclusion = None;
        run.jobs = (0..count)
            .map(|id| api::RunJob {
                id: JOB + id,
                name: format!("job{id}").into_bytes().into(),
                attempt: 1,
                state: api::RunState::Waiting,
                conclusion: None,
                steps: 3,
                step: None,
            })
            .collect();
        answer(&mut d, api::Answer::Runs { runs: Box::new([run.clone()]), more: false });
        run.commit = NEXT_TIP;
        answer(&mut d, api::Answer::Run(run));
        assert_eq!(row(&d).held, Some(TierHeld::Faults(keys::Fault::OtherCommit)));
        settled_step(&mut d, 100, false);
        let mut out = settled_step(&mut d, 101, false);
        assert!(!matches!(choice(&out), Some(TierDecision::Held { .. })), "gather first");
        let mut clauses = String::new();
        for id in 0..count.min(8) {
            let (owner, read) = d.tier_ops.reads.iter().find(|(_, read)| read.job_state).expect("pending job read");
            let owner = *owner;
            assert!(read.job_state);
            let attempt = api::JobAttempt { head: NEXT_TIP, run: RUN, job: JOB + id, attempt: 1 };
            let state = match id % 4 {
                0 => api::JobState::Waiting,
                1 => api::JobState::Blocked,
                2 => api::JobState::Running,
                _ => api::JobState::Completed,
            };
            let why = if unread {
                "pending, its job unread"
            } else {
                match state {
                    api::JobState::Waiting => "waiting for a runner labelled docker, linux",
                    api::JobState::Blocked => "blocked by the jobs it needs",
                    api::JobState::Running => "running at step 2, test",
                    api::JobState::Completed => "completed",
                }
            };
            write!(&mut clauses, "; job{id}: {why}").unwrap();
            let answer = if unread {
                Err(api::Error::MissingJob)
            } else {
                Ok(api::Answer::JobState {
                    attempt,
                    state,
                    labels: Box::new([b"docker".as_slice().into(), b"linux".as_slice().into()]),
                    step: (state == api::JobState::Running)
                        .then(|| api::Step { number: 2, name: b"test".as_slice().into() }),
                    cut: false,
                })
            };
            let mut answered = Queue::uncapped();
            crate::tiers::answered(&mut d, &env(), owner, answer, &mut answered);
            out = settled_step(&mut d, 110 + id, false);
        }
        let expected = TierDecision::Held {
            words: format!("Tier browser run 1 held after 3 runner faults, last: other commit{clauses}")
                .into_bytes()
                .into(),
        };
        assert_eq!(choice(&out), Some(&expected));
        let out = settled_step(&mut d, 120, false);
        assert_eq!(choice(&out), Some(&expected));
        assert!(d.tier_ops.reads.is_empty(), "do not gather a second time");
        assert_eq!(
            row(&d).posting.as_ref().unwrap().description.as_ref(),
            b"held after 3 runner faults, last: other commit"
        );
        settled_step(&mut d, 121, true);
        assert!(!d.stall_words.contains_key(&TIER_TASK), "release drops clauses");
    }
    hold_report_limits();
}

// The report bounds job reads and retains only whole clauses, including its remainder.
fn hold_report_limits() {
    let d = dispatched();
    let mut run = workflow(&d, api::Conclusion::Success, None);
    run.jobs = (0..10)
        .map(|id| api::RunJob {
            id: JOB.checked_add(id).expect("bounded pending jobs"),
            name: format!("job{id}").into_bytes().into(),
            attempt: 1,
            state: api::RunState::Waiting,
            conclusion: None,
            steps: 3,
            step: None,
        })
        .collect();
    let report = stall::Report::run(&run);
    let mut clauses = String::new();
    for id in 0..8_u64 {
        write!(&mut clauses, "; job{id}: pending, its job unread").unwrap();
    }
    assert_eq!(
        report.words(b"held", jig_domain_tasks::HOLD_ACCOUNT_BYTES).as_ref(),
        format!("held{clauses}; and 2 more pending").as_bytes()
    );
    assert_eq!(report.words(b"held", 60).as_ref(), b"held; job0: pending, its job unread; and 9 more pending");
}

#[test]
fn a_restored_flight_counts_the_rest_of_its_runner_wait_and_restores_held_without_clauses() {
    let mut d = dispatched();
    // The first reading arrives halfway through the bound: the dispatch wait still counts.
    let mut clock = env();
    let half = Duration::from_secs(120);
    clock.limits.client.poll = Duration::from_secs(600);
    clock.limits.client.fallback = Duration::from_secs(600);
    clock.now = clock.now.saturating_add(half);
    clock.wall = Wall::from_nanos(clock.now.as_nanos());
    d.tier_ops.follows.get_mut(&(REPO, TIER.into())).unwrap().wall = Some(env().wall);
    let mut run = workflow(&d, api::Conclusion::Success, Some(1));
    run.state = api::RunState::Waiting;
    run.conclusion = None;
    run.jobs[0].state = api::RunState::Waiting;
    d.tier_ops
        .reads
        .insert(READ, crate::tiers::Read { tier: (REPO, TIER.into()), baseline: false, job_state: false })
        .unwrap();
    let mut listed = run.clone();
    listed.jobs = Box::new([]);
    crate::tiers::answered(
        &mut d,
        &clock,
        READ,
        Ok(api::Answer::Runs { runs: Box::new([listed]), more: false }),
        &mut Queue::uncapped(),
    );
    let saved = row(&d).clone();
    assert_eq!(saved.flight.as_ref().unwrap().clock.unwrap().waited(clock.wall), half);
    assert_eq!(
        saved.flight.as_ref().unwrap().next,
        Some(clock.now.saturating_add(half)),
        "read by the runner-wait bound even when the poll is later"
    );
    let mut cold = restoring(None);
    outputs(&mut cold, Event::Restore { record: Stored::Tier(saved) });
    outputs(&mut cold, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut cold, Event::CatchUp);
    clock.now = clock.now.saturating_add(half);
    clock.wall = Wall::from_nanos(clock.now.as_nanos());
    cold.tier_ops
        .reads
        .insert(READ, crate::tiers::Read { tier: (REPO, TIER.into()), baseline: false, job_state: false })
        .unwrap();
    crate::tiers::answered(&mut cold, &clock, READ, Ok(api::Answer::Run(run)), &mut Queue::uncapped());
    assert_eq!(row(&cold).held, Some(TierHeld::RunnerWait));
    assert_eq!(row(&cold).flight.as_ref().unwrap().next, None);
    let saved = row(&cold).clone();
    let mut restored = restoring(None);
    outputs(&mut restored, Event::Restore { record: Stored::Tier(saved) });
    outputs(&mut restored, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut restored, Event::CatchUp);
    fresh_reads(&mut restored, BASE);
    let out = settled_step(&mut restored, 100, false);
    assert_eq!(
        choice(&out),
        Some(&TierDecision::Held {
            words: b"Tier browser run 1 held after 4 minutes waiting for a runner".as_slice().into(),
        })
    );
    assert!(restored.tier_ops.reads.is_empty());
}

#[test]
fn missing_workflow_dispatches_again_then_holds_with_its_kind_in_both_words() {
    let mut d = dispatching();
    let kind = b"workflow tier.yml not found at 0404040404040404040404040404040404040404040404040404040404040404";
    for fault in 0..=RETRIES {
        let entry = DISPATCH + u64::from(fault);
        outcome(&mut d, entry, skein_forge_client::Outcome::Failed(api::Error::Missing));
        assert_eq!(row(&d).flight.as_ref().unwrap().fault, Some(keys::Fault::MissingWorkflow));
        let out = settled_step(&mut d, entry + 1, false);
        assert_eq!(row(&d).record.run.as_ref().unwrap().faults, fault + 1);
        if fault < RETRIES {
            let api::Write::Dispatch { workflow, .. } = &d.entries.get(&(entry + 1)).unwrap().entry.effect.write else {
                panic!("a missing workflow dispatches again")
            };
            assert_eq!(workflow.as_ref(), b"tier.yml");
        } else {
            assert_eq!(
                choice(&out),
                Some(&TierDecision::Held {
                    words: join_words(&[b"Tier browser run 1 held after 3 runner faults, last: ", kind]),
                })
            );
        }
    }
    let words = d.tier_execution_words(TIER_TASK).unwrap();
    let line = join_words(&[
        b"Runner fault: Judged run: commit 0404040404040404040404040404040404040404040404040404040404040404, branch temper/tier/browser.1; ",
        kind, b"\n",
    ]);
    assert_eq!(skein_lib::bytes::count(&words, &line, 4), 3);
    settled_step(&mut d, RELEASE + 4, true);
    assert_eq!(row(&d).record.run.as_ref().unwrap().faults, 0);
    made(&mut d, RELEASE + 4, skein_forge_client::Made::Set);
    completed(&mut d, api::Conclusion::Success, None);
    assert_eq!(
        choice(&finish(&mut d)),
        Some(&TierDecision::Done { words: b"Tier browser run 1: green, cleared 0 landings".as_slice().into() })
    );
}
#[test]
fn a_missing_workflow_in_the_saved_flight_keeps_its_words_after_restart() {
    let mut d = dispatching();
    for fault in 0..RETRIES {
        let entry = DISPATCH + u64::from(fault);
        outcome(&mut d, entry, skein_forge_client::Outcome::Failed(api::Error::Missing));
        settled_step(&mut d, entry + 1, false);
    }
    outcome(&mut d, DISPATCH + u64::from(RETRIES), skein_forge_client::Outcome::Failed(api::Error::Missing));
    let saved = row(&d).clone();
    assert_eq!(saved.flight.as_ref().unwrap().fault, Some(keys::Fault::MissingWorkflow));
    assert_eq!(saved.held, None, "the third refusal is saved before the step holds the task");
    let mut cold = restoring(None);
    outputs(&mut cold, Event::Restore { record: Stored::Tier(saved) });
    outputs(&mut cold, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut cold, Event::CatchUp);
    fresh_reads(&mut cold, BASE);
    let out = settled_step(&mut cold, RELEASE + 3, false);
    let kind = b"workflow tier.yml not found at 0404040404040404040404040404040404040404040404040404040404040404";
    assert_eq!(
        choice(&out),
        Some(&TierDecision::Held {
            words: join_words(&[b"Tier browser run 1 held after 3 runner faults, last: ", kind]),
        })
    );
    let words = cold.tier_execution_words(TIER_TASK).unwrap();
    assert!(skein_lib::bytes::find(&words, &join_words(&[b"; ", kind, b"\n"])).is_some());
}
#[test]
fn other_dispatch_refusals_and_missing_reruns_stay_lost() {
    for rerun in [false, true] {
        let mut d = if rerun { dispatched() } else { dispatching() };
        let entry = if rerun {
            completed(&mut d, api::Conclusion::Failure, Some(0));
            settled_step(&mut d, DISPATCH + 1, false);
            let api::Write::Rerun { .. } = d.entries.get(&(DISPATCH + 1)).unwrap().entry.effect.write else {
                panic!("retry the failed job")
            };
            DISPATCH + 1
        } else {
            DISPATCH
        };
        let error = if rerun { api::Error::Missing } else { api::Error::Refused };
        outcome(&mut d, entry, skein_forge_client::Outcome::Failed(error));
        assert_eq!(row(&d).flight.as_ref().unwrap().fault, Some(keys::Fault::Lost));
        settled_step(&mut d, entry + 1, false);
        let words = d.tier_execution_words(TIER_TASK).unwrap();
        assert!(skein_lib::bytes::find(&words, b"; lost\n").is_some());
        assert!(skein_lib::bytes::find(&words, b"not found at").is_none());
    }
}
#[test]
fn branch_no_tier_follows_starts_no_run() {
    let mut d = configured(Some(b"release/next"));
    let out = seen(&mut d, None, BASE);
    assert_eq!(requests(&out).len(), 0);
    assert!(row(&d).baseline.is_none());
    assert!(row(&d).pending.is_empty());
    assert_eq!(
        crate::tiers::watched(&d).as_slice(),
        &[Name {
            forge: REPO.forge,
            repository: REPO.repository,
            what: What::Branch(Box::new([b"release".as_slice().into(), b"next".as_slice().into()]))
        }]
    );
}
#[test]
fn a_move_of_another_branch_starts_no_run() {
    let mut d = dispatched();
    completed(&mut d, api::Conclusion::Success, None);
    finish(&mut d);
    assert!(row(&d).record.run.is_none());
    let mut out = Queue::uncapped();
    crate::tiers::observed(&mut d, &env(), REPO, b"temper/other", Some(BASE), NEXT_TIP, &mut out);
    crate::tiers::start_due(&mut d, &env(), REPO, &mut out);
    assert_eq!(requests(&collect(out)).len(), 0);
    assert!(row(&d).record.run.is_none());
    assert_eq!(row(&d).record.sequence, 1);
    assert!(row(&d).pending.is_empty());
}
#[test]
fn cold_restart_follows_a_run_without_dispatching_it_again() {
    let mut d = dispatched();
    let run = workflow(&d, api::Conclusion::Success, None);
    answer(&mut d, api::Answer::Runs { runs: Box::new([run.clone()]), more: false });
    let saved = row(&d).clone();
    let mut cold = restoring(None);
    outputs(&mut cold, Event::Restore { record: Stored::Tier(saved.clone()) });
    outputs(&mut cold, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut cold, Event::CatchUp);
    fixtures::answer_next(&mut cold, Ok(api::Answer::Commit(BASE)));
    answer(&mut cold, api::Answer::Run(run));
    let out = finish(&mut cold);
    assert_eq!(
        choice(&out),
        Some(&TierDecision::Done { words: b"Tier browser run 1: green, cleared 0 landings".as_slice().into() })
    );
    assert_eq!(row(&cold).record.judged.unwrap().tip, BASE);
    assert_eq!(row(&cold).record.sequence, 1);
}
#[test]
fn tier_effects_describe_the_branch_dispatch_and_rerun() {
    let mut d = configured(None);
    baseline(&mut d);
    attach(&mut d, 1, TIER_TASK);
    settled_step(&mut d, OPEN, false);
    let (repository, what, effect) = d.describe_tier_effect(TIER_TASK, OPEN).unwrap();
    assert_eq!(
        (repository, what, effect.kind),
        (
            REPO,
            What::Branch(Box::new([
                b"temper".as_slice().into(),
                b"tier".as_slice().into(),
                b"browser.1".as_slice().into()
            ])),
            9
        )
    );
    outputs(&mut d, Event::VetoTier { task: TIER_TASK, entry: OPEN });
    assert_eq!(row(&d).branch, TierBranch::Absent);
    assert!(!d.entries.contains_key(&OPEN));
    settled_step(&mut d, OPEN, false);
    made(&mut d, OPEN, skein_forge_client::Made::Branch(BASE));
    settled_step(&mut d, DISPATCH, false);
    assert_eq!(d.describe_tier_effect(TIER_TASK, DISPATCH).unwrap().2.kind, 16);
    made(&mut d, DISPATCH, skein_forge_client::Made::Set);
    completed(&mut d, api::Conclusion::Failure, Some(0));
    settled_step(&mut d, DISPATCH + 1, false);
    assert_eq!(d.describe_tier_effect(TIER_TASK, DISPATCH + 1).unwrap().2.kind, 17);
}

#[test]
fn full_range_compacts_adjacent_outside_landings_preserving_changes() {
    let mut d = dispatched();
    let mut change = fixtures::opening_row();
    change.task = CHANGE;
    d.changes.insert(CHANGE, change).unwrap();
    d.landed.insert(HEAD, CHANGE).unwrap();
    d.tiers.get_mut(&(REPO, TIER.into())).unwrap().pending = Box::new([
        TierLanding { commit: [10; 32], key: Some([10; 32]) },
        TierLanding { commit: [11; 32], key: Some([11; 32]) },
        TierLanding { commit: HEAD, key: Some(HEAD) },
    ]);
    let mut small = env();
    small.limits.changes = 1;
    let mut out = Queue::uncapped();
    crate::tiers::observed(&mut d, &small, REPO, b"main", Some(HEAD), NEXT_TIP, &mut out);
    assert_eq!(row(&d).pending.len(), SMALL_RANGE);
    assert_eq!(
        row(&d).pending.as_ref(),
        &[
            TierLanding { commit: [11; 32], key: Some([11; 32]) },
            TierLanding { commit: HEAD, key: Some(HEAD) },
            TierLanding { commit: NEXT_TIP, key: None },
        ]
    );
}

#[test]
fn a_dropped_changes_landing_is_outside_the_tiers_own_range() {
    for drop in [false, true] {
        let mut d = dispatched();
        let mut change = fixtures::opening_row();
        change.task = CHANGE;
        change.change.task = CHANGE;
        change.change.state = temper_engine_domain_forge_change::State::Ended;
        change.ending = Some(Ending::Cancelled);
        d.changes.insert(CHANGE, change).unwrap();
        d.landed.insert(HEAD, CHANGE).unwrap();
        let mut small = env();
        small.limits.changes = 1;
        if drop {
            step(&mut d, &small, Event::DropChange { task: CHANGE }, &mut Queue::uncapped());
            assert!(d.change(CHANGE).is_none());
        }
        d.tiers.get_mut(&(REPO, TIER.into())).unwrap().pending = Box::new([
            TierLanding { commit: HEAD, key: Some(HEAD) },
            TierLanding { commit: [10; 32], key: Some([10; 32]) },
            TierLanding { commit: [11; 32], key: Some([11; 32]) },
        ]);
        crate::tiers::observed(&mut d, &small, REPO, b"main", Some(HEAD), NEXT_TIP, &mut Queue::uncapped());
        let first = if drop { [10; 32] } else { HEAD };
        assert_eq!(
            row(&d).pending.as_ref(),
            &[
                TierLanding { commit: first, key: Some(first) },
                TierLanding { commit: [11; 32], key: Some([11; 32]) },
                TierLanding { commit: NEXT_TIP, key: None },
            ],
            "dropped {drop}"
        );
    }
}

#[test]
fn a_green_whole_run_clears_its_nonempty_range() {
    let mut d = dispatched();
    seen(&mut d, Some(BASE), NEXT_TIP);
    key_trees(&mut d);
    completed(&mut d, api::Conclusion::Success, None);
    finish(&mut d);
    attach(&mut d, 2, NEXT_TASK);
    settled_step(&mut d, OPEN, false);
    made(&mut d, OPEN, skein_forge_client::Made::Branch(NEXT_TIP));
    settled_step(&mut d, DISPATCH, false);
    made(&mut d, DISPATCH, skein_forge_client::Made::Set);
    completed(&mut d, api::Conclusion::Success, None);
    let out = finish(&mut d);
    assert_eq!(
        choice(&out),
        Some(&TierDecision::Done { words: b"Tier browser run 2: green, cleared 1 landing".as_slice().into() })
    );
    assert!(row(&d).pending.is_empty());
    assert!(row(&d).record.run.is_none());
    assert_eq!(d.landing.receipts.len(), 2);
}

fn observe_branch(d: &mut Domain, expected: &[u8]) {
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, api::Op::Read(api::Read::Branch { branch: expected.into() }));
    fixtures::answer(d, call, Ok(api::Answer::Commit(BASE)));
    if row(d).baseline.is_none() {
        baseline_tip(d, BASE);
    }
}
#[test]
fn first_observation_of_each_followed_branch_starts_its_baseline() {
    for branch in [None, Some(b"release/next".as_slice())] {
        let mut d = configured(branch);
        observe_branch(&mut d, branch.unwrap_or(b"main"));
        let out = key_trees(&mut d);
        assert_eq!(requests(&out), [(1, BASE)]);
        assert!(row(&d).record.run.as_ref().unwrap().landings.is_empty());
    }
}
#[test]
fn naming_then_unnaming_a_task_keeps_the_tier_watch() {
    let mut d = configured(None);
    outputs(&mut d, Event::Names { task: CHANGE, resources: Box::new([main_name()]) });
    outputs(&mut d, Event::Unnamed { task: CHANGE });
    observe_branch(&mut d, b"main");
    assert_eq!(requests(&key_trees(&mut d)), [(1, BASE)]);
}
#[test]
fn retained_tier_receipts_protect_the_followed_tips_key() {
    let mut d = dispatched();
    completed(&mut d, api::Conclusion::Success, None);
    finish(&mut d);
    let original = d.landing.receipts.iter().next().unwrap().0.clone();
    let receipt = d.landing.receipts.get(&original).unwrap().clone();
    let mut small = env();
    small.limits.receipts_per_gate = 2;
    for key in [[8; 32], [9; 32]] {
        let mut out = Queue::uncapped();
        landing::put_receipt(&mut d, &small, ReceiptKey { key, ..original.clone() }, receipt.clone(), &mut out);
    }
    assert!(d.landing.receipts.contains_key(&original));
    assert_eq!(d.landing.receipts.len(), 2);
}

#[test]
fn a_vetoed_dispatch_is_a_fault_on_the_next_step() {
    let mut d = configured(None);
    baseline(&mut d);
    attach(&mut d, 1, TIER_TASK);
    settled_step(&mut d, OPEN, false);
    made(&mut d, OPEN, skein_forge_client::Made::Branch(BASE));
    settled_step(&mut d, DISPATCH, false);
    outputs(&mut d, Event::VetoTier { task: TIER_TASK, entry: DISPATCH });
    settled_step(&mut d, DISPATCH + 1, false);
    assert_eq!(row(&d).record.run.as_ref().unwrap().faults, 1);
    let api::Write::Dispatch { .. } = d.entries.get(&(DISPATCH + 1)).unwrap().entry.effect.write else {
        panic!("vetoed dispatch is retried")
    };
}

#[test]
fn tier_flights_and_walks_use_hearing_deadlines() {
    skein_rows::check(
        [
            ("quiet", (false, 60, 0, false, 5)),
            ("hearing", (true, 60, 0, false, 60)),
            ("poll is later", (true, 60, 58, false, 5)),
            ("expired", (true, 60, 60, false, 5)),
            ("disabled", (true, 0, 0, false, 5)),
            ("another repository", (true, 60, 0, true, 5)),
        ],
        tier_hearing_row,
    );
}
fn tier_hearing_row((hint, fallback, elapsed, other, delay): (bool, u64, u64, bool, u64)) {
    for walking in [false, true] {
        let mut d = if walking { configured(None) } else { dispatched() };
        let running = if walking {
            seen(&mut d, None, BASE);
            baseline_tip(&mut d, BASE);
            None
        } else {
            let mut run = workflow(&d, api::Conclusion::Success, None);
            run.state = api::RunState::Running;
            run.conclusion = None;
            answer(&mut d, api::Answer::Runs { runs: Box::new([run.clone()]), more: false });
            Some(run)
        };
        let mut clock = env();
        clock.limits.client.fallback = Duration::from_secs(fallback);
        if hint {
            fixtures::repository_heard(
                &mut d,
                &clock,
                if other { api::Repository { repository: 3, ..REPO } } else { REPO },
            );
        }
        clock.now = clock.now.saturating_add(Duration::from_secs(elapsed));
        let owner = if walking {
            *d.tier_ops.reads.iter().next().unwrap().0
        } else {
            d.tier_ops
                .reads
                .insert(READ, crate::tiers::Read { tier: (REPO, TIER.into()), baseline: false, job_state: false })
                .unwrap();
            READ
        };
        let result = match running {
            Some(run) => Ok(api::Answer::Run(run)),
            None => Err(api::Error::Busy),
        };
        let mut out = Queue::uncapped();
        crate::tiers::answered(&mut d, &clock, owner, result, &mut out);
        let expected = Some(clock.now.saturating_add(Duration::from_secs(delay)));
        if walking {
            assert_eq!(crate::tiers::deadline(&d), expected, "walk retry");
        } else {
            assert_eq!(row(&d).flight.as_ref().unwrap().next, expected, "flight poll");
            let mut out = Queue::uncapped();
            crate::tiers::hinted(
                &d,
                &api::Hint { repository: REPO, change: api::Change::Commit(BASE), key: None },
                &mut out,
            );
            assert!(
                collect(out).contains(&Request::WakeProcedure { task: TIER_TASK }),
                "job delivery wakes immediately"
            );
        }
    }
}

#[test]
fn waiting_tier_task_wakes_at_its_wall_deadline() {
    for until in [Some(Wall::from_nanos(env().wall.as_nanos() + Duration::from_secs(2).as_nanos())), None] {
        let mut d = configured(None);
        baseline(&mut d);
        attach(&mut d, 1, TIER_TASK);
        let deadline = until.unwrap_or(Wall::from_nanos(env().wall.as_nanos() + LIMITS.client.poll.as_nanos()));
        d.wait_tier(&env(), TIER_TASK, until);
        assert_eq!(d.next_wall_deadline(), Some(deadline));
        let mut clock = env();
        clock.wall = Wall::from_nanos(deadline.as_nanos() - 1);
        let mut out = Queue::uncapped();
        fire(&mut d, &clock, &mut out);
        assert!(!collect(out).contains(&Request::WakeProcedure { task: TIER_TASK }));
        assert_eq!(d.next_wall_deadline(), Some(deadline));

        clock.wall = deadline;
        let mut out = Queue::uncapped();
        fire(&mut d, &clock, &mut out);
        assert_eq!(
            collect(out).iter().filter(|request| **request == Request::WakeProcedure { task: TIER_TASK }).count(),
            1
        );
        assert_eq!(d.next_wall_deadline(), Some(fixtures::wall_after(&env(), LIMITS.waits.step)));
        let mut out = Queue::uncapped();
        fire(&mut d, &clock, &mut out);
        assert!(!collect(out).contains(&Request::WakeProcedure { task: TIER_TASK }));
    }
}

#[test]
fn offered_tier_spends_only_its_own_wait() {
    let mut d = configured(None);
    baseline(&mut d);
    attach(&mut d, 1, TIER_TASK);
    assert_eq!(d.tier_ops.due.capacity(), LIMITS.repositories * LIMITS.tiers.tiers);
    d.wait_tier(&env(), TIER_TASK, Some(env().wall));
    d.wait_landing(&env(), NEXT_TASK, None);
    d.offered_tier(TIER_TASK);
    let poll = Wall::from_nanos(env().wall.as_nanos() + LIMITS.client.poll.as_nanos());
    assert_eq!(d.next_wall_deadline(), Some(poll));
    d.offered_landing(NEXT_TASK);
    assert_eq!(d.next_wall_deadline(), Some(fixtures::wall_after(&env(), LIMITS.waits.step)));
    let mut clock = env();
    clock.wall = poll;
    let mut out = Queue::uncapped();
    fire(&mut d, &clock, &mut out);
    assert!(!collect(out).contains(&Request::WakeProcedure { task: TIER_TASK }));
}

fn close_tier(d: &mut Domain, task: u64, ending: ReleaseEnding) -> Box<[Request]> {
    outputs(d, Event::SettleEffects { task, root: task, ending })
}

#[test]
fn closing_a_tier_task_saves_its_drop_in_the_same_decision() {
    for ending in [ReleaseEnding::Cancelled, ReleaseEnding::Failed, ReleaseEnding::Done] {
        let mut d = dispatched();
        d.wait_tier(&env(), TIER_TASK, None);
        let out = close_tier(&mut d, TIER_TASK, ending);
        assert!(out.iter().any(|request| matches!(request,
            Request::Save { record: Stored::Tier(saved), .. }
                if saved.task.is_none() && saved.record.run.is_none() && saved.record.sequence == 1)));
        assert_eq!(row(&d).record.sequence, 1);
        assert!(row(&d).record.run.is_none());
        assert!(row(&d).task.is_none());
        assert!(row(&d).flight.is_none());
        assert!(row(&d).observations.is_empty());
        assert!(row(&d).held.is_none());
        assert_eq!(row(&d).branch, TierBranch::Absent);
        assert!(!d.tier_ops.follows.contains_key(&(REPO, TIER.into())));
        assert_eq!(d.next_wall_deadline(), None);
        assert!(choice(&out).is_none());
        let out = key_trees(&mut d);
        assert_eq!(requests(&out), [(2, BASE)]);
    }
}

#[test]
fn a_dropped_runs_landings_still_verify_in_the_next_numbered_run() {
    let mut d = dispatched();
    seen(&mut d, Some(BASE), NEXT_TIP);
    seen(&mut d, Some(NEXT_TIP), LAST_TIP);
    key_trees(&mut d);
    completed(&mut d, api::Conclusion::Success, None);
    finish(&mut d);
    attach(&mut d, 2, NEXT_TASK);
    let landings = row(&d).record.run.as_ref().unwrap().landings.clone();
    assert_eq!(landings.len(), 2);
    for landing in &landings {
        outputs(
            &mut d,
            Event::Restore {
                record: Stored::Verification(Verification {
                    repository: REPO,
                    commit: landing.commit,
                    changes: Box::new([CHANGE]),
                    tiers: Box::new([TierVerification { tier: TIER.into(), verdict: None, repaired: None }]),
                }),
            },
        );
    }
    let out = close_tier(&mut d, NEXT_TASK, ReleaseEnding::Cancelled);
    assert_eq!(row(&d).record.sequence, 2);
    assert_eq!(requests(&out), [(3, LAST_TIP)]);
    let run = row(&d).record.run.as_ref().unwrap();
    assert_eq!(run.landings, landings);
    assert!(d.verifications.iter().all(|(_, verification)| verification.tiers[0].verdict.is_none()));
    attach(&mut d, 3, TIER_TASK + 2);
    settled_step(&mut d, OPEN, false);
    assert_eq!(
        d.entries.get(&OPEN).unwrap().entry.effect.write,
        api::Write::CreateBranch { branch: b"temper/tier/browser.3".as_slice().into(), commit: LAST_TIP }
    );
}

#[test]
fn dropping_a_full_range_compacts_only_adjacent_outside_landings() {
    let mut d = dispatched();
    let owned = [12; 32];
    outputs(
        &mut d,
        Event::Restore {
            record: Stored::Verification(Verification {
                repository: REPO,
                commit: owned,
                changes: Box::new([CHANGE]),
                tiers: Box::new([TierVerification { tier: TIER.into(), verdict: None, repaired: None }]),
            }),
        },
    );
    let kept = d.tiers.get_mut(&(REPO, TIER.into())).unwrap();
    kept.record.judged = Some(p::Judged { tip: BASE, key: BASE });
    kept.record.run.as_mut().unwrap().landings = Box::new([
        p::Landing { commit: [10; 32], key: [20; 32] },
        p::Landing { commit: [11; 32], key: [21; 32] },
        p::Landing { commit: owned, key: [22; 32] },
    ]);
    kept.pending = Box::new([
        TierLanding { commit: [13; 32], key: Some([23; 32]) },
        TierLanding { commit: [14; 32], key: Some([24; 32]) },
        TierLanding { commit: [15; 32], key: Some([25; 32]) },
    ]);
    let mut small = env();
    small.limits.changes = 1;
    let mut out = Queue::uncapped();
    step(
        &mut d,
        &small,
        Event::SettleEffects { task: TIER_TASK, root: TIER_TASK, ending: ReleaseEnding::Cancelled },
        &mut out,
    );
    let out = collect(out);
    let expected = [
        p::Landing { commit: [11; 32], key: [21; 32] },
        p::Landing { commit: owned, key: [22; 32] },
        p::Landing { commit: [15; 32], key: [25; 32] },
    ];
    assert_eq!(row(&d).record.run.as_ref().unwrap().landings.as_ref(), &expected);
    assert!(out.iter().all(|request| match request {
        Request::Save { record: Stored::Tier(row), .. } => row.pending.len() <= SMALL_RANGE,
        _ => true,
    }));
}

#[test]
fn late_dispatch_and_read_answers_cannot_revive_a_closed_tier_task() {
    let mut d = dispatched();
    // Keep one dispatch and its listing read in flight at the close.
    settled_step(&mut d, DISPATCH + 1, false);
    let key = (REPO, TIER.into());
    let owner = *d.tier_ops.reads.iter().next().expect("listing read").0;
    d.tiers.get_mut(&key).unwrap().flight.as_mut().unwrap().waiting = true;
    close_tier(&mut d, TIER_TASK, ReleaseEnding::Cancelled);
    assert!(!d.tier_ops.reads.contains_key(&owner), "close forgets the old run's read");
    key_trees(&mut d);
    attach(&mut d, 2, NEXT_TASK);
    let before = row(&d).clone();
    let mut late = Queue::uncapped();
    crate::tiers::outcome(
        &mut d,
        &env(),
        DISPATCH,
        skein_forge_client::Outcome::Made { made: skein_forge_client::Made::Set, found: false },
        &mut late,
    );
    crate::tiers::veto(&mut d, &env(), TIER_TASK, DISPATCH, &mut late);
    crate::tiers::answered(&mut d, &env(), owner, Ok(api::Answer::Runs { runs: Box::new([]), more: false }), &mut late);
    assert!(collect(late).is_empty());
    assert_eq!(row(&d), &before);
}

#[test]
fn a_late_baseline_read_cannot_revive_a_closed_tier_task() {
    let mut d = configured(None);
    let (owner, read) = d.tier_ops.reads.iter().next().expect("tier-owned fresh baseline read");
    assert_eq!(read.tier, (REPO, TIER.into()));
    assert!(read.baseline);
    let owner = *owner;
    // A run was restored while the fresh baseline read was in flight.
    outputs(&mut d, Event::Restore { record: Stored::Tier(row(&dispatched()).clone()) });
    close_tier(&mut d, TIER_TASK, ReleaseEnding::Cancelled);
    assert!(!d.tier_ops.reads.contains_key(&owner), "close forgets the old baseline read");
    assert!(row(&d).record.run.is_none());
    assert!(row(&d).task.is_none());
    let before = row(&d).clone();
    let mut late = Queue::uncapped();
    crate::tiers::answered(&mut d, &env(), owner, Ok(api::Answer::Commit(NEXT_TIP)), &mut late);
    assert!(collect(late).is_empty(), "a late baseline answer cannot dispatch");
    assert_eq!(row(&d), &before);
}

#[test]
fn cancelling_a_tier_task_drops_its_wait() {
    let mut d = dispatched();
    d.wait_tier(&env(), TIER_TASK, None);
    let out = close_tier(&mut d, TIER_TASK, ReleaseEnding::Cancelled);
    assert!(choice(&out).is_none());
    assert!(row(&d).task.is_none());
    assert_eq!(d.next_wall_deadline(), None);
}

#[test]
fn restart_spends_tier_waits_and_wakes_their_tasks() {
    let saved = row(&dispatched()).clone();
    let mut d = restoring(None);
    outputs(&mut d, Event::Restore { record: Stored::Tier(saved) });
    d.wait_tier(&env(), TIER_TASK, None);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let out = outputs(&mut d, Event::CatchUp);
    assert!(out.contains(&Request::WakeProcedure { task: TIER_TASK }));
    assert_eq!(d.next_wall_deadline(), Some(Wall::from_nanos(LIMITS.waits.step.as_nanos())));
}

mod reports;

#[test]
fn pending_execution_words_survive_restart_until_the_task_keeps_them() {
    let mut d = dispatched();
    let mut run = workflow(&d, api::Conclusion::Success, None);
    run.state = api::RunState::Running;
    run.conclusion = None;
    answer(&mut d, api::Answer::Runs { runs: Box::new([run]), more: false });
    let saved = row(&d).clone();
    assert!(!saved.observations.is_empty());
    let mut cold = restoring(None);
    outputs(&mut cold, Event::Restore { record: Stored::Tier(saved.clone()) });
    outputs(&mut cold, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    assert_eq!(row(&cold).observations, saved.observations);
    outputs(
        &mut cold,
        Event::TierWords { task: TIER_TASK, words: b"Tier browser run 1".as_slice().into(), jobs: Box::new([]) },
    );
    assert_eq!(row(&cold).observations, saved.observations);
    let words = cold.tier_execution_words(TIER_TASK).expect("restored execution words");
    assert!(skein_lib::bytes::find(&words, b"forge run 1 https://forge.example/run/71").is_some());
    let out = outputs(&mut cold, Event::TierWords { task: TIER_TASK, words, jobs: Box::new([]) });
    assert!(row(&cold).observations.is_empty());
    assert!(out.iter().any(|request| match request {
        Request::Save { record: Stored::Tier(row), .. } => row.observations.is_empty(),
        _ => false,
    }));
}

#[test]
fn tier_definitions_pin_landing_and_explicit_branch_bytes() {
    let d = configured(None);
    let tier = crate::tiers::configured_all(&d, REPO)[0].clone();
    assert_eq!(crate::tiers::definition(&tier).as_ref(), b"\x00\x08tier.yml\x00\x01\x00\x04docs\x00\x06report\x01\x00");
    let tier = Tier { follows: Follows::Branch(b"release/next".as_slice().into()), ..tier };
    assert_eq!(
        crate::tiers::definition(&tier).as_ref(),
        b"\x00\x08tier.yml\x00\x01\x00\x04docs\x00\x06report\x01\x01\x00\x0crelease/next"
    );
}

#[test]
fn goal_tiers_start_no_run_without_a_held_goal_branch() {
    let mut d = restoring_following(Follows::Goals);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    let out = outputs(&mut d, Event::CatchUp);
    assert_eq!(requests(&out).len(), 0);
    assert!(crate::tiers::watched(&d).is_empty());
    for branch in [b"main".as_slice(), b"temper/1/g1"] {
        let mut out = Queue::uncapped();
        crate::tiers::observed(&mut d, &env(), REPO, branch, None, BASE, &mut out);
        crate::tiers::observed(&mut d, &env(), REPO, branch, Some(BASE), HEAD, &mut out);
        crate::tiers::start_due(&mut d, &env(), REPO, &mut out);
        assert_eq!(requests(&collect(out)).len(), 0);
        assert!(d.tiers.is_empty());
        assert!(d.tier_ops.reads.is_empty());
    }
}

pub(super) fn definition_key(tier: &Tier) -> keys::Keyed {
    keys::key(
        keys::Repository { forge: REPO.forge, repository: REPO.repository },
        &tier.name,
        &crate::tiers::definition(tier),
        &tier.ignored,
        BASE,
        &[keys::Tree { object: BASE, entries: Box::new([]) }],
        None,
        &keys::KeyLimits { entries: LIMITS.key_entries, path_bytes: LIMITS.key_path_bytes },
    )
}
#[test]
fn tier_keys_distinguish_follows_and_ignore_the_span() {
    let d = configured(None);
    let tier = crate::tiers::configured_all(&d, REPO)[0].clone();
    let landing = definition_key(&tier);
    assert_eq!(
        landing,
        keys::Keyed::Key([
            65, 183, 146, 65, 162, 229, 1, 83, 240, 199, 229, 238, 167, 53, 146, 217, 234, 128, 179, 203, 64, 103, 79,
            205, 187, 211, 89, 224, 4, 58, 81, 50
        ])
    );
    let branch = Tier { follows: Follows::Branch(b"release/next".as_slice().into()), ..tier.clone() };
    let branch_key = definition_key(&branch);
    assert_eq!(
        branch_key,
        keys::Keyed::Key([
            148, 25, 25, 98, 233, 154, 23, 238, 201, 141, 4, 166, 70, 20, 6, 128, 94, 166, 198, 205, 251, 183, 59, 228,
            6, 186, 224, 54, 40, 160, 176, 103
        ])
    );
    let goals = Tier { follows: Follows::Goals, ..tier.clone() };
    assert_eq!(
        crate::tiers::definition(&goals).as_ref(),
        b"\x00\x08tier.yml\x00\x01\x00\x04docs\x00\x06report\x01\x02"
    );
    let goals_key = definition_key(&goals);
    let keys::Keyed::Key(_) = goals_key else { panic!("complete goal definition key") };
    assert_ne!(goals_key, landing);
    assert_ne!(goals_key, branch_key);
    for tier in [tier, branch, goals] {
        let definition = crate::tiers::definition(&tier);
        let key = definition_key(&tier);
        let spaced = Tier { span: Some(Duration::from_millis(1_200_000)), ..tier };
        assert_eq!(crate::tiers::definition(&spaced), definition);
        assert_eq!(definition_key(&spaced), key);
    }
}

#[test]
fn a_head_sweep_keeps_a_tiers_live_run_and_retained_probe() {
    let mut d = configured(None);
    seen(&mut d, None, BASE);
    baseline_answer(&mut d, Ok(api::Answer::Commit(BASE)));
    key_trees(&mut d);
    let row = d.tiers.get_mut(&(REPO, TIER.into())).unwrap();
    assert_eq!(row.record.run.as_ref().unwrap().number, 1);
    row.branch = TierBranch::Made;
    row.probe = Some(TierProbeBranch { landing: 0, branch: TierBranch::Made });
    let run = crate::tiers::name(REPO, b"temper/tier/browser.1");
    let probe = crate::tiers::name(REPO, b"temper/tier/browser.1.0");
    for name in [&run, &probe] {
        d.heads.insert(name.clone(), BranchHead { name: name.clone(), commit: HEAD, owned: true }).unwrap();
    }
    let mut out = Queue::uncapped();
    domain::heads::free(&mut d, &env(), &mut out);
    assert!(d.heads.contains_key(&run));
    assert!(d.heads.contains_key(&probe));
    assert!(out.is_empty());
    let row = d.tiers.get_mut(&(REPO, TIER.into())).unwrap();
    row.record.run = None;
    row.branch = TierBranch::Absent;
    row.probe = None;
    domain::heads::free(&mut d, &env(), &mut out);
    assert!(!d.heads.contains_key(&run));
    assert!(!d.heads.contains_key(&probe));
    assert_eq!(out.len(), 2);
}

#[test]
fn a_tier_run_keeps_its_checks_revision_across_restart() {
    use super::ci_start::{CHECKS, restore_ci};
    for (file, expected) in [(Some(RETRY_TIER_FILE), Some(CHECKS)), (None, None)] {
        let mut d = restoring(None);
        if let Some(file) = file {
            restore_ci(&mut d, file);
        }
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);
        let out = baseline(&mut d);
        let saved = out
            .iter()
            .rev()
            .find_map(|request| match request {
                Request::Save { record: Stored::Tier(row), .. } if row.record.run.is_some() => Some(row.clone()),
                _ => None,
            })
            .expect("saved run");
        assert_eq!(saved.record.run.as_ref().unwrap().checks, expected);
        let mut cold = restoring(None);
        outputs(&mut cold, Event::Restore { record: Stored::Tier(saved) });
        outputs(&mut cold, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        assert_eq!(row(&cold).record.run.as_ref().unwrap().checks, expected);
    }
}

const RETRY_TIER_FILE: &[u8] =
    b"[[tiers]]\nname = 'browser'\nworkflow = 'tier.yml'\nartifact = 'report'\nformat = 'lines'\ntier_retries = 1\n";

#[test]
fn a_tier_uses_its_file_retry_limit() {
    use super::ci_start::restore_ci;
    let mut d = restoring(None);
    restore_ci(&mut d, RETRY_TIER_FILE);
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    let mut d = dispatching_in(d);
    outcome(&mut d, DISPATCH, skein_forge_client::Outcome::Failed(api::Error::Missing));
    settled_step(&mut d, DISPATCH + 1, false);
    outcome(&mut d, DISPATCH + 1, skein_forge_client::Outcome::Failed(api::Error::Missing));
    let out = settled_step(&mut d, DISPATCH + 2, false);
    let kind = b"workflow tier.yml not found at 0404040404040404040404040404040404040404040404040404040404040404";
    assert_eq!(
        choice(&out),
        Some(&TierDecision::Held {
            words: join_words(&[b"Tier browser run 1 held after 2 runner faults, last: ", kind]),
        })
    );
}
