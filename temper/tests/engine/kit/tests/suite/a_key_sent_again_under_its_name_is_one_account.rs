//! A key's answer lost on its way is asked again under the same name: the engine answers as it did and the
//! person has the one account. A port of the client world's `a_lost_key_answer_replays_under_the_same_name_
//! without_a_second_account` and `a_lost_tools_key_answer_recovers_one_account`; the page's and the tools'
//! parts of them are `temper-client-domain`'s `a_same_name_key_retry_preserves_the_original_request` and
//! `temper-client-tools`' `a_lost_replacement_prints_its_recoverable_name`.
use temper_engine_kit::{SourceKind, deploy};

const PROVIDER: u32 = 1;

#[test]
fn a_key_sent_again_under_its_name_is_one_account() {
    let mut d = deploy();
    let pat = d.sign_in_person("pat");
    assert_eq!(d.accounts_of(pat), []);
    let first = d.add_key(pat, 41, PROVIDER, None).expect("the key is kept");
    let again = d.add_key(pat, 41, PROVIDER, None).expect("the same name answers as before");
    assert_eq!(again, first, "the replay is the first answer");
    let kept = d.accounts_of(pat);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].sources.len(), 1, "{kept:?}");
    assert_eq!((kept[0].sources[0].number, kept[0].sources[0].kind), (first, SourceKind::Key));
    // Another name is another key, and it joins no account unless it says so.
    d.add_key(pat, 42, PROVIDER, None).expect("a second key is kept");
    assert_eq!(d.accounts_of(pat).len(), 2);
}
