use crate::task_output::driver::document;
use jig_client::contract as c;
use skein_lib::Rng;
use temper_client_domain::pages::work::{Doing, RowState, row_state};
use temper_client_protocol_wire::{FORGE, v1 as w};
use temper_fixtures::tool_documents::{party_wait, task_line};

const WORD: &[u8] = b"translating";
const STEPS: [Option<w::ChangeStep>; 5] = [
    None,
    Some(w::ChangeStep::Building),
    Some(w::ChangeStep::Repairing),
    Some(w::ChangeStep::Resolving),
    Some(w::ChangeStep::Reviewing),
];

#[test]
fn a_way_word_only_replaces_the_old_running_building_or_review_label() {
    use c::{Phase, PhaseClass};
    let limits = crate::task_pages::domain_limits();
    let mut rng = Rng::new(0);
    for (executor, is_change) in [
        (c::ChipExecutor::Procedure { connector: FORGE, kind: 2 }, true),
        (c::ChipExecutor::Agent { charter: 1, scope: None, kind: None }, false),
    ] {
        let task = document(&limits, executor, None, false);
        let mut line = task_line(task, limits.client.domain.long_text);
        for phase in [
            Phase::Waiting,
            Phase::Idle,
            Phase::Due,
            Phase::Preparing,
            Phase::Claimed,
            Phase::Running,
            Phase::BackingOff,
            Phase::Active,
            Phase::Closing,
            Phase::Held,
            Phase::Ended,
            Phase::Done,
            Phase::Failed,
            Phase::Cancelled,
        ] {
            line.chip.phase = phase;
            line.chip.details.phase = if phase.class() == PhaseClass::Ended {
                c::ChipPhase::Ended
            } else {
                c::ChipPhase::Active(c::RunStage::Idle)
            };
            line.waits_on = if rng.below(2) == 0 {
                c::WaitsOn::Nothing
            } else {
                party_wait(c::Whom::Person(1), c::WaitedFor::Question)
            };
            for step in STEPS {
                for attention in attentions() {
                    for on_you in [false, true] {
                        line.chip.details.details.live_delegates = u32::try_from(rng.below(2)).unwrap();
                        let parked =
                            line.waits_on != c::WaitsOn::Nothing && line.chip.details.details.live_delegates == 0;
                        let expected = old_choice(phase, is_change, parked, on_you, step.as_ref(), attention.as_ref());
                        let mut part = w::ChangePart {
                            recipe: None,
                            goal_branch_landing: None,
                            step: step.clone(),
                            attention: attention.clone(),
                            doing: None,
                        };
                        let plain = row_state(&line, Some(&part), on_you);
                        assert_eq!(
                            plain, expected,
                            "without a word: {phase:?}, {step:?}, {attention:?}, on_you={on_you}"
                        );
                        assert_eq!(shown_word(plain, &part), None);

                        part.doing = Some(WORD.into());
                        let named = row_state(&line, Some(&part), on_you);
                        assert_eq!(named, expected, "a word must not change the classification");
                        let replaces = match expected {
                            Some(RowState::Live(Doing::Running | Doing::Building | Doing::InReview)) => Some(WORD),
                            Some(
                                RowState::Live(Doing::Repairing | Doing::Resolving)
                                | RowState::WaitingOnYou
                                | RowState::Paused
                                | RowState::Waiting,
                            )
                            | None => None,
                        };
                        assert_eq!(
                            shown_word(named, &part),
                            replaces,
                            "with a word: {phase:?}, {step:?}, {attention:?}, on_you={on_you}"
                        );
                    }
                }
            }
        }
    }
}

fn shown_word(state: Option<RowState>, part: &w::ChangePart) -> Option<&[u8]> {
    state?.word(Some(part))
}

// The choice of state before any way word was read. The fixture uses no placed stop.
fn old_choice(
    phase: c::Phase,
    is_change: bool,
    parked: bool,
    on_you: bool,
    step: Option<&w::ChangeStep>,
    attention: Option<&w::Attention>,
) -> Option<RowState> {
    use c::{Phase, PhaseClass};
    if phase.class() == PhaseClass::Ended {
        return None;
    }
    if on_you {
        return Some(RowState::WaitingOnYou);
    }
    if parked || phase == Phase::Held || phase == Phase::Waiting {
        return Some(RowState::Waiting);
    }
    let step = if is_change {
        match step {
            Some(w::ChangeStep::Building) => Doing::Building,
            Some(w::ChangeStep::Repairing) => Doing::Repairing,
            Some(w::ChangeStep::Resolving) => Doing::Resolving,
            Some(w::ChangeStep::Reviewing) => Doing::InReview,
            None => match attention {
                Some(
                    w::Attention::Repairing(_)
                    | w::Attention::CloseRepairing(_)
                    | w::Attention::HeldRepairing(_)
                    | w::Attention::ForgeHeldRepairing(_),
                ) => Doing::Repairing,
                Some(
                    w::Attention::Held(_)
                    | w::Attention::ForgeHeld(_)
                    | w::Attention::Failed(_)
                    | w::Attention::Reds(_),
                )
                | None => Doing::Running,
            },
        }
    } else {
        Doing::Running
    };
    Some(RowState::Live(step))
}

fn attentions() -> [Option<w::Attention>; 9] {
    let held = w::AttentionHeld { task: 1, since: 0, hold: Box::default() };
    let forge_held = w::AttentionForgeHeld { since: 0, hold: w::Hold::Repairs };
    [
        None,
        Some(w::Attention::Held(held.clone())),
        Some(w::Attention::ForgeHeld(forge_held.clone())),
        Some(w::Attention::Failed(w::AttentionFailed { at: None })),
        Some(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci })),
        Some(w::Attention::Reds(w::AttentionReds { owed: 1 })),
        Some(w::Attention::CloseRepairing(Box::new(w::AttentionClose { refusal: None }))),
        Some(w::Attention::HeldRepairing(held)),
        Some(w::Attention::ForgeHeldRepairing(forge_held)),
    ]
}
