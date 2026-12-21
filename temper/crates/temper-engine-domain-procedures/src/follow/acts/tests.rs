use super::*;
use jig_domain_contract::procedures::StepEnd;
use skein_forge::api::Repository;
use skein_lib::{Queue, Time, Wall};
use temper_engine_step_kit::{goal_hold, start::limits};

const FIRST: u64 = 11;
const SECOND: u64 = 12;
const THIRD: u64 = 13;
const FOURTH: u64 = 14;
const CHANGES: [u64; 4] = [FIRST, SECOND, THIRD, FOURTH];
const PROJECT: u32 = 5;
const SOURCE: Repository = Repository { forge: 3, repository: 1 };
const TARGET: Repository = Repository { forge: 1, repository: 1 };
const A: Commit = [1; 32];
const B: Commit = [2; 32];
const C: Commit = [3; 32];
const D: Commit = [4; 32];
const REASON: &[u8] = b"wait for the source fix";

fn setup(act: FollowAct) -> (forge::Domain, Env<Limits>, forge::FollowRow) {
    let mut limits = limits();
    limits.tasks.spec_bytes = 4096;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let forge = crate::change::tests::adopted();
    let mut queue = List::with_capacity(4);
    for ((before, after), change) in [[0; 32], A, B, C].into_iter().zip([A, B, C, D]).zip(CHANGES) {
        queue
            .push(forge::FollowEntry {
                before,
                after,
                pull: None,
                commits: Box::new([]),
                more_commits: 0,
                files: None,
                more_files: 0,
                change: Some(change),
                state: forge::FollowState::WaitsWord,
                word: false,
                remake: false,
                notice_owed: false,
            })
            .expect("room for a queued landing");
    }
    let row = forge::FollowRow {
        project: PROJECT,
        follow: 1,
        branch: b"main".as_slice().into(),
        source: SOURCE,
        heard: Some(D),
        task: Some(goal_hold::HOLDER),
        stopped: None,
        queue: queue.into_boxed(),
        skips: Box::new([]),
        parity: None,
        questions: Box::new([]),
        pending: Some(act),
    };
    (forge, env, row)
}

fn entry(row: &forge::FollowRow, after: Commit) -> &forge::FollowEntry {
    for entry in &row.queue {
        if entry.after == after {
            return entry;
        }
    }
    panic!("the queue still contains {after:?}");
}

#[test]
fn a_follow_hold_keeps_its_reason_on_the_named_entry() {
    let (forge, env, mut row) = setup(FollowAct::Hold { after: B, reason: REASON.into() });
    let mut step = ProcedureStep::new(StepEnd::Wait);
    apply(&forge, &env, &mut row, &mut step).expect("the follow can hold its second entry");

    for (after, expected) in [
        (A, forge::FollowState::WaitsWord),
        (B, forge::FollowState::HeldByOwner(REASON.into())),
        (C, forge::FollowState::WaitsWord),
        (D, forge::FollowState::WaitsWord),
    ] {
        assert_eq!(entry(&row, after).state, expected, "entry {after:?}");
    }
}

fn keep_chain(forge: &mut forge::Domain, ended: Option<u64>) {
    for (task, dependencies) in [(FIRST, [].as_slice()), (SECOND, &[FIRST]), (THIRD, &[SECOND]), (FOURTH, &[THIRD])] {
        if ended == Some(task) {
            continue;
        }
        let mut context = goal_hold::holder(Box::new([]));
        context.task = task;
        context.pending = dependencies.into();
        context.dependencies = dependencies.into();
        forge.keep_procedure_context(Box::new(context));
    }
}

#[test]
fn a_skip_rewires_its_successor_before_cancelling() {
    let (mut forge, env, row) = setup(FollowAct::Skip { after: B, reason: REASON.into() });
    keep_chain(&mut forge, None);
    for (after, skipped, successor, remaining) in [
        (A, FIRST, Some((SECOND, [].as_slice())), [B, C, D]),
        (B, SECOND, Some((THIRD, [FIRST].as_slice())), [A, C, D]),
        (D, FOURTH, None, [A, B, C]),
    ] {
        let mut row = row.clone();
        row.pending = Some(FollowAct::Skip { after, reason: REASON.into() });
        let mut step = ProcedureStep::new(StepEnd::Wait);
        apply(&forge, &env, &mut row, &mut step).expect("the follow can skip the named entry");

        let mut rewired = successor.is_none();
        let mut cancelled = false;
        for op in &step.ops {
            if let Op::Amend { task, change: Amending::Tasks { amendment, .. }, .. } = op {
                let (next, waits_for) = successor.expect("only a successor needs to be rewired");
                assert_eq!(*task, next);
                assert_eq!(amendment.dependencies.as_deref(), Some(waits_for));
                rewired = true;
            } else if let Op::Cancel { task, reason, .. } = op {
                assert!(rewired, "rewire while the former dependency is still live");
                assert_eq!(*task, skipped);
                assert_eq!(reason.as_ref(), REASON);
                cancelled = true;
            }
        }
        assert!(cancelled, "the skipped change is cancelled");
        let [first, second, third] = row.queue.as_ref() else { panic!("only the unskipped landings stay queued") };
        assert_eq!([first.after, second.after, third.after], remaining);
        let [skip] = row.skips.as_ref() else { panic!("the skip is retained") };
        assert_eq!(skip.after, after);
        assert_eq!(skip.reason.as_ref(), REASON);
    }
}

#[test]
fn starting_an_ended_entry_remakes_the_held_tail_without_losing_words() {
    let (mut forge, env, mut row) = setup(FollowAct::Start { after: B });
    keep_chain(&mut forge, Some(SECOND));
    let owner_hold = forge::FollowState::HeldByOwner(REASON.into());
    for (after, state, word) in [
        (B, forge::FollowState::Ended(b"cancelled".as_slice().into()), false),
        (C, forge::FollowState::Held(b"its dependency ended".as_slice().into()), true),
        (D, owner_hold.clone(), true),
    ] {
        for entry in &mut row.queue {
            if entry.after == after {
                entry.state = state;
                entry.word = word;
                break;
            }
        }
    }
    let mut step = ProcedureStep::new(StepEnd::Wait);
    apply(&forge, &env, &mut row, &mut step).expect("starting the ended entry sets its owner's word");
    let mut from = None;
    for (at, entry) in row.queue.iter().enumerate() {
        if entry.remake {
            from = Some(at);
            break;
        }
    }
    let cancels = super::super::remake_tail(&forge, &mut row, from.expect("marked for remake"), SECOND);
    for (after, state, task, word, cancelled) in [
        (A, forge::FollowState::WaitsWord, Some(FIRST), false, None),
        (B, forge::FollowState::NotMade, None, true, None),
        (C, forge::FollowState::NotMade, None, true, Some(THIRD)),
        (D, owner_hold, None, true, Some(FOURTH)),
    ] {
        let entry = entry(&row, after);
        assert_eq!(entry.state, state);
        assert_eq!(entry.change, task);
        assert_eq!(entry.word, word);
        assert!(!entry.remake);
        if let Some(task) = cancelled {
            let mut cancelled = false;
            for op in &cancels {
                if let Op::Cancel { task: target, reason, .. } = op
                    && *target == task
                {
                    assert_eq!(reason.as_ref(), b"made again after change 12 ended");
                    cancelled = true;
                }
            }
            assert!(cancelled, "the former task for {after:?} is cancelled");
        }
    }
    for op in &cancels {
        let Op::Cancel { task: THIRD | FOURTH, .. } = op else { panic!("cancel only the live tail") };
    }
}

#[test]
fn a_follow_merge_keeps_the_first_task_and_describes_landings_in_queue_order() {
    use forge::settings as s;
    let (mut forge, env, mut row) = setup(FollowAct::Merge { afters: Box::new([B, C]) });
    keep_chain(&mut forge, None);
    let setting = s::Follow {
        source: s::FollowSource { repository: SOURCE, branch: row.branch.clone(), paths: Box::new([]) },
        target: s::FollowTarget { repository: TARGET, branch: row.branch.clone() },
        owner: s::FollowOwner::Person(1),
        start: s::FollowStart::Owner,
        way: None,
        check: s::FollowCheck {
            workflow: b"check.yml".as_slice().into(),
            artifact: b"result".as_slice().into(),
            format: temper_engine_domain_forge_tiers::Format::Lines,
        },
    };
    for (after, message) in [(B, b"Second fix".as_slice()), (C, b"Third fix")] {
        for entry in &mut row.queue {
            if entry.after == after {
                entry.commits = Box::new([forge::FollowCommit { id: after, message: message.into() }]);
                break;
            }
        }
    }
    let key = s::SettingKey { kind: 12, scope: row.project, number: row.follow, slot: s::SettingSlot::Change };
    let edit = s::Edit::Set(s::SizedValue { size: 128, value: s::Value::Follow(setting) });
    for record in [forge::Stored::Setting(s::SettingRow { key, edit }), forge::Stored::Follow(row.clone())] {
        forge::step(&mut forge, &env.with(env.limits.forge), forge::Event::Restore { record }, &mut Queue::uncapped());
    }

    let mut step = ProcedureStep::new(StepEnd::Wait);
    apply(&forge, &env, &mut row, &mut step).expect("the follow can merge adjacent waiting entries");
    let mut rewired = false;
    let mut cancelled = false;
    let mut merged_spec = None;
    for op in &step.ops {
        if let Op::Amend { task: SECOND, change: Amending::Tasks { amendment, .. }, .. } = op {
            merged_spec = amendment.spec.as_ref();
        } else if let Op::Amend { task: FOURTH, change: Amending::Tasks { amendment, .. }, .. } = op {
            rewired = amendment.dependencies.as_deref() == Some([SECOND].as_slice());
        } else if let Op::Cancel { task, reason, .. } = op {
            assert_eq!(*task, THIRD, "only the absorbed change is cancelled");
            assert!(rewired, "rewire the successor while its former dependency is still live");
            assert_eq!(reason.as_ref(), b"merged into change 12");
            cancelled = true;
        }
    }
    assert!(cancelled, "the absorbed change is cancelled");
    for after in [B, C] {
        assert_eq!(entry(&row, after).change, Some(SECOND));
    }
    let spec = merged_spec.expect("an amended spec on the surviving change");
    let mut commits = None;
    for parameter in &spec.parameters {
        if let tasks::Parameter::Bytes { name: 18, value } = parameter {
            commits = super::super::change_follows(value, env.limits.forge.follow_merge);
        }
    }
    let commits = commits.expect("ordered follow provenance");
    assert_eq!(commits.follow, row.follow);
    assert_eq!(commits.commits.as_ref(), &[B, C]);
    assert!(spec.words.starts_with(b"Follow org/extra 030303030303 and 1 more: Third fix"));
    let heading = |after| skein_lib::bytes::concat(&[b"\nPort landing ", &forge::commit_text(&after)]);
    let after_first = after_heading(&spec.words, &heading(B));
    let _after_second = after_heading(after_first, &heading(C));
}

fn after_heading<'a>(words: &'a [u8], heading: &[u8]) -> &'a [u8] {
    for (at, part) in words.windows(heading.len()).enumerate() {
        if part == heading {
            let end = at.checked_add(heading.len()).expect("heading within the words");
            return words.get(end..).expect("words after the landing heading");
        }
    }
    panic!("missing or out-of-order landing heading: {heading:?}");
}
