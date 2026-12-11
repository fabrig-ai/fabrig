//! Shared scenarios at ops' root, host capability and production boundaries
//! (`jig/docs/design/domain/testing.md`, 5).
use super::{Config, Ops, Outside, Story, core, infra, obs, production, root};
use jig_conformance::scenarios::{Action, Scenario, ScenarioApplication};
use jig_conformance::{
    Harness, Input, Systems as Ports,
    referee::{Promise, Violation},
};
use jig_domain_contract::{ops, requests::ApplicationScope};
use jig_domain_core::engine::application;
use jig_domain_core::engine::host::Hosting;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_fake_workers as workers;
use skein_lib::{Duration, List, ReplyTo, Token, Wall};
use smith_transcript::Record;
type World = Harness<Ops>;
type Inputs = Vec<Input<root::Event>>;
mod pool;
pub(super) mod reads;

/// Scenario peers retain only their own scripts, requests and observations.
pub(super) struct State {
    kind: Scenario,
    reads: usize,
    watches: usize,
    replies: usize,
    acks: Vec<Token>,
    late: bool,
    hold: bool,
    pending: Vec<infra::SystemRequest>,
    pub(super) replaying: bool,
    deadline: Option<u64>,
    children: Vec<u64>,
    parts: Vec<core::CallPart>,
    answers: Vec<people::Outcome>,
    grace_until: u64,
    next: Option<core::reads::Cursor>,
    found: Vec<u64>,
    query_deliveries: u32,
    query_checks: u32,
}
impl State {
    pub(super) fn new(kind: Scenario) -> Self {
        Self {
            kind,
            reads: 0,
            watches: 0,
            replies: 0,
            acks: Vec::new(),
            late: false,
            hold: false,
            pending: Vec::new(),
            replaying: false,
            deadline: None,
            children: Vec::new(),
            parts: Vec::new(),
            answers: Vec::new(),
            grace_until: 0,
            next: None,
            found: Vec::new(),
            query_deliveries: 0,
            query_checks: 0,
        }
    }
    pub(super) fn answer(&mut self, part: core::CallPart) {
        self.parts.push(part);
    }

    pub(super) fn observed(&mut self, peers: &jig_conformance::peers::Peers) {
        for (_, reply) in &peers.replies[self.replies..] {
            if let people::Reply::Outcome(outcome) = reply {
                self.answers.push(outcome.clone());
            }
        }
        self.replies = peers.replies.len();
        for (watcher, _) in &peers.watches[self.watches..] {
            self.acks.push(*watcher);
            if watcher.raw() == 7090 {
                self.query_deliveries += 1;
            }
        }
        self.watches = peers.watches.len();
        for (to, answer) in &peers.reads[self.reads..] {
            if *to == 7091
                && let core::reads::Answer::Tasks(page) = answer
                && let core::reads::EndedGroup::Rows { rows, next, .. } = &page.ended
            {
                self.found.extend(rows.iter().map(|line| line.chip.number));
                self.next.clone_from(next);
            }
        }
        self.reads = peers.reads.len();
    }

    pub(super) fn acknowledgements(&mut self) -> Vec<Token> {
        std::mem::take(&mut self.acks)
    }
}

pub(super) fn worker_scripts(kind: Scenario) -> Vec<Box<[workers::Script]>> {
    use workers::Script;
    [
        b"shared caller".as_slice(),
        b"shared delegate",
        b"query task",
        b"conversation",
        b"standing batch",
        b"pool holder",
        b"party choice",
        b"run choice",
    ]
    .iter()
    .map(|cue| {
        let mut script = vec![Script::ForBrief { contains: (*cue).into() }, Script::Wait];
        let costs: &[u64] = if kind == Scenario::RunBudget { &[2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1] } else { &[1] };
        let mut spent = 0;
        for (index, &cost) in costs.iter().enumerate() {
            spent += cost;
            let turn = u32::try_from(index + 1).expect("fixture turn count");
            script.push(Script::Turn { body: transcript(turn, spent), cost, read: None });
        }
        if kind == Scenario::Grace {
            // This agent does not answer a request to finish during grace.
            script.push(Script::WaitResult);
        } else {
            if kind != Scenario::RunBudget {
                script.push(Script::Wait);
            }
            script.push(Script::Finish { report: b"shared work finished".as_slice().into() });
        }
        script.into_boxed_slice()
    })
    .collect()
}

fn transcript(turn: u32, spent: u64) -> Box<[u8]> {
    use smith_transcript::v8 as t;

    let text = t::Text { text: b"shared scenario turn".as_slice().into(), replay: None };
    let message = t::Message { role: t::Role::Assistant, blocks: List::from_boxed(Box::new([t::Block::Text(text)])) };
    let value = t::Turn {
        context_reference: None,
        system: None,
        model: b"model".as_slice().into(),
        effort: None,
        kind: t::TurnKind::Ordinary,
        opening: None,
        endpoint: b"fake".as_slice().into(),
        dialect: jig_client_test_domain::DIALECT,
        place: turn,
        usage: t::Usage { input: Some(1), output: Some(1), cache_read: None, cache_write: None, reasoning: None },
        spent,
        jobs: 0,
        messages: List::from_boxed(Box::new([message])),
    };
    let mut writer = skein_lib::Writer::new(skein_lib::length::usize_of(
        value.measure(&smith_transcript::CEILINGS).expect("bounded transcript"),
    ));
    value.write(&smith_transcript::CEILINGS, &mut writer).expect("measured turn");
    writer.finish()
}

fn state(world: &World) -> &State {
    world.systems.outside.scenario.as_ref().expect("shared scenario")
}
fn state_mut(world: &mut World) -> &mut State {
    world.systems.outside.scenario.as_mut().expect("shared scenario")
}
fn check(holds: bool, why: &str) -> Result<(), Violation> {
    if holds { Ok(()) } else { Err(Violation { promise: Promise::Lost, why: why.into() }) }
}
fn parent(world: &World) -> (u64, u64) {
    world.peers.assignments[0]
}
fn row(world: &World, task: u64) -> &tasks::TaskRecord {
    [tasks::Key::Live(task), tasks::Key::Ended(task)]
        .into_iter()
        .find_map(|key| match world.store.rows.get(&root::Key::Core(core::Key::Tasks(key))) {
            Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))) => {
                Some(row)
            }
            _ => None,
        })
        .expect("durable task")
}
fn ended(world: &World, task: u64) -> bool {
    matches!(row(world, task).phase, tasks::Phase::Ended(_))
}
fn ask(world: &mut World, key: u8, ask: jig_domain_people::PartyIntent) {
    world.give(core::Event::Party(core::engine::party::In::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(6000 + u64::from(key))),
                    sign_in: world.systems.outside.sign_in.expect("on-call signed in"),
                    key: [key; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
    }));
}
fn assigned(world: &World, task: u64) -> Option<u64> {
    let tasks::Phase::Active(tasks::Active::Running { attempt }) = row(world, task).phase else { return None };
    world.peers.workers[0].seen.iter().any(|seen| (seen.task, seen.attempt) == (task, attempt)).then_some(attempt)
}

fn message(world: &mut World, task: u64) {
    let attempt = assigned(world, task).unwrap_or_else(|| panic!("independent host for task {task}"));
    world.peers.workers[0].message(task, attempt, 100, b"continue".as_slice().into());
}
fn wait_for_host(world: &mut World, task: u64) -> Result<(), Violation> {
    if !ended(world, task) && assigned(world, task).is_none() {
        world.advance(6_000_000_000);
        world.drain()?;
        world.advance(1_000_000_000);
        world.drain()?;
    }
    Ok(())
}
fn finish(world: &mut World, task: u64) -> Result<(), Violation> {
    wait_for_host(world, task)?;
    for _ in 0..2 {
        if ended(world, task) {
            break;
        }
        message(world, task);
        world.drain()?;
    }
    check(ended(world, task), "scripted work did not end")
}
fn chat(world: &mut World, key: u8, words: &[u8]) {
    let mut intent = super::config::chat(words);
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        intent.ops.get_mut(0)
    else {
        unreachable!("one initial task")
    };
    if state(world).kind == Scenario::QueryWatchedWhileTasksEnd {
        batch[0].flags.conversation = false;
    }
    ask(world, key, intent);
}
fn effect(world: &mut World, completion: u32, proposal: bool) {
    let (task, attempt) = parent(world);
    let service = infra::Service::new(b"staging".as_slice().into(), b"checkout".as_slice().into());
    let effect = if matches!(state(world).kind, Scenario::OtherHand | Scenario::ChangedJudge) {
        infra::Effect::Scale { service, from: 3, to: 1 }
    } else {
        infra::Effect::Restart { service, operation: 1 }
    };
    super::send(
        world,
        root::Event::Effect {
            to: ReplyTo::new(Token::new(7000 + u64::from(completion))),
            key: core::CallKey { task, attempt, completion, position: 0 },
            effect,
            deadline: Wall::from_nanos(world.clock().now + 1_000_000_000),
            proposal: proposal.then(|| b"on-call decides".as_slice().into()),
        },
    );
}
fn run_act(call: core::CallKey, reply: ReplyTo, project: u32, op: ops::Op) -> root::Event {
    root::Event::Jig(core::Event::Hosting(Hosting::Act {
        act: Box::new(ops::Act::one(ops::Actor::Run { call, reply }, ApplicationScope::Project(project), op)),
        carrying: None,
        models: Box::new([]),
    }))
}

fn delegate(world: &mut World, count: usize) -> Result<(), Violation> {
    let (task, attempt) = parent(world);
    let mut authority = row(world, task).authority.clone();
    authority.budget.spend = 10;
    authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let batch = (0..count)
        .map(|_| core::Delegate {
            wake_mark: false,
            recipe: None,
            recipes: None,
            charter: None,
            charter_scope: tasks::CharterScope::Project,
            deadline: tasks::Deadline::Named,
            label: 0,
            flags: tasks::Flags::PLAIN,
            tracked: None,
            budget: people::Budget::Named,
            executor: tasks::Executor::Agent { charter: 1 },
            spec: tasks::Spec {
                job: None,
                asks: false,
                words: b"shared delegate".as_slice().into(),
                parameters: Box::new([]),
                inputs: Box::new([]),
            },
            contract: tasks::Contract::Report { words: 128 },
            authority: authority.clone(),
            llm: None,
            symbolic_grants: Box::new([]),
            dependencies: Box::new([]),
            wake: Some(tasks::WakePolicy::DEFAULT),
        })
        .collect();
    super::send(
        world,
        run_act(
            core::CallKey { task, attempt, completion: 1, position: 0 },
            ReplyTo::new(Token::new(8120)),
            1,
            ops::Op::Create { batch: ops::Batch::Tasks(batch) },
        ),
    );
    world.drain()?;
    let children = match state(world).parts.last() {
        Some(core::CallPart::Delegated(members)) => members.iter().map(|member| member.task).collect(),
        part => panic!("delegates answered: {part:?}"),
    };
    state_mut(world).children = children;
    Ok(())
}

impl ScenarioApplication for Ops {
    fn configuration(scenario: Scenario, seed: u64) -> Option<Config> {
        let mut config =
            Config::new(seed, if scenario == Scenario::ShrinkingPool { Story::Environment } else { Story::Night });
        config.scenario = Some(scenario);
        config.limits.engine.fleet.engine_slots = 4;
        config.limits.engine.fleet.slots = 4;
        std::rc::Rc::make_mut(&mut config.configuration).core.defaults.workers[0].places = 4;
        config.limits.infrastructure.retry_after_seconds = 1;
        Some(config)
    }
    fn fixture(config: &Config) -> jig_conformance::Fixture<Self> {
        super::fixture(config)
    }
    #[expect(clippy::too_many_lines, reason = "each shared action translates to ops' outside vocabulary")]
    fn action(world: &mut World, action: Action) -> Result<(), Violation> {
        match action {
            Action::Ready => {
                if state(world).kind == Scenario::ShrinkingPool {
                    return Ok(());
                }
                chat(world, 1, b"shared caller");
                world.drain()?;
                // Staging's observed requirement needs thirty minutes of low load.
                world.advance(1_800_000_000_000);
                world.drain()?;
                let events = world.systems.observability(obs::SystemRequest::Facts {
                    service: obs::Service::new(b"staging".as_slice().into(), b"checkout".as_slice().into()),
                });
                for event in events {
                    super::observations::fact(&mut world.systems.outside.observed, &event);
                    world.send(crate::conformance::Entrance::Event(root::Event::Observability(obs::Event::System(
                        event,
                    ))));
                }
                world.drain()?;
                check(!world.peers.assignments.is_empty(), "caller not assigned")?;
                if state(world).kind == Scenario::Compound {
                    delegate(world, 2)?;
                }
                if state(world).kind == Scenario::RacingDecisions {
                    delegate(world, 1)?;
                }
            }
            Action::Late => state_mut(world).late = true,
            Action::Effect(completion) => effect(world, completion, false),
            Action::DeliverLate | Action::ReleaseWrites => {
                state_mut(world).hold = false;
                let clock = world.clock();
                state_mut(world).replaying = true;
                for call in std::mem::take(&mut state_mut(world).pending) {
                    for event in world.systems.deliver(
                        &mut world.store,
                        clock,
                        Box::new(root::Output::Infrastructure(infra::Held::System(call))),
                    )? {
                        world.send(event);
                    }
                }
                state_mut(world).replaying = false;
            }
            Action::HoldWrites => state_mut(world).hold = true,
            Action::OtherHand => world.systems.production.other_hand(production::Fault::HandScale {
                service: production::ServiceName::new("staging", "checkout"),
                replicas: 13,
            }),
            Action::CheckDeadline => {
                let deadline = world
                    .store
                    .rows
                    .values()
                    .find_map(|row| match row {
                        root::Record::Infrastructure(infra::Record::Outbox(entry)) => Some(entry.deadline),
                        root::Record::Core(_) | root::Record::Observability(_) | root::Record::Infrastructure(_) => {
                            None
                        }
                    })
                    .expect("uncertain outbox");
                if let Some(saved) = state(world).deadline {
                    check(deadline == saved, "restart moved the uncertain deadline")?;
                }
                state_mut(world).deadline = Some(deadline);
            }
            Action::ChangeJudge => {
                world.systems.production.inject_incident(&production::ServiceName::new("staging", "checkout"));
                let events = world.systems.observability(obs::SystemRequest::Facts {
                    service: obs::Service::new(b"staging".as_slice().into(), b"checkout".as_slice().into()),
                });
                for event in events {
                    super::observations::fact(&mut world.systems.outside.observed, &event);
                    world.send(crate::conformance::Entrance::Event(root::Event::Observability(obs::Event::System(
                        event,
                    ))));
                }
            }
            Action::Propose => effect(world, 2, true),
            Action::NarrowPolicy => ask(
                world,
                43,
                jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(1),
                    jig_domain_contract::ops::Op::ChangePolicy {
                        change: people::PolicyChange::Requirements {
                            requirements: Box::new([people::Requirement {
                                connector: 2,
                                kind: 1,
                                pattern: people::Pattern {
                                    segments: Box::new([]),
                                    last: people::Last::Open(Box::new([])),
                                },
                                judge: people::Judge { connector: 1, requirement: 2, parameters: 0 },
                                guard: people::Guard::Guarded,
                                must_be_guarded: true,
                            }]),
                        },
                    },
                ),
            ),
            Action::AcceptProposal => {
                let proposal = world
                    .store
                    .rows
                    .values()
                    .find_map(|record| match record {
                        root::Record::Infrastructure(infra::Record::Proposal { number, .. }) => Some(*number),
                        root::Record::Core(_) | root::Record::Observability(_) | root::Record::Infrastructure(_) => {
                            None
                        }
                    })
                    .expect("waiting effect proposal");
                ask(
                    world,
                    44,
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        jig_domain_contract::ops::Op::DecideProposal {
                            proposer: people::Proposer::Task(parent(world).0),
                            proposal,
                            decision: people::ProposalDecision::Accept,
                            running: None,
                        },
                    ),
                );
            }
            Action::Compound | Action::CompoundAgain => {
                let children = state(world).children.clone();
                let operations = List::from_boxed(Box::new([
                    jig_domain_contract::ops::Op::Move { task: children[0], reason: b"continue".as_slice().into() },
                    jig_domain_contract::ops::Op::Cancel {
                        task: children[1],
                        reason: b"finish".as_slice().into(),
                        grace: None,
                    },
                    jig_domain_contract::ops::Op::Cancel {
                        task: parent(world).0,
                        reason: b"finish".as_slice().into(),
                        grace: Some(Duration::from_secs(2)),
                    },
                ]));
                ask(
                    world,
                    120,
                    jig_domain_people::PartyIntent {
                        scope: jig_domain_contract::requests::ApplicationScope::Project(1),
                        ops: operations,
                        compound: true,
                    },
                );
            }
            Action::CancelWithGrace => {
                state_mut(world).grace_until = world.clock().now + 2_000_000_000;
                ask(
                    world,
                    120,
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        jig_domain_contract::ops::Op::Cancel {
                            task: parent(world).0,
                            reason: b"finish".as_slice().into(),
                            grace: Some(Duration::from_secs(2)),
                        },
                    ),
                );
            }
            Action::Finish => {
                // Both cold starts discard the inline agent. Its task retains
                // the grace and is cancelled once that deadline arrives.
                check(world.clock().now < state(world).grace_until, "grace ended during restarts")?;
                check(row(world, parent(world).0).grace.is_some(), "restart lost grace")?;
            }
            Action::Resume => {
                message(world, parent(world).0);
            }
            Action::PartyAmend => {
                let target = state(world).children[0];
                ask(
                    world,
                    42,
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        jig_domain_contract::ops::Op::Amend {
                            task: target,
                            revision: 0,
                            change: jig_domain_contract::ops::Amending::People {
                                amendment: Box::new(people::Amendment {
                                    spec: Some(people::Spec {
                                        asks: false,
                                        words: b"party choice".as_slice().into(),
                                        parameters: Box::new([]),
                                        inputs: Box::new([]),
                                    }),
                                    ..jig_test_profile::fixtures::person_unchanged(b"party evidence")
                                }),
                                release: None,
                            },
                        },
                    ),
                );
            }
            Action::RunAmend => {
                let (task, attempt) = parent(world);
                super::send(
                    world,
                    run_act(
                        core::CallKey { task, attempt, completion: 2, position: 0 },
                        ReplyTo::new(Token::new(8002)),
                        1,
                        ops::Op::Amend {
                            task: state(world).children[0],
                            revision: 0,
                            change: ops::Amending::Tasks {
                                amendment: Box::new(tasks::Amendment {
                                    spec: Some(tasks::Spec {
                                        job: None,
                                        asks: false,
                                        words: b"run choice".as_slice().into(),
                                        parameters: Box::new([]),
                                        inputs: Box::new([]),
                                    }),
                                    ..jig_test_profile::fixtures::unchanged(b"run evidence")
                                }),
                                keep_parameters: false,
                            },
                        },
                    ),
                );
            }
            Action::Conversation { forgettable } => {
                let mut member = jig_test_profile::fixtures::conversation_member(forgettable);
                member.words =
                    if forgettable { b"forgettable conversation".as_slice() } else { b"kept conversation".as_slice() }
                        .into();
                member.authority.spend = 10;
                member.flags.listed = forgettable;
                member.authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
                ask(
                    world,
                    if forgettable { 101 } else { 100 },
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(1),
                        jig_domain_contract::ops::Op::Create {
                            batch: jig_domain_contract::ops::Batch::People(Box::new([member])),
                        },
                    ),
                );
            }
            Action::Turn => {
                let children: Vec<_> = world
                    .store
                    .rows
                    .values()
                    .filter_map(|row| match row {
                        root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))
                            if row.spec.words.ends_with(b"conversation") =>
                        {
                            Some(row.number)
                        }
                        root::Record::Core(_) | root::Record::Observability(_) | root::Record::Infrastructure(_) => {
                            None
                        }
                    })
                    .collect();
                state_mut(world).children.clone_from(&children);
                for task in children {
                    message(world, task);
                }
            }
            Action::MarkTurns => {
                for (index, task) in state(world).children.clone().into_iter().enumerate() {
                    ask(
                        world,
                        102 + u8::try_from(index).expect("two chats"),
                        jig_domain_people::PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Own,
                            jig_domain_contract::ops::Op::Seen {
                                seen: people::Seen::Conversation { task, through: 1 },
                            },
                        ),
                    );
                }
            }
            Action::EndConversations => {
                for (index, task) in state(world).children.clone().into_iter().enumerate() {
                    if row(world, task).phase != tasks::Phase::Active(tasks::Active::Idle) {
                        wait_for_host(world, task)?;
                        message(world, task);
                        world.drain()?;
                    }
                    check(
                        row(world, task).phase == tasks::Phase::Active(tasks::Active::Idle)
                            && row(world, task).last_answer().is_some(),
                        "conversation did not park before cancellation",
                    )?;
                    ask(
                        world,
                        105 + u8::try_from(index).expect("two conversations"),
                        jig_domain_people::PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(1),
                            jig_domain_contract::ops::Op::Cancel {
                                task,
                                reason: b"end conversation".as_slice().into(),
                                grace: None,
                            },
                        ),
                    );
                    world.drain()?;
                }
            }
            Action::MarkResults => {
                let through = state(world)
                    .children
                    .iter()
                    .filter_map(|&task| {
                        world
                            .store
                            .rows
                            .get(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task))))
                            .map(|_| row(world, task).result_position)
                    })
                    .max()
                    .expect("ended result");
                ask(
                    world,
                    104,
                    jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Own,
                        jig_domain_contract::ops::Op::Seen { seen: people::Seen::Results { through } },
                    ),
                );
            }
            Action::WatchQuery | Action::EndTask | Action::ReadEnded => reads::action(world, action)?,
            Action::StartStanding => standing(world),
            Action::Period(period) => {
                let task = world
                    .store
                    .rows
                    .values()
                    .find_map(|row| match row {
                        root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))
                            if row.spec.words.as_ref() == b"standing batch" =>
                        {
                            Some(row.number)
                        }
                        root::Record::Core(_) | root::Record::Observability(_) | root::Record::Infrastructure(_) => {
                            None
                        }
                    })
                    .expect("standing batch");
                finish(world, task)?;
                for _ in 0..2 {
                    world.send(crate::conformance::Entrance::Event(root::Event::Jig(core::Event::Application(
                        application::In::Period { project: 1, period, budget: 1000, next: None },
                    ))));
                    world.drain()?;
                }
            }
            Action::FillPool => pool::fill(world)?,
            Action::ShrinkPool => pool::quota(world, 1),
            Action::FinishHolder(index) => pool::finish(world, index)?,
        }
        Ok(())
    }
    #[expect(
        clippy::too_many_lines,
        reason = "each shared scenario checks its distinct ending at the outside boundary"
    )]
    fn check(world: &World, scenario: Scenario) -> Result<(), Violation> {
        let effects = world.systems.production.observed();
        let applied = effects
            .iter()
            .filter(|effect| match effect {
                production::ObservedEffect::Restart { applied, .. }
                | production::ObservedEffect::Scale { applied, .. } => *applied,
                production::ObservedEffect::Silence { .. }
                | production::ObservedEffect::Rollback { .. }
                | production::ObservedEffect::Create { .. }
                | production::ObservedEffect::TearDown { .. } => false,
            })
            .count();
        match scenario {
            Scenario::LateCopy => {
                check(applied == 1 && effects.len() == 2, "late and retried copies did not make exactly one effect")
            }
            Scenario::OtherHand => check(
                applied == 0
                    && effects
                        .iter()
                        .any(|effect| matches!(effect, production::ObservedEffect::Scale { applied: false, .. })),
                "conditional retry overwrote another hand",
            ),
            Scenario::UncertainRestarts => check(applied == 1, "uncertain entry did not settle after cold starts"),
            Scenario::ChangedJudge => check(
                applied == 1
                    && state(world).parts.iter().any(|part| matches!(part, core::CallPart::EffectDenied { .. })),
                "new effect ignored changed judge",
            ),
            Scenario::NarrowingPolicy => check(
                applied == 1
                    && world
                        .store
                        .rows
                        .values()
                        .any(|row| matches!(row, root::Record::Infrastructure(infra::Record::Proposal { .. }))),
                &format!(
                    "narrowed policy: applied {applied}, parts {:?}, answers {:?}",
                    state(world).parts,
                    state(world).answers
                ),
            ),
            Scenario::Compound => {
                check(
                    row(world, state(world).children[0]).requester == tasks::Party::Person(1),
                    "compound lost moved delegate",
                )?;
                check(
                    ended(world, state(world).children[1]) && ended(world, parent(world).0),
                    "compound lost cancellation",
                )?;
                let answers: Vec<_> = state(world)
                    .answers
                    .iter()
                    .filter(|answer| matches!(answer, people::Outcome::Compound { .. }))
                    .collect();
                check(
                    answers.len() >= 2 && answers.windows(2).all(|pair| pair[0] == pair[1]),
                    "compound retry changed keyed answer",
                )
            }
            Scenario::Grace => check(
                ended(world, parent(world).0)
                    && row(world, parent(world).0).ended_at.is_some_and(|at| at.as_nanos() >= state(world).grace_until),
                "grace cancelled before its retained deadline",
            ),
            Scenario::RunBudget => check(
                world.peers.workers.iter().map(|worker| worker.actual_spent).sum::<u64>() == 19
                    && world.peers.workers.iter().map(|worker| worker.turn_acks).sum::<u32>() == 12,
                "priced completions did not share one run allowance",
            ),
            Scenario::RacingDecisions => check(
                row(world, state(world).children[0]).revisions.spec == 1
                    && row(world, state(world).children[0]).spec.words.as_ref() == b"party choice"
                    && state(world).parts.iter().any(|part| {
                        matches!(part, core::CallPart::Moved { now: people::Moved::Spec { revision: 1 }, .. })
                    }),
                "racing amendment overwrote the selected revision",
            ),
            Scenario::ConversationEndsWhileRead => {
                let children = &state(world).children;
                check(children.len() == 2, "two conversations created")?;
                check(
                    world.store.rows.contains_key(&root::Key::Core(core::Key::People(people::Key::EndedRead {
                        party: 1,
                        task: children[0],
                    }))) && !world
                        .store
                        .rows
                        .contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(children[1])))),
                    "read markers did not follow kept and forgettable conversations",
                )
            }
            Scenario::QueryWatchedWhileTasksEnd => check(
                state(world).query_checks == 3 && state(world).query_deliveries >= 4,
                "query was not watched and paged through three task ends",
            ),
            Scenario::StandingTask => check(
                world.peers.assignments.len() == 6,
                "standing task did not create exactly one batch per funding period",
            ),
            Scenario::ShrinkingPool => pool::check_ending(world),
        }
    }
}

pub(super) fn infrastructure(peers: &mut Outside, call: &infra::SystemRequest) -> Option<Inputs> {
    let state = peers.scenario.as_mut()?;
    if let infra::SystemRequest::Apply { key, attempt, .. } = call {
        if !state.replaying && (state.late || state.hold) {
            peers.observed.push(jig_conformance::referee::Observed::Released {
                requires: vec![jig_conformance::referee::Receipt::Outbox(2, super::observations::key(*key), *attempt)],
            });
        }
        if state.late {
            state.late = false;
            state.pending.push(call.clone());
            return Some(vec![Input::Event(root::Event::Infrastructure(infra::Event::System(
                infra::SystemEvent::Applied { key: *key, attempt: *attempt, result: infra::ApplyResult::Uncertain },
            )))]);
        }
        if state.hold {
            state.pending.push(call.clone());
            return Some(Vec::new());
        }
    }
    None
}

fn standing(world: &mut World) {
    let mut authority = super::config::task_authority(10);
    authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    world.send(crate::conformance::Entrance::Event(root::Event::Jig(core::Event::Application(
        application::In::StartRecurring {
            project: 1,
            authority: super::config::task_authority(100),
            template: tasks::RecurringTemplate {
                key: 1,
                overlap: tasks::RecurringOverlap::Skip,
                batch: Box::new([tasks::New {
                    wake_mark: false,
                    recipe: None,
                    recipes: None,
                    symbols: Box::new([]),
                    charter: None,
                    cadence: None,
                    charter_scope: tasks::CharterScope::Project,
                    deadline: tasks::Deadline::Named,
                    label: 0,
                    flags: tasks::Flags::PLAIN,
                    number: 1,
                    project: 1,
                    executor: tasks::Executor::Agent { charter: 1 },
                    llm: None,
                    spec: tasks::Spec {
                        job: None,
                        asks: false,
                        words: b"standing batch".as_slice().into(),
                        parameters: Box::new([]),
                        inputs: Box::new([]),
                    },
                    contract: tasks::Contract::Report { words: 128 },
                    authority,
                    numbers: tasks::Numbers { budget: 10, spent: 0, spent_below: 0, reserved: 0 },
                    funder: tasks::Funder::Period { project: 1, period: 0 },
                    dependencies: Box::new([]),
                    holdings: Box::new([]),
                    wake: tasks::WakePolicy::DEFAULT,
                    recurring: None,
                    tracked: None,
                }]),
            },
        },
    ))));
}
