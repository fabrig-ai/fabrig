//! A goal's landing pull is titled by the first line of the goal's words, kept as written, and by the forge's
//! default when that line is empty (the words then carry a draft, which the landing needs to be made).
//! A port of `goal_landing_title.rs`'s `a_goals_landing_is_titled_by_its_words_first_line` and
//! `an_empty_first_line_uses_the_handed_branch_default_title`.
//!
//! The port drops the landing task's retained parameters and branch, the closer's link, the question route, and
//! the bound's rows (`a_goals_landing_fits_its_title_only_when_opening_the_pull`): the first line's cut and the
//! title's fit are step tests (`a_first_line_ends_at_its_newline_or_its_carriage_return_and_keeps_its_spaces`,
//! `a_handed_branchs_title_is_fitted_to_the_bound_or_defaults_when_empty` and
//! `a_pull_opens_with_its_title_fitted_to_the_bound_or_the_default_when_empty`).
use temper_engine_kit::{Ask, GOAL, deploy};

#[test]
fn a_goals_landing_pull_is_titled_by_its_first_line() {
    for (words, title) in [
        ("Land the reference goal\nWhat it built: ...", "Land the reference goal"),
        ("Land the reference goal\r\nWhat it built: ...", "Land the reference goal"),
        ("  Land v1.2. Keep punctuation!  \nWhat it built: ...", "  Land v1.2. Keep punctuation!  "),
        ("Land the reference goal", "Land the reference goal"),
        ("\nWhat it built.\nDraft: test.md", "Update repository"),
        ("\r\nWhat it built.\nDraft: test.md", "Update repository"),
    ] {
        let mut d = deploy();
        let goal = d.work(&GOAL, Ask::words(words).file("first.md", "one"));
        d.run_until_quiet();
        assert!(d.task(goal).done, "the goal ended done: {:?}", d.task(goal).result);
        let pulls = d.pulls();
        let [pull] = pulls.as_slice() else { panic!("one pull: {pulls:?}") };
        assert_eq!(pull.base.as_ref(), b"main");
        assert_eq!(d.pull_title(pull.number).as_ref(), title.as_bytes(), "{words:?}");
    }
}
