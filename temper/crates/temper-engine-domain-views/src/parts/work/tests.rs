use super::super::{d, wire};
use super::*;
use crate::parts::attention::chat_tests::{
    PRODUCING, PROJECT, REPAIRING, blamed_red, changes, chat_facts, own_refused_close, read_row_part,
};
use crate::parts::milestones::tests as gathering;
use jig_domain_contract::recipes::WorkRecipes;
use skein_codec::Record;
use skein_lib::{List, Queue, Reader};
use temper_client_protocol_wire::v1 as w;
use temper_engine_domain_forge_closer::Step;

const CUSTOM_WAY: &[u8] = b"sweep-the-shed";
const OWED: u32 = 1; // One uncleared finding blames the root.

fn way(mut row: TaskLine) -> TaskLine {
    row.work = row.chip.number;
    row.flags.conversation = false;
    row.recipes = Some(WorkRecipes {
        name: CUSTOM_WAY.into(),
        source: b"project".as_slice().into(),
        revision: 1,
        shown: b"Sweep the shed".as_slice().into(),
    });
    row
}

fn read(forge: &forge::Domain, row: TaskLine, facts: TaskFacts) -> d::MadePart {
    read_row_part(forge, row, facts, wire::WORK_PART)
}

fn part(forge: &forge::Domain, row: TaskLine, facts: TaskFacts) -> WorkPart {
    let d::MadePart::Made(bytes) = read(forge, row, facts) else { panic!("expected Work part bytes") };
    let mut reader = Reader::new(&bytes);
    let decoded = WorkPart::decode(&w::CEILINGS, &mut reader).expect("wire Work part");
    assert!(reader.is_empty());
    decoded
}

#[test]
fn a_custom_way_keeps_reds_under_descendant_repair() {
    use forge::findings::FindingWrite;
    let (row, facts) = chat_facts();
    let row = way(row);
    let mut forge = changes(PROJECT, REPAIRING, PRODUCING);
    let limits = temper_engine_step_kit::start::limits().forge;
    forge.commit_finding(&limits, FindingWrite { row: blamed_red(&row), erase: None }, &mut Queue::uncapped());
    let got = part(&forge, row, facts);
    assert_eq!(got.attention, Some(w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci })));
    assert_eq!(got.reds_owed, OWED);
}

#[test]
fn a_way_root_changes_own_refused_check_is_repairing() {
    const FAILED_CHECK: &[u8] = b"check::failed";
    let failures = forge::CloseFailures { names: Box::new([FAILED_CHECK.into()]), more: 0 };
    let (forge, row, facts) = own_refused_close(failures);
    let got = part(&forge, way(row), facts);
    assert_eq!(
        got.attention,
        Some(w::Attention::CloseRepairing(Box::new(w::AttentionClose {
            refusal: Some(w::CloseFailures { names: List::from_boxed(Box::new([FAILED_CHECK.into()])), more: 0 }),
        }))),
    );
}

fn live_gathering() -> (TaskLine, TaskFacts) {
    let (row, goal) = gathering::lines();
    let all = u32::try_from(gathering::ALL_GOALS).unwrap();
    let (_, mut facts) = gathering::facts(all, &goal, &[gathering::WAITING; gathering::ALL_GOALS]);
    facts.delegate_lines.clear();
    (way(row), facts)
}

#[test]
fn a_gathering_counts_live_delegates_without_their_lines() {
    let (row, facts) = live_gathering();
    let (mut forge, env) = gathering::forge();
    gathering::set_closer(&mut forge, &env, gathering::MILESTONE, Step::Close);
    let got = part(&forge, row, facts);
    let all = u32::try_from(gathering::ALL_GOALS).unwrap();
    assert_eq!((got.live_tasks, got.waiting_tasks), (Some(w::MilestoneLiveGoals::Waiting), all));
    assert_eq!(got.closing, w::GoalClosing::Closing);
}

#[test]
fn a_gathering_reports_failed_goals_without_reading_history() {
    const FAILED_GOAL: u32 = 1;
    let (row, mut facts) = live_gathering();
    let (forge, _) = gathering::forge();
    facts.ended.failed = FAILED_GOAL;
    facts.delegates_cut = true;
    assert_eq!(part(&forge, row, facts).attention, Some(w::Attention::Failed(w::AttentionFailed { at: None })));
}

#[test]
fn only_live_non_conversation_way_roots_get_parts() {
    const OTHER_WORK: u64 = 42;
    let (row, facts) = chat_facts();
    let row = way(row);
    let (forge, _) = gathering::forge();
    for (work, has_recipes, conversation, phase) in [
        (OTHER_WORK, true, false, row.chip.phase.clone()),
        (row.work, false, false, row.chip.phase.clone()),
        (row.work, true, true, row.chip.phase.clone()),
        (row.work, true, false, PhaseLine::Ended),
    ] {
        let mut row = row.clone();
        row.work = work;
        if !has_recipes {
            row.recipes = None;
        }
        row.flags.conversation = conversation;
        row.chip.phase = phase;
        assert_eq!(read(&forge, row, facts.clone()), d::MadePart::Nothing);
    }
}
