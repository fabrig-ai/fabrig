use super::*;
use skein_lib::{Time, Wall};
use temper_engine_step_kit::{change_row::change_row, project_charters::owned_repository, start::limits};

mod updates;

const CONNECTOR: u16 = 0;
const SHA1: [u8; 32] = [
    0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef,
    0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const SHA256: [u8; 32] = [0xab; 32];

fn restored_change<const N: usize>(records: [forge::Stored; N]) -> (forge::Domain, Env<Limits>) {
    let mut limits = limits();
    limits.forge.repositories = 3;
    limits.forge.client.repositories = 3;
    limits.forge.resources_per_task = 2;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let config = forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) };
    let mut forge = forge::Domain::new(&env.limits.forge, 7, config, &[], &[], false).expect("bounded forge fixture");
    forge.restore_begin(env.wall);
    for number in [1, 3] {
        restore(&mut forge, &env, forge::Stored::Repository(owned_repository(number)));
    }
    for record in records {
        restore(&mut forge, &env, record);
    }
    forge::step(
        &mut forge,
        &env.with(env.limits.forge),
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut Queue::uncapped(),
    );
    (forge, env)
}

fn restore(forge: &mut forge::Domain, env: &Env<Limits>, record: forge::Stored) {
    forge::step(forge, &env.with(env.limits.forge), forge::Event::Restore { record }, &mut Queue::uncapped());
}

fn account_hold(why: tasks::Hold, words: &[u8]) -> StepEnd {
    StepEnd::HoldFrom {
        why,
        source: Box::new(tasks::HoldSource::Account { connector: 0, entry: None, words: words.into() }),
    }
}

#[test]
fn branch_moved_and_stalled_holds_keep_the_heads_and_wait_in_their_accounts() {
    use forge_change as change;
    let expected = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0,
    ];
    let found = [
        0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0,
    ];
    for (was, why, words) in [
        (
            change::State::Opening { requested: true },
            change::Cause::Stalled,
            b"no progress at opening for 30 minutes: waiting for its pull request to open".as_slice(),
        ),
        (
            change::State::Updating { from: expected, base: found, ready_since: Wall::EPOCH },
            change::Cause::BranchMoved,
            b"its branch moved: expected 0123456789ab, found 89abcdef0123".as_slice(),
        ),
        (
            change::State::Checking { head: expected },
            change::Cause::BranchMoved,
            b"its branch moved: expected 0123456789ab, found 89abcdef0123".as_slice(),
        ),
        (
            change::State::Updating { from: expected, base: found, ready_since: Wall::EPOCH },
            change::Cause::Stalled,
            b"no progress at updating for 30 minutes: waiting for its update of 0123456789ab with main at 89abcdef0123"
                .as_slice(),
        ),
        (
            change::State::Checking { head: expected },
            change::Cause::Stalled,
            b"no progress at checking for 30 minutes: waiting for CI at 0123456789ab".as_slice(),
        ),
        (
            change::State::First { head: expected, ready_since: Wall::EPOCH },
            change::Cause::Stalled,
            b"no progress at first for 30 minutes: waiting for the forge to settle whether 0123456789ab merges"
                .as_slice(),
        ),
        (
            change::State::Landing { head: expected },
            change::Cause::Stalled,
            b"no progress at landing for 30 minutes: waiting for its merge of 0123456789ab".as_slice(),
        ),
    ] {
        let mut row = change_row(Some(1));
        row.change.last_head = Some(expected);
        row.ci = Some(change::Ci { head: found, status: change::Status::Pending });
        row.change.state = change::State::Held { was: Box::new(was), hold: change::Hold::new(why, Wall::EPOCH) };
        let name = forge::branch_name(row.repository, &row.branch);
        let (forge, mut env) = restored_change([
            forge::Stored::Change(Box::new(row)),
            forge::Stored::BranchHead(forge::BranchHead { name, commit: found, owned: true }),
        ]);
        env.limits.forge.change_policy.stall = skein_lib::Duration::from_secs(1800);
        let decision = delegates::change_hold_step(&forge, CONNECTOR, &env, 7, why, None);
        let category = if why == change::Cause::BranchMoved { tasks::Hold::Drift } else { tasks::Hold::Stalled };
        assert_eq!(decision.end, account_hold(category, words));
    }
}

#[test]
fn a_record_judged_hold_names_the_deciding_read_and_its_nearest_write() {
    use forge_change as change;
    let expected = [0x12; 32];
    let found = [0x89; 32];
    let saved = [0x34; 32];
    for (behind, why, category, words) in [
        (
            None,
            change::Cause::BranchMoved,
            tasks::Hold::Drift,
            b"its branch moved: expected 121212121212, found 898989898989; temper's last write on it: push of 121212121212 by task 412 attempt 2, confirmed".as_slice(),
        ),
        (
            Some(forge::ReadBehind { read: forge::BehindRead::Branch, expected: Some(expected), found: Some(found) }),
            change::Cause::Stalled,
            tasks::Hold::Stalled,
            b"its branch reads 898989898989, an older head of temper's (expected 121212121212): the read may be stale or another's write".as_slice(),
        ),
    ] {
        let mut row = change_row(Some(1));
        row.change.last_head = Some(saved);
        row.change.state = change::State::Checking { head: expected };
        let prior = row.change.clone();
        row.change.state = change::State::Held { was: Box::new(row.change.state), hold: change::Hold::new(why, Wall::EPOCH) };
        let name = forge::branch_name(row.repository, &row.branch);
        let (forge, env) = restored_change([
            forge::Stored::Change(Box::new(row)),
            forge::Stored::BranchHead(forge::BranchHead { name: name.clone(), commit: saved, owned: true }),
            forge::Stored::Writes(forge::Writes {
                name,
                head: Some(expected),
                next: 4,
                entries: Box::new([forge::Written {
                    delivery: None,
                    copy: None,
                    order: 3,
                    operation: forge::writes::Operation::Push { before: Some(found), after: expected },
                    sender: forge::Sender::Attempt { task: 412, attempt: 2 },
                    state: forge::WriteState::Confirmed,
                }]),
            }),
        ]);
        let evidence = forge::ChangeEvidence {
            behind,
            nearest_write: Some(3),
            readback_owed: false,
            touched: forge::Touched::UNKNOWN,
            temper_dir: forge::TemperDirEvidence::UNCOVERED,
            prior,
            head: Some(found),
            base_tip: [0; 32],
            contains_base: change::Status::Unknown,
            ci: change::Status::Unknown,
            gates: Box::new([]),
            reviews: Box::new([]),
            reviews_complete: false,
            size: None,
        };
        let decision = delegates::change_hold_step(&forge, CONNECTOR, &env, 7, why, Some(&evidence));
        assert_eq!(decision.end, account_hold(category, words));
    }
}

#[test]
fn a_stall_over_unanswered_reads_names_the_step_and_what_it_waits_for() {
    use forge_change as change;
    let head = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0,
    ];
    for (was, words) in [
        (
            change::State::Producing { requested: true },
            b"no progress at producing for 30 minutes: waiting for the forge to answer its reads".as_slice(),
        ),
        (
            change::State::Checking { head },
            b"no progress at checking for 30 minutes: waiting for CI at 0123456789ab".as_slice(),
        ),
    ] {
        let mut row = change_row(Some(1));
        row.change.last_head = Some(head);
        row.change.state = change::State::Held {
            was: Box::new(was.clone()),
            hold: change::Hold::new(change::Cause::Stalled, Wall::EPOCH),
        };
        let prior = row.change.clone();
        let (forge, mut env) = restored_change([forge::Stored::Change(Box::new(row))]);
        env.limits.forge.change_policy.stall = skein_lib::Duration::from_secs(1800);
        // The gather's reads are still out: the change's evidence holds none of their answers.
        let evidence = forge::ChangeEvidence {
            behind: None,
            nearest_write: None,
            readback_owed: false,
            touched: forge::Touched::UNKNOWN,
            temper_dir: forge::TemperDirEvidence::UNCOVERED,
            prior,
            head: None,
            base_tip: [0; 32],
            contains_base: change::Status::Unknown,
            ci: change::Status::Unknown,
            gates: Box::new([]),
            reviews: Box::new([]),
            reviews_complete: false,
            size: None,
        };
        let decision = delegates::change_hold_step(&forge, CONNECTOR, &env, 7, change::Cause::Stalled, Some(&evidence));
        assert_eq!(decision.end, account_hold(tasks::Hold::Stalled, words), "{was:?}");
    }
}

#[test]
fn checking_holds_name_the_bound_the_execution_clock_reached() {
    use forge_change as change;
    use skein_lib::{Duration, Wall};
    let head = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0,
    ];
    for (seen, waited, words) in [
        (
            change::Execution::Waiting,
            14_400,
            b"no progress at checking for 240 minutes: waiting for a runner for CI at 0123456789ab".as_slice(),
        ),
        (
            change::Execution::Waiting,
            14_399,
            b"no progress at checking for 30 minutes: waiting for CI at 0123456789ab".as_slice(),
        ),
        (
            change::Execution::Running,
            0,
            b"no progress at checking for 30 minutes: waiting for CI at 0123456789ab".as_slice(),
        ),
        (
            change::Execution::Unknown,
            0,
            b"no progress at checking for 30 minutes: waiting for CI at 0123456789ab".as_slice(),
        ),
    ] {
        let mut row = change_row(Some(1));
        row.change.state = change::State::Held {
            was: Box::new(change::State::Checking { head }),
            hold: change::Hold::new(change::Cause::Stalled, Wall::EPOCH),
        };
        row.change.clock = Some(change::Clock {
            since: Wall::EPOCH,
            head,
            run: 7,
            attempt: 2,
            ran: Duration::from_secs(1800),
            waited: Duration::from_secs(waited),
            unknown: Duration::ZERO,
            at: Wall::from_nanos(1_000_000_000),
            seen,
        });
        let (forge, mut env) = restored_change([forge::Stored::Change(Box::new(row))]);
        env.wall = Wall::from_nanos(1_000_000_000);
        env.limits.forge.change_policy.stall = Duration::from_secs(1800);
        env.limits.forge.change_policy.runner_wait = Duration::from_secs(14_400);
        let decision = decision(&forge, CONNECTOR, &env, 7, change::Cause::Stalled, None);
        assert_eq!(decision.end, account_hold(tasks::Hold::Stalled, words));
    }
}

#[test]
fn a_repairs_hold_names_the_used_and_allowed_repairs() {
    let (mut forge, mut env) = restored_change([]);
    // A lowered allowance can leave more repairs taken than allowed.
    for (used, allowed, words) in [
        (3, 3, b"its repairs are spent: 3 of 3 taken".as_slice()),
        (12, 10, b"its repairs are spent: 12 of 10 taken".as_slice()),
    ] {
        let mut row = change_row(None);
        let task = row.task;
        row.change.repairs = used;
        restore(&mut forge, &env, forge::Stored::Change(Box::new(row)));
        env.limits.forge.change_policy.repairs = allowed;
        let step = delegates::change_hold_step(&forge, CONNECTOR, &env, task, forge_change::Cause::Repairs, None);
        let StepEnd::HoldFrom { why: tasks::Hold::Procedure, .. } = &step.end else { panic!("{:?}", step.end) };
        assert_eq!(delegates::into_hold_account_words(step).as_ref(), words);
    }
}

#[test]
fn a_hold_past_questions_names_its_bound() {
    for (open, words) in [
        (&[][..], b"its questions are spent: 4 of 4 taken".as_slice()),
        (
            &[forge_change::Open {
                asker: 9,
                number: 12,
                line: b"Which behavior?".as_slice().into(),
                words: Box::new([]),
                person: None,
                stands: forge_change::Stands::Taken,
            }][..],
            b"its questions are spent: 4 of 4 taken; question 12 of task 9 waits; release it to pass the question up"
                .as_slice(),
        ),
    ] {
        let mut row = change_row(None);
        row.questions.taken = 4;
        row.questions.open = open.into();
        let (forge, env) = restored_change([forge::Stored::Change(Box::new(row))]);
        let decision = decision(&forge, CONNECTOR, &env, 7, forge_change::Cause::Questions, None);
        assert_eq!(decision.end, account_hold(tasks::Hold::Procedure, words));
    }
}

#[test]
fn every_change_hold_has_words_even_without_an_account() {
    use forge_change as change;
    let (mut forge, env) = restored_change([]);
    let authority = change::AuthorityHold {
        recovery: change::AuthorityRecovery { task: 7, spec: 1, hold: 1, tasks: 3 },
        lack: change::AuthorityLack::Tasks,
        had: 3,
        released: false,
    };
    for why in [
        change::Cause::Stalled,
        change::Cause::Runner,
        change::Cause::Repairs,
        change::Cause::Resolutions,
        change::Cause::Updates,
        change::Cause::BranchMoved,
        change::Cause::BranchMissing,
        change::Cause::PullClosed,
        change::Cause::Retargeted,
        change::Cause::Failed,
        change::Cause::Rejected,
        change::Cause::Authority(authority),
        change::Cause::Questions,
    ] {
        let mut row = change_row(Some(7));
        row.change.state = change::State::Held {
            was: Box::new(change::State::Repairing { requested: true, why: change::Repair::Gate(1) }),
            hold: change::Hold::new(why, Wall::EPOCH),
        };
        row.producer_failure = Some(Box::new([]));
        row.effect = change::EffectResult::Failed;
        row.effect_account = Some(forge::EffectAccount { entry: 1, words: Box::new([]) });
        restore(&mut forge, &env, forge::Stored::Change(Box::new(row)));
        let step = decision(&forge, CONNECTOR, &env, 7, why, None);
        let StepEnd::HoldFrom { source, .. } = step.end else { panic!("wordless hold: {why:?}") };
        let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("hold account: {why:?}") };
        assert!(!words.is_empty(), "empty hold: {why:?}");
    }
}

#[test]
fn a_runner_hold_uses_its_own_account() {
    use forge_change as change;
    const TASK: u64 = 7;
    const HEAD: [u8; 32] = [3; 32];
    const WORDS: &[u8] =
        b"CI's runner failed at 030303030303: job 1 of check build: set-up failed; the change wasn't judged.";
    let (mut forge, env) = restored_change([]);
    let mut row = change_row(Some(TASK));
    row.change.state = change::State::Held {
        was: Box::new(change::State::Checking { head: HEAD }),
        hold: change::Hold::new(change::Cause::Runner, Wall::EPOCH),
    };
    row.runner_ci = Some(forge::RunnerCi::Held { words: WORDS.into() });
    restore(&mut forge, &env, forge::Stored::Change(Box::new(row)));
    let step = decision(&forge, CONNECTOR, &env, TASK, change::Cause::Runner, None);
    let StepEnd::HoldFrom { why: tasks::Hold::Procedure, source } = step.end else { panic!("runner hold account") };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("hold account") };
    assert_eq!(words.as_ref(), WORDS);
}

#[test]
fn cancelled_resolutions_and_merge_jobs_keep_bounded_procedure_accounts() {
    let long = "é".repeat(256);
    for (kind, name) in [
        (forge_change::Delegate::Resolve { base: SHA1 }, "resolution"),
        (forge_change::Delegate::Merge { base: SHA1, from: Some(SHA256) }, "merge job"),
    ] {
        for reason in [b"another approach".as_slice(), b"".as_slice(), long.as_bytes()] {
            let mut row = change_row(Some(42));
            row.change.state = forge_change::State::Held {
                was: Box::new(forge_change::State::Resolving { requested: true, base: SHA1 }),
                hold: forge_change::Hold::new(forge_change::Cause::Failed, Wall::EPOCH),
            };
            row.delegate = Some((9, kind.clone()));
            let (mut forge, env) = restored_change([forge::Stored::Change(Box::new(row))]);
            let mut out = Queue::uncapped();
            forge::step(
                &mut forge,
                &env.with(env.limits.forge),
                forge::Event::DelegateResult {
                    ended_at: None,
                    task: 7,
                    child: 9,
                    status: forge_change::Status::Failed,
                    review_verdict: false,
                    no_change: false,
                    flake: false,
                    no_test: false,
                    failed: false,
                    lost: false,
                    cancelled: true,
                    words: reason.into(),
                },
                &mut out,
            );
            let decision = decision(&forge, CONNECTOR, &env, 7, forge_change::Cause::Failed, None);
            let StepEnd::HoldFrom { why: tasks::Hold::Procedure, source } = decision.end else {
                panic!("cancelled {name} needs a procedure hold with its account")
            };
            let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("delegate account") };
            let opening = skein_lib::bytes::concat(&[b"its ", name.as_bytes(), b", task 9, was cancelled"]);
            if reason.is_empty() {
                assert_eq!(words.as_ref(), opening.as_ref());
            } else if reason.len() < 512 {
                assert_eq!(words.as_ref(), skein_lib::bytes::concat(&[&opening, b": ", reason]).as_ref());
            } else {
                assert!(words.starts_with(&skein_lib::bytes::concat(&[&opening, ": é".as_bytes()])));
                assert!(words.ends_with(b"..."));
                assert!(words.len() <= usize::try_from(tasks::HOLD_ACCOUNT_BYTES).unwrap());
                assert!(skein_lib::bytes::is_utf8(words));
            }
        }
    }
}

#[test]
fn releasing_a_rejection_again_keeps_its_original_account_behind_one_replay_line() {
    use forge_change as change;
    const HEAD: [u8; 32] = [0xab; 32];
    const ORIGINAL: &[u8] =
        b"a person rejected its required gate; resolve the rejection before releasing; change was gating";
    const REPLAY: &[u8] = b"not measured again: its rejection at abababababab stands; it goes on once the person answers their gate again.\n\n";
    let mut row = change_row(Some(7));
    row.change.state = change::State::Held {
        was: Box::new(change::State::Gating { head: HEAD, asked: Box::new([]) }),
        hold: change::Hold::new(change::Cause::Rejected, Wall::EPOCH),
    };
    let (forge, env) = restored_change([forge::Stored::Change(Box::new(row))]);
    let replay = change::Replay::Rejected { head: HEAD };
    let expected = skein_lib::bytes::concat(&[REPLAY, ORIGINAL]);
    // The first hold, then each release's replay of what the last one kept.
    let first = delegates::compose_hold_account(&forge, CONNECTOR, &env, 7, change::Cause::Rejected, None, None, false);
    assert_eq!(first.end, account_hold(tasks::Hold::EffectFailed, ORIGINAL));
    let mut kept: Box<[u8]> = ORIGINAL.into();
    for release in 1_u32..=3_u32 {
        let step = delegates::compose_hold_account(
            &forge,
            CONNECTOR,
            &env,
            7,
            change::Cause::Rejected,
            None,
            Some((replay, &kept)),
            false,
        );
        let account = step.end.clone();
        assert_eq!(account, account_hold(tasks::Hold::EffectFailed, &expected), "release {release}");
        kept = delegates::into_hold_account_words(step);
    }
}
