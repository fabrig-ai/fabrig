//! What a closer's hold says of the steps it ended, and how many of its closes count against the project's bound,
//! read from the rows the closer retains.
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the expected words are built and compared as text"
)]

use super::super::{Domain, Limits, forge, forge_change};
use super::{change_start_fixture, restore_forge, task_change_row};
use skein_lib::Env;
use temper_engine_domain_forge_closer as c;
use temper_engine_domain_views::closer::{ended_count, hold_words};

const GOAL: u64 = 8;
const CLOSER: u64 = 40;
const REQUEST: &[u8] = br#"{"version":1,"goal":8,"changes":[{"task":9,"landed":true}]}"#;
const FRESH_REQUEST: &[u8] =
    br#"{"version":1,"goal":8,"changes":[{"task":9,"landed":true},{"task":12,"landed":true}]}"#;
const WINDOW: &str = "it holds none of the commits main's published counts cover";

fn row(task: u64, ending: forge::Ending) -> forge::ChangeRow {
    let mut row = task_change_row(task, None);
    row.ending = Some(ending);
    row
}

fn closer(closes: &[u64], superseded: &[u64], catch_ups: &[u64], landings: &[u64]) -> forge::CloserRow {
    forge::CloserRow {
        task: CLOSER,
        goal: GOAL,
        closer: c::Closer::new(),
        making: None,
        close_changes: closes.into(),
        catch_up_changes: catch_ups.into(),
        superseded: superseded.into(),
        landing_changes: landings.into(),
        relay: c::relay::Relay::new(),
        done: false,
    }
}

fn keep(domain: &mut Domain, env: &Env<Limits>, row: forge::ChangeRow) {
    restore_forge(domain, env, forge::Stored::Change(Box::new(row)));
}

fn facts(close_ended: u32, bound: u8) -> c::Facts {
    c::Facts {
        report: c::ReportRead::Read(c::ReportFields::empty()),
        goal_branch: true,
        acceptance: None,
        landing_acceptance: None,
        land_made: false,
        close_job: c::CloseJob::Declared,
        catch_up: None,
        pending: false,
        landed: Box::new([9]),
        landing: Some(c::LandingCheck::HeldBranch { head: [1; 32] }),
        child: c::Child::Ended { branch: false },
        landing_child: c::Child::Pending,
        released: false,
        close_ended,
        land_ended: 0,
        bound,
    }
}

#[test]
fn a_close_the_goals_new_work_superseded_does_not_count_against_the_attempt_bound() {
    // the closer's closes (the last one ended), those of them superseded, the bound, the count against it, what the
    // closer does next: a retry below the bound, a hold at it
    for (closes, superseded, bound, count, retries) in [
        (&[20, 21][..], &[20][..], 1, 1, false),
        (&[20, 21][..], &[][..], 1, 2, false),
        (&[20, 21, 22][..], &[20][..], 3, 2, true),
        (&[20, 21, 22][..], &[][..], 3, 3, false),
        (&[20, 21, 22][..], &[20, 21][..], 2, 1, true),
    ] {
        let (mut domain, env, _) = change_start_fixture();
        for task in closes {
            keep(&mut domain, &env, row(*task, forge::Ending::Cancelled));
        }
        let held = closer(closes, superseded, &[], &[]);
        let counted = ended_count(&domain.forge, &held, c::Step::Close);
        assert_eq!(counted, count, "closes {closes:?}, superseded {superseded:?}");
        let last = *closes.last().expect("a close");
        let mut state = c::Closer::new();
        state.closed = Some(Box::new([9]));
        state.running = Some(c::Running { step: c::Step::Close, change: last });
        let decision = c::step(&state, &facts(counted, bound)).decision;
        let expected = if retries {
            c::Decision::Make(c::Step::Close)
        } else {
            c::Decision::Hold(c::Hold::ClosingStep { step: c::Step::Close, change: last })
        };
        assert_eq!(decision, expected, "closes {closes:?}, superseded {superseded:?}, bound {bound}");
    }
}

#[test]
fn a_hold_names_the_step_it_ended_and_either_its_branch_or_the_attempts_against_the_bound() {
    const BOUND: u8 = 3;
    let (mut domain, env, context) = change_start_fixture();
    let mut repairing = row(30, forge::Ending::Cancelled);
    repairing.change.ended_held = Some(forge_change::Cause::Repairs);
    let mut stalled = row(31, forge::Ending::Cancelled);
    stalled.change.ended_held = Some(forge_change::Cause::Stalled);
    keep(&mut domain, &env, repairing);
    keep(&mut domain, &env, stalled);
    let failed = forge::Ending::Failed { line: b"status command exited 1\nsecond line".as_slice().into() };
    keep(&mut domain, &env, row(32, failed));
    keep(&mut domain, &env, row(20, forge::Ending::Cancelled));
    keep(&mut domain, &env, row(21, forge::Ending::Cancelled));
    let held = closer(&[20, 21], &[20], &[], &[30, 31, 32]);
    let words = |step, change| {
        let at_step = c::Hold::ClosingStep { step, change };
        String::from_utf8(hold_words(&context, &domain.forge, &env.limits.forge, &held, at_step, true, BOUND).into())
            .expect("hold words are text")
    };
    for (step, change, expected) in [
        (c::Step::Land, 30, "the landing T30 ended cancelled, held for its branch: repairs"),
        (
            c::Step::Land,
            31,
            "the landing T31 ended cancelled; attempts ended without landing: 3, the project's bound 3",
        ),
        (
            c::Step::Land,
            32,
            "the landing T32 ended failed: status command exited 1; attempts ended without landing: 3, the project's bound 3",
        ),
        (
            c::Step::Close,
            21,
            "the close step's change T21 ended cancelled; attempts ended without landing: 1, the project's bound 3",
        ),
    ] {
        assert_eq!(words(step, change), expected);
    }
}

#[test]
fn a_close_outdated_again_names_its_catch_up_only_when_that_catch_up_answered_this_request() {
    const COMMIT: [u8; 32] = [0xcd; 32];
    let at = forge_change::CloseAt {
        branch: [0x12; 32],
        landing: [0xab; 32],
        asked: true,
        refused: None,
        outdated: Some(forge_change::CloseOutdated::Window),
    };
    let found = "the close step's change T20 found the goal's branch at 121212121212";
    let update = "Catch the goal up from main with a change naming main's tip and release the closer, or release it to";
    // the request the outdated close asked, the request the closer caught up for, the catch-up's ending, the words
    for (request, caught_up, ending, expected) in [
        (
            REQUEST,
            Some([9]),
            forge::Ending::Landed,
            format!(
                "{found} outdated again, after its catch-up from main at cdcdcdcdcdcd, change T21, landed: {WINDOW}. {update} close again as it stands."
            ),
        ),
        (
            REQUEST,
            Some([9]),
            forge::Ending::NoChange,
            format!(
                "{found} outdated again, after its catch-up from main at cdcdcdcdcdcd, change T21, landed: {WINDOW}. {update} close again as it stands."
            ),
        ),
        (
            REQUEST,
            Some([9]),
            forge::Ending::Cancelled,
            format!(
                "{found} outdated: {WINDOW}; the closer can't catch it up from main: no catch-up was admitted. Merge main into the goal's branch and release the closer to close again."
            ),
        ),
    ] {
        let (mut domain, env, mut context) = change_start_fixture();
        let merge = jig_domain_tasks::AuthorityExecutor::Job(forge::MERGE_KIND);
        context.authority.delegation.kinds = Box::new([merge]);
        let mut close = row(20, forge::Ending::NoChange);
        close.close = Some(request.into());
        close.close_at = Some(at);
        let mut catch_up = row(21, ending.clone());
        catch_up.catch_up = Some(COMMIT);
        keep(&mut domain, &env, close);
        keep(&mut domain, &env, catch_up);
        let mut held = closer(&[20], &[], &[21], &[]);
        held.closer.caught_up = caught_up.map(|tasks| Box::from(tasks.as_slice()));
        let at_step = c::Hold::ClosingStep { step: c::Step::Close, change: 20 };
        let words = hold_words(&context, &domain.forge, &env.limits.forge, &held, at_step, true, 3);
        assert_eq!(String::from_utf8(words.into()).expect("text"), expected, "{ending:?}");
    }
    // A catch-up for another request than the outdated close's is not the one the hold names.
    let (mut domain, env, mut context) = change_start_fixture();
    context.authority.delegation.kinds = Box::new([jig_domain_tasks::AuthorityExecutor::Job(forge::MERGE_KIND)]);
    let mut close = row(20, forge::Ending::NoChange);
    close.close = Some(FRESH_REQUEST.into());
    close.close_at = Some(at);
    let mut catch_up = row(21, forge::Ending::Landed);
    catch_up.catch_up = Some(COMMIT);
    keep(&mut domain, &env, close);
    keep(&mut domain, &env, catch_up);
    let mut held = closer(&[20], &[], &[21], &[]);
    held.closer.caught_up = Some(Box::new([9]));
    let at_step = c::Hold::ClosingStep { step: c::Step::Close, change: 20 };
    let words = hold_words(&context, &domain.forge, &env.limits.forge, &held, at_step, true, 3);
    let words = String::from_utf8(words.into()).expect("text");
    assert!(words.contains("the closer can't catch it up from main: no catch-up was admitted"), "{words}");
}

#[test]
fn a_catch_up_that_ended_without_landing_names_it_and_the_close_that_found_the_goal_outdated() {
    let (mut domain, env, context) = change_start_fixture();
    let at = forge_change::CloseAt {
        branch: [0x12; 32],
        landing: [0xab; 32],
        asked: true,
        refused: None,
        outdated: Some(forge_change::CloseOutdated::Window),
    };
    let mut close = row(20, forge::Ending::NoChange);
    close.close = Some(REQUEST.into());
    close.close_at = Some(at);
    keep(&mut domain, &env, close);
    keep(&mut domain, &env, row(21, forge::Ending::Cancelled));
    let held = closer(&[20], &[], &[21], &[]);
    let at_step = c::Hold::ClosingStep { step: c::Step::CatchUp, change: 21 };
    let words = hold_words(&context, &domain.forge, &env.limits.forge, &held, at_step, true, 3);
    assert_eq!(
        String::from_utf8(words.into()).expect("text"),
        format!(
            "the catch-up from main at abababababab, change T21, ended cancelled, after the close step's change T20 found the goal's branch at 121212121212 outdated: {WINDOW}. Catch the goal up from main with a change naming main's tip and release the closer, or release it to catch up again."
        )
    );
}
