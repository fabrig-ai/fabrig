//! Scripted parties at the engine port.
use super::{Party, Peers, engine, port};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_fake_parties as parties;
use skein_lib::{Duration, ReplyTo, Time, Token};

#[must_use]
pub fn task_number(task: parties::Task) -> u64 {
    match task {
        parties::Task::Number(number) => number,
        parties::Task::Last | parties::Task::Waiting => panic!("party resolved its task reference"),
    }
}

#[must_use]
pub fn party_reply(reply: &people::Reply) -> parties::Reply {
    match reply {
        people::Reply::Signer(_) | people::Reply::Full { .. } | people::Reply::Renewed { .. } => {
            parties::Reply::Again(parties::Again::Busy)
        }
        people::Reply::SignedIn { person, sign_in, .. } => {
            parties::Reply::SignedIn { person: *person, sign_in: *sign_in }
        }
        people::Reply::Outcome(people::Outcome::Created { first: task, .. }) => parties::Reply::Started { task: *task },
        people::Reply::Outcome(people::Outcome::Said { task, message }) => {
            parties::Reply::Said { task: *task, message: *message }
        }
        people::Reply::Outcome(people::Outcome::Proposed { proposal, .. }) => {
            parties::Reply::Proposed { proposal: *proposal }
        }
        people::Reply::Outcome(people::Outcome::Stopped { task } | people::Outcome::Released { task }) => {
            parties::Reply::Changed { task: *task }
        }
        people::Reply::Again(again) | people::Reply::Outcome(people::Outcome::Again(again)) => {
            parties::Reply::Again(match again {
                people::Again::Busy | people::Again::TableFull(_) => parties::Again::Busy,
                people::Again::Full { held, room_at } => parties::Again::Full { held: *held, room_at: *room_at },
                people::Again::NotReady => parties::Again::NotReady,
            })
        }
        people::Reply::Refused(why)
        | people::Reply::Outcome(people::Outcome::Refused(people::Refused {
            at: None,
            why: people::Why::Refusal(why),
        })) => parties::Reply::Refused(party_refusal(why.clone())),
        people::Reply::SignedOut | people::Reply::Outcome(people::Outcome::SignedOut) => parties::Reply::SignedOut,
        people::Reply::Outcome(people::Outcome::ProposalDecided {
            proposer,
            proposal,
            by,
            at,
            choice,
            repeated: _,
        }) => parties::Reply::ProposalDecided {
            proposer: match proposer {
                people::Proposer::Task(number) => parties::Proposer::Task(*number),
                people::Proposer::Party(number) => parties::Proposer::Party(*number),
            },
            proposal: *proposal,
            by: *by,
            at: *at,
            choice: match choice {
                people::ProposalChoice::Accepted => parties::Choice::Accepted,
                people::ProposalChoice::Rejected => parties::Choice::Rejected,
                people::ProposalChoice::Passed => parties::Choice::Passed,
                people::ProposalChoice::Withdrawn => parties::Choice::Withdrawn,
                people::ProposalChoice::Stale => parties::Choice::Stale,
            },
        },
        people::Reply::Outcome(people::Outcome::EscalationDecided { task, revision, by, at, choice }) => {
            parties::Reply::EscalationDecided {
                task: *task,
                revision: *revision,
                by: *by,
                at: *at,
                choice: match choice {
                    people::EscalationChoice::Released => parties::Choice::Released,
                    people::EscalationChoice::Rejected => parties::Choice::Rejected,
                    people::EscalationChoice::Passed => parties::Choice::Passed,
                },
            }
        }
        people::Reply::Outcome(_) => parties::Reply::Done,
    }
}

fn party_refusal(why: people::Refusal) -> parties::Refusal {
    match why {
        people::Refusal::Unlinked { worker } => parties::Refusal::Unlinked { worker },
        people::Refusal::Concluded { at } => parties::Refusal::Concluded { at },
        people::Refusal::Judged { at, setting, why } => parties::Refusal::Judged {
            at,
            setting: match setting {
                jig_domain_people::Setting::ProjectPolicy { project } => parties::Setting::Policy(project),
                people::Setting::Charter(n) => parties::Setting::Charter(n),
                people::Setting::Template(n) => parties::Setting::Template(n),
                people::Setting::Policy(n) => parties::Setting::Policy(n),
                people::Setting::Model(n) => parties::Setting::Model(n),
                people::Setting::Worker(n) => parties::Setting::Worker(n),
                people::Setting::Provider(n) => parties::Setting::Provider(n),
                people::Setting::Rules => parties::Setting::Rules,
                people::Setting::Limits => parties::Setting::Limits,
                people::Setting::Application { kind, scope, number } => {
                    parties::Setting::Application { kind, scope, number }
                }
            },
            why,
        },
        people::Refusal::Circle { tasks, cut } => parties::Refusal::Circle { tasks, cut },
        people::Refusal::Kept { pending } => parties::Refusal::Kept { pending },
        people::Refusal::Dependency { dependency, how } => parties::Refusal::Dependency {
            dependency,
            how: match how {
                people::DependencyStatus::Done => parties::DependencyStatus::Done,
                people::DependencyStatus::Failed => parties::DependencyStatus::Failed,
                people::DependencyStatus::Cancelled => parties::DependencyStatus::Cancelled,
            },
        },
        people::Refusal::Role { held } => parties::Refusal::Role { held: held.map(people::Role::number) },
        people::Refusal::Authority { proposable, lacking } => parties::Refusal::Authority {
            proposable: match proposable {
                Some(people::Accepter::Role(_)) => Some(true),
                Some(people::Accepter::Nobody) => Some(false),
                None => None,
            },
            lacking: party_lack(lacking),
        },
        people::Refusal::Limit { which } => parties::Refusal::Limit { which: party_limit(which) },
        people::Refusal::Moved { now } => parties::Refusal::Moved { now: party_moved(now) },
        people::Refusal::Ended { how } => parties::Refusal::Ended { how: party_ending(how) },
        people::Refusal::Taken { by } => parties::Refusal::Taken { by },
        people::Refusal::NotWellFormed { why: people::Malformed::Cycle, .. } => {
            parties::Refusal::Limit { which: parties::LimitKind::Cycle }
        }
        people::Refusal::NotWellFormed {
            why: people::Malformed::AsAllowedTwice | people::Malformed::ProposedAsAllowed,
            ..
        } => parties::Refusal::Limit { which: parties::LimitKind::Batch },
        people::Refusal::NotWellFormed {
            why: people::Malformed::Conversation | people::Malformed::EndedBy | people::Malformed::Cadence,
            ..
        } => parties::Refusal::Limit { which: parties::LimitKind::Spec },
        people::Refusal::NotWaiting | people::Refusal::QuestionAnswered { .. } => parties::Refusal::NotWaiting,
        people::Refusal::NoFurther => parties::Refusal::NoFurther,
        people::Refusal::LiveTasks { .. }
        | people::Refusal::NoTerminal
        | people::Refusal::LoginUnderWay
        | people::Refusal::NotLending
        | people::Refusal::SignInRedirect { .. }
        | people::Refusal::AccountMove { .. }
        | people::Refusal::ProgramNameReserved => {
            unreachable!("fake parties ask for no account moves or declarations")
        }
        people::Refusal::Forgotten { .. }
        | people::Refusal::Stale { .. }
        | people::Refusal::Full { .. }
        | people::Refusal::NotWellFormed {
            why: people::Malformed::Settings { .. } | people::Malformed::SettingsUnchanged | people::Malformed::Running,
            ..
        }
        | people::Refusal::NameTaken
        | people::Refusal::NotWellFormed { why: people::Malformed::Name(_), .. } => {
            unreachable!("fake parties ask for no project changes")
        }
        people::Refusal::Unknown => parties::Refusal::Unknown,
        people::Refusal::Account { .. }
        | people::Refusal::Provider
        | people::Refusal::Recipe { .. }
        | people::Refusal::NotRequester { .. }
        | people::Refusal::NotAPerson { .. }
        | people::Refusal::NotOffered
        | people::Refusal::NoEscalationHolder => parties::Refusal::NotOffered,
        people::Refusal::KeyConflict => parties::Refusal::KeyConflict,
        people::Refusal::Llm { model, .. } => parties::Refusal::Llm { model },
    }
}

fn party_lack(value: people::Lack) -> parties::Lack {
    match value {
        people::Lack::Ceiling { holder, dimension, value, asked } => parties::Lack::Ceiling {
            holder: match holder {
                people::CeilingHolder::Rules => parties::CeilingHolder::Rules,
                people::CeilingHolder::Policy => parties::CeilingHolder::Policy,
                people::CeilingHolder::Role(role) => parties::CeilingHolder::Role(role),
            },
            dimension: party_ceiling_dimension(dimension),
            value,
            asked,
        },
        people::Lack::Approver => parties::Lack::Approver,
        people::Lack::Budget { needs, left } => parties::Lack::Budget { needs, left },
        people::Lack::Grant { kind } => parties::Lack::Grant { kind },
        people::Lack::Funding => parties::Lack::Funding,
        people::Lack::TaskKind { .. } => parties::Lack::TaskKind,
        people::Lack::Depth { most } => parties::Lack::Depth { most },
        people::Lack::Deadline => parties::Lack::Deadline,
        people::Lack::Tasks { left } => parties::Lack::Tasks { left },
        people::Lack::Tool => parties::Lack::Tool,
        people::Lack::Scope => parties::Lack::Scope,
        people::Lack::Models => parties::Lack::Models,
        people::Lack::HoldOwner { .. } | people::Lack::Reference => parties::Lack::Reference,
        people::Lack::ResourceAccess => parties::Lack::ResourceAccess,
        people::Lack::ResourceUnavailable => parties::Lack::ResourceUnavailable,
        people::Lack::Shape => parties::Lack::Shape,
        people::Lack::Again { required } => parties::Lack::Again { required },
        people::Lack::Account => parties::Lack::Account,
        people::Lack::Writer => parties::Lack::Writer,
        people::Lack::Required { connector, kind } => parties::Lack::Required { connector, kind },
        people::Lack::Failed { connector, kind } => parties::Lack::Failed { connector, kind },
        people::Lack::Unguarded { connector, kind } => parties::Lack::Unguarded { connector, kind },
    }
}

fn party_limit(value: people::LimitKind) -> parties::LimitKind {
    match value {
        people::LimitKind::Operations => parties::LimitKind::Operations,
        people::LimitKind::Words => parties::LimitKind::Words,
        people::LimitKind::Identity => parties::LimitKind::Identity,
        people::LimitKind::Roles => parties::LimitKind::Roles,
        people::LimitKind::Arithmetic => parties::LimitKind::Arithmetic,
        people::LimitKind::Duplicate => parties::LimitKind::Duplicate,
        people::LimitKind::Empty => parties::LimitKind::Empty,
        people::LimitKind::SettingsProposals => parties::LimitKind::SettingsProposals,
        people::LimitKind::Batch => parties::LimitKind::Batch,
        people::LimitKind::ProjectLiveTasks => parties::LimitKind::ProjectLiveTasks,
        people::LimitKind::LiveTasks => parties::LimitKind::LiveTasks,
        people::LimitKind::Tree => parties::LimitKind::Tree,
        people::LimitKind::Depth => parties::LimitKind::Depth,
        people::LimitKind::Delegates => parties::LimitKind::Delegates,
        people::LimitKind::Subscription => parties::LimitKind::Subscription,
        people::LimitKind::Dependencies => parties::LimitKind::Dependencies,
        people::LimitKind::Cycle => parties::LimitKind::Cycle,
        people::LimitKind::Spec => parties::LimitKind::Spec,
        people::LimitKind::Contract => parties::LimitKind::Contract,
        people::LimitKind::Authority => parties::LimitKind::Authority,
        people::LimitKind::Inputs => parties::LimitKind::Inputs,
        people::LimitKind::Attempts => parties::LimitKind::Attempts,
        people::LimitKind::LiveDelegates => parties::LimitKind::LiveDelegates,
        people::LimitKind::Restore => parties::LimitKind::Restore,
        people::LimitKind::Read => parties::LimitKind::Read,
        people::LimitKind::Turn => parties::LimitKind::Turn,
        people::LimitKind::HoldKind => parties::LimitKind::HoldKind,
        people::LimitKind::HoldTaken => parties::LimitKind::HoldTaken,
        people::LimitKind::Holds => parties::LimitKind::Holds,
        people::LimitKind::InboxFull => parties::LimitKind::InboxFull,
        people::LimitKind::Notes => parties::LimitKind::Notes,
        people::LimitKind::Revision => parties::LimitKind::Revision,
        people::LimitKind::Question => parties::LimitKind::Question,
        people::LimitKind::Priority => parties::LimitKind::Priority,
        people::LimitKind::Policy => parties::LimitKind::Policy,
        people::LimitKind::Resource => parties::LimitKind::Resource,
        people::LimitKind::Grace => parties::LimitKind::Grace,
        people::LimitKind::Goals => parties::LimitKind::Goals,
        people::LimitKind::Service => parties::LimitKind::Service,
        people::LimitKind::PlacedHolds => parties::LimitKind::PlacedHolds,
        people::LimitKind::ProjectPlacedHolds => parties::LimitKind::ProjectPlacedHolds,
        people::LimitKind::PartyPlacedHolds => parties::LimitKind::PartyPlacedHolds,
        people::LimitKind::Exemptions => parties::LimitKind::Exemptions,
        people::LimitKind::Projects
        | people::LimitKind::Accounts
        | people::LimitKind::HolderAccounts
        | people::LimitKind::Sources
        | people::LimitKind::SignIns => unreachable!("a fake party asks for no account"),
    }
}

fn party_moved(value: people::Moved) -> parties::Moved {
    match value {
        people::Moved::Hold { revision, reason } => parties::Moved::Hold { revision, reason: party_hold(reason) },
        people::Moved::PlacedHold { revision } | people::Moved::Spec { revision } => parties::Moved::Spec { revision },
        people::Moved::Person { revision } => parties::Moved::Person { revision },
        people::Moved::Note { revision } => parties::Moved::Note { revision },
    }
}

fn party_hold(value: people::HoldReason) -> parties::HoldReason {
    match value {
        people::HoldReason::Exceeded(exceeded) => parties::HoldReason::Exceeded(parties::Exceeded {
            bound: match exceeded.bound {
                people::Bound::Reasoning => parties::Bound::Reasoning,
                people::Bound::Metadata => parties::Bound::Metadata,
                people::Bound::Items => parties::Bound::Items,
                people::Bound::Answer => parties::Bound::Answer,
                people::Bound::Tools => parties::Bound::Tools,
                people::Bound::HistoryItems => parties::Bound::HistoryItems,
                people::Bound::History => parties::Bound::History,
                people::Bound::Window => parties::Bound::Window,
                people::Bound::Output => parties::Bound::Output,
            },
            value: exceeded.value,
        }),
        people::HoldReason::Failures { class } => parties::HoldReason::Failures { class: party_failure(class) },
        people::HoldReason::Stalled => parties::HoldReason::Stalled,
        people::HoldReason::Dependency { task } => parties::HoldReason::Dependency { task },
        people::HoldReason::Stopped => parties::HoldReason::Stopped,
        people::HoldReason::Placed { hold } => parties::HoldReason::Placed { hold },
        people::HoldReason::Drift => parties::HoldReason::Drift,
        people::HoldReason::Effects => parties::HoldReason::Effects,
        people::HoldReason::EffectFailed => parties::HoldReason::EffectFailed,
        people::HoldReason::Uncertain { entry } => parties::HoldReason::Uncertain { entry },
        people::HoldReason::Budget => parties::HoldReason::Budget,
        people::HoldReason::Deadline => parties::HoldReason::Deadline,
        people::HoldReason::HoldsWaited => parties::HoldReason::HoldsWaited,
        people::HoldReason::ResourceUnavailable => parties::HoldReason::ResourceUnavailable,
        people::HoldReason::ResourceAccess => parties::HoldReason::ResourceAccess,
        people::HoldReason::PoolLost { pool } => parties::HoldReason::PoolLost { pool },
        people::HoldReason::Procedure => parties::HoldReason::Procedure,
        people::HoldReason::Circle => parties::HoldReason::Circle,
        people::HoldReason::Waited => parties::HoldReason::Waited,
    }
}

fn party_failure(value: people::FailureClass) -> parties::FailureClass {
    match value {
        people::FailureClass::Transient => parties::FailureClass::Transient,
        people::FailureClass::Permanent => parties::FailureClass::Permanent,
        people::FailureClass::Run => parties::FailureClass::Run,
        people::FailureClass::Agent => parties::FailureClass::Agent,
        people::FailureClass::Lost => parties::FailureClass::Lost,
        people::FailureClass::Invalid => parties::FailureClass::Invalid,
        people::FailureClass::Infrastructure => parties::FailureClass::Infrastructure,
    }
}

fn party_ending(value: people::Ending) -> parties::Ending {
    match value {
        people::Ending::Done => parties::Ending::Done,
        people::Ending::Failed => parties::Ending::Failed,
        people::Ending::Cancelled { by, at } => parties::Ending::Cancelled { by: party_ending_party(by), at },
        people::Ending::Decided { by, at } => parties::Ending::Decided { by, at },
        people::Ending::Deleted => parties::Ending::Deleted,
    }
}

fn party_ending_party(value: people::Party) -> parties::EndingParty {
    match value {
        people::Party::Person(person) => parties::EndingParty::Person(person),
        people::Party::Task(task) => parties::EndingParty::Task(task),
        people::Party::Deployment { project } => parties::EndingParty::Deployment { project },
    }
}

#[must_use]
pub fn say(project: u32, task: u64, words: Box<[u8]>, release: Option<u64>) -> jig_domain_people::PartyIntent {
    match release {
        Some(revision) => {
            let mut operations = skein_lib::List::with_capacity(2);
            operations
                .push(jig_domain_contract::ops::Op::Message {
                    task,
                    words,
                    kind: jig_domain_contract::ops::MessageKind::Words,
                })
                .expect("two word and release operations");
            operations
                .push(jig_domain_contract::ops::Op::Release { task, revision, again: None })
                .expect("two word and release operations");
            jig_domain_people::PartyIntent {
                scope: jig_domain_contract::requests::ApplicationScope::Project(project),
                ops: operations,
                compound: true,
            }
        }
        None => jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Message { task, words, kind: jig_domain_contract::ops::MessageKind::Words },
        ),
    }
}

#[must_use]
pub fn closing(
    project: u32,
    task: parties::Task,
    disposals: Box<[parties::DelegateChoice]>,
) -> jig_domain_people::PartyIntent {
    let mut operations = skein_lib::List::with_capacity(u32::try_from(disposals.len() + 1).expect("scripted cohort"));
    for disposal in disposals {
        let task = task_number(disposal.task);
        let reason = b"Finish this chat.".as_slice().into();
        operations
            .push(match disposal.keep {
                parties::Keep::Cancel => jig_domain_contract::ops::Op::Cancel { task, reason, grace: None },
                parties::Keep::MakeMine => jig_domain_contract::ops::Op::Move { task, reason },
            })
            .expect("cohort room");
    }
    operations
        .push(jig_domain_contract::ops::Op::Cancel {
            task: task_number(task),
            reason: b"Finish this chat.".as_slice().into(),
            grace: Some(Duration::from_secs(5)),
        })
        .expect("chat last");
    jig_domain_people::PartyIntent {
        scope: jig_domain_contract::requests::ApplicationScope::Project(project),
        ops: operations,
        compound: true,
    }
}

fn party_ceiling_dimension(value: people::CeilingDimension) -> parties::CeilingDimension {
    match value {
        people::CeilingDimension::PeriodSpend => parties::CeilingDimension::PeriodSpend,
        people::CeilingDimension::Spend => parties::CeilingDimension::Spend,
        people::CeilingDimension::Tools => parties::CeilingDimension::Tools,
        people::CeilingDimension::Tasks => parties::CeilingDimension::Tasks,
        people::CeilingDimension::Depth => parties::CeilingDimension::Depth,
        people::CeilingDimension::Executors => parties::CeilingDimension::Executors,
        people::CeilingDimension::Grants => parties::CeilingDimension::Grants,
        people::CeilingDimension::Deadline => parties::CeilingDimension::Deadline,
        people::CeilingDimension::Notes => parties::CeilingDimension::Notes,
    }
}

impl Peers {
    pub(crate) fn poll_parties<'a>(
        &mut self,
        specs: &[Party],
        applied: u64,
        now: Time,
        store: impl FnOnce() -> super::core::Store<'a>,
    ) -> Vec<engine::engine::Event> {
        let mut events = Vec::new();
        let mut store = Some(store);
        let mut view = None;
        for (index, spec) in specs.iter().enumerate() {
            let party = &self.parties[index];
            let mark = (applied, party.person, party.role);
            if self.party_marks.get(&index) != Some(&mark) {
                let entry = if party.person.is_some() {
                    if let Some(store) = store.take() {
                        view = Some(store());
                    }
                    waiting(view.as_ref().expect("one view per party poll"), party)
                } else {
                    None
                };
                self.parties[index].waiting(entry);
                self.party_marks.insert(index, mark);
            }
            if let Some(up) = self.parties[index].tick(now) {
                events.push(self.party_event(index, up, spec));
            }
        }
        events
    }

    pub(crate) fn party(&mut self, now: u64, mut output: port::Out) -> Result<(), super::Violation> {
        self.observer.party_delivered(now, &mut output).map_err(super::finding)?;
        match output {
            port::Out::Reply { to, reply } => {
                let number = to.into_token().raw();
                self.reply(number, &reply);
                self.replies.push((number, reply));
            }
            port::Out::SignInRefused { to } => {
                self.reply(to.into_token().raw(), &people::Reply::Again(people::Again::NotReady));
            }
            port::Out::Read { reply, answer } => self.reads.push((reply.into_token().raw(), answer)),
            port::Out::Delivery { watcher, document } => self.watches.push((watcher, document)),
            _ => {}
        }
        Ok(())
    }

    fn party_event(&mut self, index: usize, up: parties::Up, spec: &Party) -> engine::engine::Event {
        self.requests.push(up.clone());
        match up {
            parties::Up::SignIn { to, provider, subject } => {
                assert!(self.party_flights.insert(to, index).is_none());
                engine::engine::Event::Party(port::In::SignIn {
                    until: None,
                    held: None,
                    reply_to: ReplyTo::new(Token::new(to)),
                    identity: people::Identity {
                        key: people::IdentityKey { provider, subject },
                        login: b"person".as_slice().into(),
                        name: b"Person".as_slice().into(),
                    },
                })
            }
            parties::Up::Request { to, sign_in, project, key, ask } => {
                assert!(self.party_flights.insert(to, index).is_none());
                let ask = match ask {
                    parties::Ask::SeeResults { through } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Own,
                        jig_domain_contract::ops::Op::Seen { seen: people::Seen::Results { through } },
                    ),
                    parties::Ask::SeeConversation { task, through } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Own,
                        jig_domain_contract::ops::Op::Seen {
                            seen: people::Seen::Conversation { task: task_number(task), through },
                        },
                    ),
                    parties::Ask::Chat { words } => create(spec, project, words, None),
                    parties::Ask::Goal { words, budget, priority, deadline } => {
                        create(spec, project, words, Some((budget, priority, deadline)))
                    }
                    parties::Ask::Say { task, words, release, .. } => say(project, task_number(task), words, release),
                    parties::Ask::Cancel { task, grace } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::Cancel {
                            task: task_number(task),
                            reason: b"cancelled".as_slice().into(),
                            grace,
                        },
                    ),
                    parties::Ask::Stop { task, reason } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::Stop { task: task_number(task), reason },
                    ),
                    parties::Ask::Release { task, revision, again } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::Release { task: task_number(task), revision, again },
                    ),
                    parties::Ask::Close { task, disposals } => closing(project, task, disposals),
                    parties::Ask::Take { task } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::TakePerson { task: task_number(task) },
                    ),
                    parties::Ask::Choose { task, revision, code, words } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::AnswerPerson {
                            task: task_number(task),
                            revision,
                            result: people::PersonResult::Verdict { code, words },
                        },
                    ),
                    parties::Ask::Decide { .. } => panic!("party resolves its visible proposal"),
                    parties::Ask::Decision { proposer, proposal, accept } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::DecideProposal {
                            proposer: match proposer {
                                parties::Proposer::Task(number) => people::Proposer::Task(number),
                                parties::Proposer::Party(number) => people::Proposer::Party(number),
                            },
                            proposal,
                            decision: if accept {
                                people::ProposalDecision::Accept
                            } else {
                                people::ProposalDecision::Reject { reason: b"not now".as_slice().into() }
                            },
                            running: None,
                        },
                    ),
                };
                engine::engine::Event::Party(port::In::Act {
                    act: Box::new({
                        let intent = ask;
                        jig_domain_contract::ops::Act {
                            by: jig_domain_contract::ops::Actor::Party {
                                reply: ReplyTo::new(Token::new(to)),
                                sign_in,
                                key,
                            },
                            scope: intent.scope,
                            ops: intent.ops,
                            compound: intent.compound,
                        }
                    }),
                    carrying: None,
                    models: Box::new([]),
                })
            }
        }
    }

    fn reply(&mut self, number: u64, reply: &people::Reply) {
        if let Some(index) = self.party_flights.remove(&number) {
            let translated = match reply {
                people::Reply::Outcome(people::Outcome::Compound { .. }) => {
                    match self
                        .requests
                        .iter()
                        .rev()
                        .find(|up| matches!(up, parties::Up::Request { to, .. } if *to == number))
                    {
                        Some(parties::Up::Request { ask: parties::Ask::Close { task, disposals }, .. }) => {
                            parties::Reply::Closed {
                                chat: task_number(*task),
                                cancelled: u32::try_from(
                                    disposals.iter().filter(|d| d.keep == parties::Keep::Cancel).count(),
                                )
                                .expect("bounded disposals"),
                                kept: u32::try_from(
                                    disposals.iter().filter(|d| d.keep == parties::Keep::MakeMine).count(),
                                )
                                .expect("bounded disposals"),
                            }
                        }
                        _ => parties::Reply::Done,
                    }
                }
                reply @ (people::Reply::Signer(_)
                | people::Reply::Full { .. }
                | people::Reply::SignedIn { .. }
                | people::Reply::SignedOut
                | people::Reply::Renewed { .. }
                | people::Reply::Outcome(_)
                | people::Reply::Refused(_)
                | people::Reply::Again(_)) => party_reply(reply),
            };
            self.parties[index].reply(number, translated);
        }
    }
}

fn create(
    spec: &Party,
    project: u32,
    words: Box<[u8]>,
    goal: Option<(u64, u32, Option<skein_lib::Wall>)>,
) -> people::PartyIntent {
    let mut member = spec.create.clone().expect("a scripted create needs the party fixture's filled template");
    member.words = words;
    if let Some((budget, priority, deadline)) = goal {
        member.budget = people::Budget::Named;
        member.authority.spend = budget;
        member.authority.deadline = deadline;
        member.flags.conversation = false;
        member.flags.listed = true;
        member.label = spec.goal_label;
        member.tracked = Some(priority);
    }
    people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(project),
        jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
    )
}

fn waiting(store: &super::core::Store<'_>, party: &parties::Party) -> Option<parties::Waiting> {
    let person = party.person?;
    for record in store.rows.values() {
        let engine::Record::Tasks(tasks::Stored::Live(task)) = record else { continue };
        if let Some(proposal) = &task.proposal {
            let visible = match proposal.state {
                tasks::ProposalState::Pending { holder: tasks::ProposalHolder::Person(holder), .. } => holder == person,
                tasks::ProposalState::Pending { holder: tasks::ProposalHolder::Policy { .. }, .. } => {
                    matches!(party.role, parties::Role::Owner | parties::Role::Maintainer)
                }
                tasks::ProposalState::Pending { .. }
                | tasks::ProposalState::Accepted { .. }
                | tasks::ProposalState::Rejected { .. }
                | tasks::ProposalState::Withdrawn => false,
            };
            if visible {
                return Some(parties::Waiting::Proposal {
                    proposer: parties::Proposer::Task(task.number),
                    proposal: proposal.number,
                });
            }
        }
        let visible = match task.executor() {
            tasks::Executor::Person(tasks::PersonAddress::Person(holder)) => holder == person,
            tasks::Executor::Person(tasks::PersonAddress::Role(role)) => role == role_number(party.role),
            tasks::Executor::Agent { .. } | tasks::Executor::Procedure { .. } | tasks::Executor::Job { .. } => false,
        };
        if visible
            && task.taken_by().is_none_or(|holder| holder == person)
            && matches!(task.phase, tasks::Phase::Active(_))
        {
            return Some(parties::Waiting::Choice { task: task.number, revision: task.revisions.person });
        }
    }
    None
}

fn role_number(role: parties::Role) -> u32 {
    match role {
        parties::Role::Owner => 0,
        parties::Role::Maintainer => 1,
        parties::Role::Member => 2,
        parties::Role::Observer => 3,
    }
}
