//! Scripted peers consume each root delivery in order.
use super::{Fault, ReplyTo, StoreOut, Token, World, connector, core, people, root};
use jig_domain_contract as jig;
use jig_domain_core::engine::application;
use jig_domain_core::engine::host::Assemble;
use jig_domain_core::engine::store as engine_store;
use jig_domain_link::{Login, LoginState};
use jig_test_domain::test_support as domain_test;
impl World {
    #[expect(clippy::too_many_lines, reason = "one exhaustive delivery handler drives the script's independent peers")]
    pub(super) fn delivered(&mut self, mut delivery: root::Delivery) -> Result<(), String> {
        self.observer.delivered(self.wall, &mut delivery)?;
        match delivery {
            root::Delivery::Store(
                out @ (engine_store::Out::Switch
                | engine_store::Out::Load { range: engine_store::Range::Start { .. }, .. }),
            ) => {
                self.start_load(out);
                return Ok(());
            }
            root::Delivery::ConnectorLoad { number, after } => {
                self.connector_load(number, after);
                return Ok(());
            }
            _ => {}
        }
        let internal_read = matches!(&delivery, root::Delivery::Store(engine_store::Out::Load { range: engine_store::Range::Read(range), .. }) if range.party == 0);
        if !internal_read
            && !matches!(delivery, root::Delivery::System { .. } | root::Delivery::LostRead { .. })
            && let Some(mut walking) = self.walking.take()
        {
            walking.delivered(self, delivery);
            self.walking = Some(walking);
            return Ok(());
        }
        if let Some(offers) = &mut self.offers {
            offers.delivered(&mut delivery);
        }
        if let Some(watches) = &mut self.watches {
            watches.released(&delivery, self.store.applied);
        }
        if let Some(peer) = &mut self.client_peer {
            match peer.capture(self.store.applied, delivery) {
                Ok(()) => return Ok(()),
                Err(unowned) => delivery = unowned,
            }
        }
        if let Some(peers) = &mut self.peers {
            peers.delivered(&delivery);
            if let root::Delivery::Party(core::engine::party::Out::Reply { to, reply }) = delivery {
                let token = to.into_token();
                self.people_replies.push((token, reply.clone()));
                peers.reply(ReplyTo::new(token), &reply);
                self.people_answers.push(reply);
                return Ok(());
            }
        }
        match delivery {
            root::Delivery::Link { channel, down: jig_domain_host::LinkDown::Pause { mode } } => {
                self.worker_pauses.push((channel, mode));
            }
            root::Delivery::Link { channel, down: jig_domain_host::LinkDown::ReadUsage { read, source } } => {
                self.usage_reads.push((channel, read, source));
            }
            root::Delivery::Link { channel, down: jig_domain_link::LinkDown::ReadList { read, endpoint, grant } } => {
                self.list_reads.push(crate::lists::Reading { channel, read, endpoint, grant });
            }
            root::Delivery::Resume(_) | root::Delivery::Connector(..) => {
                unreachable!("the root resumes its held start continuation")
            }
            root::Delivery::ProjectMade { project, .. } => self.project_made.push((self.store.applied, project)),
            root::Delivery::EngineApplication(application::Out::Acted { to, outcome }) => {
                self.act_answers.push((to.into_token(), outcome));
            }
            root::Delivery::Link { down: jig_domain_link::LinkDown::Sources { .. }, .. } if self.hold_logins => {}
            root::Delivery::Link { channel, down: jig_domain_link::LinkDown::Sources { sources } } => {
                self.events.push_back(root::Event::Link {
                    channel,
                    link: root::link::Event::Up(jig_domain_link::LinkUp::Logins {
                        logins: sources
                            .iter()
                            .map(|source| Login { name: *source, state: LoginState::Usable, email: None })
                            .collect(),
                    }),
                });
            }
            root::Delivery::ApplicationRead { reply, number, answer } => {
                if let Some(reads) = &mut self.reads {
                    reads.application_replied(reply, number, answer, &self.store);
                }
            }
            root::Delivery::Party(core::engine::party::Out::Read { reply, answer }) => {
                if let Some(reads) = &mut self.reads {
                    reads.replied(reply, answer, &self.store);
                }
            }
            root::Delivery::Store(load @ engine_store::Out::Load { range: engine_store::Range::Window { .. }, .. }) => {
                self.load_window(load);
            }
            root::Delivery::Store(engine_store::Out::Load { load, range: engine_store::Range::Read(range) }) => {
                let requests = if range.party == 0 {
                    assert!(self.internal_reads.insert(load), "one internal erasure load");
                    vec![StoreOut::Engine(engine_store::Out::Load { load, range: engine_store::Range::Read(range) })]
                } else if let Some(reads) = &mut self.reads {
                    reads.load(load, *range, &self.store)
                } else {
                    vec![StoreOut::Engine(engine_store::Out::Load { load, range: engine_store::Range::Read(range) })]
                };
                for request in requests {
                    self.store.ask(request);
                }
            }
            root::Delivery::Store(load @ engine_store::Out::Load { range: engine_store::Range::Notes(_), .. }) => {
                self.store.ask(StoreOut::Engine(load));
            }
            root::Delivery::Store(load) => self.point_load(load),
            root::Delivery::ConnectorLoad { .. } => unreachable!("start loads routed above"),
            root::Delivery::Party(
                core::engine::party::Out::Applied { .. }
                | core::engine::party::Out::ApplicationDelivery { .. }
                | core::engine::party::Out::ApplicationWatchEnded { .. },
            ) => {
                panic!("root assembles connector outcomes before journaling")
            }
            root::Delivery::Application { to, number, outcome } => {
                self.application_answers.push((to.into_token(), number, outcome));
            }
            root::Delivery::Party(core::engine::party::Out::CarriedUnused { number }) => {
                let before = self
                    .people_answers
                    .len()
                    .checked_add(self.application_answers.len())
                    .and_then(|count| count.checked_add(self.act_answers.len()));
                self.carried_unused.push((before.expect("bounded story answers"), number));
            }
            root::Delivery::Projection { connector, feed } => {
                if feed.closing && !self.hold_projection_settlements {
                    self.events.push_back(root::Event::connector_up(
                        connector,
                        jig::Up::Projections(jig::projections::Up::Settled { goal: feed.goal.number }),
                    ));
                }
                self.projections.push((self.commits.len(), connector, *feed));
            }

            root::Delivery::CallBusy { channel, task, attempt, name } => {
                self.protocol.forget_relay(channel, task, attempt, &name);
                self.busy_calls.push(name);
            }
            root::Delivery::Host { down: core::engine::host::Down::TurnBusy { run, attempt, turn }, .. } => {
                self.busy_turns.push((run.raw(), attempt.raw(), turn));
            }
            notice @ (root::Delivery::EngineApplication(
                application::Out::Drained | application::Out::Restarting { .. },
            )
            | root::Delivery::Party(core::engine::party::Out::WatchEnded { .. })
            | root::Delivery::Link {
                down: jig_domain_link::LinkDown::Acknowledge { .. } | jig_domain_link::LinkDown::TurnKept { .. },
                ..
            }) => {
                self.stop_deliveries.push(notice);
            }
            root::Delivery::EngineApplication(application::Out::Read { .. }) => {}
            root::Delivery::EngineApplication(_) => unreachable!("only held application reports are released"),
            root::Delivery::CallAnswer { channel, task, attempt, name, call, .. } => {
                self.protocol.forget_relay(channel, task, attempt, &name);
                self.host_answers.push((name, call));
            }
            root::Delivery::Message { task, attempt, word, .. } => {
                self.inbound_runs.push((task, attempt, word.number));
                self.inbound.push(word);
            }
            root::Delivery::Assigned { assignment, .. } => {
                self.last_read = None;
                self.assignments.push((assignment.task, assignment.attempt));
                self.assignment_transcripts.push(super::AssignedTranscript {
                    task: assignment.task,
                    attempt: assignment.attempt,
                    turns: assignment.transcript.clone(),
                    messages: assignment.messages.clone(),
                });
                self.assigned = Some(assignment);
            }
            root::Delivery::AssignedJob { channel, job, .. } => {
                self.jobs.push((channel, job));
            }
            root::Delivery::Link { channel, down: jig_domain_link::LinkDown::Grant { run, attempt, grant } } => {
                self.grant_delivered(channel, run, attempt, grant);
            }
            root::Delivery::Host { channel, down: core::engine::host::Down::ModelGiven(given) } => {
                self.given_models.push((channel.0, *given));
            }
            root::Delivery::Link { channel, down: down @ jig_domain_link::LinkDown::ModelGiven { .. } } => {
                self.model_answers.push((channel, down));
            }
            root::Delivery::Link { down: jig_domain_link::LinkDown::Cancel { run, attempt }, .. } => {
                self.cancellations.push((run.raw(), attempt.raw()));
            }
            root::Delivery::Procedure { task, step, connector: number, code, context } => {
                self.procedure = Some(task);
                self.procedure_inputs.push((step, number, code, context.clone()));
                if self.hold_procedures {
                    return Ok(());
                }
                self.events.push_back(root::Event::Connector {
                    number,
                    event: root::procedure_input(&context, code, jig_test_connector_kit::path(1, 1)),
                });
            }
            root::Delivery::LostRead { connector, resource, call, .. } => {
                if self.hold_lost_reads {
                    self.pending_lost_reads.push((connector, resource, call));
                    return Ok(());
                }
                let event = self.systems[usize::from(connector - 1)].answer(call, Fault::None);
                self.queue_system_answer(connector, event, Some(resource));
            }
            root::Delivery::System {
                connector: number,
                call: connector::SystemRequest::ReadFact { resource, observed },
            } => {
                let call = connector::SystemRequest::ReadFact { resource, observed };
                if !domain_test::core_mut(&mut self.domain).caught_up(number) {
                    self.restart_reads.insert(number);
                }
                self.pending_reads.push((number, call));
            }
            root::Delivery::System { connector: number, call } => {
                if let connector::SystemRequest::Apply { entry, key, .. } = &call {
                    assert!(self.store.rows.values().any(|row| matches!(row, root::Record::Connector { number: owner, record: connector::Record::Outbox(row) } if *owner == number && row.number == *entry && row.key == *key)), "system sees only a committed outbox attempt");
                    assert_eq!(key.deployment, [31; 16]);
                }
                if self.hold_lookups && matches!(call, connector::SystemRequest::Look { .. }) {
                    self.pending_lookups.push((number, call));
                    return Ok(());
                }
                if self.hold_writes && matches!(call, connector::SystemRequest::Apply { .. }) {
                    self.pending_writes.push((number, call));
                    return Ok(());
                }
                let event = self.systems[usize::from(number - 1)].answer(call, Fault::None);
                self.queue_system_answer(number, event, None);
            }
            root::Delivery::Party(core::engine::party::Out::Reply {
                reply: reply @ people::Reply::SignedIn { sign_in, .. },
                to,
            }) => {
                self.people_replies.push((to.into_token(), reply.clone()));
                let initial = self.sign_in.is_none();
                self.sign_in = Some(sign_in);
                self.people_answers.push(reply);
                if !initial {
                    return Ok(());
                }
                self.events.push_back(root::Event::Engine(core::Event::Party(core::engine::party::In::Act {
                    act: Box::new({
                        let intent = self.initial_ask.clone();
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
            root::Delivery::Assemble(Assemble::Answer { to, key, part, .. }) => {
                let token = to.into_token();
                assert!(
                    self.store.rows.contains_key(&root::Key::Core(core::Key::Core(core::CoreKey::Call(key)))),
                    "state-changing answer has its committed record"
                );
                if self.lose_answer {
                    self.lost_answers += 1;
                } else {
                    if let Some(event) = self
                        .peers
                        .as_mut()
                        .map_or(&mut self.protocol, |peers| &mut peers.protocol)
                        .answer(token, key, &part, true)
                    {
                        self.events.push_back(event);
                    }
                    self.answers.push((token, key, part));
                }
            }
            root::Delivery::Party(core::engine::party::Out::Reply { to, reply }) => {
                self.people_replies.push((to.into_token(), reply.clone()));
                self.people_answers.push(reply);
            }
            root::Delivery::Party(core::engine::party::Out::NeedArrived { party, project, task, needs, .. }) => {
                self.need_arrivals.push((party, project, task, needs));
            }
            root::Delivery::Link { channel, down: jig_domain_link::LinkDown::OutputKept { run, attempt, output } } => {
                self.output_kept.push((channel, run, attempt, output));
            }
            root::Delivery::ApplicationDocument { .. }
            | root::Delivery::Link { .. }
            | root::Delivery::Host { .. }
            | root::Delivery::Party(_) => {}
            root::Delivery::Assemble(_) => unreachable!("the root holds only decided host answers"),
            root::Delivery::Hosting(_) => panic!("root releases its fleet continuations internally"),
        }
        Ok(())
    }
}
