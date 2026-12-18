//! Each simulated restart fault, including its ledger interval.
use skein_world::{domain::Verdict, faults::Struck};
use temper_faults::restarts::{OLDER_LAYOUT, UNIT_SIGNALLED};
use temper_one_process_world::{fixtures, restarts};

#[test]
fn a_unit_signal_interrupts_the_held_chat_and_reopens_the_same_disk() {
    let mut settings = fixtures::calm(fixtures::SEED);
    // Give some I/O a tick so a drain and cold opening cannot share the signal's instant; a late completion on
    // every one costs half again the run.
    settings.config.faults.latency = 10;
    settings.config.faults.latency_max = skein_lib::Duration::from_nanos(1);
    let outcome = restarts::unit_signalled(settings, 0);
    let signal = outcome.signal.expect("unit signalled");
    assert_eq!(signal.iteration, 0);
    assert!(signal.members.contains(&"service"));
    assert!(signal.members.contains(&"agent"), "the live agent gets its own signal");
    assert_eq!(signal.received.iter().filter(|&&name| name == "service").count(), 1);
    assert_eq!(
        signal.received.iter().filter(|&&name| name == "agent").count(),
        signal.members.iter().filter(|&&name| name == "agent").count(),
        "each live agent reads its own termination signal",
    );
    let [entry] = outcome.ledger.entries() else { panic!("one unit signal") };
    assert_eq!(entry.kind, UNIT_SIGNALLED);
    assert_eq!(entry.struck, Struck::default());
    let [first, reopened] = outcome.openings.as_slice() else { panic!("both starts opened") };
    assert!(*first <= signal.at);
    assert_eq!(entry.from, signal.at);
    assert_eq!(entry.until, Some(*reopened));
    assert!(*reopened > signal.at);
    let run = outcome.fresh.expect("fresh chat story");
    assert_eq!(run.verdict, Verdict::Passed);
    assert!(run.drained, "service and every program drained");
    assert_eq!(run.restarts, 1);
    assert_eq!(run.settings_revision, 2, "the hosted ctl change is retained");
    assert_eq!(run.claims_settled_at_restart, 0);
    let stopped = run.stopped.expect("held run at the signal");
    assert_eq!((stopped.interrupted, stopped.tries[1].lost), (1, 0), "interrupted, not lost");
    assert_eq!(stopped.tries[0], stopped.tries[1]);
    assert_eq!(stopped.saved[0], stopped.saved[1]);
    let next = stopped.next.expect("new attempt started");
    assert!(next > stopped.attempt, "the next start takes the run again");
    assert!(stopped.writers.iter().all(|&(attempt, lost)| attempt == next && !lost));
}

#[test]
fn an_older_layout_opens_and_serves_the_kept_person() {
    let directory = skein_scratch::paths::package().join("golden/dev");
    let outcome = restarts::older_layout(fixtures::calm(fixtures::SEED), &directory);
    assert!(outcome.signal.is_none());
    assert!(outcome.fresh.is_none());
    let [entry] = outcome.ledger.entries() else { panic!("one older-layout start") };
    assert_eq!(entry.kind, OLDER_LAYOUT);
    assert_eq!(entry.struck, Struck::default());
    assert_eq!(entry.from, skein_lib::Time::ZERO);
    let [opened] = outcome.openings.as_slice() else { panic!("one opening") };
    assert_eq!(entry.until, Some(*opened));
    // The engine may open the image start in the run's first instant, before its connectors catch up.
    assert!(*opened >= entry.from);
}
