//! A chat made to wait for two changes while its run is at work is kept by them once the run reports: it is not
//! run again until the second has landed, and the run it then gets is briefed with what it waited for. The
//! box's brief holds a dependency preview of 128 bytes: it names the first change and cuts the second's.
//!
//! A port of `kept_change.rs`'s `last_met_brief_names_both_results_and_the_added_dependency_history` and
//! `a_second_wait_added_while_parked_keeps_both_addition_times`, and of `root_routes/added_dependencies.rs`'s
//! `a_live_delegate_is_kept_until_both_added_dependencies_are_met`. The port drops the time each wait was added
//! at and who added it: those are the jig tasks world's
//! `additions_record_their_wall_and_maker_in_dependency_order_and_readdition_is_fresh`, and the kept run's
//! parking `a_live_run_finishes_done_as_parked_keeps_saved_state_and_names_its_dependencies`.
use temper_engine_kit::{Act, Ask, CHANGE, CHAT, Who, deploy};

#[test]
fn a_kept_run_goes_on_once_its_last_dependency_is_met() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Plan the store"));
    d.next(Who::Task(chat), Act::Wait);
    d.next(Who::Task(chat), Act::Rest);
    let first = d.work(&CHANGE, Ask::words("First").file("first.md", "one"));
    let second = d.work(&CHANGE, Ask::words("Second").file("second.md", "two"));
    d.next(Who::Task(first), Act::Wait);
    d.next(Who::Task(second), Act::Wait);
    d.run_until_quiet();
    d.try_depend(chat, &[first]).expect("the chat waits for the first");
    d.try_depend(chat, &[first, second]).expect("and for the second");
    d.report_run(chat);
    assert_eq!(d.runs(chat), 1, "the chat is kept: its report starts no run");
    d.resume(first);
    d.run_until_quiet();
    assert!(d.task(first).done, "the first change landed");
    assert_eq!(d.runs(chat), 1, "the chat still waits for the second");
    d.resume(second);
    d.run_until_quiet();
    assert!(d.runs(chat) > 1, "the last dependency met, the chat goes on");
    let brief: Vec<_> =
        d.told(Who::Task(chat)).iter().map(|words| String::from_utf8_lossy(words).into_owned()).collect();
    let brief = brief.join("\n");
    assert!(brief.contains(&format!("waited for task {first}")), "the brief names what it waited for: {brief}");
    assert!(brief.contains(&format!("task {first}: change")), "and the first result: {brief}");
}
