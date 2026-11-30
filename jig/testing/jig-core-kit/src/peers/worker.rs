use super::{Peers, Store, authority, core, delegate, end_value, root, tasks, workers};
use jig_domain_contract::ops;
use jig_domain_link::{Hello, Hosting, Phase};
use skein_lib::{Duration, ReplyTo, Token};
impl Peers {
    pub fn worker_event(&mut self, store: &Store, up: workers::Up) -> root::Event {
        self.upstream.push(up.clone());
        match up {
            workers::Up::Hello { channel, slots, stop_bound, hosting } => root::Event::Link {
                channel: Token::new(channel),
                link: root::link::Event::Hello {
                    worker: u32::try_from(
                        self.workers
                            .iter()
                            .position(|worker| worker.channel == channel)
                            .expect("configured peer worker"),
                    )
                    .expect("bounded peer membership"),

                    hello: Hello {
                        fresh: false,
                        reads_usage: true,
                        jobs: Box::default(),
                        bounds: jig_test_profile::fixtures::bounds(),
                        slots,
                        stop_bound,
                        workstreams: Box::new([]),
                        hosting: hosting
                            .into_iter()
                            .map(|(task, attempt, answered)| Hosting {
                                run: Token::new(task),
                                attempt: Token::new(attempt),
                                phase: if answered { Phase::Answered } else { Phase::Active },
                            })
                            .collect(),
                    },
                },
            },
            workers::Up::Lost { channel } => {
                root::Event::Link { channel: Token::new(channel), link: root::link::Event::Lost }
            }
            workers::Up::Writing { channel, task, attempt } => root::Event::Link {
                channel: Token::new(channel),
                link: root::link::Event::Up(jig_domain_link::LinkUp::Activity {
                    run: Token::new(task),
                    attempt: Token::new(attempt),
                    activity: jig_domain_link::AgentActivity::Long {
                        operation: jig_domain_link::Operation::Completion,
                        span: Duration::ZERO,
                    },
                }),
            },
            workers::Up::Text { channel, task, attempt, turn, offset, text } => piece(
                Token::new(channel),
                task,
                attempt,
                jig_domain_link::Piece {
                    turn,
                    retry: 0,
                    offset: u64::from(offset),
                    kind: jig_domain_link::LiveKind::Text,
                    bytes: text,
                },
            ),
            workers::Up::Turn { channel, task, attempt, turn, spent, read, body, opens_window, refused } => {
                root::Event::Turn {
                    channel: Token::new(channel),
                    task,
                    attempt,
                    turn,
                    cumulative: spent,
                    read,
                    transcript: body,
                    opens_window,
                    refused,
                }
            }
            workers::Up::Answer { channel, task, attempt, spent, end, read, refused } => root::Event::Answer {
                channel: Token::new(channel),
                task,
                attempt,
                cumulative: spent,
                end: end_value(end),
                read,
                refused,
            },
            workers::Up::Call { channel, task, attempt, number, call } => self.worker_call(
                store,
                core::CallKey { task, attempt, completion: number, position: 0 },
                channel,
                number,
                call,
            ),
        }
    }
    fn worker_call(
        &mut self,
        store: &Store,
        key: core::CallKey,
        channel: u64,
        number: u32,
        call: workers::Call,
    ) -> root::Event {
        self.call_hosts.insert(key, (channel, number));
        let to = ReplyTo::new(Token::new(channel * 100_000 + key.task * 100 + u64::from(number)));
        let project = match store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(key.task)))) {
            Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task)))) => task.project,
            _ => 0, // A late call whose task has left the live store cannot pass its proof.
        };
        match call {
            workers::Call::Question { target, words } => root::Event::Engine(crate::fixtures::run_act(
                key,
                to,
                project,
                ops::Op::Message { task: target, kind: tasks::MessageKind::Question, words },
                None,
            )),
            workers::Call::Delegate { words, budget } => root::Event::Engine(crate::fixtures::run_act(
                key,
                to,
                project,
                ops::Op::Create {
                    batch: ops::Batch::Tasks(Box::new([delegate(
                        words,
                        tasks::Executor::Agent { charter: 1 },
                        budget,
                    )])),
                },
                None,
            )),
            workers::Call::Opaque { name, tool, input, writes } => {
                self.opaque.insert((key.task, key.attempt, name.clone()), (channel, number));
                self.call_hosts.remove(&key);
                self.protocol.arrival(
                    Token::new(channel),
                    Token::new(key.task),
                    Token::new(key.attempt),
                    crate::protocol::ObservedCall { name, tool, input, writes },
                    Some(number),
                    Duration::from_secs(1),
                )
            }
            workers::Call::ProposeGoal { words, budget, priority } => root::Event::Engine(crate::fixtures::run_act(
                key,
                to,
                project,
                ops::Op::Propose {
                    proposed: ops::Proposed::Goal {
                        goal: Box::new(delegate(words, tasks::Executor::Agent { charter: 1 }, budget)),
                        priority,
                    },
                    reason: b"this goal needs a holder".as_slice().into(),
                    as_holder: true,
                },
                None,
            )),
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
                root::Event::Engine(crate::fixtures::run_act(
                    key,
                    to,
                    project,
                    ops::Op::Create { batch: ops::Batch::Tasks(Box::new([member])) },
                    None,
                ))
            }
        }
    }
}

/// A live piece on the worker link currently carrying the run.
#[must_use]
pub fn piece(channel: Token, task: u64, attempt: u64, piece: jig_domain_link::Piece) -> root::Event {
    root::Event::Link {
        channel,
        link: root::link::Event::Up(jig_domain_link::LinkUp::Piece {
            run: Token::new(task),
            attempt: Token::new(attempt),
            piece,
        }),
    }
}
