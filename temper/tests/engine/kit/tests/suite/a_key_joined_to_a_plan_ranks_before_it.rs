//! A key added to the account a plan made is one more source of that account, after the plan; ranked first, it
//! is the account's first. A port of the client world's `a_folded_account_rows_key_joins_that_account_and_is_
//! shown_there` and `a_limited_accounts_task_waits_until_its_key_is_moved_first`: the page's part of the first
//! is `temper-client-domain`'s `adding_a_joined_key_sends_its_value_once_privately`, and what a limited plan makes
//! a task wait for is jig's `a_preferred_account_waits_while_fresh_selection_can_continue`.
use temper_engine_kit::{SourceKind, deploy};

const PROVIDER: u32 = 1;

#[test]
fn a_key_joined_to_a_plan_ranks_before_it() {
    let mut d = deploy();
    let pat = d.sign_in_person("pat");
    let plan = d.sign_in_plan(pat, 41, PROVIDER);
    let account = d.accounts_of(pat)[0].number;
    let key = d.add_key(pat, 42, PROVIDER, Some(account)).expect("the key joins the account");
    let kept = d.accounts_of(pat);
    assert_eq!(kept.len(), 1, "one account, not two: {kept:?}");
    let order = |kept: &[temper_engine_kit::Kept]| -> Vec<_> {
        kept[0].sources.iter().map(|source| (source.number, source.kind)).collect()
    };
    assert_eq!(order(&kept), [(plan, SourceKind::SignIn), (key, SourceKind::Key)]);

    d.rank_source(pat, 43, account, key, 0).expect("the key is ranked first");
    assert_eq!(order(&d.accounts_of(pat)), [(key, SourceKind::Key), (plan, SourceKind::SignIn)]);
}
