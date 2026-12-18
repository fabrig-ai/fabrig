//! When a GitHub forge's git-token entries make a new credential generation, and its value's validity.
use crate::forge::tokens::{Entry, Tokens, account};
use crate::settings::{Author, Identity};
use crate::values::Identities;
use alloc::boxed::Box;
use skein_lib::{Duration, List, Map, Secret, Wall};

const FORGE: u16 = 1;

fn tokens() -> Tokens {
    let mut tokens = Tokens { forges: Map::with_capacity(1) };
    let identity = Identity {
        number: 1,
        forge: FORGE,
        token: Secret::new(Box::from(b"unused".as_slice())),
        login: Box::from(b"x-access-token".as_slice()),
        author: Author { name: Box::from(b"bot".as_slice()), email: Box::from(b"bot@forge.example".as_slice()) },
    };
    tokens.keep(&identity, 8);
    tokens
}
fn entry(account: u64, login: &[u8], token: &[u8], expires: u64) -> Entry {
    Entry { account, login: login.into(), token: Secret::new(token.into()), expires: Wall::from_nanos(expires) }
}
fn held(tokens: &Tokens) -> List<u64> {
    let fold = tokens.forges.get(&FORGE).unwrap().fold();
    let mut accounts = List::with_capacity(fold.entries.len());
    for entry in &fold.entries {
        accounts.push(entry.account).unwrap();
    }
    accounts
}

#[test]
fn a_change_without_an_entry_makes_no_generation() {
    let mut tokens = tokens();
    assert!(tokens.connected(FORGE));
    assert!(!tokens.removed(FORGE, 11));
    assert!(!tokens.accepted(FORGE, &[]));
    assert!(!tokens.accepted(FORGE, &[11, 22]));
    assert!(!tokens.removed(FORGE, 99) && !tokens.token(2, 11, entry(1, b"a", b"t", 1)), "an unknown forge too");
}
#[test]
fn a_duplicate_token_makes_no_generation() {
    let mut tokens = tokens();
    assert!(!tokens.token(FORGE, 11, entry(111, b"owner", b"same", 100)), "not announced yet");
    assert!(tokens.connected(FORGE));
    assert!(!tokens.token(FORGE, 11, entry(111, b"owner", b"same", 100)));
    assert!(tokens.token(FORGE, 11, entry(111, b"owner", b"same", 101)), "a changed expiry is a change");
}
#[test]
fn each_change_after_connected_makes_the_next_generation() {
    let mut tokens = tokens();
    for id in [11, 22, 33] {
        tokens.token(FORGE, id, entry(id, b"owner", b"original", 100));
    }
    assert!(tokens.connected(FORGE));
    assert!(!tokens.connected(FORGE), "only the first connected announces");
    assert!(tokens.token(FORGE, 11, entry(111, b"renewed", b"renewal", 200)));
    assert_eq!(held(&tokens).as_slice(), [111, 22, 33]);
    assert!(tokens.token(FORGE, 44, entry(44, b"new", b"added", 200)));
    assert_eq!(held(&tokens).as_slice(), [111, 22, 33, 44]);
    assert!(tokens.removed(FORGE, 11));
    assert!(tokens.removed(FORGE, 22));
    assert_eq!(held(&tokens).as_slice(), [33, 44]);
    assert!(tokens.accepted(FORGE, &[33]), "installations no longer accepted are pruned");
    assert_eq!(held(&tokens).as_slice(), [33]);
    assert!(!tokens.accepted(FORGE, &[33, 55]));
}
#[test]
fn tokens_before_the_first_connected_are_announced_together_at_it() {
    let mut tokens = tokens();
    assert!(!tokens.token(FORGE, 22, entry(222, b"second", b"token-two", 200)));
    assert!(!tokens.token(FORGE, 11, entry(111, b"first", b"token-one", 100)));
    assert!(!tokens.removed(FORGE, 99));
    assert!(!tokens.removed(FORGE, 22), "an entry removed before Connected is not announced");
    tokens.token(FORGE, 22, entry(222, b"second", b"token-two", 200));
    assert_eq!(account(&tokens, FORGE, b"first"), None, "nothing made before the announcement");
    assert!(tokens.connected(FORGE));
    let fold = tokens.forges.get_mut(&FORGE).unwrap().announce();
    assert_eq!(fold.entries.get(1).unwrap().account, 222);
    assert_eq!(fold.entries.len(), 2);
    assert_eq!(fold.entries.get(0).unwrap().account, 111);
    assert_eq!(fold.entries.get(0).unwrap().token.expose(), b"token-one");
    assert_eq!(account(&tokens, FORGE, b"FIRST"), Some(111));
    assert_eq!(account(&tokens, FORGE, b"second"), Some(222));
}
#[test]
fn a_stopped_forge_withdraws_all_its_entries_in_one_generation() {
    let mut tokens = tokens();
    tokens.token(FORGE, 11, entry(111, b"first", b"one", 100));
    tokens.token(FORGE, 22, entry(222, b"second", b"two", 100));
    assert!(tokens.connected(FORGE));
    tokens.forges.get_mut(&FORGE).unwrap().announce();
    assert!(tokens.accepted(FORGE, &[]));
    let state = tokens.forges.get_mut(&FORGE).unwrap();
    let fold = state.announce();
    assert!(fold.entries.is_empty());
    assert_eq!(account(&tokens, FORGE, b"first"), None);
    assert!(!tokens.connected(FORGE), "a later connected restores nothing");
    assert!(tokens.token(FORGE, 11, entry(111, b"first", b"fresh", 200)));
}
#[test]
fn the_values_validity_is_its_earliest_expiry() {
    let mut tokens = tokens();
    let state = tokens.forges.get_mut(&FORGE).unwrap();
    assert_eq!(state.fold().valid(Wall::from_nanos(5)), Duration::from_nanos(u64::MAX), "no entry, no bound");
    tokens.token(FORGE, 11, entry(111, b"early", b"early-token", 100));
    tokens.token(FORGE, 22, entry(222, b"late", b"late-token", 200));
    let fold = tokens.forges.get(&FORGE).unwrap().fold();
    assert_eq!(fold.expires, Some(Wall::from_nanos(100)));
    assert_eq!(fold.valid(Wall::from_nanos(99)), Duration::from_nanos(1));
    assert_eq!(fold.valid(Wall::from_nanos(100)), Duration::ZERO);
    assert_eq!(fold.valid(Wall::from_nanos(101)), Duration::ZERO, "an expired entry is valid for no time");
    tokens.token(FORGE, 11, entry(111, b"early", b"renewed", 300));
    assert_eq!(tokens.forges.get(&FORGE).unwrap().fold().expires, Some(Wall::from_nanos(200)));
}
#[test]
fn the_value_server_answers_the_two_newest_generations() {
    let mut identities = Identities::with_capacity(1);
    let value = |bytes: &[u8]| Secret::new(Box::from(bytes));
    assert_eq!(identities.put(1, value(b"first")), 1);
    assert_eq!(identities.put(1, value(b"second")), 2);
    assert_eq!(identities.put(1, value(b"third")), 3);
    assert!(identities.get(1, 1).is_none());
    assert_eq!(identities.get(1, 2).unwrap().expose(), b"second");
    assert_eq!(identities.get(1, 3).unwrap().expose(), b"third");
    assert!(identities.get(1, 4).is_none() && identities.get(1, 0).is_none() && identities.get(2, 3).is_none());
}
