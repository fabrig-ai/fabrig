//! Shared adversarial actions bound to temper's forge and task vocabulary.
use super::{Config, Temper, send};
use jig_conformance::scenarios::{Action, Scenario, ScenarioApplication};
use jig_conformance::{
    Harness,
    referee::{Promise, Violation},
};
use jig_domain_core as core;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_forge::api;
use temper_engine_domain as engine;
use temper_engine_domain::{self as root};
use temper_engine_domain_forge as forge;
type World = Harness<Temper>;
const COMMITTED_CALLER: u8 = 47;
const NEW_DECISION_CALLER: u8 = 46;
mod conversations;
pub(crate) mod lifecycle;
pub(crate) mod queries;
mod revisions;
fn parent(world: &World) -> (u64, u64) {
    let a = &world.systems.state.assignments[0];
    (a.task, a.attempt)
}
fn message(world: &mut World, task: u64) {
    let attempt = world.systems.state.assignments.iter().rev().find(|a| a.task == task).expect("assigned host").attempt;
    world.peers.workers[0].message(task, attempt, 100, b"complete scripted work".as_slice().into());
}
fn check(holds: bool, why: &str) -> Result<(), Violation> {
    if holds { Ok(()) } else { Err(Violation { promise: Promise::Lost, why: why.into() }) }
}
fn check_lazy(holds: bool, why: impl FnOnce() -> String) -> Result<(), Violation> {
    if holds { Ok(()) } else { Err(Violation { promise: Promise::Lost, why: why() }) }
}
fn ci_repair(record: &root::Record) -> bool {
    let root::Record::Forge { row } = record else { return false };
    let forge::Stored::ChangeHot(change) = row.as_ref() else { return false };
    matches!(
        change.delegate,
        Some((_, temper_engine_domain_forge_change::Delegate::Repair(temper_engine_domain_forge_change::Repair::Ci)))
    )
}
pub(crate) fn ask(world: &mut World, key: u8, ask: jig_domain_people::PartyIntent) {
    let sign_in = world.systems.state.sign_in.expect("owner signed in");
    let name = 6_000 + u64::from(key);
    world.systems.state.ask_bodies.insert(name, (sign_in, [key; 16], ask.clone()));
    world.give(crate::neighbours::act(name, sign_in, [key; 16], ask));
}
fn authority(world: &World) -> tasks::Authority {
    let task = world.systems.state.assignments[0].task;
    match world.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)))) {
        Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) => row.authority.clone(),
        other => panic!("live parent {other:?}"),
    }
}
fn effect(world: &mut World, completion: u32, proposal: bool) {
    let assignment =
        if (completion == 1 || completion == 3) && world.systems.state.scenario == Some(Scenario::NarrowingPolicy) {
            world.systems.state.assignments.last().expect("new caller")
        } else {
            &world.systems.state.assignments[0]
        };
    let write = api::Write::Status {
        commit: world.systems.forge.head,
        context: b"conformance".as_slice().into(),
        check: api::Check::Passed,
        description: Box::new([]),
        link: Box::new([]),
    };
    let tool = if proposal {
        engine::Tool::Propose {
            action: engine::ProposedAction::Effect {
                repository: temper_engine_forge_world::REPO,
                resource: forge::What::Repository,
                write: Box::new(write),
            },
            reason: b"a holder decides".as_slice().into(),
            as_holder: false,
        }
    } else {
        engine::Tool::EffectForge {
            repository: temper_engine_forge_world::REPO,
            resource: forge::What::Repository,
            write: Box::new(write),
        }
    };
    let (task, attempt) = (assignment.task, assignment.attempt);
    crate::link::call(
        world,
        task,
        attempt,
        7_000 + u64::from(completion),
        engine::Call { completion, position: 0, tool },
    );
}
pub(crate) fn wake(world: &mut World, task: u64) -> Result<(), Violation> {
    if !world.peers.workers[0].seen.iter().any(|run| run.task == task) {
        world.advance(6_000_000_000);
        world.drain()?;
        world.advance(1_000_000_000);
        world.drain()?;
    }
    let attempt = world
        .systems
        .state
        .assignments
        .iter()
        .rev()
        .find(|a| a.task == task)
        .unwrap_or_else(|| {
            panic!(
                "unassigned task {task} rows={:?} assignments={:?} trace={:?}",
                world.store.rows,
                world.systems.state.assignments,
                &world.trace[world.trace.len().saturating_sub(10)..]
            )
        })
        .attempt;
    world.peers.workers[0].message(task, attempt, 100, b"complete work".as_slice().into());
    Ok(())
}
pub(crate) fn chat_parked(world: &World, task: u64) -> bool {
    world.store.rows.values().any(|record| {
        matches!(record, root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(terminal)))
            if terminal.task == task && terminal.end == tasks::End::Parked)
    })
}
fn ended(world: &World, task: u64) -> bool {
    world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task))))
}
impl ScenarioApplication for Temper {
    fn fixture(config: &Config) -> jig_conformance::Fixture<Self> {
        crate::fixture(config)
    }

    fn configuration(scenario: Scenario, seed: u64) -> Option<Config> {
        if scenario == Scenario::ShrinkingPool { None } else { Some(Config::new(seed, Some(scenario))) }
    }
    #[expect(
        clippy::too_many_lines,
        clippy::match_wildcard_for_single_variants,
        reason = "the shared actions bind seven stories and select their durable task and outbox facts"
    )]
    fn action(world: &mut World, action: Action) -> Result<(), Violation> {
        match action {
            Action::Compound | Action::CompoundAgain | Action::CancelWithGrace | Action::Finish => {
                let mut phase = 0;
                while lifecycle::advance(world, action, &mut phase)? {
                    world.drain()?;
                }
            }
            Action::WatchQuery | Action::EndTask | Action::ReadEnded => {
                let mut phase = 0;
                while queries::advance(world, action, &mut phase)? {
                    world.drain()?;
                }
            }
            Action::Conversation { .. } | Action::Turn | Action::MarkTurns | Action::MarkResults => {
                conversations::action(world, action);
            }
            Action::EndConversations => {
                for index in 0..2 {
                    conversations::finish(world, index);
                    world.drain()?;
                    conversations::close(world, index)?;
                    world.drain()?;
                }
            }
            Action::Ready => {
                for _ in 0..4 {
                    if !world.systems.state.assignments.is_empty() {
                        break;
                    }
                    world.advance(6_000_000_000);
                    world.drain()?;
                    world.advance(1_000_000_000);
                    world.drain()?;
                }
                check_lazy(!world.systems.state.assignments.is_empty(), || {
                    format!(
                        "no caller assigned signIn={:?} adopted={} tasks={:?} tail={:?} replies={:?}",
                        world.systems.state.sign_in,
                        world.systems.state.adopted,
                        world
                            .store
                            .rows
                            .values()
                            .filter(|r| matches!(r, root::Record::Core(core::Record::Tasks(_))))
                            .collect::<Vec<_>>(),
                        &world.trace[world.trace.len().saturating_sub(5)..],
                        world.trace.iter().filter(|event| event.contains("WebReply")).collect::<Vec<_>>()
                    )
                })?;
                if world.systems.state.scenario == Some(Scenario::Compound) {
                    let mut phase = 2;
                    while lifecycle::prepare(world, &mut phase)? {
                        world.drain()?;
                    }
                }
                world.systems.state.lifecycle.ready = world.outcome().commits;
                world.systems.state.initial_assignments = world.systems.state.assignments.len();
                if world.systems.state.scenario == Some(Scenario::NarrowingPolicy) {
                    ask(
                        world,
                        COMMITTED_CALLER,
                        crate::chat(&world.systems.state, &world.store, 1, b"committed flight caller"),
                    );
                    world.drain()?;
                    if world.systems.state.assignments.len() == 1 {
                        world.advance(7_000_000_000);
                        world.drain()?;
                    }
                }
                if world.systems.state.scenario == Some(Scenario::ChangedJudge) {
                    let pattern = people::Pattern {
                        segments: Box::new([
                            b"forge".as_slice().into(),
                            b"forge.example".as_slice().into(),
                            b"org".as_slice().into(),
                            b"repo".as_slice().into(),
                            b"branch".as_slice().into(),
                        ]),
                        last: people::Last::Exact(b"main".as_slice().into()),
                    };
                    ask(
                        world,
                        48,
                        jig_domain_people::PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(1),
                            jig_domain_contract::ops::Op::ChangePolicy {
                                change: people::PolicyChange::Requirements {
                                    requirements: Box::new([people::Requirement {
                                        connector: 0,
                                        kind: 4,
                                        pattern,
                                        judge: people::Judge { connector: 0, requirement: 5, parameters: 0 },
                                        guard: people::Guard::Observed { freshness: skein_lib::Duration::from_secs(1) },
                                        must_be_guarded: false,
                                    }]),
                                },
                            },
                        ),
                    );
                    world.drain()?;
                }
            }
            Action::Late => world.systems.forge.late_next = true,
            Action::Effect(completion) => {
                if completion == 3 && world.systems.state.scenario == Some(Scenario::NarrowingPolicy) {
                    let flight = &world.systems.state.assignments[1];
                    world.peers.workers[0].cancel(flight.task, flight.attempt);
                    world.drain()?;
                    ask(
                        world,
                        NEW_DECISION_CALLER,
                        crate::chat(&world.systems.state, &world.store, 1, b"new decision caller"),
                    );
                    world.drain()?;
                    for _ in 0..16 {
                        if world.systems.state.assignments.len() >= 3 {
                            break;
                        }
                        world.advance(1_000_000_000);
                        world.drain()?;
                    }
                    check(world.systems.state.assignments.len() >= 3, "new decision caller was not assigned")?;
                }
                if matches!(world.systems.state.scenario, Some(Scenario::OtherHand | Scenario::ChangedJudge)) {
                    change(world, completion)?;
                } else {
                    effect(world, completion, false);
                    if completion == 3 && world.systems.state.scenario == Some(Scenario::NarrowingPolicy) {
                        world.drain()?;
                        for _ in 0..4 {
                            if world
                                .systems
                                .state
                                .answers
                                .iter()
                                .any(|answer| matches!(answer, root::CallAnswer::ForgeEffectDenied { .. }))
                            {
                                break;
                            }
                            world.advance(1_000_000_000);
                            world.drain()?;
                        }
                    }
                }
            }
            Action::DeliverLate => {
                if world.systems.state.scenario == Some(Scenario::LateCopy) {
                    for _ in 0..8 {
                        if !world.systems.forge.effects.is_empty() {
                            break;
                        }
                        world.advance(2_000_000_000);
                        world.drain()?;
                    }
                }
                world.systems.forge.release_late(world.clock());
            }
            Action::ReleaseWrites => {
                world.systems.forge.release_late(world.clock());
                if world.systems.state.scenario == Some(Scenario::NarrowingPolicy) {
                    world.drain()?;
                    for _ in 0..3 {
                        if !world.systems.forge.effects.is_empty() {
                            break;
                        }
                        world.advance(2_000_000_000);
                        world.drain()?;
                    }
                }
            }
            Action::HoldWrites => world.systems.forge.hold = true,
            Action::CheckDeadline => {
                let deadline = world
                    .store
                    .rows
                    .values()
                    .find_map(|row| match row {
                        root::Record::Forge { row } => match row.as_ref() {
                            forge::Stored::Entry { entry, held: false } => entry.attempt.map(|a| a.expires),
                            _ => None,
                        },
                        _ => None,
                    })
                    .expect("uncertain entry");
                if let Some(saved) = world.systems.state.saved_deadline {
                    check(saved == deadline, "restart changed absolute attempt deadline")?;
                } else {
                    world.systems.state.saved_deadline = Some(deadline);
                }
            }
            Action::Propose => {
                effect(world, 2, true);
                world.drain()?;
                for _ in 0..4 {
                    if world.systems.state.pending_proposal.is_some() {
                        break;
                    }
                    world.advance(1_000_000_000);
                    world.drain()?;
                }
            }
            Action::AcceptProposal => {
                let proposal = world.systems.state.pending_proposal.unwrap_or_else(|| {
                    panic!(
                        "waiting proposal answers={:?} assignments={:?} tasks={:?} calls={:?}",
                        world.systems.state.answers,
                        world.systems.state.assignments.iter().map(|a| (a.task, a.attempt)).collect::<Vec<_>>(),
                        world
                            .store
                            .rows
                            .values()
                            .filter_map(|r| match r {
                                root::Record::Core(core::Record::Tasks(tasks::Stored::Live(t))) =>
                                    Some((t.number, t.phase.clone(), t.authority.tools, t.proposal.clone())),
                                _ => None,
                            })
                            .collect::<Vec<_>>(),
                        world
                            .store
                            .rows
                            .values()
                            .filter(|r| matches!(r, root::Record::Core(core::Record::Core(core::CoreRecord::Call(_)))))
                            .collect::<Vec<_>>()
                    )
                });
                ask(
                    world,
                    44,
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        jig_domain_contract::ops::Op::DecideProposal {
                            proposer: people::Proposer::Task(world.systems.state.assignments[0].task),
                            proposal,
                            decision: people::ProposalDecision::Accept,
                            running: None,
                        },
                    ),
                );
            }
            Action::StartStanding => {
                let parent = world.systems.state.assignments[0].clone();
                world.peers.workers[0].cancel(parent.task, parent.attempt);
                world.drain()?;
                let mut authority = authority(world);
                authority.budget.spend = 30;
                authority.delegation =
                    tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Charter(1)]), tasks: 1, depth: 1 };
                let mut child = authority.clone();
                child.grants = Box::new([]);
                child.budget.spend = 10;
                child.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
                send(
                    world,
                    engine::Event::Party(engine::PartyInput::StartRecurring {
                        project: 1,
                        authority,
                        template: tasks::RecurringTemplate {
                            key: 1,
                            overlap: tasks::RecurringOverlap::Skip,
                            batch: Box::new([tasks::New {
                                recipe: None,
                                recipes: None,
                                symbols: Box::new([]),
                                charter: None,
                                charter_scope: tasks::CharterScope::Project,
                                label: 0,
                                deadline: tasks::Deadline::Named,
                                flags: tasks::Flags::PLAIN,
                                number: 1,
                                project: 1,
                                executor: tasks::Executor::Agent { charter: 1 },
                                spec: tasks::Spec {
                                    job: None,
                                    asks: false,
                                    words: b"period work".as_slice().into(),
                                    parameters: Box::new([]),
                                    inputs: Box::new([]),
                                },
                                contract: tasks::Contract::Report { words: 128 },
                                llm: None,
                                authority: child,
                                numbers: tasks::Numbers { budget: 10, spent: 0, spent_below: 0, reserved: 0 },
                                funder: tasks::Funder::Period { project: 1, period: 0 },
                                dependencies: Box::new([]),
                                holdings: Box::new([]),
                                wake: tasks::WakePolicy::DEFAULT,
                                recurring: None,
                                tracked: None,
                            }]),
                        },
                    }),
                );
            }
            Action::Period(period) => {
                let task = world
                    .store
                    .rows
                    .values()
                    .filter_map(|row| match row {
                        root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))
                            if row.spec.words.as_ref() == b"period work" =>
                        {
                            Some(row.number)
                        }
                        _ => None,
                    })
                    .max()
                    .expect("standing batch");
                wake(world, task)?;
                world.drain()?;
                check(ended(world, task), "standing batch did not end")?;
                let before = world.systems.state.assignments.len();
                for _ in 0..2 {
                    send(
                        world,
                        engine::Event::Party(engine::PartyInput::Period {
                            project: 1,
                            period,
                            budget: 1000,
                            next: None,
                        }),
                    );
                    world.drain()?;
                }
                if world.systems.state.assignments.len() == before {
                    world.advance(6_000_000_000);
                    world.drain()?;
                    world.advance(1_000_000_000);
                    world.drain()?;
                }
                check_lazy(world.systems.state.assignments.len() == before + 1, || {
                    format!(
                        "period {period} before {before} assignments {:?} rows {:?}",
                        world.systems.state.assignments.iter().map(|a| (a.task, a.attempt)).collect::<Vec<_>>(),
                        world
                            .store
                            .rows
                            .values()
                            .filter_map(|r| match r {
                                root::Record::Core(core::Record::Tasks(
                                    tasks::Stored::Live(t) | tasks::Stored::Ended(t),
                                )) => Some((
                                    t.number,
                                    t.phase.clone(),
                                    t.numbers,
                                    t.funder,
                                    t.delegates.clone(),
                                    t.recurring.clone()
                                )),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                    )
                })?;
            }
            Action::Resume => wake(world, world.systems.state.assignments[0].task)?,
            Action::OtherHand => {
                let branch = world.systems.state.branches[0].clone();
                let head = world.systems.forge.advance(world.clock(), &branch, b"other hand");
                send(
                    world,
                    engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Hint {
                        hint: api::Hint {
                            repository: temper_engine_forge_world::REPO,
                            change: api::Change::BranchMoved { branch, head, actor: 4 },
                            key: None,
                        },
                    })),
                );
            }
            Action::ChangeJudge => {
                world.systems.forge.failed = true;
                let commit = world
                    .systems
                    .forge
                    .domain
                    .branch(b"org/repo", &world.systems.state.branches[0])
                    .expect("producer head");
                world.systems.forge.fail(world.clock(), commit);
            }
            Action::NarrowPolicy => {
                let pattern = people::Pattern {
                    segments: Box::new([
                        b"forge".as_slice().into(),
                        b"forge.example".as_slice().into(),
                        b"org".as_slice().into(),
                    ]),
                    last: people::Last::Open(b"repo".as_slice().into()),
                };
                ask(
                    world,
                    45,
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        jig_domain_contract::ops::Op::ChangePolicy {
                            change: people::PolicyChange::Requirements {
                                requirements: Box::new([people::Requirement {
                                    connector: 0,
                                    kind: 6,
                                    pattern,
                                    judge: people::Judge { connector: 0, requirement: 1, parameters: 0x8000_0000 },
                                    guard: people::Guard::Observed { freshness: skein_lib::Duration::ZERO },
                                    must_be_guarded: false,
                                }]),
                            },
                        },
                    ),
                );
                world.drain()?;
                check(world.store.rows.values().any(|row|matches!(row,root::Record::Core(core::Record::People(people::Stored::Policy {value,..})) if value.requirements.iter().any(|r|r.kind==6))),"narrow requirement not committed")?;
                if !world.peers.observer.referee.policy.requirements.iter().any(|r| r.kind == 6) {
                    world.peers.observer.referee.policy.requirements.push(jig_conformance::referee::Requirement {
                        project: Some(1),
                        connector: 0,
                        kind: 6,
                        pattern: jig_conformance::referee::Pattern {
                            base: vec![b"forge".to_vec(), b"forge.example".to_vec(), b"org".to_vec()],
                            terminal: b"repo".to_vec(),
                            open: true,
                        },
                        judge: 0,
                        freshness: Some(0),
                    });
                }
            }
            Action::PartyAmend => revisions::party_amend(world)?,
            Action::RunAmend => revisions::run_amend(world),
            Action::FillPool | Action::ShrinkPool | Action::FinishHolder(_) => {
                panic!("ShrinkingPool is not applicable: forge has no pooled holds")
            }
        }
        Ok(())
    }
    fn check(world: &World, scenario: Scenario) -> Result<(), Violation> {
        match scenario {
            Scenario::Compound | Scenario::Grace => lifecycle::check_ending(world, scenario),
            Scenario::ConversationEndsWhileRead => conversations::check_ending(world),
            Scenario::QueryWatchedWhileTasksEnd => queries::check_ending(world),
            Scenario::RacingDecisions => revisions::check(world),
            Scenario::LateCopy => check_lazy(
                world.systems.forge.effects.len() == 2 && world.systems.forge.effects.iter().all(|x| x.applied),
                || {
                    format!(
                        "idempotent copies effects={:?} answers={:?}",
                        world.systems.forge.effects, world.systems.state.answers
                    )
                },
            ),
            Scenario::UncertainRestarts => check(
                !world.systems.forge.effects.is_empty()
                    && world.systems.forge.effects.iter().all(|x| x.applied)
                    && world
                        .systems
                        .forge
                        .effects
                        .iter()
                        .map(|effect| effect.key)
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        == 1,
                "uncertain status set did not resolve one operation",
            ),
            Scenario::StandingTask => {
                // The setup task may resume to read its nothing-awaited notice.
                let setup = world.systems.state.assignments[0].task;
                let batches = world.systems.state.assignments.iter().filter(|a| a.task != setup).count();
                check_lazy(batches == 5, || {
                    format!(
                        "standing task did not run five funding periods: assignments {:?}",
                        world.systems.state.assignments.iter().map(|a| (a.task, a.attempt)).collect::<Vec<_>>()
                    )
                })
            }
            Scenario::RunBudget => check(
                world.peers.workers[0].actual_spent == 20 && world.peers.workers[0].turn_acks == 12,
                "sessions did not share one run allowance",
            ),
            Scenario::OtherHand => check(
                world.systems.forge.effects.iter().filter(|x| x.kind == 4).all(|x| !x.applied)
                    && world.systems.forge.effects.iter().any(|x| x.kind == 4),
                "a stale conditional merge was absent or overwrote the other hand",
            ),
            Scenario::ChangedJudge => check(
                world.systems.forge.effects.iter().filter(|x| x.kind == 4 && x.applied).count() == 1
                    && world.systems.forge.effects.iter().filter(|x| x.kind == 3 && x.applied).count() == 2
                    && world.store.rows.values().any(ci_repair),
                "observed judge did not grandfather the decided flight and stop a new merge",
            ),
            Scenario::NarrowingPolicy => check_lazy(
                world
                    .systems
                    .forge
                    .effects
                    .iter()
                    .map(|effect| effect.key)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    == 1
                    && world.systems.state.pending_proposal.is_some()
                    && world
                        .systems
                        .state
                        .answers
                        .iter()
                        .any(|a| matches!(a, root::CallAnswer::ForgeEffectDenied { .. })),
                || {
                    format!(
                        "narrow effects={:?} answers={:?} assignments={:?} calls={:?}",
                        world.systems.forge.effects,
                        world.systems.state.answers,
                        world.systems.state.assignments.iter().map(|a| (a.task, a.attempt)).collect::<Vec<_>>(),
                        world
                            .store
                            .rows
                            .values()
                            .filter(|r| matches!(r, root::Record::Core(core::Record::Core(core::CoreRecord::Call(_)))))
                            .collect::<Vec<_>>()
                    )
                },
            ),
            Scenario::ShrinkingPool => panic!("no pooled holds"),
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one bounded producer fixture specifies its authority and reads task facts for diagnostics"
)]
pub(crate) fn change(world: &mut World, completion: u32) -> Result<(), Violation> {
    if world.systems.state.changes.contains(&u64::from(completion)) {
        return Ok(());
    }
    world.systems.state.changes.push(u64::from(completion));
    let parent = world.systems.state.assignments[0].clone();
    let grant = tasks::Grant {
        connector: 0,
        kind: 3,
        pattern: tasks::Pattern {
            segments: Box::new([
                b"forge".as_slice().into(),
                b"forge.example".as_slice().into(),
                b"org".as_slice().into(),
            ]),
            last: tasks::Last::Open(b"repo".as_slice().into()),
        },
    };
    let authority = tasks::Authority {
        tools: tasks::Tools(1023),
        grants: [3, 4, 15].map(|kind| tasks::Grant { kind, ..grant.clone() }).into(),
        delegation: tasks::Delegation { kinds: Box::new([tasks::AuthorityExecutor::Charter(1)]), tasks: 4, depth: 1 },
        budget: tasks::Budget { spend: 20, deadline: None },
        notes: tasks::Scopes(0),
        note_resources: Box::new([]),
        models: tasks::Models::NONE,
    };
    let before = world.systems.state.assignments.len();
    crate::link::call(
        world,
        parent.task,
        parent.attempt,
        8000 + u64::from(completion),
        engine::Call {
            completion: 100 + completion,
            position: 1,
            tool: engine::Tool::Delegate {
                batch: Box::new([engine::Delegate {
                    recipe: None,
                    recipes: None,
                    charter: None,
                    charter_scope: tasks::CharterScope::Project,
                    executor: tasks::Executor::Procedure { connector: 0, code: 2 },
                    spec: tasks::Spec {
                        job: None,
                        asks: false,
                        words: b"Small fix".as_slice().into(),
                        parameters: Box::new([
                            tasks::Parameter::Resource {
                                name: 1,
                                connector: 0,
                                resource: temper_engine_domain_forge::tag(
                                    temper_engine_forge_world::REPO.forge,
                                    temper_engine_forge_world::REPO.repository,
                                ),
                            },
                            tasks::Parameter::Bytes { name: 2, value: b"main".as_slice().into() },
                            tasks::Parameter::Bytes { name: 6, value: b"file".as_slice().into() },
                        ]),
                        inputs: Box::new([]),
                    },
                    contract: tasks::Contract::Change { connector: 0, kind: 1, words: 32, choices: Box::new([]) },
                    authority,
                    symbolic_grants: Box::new([tasks::Grant {
                        connector: 0,
                        kind: 2,
                        pattern: tasks::Pattern {
                            segments: Box::new([
                                b"forge".as_slice().into(),
                                b"forge.example".as_slice().into(),
                                b"org".as_slice().into(),
                                b"repo".as_slice().into(),
                                b"branch".as_slice().into(),
                                b"temper".as_slice().into(),
                                parent.task.to_string().into_bytes().into(),
                            ]),
                            last: tasks::Last::Open(b"c".as_slice().into()),
                        },
                    }]),
                    dependencies: Box::new([]),
                    wake: Some(tasks::WakePolicy::DEFAULT),
                    ..temper_engine_domain_world::fixtures::report_delegate(b"fixture", Box::new([]))
                }]),
            },
        },
    );
    world.drain()?;
    for _ in 0..4 {
        if world.systems.state.assignments.len() > before {
            break;
        }
        world.advance(7_000_000_000);
        world.drain()?;
    }
    let producer = world.systems.state.assignments.last().expect("producer").clone();
    check_lazy(producer.task != parent.task, || {
        format!(
            "change producer not assigned tasks={:?}",
            world
                .store
                .rows
                .values()
                .filter_map(|r| match r {
                    root::Record::Core(core::Record::Tasks(tasks::Stored::Live(t))) =>
                        Some((t.number, t.phase.clone(), t.spec.words.clone())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        )
    })?;
    let branch = producer.workspace.repositories[0].push.clone().expect("change branch");
    world.systems.forge.create(world.clock(), &branch);
    let pushed = world.systems.forge.advance(world.clock(), &branch, format!("fixed {completion}").as_bytes());
    world.systems.state.branches.push(branch);
    world.systems.state.reported.insert(producer.task, pushed);
    world.peers.workers[0].message(producer.task, producer.attempt, 200, b"report push".as_slice().into());
    world.drain()?;
    for _ in 0..40 {
        if world.systems.state.story.is_some() && world.store.rows.values().any(|record|
            matches!(record,root::Record::Forge {row} if matches!(row.as_ref(),forge::Stored::ChangeHot(change) if change.pull.is_some()))) {
            break;
        }
        if world.systems.forge.delayed_merge() {
            break;
        }
        if completion == 2 && world.systems.forge.failed && world.store.rows.values().any(ci_repair) {
            break;
        }
        world.advance(if completion == 1 { 2_000_000_000 } else { 500_000_000 });
        world.drain()?;
    }
    Ok(())
}
