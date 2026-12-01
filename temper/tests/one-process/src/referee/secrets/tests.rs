use crate::{fixtures, referee::secrets};

#[test]
fn a_secret_in_a_root_fails_the_referee_naming_it() {
    let root = format!("root {:?}", fixtures::LLM_TOKEN);
    let store = secrets::StoreSearch::default();
    for (name, bytes, expected) in [
        ("formatted root", root.into_bytes(), Some("LLM access token")),
        ("binary frame", [b"\xff".as_slice(), fixtures::LLM_TOKEN, b"\x80"].concat(), Some("LLM access token")),
        ("interrupted token", [b"test-\xfftoken".as_slice()].concat(), None),
        ("diagnostic priority", [fixtures::API_TOKEN, b" ", fixtures::LLM_TOKEN].concat(), Some("LLM access token")),
    ] {
        assert_eq!(secrets::in_bytes(&bytes), expected, "{name}");
        assert_eq!(store.check(&bytes).err(), expected.map(|name| format!("{name} in store bytes")), "{name}");
    }
}
