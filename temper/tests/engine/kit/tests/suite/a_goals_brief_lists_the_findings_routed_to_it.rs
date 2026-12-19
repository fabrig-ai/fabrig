//! A goal's runs are told, in their brief, the findings routed to it that nobody has cleared or taken back: each
//! run reads the routes as they stand when it starts.
//!
//! A port of `work/copies/findings.rs`'s `a_goal_brief_lists_its_routed_findings_in_order`,
//! `a_goal_without_uncleared_routes_has_no_findings_section` and `a_fresh_run_reads_the_goals_current_routes`.
//! The port drops the seeded rows, the cleared and dropped states and the proof the lines name: the lines'
//! words, their order, what a cut leaves out and the section's absence are the forge step's, in
//! `tests/findings/brief.rs`. It keeps the words a goal's run is handed.
use temper_engine_kit::{Act, Ask, FindingCall, GOAL, Tool, Who, deploy_triaged};

const OPEN: &str =
    "Findings you fix: your goal lands only once each is claimed by a change it lands, or returned with why.\n";

fn sections(told: &[Box<[u8]>]) -> Vec<String> {
    let text: Vec<_> = told.iter().map(|words| String::from_utf8_lossy(words).into_owned()).collect();
    text.into_iter().filter(|words| words.starts_with("Findings you fix")).collect()
}

#[test]
fn a_goals_brief_lists_the_findings_routed_to_it() {
    let mut d = deploy_triaged();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.run_until("the goal's first run", |d| d.runs(goal) == 1);
    assert_eq!(sections(&d.told(Who::Task(goal))), Vec::<String>::new(), "no route, no findings section");
    d.file_finding("Checkout fails");
    d.file_finding("Search is slow");
    d.route_finding(1, goal);
    d.route_finding(2, goal);
    d.run_until_quiet();
    let told = sections(&d.told(Who::Task(goal)));
    let both = told.last().expect("a run the routes woke was briefed with them");
    assert!(both.starts_with(OPEN), "{both}");
    let first = both.find("Checkout fails").expect("the first finding is listed");
    let second = both.find("Search is slow").expect("the second finding is listed");
    assert!(first < second, "findings are listed in number order: {both}");
    d.next(
        Who::Charter("goal"),
        Act::Call(vec![Tool::Finding(FindingCall::Return { number: 1, why: "not this goal's".as_bytes().into() })]),
    );
    d.tell(goal, "Hand one back");
    d.run_until_quiet();
    d.tell(goal, "Look again");
    d.run_until_quiet();
    let told = sections(&d.told(Who::Task(goal)));
    let now = told.last().expect("a fresh run was briefed");
    assert!(
        now.contains("Search is slow") && !now.contains("Checkout fails"),
        "a fresh run reads the current routes: {now}"
    );
}
