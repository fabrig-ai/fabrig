//! A person stops a task's run: the task is held where they placed it, and their release lets its work go on.
//!
//! A port of `root_routes.rs`'s `a_person_stops_a_run_and_releases_it`. The port drops the hold's revision and
//! the cancel the worker was sent: it reads the hold, and the change landing after the release.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_person_stops_a_run_and_releases_it() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Wait);
    d.run_until_quiet();
    let [producer] = d.children(change)[..] else { panic!("one producer") };
    d.stop(producer, "Parking the task");
    d.worker_stops(producer);
    assert!(d.task(producer).hold.is_some(), "the producer is held: {:?}", d.task(producer).phase);
    assert!(!d.task(change).done);
    d.release(producer);
    d.run_until_quiet();
    assert!(d.task(producer).hold.is_none(), "the release lifted the hold");
    assert!(d.task(change).done, "the change went on and landed: {:?}", d.task(change).result);
}
