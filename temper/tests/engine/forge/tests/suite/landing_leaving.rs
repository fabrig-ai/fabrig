//! Leaving and bounded proof in the forge's world (domain/landing.md, 4.2–4.3, and domain/landing-proof.md, 2).
use skein_fake_forge_domain::api as raw;
use skein_forge::api;
use skein_lib::Duration;
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_landing as landing;
use temper_engine_forge_world::{
    REPO, World, changes,
    landings::{self, CHANGE, LANDING, PROJECT, Trains},
    translate,
};
const MEMBER: &[u8] = b"temper/51";

fn configured(latency: u64, failure: bool, advisory: bool) -> World {
    configured_with_policy(latency, failure, advisory, false, landing::Project::DEFAULT)
}
fn configured_with_policy(
    latency: u64,
    failure: bool,
    advisory: bool,
    waiting: bool,
    policy: landing::Project,
) -> World {
    let mut world = World::public_turn(
        31,
        raw::Workflow {
            requirements: if waiting {
                Box::new([raw::JobRequirements {
                    job: b"test".as_slice().into(),
                    labels: Box::new([b"docker".as_slice().into()]),
                    needs: Box::new([]),
                }])
            } else {
                Box::new([])
            },
            file: b"gate.yml".as_slice().into(),
            jobs: if waiting {
                Box::new([b"test".as_slice().into()])
            } else {
                Box::new([b"test".as_slice().into(), b"lint".as_slice().into()])
            },
            fails: Box::new([]),
            flaky: Box::new([]),
            report: None,
            select: None,
            latency_min: Duration::from_secs(latency),
            latency_max: Duration::from_secs(latency),
            silent: 0,
            passes: 1000,
            cue: failure.then(|| raw::Cue::File { path: b"file".as_slice().into(), green: b"fixed".as_slice().into() }),
        },
    );
    if waiting {
        world.runner_labels(Some(Box::new([])));
    }
    world.adopt();
    let mut gates = Vec::new();
    if advisory {
        gates.push(landing::Gate {
            name: b"advisory".as_slice().into(),
            workflow: b"gate.yml".as_slice().into(),
            ignored: Box::new([b"file".as_slice().into()]),
            blocking: false,
            base: false,
            report: None,
        });
    }
    gates.push(landing::Gate {
        name: b"gate".as_slice().into(),
        workflow: b"gate.yml".as_slice().into(),
        ignored: Box::new([b"docs".as_slice().into()]),
        blocking: true,
        base: false,
        report: None,
    });
    assert!(world.project_landing(
        PROJECT,
        change::Way::Turn,
        Box::new([top::RepositoryGates { repository: REPO, gates: gates.into_boxed_slice(), tiers: Box::new([]) }])
    ));
    world.gate_policy(policy);
    world.produce(MEMBER);
    world.push_file(b"main", b"base", b"base moved");
    landings::ready_change(&mut world, CHANGE, MEMBER);
    let mut row = landings::landing_row(world.change(CHANGE));
    if advisory {
        row.landing.members[0].gates =
            vec![landing::GateProof { proof: landing::Proof::Unkeyed, posted: landing::Posted::Nothing, faults: 0 }; 2]
                .into_boxed_slice();
    }
    landings::register(&mut world, row);
    world
}
fn proving(world: &mut World) {
    for entry in 100..120 {
        landings::step_landing(world, LANDING, entry);
        if world.landing(LANDING).landing.phase == landing::Phase::Proving {
            return;
        }
    }
    panic!("not proving: {:?}", world.landing(LANDING));
}
fn left(world: &mut World, why: landing::Leave) {
    let pull = world.landing(LANDING).landing.round.pull;
    let branch = world.landing(LANDING).landing.round.branch.clone();
    for entry in 1000..1040 {
        if landings::step_landing(world, LANDING, entry) == landing::Decision::Finish {
            break;
        }
    }
    landings::close_landing(world, LANDING);
    let row = &world.landing(LANDING).landing;
    assert_eq!(row.phase, landing::Phase::Landed);
    assert_eq!(row.members[0].left, Some(why));
    assert!(row.members[0].landed.is_none());
    assert!(!world.has_branch(&branch));
    if let Some(number) = pull {
        let raw::Answer::Pull(pull) = world.inspect(&raw::Read::Pull { number }) else { panic!("round pull") };
        assert_eq!(pull.state, raw::State::Closed);
        assert_eq!(pull.merged, None);
    }
}
fn step_change(world: &mut World, entry: u64) -> change::Decision {
    changes::change_step_task(world, CHANGE, entry, change::Status::Passed, Box::new([]), false, false)
}
#[test]
fn a_held_member_leaves_and_keeps_its_place_ahead_of_a_later_waiter() {
    let mut world = configured(100, false, false);
    proving(&mut world);
    let ready = world.change(CHANGE).change.ready_since;
    world.produce(b"temper/52");
    landings::ready_change(&mut world, 52, b"temper/52");
    world.event(top::Event::StepLanding {
        task: LANDING,
        entry: 200,
        heard: top::LandingHeard {
            push: temper_engine_domain_forge::PushHearing::Absent,
            job: None,
            outcomes: Box::new([]),
            dependencies: Box::new([]),
            held: Box::new([top::HeldMember { change: CHANGE, party: None }]),
            ended: Box::new([]),
            failure: Box::new([]),
            preparation: Some(landing::Preparation::Idle),
            kept: Box::new([]),
            released: false,
            cancelled: false,
        },
    });
    world.run_for(1);
    assert_eq!(world.landing_leave_words(LANDING).as_deref(), Some(b"held".as_slice()));
    left(&mut world, landing::Leave::Held);
    assert_eq!(world.change(CHANGE).change.ready_since, ready);
    assert_eq!(world.first_waiting_change(), Some(CHANGE), "released earlier member overtakes the later waiter");
}
#[test]
fn a_cancelled_member_leaves_and_closes_its_round() {
    let mut world = configured(100, false, false);
    proving(&mut world);
    let ready = world.change(CHANGE).change.ready_since;
    world.event(top::Event::SettleEffects { task: CHANGE, root: CHANGE, ending: top::ReleaseEnding::Cancelled });
    left(&mut world, landing::Leave::Cancelled);
    assert_eq!(world.change(CHANGE).change.ready_since, ready);
    assert_eq!(world.landing_leave_words(LANDING).as_deref(), Some(b"cancelled".as_slice()));
}
#[test]
fn a_head_pushed_by_another_hand_leaves_and_holds_its_change_as_drift() {
    let mut world = configured(100, false, false);
    proving(&mut world);
    let ready = world.change(CHANGE).change.ready_since;
    world.push_as(MEMBER, b"new", b"another hand", 2);
    let head = translate::commit(world.branch(MEMBER));
    assert_eq!(step_change(&mut world, 200), change::Decision::Hold(change::Cause::BranchMoved));
    left(&mut world, landing::Leave::HeadMoved { head });
    assert_eq!(world.change(CHANGE).change.ready_since, ready);
    let hex: String = String::from_utf8(top::commit_text(&head).into_vec()).expect("hex head");
    assert_eq!(world.landing_leave_words(LANDING).as_deref(), Some(format!("head moved to {hex}").as_bytes()));
}
#[test]
fn a_real_failure_snapshots_each_failed_job_and_only_changed_keys_run_after_repair() {
    let mut world = configured(2, true, true);
    proving(&mut world);
    let ready = world.change(CHANGE).change.ready_since;
    let mut failed = None;
    for entry in 200..260 {
        if let landing::Decision::Leave { why: landing::Leave::Failed { gate, run }, .. } =
            landings::step_landing(&mut world, LANDING, entry)
        {
            failed = Some((gate, run));
            break;
        }
    }
    let (gate, run) = failed.expect("real workflow failure leaves");
    assert_eq!(gate, 1);
    let candidate = world.landing(LANDING).landing.members[0].candidate.expect("candidate");
    let base = world.landing(LANDING).landing.members[0].base.expect("base");
    assert_eq!(
        step_change(&mut world, 300),
        change::Decision::Delegate(change::Delegate::Repair(change::Repair::LandingAt {
            gate,
            candidate,
            settled: Some(landings::unreported_settlement()),
            below: None
        }))
    );
    let head = world.change(CHANGE).change.last_head.expect("own head");
    let brief = world.ci_brief(CHANGE, head);
    let brief = String::from_utf8(brief.into_vec()).expect("brief");
    for words in [
        "Gate: gate",
        "Gate run: ",
        ", base ",
        "Failed job: test",
        "Failed job: lint",
        "Failed step: ",
        "End of its log:",
    ] {
        assert!(brief.contains(words), "{words}: {brief}");
    }
    for commit in [candidate, base] {
        let hex: String = String::from_utf8(top::commit_text(&commit).into_vec()).expect("hex commit");
        assert!(brief.contains(&hex));
    }
    let receipt = world
        .stored()
        .iter()
        .find_map(|(_, row)| match row {
            top::Stored::Receipt { receipt, .. } if !receipt.passed && receipt.candidate == candidate => {
                Some(receipt.clone())
            }
            _ => None,
        })
        .expect("failed receipt");
    assert_eq!(receipt.base, Some(base));
    assert_eq!(
        receipt.jobs.iter().map(|job| job.name.as_ref()).collect::<Vec<_>>(),
        [b"test".as_slice(), b"lint".as_slice()]
    );
    let calls = world.take_calls();
    for job in &receipt.jobs {
        assert!(calls.iter().any(|call| matches!(call, api::Op::Read(api::Read::Job { attempt, .. })
            if attempt.head == candidate && attempt.run == receipt.run.id && attempt.job == job.job && attempt.attempt == job.attempt)));
    }
    left(&mut world, landing::Leave::Failed { gate, run });
    world.push_attempt(&changes::branch_name(MEMBER), (52, 1), MEMBER, b"file", b"fixed");
    for entry in 400..410 {
        step_change(&mut world, entry);
        if matches!(world.change(CHANGE).change.state, change::State::Ready { .. }) {
            break;
        }
    }
    assert_eq!(world.change(CHANGE).change.ready_since, ready);
    assert!(matches!(world.change(CHANGE).change.state, change::State::Ready { .. }));
    let mut next = landings::landing_row(world.change(CHANGE));
    next.landing.task = 62;
    next.landing.round = landing::Round::new(b"temper/1/l62".as_slice().into());
    next.landing.members[0].branch.clone_from(&next.landing.round.branch);
    next.landing.members[0].gates =
        vec![landing::GateProof { proof: landing::Proof::Unkeyed, posted: landing::Posted::Nothing, faults: 0 }; 2]
            .into_boxed_slice();
    world.take_calls();
    world.event(top::Event::Landing { row: next });
    landings::drive_landing(&mut world, 62);
    assert!(world.landing(62).landing.members[0].landed.is_some());
    assert_eq!(
        world.take_calls().iter().filter(|op| matches!(op, api::Op::Write(api::Write::Dispatch { .. }))).count(),
        1,
        "the unchanged advisory key is received, not run again"
    );
}
#[test]
fn runner_faults_past_the_projects_retries_hold_without_repair() {
    let policy = landing::Project { gate_retries: 1, ..landing::Project::DEFAULT };
    let mut world = configured_with_policy(2, false, false, false, policy);
    world.runner_setup_faults(1000);
    proving(&mut world);
    for entry in 200..260 {
        if matches!(landings::step_landing(&mut world, LANDING, entry), landing::Decision::Hold(_)) {
            break;
        }
    }
    assert!(matches!(
        world.landing(LANDING).landing.phase,
        landing::Phase::Held { why: landing::Hold::Faults { member: 0, gate: 0 }, .. }
    ));
    let expected = landings::setup_fault_hold_words(world.landing(LANDING), |read| world.inspect(read));
    assert_eq!(world.landing_hold_words(LANDING).as_deref(), Some(expected.as_bytes()));
    assert_eq!(world.change(CHANGE).change.repairs, 0);
    assert_eq!(
        world.take_calls().iter().filter(|op| matches!(op, api::Op::Write(api::Write::Rerun { .. }))).count(),
        2,
        "one retry of each of two jobs"
    );
}
#[test]
fn a_run_past_the_projects_timeout_holds_naming_its_run() {
    for waiting in [false, true] {
        let policy = landing::Project { gate_timeout: Duration::from_secs(5), ..landing::Project::DEFAULT };
        let mut world = configured_with_policy(100, false, false, waiting, policy);
        proving(&mut world);
        assert!(
            !world.take_calls().iter().any(|op| matches!(op, api::Op::Read(api::Read::JobState { .. }))),
            "no job-state read before the bound"
        );
        for entry in 200..240 {
            if matches!(landings::step_landing(&mut world, LANDING, entry), landing::Decision::Hold(_)) {
                break;
            }
        }
        if waiting {
            assert_eq!(world.landing(LANDING).landing.phase, landing::Phase::Proving);
            let [report] = world.wait_report(LANDING) else { panic!("one runner wait") };
            let jig_domain_core::ReportedBound::At { at, then: jig_domain_core::AtBound::Hold } = report.bound else {
                panic!("runner wait must have a hold bound: {report:?}");
            };
            world.run_until_wall(at);
            assert_eq!(world.landing(LANDING).landing.phase, landing::Phase::Proving);
            assert!(matches!(landings::step_landing(&mut world, LANDING, 240), landing::Decision::Hold(_)));
        }
        let landing::Phase::Held { why: landing::Hold::Timeout { run, .. }, .. } = world.landing(LANDING).landing.phase
        else {
            panic!("timeout hold: {:?}", world.landing(LANDING))
        };
        assert_ne!(run, 0);
        assert_eq!(
            world.landing_hold_words(LANDING).as_deref(),
            Some(
                format!(
                    "gate gate of org/repo: run {run} {} past its bound; {}",
                    if waiting { "waiting for a runner" } else { "running" },
                    if waiting {
                        "test: waiting for a runner labelled docker"
                    } else {
                        "test: running at step 1, test; lint: running at step 1, lint"
                    }
                )
                .as_bytes()
            )
        );
        assert_eq!(world.change(CHANGE).change.repairs, 0);
    }
}
#[test]
fn a_nonstale_round_pull_or_merge_refusal_holds_then_release_prepares_with_receipts() {
    for at_merge in [false, true] {
        let mut world = configured(2, false, false);
        if at_merge {
            proving(&mut world);
            for entry in 200..230 {
                landings::step_landing(&mut world, LANDING, entry);
                if matches!(world.landing(LANDING).landing.phase, landing::Phase::Turn { .. }) {
                    break;
                }
            }
        } else {
            landings::step_landing(&mut world, LANDING, 100);
            assert!(matches!(landings::step_landing(&mut world, LANDING, 101), landing::Decision::Prepare { .. }));
        }
        if at_merge {
            world.permission(raw::Permission::Read);
        } else {
            world.take_seen();
            world.event(top::Event::StepLanding {
                task: LANDING,
                entry: 300,
                heard: top::LandingHeard {
                    push: temper_engine_domain_forge::PushHearing::Absent,
                    job: None,
                    outcomes: Box::new([]),
                    dependencies: Box::new([]),
                    held: Box::new([]),
                    ended: Box::new([]),
                    failure: Box::new([]),
                    preparation: Some(landing::Preparation::Idle),
                    kept: Box::new([]),
                    released: false,
                    cancelled: false,
                },
            });
            world.run_for(1);
            assert!(world.take_seen().iter().any(|request| matches!(
                request,
                top::Request::LandingDecision { decision: landing::Decision::Open, entry: Some(300), .. }
            )));
            world.event(top::Event::VetoLanding { task: LANDING, entry: 300 });
        }
        for entry in 301..330 {
            if matches!(landings::step_landing(&mut world, LANDING, entry), landing::Decision::Hold(_)) {
                break;
            }
        }
        assert!(
            matches!(world.landing(LANDING).landing.phase, landing::Phase::Held { why: landing::Hold::Turn, .. }),
            "{:?}",
            world.landing(LANDING)
        );
        if at_merge {
            assert_eq!(world.landing(LANDING).landing.round.merges, 1, "a refusal is never asked again");
            let pull = world.landing(LANDING).landing.round.pull.expect("round pull");
            let expected = format!(
                "turn: merge of #{pull}: forge refused permission; read #{pull} open, main at {}",
                String::from_utf8_lossy(&top::commit_text(&translate::commit(world.branch(b"main"))))
            );
            assert_eq!(world.landing_hold_words(LANDING).expect("hold").as_ref(), expected.as_bytes());
        } else {
            assert!(world.landing_hold_words(LANDING).expect("hold").starts_with(b"turn: "));
        }
        world.permission(raw::Permission::Admin);
        world.event(top::Event::StepLanding {
            task: LANDING,
            entry: 400,
            heard: top::LandingHeard {
                push: temper_engine_domain_forge::PushHearing::Absent,
                job: None,
                outcomes: Box::new([]),
                dependencies: Box::new([]),
                held: Box::new([]),
                ended: Box::new([]),
                failure: Box::new([]),
                preparation: Some(landing::Preparation::Idle),
                kept: Box::new([]),
                released: true,
                cancelled: false,
            },
        });
        world.run_for(1);
        landings::drive_landing(&mut world, LANDING);
        assert_eq!(world.landing(LANDING).landing.preparation, 2);
        assert!(world.landing(LANDING).landing.members[0].landed.is_some());
        assert_eq!(
            world.take_calls().iter().filter(|op| matches!(op, api::Op::Write(api::Write::Dispatch { .. }))).count(),
            1,
            "release keeps a passed receipt"
        );
    }
}
#[test]
fn cancelling_the_landing_returns_its_member_ready_and_frees_the_train() {
    let mut world = configured(100, false, false);
    proving(&mut world);
    let ready = world.change(CHANGE).change.ready_since;
    world.event(top::Event::SettleEffects { task: LANDING, root: LANDING, ending: top::ReleaseEnding::Cancelled });
    assert_eq!(world.landing_of(CHANGE), None);
    assert!(matches!(world.change(CHANGE).change.state, change::State::Ready { .. }));
    assert_eq!(world.change(CHANGE).change.ready_since, ready);
    assert_eq!(world.first_waiting_change(), Some(CHANGE));
    let mut row = landings::landing_row(world.change(CHANGE));
    row.landing.task = 62;
    row.landing.round = landing::Round::new(b"temper/1/l62".as_slice().into());
    row.landing.members[0].branch.clone_from(&row.landing.round.branch);
    world.event(top::Event::Landing { row });
    assert_eq!(world.landing_of(CHANGE), Some(62));
}

const NEXT_MEMBER: u64 = CHANGE + 1;
const NEXT_LANDING: u64 = LANDING + 1;

fn partially_recorded_landing() -> (World, Trains, api::Commit, change::State) {
    const MEMBERS: u64 = 2;
    let (mut world, trains) = super::landing_batches::batch_root(MEMBERS);
    proving(&mut world);
    let mut row = world.landing(LANDING).clone();
    let [landed, waiting] = row.landing.members.as_mut() else { panic!("two members") };
    let prefix = landed.candidate.expect("prepared prefix");
    landed.landed = Some(prefix);
    landed.recorded = true;
    let round = row.landing.preparation;
    let mut second = world.change(NEXT_MEMBER).clone();
    let ready = second.change.state.clone();
    let change::State::Ready { head, ready_since } = ready else { panic!("member was ready") };
    let target = change::Judgement {
        rule_paths: None,
        landing: LANDING,
        round,
        pull: waiting.pull.expect("member pull"),
        branch: waiting.branch.clone(),
        base: row.landing.branch.clone(),
        prefix: waiting.candidate.expect("prepared prefix"),
    };
    second.change.state = change::State::Judging { head, ready_since, target: target.clone(), asked: Box::new([]) };
    let prepare = change::Ask::Prepare { head, main: waiting.base.expect("round base") };
    second.asks = [prepare, change::Ask::Judge(target)]
        .into_iter()
        .enumerate()
        .map(|(at, ask)| change::Handed {
            number: u32::try_from(at + 1).expect("ask number"),
            landing: LANDING,
            round,
            ask,
        })
        .collect();
    second.handed = u32::try_from(second.asks.len()).expect("two asks");
    for record in [top::Stored::Landing(row), top::Stored::Change(Box::new(second))] {
        world.event(top::Event::Restore { record });
    }
    world.take_seen();
    (world, trains, prefix, ready)
}

#[test]
fn failed_landing_tells_landed_members_and_frees_its_train() {
    // A repeat of the closing request owes no more news.
    const ATTEMPTS: u32 = 2;
    let (mut world, mut trains, prefix, ready) = partially_recorded_landing();
    for _ in 0..ATTEMPTS {
        world.event(top::Event::SettleEffects { task: LANDING, root: LANDING, ending: top::ReleaseEnding::Failed });
    }
    assert_eq!(world.landing(LANDING).landing.phase, landing::Phase::Cancelled);
    assert!(matches!(world.change(CHANGE).change.state, change::State::Landed { merge, .. } if merge == prefix));
    assert_eq!(
        world
            .take_seen()
            .iter()
            .filter(|request| matches!(
                request,
                top::Request::LandingNews { task: LANDING, member: 0, step: top::LandingNews::Landed }
            ))
            .count(),
        1,
    );
    assert_eq!(world.change(NEXT_MEMBER).change.state, ready);
    for member in [CHANGE, NEXT_MEMBER] {
        assert_eq!(world.landing_of(member), None);
        assert!(world.change(member).asks.is_empty());
    }
    trains.judge(&mut world);
    assert_eq!(world.landing_of(NEXT_MEMBER), Some(NEXT_LANDING));
}
