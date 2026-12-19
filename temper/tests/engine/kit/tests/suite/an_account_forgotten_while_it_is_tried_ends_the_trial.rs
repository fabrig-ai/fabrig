//! A person who forgets the account they are trying ends the trial: its task closes, though its run has not
//! answered. A port of the domain world's `trials.rs` `removing_the_account_cancels_it`: the trial's
//! states and what each account's row keeps are `temper-engine-domain-trials`'.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{AccountChange, Act, Who, deploy};

#[test]
fn an_account_forgotten_while_it_is_tried_ends_the_trial() {
    let mut d = deploy();
    d.next(Who::Charter("trial"), Act::Wait);
    let trial = d.try_account();
    assert!(matches!(d.task(trial).phase, PhaseLine::Active(_)), "the trial is at work: {:?}", d.task(trial).phase);
    let owner = d.owner();
    let [account]: [_; 1] = d.accounts_of(owner).accounts.try_into().expect("the person's one account");
    d.change_account(owner, 90, AccountChange::Remove { account: account.number }).expect("the account is forgotten");
    d.run_until_quiet();
    let view = d.task(trial);
    assert!(matches!(view.phase, PhaseLine::Closing(_)) && !view.done, "the trial is closing, unanswered: {view:?}");
}
