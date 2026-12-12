use super::*;
use skein_lib::{List, Wall};
pub fn chip_from_rows(rows: &[w::Fact]) -> w::Chip {
    jig_client_test_records::chip_from_rows(rows)
}
pub fn phases() -> [(w::Chip, c::Chip); 1] {
    [phase_owner()]
}

pub fn phase_owner() -> (w::Chip, c::Chip) {
    let mut expected = chip();
    expected.details = Box::new(c::ChipPhaseFacts {
        phase: c::ChipPhase::Waiting { dependencies: List::with_capacity(0), more: false, holds: false },
        details: Box::new(chip_details()),
    });
    (chip_with_title(b""), expected)
}

pub fn chip_with_title(title: &[u8]) -> w::Chip {
    let w::Fact::Chip(mut root) = chip_root_fact() else { panic!("chip root fixture") };
    root.value.title.bytes = title.into();
    waiting_chip(root)
}

pub fn chip_with_executor(executor: w::ChipExecutor) -> w::Chip {
    let w::Fact::Chip(mut root) = chip_root_fact() else { panic!("chip root fixture") };
    root.value.executor = executor;
    waiting_chip(root)
}

fn waiting_chip(root: w::ChipRow) -> w::Chip {
    let rows = [
        w::Fact::Chip(root),
        w::Fact::ChipPhase(w::ChipPhaseRow {
            parent: Some(0),
            value: w::ChipPhaseOwnerFields {
                phase: w::ChipPhase::Waiting(w::ChipPhaseWaiting {
                    dependencies: List::with_capacity(0),
                    more: false,
                    holds: false,
                }),
                details: 2,
            },
        }),
        w::Fact::ChipDetails(Box::new(wire_owner_chip_details_row())),
    ];
    chip_from_rows(&rows)
}
pub fn chip_root_fact() -> w::Fact {
    jig_client_test_records::chip_root_fact()
}

pub fn wire_owner_chip_details_row() -> w::ChipDetailsRow {
    jig_client_test_records::wire_owner_chip_details_row()
}

pub fn chip_details() -> c::ChipDetails {
    c::ChipDetails {
        dependencies: List::with_capacity(0),
        project: 7,
        executor: c::Executor::Agent { charter: 7 },
        phase_since: Wall::from_nanos(7),
        run_since: None,
        attempt: None,
        retry: None,
        wake: c::WakePolicy {
            words: c::WakeRule::Never,
            notices: c::WakeRule::Never,
            news: c::WakeRule::Never,
            results: c::ResultsWake::Never,
            questions: false,
            answers: false,
            timers: false,
        },
        person_wait: None,
        hold: None,
        budget: c::Budget {
            numbers: c::Numbers { budget: 7, spent: 7, spent_below: 7, reserved: 7 },
            left: 7,
            funder: c::Funder::Task(7),
            deadline: None,
        },
        activity: 7,
        resources: List::with_capacity(0),
        resources_cut: false,
        resources_observed: false,
        procedure: None,
        live_delegates: 7,
        closing_connectors: None,
        ending: None,
        ended_at: None,
        observation: None,
    }
}
