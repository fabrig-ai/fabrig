//! Scripted host traffic at the engine's hosts' port.
use super::{Peers, Violation, Worker, engine, finding, host, tasks, workers};
use crate::Opaque;
use crate::core::{self, Assignment};
use crate::referee::{Observed, Receipt};
use jig_domain_brief::{Core as BriefCore, GatherPlaced};
use jig_domain_contract::{ops, requests::ApplicationScope};
use jig_domain_link as link;
use skein_lib::{Duration, ReplyTo, Time, Token};
use std::collections::BTreeMap;

#[expect(clippy::large_enum_variant, reason = "an incoming engine value moves to the loop intact")]
pub(crate) enum Arrival {
    Port(engine::engine::Event),
    Opaque(Opaque, u32),
    Ended(host::Channel, Box<host::Ended>),
    Answered,
}

impl Peers {
    pub(crate) fn poll_workers(&mut self, now: Time) -> Vec<workers::Up> {
        self.workers.iter_mut().flat_map(|worker| worker.tick(now)).collect()
    }

    #[expect(clippy::too_many_lines, reason = "one translation covers the worker's complete reported vocabulary")]
    pub(crate) fn worker_event<'a>(
        &mut self,
        specs: &[Worker],
        up: workers::Up,
        store: impl FnOnce() -> core::Store<'a>,
    ) -> Arrival {
        self.upstream.push(up.clone());
        Arrival::Port(match up {
            workers::Up::Hello { channel, slots, stop_bound, hosting } => {
                let spec = specs.iter().find(|spec| spec.channel == channel).expect("configured peer worker");
                at(
                    channel,
                    host::In::Hello {
                        worker: spec.position,
                        hello: link::Hello {
                            fresh: false,
                            application: Box::new([]),
                            reads_usage: true,
                            models: false,
                            jobs: Box::default(),
                            bounds: spec.bounds.clone(),
                            slots,
                            stop_bound,
                            workstreams: Box::new([]),
                            hosting: hosting
                                .into_iter()
                                .map(|(task, attempt, answered)| link::Hosting {
                                    run: Token::new(task),
                                    attempt: Token::new(attempt),
                                    phase: if answered { link::Phase::Answered } else { link::Phase::Active },
                                })
                                .collect(),
                        },
                    },
                )
            }
            workers::Up::Lost { channel } => at(channel, host::In::Lost),
            workers::Up::Writing { channel, task, attempt } => at(
                channel,
                host::In::Up(link::LinkUp::Activity {
                    run: Token::new(task),
                    attempt: Token::new(attempt),
                    activity: link::AgentActivity::Long {
                        operation: link::Operation::Completion,
                        span: Duration::ZERO,
                    },
                }),
            ),
            workers::Up::Text { channel, task, attempt, turn, offset, text } => at(
                channel,
                host::In::Up(link::LinkUp::Piece {
                    run: Token::new(task),
                    attempt: Token::new(attempt),
                    piece: link::Piece {
                        turn,
                        retry: 0,
                        offset: u64::from(offset),
                        kind: link::LiveKind::Text,
                        bytes: text,
                    },
                }),
            ),
            workers::Up::Turn { channel, task, attempt, turn, spent, read, body, opens_window, refused } => at(
                channel,
                host::In::Up(link::LinkUp::Turn {
                    run: Token::new(task),
                    attempt: Token::new(attempt),
                    turn: link::Turn {
                        turn,
                        spent,
                        read: read.map(Token::new),
                        body,
                        opens_window,
                        refused: refusals(refused),
                    },
                }),
            ),
            workers::Up::Answer { channel, task, attempt, spent, end, read, refused } => {
                let (outcome, end) = match end {
                    workers::End::Outcome(bytes) => (bytes, None),
                    other => (Box::default(), Some(scripted_end(other))),
                };
                let ended = Box::new(host::Ended {
                    run: Token::new(task),
                    attempt: Token::new(attempt),
                    answer: host::Answer::Run(Box::new(link::RunAnswer {
                        bound: None,
                        cut: Box::new([]),
                        turns: 0,
                        spent,
                        read: read.map(Token::new),
                        refused: refusals(refused),
                        ending: link::Ending::Ended { outcome, work: link::Work { left: None, saved: None } },
                    })),
                    end,
                    saved: None,
                    invalid_saved: false,
                    invalid: false,
                    part: None,
                    stopped: jig_domain_tasks::RunStop::empty(),
                });
                return Arrival::Ended(host::Channel(Token::new(channel)), ended);
            }
            workers::Up::Call { channel, task, attempt, number, call } => {
                if let workers::Call::Opaque { name, tool, input, writes } = call {
                    self.opaque.insert((task, attempt, name.clone()), (channel, number, writes));
                    return Arrival::Opaque(
                        Opaque {
                            channel: host::Channel(Token::new(channel)),
                            run: Token::new(task),
                            attempt: Token::new(attempt),
                            name,
                            tool,
                            input,
                            writes,
                        },
                        number,
                    );
                }
                let operation = match call {
                    workers::Call::Tool { tool, input } => match tool_operation(&tool, &input) {
                        Ok(operation) => operation,
                        Err(text) => {
                            self.worker(channel).call_answer(task, attempt, number, text);
                            return Arrival::Answered;
                        }
                    },
                    other => scripted_operation(other),
                };
                let key = engine::CallKey { task, attempt, completion: number, position: 0 };
                let project = store()
                    .rows
                    .get(&engine::Key::Tasks(tasks::Key::Live(task)))
                    .and_then(|row| {
                        if let engine::Record::Tasks(tasks::Stored::Live(task)) = row {
                            Some(task.project)
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                self.call_hosts.insert(key, (channel, number));
                let reply = ReplyTo::new(Token::new(channel * 100_000 + task * 100 + u64::from(number)));
                engine::engine::Event::Hosting(host::Hosting::Act {
                    act: Box::new(ops::Act::one(
                        ops::Actor::Run { call: key, reply },
                        ApplicationScope::Project(project),
                        operation,
                    )),
                    carrying: None,
                    models: Box::new([]),
                })
            }
        })
    }

    fn worker(&mut self, channel: u64) -> &mut workers::Worker {
        self.workers.iter_mut().find(|worker| worker.channel == channel).expect("configured host")
    }

    pub(crate) fn host(
        &mut self,
        now: u64,
        host::Channel(channel): host::Channel,
        down: host::Down,
    ) -> Result<Option<engine::engine::Event>, Violation> {
        match down {
            host::Down::Assign(assignment) => {
                self.observer
                    .assigned(
                        now,
                        Assignment {
                            task: assignment.task,
                            attempt: assignment.attempt,
                            conversation: assignment.conversation,
                            resumed: !assignment.transcript.is_empty(),
                            budget: assignment.run.budget,
                            settings: assignment.run.revision,
                        },
                        &assignment.messages,
                    )
                    .map_err(finding)?;
                self.assignments.push((assignment.task, assignment.attempt));
                self.worker(channel.raw()).assign(workers::Assignment {
                    task: assignment.task,
                    attempt: assignment.attempt,
                    conversation: assignment.conversation,
                    budget: assignment.run.budget,
                    brief: scripted_brief(&assignment).into(),
                    transcript: assignment.transcript,
                    messages: assignment.messages.iter().map(scripted_message).collect(),
                });
            }
            host::Down::Message { run, attempt, word } => {
                let receipt = Receipt::Word(run.raw(), word.number);
                self.observer.observe(now, Observed::Released { requires: vec![receipt.clone()] }).map_err(finding)?;
                self.observer.observe(now, Observed::Reached(receipt)).map_err(finding)?;
                let message = scripted_message(&word);
                self.worker(channel.raw()).message_kind(run.raw(), attempt.raw(), message, word.words);
            }
            host::Down::Relayed { run, attempt, call, answer, .. } => {
                if let Some((owner, number, writes)) = self.opaque.remove(&(run.raw(), attempt.raw(), call)) {
                    if let Some(answer) = &answer {
                        self.observer.call_answer(run.raw(), attempt.raw(), answer.serial, writes).map_err(finding)?;
                    }
                    self.worker(owner).call_answer(
                        run.raw(),
                        attempt.raw(),
                        number,
                        match answer {
                            Some(answer) => match answer.answer {
                                engine::SettledAnswer::Host { body, .. } => body,
                                engine::SettledAnswer::Delivery { evidence, .. } => evidence,
                            },
                            None => b"busy".as_slice().into(),
                        },
                    );
                }
            }
            host::Down::Link(down, _) => {
                self.observer.link_delivered(now, &down).map_err(finding)?;
                let worker = self.worker(channel.raw());
                match down {
                    link::LinkDown::Sources { .. } => {
                        return Ok(Some(at(
                            channel.raw(),
                            host::In::Up(link::LinkUp::Logins { logins: Box::new([]) }),
                        )));
                    }
                    link::LinkDown::TurnKept { run, attempt, turn } => {
                        worker.acknowledge_turn(run.raw(), attempt.raw(), turn);
                    }
                    link::LinkDown::Acknowledge { run, attempt } => worker.acknowledge_answer(run.raw(), attempt.raw()),
                    link::LinkDown::Cancel { run, attempt } => worker.cancel(run.raw(), attempt.raw()),
                    _ => {}
                }
            }
            host::Down::AssignJob(_)
            | host::Down::ModelGiven(_)
            | host::Down::TurnBusy { .. }
            | host::Down::PartBusy { .. }
            | host::Down::OutputBusy { .. }
            | host::Down::Refuse { .. } => {}
        }
        Ok(None)
    }

    pub(crate) fn hosting(&mut self, now: u64, assemble: &host::Assemble) -> Result<(), Violation> {
        self.observer.assembled(now, assemble).map_err(finding)?;
        if let host::Assemble::Answer { key, part, .. } = assemble {
            if let Some((channel, number)) = self.call_hosts.remove(key) {
                self.worker(channel).call_answer(
                    key.task,
                    key.attempt,
                    number,
                    format!("{part:?}").into_bytes().into_boxed_slice(),
                );
            }
            self.calls.push(part.clone());
        }
        Ok(())
    }

    pub(crate) fn spend(&mut self, now: u64) -> Result<(), Violation> {
        let mut totals: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
        for worker in &self.workers {
            for (&(task, attempt), expense) in &worker.expenses {
                if expense.lost_turns > 0 {
                    self.observer
                        .observe(
                            now,
                            Observed::LostTurns { task, attempt, turns: expense.lost_turns, spent: expense.lost },
                        )
                        .map_err(finding)?;
                }
                let total = totals.entry(task).or_default();
                total.0 += expense.spent;
                total.1 += expense.lost;
            }
        }
        for (task, (spent, lost_bound)) in totals {
            self.observer.observe(now, Observed::Spend { task, spent, lost_bound }).map_err(finding)?;
        }
        Ok(())
    }
}

fn at(channel: u64, input: host::In) -> engine::engine::Event {
    engine::engine::Event::Host(host::Channel(Token::new(channel)), input)
}

fn refusals(values: Box<[u64]>) -> Box<[link::Refused]> {
    values
        .into_iter()
        .map(|name| link::Refused { name: Token::new(name), reason: link::MessageRefusal::TooLarge })
        .collect()
}

/// The task spec words retained in the assignment's brief, if present.
#[must_use]
pub fn scripted_brief(assignment: &engine::Assignment) -> &[u8] {
    assignment
        .brief
        .iter()
        .find_map(|section| {
            if let GatherPlaced::Core { kind: BriefCore::Task, text } = section { Some(text.as_ref()) } else { None }
        })
        .unwrap_or(&[])
}

/// The message's name and its kind as read by a scripted worker.
#[must_use]
pub fn scripted_message(word: &tasks::Word) -> workers::Message {
    workers::Message { name: word.number, result: word.kind.result().is_some() }
}

/// Decode a built-in script tool before submitting a run act. These fixture
/// bounds cover the script's JSON; the engine still applies its own act limits.
pub fn tool_operation(tool: &[u8], input: &[u8]) -> Result<ops::Op, Box<[u8]>> {
    use jig_protocol_tools::{Decoded, Limits};
    const LIMITS: Limits = Limits { input_bytes: 65_536, words: 8_192, batch: 64, depth: 32 };
    match jig_protocol_tools::decode(tool, input, &LIMITS) {
        Decoded::Act(operation) => Ok(operation),
        Decoded::Problem(problem) => Err(jig_protocol_tools::problem(tool, &problem).text),
        Decoded::NotMine => panic!("unknown jig script tool: {}", String::from_utf8_lossy(tool)),
        Decoded::Read(_) | Decoded::Settings { .. } => {
            panic!("jig script tool is not an act: {}", String::from_utf8_lossy(tool))
        }
    }
}

/// The typed operation of a semantic worker script, independent of an application's stand.
#[must_use]
pub fn scripted_operation(call: workers::Call) -> ops::Op {
    match call {
        workers::Call::Question { target, words } => {
            ops::Op::Message { task: target, kind: tasks::MessageKind::Question, words }
        }
        workers::Call::Delegate { words, budget } => ops::Op::Create {
            batch: ops::Batch::Tasks(Box::new([delegate(words, tasks::Executor::Agent { charter: 1 }, budget)])),
        },
        workers::Call::ProposeGoal { words, budget, priority } => ops::Op::Propose {
            proposed: ops::Proposed::Goal {
                goal: Box::new(delegate(words, tasks::Executor::Agent { charter: 1 }, budget)),
                priority,
            },
            reason: b"this goal needs a holder".as_slice().into(),
            as_holder: true,
        },
        workers::Call::Choose { role, first, second } => {
            let mut words = first.into_vec();
            words.extend_from_slice(b" or ");
            words.extend_from_slice(&second);
            let mut member =
                delegate(words.into_boxed_slice(), tasks::Executor::Person(tasks::PersonAddress::Role(role)), 0);
            member.authority = authority(0, false);
            member.contract = tasks::Contract::Verdict {
                choices: Box::new([
                    tasks::Verdict { fields: Box::new([]), code: 1, words: 64, followups: 0 },
                    tasks::Verdict { fields: Box::new([]), code: 2, words: 64, followups: 0 },
                ]),
            };
            ops::Op::Create { batch: ops::Batch::Tasks(Box::new([member])) }
        }
        workers::Call::Tool { .. } => unreachable!("built-in JSON is decoded before submitting the act"),
        workers::Call::Opaque { .. } => unreachable!("opaque calls go to the protocol stand"),
    }
}

fn authority(budget: u64, agent: bool) -> tasks::Authority {
    tasks::Authority {
        tools: tasks::Tools(if agent { 1023 } else { 0 }),
        models: tasks::Models::NONE,
        grants: Box::new([]),
        delegation: tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
        budget: tasks::Budget { spend: budget, deadline: None },
        notes: tasks::Scopes(0),
        note_resources: Box::new([]),
    }
}

/// A semantic worker script's answer, in the engine's task vocabulary.
/// Opaque outcomes need an application's protocol stand instead.
#[must_use]
pub fn scripted_end(end: workers::End) -> tasks::End {
    match end {
        workers::End::Finished(words) => tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words },
            cancel_delegates: false,
        },
        workers::End::Outcome(_) => panic!("an opaque worker outcome needs an application's protocol stand"),
        workers::End::Parked => tasks::End::Parked,
        workers::End::Failed(why) => tasks::End::Failed(match why {
            workers::Failure::Transient => tasks::Class::Transient,
            workers::Failure::Permanent => tasks::Class::Permanent,
            workers::Failure::Run => tasks::Class::Run,
            workers::Failure::Agent => tasks::Class::Agent,
            workers::Failure::Lost => tasks::Class::Lost,
            workers::Failure::Invalid => tasks::Class::Invalid,
        }),
    }
}

fn delegate(words: Box<[u8]>, executor: tasks::Executor, budget: u64) -> engine::Delegate {
    engine::Delegate {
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
        executor,
        spec: tasks::Spec { job: None, asks: false, words, parameters: Box::new([]), inputs: Box::new([]) },
        contract: tasks::Contract::Report { words: 128 },
        authority: authority(budget, true),
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
    }
}
