use super::{ASK, NO_PARTS, PART_A, PART_B, ROOT, f, landed, line, list, w};
use crate::pages::work::{Doing, RowState, doing, row_state};
use jig_client::contract as c;

pub(super) const FORGE_CHANGE: c::ChipExecutor = c::ChipExecutor::Procedure { connector: f::FORGE, kind: 2 };
const WRITER_CHARTER: u32 = 3;
pub(super) const ONE_DELEGATE: u32 = 1;
pub(super) const NO_DELEGATES: u32 = 0;

fn row() -> c::TaskLine {
    let mut line = line(PART_A, ROOT, b"Lay at the service's stop", None, false, NO_PARTS);
    line.chip.executor = c::ChipExecutor::Agent { charter: WRITER_CHARTER, scope: None, kind: None };
    phase(&mut line, c::ChipPhase::Active(c::RunStage::Idle));
    line.chip.details.details.live_delegates = NO_DELEGATES;
    line
}

fn phase(line: &mut c::TaskLine, phase: c::ChipPhase) {
    line.chip.phase = phase.compact();
    line.chip.details.phase = phase;
}

pub(super) fn stopped(line: &mut c::TaskLine) {
    let c::ReadValue::Escalation(escalation) = f::acts::held(c::ActKind::Release) else { panic!("a held task") };
    let mut hold = *escalation.task.hold.unwrap();
    hold.reason = c::HoldCategory::Placed { hold: hold.revision };
    hold.placed = Some(c::PlacedHold {
        number: hold.revision,
        owner: c::HoldOwner::Party { person: f::PARTY },
        mode: c::HoldMode::Stop,
        scope: c::HoldScope::Subtree { task: line.chip.task },
        reason: Box::default(),
        placed_at: line.changed,
        revision: hold.revision(),
        lifted: false,
        may_lift: true,
    });
    phase(line, c::ChipPhase::Held { reason: hold.reason, revision: hold.revision });
    line.chip.details.details.hold = Some(hold);
}

pub(super) fn dependencies() -> c::WaitsOn {
    c::WaitsOn::Dependencies { pending: list(&[PART_B]), count: 1 }
}

pub(super) fn change(step: Option<w::ChangeStep>, attention: Option<w::Attention>) -> w::ChangePart {
    w::ChangePart { recipe: None, goal_branch_landing: None, step, attention, doing: None }
}

#[test]
fn a_placed_stop_over_the_parts_subtree_pauses_it() {
    let mut line = row();
    stopped(&mut line);
    let state = row_state(&line, None, false).unwrap();
    assert_eq!(state, RowState::Paused);
    assert!(state.waits());
}

#[test]
fn other_holds_and_unstarted_parts_say_waiting() {
    let mut stop = row();
    stopped(&mut stop);
    let mut project = stop.clone();
    project.chip.details.details.hold.as_mut().unwrap().placed.as_mut().unwrap().scope = c::HoldScope::Project;
    let mut drain = stop.clone();
    drain.chip.details.details.hold.as_mut().unwrap().placed.as_mut().unwrap().mode = c::HoldMode::Drain;
    let mut lifted = stop;
    lifted.chip.details.details.hold.as_mut().unwrap().placed.as_mut().unwrap().lifted = true;
    let mut stuck = row();
    phase(&mut stuck, c::ChipPhase::Held { reason: c::HoldCategory::Stalled, revision: 1 });
    let mut unstarted = row();
    phase(&mut unstarted, c::ChipPhase::Waiting { dependencies: list(&[]), more: false, holds: false });
    for line in [project, drain, lifted, stuck, unstarted] {
        assert_eq!(row_state(&line, None, false), Some(RowState::Waiting), "{:?}", line.chip.details.phase);
    }
}

#[test]
fn waiting_on_you_takes_priority_over_a_placed_stop() {
    let mut line = row();
    stopped(&mut line);
    let state = row_state(&line, None, true).unwrap();
    assert_eq!(state, RowState::WaitingOnYou);
    assert!(state.waits());
}

#[test]
fn a_parked_part_waits_when_nothing_runs_for_it() {
    const OTHER_PARTY: u64 = 903;
    const ONE_ENTRY: u32 = 1;
    let mut line = row();
    for waits_on in [
        c::WaitsOn::Party {
            whom: c::Whom::Person(OTHER_PARTY),
            entries: ONE_ENTRY,
            task: PART_A,
            kind: c::WaitedFor::Question,
        },
        c::WaitsOn::Question { number: ASK },
        dependencies(),
    ] {
        line.waits_on = waits_on;
        let state = row_state(&line, None, false).unwrap();
        assert_eq!(state, RowState::Waiting, "{:?}", line.waits_on);
        assert!(state.waits());
    }
}

#[test]
fn a_live_delegate_keeps_a_dependency_kept_part_running() {
    let mut line = row();
    line.waits_on = dependencies();
    line.chip.details.details.live_delegates = ONE_DELEGATE;
    let state = row_state(&line, None, false).unwrap();
    assert_eq!(state, RowState::Live(Doing::Running));
    assert!(!state.waits());
}

#[test]
fn a_live_changes_step_takes_precedence_over_repair_attention() {
    let mut line = row();
    line.chip.executor = FORGE_CHANGE;
    for (step, want) in [
        (w::ChangeStep::Building, Doing::Building),
        (w::ChangeStep::Repairing, Doing::Repairing),
        (w::ChangeStep::Resolving, Doing::Resolving),
        (w::ChangeStep::Reviewing, Doing::InReview),
    ] {
        let change = change(Some(step), Some(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci })));
        assert_eq!(row_state(&line, Some(&change), false), Some(RowState::Live(want)));
    }
}

#[test]
fn repairing_attention_supplies_a_live_changes_missing_step() {
    let mut line = row();
    line.chip.executor = FORGE_CHANGE;
    let change = change(None, Some(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci })));
    assert_eq!(row_state(&line, Some(&change), false), Some(RowState::Live(Doing::Repairing)));
}

#[test]
fn live_parts_without_an_applicable_step_say_running() {
    let ordinary = row();
    let mut procedure = ordinary.clone();
    procedure.chip.executor = FORGE_CHANGE;
    let not_repairing = change(None, Some(w::Attention::Reds(w::AttentionReds { owed: 1 })));
    let building = change(Some(w::ChangeStep::Building), None);
    for (line, change, step) in [
        (&procedure, None, Some(Doing::Running)),
        (&procedure, Some(&not_repairing), Some(Doing::Running)),
        (&ordinary, Some(&building), None),
        (&ordinary, None, None),
    ] {
        assert_eq!(doing(&line.chip, change), step);
        assert_eq!(row_state(line, change, false), Some(RowState::Live(Doing::Running)));
    }
}

#[test]
fn way_words_replace_only_running_building_and_review() {
    let mut line = row();
    let mut part = change(None, None);
    part.doing = Some(b"translating".as_slice().into());
    let state = row_state(&line, Some(&part), false).unwrap();
    assert_eq!(state, RowState::Live(Doing::Running));
    assert_eq!(state.word(Some(&part)), Some(b"translating".as_slice()));

    line.chip.executor = FORGE_CHANGE;
    for (step, doing, sent, shown) in [
        (w::ChangeStep::Building, Doing::Building, b"implementing".as_slice(), Some(b"implementing".as_slice())),
        (w::ChangeStep::Reviewing, Doing::InReview, b"in review", Some(b"in review".as_slice())),
        (w::ChangeStep::Repairing, Doing::Repairing, b"implementing", None),
        (w::ChangeStep::Resolving, Doing::Resolving, b"implementing", None),
    ] {
        part.step = Some(step);
        part.doing = Some(sent.into());
        let state = row_state(&line, Some(&part), false).unwrap();
        assert_eq!(state, RowState::Live(doing));
        assert_eq!(state.word(Some(&part)), shown);
    }
}

#[test]
fn a_way_word_cannot_rename_a_wait() {
    let mut line = row();
    line.chip.executor = FORGE_CHANGE;
    let mut part = change(Some(w::ChangeStep::Building), None);
    part.doing = Some(b"implementing".as_slice().into());
    line.waits_on = dependencies();
    let waiting = row_state(&line, Some(&part), false).unwrap();
    stopped(&mut line);
    let paused = row_state(&line, Some(&part), false).unwrap();
    let on_you = row_state(&line, Some(&part), true).unwrap();
    for (state, expected) in
        [(waiting, RowState::Waiting), (paused, RowState::Paused), (on_you, RowState::WaitingOnYou)]
    {
        assert_eq!(state, expected);
        assert_eq!(state.word(Some(&part)), None);
    }
}

#[test]
fn an_ended_part_has_no_live_row_state() {
    let line = landed(row());
    assert_eq!(row_state(&line, None, true), None);
}
