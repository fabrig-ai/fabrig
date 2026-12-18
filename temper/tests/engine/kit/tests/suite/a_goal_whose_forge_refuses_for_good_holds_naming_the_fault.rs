//! A goal whose forge refuses to open its landing pull for good holds the landing, naming the fault; a goal in
//! another repository ends untouched.
//! A port of `goal_closes/ends_goals.rs`'s `a_permanently_refused_forge_holds_with_words_naming_the_fault` and
//! `landing/ends_untouched.rs`'s `a_goal_in_another_repository_ends_untouched_by_a_permanent_refusal`.
//!
//! The port drops the worlds' end oracle (its bound, its wrong-words check and the stopped fault) and the second
//! repository's own library adoption: the other goal's repository is an adopted GitHub one. The refused goal
//! never ends: its landing's hold is the forge's words.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, D, GOAL, deploy};

/// The held task below the goal's changes and closer: the landing that could not be opened.
fn landing(d: &mut D, goal: u64) -> u64 {
    let kids = d.children(goal);
    let grandchildren: Vec<u64> = kids.into_iter().flat_map(|kid| d.children(kid)).collect();
    grandchildren.into_iter().find(|task| d.task(*task).hold.is_some()).expect("a held landing")
}

#[test]
fn a_goal_whose_forge_refuses_for_good_holds_naming_the_fault() {
    let mut d = deploy();
    d.refuse_pulls_at_home();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("refused.md", "one"));
    d.run_until_quiet();
    let landing = landing(&mut d, goal);
    let hold = d.task(landing).hold.expect("the landing is held");
    let words = String::from_utf8_lossy(&hold).to_lowercase();
    assert!(words.contains("open pull request") && words.contains("permission"), "the hold names the fault: {words}");
    assert!(!d.task(goal).done, "the goal waits on its landing");
    assert_eq!(d.file(b"main", b"refused.md"), None, "nothing landed");
    assert!(d.pulls().is_empty(), "no pull was opened");
}

#[test]
fn another_goals_work_in_another_repository_is_untouched_by_the_refusal() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    let installation = d.install(app, account, &[kit]);
    let forge = d.paste_app(app);
    d.accept(forge, installation);
    d.adopt(forge, "acme/kit");
    let project = d.adopted_project("acme/kit");
    d.refuse_pulls_at_home();
    let refused = d.work(&GOAL, Ask::words("Add a file").file("refused.md", "one"));
    let other = d.work(&GOAL, Ask::words("Add a library file").file("lib.md", "two").project(project));
    d.run_until_quiet();
    let view = d.task(other);
    assert!(matches!(view.phase, PhaseLine::Ended), "the other goal ended: {:?}", view.phase);
    assert!(view.done, "the other goal ended done: {:?}", view.result);
    assert_eq!(d.file_in("acme/kit", b"main", b"lib.md").as_deref(), Some(b"two".as_slice()));
    let landing = landing(&mut d, refused);
    assert!(d.task(landing).hold.is_some(), "the refused goal's landing is still held");
    assert!(!d.task(refused).done, "the refused goal did not end");
}
