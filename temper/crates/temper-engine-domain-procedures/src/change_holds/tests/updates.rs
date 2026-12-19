//! An updates hold is told by the account of the last update the forge lost, or by its spent allowance.
use super::*;
use forge_change as change;

fn account(entry: Option<u64>, words: &[u8]) -> StepEnd {
    StepEnd::HoldFrom {
        why: tasks::Hold::Procedure,
        source: Box::new(tasks::HoldSource::Account { connector: CONNECTOR, entry, words: words.into() }),
    }
}

#[test]
fn an_updates_hold_names_the_last_lost_writes_account_or_the_spent_allowance() {
    const LOST: &[u8] = b"update pull request: forge timed out; resource org/repo #1";
    const SPENT: &[u8] = b"its branch update allowance is spent; update the branch or amend the allowance; change was updating; 3 of 3 taken; resolve this reason, then task release 7 --hold 1; or task cancel 7 REASON";
    let lost = Some(forge::EffectAccount { entry: 9, words: LOST.into() });
    for (lost, expected) in [(lost, account(Some(9), LOST)), (None, account(None, SPENT))] {
        let mut row = change_row(None);
        row.change.updates = 3;
        row.change.state = change::State::Held {
            was: Box::new(change::State::Updating { from: SHA1, base: SHA256, ready_since: Wall::EPOCH }),
            hold: change::Hold::new(change::Cause::Updates, Wall::EPOCH),
        };
        row.effect_account = lost.clone();
        let (forge, mut env) = restored_change([forge::Stored::Change(Box::new(row))]);
        env.limits.forge.change_policy.updates = 3;
        let decision = decision(&forge, CONNECTOR, &env, 7, change::Cause::Updates, None);
        assert_eq!(decision.end, expected, "last lost write: {lost:?}");
    }
}
