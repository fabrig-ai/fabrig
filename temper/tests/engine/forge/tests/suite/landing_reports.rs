//! Gate reports at the receipt boundary (domain/landing-search-by-test.md, 2).
mod claims;

use skein_fake_forge_domain::api as raw;
use skein_forge::api;
use skein_lib::Duration;
use temper_engine_domain_forge as top;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_landing as landing;
use temper_engine_domain_forge_tiers::Failures;
use temper_engine_forge_world::{
    REPO, World, changes,
    landings::{self, CHANGE, LANDING, PROJECT},
};

fn world(reports: bool, fault: bool, contents: &[u8], limit: u32, report: landing::GateReport) -> World {
    let workflow = raw::Workflow {
        requirements: Box::new([]),
        fails: Box::new([]),
        flaky: Box::new([]),
        report: reports.then(|| raw::Report {
            artifact: b"failed".as_slice().into(),
            format: raw::ReportFormat::Lines,
            deflate: false,
        }),
        select: None,
        file: b"gate.yml".as_slice().into(),
        jobs: Box::new([b"test".as_slice().into()]),
        latency_min: Duration::from_secs(2),
        latency_max: Duration::from_secs(2),
        silent: 0,
        passes: 1000,
        cue: Some(raw::Cue::Tests { path: b"failures".as_slice().into() }),
    };
    let mut world = landings::turn_in(World::batch_turn(31, Some(workflow)));
    world.tier_failures(limit);
    assert!(world.project_landing(
        PROJECT,
        change::Way::Turn,
        Box::new([top::RepositoryGates {
            repository: REPO,
            tiers: Box::new([]),
            gates: Box::new([landing::Gate {
                name: b"gate".as_slice().into(),
                workflow: b"gate.yml".as_slice().into(),
                ignored: Box::new([]),
                blocking: true,
                base: false,
                report: Some(report),
            }]),
        }]),
    ));
    if fault {
        world.gate_policy(landing::Project { gate_retries: 0, ..landing::Project::DEFAULT });
        world.runner_setup_faults(1000);
    }
    world.produce_file(b"temper/51", b"failures", contents);
    world.push_file(b"main", b"base", b"base moved");
    landings::ready_change(&mut world, CHANGE, b"temper/51");
    let row = landings::landing_row(world.change(CHANGE));
    landings::register(&mut world, row);
    world
}

fn clean_landing_steps(world: &mut World) -> impl Iterator<Item = landing::Decision> + '_ {
    clean_steps(world, LANDING, 100)
}

fn clean_steps(world: &mut World, task: u64, start: u64) -> impl Iterator<Item = landing::Decision> + '_ {
    // Report the clean merge after the scripted worker pushes it. A missing
    // prepare report leaves the settlement unknown (landing-prepare.md, 1.4).
    const CLEAN_PREPARE: &[u8] = br#"{"combined":[{"member":1,"by":"merge"}]}"#;
    const STEPS: u64 = 80;
    let mut report: &[u8] = b"";
    (start..start + STEPS).map(move |entry| {
        let decision = landings::step_landing_report(world, task, entry, report);
        report = b"";
        if matches!(decision, landing::Decision::Prepare { .. }) {
            world.prepare_landing(task, false);
            report = CLEAN_PREPARE;
        }
        decision
    })
}

fn gate_report() -> landing::GateReport {
    landing::GateReport {
        artifact: b"failed".as_slice().into(),
        format: landing::Format::Lines,
        fuzzy: None,
        matched: None,
        rest: None,
    }
}

#[test]
fn gate_receipts_read_reports_only_for_failed_workflow_steps() {
    let ids = Failures::Tests(Box::new([b"suite.first".as_slice().into(), b"suite.second".as_slice().into()]));
    for (reports, fault, contents, limit, expected) in [
        (true, false, b"suite.second\nsuite.first\n".as_slice(), 2, Some(ids)),
        (true, false, b"suite.second\nsuite.first\n".as_slice(), 1, Some(Failures::Many)),
        (false, false, b"suite.first\n".as_slice(), 2, None),
        (true, false, b"".as_slice(), 2, None),
        (true, true, b"suite.first\n".as_slice(), 2, None),
    ] {
        let mut world = world(reports, fault, contents, limit, gate_report());
        let mut terminal = None;
        for decision in clean_landing_steps(&mut world) {
            if matches!(
                decision,
                landing::Decision::Leave { .. } | landing::Decision::Finish | landing::Decision::Hold(_)
            ) {
                terminal = Some(decision);
                break;
            }
        }
        let receipt = world.stored().iter().find_map(|(_, row)| {
            if let top::Stored::Receipt { receipt, .. } = row { Some(receipt.clone()) } else { None }
        });
        let reads = world.take_calls();
        let artifacts: Vec<_> =
            reads.iter().filter(|op| matches!(op, api::Op::Read(api::Read::Artifact { .. }))).collect();
        if fault {
            assert!(matches!(terminal, Some(landing::Decision::Hold(landing::Hold::Faults { .. }))));
            assert!(receipt.is_none(), "a runner fault makes no receipt");
            assert!(artifacts.is_empty(), "a runner fault reads no report");
            assert_eq!(world.change(CHANGE).change.repairs, 0);
        } else if !reports {
            assert!(matches!(terminal, Some(landing::Decision::Hold(landing::Hold::Faults { .. }))));
            assert!(receipt.is_none(), "a gate without its report has no verdict");
            assert_eq!(artifacts.len(), 3, "the first attempt and both runner-fault retries read the report");
            assert_eq!(world.change(CHANGE).change.repairs, 0);
            assert!(world.landing(LANDING).landing.members[0].left.is_none());
        } else if contents.is_empty() {
            assert_eq!(terminal, Some(landing::Decision::Finish));
            assert!(receipt.expect("passed receipt").passed);
            assert!(artifacts.is_empty(), "a passed run reads no report");
        } else {
            let receipt = receipt.expect("failed receipt");
            assert!(!receipt.passed);
            assert_eq!(receipt.failures, expected);
            assert!(matches!(
                terminal,
                Some(landing::Decision::Leave { why: landing::Leave::Failed { gate: 0, .. }, .. })
            ));
            assert_eq!(artifacts.len(), 1, "an uploaded artifact is read once");
            let job = reads
                .iter()
                .position(|op| matches!(op, api::Op::Read(api::Read::Job { .. })))
                .expect("failed job read");
            let artifact = reads
                .iter()
                .position(|op| matches!(op, api::Op::Read(api::Read::Artifact { .. })))
                .expect("report read");
            assert!(artifact < job, "the report is read before the failed jobs");
            assert!(String::from_utf8_lossy(&receipt.logs).contains("Failed job: test"));
            let candidate = receipt.candidate;
            assert_eq!(
                changes::change_step_task(&mut world, CHANGE, 300, change::Status::Passed, Box::new([]), false, false),
                change::Decision::Delegate(change::Delegate::Repair(change::Repair::LandingAt {
                    gate: 0,
                    candidate,
                    settled: None,
                    below: None
                }))
            );
        }
    }
}

#[test]
fn a_landing_repair_names_failed_tests_with_their_receipts_labels() {
    for (matched, rest, expected) in [
        (
            Some("slow"),
            Some("quick"),
            ["Failed test: test binary b (quick)", "Failed test: test binary slow::a (slow)"],
        ),
        (None, None, ["Failed test: test binary b", "Failed test: test binary slow::a"]),
        (Some("slow"), None, ["Failed test: test binary b", "Failed test: test binary slow::a (slow)"]),
    ] {
        let mut world = world(
            true,
            false,
            b"test binary slow::a\ntest binary b\n",
            2,
            landing::GateReport {
                fuzzy: Some(b"slow::".as_slice().into()),
                matched: matched.map(|label| label.as_bytes().into()),
                rest: rest.map(|label| label.as_bytes().into()),
                ..gate_report()
            },
        );
        let gate = clean_landing_steps(&mut world)
            .find_map(|decision| {
                if let landing::Decision::Leave { why: landing::Leave::Failed { gate, .. }, .. } = decision {
                    Some(gate)
                } else {
                    None
                }
            })
            .expect("the report refuses the candidate");
        let candidate = world.landing(LANDING).landing.members[0].candidate.expect("failed candidate");
        let why = change::Repair::LandingAt { gate, candidate, settled: None, below: None };
        assert_eq!(
            changes::change_step_task(&mut world, CHANGE, 300, change::Status::Passed, Box::new([]), false, false),
            change::Decision::Delegate(change::Delegate::Repair(why.clone())),
        );
        let words = world.repair_words(CHANGE, &why);
        let lines: Vec<_> =
            std::str::from_utf8(&words).unwrap().lines().filter(|line| line.starts_with("Failed test: ")).collect();
        assert_eq!(lines, expected);
    }
}
