//! A delegate's report ends it and is what its owner hears; the owner's, in turn, is what the work's director
//! hears, and the director's ends the work.
use temper_engine_kit::{Act, Ask, DIRECTED, Heard, Who, deploy};

#[test]
fn reports_climb_the_directed_tree_to_its_director() {
    let mut d = deploy();
    d.add_directing_ways();
    let director = d.work(&DIRECTED, Ask::words("Direct the work"));
    let call = d.delegates_onward(director, "owner", &["Own the scope"], 1);
    d.next(Who::Task(director), Act::Call(vec![call]));
    d.run_until("the director has an owner", |d| !d.children(director).is_empty());
    let [owner] = d.children(director)[..] else { panic!("one owner") };
    let call = d.delegates(owner, "report", &["Implement it"], &[]);
    d.next(Who::Task(owner), Act::Call(vec![call]));
    d.run_until_quiet();
    let [implementer] = d.children(owner)[..] else { panic!("one implementer") };
    for task in [implementer, owner, director] {
        let view = d.task(task);
        assert!(view.done, "task {task} ended with a report: {:?}", view.phase);
        assert!(view.result.is_some_and(|words| !words.is_empty()), "its report has words");
    }
    assert_eq!(d.heard(owner), [Heard::Result(implementer)], "the owner hears its delegate's report");
    assert_eq!(d.heard(director), [Heard::Result(owner)], "the director hears its owner's, and not the delegate's");
}
