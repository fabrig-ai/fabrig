//! Short walking scripts share the core world's store and loop (domain/engine/world.md, 1).
use super::{ReplyTo, Token, World, core, people, root, tasks};
use jig_domain_contract as jig;
use jig_domain_contract::ops;
use jig_domain_core::engine::host::Assemble;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    Chat,
    Goal,
    Batch,
}

/// The walking peer's observations and script position; it owns no driver.
#[derive(Debug)]
pub struct Walking {
    pub sign_in: Option<u64>,
    pub chat: Option<u64>,
    pub assignment: Option<root::Assignment>,
    pub turn_acks: u32,
    pub answer_acks: u32,
    pub results: u32,
    pub procedure: Option<u64>,
    pub batch_refusals: u32,
    scenario: Scenario,
    delegated: bool,
    goal_answer_sent: bool,
}
impl Walking {
    pub(super) fn new(scenario: Scenario) -> Self {
        Self {
            sign_in: None,
            chat: None,
            assignment: None,
            turn_acks: 0,
            answer_acks: 0,
            results: 0,
            procedure: None,
            batch_refusals: 0,
            scenario,
            delegated: false,
            goal_answer_sent: false,
        }
    }
    pub(super) fn tick(&mut self, world: &mut World) {
        if self.scenario == Scenario::Goal
            && self.delegated
            && !self.goal_answer_sent
            && let Some(procedure) = self.procedure
            && world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(procedure))))
        {
            let assignment = self.assignment.as_ref().expect("goal worker was assigned");
            self.goal_answer_sent = true;
            world.events.push_back(root::Event::Turn {
                opens_window: false,
                refused: Box::new([]),
                channel: Token::new(7),
                task: assignment.task,
                attempt: assignment.attempt,
                turn: 1,
                read: None,
                cumulative: 3,
                transcript: b"procedure finished".as_slice().into(),
            });
        }
    }
}
impl Walking {
    #[expect(clippy::too_many_lines, reason = "one script handles each externally observed delivery")]
    pub(super) fn delivered(&mut self, world: &mut World, delivery: root::Delivery) {
        match delivery {
            root::Delivery::Link { channel, down: jig_domain_link::LinkDown::Sources { sources } } => {
                assert!(sources.is_empty(), "walking worker source fixture");
                world.events.push_back(root::Event::Link {
                    channel,
                    link: root::link::Event::Up(jig_domain_link::LinkUp::Logins { logins: Box::new([]) }),
                });
            }
            root::Delivery::Projection { connector, feed } => {
                if feed.closing {
                    world.events.push_back(root::Event::connector_up(
                        connector,
                        jig::Up::Projections(jig::projections::Up::Settled { goal: feed.goal.number }),
                    ));
                }
            }

            root::Delivery::Store(load) => world.store.ask(jig_test_store::StoreOut::Engine(load)),
            root::Delivery::Party(core::engine::party::Out::Reply {
                reply: people::Reply::SignedIn { sign_in, .. },
                ..
            }) => {
                self.sign_in = Some(sign_in);
                let intent = jig_test_profile::fixtures::create_chat(&world.creating, 1, 0, b"hello".as_slice().into());
                let project = intent.project();
                let Some(jig_domain_contract::ops::Op::Create {
                    batch: jig_domain_contract::ops::Batch::People(mut batch),
                }) = intent.ops.into_boxed().into_iter().next()
                else {
                    unreachable!()
                };
                // This walking peer compares a judged result with its store commit.
                let member = &mut batch[0];
                member.flags.conversation = false;
                if matches!(self.scenario, Scenario::Goal | Scenario::Batch) {
                    member.words = b"complete procedure".as_slice().into();
                    member.flags.listed = true;
                    member.label = jig_client_test_records::GOAL;
                    member.tracked = Some(1);
                    member.budget = people::Budget::Named;
                    member.authority.spend = 100;
                }
                let ask = jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(project),
                    jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
                );
                world.events.push_back(root::Event::Engine(core::Event::Party(core::engine::party::In::Act {
                    act: Box::new({
                        let intent = ask;
                        jig_domain_contract::ops::Act {
                            by: jig_domain_contract::ops::Actor::Party {
                                reply: ReplyTo::new(Token::new(102)),
                                sign_in,
                                key: [5; 16],
                            },
                            scope: intent.scope,
                            ops: intent.ops,
                            compound: intent.compound,
                        }
                    }),
                    carrying: None,
                    models: Box::new([]),
                })));
            }
            root::Delivery::Party(core::engine::party::Out::Reply {
                reply: people::Reply::Outcome(people::Outcome::Created { first: task, .. }),
                ..
            }) => {
                self.chat = Some(task);
                assert!(
                    world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)))),
                    "party saw task only after commit"
                );
            }
            root::Delivery::Assigned { channel, assignment } => {
                assert_eq!(channel, Token::new(7));
                assert!(
                    world
                        .store
                        .rows
                        .contains_key(&root::Key::Core(core::Key::Core(core::CoreKey::RunProof(assignment.task))))
                );
                let task = assignment.task;
                let attempt = assignment.attempt;
                self.assignment = Some(assignment);
                match self.scenario {
                    Scenario::Chat => world.events.push_back(root::Event::Turn {
                        opens_window: false,
                        refused: Box::new([]),
                        channel,
                        task,
                        attempt,
                        turn: 1,
                        read: None,
                        cumulative: 3,
                        transcript: b"answer".as_slice().into(),
                    }),
                    Scenario::Goal | Scenario::Batch => {
                        let authority = tasks::Authority {
                            tools: tasks::Tools(0),
                            models: tasks::Models::NONE,
                            grants: Box::new([]),
                            delegation: tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
                            budget: tasks::Budget { spend: 0, deadline: None },
                            notes: tasks::Scopes(0),
                            note_resources: Box::new([]),
                        };
                        self.delegated = true;
                        let delegate = core::Delegate {
                            wake_mark: false,
                            recipe: None,
                            recipes: None,
                            charter: None,
                            charter_scope: jig_domain_tasks::CharterScope::Project,
                            deadline: jig_domain_tasks::Deadline::Named,
                            label: 0,
                            flags: jig_domain_tasks::Flags::PLAIN,
                            tracked: None,
                            budget: jig_domain_people::Budget::Named,
                            executor: tasks::Executor::Procedure { connector: 1, code: 1 },
                            spec: tasks::Spec {
                                job: None,
                                asks: false,
                                words: b"run the check".as_slice().into(),
                                parameters: Box::new([]),
                                inputs: Box::new([]),
                            },
                            contract: tasks::Contract::Report { words: 0 },
                            authority,
                            llm: None,
                            symbolic_grants: Box::new([]),
                            dependencies: Box::new([]),
                            wake: Some(tasks::WakePolicy::DEFAULT),
                        };
                        let batch = match self.scenario {
                            Scenario::Goal => vec![delegate].into_boxed_slice(),
                            Scenario::Batch => vec![delegate.clone(), delegate].into_boxed_slice(),
                            Scenario::Chat => unreachable!("chat does not delegate"),
                        };
                        world.events.push_back(world.run_act(
                            core::CallKey { task, attempt, completion: 1, position: 0 },
                            ReplyTo::new(Token::new(104)),
                            ops::Op::Create { batch: ops::Batch::Tasks(batch) },
                            None,
                        ));
                    }
                }
            }
            root::Delivery::Procedure { task, connector, code, context, .. } => {
                self.procedure = Some(task);
                world.events.push_back(root::Event::Connector {
                    number: connector,
                    event: root::procedure_input(&context, code, jig_test_connector_kit::path(1, 1)),
                });
            }
            root::Delivery::Assemble(Assemble::Answer { part: core::CallPart::Delegated(tasks), .. }) => {
                assert_eq!(tasks.len(), 1);
                self.procedure = Some(tasks[0].task);
            }
            root::Delivery::Assemble(Assemble::Answer {
                part: core::CallPart::DelegationDenied { findings, .. },
                ..
            }) => {
                assert_eq!(self.scenario, Scenario::Batch);
                assert!(!findings.is_empty(), "worker receives a reason for the atomic refusal");
                self.batch_refusals += 1;
            }
            root::Delivery::Assemble(Assemble::Answer { part: core::CallPart::DelegationRefused(problem), .. }) => {
                assert_eq!(self.scenario, Scenario::Batch);
                assert_eq!(problem.why, tasks::Refusal::Batch);
                self.batch_refusals += 1;
            }
            root::Delivery::Message { channel, task: run, attempt, word } => {
                assert_eq!(word.from, tasks::Party::Task(self.procedure.expect("delegated child")));
                world.events.push_back(root::Event::Answer {
                    read: None,
                    refused: Box::new([]),
                    channel,
                    task: run,
                    attempt,
                    cumulative: 3,
                    end: tasks::End::Finished {
                        result: tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() },
                        cancel_delegates: false,
                    },
                });
            }
            root::Delivery::Link { channel, down: jig_domain_link::LinkDown::TurnKept { run, attempt, turn } } => {
                assert_eq!(channel, Token::new(7));
                assert!(
                    world.store.rows.contains_key(&root::Key::Core(core::Key::Core(core::CoreKey::Turn {
                        task: run.raw(),
                        attempt: attempt.raw(),
                        turn,
                    }))),
                    "worker saw ACK only after turn committed"
                );
                self.turn_acks += 1;
                world.events.push_back(root::Event::Answer {
                    read: None,
                    refused: Box::new([]),
                    channel,
                    task: run.raw(),
                    attempt: attempt.raw(),
                    cumulative: 3,
                    end: tasks::End::Finished {
                        result: tasks::TaskResult::Report { raised: Box::new([]), words: b"done".as_slice().into() },
                        cancel_delegates: false,
                    },
                });
            }
            root::Delivery::Link { down: jig_domain_link::LinkDown::Acknowledge { .. }, .. } => self.answer_acks += 1,
            root::Delivery::Party(core::engine::party::Out::Result { task, words, .. }) => {
                assert!(world.store.rows.contains_key(&root::Key::Core(core::Key::Tasks(tasks::Key::Ended(task)))));
                assert_eq!(words.as_ref(), b"done");
                self.results += 1;
            }
            root::Delivery::ApplicationDocument { .. }
            | root::Delivery::ApplicationRead { .. }
            | root::Delivery::Link { down: jig_domain_link::LinkDown::Grant { .. }, .. }
            | root::Delivery::Party(
                // The application's use of need arrivals is its own.
                core::engine::party::Out::NeedArrived { .. }
                | core::engine::party::Out::Delivery { .. }
                | core::engine::party::Out::WatchEnded { .. },
            ) => {}
            other @ (root::Delivery::AssignedJob { .. }
            | root::Delivery::Link { .. }
            | root::Delivery::ProjectMade { .. }
            | root::Delivery::EngineApplication(_)
            | root::Delivery::Host { .. }
            | root::Delivery::CallBusy { .. }
            | root::Delivery::CallAnswer { .. }
            | root::Delivery::Party(_)
            | root::Delivery::Assemble(_)
            | root::Delivery::Hosting(_)
            | root::Delivery::Connector(..)
            | root::Delivery::Resume(_)
            | root::Delivery::ConnectorLoad { .. }
            | root::Delivery::System { .. }
            | root::Delivery::Application { .. }
            | root::Delivery::LostRead { .. }) => {
                panic!("unhandled walking delivery {other:?}: {:?}", world.trace)
            }
        }
    }
}
