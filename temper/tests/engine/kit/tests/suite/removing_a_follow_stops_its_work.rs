//! A follow whose task is cancelled stops, its change ended with it, until an accepted edit of the follow makes
//! its task anew; removing the follow takes its page away, and removing a live one cancels its task and its changes.
//! A port of `follow_changes.rs`'s `removing_and_cancelling_the_follow_stop_its_work_until_an_accepted_edit`.
//!
//! The port drops the retained row's absence after removal (the page shows no follow) and the thirteen hundred
//! ticks the original waited: the hour passes in fake time.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, CHANGE, Duration, FollowStart, deploy_following};

#[test]
fn removing_a_follow_stops_its_work() {
    let mut d = deploy_following();
    let owner = d.owner();
    d.offer_follow(owner, FollowStart::Owner, None);
    d.work(&CHANGE, Ask::words("First").file("src/a.c", "int x;\n"));
    d.run_until_quiet();
    let page = d.follow();
    let (task, change) = (page.task.expect("the follow's task"), page.queue[0].change.expect("its change"));
    d.cancel(task);
    d.run_until_quiet();
    let page = d.follow();
    assert!(page.stopped.is_some(), "the follow stopped");
    assert_eq!(page.task, Some(task), "its task is the one that was cancelled");
    assert_eq!(d.task(change).phase, PhaseLine::Ended, "its change ended with it");
    d.offer_follow(owner, FollowStart::Code, None);
    let page = d.follow();
    assert!(page.stopped.is_none() && page.task != Some(task), "the accepted edit made a task anew");
    d.pass(Duration::from_secs(3600));
    assert!(d.follow().stopped.is_none(), "the edited follow stays running");
    d.remove_follow();
    assert_eq!(d.follow().task, None, "the removed follow has no page");
    d.close();

    let mut d = deploy_following();
    let owner = d.owner();
    d.offer_follow(owner, FollowStart::Owner, None);
    d.work(&CHANGE, Ask::words("Live removal").file("src/a.c", "int x;\n"));
    d.run_until_quiet();
    let page = d.follow();
    let (task, change) = (page.task.expect("the follow's task"), page.queue[0].change.expect("its change"));
    d.remove_follow();
    for ended in [change, task] {
        let view = d.task(ended);
        assert!(view.phase == PhaseLine::Ended && !view.done, "task {ended} was cancelled: {view:?}");
    }
    d.close();
}
