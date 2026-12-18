//! A chat closed while its run is going asks the run to finish; the grace runs out, the run is stopped and the
//! chat ends.
//!
//! Carries the world's `chat::a_prepared_close_expires_through_the_fronts_clock`.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Duration, Who, deploy};

const GRACE: Duration = Duration::from_secs(5);

#[test]
fn a_chat_closed_with_grace_ends_when_the_grace_runs_out() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("A chat to close"));
    d.next(Who::Task(chat), Act::Wait);
    d.tell(chat, "Still going");
    d.run_until_quiet();
    d.close_chat_within(chat, GRACE);
    d.run_until_quiet();
    assert!(!matches!(d.task(chat).phase, PhaseLine::Ended), "the grace has not run out: {:?}", d.task(chat).phase);
    d.pass(GRACE);
    d.worker_stops(chat);
    assert!(matches!(d.task(chat).phase, PhaseLine::Ended), "the grace ended live work: {:?}", d.task(chat).phase);
}
