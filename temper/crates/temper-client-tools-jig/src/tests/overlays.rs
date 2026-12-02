use crate::jig::settings_file::without_overlay;

#[test]
fn jig_and_charter_set_recover_the_same_base_words() {
    for (instructions, added, base) in [
        (b"base".as_slice(), b"".as_slice(), Some(b"base".as_slice())),
        (b"added", b"added", Some(b"")),
        (b"base\n\nadded", b"added", Some(b"base")),
        (b"base\nadded", b"added", None),
        (b"\n\nadded", b"added", None),
    ] {
        let expected = match base {
            Some(words) => Some((words, [].as_slice())),
            None => None,
        };
        assert_eq!(
            without_overlay(instructions, &[], added, &[]),
            expected,
            "instructions {instructions:?}, overlay {added:?}"
        );
        assert_eq!(
            temper_charter_set::without_overlay(instructions, added),
            base,
            "instructions {instructions:?}, overlay {added:?}"
        );
    }
}
