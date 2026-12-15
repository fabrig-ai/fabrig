//! The protocol layer this world plays for its scripted worker: the hub's
//! link records, engine tools called by name and their relayed answers
//! (jig's `domain/hosts/README.md`, 2, and `domain/hosts/hub.md`, 4). The engine world's protocol stand
//! decodes, renders and reads outcomes, as jig's worlds do.
use crate::{Temper, neighbours::StoryState, send, systems::REPOSITORY};
use jig_conformance::{Harness, referee as r};
use skein_fake_forge_domain::api as raw;
use skein_forge::api::Commit;
use skein_lib::Token;
use temper_engine_domain as engine;
use temper_engine_forge_world::translate;

/// The one scripted worker's channel.
pub const CHANNEL: u64 = 7;
/// A worker asks a call again when its answer has not come within this long.
const RETRY: u64 = 1_000_000_000;

/// A run's call of one engine tool, named `name`; the worker keeps it until
/// its answer is relayed down and asks it again after a busy answer or a
/// lost engine.
pub fn call(world: &mut Harness<Temper>, task: u64, attempt: u64, name: u64, body: engine::Call) {
    if matches!(body.tool, engine::Tool::Propose { .. }) {
        world.systems.state.observed.push(r::Observed::ProposeAsked { proposer: r::Source::Task(task) });
    }
    if let engine::Tool::Amend { target, revision, .. } = &body.tool {
        world.systems.state.observed.push(r::Observed::Named { task: *target, revision: r::Revision::Spec(*revision) });
    }
    let now = world.clock().now;
    world.systems.state.calls.insert(name, (task, attempt, body.clone()));
    world.systems.state.retries.insert(name, now + RETRY);
    let event = world.systems.state.protocol.call(Token::new(CHANNEL), task, attempt, name, body);
    send(world, event);
}

/// Deliver an edit on an existing branch after the engine admits the worker's lease.
pub(crate) fn push(
    world: &mut Harness<Temper>,
    run: &engine::Assignment,
    branch: &[u8],
    body: &[u8],
) -> Result<Commit, r::Violation> {
    let item = &run.workspace.repositories[0];
    assert_eq!(item.push.as_deref(), Some(branch));
    let expected = world.systems.forge.domain.branch(REPOSITORY, branch).expect("push destination");
    let commit = world.systems.forge.delivery_commit(expected, body);
    let mut asking = engine::wire::Asking {
        channel: Token::new(CHANNEL),
        run: Token::new(run.task),
        attempt: Token::new(run.attempt),
        number: 1,
    };
    let started = world.outcome().iterations;
    loop {
        let generation = world.systems.forge.generation;
        // The protocol stand supplies the decoded ask of this assigned run.
        send(
            world,
            engine::Event::Worker(engine::WorkerInput::Ask {
                asking,
                decoded: Some(Box::new(engine::wire::Ask::Admit {
                    goals: engine::wire::goals::Delivery::NotRead,
                    documents_parent: None,
                    claims: None,
                    documents: None,
                    tag: item.tag,
                    branch: branch.into(),
                    expected: Some(translate::commit(expected)),
                    commit: translate::commit(commit),
                    copy: Box::default(),
                    merge_base: None,
                    finish_hook: false,
                })),
            }),
        );
        world.drain_from(started)?;
        if let Some((answered, result)) = world.systems.state.push_reply.take() {
            assert_eq!(answered, asking, "push admission reply addresses this ask");
            result.map_err(|why| r::Violation { promise: r::Promise::Lost, why })?;
            break;
        }
        if world.systems.forge.generation == generation {
            return Err(r::Violation { promise: r::Promise::Lost, why: format!("no answer for push ask {asking:?}") });
        }
        // A cold cut can lose the answer. The worker still holds the commit and lease.
        asking.number += 1;
    }
    let op = raw::Op::Git(raw::Git::Push { branch: branch.into(), expected: Some(expected), commit });
    assert_eq!(world.systems.forge.external(world.clock(), op), raw::Answer::Pushed(raw::Pushed::Pushed));
    Ok(translate::commit(commit))
}

/// Only the released answer lets the scripted worker send the push to the forge.
pub(crate) fn push_answer(peers: &mut StoryState, asking: engine::wire::Asking, answer: &engine::wire::Answer) {
    let result = match answer {
        engine::wire::Answer::Admitted => Ok(()),
        engine::wire::Answer::Unadmitted { words } => {
            Err(format!("push {asking:?} was not admitted: {}", String::from_utf8_lossy(words)))
        }
        other => panic!("unexpected answer for push {asking:?}: {other:?}"),
    };
    assert!(peers.push_reply.replace((asking, result)).is_none(), "one answer per push ask");
}

/// The calls whose answers are overdue, asked again.
pub(crate) fn retried(peers: &mut StoryState, now: u64) -> Vec<engine::Event> {
    let due: Vec<_> = peers.retries.iter().filter_map(|(name, at)| (*at <= now).then_some(*name)).collect();
    let mut events = Vec::new();
    for name in due {
        peers.retries.insert(name, now + RETRY);
        if let Some((task, attempt, body)) = peers.calls.get(&name) {
            events.push(peers.protocol.call(Token::new(CHANNEL), *task, *attempt, name, body.clone()));
        }
    }
    events
}
