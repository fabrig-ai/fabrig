//! Independent escalation obligations from the two people and worker scripts.
//! Reads only submitted boundaries and atomic store evidence, never root/child
//! private state.

use jig_domain_brief as brief;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::Token;
use std::collections::{BTreeMap, BTreeSet};
use temper_engine_domain::{Assignment, EscalationDecisionRecord, Key, Record, TerminalRecord, Write};
use temper_engine_domain::{BriefBody as Body, BriefKind as Kind};

/// Independently supplied opening words.
pub const QUESTION: &[u8] = b"retry held chat";

/// Independently supplied successful second-attempt result.
pub const REPORT: &[u8] = b"released report";

fn same_decision(actual: &tasks::Escalation, expected: &tasks::Escalation) -> bool {
    match (actual, expected) {
        (
            tasks::Escalation::Waiting { revision: current, holder: actual, .. },
            tasks::Escalation::Waiting { revision: named, holder: expected, .. },
        ) => current == named && actual == expected,
        _ => actual == expected,
    }
}

/// Bounded rejection script, retained while held.
pub const REASON: &[u8] = b"keep held";

/// Finite outside choices, without live role administration or delegates
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Story {
    /// Requester releases revision one.
    Release,

    /// Requester passes; second owner releases final-role revision two.
    PassRelease,

    /// Requester rejects and leaves the chat held.
    Reject,

    /// Final-role release wins over the other owner's rejection.
    RaceRelease,

    /// Final-role rejection wins over the other owner's release.
    RaceReject,
}

impl Story {
    /// Whether the outside script ends with a report or a durable rejection
    #[must_use]
    pub const fn succeeds(self) -> bool {
        matches!(self, Story::Release | Story::PassRelease | Story::RaceRelease)
    }

    /// Whether revision one moves to the final policy role.
    #[must_use]
    pub const fn passes(self) -> bool {
        matches!(self, Story::PassRelease | Story::RaceRelease | Story::RaceReject)
    }
}

#[derive(Clone, Hash, Debug)]
struct AskReply {
    person: u64,
    key: [u8; 16],
    ask: jig_domain_people::PartyIntent,
    terminal: ExpectedTerminal,
}

#[derive(Clone, Hash, Debug)]
enum ExpectedTerminal {
    Outcome(people::Outcome),
    KeyConflict { saved_intent: people::PartyIntent, saved_outcome: people::Outcome },
}

/// Outside observer of exactly the scripted people, decisions and worker costs.
/// It owns obligations, not a second live task/authority model
#[derive(Clone, Hash, Debug)]
pub struct Referee {
    story: Story,
    people: [Option<u64>; 2],
    task: Option<u64>,
    assignments: Vec<u64>,
    claims: BTreeSet<u64>,
    unplaced_claims: BTreeSet<u64>,
    /// Scripted winners in decision order. Passing keeps the hold's revision,
    /// so the order, not the revision, names a decision.
    offers: BTreeMap<u64, (u64, people::EscalationDecision)>,
    /// Archived decisions in the same order; a later one at the same revision
    /// replaces the earlier row in the store.
    archives: BTreeMap<u64, EscalationDecisionRecord>,
    terminals: BTreeSet<u64>,
    acknowledgements: BTreeSet<u64>,
    asks: BTreeMap<Token, AskReply>,
    reads: BTreeMap<Token, (u64, tasks::Escalation)>,
    read_terminals: BTreeSet<Token>,
    busy_asks: BTreeSet<Token>,
    start_replies: u32,
    results: u32,
}

fn task(rows: &BTreeMap<Key, Record>, number: u64) -> Option<&tasks::TaskRecord> {
    for key in [tasks::Key::Live(number), tasks::Key::Ended(number)] {
        if let Some(Record::Core(jig_domain_core::Record::Tasks(
            tasks::Stored::Live(record) | tasks::Stored::Ended(record),
        ))) = rows.get(&Key::Core(jig_domain_core::Key::Tasks(key)))
        {
            return Some(record.as_ref());
        }
    }
    None
}

fn saved_task(writes: &[Write], number: u64) -> Option<&tasks::TaskRecord> {
    for write in writes {
        if let Write::Save(Record::Core(jig_domain_core::Record::Tasks(
            tasks::Stored::Live(record) | tasks::Stored::Ended(record),
        ))) = write
            && record.number == number
        {
            return Some(record.as_ref());
        }
    }
    None
}

fn held(record: &tasks::TaskRecord) -> bool {
    record.phase
        == (tasks::Phase::Held {
            why: tasks::Hold::Failures(tasks::Class::Run),
            was: tasks::Was::Active(tasks::Active::Due),
            source: None,
        })
}

fn choice(decision: &people::EscalationDecision) -> people::EscalationChoice {
    match decision {
        people::EscalationDecision::Release => people::EscalationChoice::Released,
        people::EscalationDecision::Reject { .. } => people::EscalationChoice::Rejected,
        people::EscalationDecision::Pass => people::EscalationChoice::Passed,
    }
}

impl Referee {
    /// No identities or obligations exist until boundary stimuli/terminals occur
    #[must_use]
    pub fn new(story: Story) -> Referee {
        Referee {
            story,
            people: [None, None],
            task: None,
            assignments: Vec::new(),
            claims: BTreeSet::new(),
            unplaced_claims: BTreeSet::new(),
            offers: BTreeMap::new(),
            archives: BTreeMap::new(),
            terminals: BTreeSet::new(),
            acknowledgements: BTreeSet::new(),
            asks: BTreeMap::new(),
            reads: BTreeMap::new(),
            read_terminals: BTreeSet::new(),
            busy_asks: BTreeSet::new(),
            start_replies: 0,
            results: 0,
        }
    }

    /// Register the exact keyed ask and independently expected terminal before
    /// dispatch, including stale winners and refusals (jig's domain/people/acts.md,
    /// section 1).
    pub fn ask(
        &mut self,
        to: Token,
        person: u64,
        key: [u8; 16],
        ask: jig_domain_people::PartyIntent,
        outcome: people::Outcome,
    ) {
        assert!(
            self.asks.insert(to, AskReply { person, key, ask, terminal: ExpectedTerminal::Outcome(outcome) }).is_none(),
            "one fresh reply right per script ask"
        );
    }

    /// Register an immediate key-conflict refusal and freeze the existing saved
    /// request/outcome; no new answered key is expected (jig's domain/people/acts.md,
    /// section 1).
    pub fn key_conflict(
        &mut self,
        rows: &BTreeMap<Key, Record>,
        to: Token,
        person: u64,
        key: [u8; 16],
        ask: jig_domain_people::PartyIntent,
    ) {
        let Some(Record::Core(jig_domain_core::Record::People(people::Stored::Answer {
            intent: saved_intent,
            outcome,
            ..
        }))) =
            rows.get(&Key::Core(jig_domain_core::Key::People(people::Key::Answer(people::RequestKey { person, key }))))
        else {
            panic!("key-conflict probe follows its durable winning answer");
        };
        assert_ne!(saved_intent.as_ref(), &ask.clone(), "conflicting probe changes the request under the original key");
        let terminal = ExpectedTerminal::KeyConflict {
            saved_intent: saved_intent.as_ref().clone(),
            saved_outcome: outcome.clone(),
        };
        assert!(self.asks.insert(to, AskReply { person, key, ask, terminal }).is_none(), "fresh conflict reply right");
    }

    /// Register one expected current held view before a named authenticated read
    pub fn read(&mut self, to: Token, person: u64, escalation: tasks::Escalation) {
        assert!(!self.read_terminals.contains(&to), "a retry requires a fresh named read right");
        assert!(self.reads.insert(to, (person, escalation)).is_none(), "one fresh reply right per named read");
    }

    /// Register the scripted semantic winner of the decision numbered `stage`;
    /// race losers never become a second expected mutation.
    pub fn offer(&mut self, stage: u64, by: u64, decision: people::EscalationDecision) {
        assert!(self.offers.insert(stage, (by, decision)).is_none(), "one scripted winner per decision");
    }

    fn next_stage(&self) -> u64 {
        skein_lib::len_u64(self.archives.len()) + 1
    }

    /// Check one sign-in's durable identity and session before retaining its name.
    ///
    /// # Errors
    /// Rejects missing/wrong identity or session, and duplicate terminals
    /// (jig's domain/people/README.md, section 3 and domain/people/acts.md).
    pub fn signed_in(
        &mut self,
        rows: &BTreeMap<Key, Record>,
        index: usize,
        person: u64,
        sign_in: u64,
    ) -> Result<(), &'static str> {
        if index >= 2 || self.people[index].is_some() {
            return Err("duplicate or unscripted sign-in");
        }
        let expected = temper_engine_domain_forge::user_key(1, 7 + u64::try_from(index).expect("two identities"));
        if !matches!(rows.get(&Key::Core(jig_domain_core::Key::People(people::Key::Person(person)))), Some(Record::Core(jig_domain_core::Record::People(people::Stored::Person { number, identity }))) if *number == person && identity.key == expected)
        {
            return Err("sign-in before exact durable identity");
        }
        if !matches!(rows.get(&Key::Core(jig_domain_core::Key::People(people::Key::SignIn(sign_in)))), Some(Record::Core(jig_domain_core::Record::People(people::Stored::SignIn { person: owner, .. }))) if *owner == person)
        {
            return Err("sign-in before exact durable session");
        }
        self.people[index] = Some(person);
        Ok(())
    }

    /// Check the sole chat task and atomic keyed creation reply.
    ///
    /// # Errors
    /// Rejects duplicate starts or mismatched requester/question/answer
    /// (jig's domain/people/acts.md, section 1).
    pub fn started(&mut self, rows: &BTreeMap<Key, Record>, number: u64) -> Result<(), &'static str> {
        if self.start_replies != 0 {
            return Err("chat-start terminal twice");
        }
        let person = self.people[0].ok_or("start before requester sign-in")?;
        let record = task(rows, number).ok_or("start before durable task")?;
        if record.requester != tasks::Party::Person(person) || record.spec.words.as_ref() != QUESTION {
            return Err("start differs from requester script");
        }
        if !matches!(rows.get(&Key::Core(jig_domain_core::Key::People(people::Key::Answer(people::RequestKey { person, key: [5; 16] })))), Some(Record::Core(jig_domain_core::Record::People(people::Stored::Answer { intent, outcome, .. }))) if intent.as_ref() == &crate::walking::as_report(crate::walking::chat(1, QUESTION)) && *outcome == (people::Outcome::Created { first: number, last: number, given: Some(people::Given { task: number, amount: 500 }) }))
        {
            return Err("start without its atomic keyed answer");
        }
        self.task = Some(number);
        self.start_replies += 1;
        Ok(())
    }

    /// Check real committed claims/briefs, with fresh attempt counters and no
    /// assignment while held.
    ///
    /// # Errors
    /// Rejects early, duplicate, wrong-task or stale-price assignments
    /// (jig's domain/engine/executors.md, section 1).
    pub fn assigned(&mut self, rows: &BTreeMap<Key, Record>, assignment: &Assignment) -> Result<(), &'static str> {
        if self.task != Some(assignment.task) {
            return Err("assignment for another task");
        }
        let count = self.assignments.len();
        if count >= 2 || (count == 1 && !self.story.succeeds()) || self.assignments.contains(&assignment.attempt) {
            return Err("unexpected or duplicate assignment");
        }
        let record = task(rows, assignment.task).ok_or("assignment before committed task")?;
        if record.attempt != assignment.attempt
            || !matches!(record.phase, tasks::Phase::Active(tasks::Active::Claimed { attempt } | tasks::Active::Running { attempt }) if attempt == assignment.attempt)
        {
            return Err("assignment before exact durable claim");
        }
        let expected_tries = tasks::Tries::NONE;
        if record.numbers.spent != if count == 0 { 0 } else { 3 }
            || record.run_spent() != 0
            || record.turn() != 0
            || record.tries() != expected_tries
        {
            return Err("fresh attempt reused expense or failure counters");
        }
        if !matches!(rows.get(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(assignment.task)))), Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(proof)))) if proof.attempt == assignment.attempt && proof.turn.is_none() && proof.terminal.is_none())
        {
            return Err("assignment without fresh root proof");
        }
        let granted = match assignment.grants.as_ref() {
            [grant] => grant.account == 1 && grant.generation == 1,
            _ => false,
        };
        if assignment.charter != 1 || !granted {
            return Err("assignment without configured grant");
        }
        let section = assignment.sections.first().ok_or("missing real task brief")?;
        let Body::Text(bytes) = &section.body else {
            return Err("brief task section unread");
        };
        if section.kind != Kind::Core(brief::Core::Task)
            || !bytes.windows(QUESTION.len()).any(|part| part == QUESTION)
            || !bytes.windows(b"Report: at most 128 bytes".len()).any(|part| part == b"Report: at most 128 bytes")
        {
            return Err("brief differs from actual chat contract");
        }
        if self.assignments.last().is_some_and(|old| assignment.attempt <= *old) {
            return Err("attempt identity did not advance");
        }
        self.assignments.push(assignment.attempt);
        Ok(())
    }

    /// Check atomic cohorts, prices and one immutable archive per offered winner.
    ///
    /// # Errors
    /// Rejects split hold/decision/terminal transactions, duplicate keys/effects,
    /// bad prices or unscripted decision evidence.
    #[expect(clippy::too_many_lines, reason = "one outside pass checks each independent atomic evidence family")]
    pub fn commit(&mut self, writes: &[Write]) -> Result<(), &'static str> {
        let mut keys = BTreeSet::new();
        for write in writes {
            if !keys.insert(write.key()) {
                return Err("same key twice in escalation transaction");
            }
        }
        for write in writes {
            if let Write::Save(Record::Core(jig_domain_core::Record::People(people::Stored::Answer { outcome: people::Outcome::EscalationDecided { task, revision, by, .. }, .. }))) = write
                && !self.archives.values().any(|archive| archive.revision == *revision && archive.by == *by)
                && !writes.iter().any(|write| matches!(write, Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::EscalationDecision(archive)))) if archive.task == *task && archive.revision == *revision)) {
                return Err("keyed decision outcome without same-transaction archive");
            }
            if let Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(_)))) =
                write
            {
                return Err("unscripted transcript in terminal-only worker story");
            }
            if let Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(record)))) = write {
                // The decision this row shows: a final one, or the pass that
                // moved it to the final role (the first decision).
                let decided =
                    match &record.escalation {
                        tasks::Escalation::Unheld { revision } | tasks::Escalation::Rejected { revision, .. }
                            if *revision != 0 =>
                        {
                            Some((self.next_stage(), *revision))
                        }
                        tasks::Escalation::Waiting {
                            revision, holder: tasks::EscalationHolder::Role { .. }, ..
                        } if self.archives.is_empty() => Some((1, *revision)),
                        tasks::Escalation::Unheld { .. }
                        | tasks::Escalation::Routing { .. }
                        | tasks::Escalation::Waiting { .. }
                        | tasks::Escalation::Rejected { .. } => None,
                    };
                if let Some((stage, revision)) = decided
                    && self.offers.contains_key(&stage) && !self.archives.contains_key(&stage)
                    && !writes.iter().any(|write| matches!(write, Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::EscalationDecision(archive)))) if archive.task == record.number && archive.revision == revision)) {
                    return Err("semantic decision without same-transaction archive");
                }
                if let tasks::Phase::Active(tasks::Active::Claimed { attempt }) = record.phase {
                    if !writes.iter().any(|write| matches!(write, Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(proof)))) if proof.task == record.number && proof.attempt == attempt && proof.turn.is_none() && proof.terminal.is_none())) {
                        return Err("claimed task without same-transaction fresh proof");
                    }
                    self.claims.insert(attempt);
                }
            }
            if let Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Terminal(
                terminal,
            )))) = write
            {
                let Some(index) = self.assignments.iter().position(|attempt| *attempt == terminal.attempt) else {
                    self.unplaced_terminal(writes, terminal)?;
                    continue;
                };
                if Some(terminal.task) != self.task {
                    return Err("terminal names another task");
                }
                let record =
                    saved_task(writes, terminal.task).ok_or("terminal without same-transaction task charge")?;
                if index == 0 {
                    if terminal.cumulative != 3
                        || terminal.end != tasks::End::Failed(tasks::Class::Run)
                        || record.numbers.spent != 3
                        || record.run_spent() != 3
                        || !held(record)
                        || !matches!(record.escalation, tasks::Escalation::Waiting {
                            revision: 1,
                            holder: tasks::EscalationHolder::Person(person), ..
                        } if person == self.people[0].ok_or("hold before identity")?)
                    {
                        return Err("failure charge and routed hold are not atomic");
                    }
                    if record.tries().run != 1 {
                        return Err("retry-zero failure history differs from script");
                    }
                    if !writes.iter().any(|write| matches!(write, Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(proof)))) if proof.task == terminal.task && proof.attempt == terminal.attempt && proof.terminal.as_deref() == Some(terminal))) { return Err("held failure and root proof are not atomic"); }
                } else {
                    if terminal.cumulative != 2
                        || terminal.end
                            != (tasks::End::Finished {
                                result: tasks::TaskResult::Report { raised: Box::new([]), words: REPORT.into() },
                                cancel_delegates: false,
                            })
                        || record.numbers.spent != 5
                        || record.run_spent() != 2
                        || record.phase
                            != tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
                                raised: Box::new([]),
                                words: REPORT.into(),
                            }))
                    {
                        return Err("final attempt was not charged once on lifetime expense");
                    }
                    if !writes.iter().any(|write| matches!(write, Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ledger(pool)))) if pool.funder == record.funder && pool.numbers.spent_below == 5 && pool.numbers.reserved == 0)) { return Err("final expense and funding posting are not atomic"); }
                    if !writes.contains(&Write::Erase(Key::Core(jig_domain_core::Key::Core(
                        jig_domain_core::CoreKey::RunProof(record.number),
                    )))) {
                        return Err("final proof retirement is not atomic");
                    }
                }
                if !self.terminals.insert(terminal.attempt) {
                    return Err("worker terminal committed twice");
                }
            }
            if let Write::Save(Record::Core(jig_domain_core::Record::Core(
                jig_domain_core::CoreRecord::EscalationDecision(archive),
            ))) = write
            {
                if self.archives.values().any(|kept| kept == archive) {
                    return Err("semantic revision archived twice");
                }
                let stage = self.next_stage();
                let (by, decision) = self.offers.get(&stage).ok_or("unscripted archive decision")?;
                if Some(archive.task) != self.task
                    || archive.project != 1
                    || Some(archive.requester) != self.people[0]
                    || archive.by != *by
                    || archive.decision != *decision
                {
                    return Err("archive differs from scripted winner");
                }
                let record = saved_task(writes, archive.task).ok_or("decision archive without semantic task change")?;
                let semantic = match decision {
                    people::EscalationDecision::Release => {
                        record.escalation == (tasks::Escalation::Unheld { revision: archive.revision })
                            && !held(record)
                            && record.tries() == tasks::Tries::NONE
                    }
                    people::EscalationDecision::Reject { reason } => {
                        held(record)
                            && record.escalation
                                == (tasks::Escalation::Rejected {
                                    revision: archive.revision,
                                    by: tasks::EscalationDecider::Person(*by),
                                    reason: reason.clone(),
                                })
                    }
                    people::EscalationDecision::Pass => {
                        held(record)
                            && matches!(record.escalation, tasks::Escalation::Waiting {
                                revision,
                                holder: tasks::EscalationHolder::Role { project: 1, role: 0 }, ..
                            } if revision == archive.revision)
                    }
                };
                if !semantic || record.numbers.spent != 3 {
                    return Err("decision semantic change differs from archived choice");
                }
                let atomic = writes.iter().any(|write| match write {
                    Write::Save(Record::Core(jig_domain_core::Record::People(people::Stored::Answer { key, intent, outcome, .. }))) => {
                        matches!(intent.single(), Some(jig_domain_contract::ops::Op::DecideEscalation { task, revision, decision: asked })
                            if key.person == *by && intent.scope == people::ApplicationScope::Project(1) && *task == archive.task
                                && *revision == archive.revision && *asked == *decision
                                && undated(outcome.clone()) == (people::Outcome::EscalationDecided {
                                    task: archive.task, revision: archive.revision, by: *by,
                                    at: skein_lib::Wall::EPOCH, choice: choice(decision),
                                }))
                    }
                    Write::DropHistory { .. } | Write::Output { .. } | Write::DropTranscript { .. } | Write::Opening(_) | Write::Wires | Write::CopySettingsRevision(_) | Write::Save(_) | Write::Erase(_) => false,
                });
                if !atomic {
                    return Err("archive semantic change and keyed outcome are not one transaction");
                }
                if self.archives.insert(stage, archive.clone()).is_some() {
                    return Err("semantic decision archived twice");
                }
            }
        }
        Ok(())
    }

    fn unplaced_terminal(&mut self, writes: &[Write], terminal: &TerminalRecord) -> Result<(), &'static str> {
        if Some(terminal.task) != self.task
            || !self.claims.contains(&terminal.attempt)
            || terminal.cumulative != 0
            || terminal.end != tasks::End::Refused
        {
            return Err("unassigned claim did not retire as an unpriced refusal");
        }
        let record = saved_task(writes, terminal.task).ok_or("unassigned refusal without atomic task state")?;
        if record.attempt != terminal.attempt
            || record.numbers.spent != 3
            || record.run_spent() != 0
            || record.turn() != 0
            || record.tries() != tasks::Tries::NONE
            || record.last_answer() != Some(terminal.attempt)
            || !matches!(record.phase, tasks::Phase::Active(tasks::Active::BackingOff { .. }))
        {
            return Err("unassigned refusal spent a try or changed accepted expense");
        }
        if !writes.iter().any(|write| matches!(write, Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(proof)))) if proof.task == terminal.task && proof.attempt == terminal.attempt && proof.turn.is_none() && proof.terminal.as_deref() == Some(terminal))) {
            return Err("unassigned refusal and canonical proof are not atomic");
        }
        if writes.iter().any(|write| {
            matches!(write, Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ledger(_)))))
        }) {
            return Err("unassigned refusal changed the authentic funding ledger");
        }
        if !self.unplaced_claims.insert(terminal.attempt) {
            return Err("unassigned claim retired twice");
        }
        Ok(())
    }

    /// Count durable claims whose assignment never escaped and whose canonical
    /// refusal preserved expense without spending a try (jig's domain/engine/executors.md,
    /// section 4; jig's domain/tasks/lifecycle-holds.md, section 1).
    #[must_use]
    pub fn unplaced_claims(&self) -> usize {
        self.unplaced_claims.len()
    }

    /// Check outcome replies against their durable answers and immediate key-conflict
    /// refusals against the unchanged original answer; historical losers retain the winner.
    ///
    /// # Errors
    /// Rejects unsolicited/duplicate replies, changed winner or missing durability
    /// (jig's domain/people/acts.md, section 1).
    pub fn replied(
        &mut self,
        rows: &BTreeMap<Key, Record>,
        to: Token,
        reply: people::Reply,
    ) -> Result<(), &'static str> {
        let expected = self.asks.get(&to).ok_or("unsolicited or duplicate keyed terminal")?;
        let Some(Record::Core(jig_domain_core::Record::People(people::Stored::Answer {
            intent, outcome: saved, ..
        }))) = rows.get(&Key::Core(jig_domain_core::Key::People(people::Key::Answer(people::RequestKey {
            person: expected.person,
            key: expected.key,
        }))))
        else {
            return Err("keyed terminal before durable answer");
        };
        match &expected.terminal {
            ExpectedTerminal::KeyConflict { saved_intent, saved_outcome } => {
                if reply != people::Reply::Refused(people::Refusal::KeyConflict) {
                    return Err("key conflict requires the immediate refusal wrapper");
                }
                if intent.as_ref() == &expected.ask.clone() || intent.as_ref() != saved_intent || saved != saved_outcome
                {
                    return Err("key conflict changed the original durable winner");
                }
            }
            ExpectedTerminal::Outcome(outcome) => {
                let people::Reply::Outcome(replied) = reply else {
                    return Err("keyed terminal differs from independently expected outcome wrapper");
                };
                if undated(replied.clone()) != undated(outcome.clone()) {
                    return Err("keyed terminal differs from independently expected outcome wrapper");
                }
                if intent.as_ref() != &expected.ask.clone() || *saved != replied {
                    return Err("keyed terminal and durable answer differ");
                }
                if let people::Outcome::EscalationDecided { task, revision, by, choice: answer, .. } = *outcome {
                    let Some(Record::Core(jig_domain_core::Record::Core(
                        jig_domain_core::CoreRecord::EscalationDecision(archive),
                    ))) = rows.get(&Key::Core(jig_domain_core::Key::Core(
                        jig_domain_core::CoreKey::EscalationDecision { task, revision },
                    )))
                    else {
                        return Err("decision reply before durable archive");
                    };
                    if archive.by != by || choice(&archive.decision) != answer {
                        return Err("reply changed archived race winner");
                    }
                }
            }
        }
        self.asks.remove(&to);
        Ok(())
    }

    /// Consume a retryable named query's terminal and track its fresh reply right.
    ///
    /// # Errors
    /// Rejects an unsolicited terminal, a non-busy reply, or a reused reply right.
    pub fn ask_refused(&mut self, to: Token, reply: &people::Reply, retry: Token) -> Result<(), &'static str> {
        if !matches!(reply, people::Reply::Again(_) | people::Reply::Outcome(people::Outcome::Again(_))) {
            return Err("named query pressure requires an unsaved retry answer");
        }
        if to == retry || self.asks.contains_key(&retry) || self.busy_asks.contains(&retry) {
            return Err("named query retry requires a fresh right");
        }
        let expected = self.asks.remove(&to).ok_or("unsolicited named query pressure terminal")?;
        assert!(self.busy_asks.insert(to));
        assert!(self.asks.insert(retry, expected).is_none());
        Ok(())
    }

    /// Count the named queries that consumed Busy and retried with a fresh right.
    #[must_use]
    pub fn busy_asks(&self) -> usize {
        self.busy_asks.len()
    }

    /// Whether the person's expected held chat is now durable: the core owns
    /// reading it, so the scripted person sees it in its durable row.
    ///
    /// # Errors
    /// Rejects an unsolicited view, or a held chat seen before its charge is durable.
    pub fn viewed(&mut self, rows: &BTreeMap<Key, Record>, to: Token) -> Result<bool, &'static str> {
        let (_, expected) = self.reads.get(&to).ok_or("unsolicited or duplicate escalation view")?;
        let Some(number) = self.task else { return Ok(false) };
        let Some(record) = task(rows, number) else { return Ok(false) };
        if !held(record) || !same_decision(&record.escalation, expected) {
            return Ok(false);
        }
        if record.numbers.spent != 3 || record.run_spent() != 3 {
            return Err("held view preceded routed priced durability");
        }
        self.reads.remove(&to);
        self.read_terminals.insert(to);
        Ok(true)
    }

    /// Check one ACK per scripted worker terminal after durable evidence.
    ///
    /// # Errors
    /// Rejects duplicates, wrong fences or an ACK preceding its charge
    /// (jig's domain/engine/executors.md, section 4).
    pub fn acknowledged(
        &mut self,
        rows: &BTreeMap<Key, Record>,
        number: u64,
        attempt: u64,
    ) -> Result<(), &'static str> {
        if Some(number) != self.task
            || !self.terminals.contains(&attempt)
            || !rows.contains_key(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Terminal {
                task: number,
                attempt,
            })))
        {
            return Err("worker ACK before exact durable terminal");
        }
        let index =
            self.assignments.iter().position(|known| *known == attempt).ok_or("ACK names unscripted attempt")?;
        let expected_end = if index == 0 {
            tasks::End::Failed(tasks::Class::Run)
        } else {
            tasks::End::Finished {
                result: tasks::TaskResult::Report { raised: Box::new([]), words: REPORT.into() },
                cancel_delegates: false,
            }
        };
        let expected_cumulative = if index == 0 { 3 } else { 2 };
        if !matches!(rows.get(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Terminal { task: number, attempt }))), Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Terminal(terminal)))) if terminal.task == number && terminal.attempt == attempt && terminal.cumulative == expected_cumulative && terminal.end == expected_end)
        {
            return Err("worker ACK has changed durable priced terminal");
        }
        if !self.acknowledgements.insert(attempt) {
            return Err("worker terminal ACK twice");
        }
        Ok(())
    }

    /// Check the sole successful report after total expense and final funding.
    ///
    /// # Errors
    /// Rejects wrong words/reader, missing ending, duplicate result or bad spend
    pub fn result(
        &mut self,
        rows: &BTreeMap<Key, Record>,
        person: u64,
        number: u64,
        words: &[u8],
    ) -> Result<(), &'static str> {
        if !self.story.succeeds() || self.results != 0 {
            return Err("unscripted or duplicate final report");
        }
        if Some(person) != self.people[0] || Some(number) != self.task || words != REPORT {
            return Err("report differs from requester script");
        }
        if self.terminals.len() != 2 {
            return Err("report before two independently observed terminal commits");
        }
        self.final_state(rows)?;
        self.results += 1;
        Ok(())
    }

    /// Verify finite reservation conservation at final success or rejection.
    ///
    /// # Errors
    /// Rejects lost/doubled prices, held reopening or wrong final funding
    /// (jig's domain/authority-budgets.md, section 1).
    pub fn final_state(&self, rows: &BTreeMap<Key, Record>) -> Result<(), &'static str> {
        store_rules(rows)?;
        let number = self.task.ok_or("no script task")?;
        let record = task(rows, number).ok_or("missing final task")?;
        let expected_funder =
            tasks::Funder::Pool { project: 1, person: self.people[0].ok_or("no requester identity")?, period: 1 };
        // A chat's budget comes from its role's policy.
        if record.funder != expected_funder || record.numbers.budget != 500 {
            return Err("final task changed its authentic funding source or budget");
        }
        let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ledger(pool)))) =
            rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ledger(expected_funder))))
        else {
            return Err("missing authentic requester funding pool");
        };
        let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ledger(period)))) =
            rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ledger(tasks::Funder::Period {
                project: 1,
                period: 1,
            }))))
        else {
            return Err("missing authentic deployment period");
        };
        if pool.numbers.budget != 500
            || period.numbers != (tasks::Numbers { budget: 1000, spent: 0, spent_below: 0, reserved: 500 })
        {
            return Err("finite person carve changed deployment conservation");
        }
        let succeeds = self.story.succeeds();
        if record.numbers.spent != if succeeds { 5 } else { 3 }
            || pool.numbers.spent != 0
            || pool.numbers.spent_below != if succeeds { 5 } else { 0 }
            || pool.numbers.reserved != if succeeds { 0 } else { 500 }
        {
            return Err("expense lost doubled or posted to wrong funding source");
        }
        if !succeeds
            && (!held(record)
                || !matches!(record.escalation, tasks::Escalation::Rejected { ref reason, .. } if reason.as_ref() == REASON))
        {
            return Err("rejected chat reopened or lost bounded reason");
        }
        if succeeds {
            if !matches!(record.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { ref words , .. })) if words.as_ref() == REPORT)
            {
                return Err("success did not end with actual report");
            }
            if rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(number))))
                || rows.contains_key(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(number))))
            {
                return Err("ended report retained live task or proof");
            }
        }
        Ok(())
    }

    /// All outside obligations complete; the driver separately checks pending
    /// queues, real root quiescence and durable final state.
    #[must_use]
    pub fn done(&self) -> bool {
        self.people.iter().all(Option::is_some)
            && self.start_replies == 1
            && self.assignments.len() == if self.story.succeeds() { 2 } else { 1 }
            && self.acknowledgements.len() == self.assignments.len()
            && self.asks.is_empty()
            && self.reads.is_empty()
            && self.archives.len() == if self.story.passes() { 2 } else { 1 }
            && self.results == u32::from(self.story.succeeds())
    }
}

/// An outcome without the wall time its decision kept, which the outside
/// script cannot predict.
fn undated(outcome: people::Outcome) -> people::Outcome {
    if let people::Outcome::EscalationDecided { task, revision, by, choice, .. } = outcome {
        return people::Outcome::EscalationDecided { task, revision, by, at: skein_lib::Wall::EPOCH, choice };
    }
    outcome
}

/// Cross-record obligations of escalation writers, checked after each
/// durable transaction and at the settled store (jig/docs/design/domain/engine/world.md, 1).
///
/// # Errors
/// Returns the violated policy, held-entry or actor high-water obligation.
pub fn store_rules(rows: &BTreeMap<Key, Record>) -> Result<(), &'static str> {
    let header = store_header(rows)?;
    for row in rows.values() {
        row_store_rules(rows, header, row)?;
    }
    Ok(())
}

/// Check one commit after a store that already passed `store_rules`.
/// Unchanged tasks retain their proof unless a policy changes or a high-water
/// bound falls; those commits require the complete cross-record check.
///
/// # Errors
/// Returns the same violated obligation as the complete store check.
pub fn store_rules_changed(
    rows: &BTreeMap<Key, Record>,
    previous: temper_engine_domain::Deployment,
    keys: &BTreeSet<Key>,
) -> Result<(), &'static str> {
    let header = store_header(rows)?;
    if header.messages < previous.messages
        || header.people < previous.people
        || header.tasks < previous.tasks
        || keys.iter().any(|key| matches!(key, Key::Core(jig_domain_core::Key::People(people::Key::Policy(_)))))
    {
        return store_rules(rows);
    }
    for key in keys {
        if let Some(row) = rows.get(key) {
            row_store_rules(rows, header, row)?;
        }
    }
    Ok(())
}

fn store_header(rows: &BTreeMap<Key, Record>) -> Result<&temper_engine_domain::Deployment, &'static str> {
    let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header)))) =
        rows.get(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)))
    else {
        return Err("escalation store has no deployment high-water marks");
    };
    Ok(header)
}

fn row_store_rules(
    rows: &BTreeMap<Key, Record>,
    header: &temper_engine_domain::Deployment,
    row: &Record,
) -> Result<(), &'static str> {
    if let Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task) | tasks::Stored::Ended(task))) = row {
        let Some(Record::Core(jig_domain_core::Record::People(people::Stored::Policy { value, .. }))) =
            rows.get(&Key::Core(jig_domain_core::Key::People(people::Key::Policy(task.project))))
        else {
            return Err("task has no project fallback policy");
        };
        if value.escalation_role.is_none() {
            return Err("task policy has no fallback role");
        }
        match task.escalation {
            tasks::Escalation::Waiting { entry, holder, .. } => {
                if entry > header.messages {
                    return Err("held entry exceeds durable message high-water mark");
                }
                if let tasks::EscalationHolder::Role { project, .. } = holder
                    && project != task.project
                {
                    return Err("held fallback belongs to another project");
                }
            }
            tasks::Escalation::Rejected { by, .. }
                if match by {
                    tasks::EscalationDecider::Person(person) => person > header.people,
                    tasks::EscalationDecider::Task(task) => task > header.tasks,
                } =>
            {
                return Err("rejection actor exceeds durable actor high-water mark");
            }
            tasks::Escalation::Unheld { .. }
            | tasks::Escalation::Routing { .. }
            | tasks::Escalation::Rejected { .. } => {}
        }
    }
    Ok(())
}
