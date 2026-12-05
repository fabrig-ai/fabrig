use crate::{NameRule, name_rule, same_name};

#[test]
fn project_names_take_only_their_shape_in_rule_order() {
    let at = "a".repeat(32);
    let past = "a".repeat(33);
    for (name, rule) in [
        (at.as_str(), None),
        (past.as_str(), Some(NameRule::Long)),
        ("", Some(NameRule::Empty)),
        ("Ta\u{7}lly", Some(NameRule::Control)),
        (" Tally", Some(NameRule::Space)),
        ("Tally\u{a0}", Some(NameRule::Space)),
        (" \u{7}", Some(NameRule::Control)),
        ("a b", Some(NameRule::Character)),
        ("a/b", Some(NameRule::Character)),
        ("café", Some(NameRule::Character)),
        (".x", Some(NameRule::Character)),
        ("x-", Some(NameRule::Character)),
        ("-", Some(NameRule::Character)),
        ("12", Some(NameRule::Digits)),
        ("a.b-c_d", None),
        ("fabrig", None),
        ("x", None),
        ("2x", None),
    ] {
        assert_eq!(name_rule(name, &[]), rule, "{name:?}");
    }
}

#[test]
fn project_names_judge_reserved_words_after_shape_and_in_any_ascii_case() {
    let reserved = &["home", "12", "a/b"];
    for (name, rule) in [
        ("home", Some(NameRule::Reserved)),
        ("HOME", Some(NameRule::Reserved)),
        ("homes", None),
        ("12", Some(NameRule::Digits)),
        ("a/b", Some(NameRule::Character)),
    ] {
        assert_eq!(name_rule(name, reserved), rule, "{name:?}");
    }
    assert_eq!(name_rule("Home", &[]), None);
}

#[test]
fn project_names_compare_by_simple_case_folding() {
    for (a, b, same) in [
        ("Tally", "tally", true),
        ("ß", "ẞ", true),
        ("Σ", "σ", true),
        ("Σ", "ς", true),
        ("σ", "ς", true),
        ("\u{212a}", "k", true),
        ("ſ", "s", true),
        ("Tally", "Tallies", false),
        ("a", "á", false),
        ("ß", "ss", false),
    ] {
        assert_eq!(same_name(a, b), same, "{a:?} / {b:?}");
        assert_eq!(same_name(b, a), same, "{b:?} / {a:?}");
    }
}
