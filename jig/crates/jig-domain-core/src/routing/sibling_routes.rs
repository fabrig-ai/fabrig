//! Routes between the core's children (domain/engine/vocabulary.md, 1.4). These
//! translations use only the children's vocabularies; the application root
//! carries their events and handles the resulting store and host requests.

use alloc::boxed::Box;
use jig_domain_accounts as accounts;
use jig_domain_authority as authority;
use jig_domain_contract::ops::Op;
use jig_domain_fleet as fleet;
use jig_domain_link::{Form, Grant, GrantTable, Scheme};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, Token, Wall};

use crate::{
    CallKey, Core, Family, GoalRoute, Limits, PersonProposalRoute, RoutedCall, fresh, routing::flight::Flight,
};

pub(crate) fn fleet_grant(grant: Grant) -> Grant {
    Grant { form: fleet_form(grant.form), account: grant.account, generation: grant.generation, valid: grant.valid }
}

/// Destination of an accepted message after the task child saved it.
#[derive(Debug)]
pub enum SentRoute {
    /// A retired correlation has no caller.
    Stale,
    /// A named host call receives its durable answer.
    Call { request: Token, key: CallKey, message: u64 },
    /// A party's keyed request receives its answer from the people child.
    Person(Box<people::Event>),
}

/// The next core route after the task hub admitted a numbered batch.
#[derive(Debug)]
pub enum MadeRoute {
    /// Internal connector or deployment admission needs no keyed reply.
    Internal,
    /// The accepted goal needs its semantic proposal decision.
    Tasks(Box<tasks::Event>),
    /// A person request receives its keyed result.
    Person { event: Box<people::Event>, stubs: Box<[tasks::Stub]> },
    /// A named run call receives its batch, after remembering retained stubs.
    Delegated {
        request: Token,
        key: CallKey,
        tasks: Box<[u64]>,
        stubs: Box<[tasks::Stub]>,
        given: Option<people::Given>,
    },
}

/// One authenticated person word awaiting a durable task admission.
#[derive(Debug)]
pub struct PersonMessage {
    pub request: Token,
    pub person: u64,
    pub project: u32,
    pub task: u64,
    pub question: Option<u64>,
    pub words: Box<[u8]>,
    pub at: Wall,
}

impl Core {
    /// Number an authenticated person's word and route it to the task hub,
    /// retaining the keyed reply correlation until admission completes.
    pub fn person_message(&mut self, limits: &Limits, message: PersonMessage) -> Result<tasks::Event, people::Refusal> {
        self.person_words(limits, message, false)
    }

    /// Route talk words through message numbering and admission (standing.md, 5.6).
    pub fn person_talk(&mut self, limits: &Limits, message: PersonMessage) -> Result<tasks::Event, people::Refusal> {
        self.person_words(limits, message, true)
    }

    fn person_words(
        &mut self,
        limits: &Limits,
        message: PersonMessage,
        talk: bool,
    ) -> Result<tasks::Event, people::Refusal> {
        self.start_input();
        let PersonMessage { request, person, project, task, question, words, at } = message;
        let row = self.tasks.task(task).ok_or(people::Refusal::Unknown)?;
        if row.project != project {
            return Err(people::Refusal::Unknown);
        }
        match question {
            Some(number) => crate::acts::question(self, limits, person, crate::acts::Act::Answer, task, number)?,
            None => crate::acts::write(self, limits, person, task)?,
        }
        let Some(message) = fresh(&mut self.counters, Family::Message) else {
            return Err(people::Refusal::Limit { which: people::LimitKind::Arithmetic });
        };
        let kind = match question {
            Some(number) => tasks::MessageKind::Answer { question: number },
            None => tasks::MessageKind::Words,
        };
        let word = tasks::Word {
            number: message,
            from: tasks::Party::Person(person),
            kind,
            words,
            at,
            hits: 1,
            eligible: false,
            each: false,
            passed: None,
        };
        if let Some(question) = question
            && let Some(ticket) = self.tasks.question_ticket(task, question)
        {
            if crate::acts::at_question_offer(ticket, task, project, person, self.people.role(person, project)) {
                let request = self.fly(Flight::Saying { request, task, question: Some(question) });
                return Ok(tasks::Event::AnswerOfferedQuestion {
                    reply_to: skein_lib::ReplyTo::new(request),
                    project,
                    asker: task,
                    word,
                });
            }
            if self.person_answers || ticket.holder.is_some() || ticket.first == tasks::QuestionAnswerer::Person(person)
            {
                let notice = fresh(&mut self.counters, Family::Message)
                    .ok_or(people::Refusal::Limit { which: people::LimitKind::Arithmetic })?;
                let request = self.fly(Flight::Saying { request, task: ticket.asker, question: Some(question) });
                return Ok(tasks::Event::PersonQuestionAnswer {
                    reply_to: skein_lib::ReplyTo::new(request),
                    project,
                    asked: task,
                    person,
                    question,
                    notice,
                    word,
                });
            }
        }
        let request = self.fly(Flight::Saying { request, task, question });
        let event = match question {
            Some(_) => tasks::Event::Message {
                reply_to: skein_lib::ReplyTo::new(request),
                project,
                operation: tasks::Message { task, word },
            },
            None if talk => tasks::Event::Talk {
                reply_to: skein_lib::ReplyTo::new(request),
                project,
                operation: tasks::Message { task, word },
            },
            None => tasks::Event::AuthorizedMessage {
                reply_to: skein_lib::ReplyTo::new(request),
                project,
                operation: tasks::Message { task, word },
            },
        };
        Ok(event)
    }

    /// Project a person's durable goal proposal into the party inbox.
    #[must_use]
    pub fn person_proposal_entries(&self, row: &tasks::PersonProposal) -> Box<[people::Entry]> {
        let mut entries = List::with_capacity(self.authority.limits().roles.max(1));
        if row.action.is_settings() {
            if let Some(since) = row.state.pending_since() {
                entries
                    .push(people::Entry {
                        task: tasks::PROPOSAL_WITHOUT_TASK,
                        project: 0,
                        whom: people::Whom::Role { project: 0, role: people::Role::Owner.number() },
                        kind: people::EntryKind::Proposal {
                            proposer: people::Proposer::Party(row.proposer),
                            number: row.number,
                        },
                        at: since,
                    })
                    .expect("one owner recipient");
            }
            return entries.into_boxed();
        }
        match &row.state {
            tasks::PersonProposalState::Pending { since } => {
                if let Some(project) = self.authority.policy(row.project) {
                    for policy in &project.roles {
                        let kind = match row.action {
                            tasks::PersonAction::Settings { .. } => {
                                unreachable!("settings recipient is the deployment owner")
                            }
                            tasks::PersonAction::Batch(_) => authority::ProposalKind::Batch,
                            tasks::PersonAction::Amend { .. } => authority::ProposalKind::Amend,
                        };
                        if !policy.decides.allows(kind) {
                            continue;
                        }
                        entries
                            .push(people::Entry {
                                task: row.first(),
                                project: row.project,
                                whom: people::Whom::Role { project: row.project, role: policy.number },
                                kind: people::EntryKind::Proposal {
                                    proposer: people::Proposer::Party(row.proposer),
                                    number: row.number,
                                },
                                at: *since,
                            })
                            .expect("one entry per policy role");
                    }
                }
            }
            tasks::PersonProposalState::Rejected { .. }
            | tasks::PersonProposalState::SettingsAccepted { .. }
            | tasks::PersonProposalState::Accepted { .. }
            | tasks::PersonProposalState::Withdrawn { .. } => {}
        }
        entries.into_boxed()
    }

    /// A lost channel changes fleet topology without an external output.
    pub fn lost_channel(&mut self, env: &Env<Limits>, channel: Token) {
        self.start_input();
        let mut out = Queue::uncapped();
        super::step::step_fleet(self, env, fleet::Event::Lost { channel }, &mut out);
        assert!(out.is_empty(), "loss changes topology and deadlines without child effects");
        self.touch_deployment();
    }

    /// Route a restored task's current claim to views and the fleet, holding
    /// host adoption until the application's live-range load finishes.
    pub fn adopt(&mut self, env: &Env<Limits>, task: u64, attempt: u64, kept: u32) {
        self.start_input();
        assert!(self.unreported_restored.insert(task, attempt) == Ok(None), "one restored claim per task");
        let proof = self.proofs.get(&task).expect("restored claim proof");
        let kind = if self.workers_in_process { fleet::HostKind::Engine } else { proof.host };
        let position = match proof.worker {
            Some(number) => number.checked_sub(1),
            None => None,
        };
        let mut worked = kept > 0;
        for (key, _) in &self.call_parts {
            if key.task == task && key.attempt == attempt {
                worked = true;
            }
        }
        if proof.crossed && kind == fleet::HostKind::Worker {
            self.adopted.push(fleet::Event::Cross {
                reply_to: skein_lib::ReplyTo::new(Token::new(task)),
                run: Token::new(task),
                attempt: Token::new(attempt),
                worked,
                worker: position,
            });
            return;
        }
        let mut grants = List::with_capacity(env.limits.fleet.grants);
        let mut holds = List::with_capacity(env.limits.fleet.grants);
        for binding in &self.proofs.get(&task).expect("restored claim proof").accounts {
            let Some(source) = self.accounts.source(binding.source) else { continue };
            if source.account != binding.account {
                continue;
            }
            if source.kind == accounts::Kind::None {
                continue;
            }
            let table = match source.kind {
                accounts::Kind::Program => GrantTable::Name,
                accounts::Kind::SignIn | accounts::Kind::Key | accounts::Kind::None => GrantTable::Accounts,
            };
            holds.push(fleet::GrantName { table, account: binding.source }).expect("provider names");
            if let Some(grant) = self.accounts.source_grant(binding.source, env.now) {
                grants.push(fleet_grant(grant)).expect("provider grants");
            }
        }
        for number in &self.proofs.get(&task).expect("restored claim proof").credentials {
            holds
                .push(fleet::GrantName { table: GrantTable::Application, account: *number })
                .expect("credential name room");
            if let Some(grant) = self.accounts.credential_grant(*number, env.now) {
                grants.push(fleet_grant(grant)).expect("credential grant room");
            }
        }
        self.adopted.push(fleet::Event::Adopt {
            worker: position,
            holds: holds.into_boxed(),
            grants: grants.into_boxed(),
            kind,
            worked,
            reply_to: skein_lib::ReplyTo::new(Token::new(task)),
            run: Token::new(task),
            attempt: Token::new(attempt),
            kept,
            kept_part: self.last_part(task, attempt),
        });
    }

    /// Translate the task hub's stop into the fleet's fenced cancellation.
    #[must_use]
    pub fn stop_run(task: u64, attempt: u64) -> fleet::Event {
        fleet::Event::Cancel { run: Token::new(task), attempt: Token::new(attempt) }
    }

    /// Route a refused goal flight back to the requesting party. The hub's
    /// structural reasons are translated at the core's sibling boundary.
    pub fn goal_refused(&mut self, request: Token, why: tasks::Refusal) -> Option<people::Event> {
        self.start_input();
        let Flight::Goal { request, .. } = self.land_task(request)? else { return None };
        let outcome = super::refusals::person_task_refusal(self, None, why);
        Some(people::Event::Decided { request, outcome })
    }

    pub(crate) fn made_flight(&mut self, flight: Option<Flight>, tasks: Box<[u64]>) -> MadeRoute {
        match flight {
            Some(Flight::Goal { request, route: GoalRoute::Accepting { proposer, proposal, by } }) => {
                let row = self.tasks.person_proposal(proposer, proposal).expect("accepted party proposal");
                if let tasks::PersonAction::Batch(batch) = &row.action {
                    assert!(batch.len() == tasks.len(), "accepted batch length");
                    for (member, number) in batch.iter().zip(tasks.iter()) {
                        assert!(member.number == *number, "accepted batch made");
                    }
                }
                let token = self.fly_goal(request, GoalRoute::Deciding { proposer, proposal, by });
                MadeRoute::Tasks(Box::new(tasks::Event::DecidePersonProposal {
                    reply_to: skein_lib::ReplyTo::new(token),
                    proposer,
                    proposal,
                    by: tasks::Party::Person(by),
                    message: None,
                    decision: tasks::ProposalDecision::Accept,
                    revision: None,
                }))
            }
            Some(Flight::PersonProposal(PersonProposalRoute::Accepting {
                request,
                person,
                proposer,
                proposal,
                message,
                given,
            })) => {
                let token = self.fly_person_proposal(PersonProposalRoute::Deciding {
                    request,
                    proposer,
                    proposal,
                    by: person,
                    moved: None,
                    given,
                });
                MadeRoute::Tasks(Box::new(tasks::Event::DecideProposal {
                    reply_to: skein_lib::ReplyTo::new(token),
                    proposer,
                    proposal,
                    message: Some(message),
                    by: tasks::Party::Person(person),
                    decision: tasks::ProposalDecision::Accept,
                }))
            }
            Some(Flight::Call {
                request, route: RoutedCall::Accepting { key, proposer, proposal, message }, ..
            }) => {
                let token = self.fly_call(request, RoutedCall::Decide { key, proposal });
                MadeRoute::Tasks(Box::new(tasks::Event::DecideProposal {
                    reply_to: skein_lib::ReplyTo::new(token),
                    proposer,
                    proposal,
                    message: Some(message),
                    by: tasks::Party::Task(key.task),
                    decision: tasks::ProposalDecision::Accept,
                }))
            }
            Some(Flight::Made { request, route: super::Made { first, given, stubs, .. } }) => MadeRoute::Person {
                stubs,
                event: Box::new(people::Event::Decided {
                    request,
                    outcome: people::Outcome::Created {
                        first,
                        given,
                        last: *tasks.last().expect("nonempty created batch"),
                    },
                }),
            },
            Some(Flight::Delegating { request, route: (key, stubs, given, _) }) => {
                MadeRoute::Delegated { request, key, tasks, stubs, given }
            }
            None | Some(_) => MadeRoute::Internal,
        }
    }

    /// Translate the task child's successful person-origin proposal into the
    /// people child's keyed reply, consuming the in-flight correlation.
    pub fn person_proposed(&mut self, request: Token, proposal: u64) -> (people::Event, Box<[tasks::Stub]>) {
        self.start_input();
        let Flight::Goal { request, route: GoalRoute::Offering { proposal: named, to, stubs } } =
            self.land_task(request).expect("person proposal flight")
        else {
            return (
                people::Event::Decided { request, outcome: people::Outcome::refused(people::Refusal::Unknown) },
                Box::new([]),
            );
        };
        assert!(named == proposal, "proposal identity");
        (people::Event::Decided { request, outcome: people::Outcome::Proposed { proposal, to } }, stubs)
    }

    /// Translate the task child's person-origin proposal decision into the
    /// people child's keyed reply.
    pub fn person_proposal_decided(
        &mut self,
        request: Token,
        proposer: u64,
        number: u64,
        outcome: tasks::ProposalOutcome,
        at: Wall,
    ) -> people::Event {
        self.start_input();
        let Flight::Goal { request, route } = self.land_task(request).expect("goal decision flight") else {
            return people::Event::Decided { request, outcome: people::Outcome::refused(people::Refusal::Unknown) };
        };
        let (named, proposal, by) = match route {
            GoalRoute::Withdrawing { proposer: named, proposal, moved } => {
                assert!(named == proposer && proposal == number, "withdrawal identity");
                return people::Event::Decided {
                    request,
                    outcome: match moved {
                        Some(now) => people::Outcome::refused(people::Refusal::Moved { now }),
                        None => people::Outcome::Withdrawn { proposal: number },
                    },
                };
            }
            GoalRoute::Deciding { proposer, proposal, by } => (proposer, proposal, by),
            GoalRoute::Offering { .. } | GoalRoute::Accepting { .. } => unreachable!("proposal decision stage"),
        };
        assert!(named == proposer && proposal == number, "party decision identity");
        let choice = match outcome {
            tasks::ProposalOutcome::Accepted => people::ProposalChoice::Accepted,
            tasks::ProposalOutcome::Rejected => people::ProposalChoice::Rejected,
            tasks::ProposalOutcome::Passed => people::ProposalChoice::Passed,
            tasks::ProposalOutcome::Withdrawn => people::ProposalChoice::Withdrawn,
            tasks::ProposalOutcome::Stale => people::ProposalChoice::Stale,
        };
        people::Event::Decided {
            request,
            outcome: people::Outcome::ProposalDecided {
                proposer: people::Proposer::Party(proposer),
                proposal: number,
                by,
                at,
                choice,
                repeated: false,
            },
        }
    }

    /// Complete a task proposal decided on a person's keyed request. Other
    /// task proposal decisions continue to the named host-call route.
    pub fn task_proposal_decided_for_person(
        &mut self,
        _request: Token,
        proposer: u64,
        number: u64,
        outcome: tasks::ProposalOutcome,
        at: Wall,
        route: PersonProposalRoute,
    ) -> Option<people::Event> {
        self.start_input();
        let route = Some(route);
        match route {
            Some(PersonProposalRoute::Deciding { request: named, proposer: expected, proposal, by, moved, given })
                if expected == proposer && proposal == number =>
            {
                if let Some(now) = moved {
                    assert!(outcome == tasks::ProposalOutcome::Withdrawn, "stale proposal withdrawn");
                    return Some(people::Event::Decided {
                        request: named,
                        outcome: people::Outcome::refused(people::Refusal::Moved { now }),
                    });
                }
                if let Some(given) = given {
                    assert!(outcome == tasks::ProposalOutcome::Accepted, "creation and acceptance commit together");
                    return Some(people::Event::Decided {
                        request: named,
                        outcome: people::Outcome::Created { first: given.task, last: given.task, given: Some(given) },
                    });
                }
                let choice = match outcome {
                    tasks::ProposalOutcome::Accepted => people::ProposalChoice::Accepted,
                    tasks::ProposalOutcome::Rejected => people::ProposalChoice::Rejected,
                    tasks::ProposalOutcome::Passed => people::ProposalChoice::Passed,
                    tasks::ProposalOutcome::Withdrawn => people::ProposalChoice::Withdrawn,
                    tasks::ProposalOutcome::Stale => people::ProposalChoice::Stale,
                };
                Some(people::Event::Decided {
                    request: named,
                    outcome: people::Outcome::ProposalDecided {
                        proposer: people::Proposer::Task(proposer),
                        proposal: number,
                        by,
                        at,
                        choice,
                        repeated: false,
                    },
                })
            }
            Some(PersonProposalRoute::Deciding { .. } | PersonProposalRoute::Accepting { .. }) => {
                unreachable!("matching person proposal decision")
            }
            None => None,
        }
    }

    /// Number one subscribed state notice and route it back to the task hub.
    pub fn notice(
        &mut self,
        task: u64,
        subscription: u64,
        target: u64,
        state: tasks::NoticeState,
        words: Box<[u8]>,
        at: Wall,
    ) -> tasks::Event {
        self.start_input();
        let number = fresh(&mut self.counters, Family::Message).expect("notification number admitted");
        tasks::Event::Notice {
            task,
            word: tasks::Word {
                number,
                from: tasks::Party::Task(target),
                kind: tasks::MessageKind::Notice { subscription, target, state },
                words,
                at,
                hits: 1,
                eligible: false,
                each: false,
                passed: None,
            },
        }
    }

    /// Number one due subscription timer and route it back to the task hub.
    pub fn notice_timer(&mut self, task: u64, subscription: u64, at: Wall) -> tasks::Event {
        self.start_input();
        let number = fresh(&mut self.counters, Family::Message).expect("timer number admitted");
        tasks::Event::Notice {
            task,
            word: tasks::Word {
                number,
                from: tasks::Party::Task(task),
                kind: tasks::MessageKind::Timer { subscription },
                words: Box::new([]),
                at,
                hits: 1,
                eligible: false,
                each: false,
                passed: None,
            },
        }
    }

    /// Keep an offered committed word in a preparing run's brief and route
    /// the terminal to the caller who asked the task child to send it.
    pub fn sent(
        &mut self,
        request: Token,
        task: u64,
        word: &tasks::Word,
        inbox_messages: u32,
        tasks: u32,
    ) -> SentRoute {
        self.start_input();
        let held = if let Some(passed) = word.passed { passed.requester } else { false };
        let offered = match self.contexts.get(&task) {
            Some(context) => !held && tasks::offered(word, super::run::parts::preparation_offered(self, context)),
            None => false,
        };
        if offered && let Some(context) = self.contexts.get_mut(&task) {
            let capacity = inbox_messages
                .checked_add(tasks.checked_mul(2).expect("two decision kinds per task"))
                .expect("validated virtual proposal room");
            let mut inbox = List::with_capacity(capacity);
            for old in &context.inbox {
                inbox.push(old.clone()).expect("accepted inbox count");
            }
            inbox.push(word.clone()).expect("accepted inbox count");
            context.inbox = inbox.into_boxed();
            context.last_message = word.number;
        }
        match self.land_task(request) {
            Some(Flight::Call { request, route: RoutedCall::Message(key), .. }) => {
                SentRoute::Call { request, key, message: word.number }
            }
            Some(Flight::Saying { request, task: named, question }) => {
                assert!(named == task, "person message admitted to its named destination");
                let outcome = match question {
                    None => people::Outcome::Said { task, message: word.number },
                    Some(question) => {
                        let asked =
                            match self.people.pending_operation(self.people_request(request).expect("party route")) {
                                Some(Op::Message {
                                    task,
                                    kind: jig_domain_contract::ops::MessageKind::Answer { .. },
                                    ..
                                }) => *task,
                                Some(_) | None => task,
                            };
                        people::Outcome::QuestionAnswered { task: asked, question, message: word.number }
                    }
                };
                SentRoute::Person(Box::new(people::Event::Decided { request, outcome }))
            }
            Some(_) | None => SentRoute::Stale,
        }
    }
}

fn fleet_form(form: Form) -> Form {
    match form {
        Form::Credential(scheme) => Form::Credential(match scheme {
            Scheme::Bearer => Scheme::Bearer,
            Scheme::Key => Scheme::Key,
        }),
        Form::Application => Form::Application,
        Form::Program(name) => Form::Program(name),
    }
}
