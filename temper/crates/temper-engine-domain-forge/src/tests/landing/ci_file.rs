//! Per-gate tries under a restored CI file.
use super::super::{ci_checks::GATE_A, ci_start::restore_ci};
use super::*;
use crate::settings::ProjectLanding;
use jig_domain_core_vocabulary::waits::{AtBound, ReportedBound};
use temper_engine_domain_forge_change as change;

const TRAIN: u64 = 61;
const KEY: policy::Key = [7; 32];
const GREEN: policy::Key = [8; 32];
const RETRIES: u8 = 3;
const BETA: &str = "[[gates]]\nname = 'beta'\nworkflow = 'beta.yml'\nblocking = true\n";
const SHORT_GATE: &[u8] =
    b"[[gates]]\nname = 'gate'\nworkflow = 'gate.yml'\nblocking = true\ngate_timeout_ms = 60000\n";
const MINUTE: Duration = Duration::from_secs(60);

pub(super) fn started(file: &[u8], retries: u8) -> Domain {
    let mut d = landing_fixture();
    fixtures::connect(&mut d);
    restore_ci(
        &mut d,
        file,
        ProjectLanding { by: change::Way::Turn, gate_retries: retries, ..ProjectLanding::default() },
        Box::new([]),
    );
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
        assert_eq!(gate_fault_decision(&mut d), Some(expected), "gate {gate}, previous runner faults {faults}");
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
