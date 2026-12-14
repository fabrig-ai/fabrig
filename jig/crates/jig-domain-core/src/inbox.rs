//! Volatile party inbox projections from the task child's durable rows.
//! The core routes these sibling facts on save and restore (domain/engine/vocabulary.md, 1.4).

pub use jig_domain_core_vocabulary::inbox::*;

mod census;

use crate::{engine::application::AnswerableQuestion, routing::Work};

use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{List, Map, Queue};

use crate::{Core, Limits};

/// The inbox's live projections and restart census (jig/docs/design/domain/engine/state.md, 2).
#[derive(Hash, Debug)]
pub(crate) struct Inbox {
    question_activity: Map<(u64, u64), tasks::ActivityLine>,
    census_progress: Map<u64, Progress>,
    census_position: Option<(u64, u64, u64)>,
    ended_chats: Map<u64, EndedChat>,
}

#[derive(Hash, Debug)]
struct Progress {
    unread_result: u64,
    read_conversation: u64,
}

impl Inbox {
    pub(crate) fn new(limits: &Limits) -> Self {
        Self {
            question_activity: Map::with_capacity(question_capacity(limits).expect("validated question bound")),
            census_progress: Map::with_capacity(limits.people.people),
            census_position: None,
            ended_chats: Map::with_capacity(
                limits
                    .people
                    .people
                    .checked_mul(limits.people.inbox_entries)
                    .expect("validated archive cache product")
                    .checked_add(1)
                    .expect("validated archive cache bound"),
            ),
        }
    }

    pub(crate) fn question(&self, task: u64, position: u64) -> Option<&tasks::ActivityLine> {
        self.question_activity.get(&(task, position))
    }

    fn question_room(&self) -> (u32, u32) {
        (self.question_activity.len(), self.question_activity.capacity())
    }

    fn keep_question(&mut self, line: tasks::ActivityLine) {
        self.question_activity.insert((line.task, line.position), line).expect("bounded open questions");
    }

    fn progress_room(&self) -> (u32, u32) {
        (self.census_progress.len(), self.census_progress.capacity())
    }

    fn begin_census_party(&mut self, party: u64) {
        self.census_progress
            .insert(party, Progress { unread_result: 0, read_conversation: 0 })
            .expect("bounded census parties");
    }

    fn advances_census_party(&mut self, party: u64, result: bool, position: u64) -> bool {
        if let Some(progress) = self.census_progress.get_mut(&party) {
            let mark = if result { &mut progress.unread_result } else { &mut progress.read_conversation };
            if position <= *mark {
                return false;
            }
            *mark = position;
        }
        true
    }

    pub(crate) fn finish_census(&mut self) {
        self.census_progress = Map::with_capacity(self.census_progress.capacity());
    }

    pub(crate) fn census_position(&self) -> Option<(u64, u64, u64)> {
        self.census_position
    }

    fn keep_census_position(&mut self, task: u64, party: u64, through: u64) {
        self.census_position = Some((task, party, through));
    }

    fn take_census_position(&mut self) -> Option<(u64, u64, u64)> {
        self.census_position.take()
    }

    pub(crate) fn ended_chat(&self, task: u64) -> Option<&EndedChat> {
        self.ended_chats.get(&task)
    }

    fn archive_room(&self) -> (u32, u32) {
        (self.ended_chats.len(), self.ended_chats.capacity())
    }

    pub(crate) fn forget_ended_chat(&mut self, task: u64) {
        drop(self.ended_chats.remove(&task));
    }

    #[cfg(test)]
    pub(crate) fn reset_fixture_tables(&mut self, questions: Option<u32>, parties: Option<u32>, chats: Option<u32>) {
        if let Some(bound) = questions {
            self.question_activity = Map::with_capacity(bound);
        }
        if let Some(bound) = parties {
            self.census_progress = Map::with_capacity(bound);
        }
        if let Some(bound) = chats {
            self.ended_chats = Map::with_capacity(bound);
        }
    }

    #[cfg(test)]
    pub(crate) fn census_parties(&self) -> u32 {
        self.census_progress.len()
    }

    #[cfg(test)]
    pub(crate) fn seed_question(&mut self, line: tasks::ActivityLine) {
        self.keep_question(line);
    }
}

fn add(
    entries: &mut List<people::Entry>,
    row: &tasks::TaskRecord,
    whom: people::Whom,
    kind: people::EntryKind,
    at: skein_lib::Wall,
) {
    entries
        .push(people::Entry { task: row.number, project: row.project, whom, kind, at })
        .expect("one bounded projection per task state");
}

pub(crate) fn question_entry(
    row: &tasks::TaskRecord,
    message: u64,
    holder: tasks::EscalationHolder,
    at: skein_lib::Wall,
) -> Option<people::Entry> {
    let whom = match holder {
        tasks::EscalationHolder::Person(person) => people::Whom::Person(person),
        tasks::EscalationHolder::Role { project, role } => people::Whom::Role { project, role },
        tasks::EscalationHolder::Task(_) => return None,
    };
    Some(people::Entry {
        task: row.number,
        project: row.project,
        whom,
        kind: people::EntryKind::Question { message },
        at,
    })
}

fn matches_person(party: tasks::Party) -> bool {
    match party {
        tasks::Party::Person(_) => true,
        tasks::Party::Task(_) | tasks::Party::Deployment { .. } => false,
    }
}

fn proposal_kind(kind: tasks::ProposalKind) -> authority::ProposalKind {
    match kind {
        tasks::ProposalKind::Settings => unreachable!("settings proposals have no task holder"),
        tasks::ProposalKind::Batch => authority::ProposalKind::Batch,
        tasks::ProposalKind::Effect => authority::ProposalKind::Effect,
        tasks::ProposalKind::Amend => authority::ProposalKind::Amend,
        tasks::ProposalKind::Widen => authority::ProposalKind::Widen,
        tasks::ProposalKind::Release => authority::ProposalKind::Escalation,
    }
}

pub(crate) fn questions_live(phase: &tasks::Phase) -> bool {
    match phase {
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => false,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => true,
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) struct EndedChat {
    pub(crate) party: u64,
    pub(crate) project: u32,
    pub(crate) at: Option<skein_lib::Wall>,
    pub(crate) chip: crate::documents::Chip,
    pub(crate) origin_title: Option<Box<[u8]>>,
    pub(crate) line: Option<crate::documents::TaskLine>,
    pub(crate) last_reply: u64,
}

pub(crate) fn reply_refs(limits: &Limits, row: &tasks::TaskRecord, party: u64) -> Box<[people::ReplyRef]> {
    let mut refs = List::with_capacity(limits.tasks.inbox_messages);
    for reply in row.replies() {
        refs.push(people::ReplyRef {
            entry: people::Entry {
                task: row.number,
                project: row.project,
                whom: people::Whom::Person(party),
                kind: people::EntryKind::ChatReply { message: reply.number },
                at: reply.at,
            },
            activity: reply.activity,
        })
        .expect("bounded owner hints");
    }
    refs.into_boxed()
}

impl Core {
    pub(crate) fn open_question_words(&self, question: tasks::OpenQuestion) -> Option<&[u8]> {
        Some(self.open_question_fact(question)?.1)
    }

    pub(crate) fn open_question_fact(&self, question: tasks::OpenQuestion) -> Option<(skein_lib::Wall, &[u8])> {
        let line = self.inbox.question(question.asker, question.line)?;
        if let tasks::Line::Words { message, kind: tasks::MessageKind::Question, words, .. } = &line.line
            && *message == question.number
        {
            Some((line.at, words))
        } else {
            None
        }
    }

    /// An application answer needs a live ticket, the caller's right to answer, and the original question.
    pub(crate) fn answering_question(
        &self,
        row: &tasks::TaskRecord,
        number: u64,
    ) -> Option<(Box<jig_domain_contract::ops::RunContext>, &[u8])> {
        let ticket = self.tasks.open_question(number)?;
        if !Self::conversation_may_answer(row, ticket) {
            return None;
        }
        let words = self.open_question_words(tasks::OpenQuestion { asker: ticket.asker, number, line: ticket.line })?;
        let asker = self.tasks.task_context(ticket.asker)?;
        Some((asker, words))
    }

    pub(crate) fn answerable_questions(&self, row: &tasks::TaskRecord) -> Box<[AnswerableQuestion]> {
        if !row.flags.conversation {
            return Box::new([]);
        }
        // A call can only name a question whose original words are kept here.
        // The ticket, not the activity line, determines who may answer it.
        let mut ordered = Map::uncapped();
        for (_, line) in &self.inbox.question_activity {
            if let tasks::Line::Words { message: number, kind: tasks::MessageKind::Question, .. } = &line.line
                && let Some((asker, _words)) = self.answering_question(row, *number)
            {
                let _previous = ordered.insert(*number, asker.task).expect("bounded by the question cache");
            }
        }
        let mut questions = List::with_capacity(ordered.len());
        for (&number, &asker) in &ordered {
            questions.push(AnswerableQuestion { number, asker }).expect("one fact per answerable question");
        }
        questions.into_boxed()
    }

    /// Retain only activity named by an unanswered question's durable position.
    pub(crate) fn remember_question(&mut self, line: &tasks::ActivityLine) -> bool {
        let tasks::Line::Words { message, kind: tasks::MessageKind::Question, .. } = &line.line else {
            return false;
        };
        let Some(owner) = self.tasks.task(line.task) else { return false };
        let mut named = false;
        if matches_person(owner.requester) {
            for position in &owner.question_lines {
                named |= position.message == *message && position.line == line.position && position.answer.is_none();
            }
        }
        for credit in &owner.questions {
            named |= credit.number == *message && credit.line == line.position;
        }
        if !named {
            return false;
        }
        self.inbox.prune_questions(line.task, Some(owner));
        self.inbox.keep_question(line.clone());
        true
    }

    pub(crate) fn prune_questions(&mut self, task: u64) {
        self.inbox.prune_questions(task, self.tasks.task(task));
    }
}

impl Inbox {
    fn prune_questions(&mut self, task: u64, owner: Option<&tasks::TaskRecord>) {
        if self.question_activity.is_empty() {
            return;
        }
        let mut stale = List::with_capacity(self.question_activity.capacity());
        for (key, _) in self.question_activity.range((task, 0)..=(task, u64::MAX)) {
            let mut keep = false;
            if let Some(owner) = owner {
                if questions_live(&owner.phase) && matches_person(owner.requester) {
                    for position in &owner.question_lines {
                        keep |= position.line == key.1 && position.answer.is_none();
                    }
                }
                for credit in &owner.questions {
                    keep |= credit.line == key.1;
                }
            }
            if !keep {
                stale.push(*key).expect("bounded question snapshot");
            }
        }
        for key in stale.into_boxed() {
            drop(self.question_activity.remove(&key));
        }
    }
}

impl Core {
    /// The requesting party of a flagged conversation, live or loaded ended.
    #[must_use]
    pub fn conversation_requester(&self, row: &tasks::TaskRecord) -> Option<u64> {
        if !row.flags.conversation {
            return None;
        }
        match row.requester {
            tasks::Party::Person(party) => Some(party),
            tasks::Party::Task(_) | tasks::Party::Deployment { .. } => None,
        }
    }

    /// Whether this conversation answers the questions that reach it.
    pub(crate) fn answers_own(&self, row: &tasks::TaskRecord) -> bool {
        if row.flags.conversation
            && let tasks::Executor::Agent { charter, .. } = row.executor()
        {
            self.config.answers_own(charter)
        } else {
            false
        }
    }

    /// First and current holders may answer through the application. This includes
    /// the first conversation even when its person was credited with the question.
    pub(crate) fn conversation_may_answer(row: &tasks::TaskRecord, ticket: tasks::QuestionTicket) -> bool {
        if !row.flags.conversation {
            return false;
        }
        if ticket.task_may_answer(row.number) {
            return true;
        }
        if ticket.asked == row.number
            && let tasks::QuestionAnswerer::Person(person) = ticket.first
        {
            return row.requester == tasks::Party::Person(person);
        }
        false
    }

    /// A procedure's requester needs direct answers enabled unless a question passed to them.
    pub(crate) fn procedure_answers_off(&self, row: &tasks::TaskRecord, ticket: Option<tasks::QuestionTicket>) -> bool {
        match row.executor() {
            tasks::Executor::Procedure { .. } if !self.config.person_answers() => {}
            tasks::Executor::Procedure { .. }
            | tasks::Executor::Agent { .. }
            | tasks::Executor::Job { .. }
            | tasks::Executor::Person(_) => return false,
        }
        if let Some(ticket) = ticket
            && ticket.asked == row.number
            && ticket.asker != row.number
            && let tasks::QuestionAnswerer::Person(person) = ticket.first
            && row.requester == tasks::Party::Person(person)
        {
            // A settled position retains its first reader, not the pass mark.
            if ticket.by.is_some() {
                return false;
            }
            if let Some(passed) = ticket.passed {
                return !passed.requester;
            }
        }
        true
    }

    /// The recorded person reader, or the person who answers under the direct-answer policy.
    pub(crate) fn question_requester(
        &self,
        row: &tasks::TaskRecord,
        ticket: Option<tasks::QuestionTicket>,
    ) -> Option<u64> {
        if self.procedure_answers_off(row, ticket) {
            return None;
        }
        if let Some(ticket) = ticket {
            if let tasks::QuestionAnswerer::Person(person) = ticket.first {
                return Some(person);
            }
            if ticket.passed.is_some() {
                return None;
            }
        }
        if self.answers_own(row) {
            return None;
        }
        // Keep the application's direct-answer policy for agent questions that did not pass.
        match row.executor() {
            tasks::Executor::Agent { .. } => {}
            tasks::Executor::Procedure { .. } | tasks::Executor::Job { .. } | tasks::Executor::Person(_) => {
                return None;
            }
        }
        if self.config.person_answers() {
            self.conversation_requester(row)
        } else if let tasks::Party::Person(person) = row.requester {
            Some(person)
        } else {
            None
        }
    }
    /// Keep whole committed archive facts only while the shared recent prefix may deliver them.
    pub(crate) fn cache_ended_chat(&mut self, limits: &Limits, row: &tasks::TaskRecord, seen: Option<u64>) {
        let party = match row.requester {
            tasks::Party::Person(party) => party,
            tasks::Party::Task(_) | tasks::Party::Deployment { .. } => return,
        };
        if self.people.role(party, row.project).is_none() {
            return;
        }
        let seen = match seen {
            Some(through) => Some(through),
            None => self.people.conversation_seen(party, row.number),
        };
        let line = if self.conversation_requester(row) == Some(party) && row.last_reply() > 0 {
            Some(crate::documents::task_line(self, limits, party, row, seen).expect("authorized archive owner"))
        } else {
            None
        };
        let chip = crate::documents::chip_from_row(limits, row).expect("ended chip has no whole resource paths");
        // Origin words have their own bound, independent of the cached chip's.
        let origin_title = if row.flags.conversation {
            Some(Box::from(crate::reads::parts::origin::bounded(row.title())))
        } else {
            None
        };
        let chat = EndedChat {
            party,
            project: row.project,
            at: row.ended_at,
            chip,
            origin_title,
            line,
            last_reply: row.last_reply(),
        };
        self.inbox.cache_ended_chat(&limits.people, &self.people, row.number, chat);
    }
}

impl Inbox {
    fn cache_ended_chat(&mut self, limits: &people::Limits, people: &people::Domain, task: u64, chat: EndedChat) {
        assert!(self.ended_chats.insert(task, chat).is_ok(), "one temporary archive slot beyond the bounded prefix");
        let mut names = List::with_capacity(self.ended_chats.capacity());
        for (number, _) in &self.ended_chats {
            names.push(*number).expect("archive snapshot bound");
        }
        for number in names.into_boxed() {
            let owner = self.ended_chats.get(&number).expect("snapshot archive").party;
            let mut needed = false;
            if let Some(updates) = people.cached_updates(limits, owner) {
                for update in updates {
                    needed |= match update {
                        people::Update::ChatReply(reply) => reply.entry.task == number,
                        people::Update::Result(result) => result.task == number,
                        people::Update::Reply(entry) => entry.task == number,
                    };
                }
            }
            if !needed {
                self.forget_ended_chat(number);
            }
        }
    }
}

impl Core {
    fn first_question_entries(&self, row: &tasks::TaskRecord, entries: &mut List<people::Entry>) {
        if !questions_live(&row.phase) {
            return;
        }
        match row.requester {
            tasks::Party::Person(person) => {
                for line in &row.question_lines {
                    if line.answer.is_some() {
                        continue;
                    }
                    let ticket = self.tasks.question_ticket(row.number, line.message);
                    if self.question_requester(row, ticket) != Some(person) {
                        continue;
                    }
                    let mut at = None;
                    if let Some(fact) = self.inbox.question(row.number, line.line) {
                        at = Some(fact.at);
                    }
                    if let Some(at) = at {
                        add(
                            entries,
                            row,
                            people::Whom::Person(person),
                            people::EntryKind::Question { message: line.message },
                            at,
                        );
                    }
                }
            }
            tasks::Party::Task(_) | tasks::Party::Deployment { .. } => {}
        }
    }

    /// Project the currently waiting person-facing references of one task.
    #[must_use]
    pub fn waiting_entries(&self, limits: &Limits, row: &tasks::TaskRecord) -> Box<[people::Entry]> {
        self.waiting_projection(limits, row).0
    }

    #[expect(clippy::too_many_lines, reason = "one exhaustive task projection covers all person-facing waiting kinds")]
    pub(crate) fn waiting_projection(&self, limits: &Limits, row: &tasks::TaskRecord) -> (Box<[people::Entry]>, u32) {
        let capacity = waiting_capacity(limits).expect("validated task inbox projection bound");
        let mut entries = List::with_capacity(capacity);
        self.first_question_entries(row, &mut entries);
        let first_questions = entries.len();
        for word in &row.inbox {
            if let Some(address) = tasks::words_address(row, word) {
                add(
                    &mut entries,
                    row,
                    person_whom(row.project, address),
                    people::EntryKind::Words { message: word.number },
                    word.at,
                );
            }
        }
        if !questions_live(&row.phase) {
            return (entries.into_boxed(), first_questions);
        }
        for credit in &row.questions {
            if let Some(offer) = &credit.offer
                && let Some(entry) = question_entry(row, credit.number, offer.holder, offer.since)
            {
                entries.push(entry).expect("one projection per party-held credit");
            }
        }
        if let Some(person) = self.conversation_requester(row) {
            for reply in row.replies() {
                add(
                    &mut entries,
                    row,
                    people::Whom::Person(person),
                    people::EntryKind::ChatReply { message: reply.number },
                    reply.at,
                );
            }
        }
        if let Some(proposal) = &row.proposal {
            match proposal.state {
                tasks::ProposalState::Pending { holder, since, .. } => match holder {
                    tasks::ProposalHolder::Person(person) => add(
                        &mut entries,
                        row,
                        people::Whom::Person(person),
                        people::EntryKind::Proposal {
                            proposer: people::Proposer::Task(row.number),
                            number: proposal.number,
                        },
                        since,
                    ),
                    tasks::ProposalHolder::Policy { kind: tasks::ProposalKind::Settings, .. }
                    | tasks::ProposalHolder::Task(_) => {}
                    tasks::ProposalHolder::Policy { project, kind } => {
                        if let Some(project_policy) = self.authority.policy(project) {
                            for policy in &project_policy.roles {
                                if !policy.decides.allows(proposal_kind(kind)) {
                                    continue;
                                }
                                add(
                                    &mut entries,
                                    row,
                                    people::Whom::Role { project, role: policy.number },
                                    people::EntryKind::Proposal {
                                        proposer: people::Proposer::Task(row.number),
                                        number: proposal.number,
                                    },
                                    since,
                                );
                            }
                        }
                    }
                },
                tasks::ProposalState::Accepted { .. }
                | tasks::ProposalState::Rejected { .. }
                | tasks::ProposalState::Withdrawn => {}
            }
        }
        if let tasks::Phase::Held { .. } = row.phase
            && let tasks::Escalation::Waiting { holder, revision, since, .. } = row.escalation
        {
            match holder {
                tasks::EscalationHolder::Person(person) => {
                    add(
                        &mut entries,
                        row,
                        people::Whom::Person(person),
                        people::EntryKind::Escalation { revision },
                        since,
                    );
                }
                tasks::EscalationHolder::Role { project, role } => {
                    add(
                        &mut entries,
                        row,
                        people::Whom::Role { project, role },
                        people::EntryKind::Escalation { revision },
                        since,
                    );
                }
                tasks::EscalationHolder::Task(_) => {}
            }
        }
        if let Some(wait) = row.person_wait()
            && let Some(notice) = wait.notice
            && let tasks::Party::Person(person) = row.requester
        {
            add(
                &mut entries,
                row,
                people::Whom::Person(person),
                people::EntryKind::Reply { message: notice.message },
                notice.at,
            );
        }
        let answerable = match row.phase {
            tasks::Phase::Active(tasks::Active::Due | tasks::Active::Idle) => true,
            tasks::Phase::Waiting
            | tasks::Phase::Active(_)
            | tasks::Phase::Held { .. }
            | tasks::Phase::Closing(_)
            | tasks::Phase::Ended(_) => false,
        };
        if answerable && let tasks::Executor::Person(first) = row.executor() {
            let wait = row.person_wait().expect("answerable person wait");
            let kind = people::EntryKind::PersonTask;
            if let Some(person) = row.taken_by() {
                let role = self.people.role(person, row.project);
                let since = match wait.offer {
                    Some(offer) if !crate::admission::person_task::address_matches(first, person, role) => offer.since,
                    Some(_) | None => wait.since,
                };
                add(&mut entries, row, people::Whom::Person(person), kind, since);
            } else {
                add(&mut entries, row, person_whom(row.project, first), kind, wait.since);
                if let Some(offer) = wait.offer {
                    add(&mut entries, row, person_whom(row.project, offer.holder), kind, offer.since);
                }
            }
        }
        (entries.into_boxed(), first_questions)
    }
}

pub(crate) fn words_for(core: &Core, person: u64, row: &tasks::TaskRecord, address: tasks::PersonAddress) -> bool {
    let Some(role) = core.people.role(person, row.project) else { return false };
    core.open_project(row.project) && crate::admission::person_task::address_matches(address, person, Some(role))
}

pub(crate) fn person_whom(project: u32, address: tasks::PersonAddress) -> people::Whom {
    match address {
        tasks::PersonAddress::Person(person) => people::Whom::Person(person),
        tasks::PersonAddress::Role(role) => people::Whom::Role { project, role },
    }
}

/// Validate a bounded owner header before using its committed reply positions.
pub(crate) fn valid_header(core: &Core, limits: &Limits, row: &tasks::TaskRecord) -> bool {
    let deployment = core.counters.deployment();
    if row.number == 0
        || row.number > deployment.tasks
        || row.project == 0
        || row.last_reply() > row.activity
        || row.replies().len() > skein_lib::length::usize_of(limits.tasks.inbox_messages)
    {
        return false;
    }
    let mut previous = None;
    for (index, hint) in row.replies().iter().enumerate() {
        if hint.number == 0
            || hint.number > row.last_reply()
            || hint.activity == 0
            || hint.activity > row.activity
            || hint.attempt == 0
            || hint.attempt > deployment.runs
            || hint.attempt > row.attempt
            || (hint.attempt == row.attempt && hint.turn > row.turn())
            || hint.turn == 0
        {
            return false;
        }
        if let Some(key) = previous
            && key <= (hint.at, hint.number)
        {
            return false;
        }
        for old in row.replies().iter().take(index) {
            if old.number == hint.number || old.activity == hint.activity {
                return false;
            }
        }
        previous = Some((hint.at, hint.number));
    }
    row.last_reply() == 0 || !row.replies().is_empty()
}

pub(crate) fn seen_conversation_loaded(
    core: &mut Core,
    env: &skein_lib::Env<Limits>,
    work: &mut Queue<Work>,
    request: skein_lib::Token,
    row: Option<Box<tasks::TaskRecord>>,
    busy: bool,
) -> Queue<crate::Output> {
    let Some((party, people::Seen::Conversation { task, .. })) =
        core.people.seen_context(core.flights.people_request(request).expect("party route"))
    else {
        return Queue::uncapped();
    };
    let event = if busy {
        people::Event::Decided { request, outcome: people::Outcome::Again(people::Again::Busy) }
    } else if let Some(row) = row {
        if row.number != task || !valid_header(core, &env.limits, &row) || !matches_ended(&row.phase) {
            people::Event::Decided { request, outcome: people::Outcome::refused(people::Refusal::Unknown) }
        } else if core.conversation_requester(&row) != Some(party) || core.people.role(party, row.project).is_none() {
            people::Event::Decided {
                request,
                outcome: people::Outcome::refused(people::Refusal::Role { held: core.people.role(party, row.project) }),
            }
        } else if !core.loads.room(&env.limits) {
            people::Event::Decided { request, outcome: people::Outcome::Again(people::Again::Busy) }
        } else {
            let request = core.flights.fly(crate::routing::flight::Flight::EndedMark {
                request,
                route: crate::routing::ended_marks::Loaded {
                    task,
                    party,
                    project: row.project,
                    last_reply: row.last_reply(),
                    owner: crate::reads::forget::Owner::of_row(&row),
                },
            });
            let mut out = Queue::uncapped();
            let point = crate::loads::point::Point::EndedRead { request, task, party };
            assert!(crate::loads::try_point(core, &env.limits, &mut out, point), "ended mark load room checked");
            return out;
        }
    } else {
        people::Event::Decided { request, outcome: people::Outcome::refused(people::Refusal::Unknown) }
    };
    work.push(Work::People(event));
    Queue::uncapped()
}
fn matches_ended(phase: &tasks::Phase) -> bool {
    match phase {
        tasks::Phase::Ended(_) => true,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => false,
    }
}

impl Core {
    /// Projects on a reader's settings row (jig/docs/design/domain/engine/settings-proposals.md, 1).
    pub(crate) fn settings_row_projects(&self, party: u64, key: (people::Proposer, u32)) -> List<u32> {
        let Some(proposal) = self.settings.proposals().get(&key) else { return List::with_capacity(0) };
        let mut projects = proposal.projects();
        if !projects.is_empty() {
            return projects;
        }
        if let Some(roles) = self.people.project_roles(party) {
            for role in &roles {
                if role.role == people::Role::Owner && self.open_project(role.project) {
                    if projects.room() == 0 {
                        break;
                    }
                    projects.push(role.project).expect("bounded owned projects");
                }
            }
        }
        projects
    }
    /// Deployment settings have proposal identities and no task tally.
    #[must_use]
    pub(crate) fn settings_needs(&self, party: u64) -> u32 {
        if self.people.role(party, people::DEPLOYMENT) == Some(people::Role::Owner) {
            self.settings.proposals().len()
        } else {
            0
        }
    }
    #[must_use]
    pub(crate) fn party_need_counts(&self, party: u64) -> Option<people::Needs> {
        let mut counts = self.people.need_counts(party)?;
        counts.proposals = counts.proposals.checked_add(self.settings_needs(party))?;
        Some(counts)
    }
}
