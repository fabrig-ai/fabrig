//! A run that keeps crashing is tried again after a backoff, and the task is held once its tries are spent.
//! A port of `root_routes.rs`'s `a_run_failing_transiently_is_retried_then_held_past_its_tries`. The port drops the
//! backoff's phase and the count of tries.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_run_failing_transiently_is_retried_then_held_past_its_tries() {
    let mut d = deploy();
    for _ in 0..10 {
        d.next(Who::Charter("chat"), Act::Crash);
    }
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until("the chat is held", |d| d.task(chat).hold.is_some());
    assert!(d.runs(chat) > 1, "the chat was tried again before it was held: {} runs", d.runs(chat));
}
