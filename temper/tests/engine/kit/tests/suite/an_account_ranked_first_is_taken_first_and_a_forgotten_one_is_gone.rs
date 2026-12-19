//! A person's accounts keep the order they ranked them in; resuming a source that is not limited is refused
//! saying so; forgetting an account removes it. A port of the client world's `tools_rank_reaches_the_account_
//! holder`, `tools_retry_preserves_the_engines_not_limited_refusal` and `tools_forget_removes_the_account`; what
//! the tools send for each is `temper-client-tools`' `account_refusals_say_why_and_what_next`.
use temper_engine_kit::{AccountChange, deploy};

const PROVIDER: u32 = 1;

#[test]
fn an_account_ranked_first_is_taken_first_and_a_forgotten_one_is_gone() {
    let mut d = deploy();
    let pat = d.sign_in_person("pat");
    let first = d.add_key(pat, 41, PROVIDER, None).expect("the first key is kept");
    d.add_key(pat, 42, PROVIDER, None).expect("the second key is kept");
    let kept = d.accounts_of(pat).accounts;
    let numbers: Vec<u32> = kept.iter().map(|account| account.number).collect();
    assert_eq!(numbers.len(), 2, "{kept:?}");
    let (older, newer) = (numbers[0], numbers[1]);
    assert!(kept[0].sources.iter().any(|source| source.number == first), "the first key is the first account");

    // Ranked second, the older account comes after the newer.
    d.change_account(pat, 43, AccountChange::MoveAccount { account: older, place: 1 }).expect("the account is ranked");
    let ranked: Vec<u32> = d.accounts_of(pat).accounts.iter().map(|account| account.number).collect();
    assert_eq!(ranked, [newer, older]);

    // A key that has not reached its limit has nothing to resume.
    let refusal = d.change_account(pat, 44, AccountChange::Resume { source: first }).expect_err("nothing to resume");
    assert!(refusal.contains("NotOffered"), "{refusal}");

    d.change_account(pat, 45, AccountChange::Remove { account: older }).expect("the account is forgotten");
    let left: Vec<u32> = d.accounts_of(pat).accounts.iter().map(|account| account.number).collect();
    assert_eq!(left, [newer]);
}
