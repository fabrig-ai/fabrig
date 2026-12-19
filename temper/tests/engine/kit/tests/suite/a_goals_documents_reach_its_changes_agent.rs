//! A goal's documents, its plan, reach its change's agent: the agent is told the version the goal saved when its
//! run started, hears each correction as news with the commits it moved between and its diff, and, unread, hears
//! the newer correction alone. The goal's own run is told none of it.
//!
//! A port of `work_documents.rs`'s `corrections_read_after_both_merge_into_the_newer_alone`. The port drops the
//! subscription rows, the cancelled change's untouched inbox and the run's pinned item: the producer waits, live,
//! and the story reads what it was told. The correction the agent reads between two is the world's
//! (`corrections_read_between_are_each_heard_and_wake_a_changes_agent_without_changing_its_snapshot`).
use temper_engine_kit::{Act, Ask, GOAL, Who, deploy};

const SNAPSHOT: &[u8] =
    b"Your goal's documents, its plan, are the read-only directory documents in your workspace, at ";
const NEWS: &[u8] = b"The goal's documents moved to ";

fn heard(d: &temper_engine_kit::D, who: Who, line: &[u8]) -> Vec<String> {
    let told = d.told(who);
    told.iter()
        .filter(|words| words.starts_with(line))
        .map(|words| String::from_utf8_lossy(words).into_owned())
        .collect()
}

#[test]
fn a_goals_documents_reach_its_changes_agent() {
    let mut d = deploy();
    d.next(Who::Charter("implementer"), Act::Wait);
    let goal = d.work(&GOAL, Ask::words("Build the contract").file("contract.rs", "code"));
    d.save_document(goal, "contracts.md", "One decision per change.\n");
    d.run_until_quiet();
    let snapshot = heard(&d, Who::Charter("implementer"), SNAPSHOT);
    let [snapshot] = snapshot.as_slice() else { panic!("the agent is told its snapshot once: {snapshot:?}") };
    assert!(snapshot.ends_with(" as the goal saved them when this run started; a correction reaches you as news."));
    assert_eq!(heard(&d, Who::Charter("implementer"), NEWS), Vec::<String>::new(), "no correction yet");

    d.save_document(goal, "contracts.md", "One review per change.\n");
    d.tell(goal, "Revise the plan");
    d.run_until_quiet();
    let news = heard(&d, Who::Charter("implementer"), NEWS);
    let [news] = news.as_slice() else { panic!("the agent hears the correction: {news:?}") };
    assert!(news.contains(": contracts.md changed. Your documents directory holds the commit its run started at;"));
    assert!(news.contains("-One decision per change.\n+One review per change.\n"), "its diff: {news}");
    assert_eq!(heard(&d, Who::Charter("implementer"), SNAPSHOT), std::slice::from_ref(snapshot), "its snapshot stays");

    d.save_document(goal, "contracts.md", "One owner per change.\n");
    d.tell(goal, "Revise the plan again");
    d.run_until_quiet();
    let news = heard(&d, Who::Charter("implementer"), NEWS);
    let [news] = news.as_slice() else { panic!("the unread corrections are one: {news:?}") };
    assert!(news.contains("-One review per change.\n+One owner per change.\n"), "the newer alone: {news}");
    assert_eq!(heard(&d, Who::Charter("implementer"), SNAPSHOT), std::slice::from_ref(snapshot), "its snapshot stays");
    assert_eq!(heard(&d, Who::Charter("goal"), NEWS), Vec::<String>::new(), "the goal is told none of it");
    assert_eq!(d.plan(goal), [("contracts.md".to_owned(), "One owner per change.\n".to_owned())]);
}
