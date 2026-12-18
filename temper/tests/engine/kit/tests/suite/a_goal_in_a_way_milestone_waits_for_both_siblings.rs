//! A goal that follows two siblings in a project's own milestone way has no run until both have ended.
//! A port of `ways.rs`'s `a_goal_in_a_way_milestone_waits_for_both_siblings`.
//!
//! The port drops the budgets of each task, the order the siblings' runs were handed out in and the dependency
//! rows (`dependencies`, `waiting_on`). The way is the project's own copy of the stock milestone, named `gather`.
//! The first sibling waits for a change of its own that asks its person a question, so that the second ends
//! before it. It keeps what a person sees: the last goal has no run while a sibling is open, it runs once both
//! are done, and every file is in main.
use temper_engine_kit::{Act, Ask, D, Way, Who, deploy};

const GOAL: &[u8] = b"+++\nsettings = 'goal'\n+++\nPlan the examples and delegate the updates.\n";

fn file(d: &D, path: &str) -> Option<Box<[u8]>> {
    d.file(b"main", path.as_bytes())
}

#[test]
fn a_goal_in_a_way_milestone_waits_for_both_siblings() {
    let mut d = deploy();
    let gather = temper_engine_domain_world::starting::words_documents_way(b"milestone");
    let change = temper_engine_domain_world::starting::words_documents_way(b"change");
    d.add_way(&[
        (b".temper/ways.toml", b"offer = ['gather', 'change']\ndefault = 'gather'\n"),
        (b".temper/ways/change.toml", change.as_bytes()),
        (b".temper/ways/gather.toml", gather.as_bytes()),
        (b".temper/charters/goal.md", GOAL),
        (b".temper/charters/implementer.md", b"+++\nsettings = 'implementer'\n+++\nBuild what is asked.\n"),
        (b".temper/charters/reviewer.md", b"+++\nsettings = 'reviewer'\n+++\nReview what is built.\n"),
    ]);
    let milestone = d.work(&Way::project("gather"), Ask::words("Polish the examples"));
    let gate = d.work(&Way::project("change"), Ask::words("Decide the style").file("style.md", "plain"));
    d.next(Who::Task(gate), Act::Ask("Which style?"));
    let polish = |words: &'static str, path: &'static str| Ask::words(words).file(path, "polished").into(milestone);
    let first = d.work(&Way::project("gather"), polish("Polish the first example", "first.md").after(&[gate]));
    let second = d.work(&Way::project("gather"), polish("Polish the second example", "second.md"));
    let both = d.work(&Way::project("gather"), polish("Review both examples", "both.md").after(&[second, first]));
    d.run_until_quiet();
    assert!(d.task(second).done, "the second sibling ended: {:?}", d.task(second).result);
    assert!(!d.task(first).done && d.runs(first) == 0, "the first sibling waits for its change");
    assert_eq!(d.runs(both), 0, "the last goal waits while one sibling is open");
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    d.answer(need, "Plain");
    d.run_until_quiet();
    assert!(d.task(first).done && d.task(both).done, "both ended: {:?}", d.task(both).result);
    for path in ["first.md", "second.md", "both.md"] {
        assert_eq!(file(&d, path).as_deref(), Some(b"polished".as_slice()), "{path} is in main");
    }
}
