//! Formed gates, tries and provenance under a restored CI file.
use super::super::{
    ci_checks::GATE_A,
    ci_start::{CHECKS, revision_at},
};
use super::*;
use jig_domain_core_vocabulary::waits::{AtBound, ReportedBound};
use temper_engine_domain_forge_change as change;

const TRAIN: u64 = 61;
const KEY: policy::Key = [7; 32];
const GREEN: policy::Key = [8; 32];
const RETRIES: u8 = 3;
const BETA: &str = "[[gates]]\nname = 'beta'\nworkflow = 'beta.yml'\nblocking = true\n";
const GATE: &[u8] = b"[[gates]]\nname = 'gate'\nworkflow = 'gate.yml'\nblocking = true\n";
const SHORT_GATE: &[u8] =
    b"[[gates]]\nname = 'gate'\nworkflow = 'gate.yml'\nblocking = true\ngate_timeout_ms = 60000\n";
const FEWER_TRIES: &[u8] =
    b"[[gates]]\nname = 'gate'\nworkflow = 'gate.yml'\nblocking = true\ngate_retries = 1\ngate_timeout_ms = 60000\n";
const MINUTE: Duration = Duration::from_secs(60);

pub(super) fn started(file: &[u8], retries: u8) -> Domain {
    start_with(file, retries, CHECKS, None)
}

fn start_with(file: &[u8], retries: u8, checks: ChecksRevision, saved: Option<LandingRow>) -> Domain {
    let mut d = landing_fixture();
    fixtures::connect(&mut d);
    let landing = std::format!("[landing]\nby = 'turn'\ngate_retries = {retries}\n");
    for record in [ci_start::project_file::home_file(landing.as_bytes()), revision_at(Some(file), checks)] {
        outputs(&mut d, Event::Restore { record });
    }
    if let Some(row) = saved {
        outputs(&mut d, Event::Restore { record: Stored::Landing(row) });
    }
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
        change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    d
}

#[test]
#[expect(clippy::disallowed_methods, reason = "join config table fragments in a fixture")]
fn a_gate_uses_its_own_retries_or_the_project_limit() {
    let body = [GATE_A, "gate_retries = 0\n", BETA].concat();
    let green =
        policy::GateProof { proof: policy::Proof::Passed { key: GREEN }, posted: policy::Posted::Verdict, faults: 0 };
    let rows = [
        (b"alpha".as_slice(), 0_u16, 0, policy::Decision::Hold(policy::Hold::Faults { member: 0, gate: 0 })),
        (b"beta".as_slice(), 1, RETRIES - 1, policy::Decision::Retry { member: 0, gate: 1, key: KEY, try_: 4 }),
        (b"beta".as_slice(), 1, RETRIES, policy::Decision::Hold(policy::Hold::Faults { member: 0, gate: 1 })),
    ];
    for (name, gate, faults, expected) in rows {
        let mut d = started(body.as_bytes(), RETRIES);
        let mut proofs = [green; 2];
        proofs[usize::from(gate)] = policy::GateProof {
            proof: policy::Proof::Dispatched { key: KEY, try_: u16::from(faults) + 1 },
            posted: policy::Posted::Pending,
            faults: u32::from(faults),
        };
        member_landing_with_gates(&mut d, Box::new(proofs));
        for (name, key) in [
            (b"alpha".as_slice(), if gate == 0 { KEY } else { GREEN }),
            (b"beta".as_slice(), if gate == 1 { KEY } else { GREEN }),
        ] {
            d.landing.main_keys.insert((REPO, name.into()), (fixtures::BASE, key)).expect("main key");
        }
        let mut flight = runs::follow();
        flight.outcome = Some(policy::Verdict::Fault(policy::Fault::Lost));
        d.landing
            .flights
            .insert(ReceiptKey { project: 5, repository: REPO, check: Check::Gate(name.into()), key: KEY }, flight)
            .expect("failed gate flight");
        assert_eq!(gate_decision(&mut d), Some(expected), "gate {gate}, previous runner faults {faults}");
    }
}

#[test]
fn the_file_timeout_bounds_the_running_gate() {
    let (mut d, _, mut run) = clocked_gate_with(Some(SHORT_GATE));
    run.state = skein_forge::api::RunState::Running;
    let mut clock = env();
    let (decision, report) = poll_clocked_gate_with_report(&mut d, &clock, &run);
    assert!(matches!(decision, policy::Decision::Wait { on: policy::Awaited::Run { .. }, .. }));
    let [report] = report.as_deref().expect("one gate wait report") else { panic!("one gate wait") };
    let at = Wall::from_nanos(clock.wall.as_nanos() + MINUTE.as_nanos() + 1);
    assert_eq!(report.bound, ReportedBound::At { at, then: AtBound::Hold });
    clock = outbox_room::later(&clock, MINUTE);
    assert!(matches!(poll_clocked_gate(&mut d, &clock, &run), policy::Decision::Wait { .. }));
    clock = outbox_room::later(&clock, Duration::from_nanos(1));
    assert_eq!(
        poll_clocked_gate(&mut d, &clock, &run),
        policy::Decision::Hold(policy::Hold::Timeout { member: 0, gate: 0, run: run.number })
    );
    assert_eq!(
        d.landing_hold_words(TRAIN).as_deref(),
        Some(b"gate gate of org/repo: run 8 running past its bound".as_slice())
    );
}

fn dispatched(ci: Option<&[u8]>) -> Domain {
    let mut d = clocked_gate_domain(ci);
    d.changes.get_mut(&fixtures::CHANGE).expect("change").change.state =
        change::State::Ready { head: fixtures::HEAD, ready_since: env().wall };
    d.landing.rows.get_mut(&TRAIN).unwrap().landing.members[0].gates[0] =
        policy::GateProof { proof: policy::Proof::Unkeyed, posted: policy::Posted::Nothing, faults: 0 };
    assert!(matches!(gate_decision(&mut d), Some(policy::Decision::Key { .. })));
    assert!(matches!(gate_decision(&mut d), Some(policy::Decision::Dispatch { .. })));
    d
}

#[test]
fn a_gate_dispatch_keeps_its_checks_revision_across_restart() {
    for (file, expected) in [(Some(GATE), Some(CHECKS)), (None, None)] {
        let mut d = dispatched(file);
        let entry = d.landing(TRAIN).unwrap().follows()[0].entry.entry;
        commit_gate_effect(&mut d, entry);
        let row = d.landing(TRAIN).unwrap().clone();
        assert_eq!(row.follows()[0].checks, expected);
        let mut cold = landing_fixture();
        // The restart now uses kind 5, including the same gate definition.
        let (way, _, _, policy, _) = d.landing.projects.get(&5).unwrap();
        let gates = d.repository_gates(5, REPO).unwrap().clone();
        assert!(cold.project_landing(5, *way, Box::new([gates]), *policy, d.after_landing(5).unwrap()));
        outputs(&mut cold, Event::Restore { record: Stored::Landing(row) });
        outputs(&mut cold, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        assert_eq!(cold.landing(TRAIN).unwrap().follows()[0].checks, expected);
    }
}

#[test]
fn a_gate_receipt_key_ignores_provenance_and_tries() {
    // SHA-256 for gate.yml, blocking, no ignores, and the fixture's src at HEAD (landing-proof.md, 1.1).
    const RECEIPT: policy::Key = [
        0xd6, 0xa3, 0x93, 0x10, 0x97, 0xb8, 0xc4, 0x42, 0x83, 0x96, 0x96, 0x3e, 0x08, 0x13, 0x1e, 0xcc, 0xc7, 0x0f,
        0x37, 0x9d, 0x7e, 0x72, 0xe1, 0x9c, 0xed, 0xe8, 0x5a, 0xb7, 0x52, 0x66, 0x29, 0x35,
    ];
    for file in [None, Some(GATE), Some(FEWER_TRIES)] {
        let d = dispatched(file);
        let (key, _) = d.landing.flights.iter().next().expect("new dispatch");
        assert_eq!(key.key, RECEIPT);
    }
}

const NEXT_CHECKS: ChecksRevision = ChecksRevision { number: 8, commit: [0xbc; 32] };
const NEXT_TRAIN: u64 = 62;
const GAMMA: &str = "[[gates]]\nname = 'gamma'\nworkflow = 'gamma.yml'\nblocking = true\n";
const ONE_RETRY: &str = "gate_retries = 1\n";
const THREE_RETRIES: &str = "gate_retries = 3\n";
const FIRST_WRITE: u64 = 91;
const NEXT_WRITE: u64 = 92;
const GAMMA_WRITE: u64 = 93;

fn form_train(d: &mut Domain, task: u64) {
    let member = d.forming_member(fixtures::CHANGE, LIMITS.gates).expect("ready member");
    let mut row = member_landing_row(task, member.gates);
    if task == NEXT_TRAIN {
        let branch = b"temper/1/l62".as_slice();
        row.landing.round.branch = branch.into();
        row.landing.round.pull = Some(4);
        row.landing.members[0].branch = branch.into();
    }
    outputs(d, Event::Landing { row });
}

fn alpha_train() -> LandingRow {
    let mut d = started(GATE_A.as_bytes(), RETRIES);
    form_train(&mut d, TRAIN);
    d.landing(TRAIN).expect("formed landing").clone()
}

fn after_revision(row: LandingRow, file: &[u8]) -> Domain {
    start_with(file, RETRIES, NEXT_CHECKS, Some(row))
}

struct ExpectedDispatch {
    gate: u16,
    workflow: &'static [u8],
    hex: &'static [u8],
    checks: ChecksRevision,
}

// SHA-256 of each definition and the fixture's src at HEAD (landing-proof.md, 1.1).
const ALPHA: ExpectedDispatch = ExpectedDispatch {
    gate: 0,
    workflow: b"alpha.yml",
    hex: b"97cf821caa6dcbc1052b4828c247ad038dd0288c9135fdba50f5268abed64cda",
    checks: CHECKS,
};
const BETA_DISPATCH: ExpectedDispatch = ExpectedDispatch {
    gate: 0,
    workflow: b"beta.yml",
    hex: b"26ac62dc786c2972d659f5da7bae290272096b1329833d20f2aae023172446b0",
    checks: NEXT_CHECKS,
};
const GAMMA_DISPATCH: ExpectedDispatch = ExpectedDispatch {
    gate: 1,
    workflow: b"gamma.yml",
    hex: b"303abac9c51a807c41b55a6b94bf13025ebdbd55f25d29d30b20b1ba85e8f11a",
    checks: NEXT_CHECKS,
};

fn dispatch_at(d: &mut Domain, task: u64, entry: u64, expected: ExpectedDispatch) {
    let gate = expected.gate;
    assert_eq!(
        gate_decision_at(d, task, entry),
        Some(policy::Decision::Key { member: 0, gate, candidate: fixtures::HEAD })
    );
    assert!(
        matches!(gate_decision_at(d, task, entry), Some(policy::Decision::Dispatch { gate: found, .. }) if found == gate)
    );
    let row = d.landing(task).expect("dispatched landing");
    let follow = row.follows().last().expect("dispatch follow");
    assert_eq!(follow.entry.entry, entry);
    let dispatch = follow.dispatch.as_ref().expect("dispatched workflow");
    assert_eq!(dispatch.workflow.as_ref(), expected.workflow);
    let [_, key] = dispatch.inputs.as_ref() else { panic!("a commit and key for a non-base gate") };
    assert_eq!((key.name.as_ref(), key.value.as_ref()), (b"temper_key".as_slice(), expected.hex));
    assert_eq!(follow.checks, Some(expected.checks));
}

#[test]
#[expect(clippy::disallowed_methods, reason = "join two gate table fragments in a fixture")]
fn a_restarted_train_dispatches_its_gates_before_its_successor() {
    use jig_domain_people::ApplicationScope;
    const NEW_PROOFS: usize = 2; // The beta and gamma entries at NEXT_CHECKS.
    let file = [BETA, GAMMA].concat();
    let mut d = after_revision(alpha_train(), file.as_bytes());
    dispatch_at(&mut d, TRAIN, FIRST_WRITE, ALPHA);
    let scope = ApplicationScope::Project(5);
    let Some(Document::Landing(view)) = d.document(TRAIN, scope, 1, env().wall, &LIMITS) else {
        panic!("the live landing has a view");
    };
    let [gate] = view.members[0].gates.as_ref() else { panic!("the old train has one gate") };
    assert_eq!(gate.name.as_ref(), b"alpha");
    commit_gate_effect(&mut d, FIRST_WRITE);
    outputs(&mut d, Event::SettleEffects { task: TRAIN, root: TRAIN, ending: ReleaseEnding::Cancelled });

    form_train(&mut d, NEXT_TRAIN);
    assert_eq!(d.landing(NEXT_TRAIN).unwrap().landing.members[0].gates.len(), NEW_PROOFS);
    dispatch_at(&mut d, NEXT_TRAIN, NEXT_WRITE, BETA_DISPATCH);
    commit_gate_effect(&mut d, NEXT_WRITE);
    assert_eq!(
        gate_decision_at(&mut d, NEXT_TRAIN, FIRST_WRITE),
        Some(policy::Decision::Post { member: 0, gate: 0, posting: policy::Posting::Pending })
    );
    commit_gate_effect(&mut d, FIRST_WRITE);
    dispatch_at(&mut d, NEXT_TRAIN, GAMMA_WRITE, GAMMA_DISPATCH);
}

#[test]
#[expect(clippy::disallowed_methods, reason = "join a gate and its retry override in a fixture")]
fn a_restarted_gate_holds_at_its_formed_retry_limit() {
    let first = [GATE_A, ONE_RETRY].concat();
    let mut d = started(first.as_bytes(), RETRIES);
    // The second runner fault arrives after the restart, with the one retry already spent.
    member_landing_with_gates(
        &mut d,
        Box::new([policy::GateProof {
            proof: policy::Proof::Dispatched { key: KEY, try_: 2 },
            posted: policy::Posted::Pending,
            faults: 1,
        }]),
    );
    let file = [GATE_A, THREE_RETRIES].concat();
    let mut d = after_revision(d.landing(TRAIN).unwrap().clone(), file.as_bytes());
    let mut flight = runs::follow();
    flight.outcome = Some(policy::Verdict::Fault(policy::Fault::Lost));
    d.landing
        .flights
        .insert(
            ReceiptKey { project: 5, repository: REPO, check: Check::Gate(b"alpha".as_slice().into()), key: KEY },
            flight,
        )
        .expect("second runner fault");
    assert_eq!(gate_decision(&mut d), Some(policy::Decision::Hold(policy::Hold::Faults { member: 0, gate: 0 })));
}

#[test]
fn a_row_without_formed_gates_uses_the_current_list() {
    let mut row = alpha_train();
    row.formed = None;
    let mut d = after_revision(row, BETA.as_bytes());
    dispatch_at(&mut d, TRAIN, FIRST_WRITE, BETA_DISPATCH);
}

#[test]
fn a_restarted_failed_gate_reads_its_formed_report() {
    let (d, key, run) = reporting_gate(temper_engine_domain_forge_tiers::Format::Lines);
    let mut cold = after_revision(d.landing(TRAIN).expect("formed landing").clone(), GATE);
    cold.landing.main_keys = d.landing.main_keys;
    begin_reporting_gate(&mut cold, FIRST_WRITE);
    unreported::gather_requests(&mut cold, &run, Ok(unreported::report(&run)));
    assert!(matches!(cold.receipt(&key).expect("failed receipt").report, ReceiptReport::Tests(_)));
}

#[test]
fn a_restarted_landing_logs_its_formed_checks_revision() {
    let mut d = after_revision(alpha_train(), BETA.as_bytes());
    let row = d.landing(TRAIN).expect("restarted landing").clone();
    landing::hand_landed(&mut d, env().wall, &row, 0, fixtures::HEAD, &mut Queue::uncapped());
    let [entry] = d.landing_log(REPO).expect("main log").landings.as_ref() else { panic!("one landing logged") };
    assert_eq!(entry.checks, Some(CHECKS));
}
