//! Amendments reach live repairs (temper/docs/design/domain/forge/change/questions.md, 1).
use super::questions::{call, replies};
use super::*;
use jig_domain_core::test_access;
use temper_engine_domain_world::fixtures::task_amendment;

const TICKS: u32 = 200;
pub(super) const WORDS: &[u8] = b"Drop the originally requested file.";
const REASON: &[u8] = b"Drop the file";
const CONTEXT: &[u8] = b"\n\nThis change's current spec and rulings: task ";

pub(super) fn amend(world: &mut World, requester: &engine::Assignment, change: u64) {
    let revision = live_task(world, change).revisions.spec;
    call(
        world,
        requester,
        111,
        engine::Tool::Amend {
            keep_parameters: true,
            target: change,
            revision,
            amendment: task_amendment(Some(WORDS), None, REASON),
        },
    );
    assert!(
        matches!(world.answers.last(), Some(engine::CallAnswer::Amended { .. })),
        "{:?}; {:?}",
        world.answers,
        world.call_errors
    );
    for _ in 0..TICKS {
        tick_through_read_retry(world);
        if live_task(world, change).inbox.is_empty() && world.store.pending.is_empty() {
            return;
        }
        // The step's gather may have to wait for the next forge rate window.
        if world.root.quiescent()
            && world.events.is_empty()
            && world.pending.is_empty()
            && world.store.idle()
            && let Some(due) = world.root.next_deadline(&world.env)
        {
            world.advance_to(world.env.now.max(due));
        }
    }
    panic!("the change takes its amendment: {:?}", live_task(world, change));
}

pub(super) fn assert_amended(
    world: &World,
    change: u64,
    repair: u64,
    original: &tasks::Spec,
    revision: u64,
) -> tasks::Word {
    let amended = live_task(world, repair);
    assert_eq!(amended.revisions.spec, revision + 1);
    let at = original.words.windows(CONTEXT.len()).position(|part| part == CONTEXT).expect("original context");
    assert_eq!(&amended.spec.words[..at], &original.words[..at], "opening and failure lines stay as made");
    let mut expected = original.clone();
    expected.words.clone_from(&amended.spec.words);
    assert_eq!(amended.spec, expected, "only words change");
    let new_revision = live_task(world, change).revisions.spec;
    let words = core::str::from_utf8(&amended.spec.words).expect("repair spec");
    assert!(
        words.contains(&format!(
            "This change's current spec and rulings: task {change} at spec revision {new_revision}."
        )),
        "{words}"
    );
    assert!(words.contains(&format!("Amended to spec revision {new_revision}: Drop the file")), "{words}");
    assert!(
        words.ends_with(&format!("Its current spec, at revision {new_revision}:\n{}", String::from_utf8_lossy(WORDS))),
        "{words}"
    );
    assert_eq!(test_access::core(world.root.test_engine()).tasks.task(repair).expect("core repair").spec, amended.spec);
    let amendments: Vec<_> = replies(world, repair, change)
        .into_iter()
        .filter(|word| matches!(word.kind, tasks::MessageKind::Amendment { .. }))
        .collect();
    let [message] = amendments.as_slice() else { panic!("one amendment: {amendments:?}") };
    assert_eq!(message.kind, tasks::MessageKind::Amendment { revision: revision + 1 });
    let mut reason = format!(
        "Task {change}, your change, was amended to spec revision {new_revision}. Your spec's context now holds its current spec and rulings; work to them from here on. Its reason: Drop the file"
    );
    let bound = usize::try_from(world.env.limits.tasks.message_bytes).expect("message bound");
    if reason.len() > bound {
        reason.truncate(bound - "…".len());
        reason.push('…');
    }
    assert_eq!(message.words.as_ref(), reason.as_bytes());
    (*message).clone()
}

fn tick_through_read_retry(world: &mut World) {
    // When the change waits for queued reads, follow their deadline rather
    // than spending the helper's ticks short of it.
    if world.pending.is_empty()
        && world.events.is_empty()
        && world.store.pending.is_empty()
        && let Some(due) = world.root.next_deadline(&world.env)
    {
        world.advance_to(world.env.now.max(due));
    }
    world.tick();
}

pub(super) fn next_attempt(world: &mut World, repair: &engine::Assignment) -> engine::Assignment {
    for _ in 0..TICKS {
        tick_through_read_retry(world);
        if let Some(run) = world.assigned.iter().find(|run| run.task == repair.task && run.attempt > repair.attempt) {
            return run.clone();
        }
    }
    panic!("the amended repair resumes");
}

pub(super) fn assert_brief(world: &World, run: &engine::Assignment, message: &tasks::Word) {
    assert!(run.messages.contains(message), "the next attempt hears its amendment");
    assert!(
        task_brief(run).starts_with(&live_task(world, run.task).spec.words),
        "the next brief reads the amended spec"
    );
}
