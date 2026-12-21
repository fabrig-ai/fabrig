//! Which committed limit revision takes effect now.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "ordinary focused tests build override lists and inspect diagnostic strings"
)]
use super::limit_settings::inputs;
use crate::startup::{self, LimitInputs, Resolved, Take};
use jig_domain_core::settings::Override;

const REMOTE: &[u8] = b"checkout.remote_timeout_ms";
const HOOK_CEILING: &[u8] = b"forge.hook_timeout_max_ms";
const COPY_CAP: &[u8] = b"forge.live_copies_per_person";
const RERUNS: &[u8] = b"checkout.rerun_processes";
const GOALS: &[u8] = b"live_goals";

fn item(name: &[u8], value: u64) -> Override {
    Override { name: name.into(), value, reason: b"measured room".as_slice().into() }
}
/// The figures a start with these temper overrides is in force at.
fn forced(inputs: &LimitInputs, temper: &[Override]) -> Resolved {
    startup::resolve_limits(inputs, &[], temper).unwrap()
}
fn taking(inputs: &LimitInputs, in_force: &Resolved, taken: &[Override], durable: &[Override]) -> Option<Take> {
    startup::take(inputs, in_force, (&[], taken), (&[], durable), false)
}
fn lowered() -> [Override; 7] {
    [
        item(b"forge.client.entries", 8),
        item(b"forge.entries", 8),
        item(b"forge.holds", 2),
        item(b"forge.landing_members", 2),
        item(b"forge.landings", 1),
        item(b"forge.tasks", 2),
        item(b"transcript_memory", 1024),
    ]
}
fn with(list: &[Override], changes: &[Override]) -> Vec<Override> {
    let mut out: Vec<Override> = list.iter().filter(|o| !changes.iter().any(|c| c.name == o.name)).cloned().collect();
    out.extend(changes.iter().cloned());
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[test]
fn a_whole_raise_is_taken_with_its_lists() {
    let inputs = inputs();
    let start = lowered();
    let in_force = forced(&inputs, &start);
    let raised = with(
        &start,
        &[
            item(b"forge.client.entries", 16),
            item(b"forge.entries", 16),
            item(b"forge.holds", 4),
            item(HOOK_CEILING, 1_500),
            item(b"forge.tasks", 4),
            item(b"transcript_memory", 2048),
        ],
    );
    let took = taking(&inputs, &in_force, &start, &raised).unwrap();
    assert_eq!(took.temper_taken.as_ref(), raised.as_slice());
    assert!(took.jig_taken.is_empty());
    assert!(took.other, "a forge cap that applies at once moved");
    assert_eq!(took.next.root.forge.entries, 16);
    assert_eq!(took.next.root.forge.client.entries, 16);
    assert_eq!(took.next.root.forge.holds, 4);
    assert_eq!(took.next.root.forge.tasks, 4);
    assert_eq!(took.next.root.forge.hook_timeout_max_ms, 1_500);
    assert_eq!(took.next.root.transcript_memory, 2048);
}

#[test]
fn lowerings_and_mixed_revisions_wait_whole_for_the_next_start() {
    let inputs = inputs();
    let start = lowered();
    let in_force = forced(&inputs, &start);
    let issues = u64::from(in_force.temper.forge.issues);
    let mixed = with(
        &start,
        &[item(b"forge.client.entries", 16), item(b"forge.entries", 16), item(b"forge.issues", issues + 1)],
    );
    let lowering = with(&start, &[item(b"forge.entries", 4)]);
    for (name, durable) in [("lowering", lowering), ("mixed", mixed)] {
        let took = taking(&inputs, &in_force, &start, &durable).unwrap();
        assert_eq!(took.next.root, in_force.root, "{name}");
        assert_eq!(took.next.temper.forge.issues, in_force.temper.forge.issues, "{name}");
        assert_eq!(took.temper_taken.as_ref(), start.as_slice(), "{name}: the taken list stays whole");
        assert!(!took.other && !took.worker_live, "{name}");
        let waits = startup::resolve_limits(&inputs, &[], &durable).unwrap();
        assert_ne!(waits.root, in_force.root, "{name}: the next start does move");
    }
}

#[test]
fn durable_live_timeout_raises_and_lowers_whole() {
    let inputs = inputs();
    let mut in_force = forced(&inputs, &[]);
    assert_eq!(in_force.temper.checkout.remote_timeout.as_millis(), 180_000);
    let mut taken: Box<[Override]> = Box::new([]);
    for timeout in [600_000, 30_000] {
        let durable = [item(REMOTE, timeout)];
        let took = taking(&inputs, &in_force, &taken, &durable).unwrap();
        assert_eq!(took.next.temper.checkout.remote_timeout.as_millis(), timeout);
        assert_eq!(took.temper_taken.as_ref(), durable.as_slice());
        assert_eq!(took.next.root, in_force.root, "a live timeout is not a root figure");
        assert!(!took.other);
        (in_force, taken) = (took.next, took.temper_taken);
    }
}

#[test]
fn mixed_revisions_take_only_the_live_timeout() {
    let inputs = inputs();
    let mut in_force = forced(&inputs, &[]);
    let mut taken: Box<[Override]> = Box::new([]);
    for timeout in [600_000, 30_000] {
        let live = [item(REMOTE, timeout)];
        let durable = [live[0].clone(), item(GOALS, 60)];
        let took = taking(&inputs, &in_force, &taken, &durable).unwrap();
        assert_eq!(took.temper_taken.as_ref(), live.as_slice(), "the taken list replaces only the live override");
        let checked = startup::resolve_limits(&inputs, &[], &live).unwrap();
        assert_eq!(took.next.temper, checked.temper);
        assert_eq!(took.next.temper.live_goals, 40, "the other figure waits");
        assert_eq!(took.next.root, in_force.root);
        (in_force, taken) = (took.next, took.temper_taken);
    }
}

#[test]
fn an_invalid_live_mix_takes_nothing() {
    // The start holds checkout.message_bytes at least as high as the carrier payload.
    let inputs = inputs();
    let high = item(b"tool_payload", 110_000);
    let start = [high.clone()];
    let in_force = forced(&inputs, &start);
    let stock = forced(&inputs, &[]);
    let message = item(b"checkout.message_bytes", u64::from(stock.temper.checkout.message_bytes));
    assert!(message.value < high.value);
    let refusal = startup::resolve_limits(&inputs, &[], &[message.clone(), high]).unwrap_err();
    let line = startup::lines(&refusal);
    assert!(String::from_utf8_lossy(&line).contains("checkout.message_bytes"), "the live part alone does not resolve");
    let durable = [message, item(REMOTE, 600_000)];
    assert!(startup::resolve_limits(&inputs, &[], &durable).is_ok(), "the revision passes as a whole");
    assert!(taking(&inputs, &in_force, &start, &durable).is_none(), "neither live figure is taken");
}

#[test]
fn a_live_event_cap_keeps_the_opening_message_allowance_until_restart() {
    let inputs = inputs();
    let stock = forced(&inputs, &[]);
    let event = stock.jig.hub.event_bytes;
    let event_raise = item(b"hub.event_bytes", event + 1);
    let only_event = startup::resolve_limits(&inputs, ::core::slice::from_ref(&event_raise), &[]).unwrap();
    let task_message = stock.jig.core.tasks.message_bytes;
    assert!(u64::from(task_message) < only_event.jig.hub.event_bytes);
    assert_eq!(only_event.root.assignment.message_bytes, skein_lib::usize_of(task_message));

    let taken = [item(b"tasks.message_bytes", event + 2)];
    let in_force = startup::resolve_limits(&inputs, &taken, &[]).unwrap();
    let durable = [event_raise, item(b"tasks.message_bytes", event + 3)];
    let next = startup::take(&inputs, &in_force, (&taken, &[]), (&durable, &[]), false).unwrap();
    assert!(next.worker_live);
    assert_eq!(next.next.jig.hub.event_bytes, event + 1);
    assert_eq!(u64::from(next.next.jig.core.tasks.message_bytes), event + 2);
    let initial_message = usize::try_from(event).unwrap();
    assert_eq!(in_force.root.assignment.message_bytes, initial_message);
    assert_eq!(next.next.root.assignment.message_bytes, initial_message);

    let restarted = startup::resolve_limits(&inputs, &durable, &[]).unwrap();
    assert_eq!(restarted.root.assignment.message_bytes, initial_message + 1);
}

#[test]
fn limits_held_never_takes_a_raise() {
    let inputs = inputs();
    let start = lowered();
    let in_force = forced(&inputs, &start);
    let durable = with(&start, &[item(REMOTE, 600_000), item(b"transcript_memory", 2048)]);
    let took = startup::take(&inputs, &in_force, (&[], &start), (&[], &durable), false).unwrap();
    assert!(took.worker_live, "a live worker figure moved");
    assert!(startup::take(&inputs, &in_force, (&[], &start), (&[], &durable), true).is_none());
}

#[test]
fn durable_forge_caps_are_taken_in_both_directions() {
    let inputs = inputs();
    let stock = forced(&inputs, &[]).root;
    let mut in_force = forced(&inputs, &[]);
    let mut taken: Box<[Override]> = Box::new([]);
    for (name, value, hook_ms, copies) in [
        (HOOK_CEILING, 7_200_000, 7_200_000, 16),
        (HOOK_CEILING, 1_500, 1_500, 16),
        (COPY_CAP, 24, 3_600_000, 24),
        (COPY_CAP, 8, 3_600_000, 8),
    ] {
        let durable = [item(name, value)];
        let took = taking(&inputs, &in_force, &taken, &durable).unwrap();
        assert_eq!(took.temper_taken.as_ref(), durable.as_slice());
        assert!(!took.worker_live, "a forge cap alone is the engine's, no worker figure moved");
        let mut expected = stock;
        expected.forge.hook_timeout_max_ms = hook_ms;
        expected.forge.live_copies_per_person = copies;
        assert_eq!(took.next.root, expected);
        (in_force, taken) = (took.next, took.temper_taken);
    }
}

#[test]
fn a_mixed_revision_takes_only_the_roots_live_figures() {
    let inputs = inputs();
    let in_force = forced(&inputs, &[]);
    let live = [item(RERUNS, 3), item(HOOK_CEILING, 1_500), item(COPY_CAP, 8)];
    let durable = with(&live, &[item(GOALS, 60)]);
    let took = taking(&inputs, &in_force, &[], &durable).unwrap();
    let mut expected = in_force.root;
    expected.forge.hook_timeout_max_ms = 1_500;
    expected.forge.live_copies_per_person = 8;
    expected.rerun_processes = 3;
    expected.forge.rerun_processes = 3;
    assert_eq!(took.next.root, expected);
    assert_eq!(took.temper_taken.as_ref(), with(&live, &[]).as_slice());
    assert_eq!(took.next.temper.live_goals, 40);
}
