//! Progress from the bound chat's offer, work and goals (temper/docs/design/client/forge/family.md, 7.1).
use super::reading::read_work;
use super::{Accepted, Armed, Instance, Ledger, Question, Red, forge, running};
use alloc::boxed::Box;
use forge::playground_story::{TourFocus, TourPoint, TourQuestion, TourReached, TourStep, TourWhen};
use jig_domain_contract::ops::{Phase, RunContext};
use jig_domain_core::{
    engine::application::{Facts, Read as FactRead},
    people,
    reads::{ApplicationFacts, Filter, Group, Read, Reader},
    tasks,
};
use skein_forge::api::{Commit, Repository};
use skein_lib::{List, ReplyTo, Token, Wall};
use temper_engine_domain_boundary::routing::Work;

#[derive(Debug)]
pub enum Observation {
    None,
    Advanced,
    Context(FactRead),
    Need,
}

#[derive(Debug, Hash)]
pub(super) struct NeedRead {
    reply: Token,
    instance: Instance,
    armed: u32,
    commit: u64,
}

impl Ledger {
    #[must_use]
    pub fn armed_count(&self) -> u32 {
        self.armed.len()
    }

    /// Observe the fully routed decision's own facts, never a sequence of live
    /// reads whose individual Running phases might not have overlapped.
    pub fn observe(
        &mut self,
        forge: &forge::Domain,
        armed: u32,
        quiet: bool,
        commit: u64,
        durable: u64,
        wall: Wall,
    ) -> Observation {
        let Some(instance) = self.active(forge) else { return Observation::None };
        let Some(next) = self.next(forge, armed) else { return Observation::None };
        let when = next.when;
        if (when == TourWhen::Question || when == TourWhen::QuestionAnswered)
            && let Some(focus) = self.complete(forge, instance.project, armed)
            && let Some((step, end)) = self.end_without_answer(forge, armed)
        {
            self.keep_reach(armed, step, end, Some(focus), wall);
            return Observation::Advanced;
        }
        let focus = match when {
            TourWhen::Offer => self.standing(forge, armed),
            TourWhen::ConcurrentGoals => {
                if let Some(work) = self.armed.get(armed).expect("bound tour").work.as_ref() {
                    return Observation::Context(FactRead::TaskContext { task: work.task });
                }
                None
            }
            TourWhen::CiFailed => self.failed(forge, instance, armed),
            TourWhen::CiPassedAgain => self.passed(forge, armed),
            TourWhen::Question => {
                if quiet && self.needs_ready(armed, commit, durable) {
                    return Observation::Need;
                }
                None
            }
            TourWhen::Landed => self.landed(forge, instance, armed),
            TourWhen::MilestoneEnded => self.complete(forge, instance.project, armed),
            // These have their own admissions, not a projection to poll.
            TourWhen::Request | TourWhen::Accepted | TourWhen::QuestionAnswered => None,
        };
        if let Some(focus) = focus {
            self.reach(forge, armed, when, Some(focus), wall);
            return Observation::Advanced;
        }
        Observation::None
    }

    pub fn concurrent(
        &mut self,
        forge: &forge::Domain,
        armed: u32,
        facts: &Facts,
        work_tasks: u32,
        wall: Wall,
    ) -> bool {
        let Facts::TaskContext(context) = facts else { unreachable!("task fact read answers with a task context") };
        let Some(snapshot) = context else { return false };
        let Some(instance) = self.active(forge) else { return false };
        let Some(focus) = self.concurrent_focus(instance.project, armed, snapshot, work_tasks) else { return false };
        self.reach(forge, armed, TourWhen::ConcurrentGoals, Some(focus), wall);
        true
    }

    fn active(&self, forge: &forge::Domain) -> Option<Instance> {
        let instance = running(forge.playground())?;
        if self.instance == Some(instance) { Some(instance) } else { None }
    }

    fn steps<'a>(forge: &'a forge::Domain, row: &Armed) -> Option<&'a [TourStep]> {
        let tour = forge.playground_config()?.story.tours.get(usize::try_from(row.tour).expect("tour ordinal"))?;
        Some(&tour.steps)
    }

    fn next<'a>(&self, forge: &'a forge::Domain, armed: u32) -> Option<&'a TourStep> {
        let row = self.armed.get(armed)?;
        Self::steps(forge, row)?.get(usize::from(reached(row)))
    }

    /// Completion can pass the question and its answer without claiming an answer happened.
    fn end_without_answer<'a>(&self, forge: &'a forge::Domain, armed: u32) -> Option<(u8, &'a TourStep)> {
        let row = self.armed.get(armed)?;
        let steps = Self::steps(forge, row)?;
        let mut at = reached(row);
        if steps.get(usize::from(at))?.when == TourWhen::Question {
            at = at.checked_add(1)?;
        }
        if steps.get(usize::from(at))?.when != TourWhen::QuestionAnswered {
            return None;
        }
        at = at.checked_add(1)?;
        let end = steps.get(usize::from(at))?;
        if end.when != TourWhen::MilestoneEnded {
            return None;
        }
        Some((at.checked_add(1)?, end))
    }

    /// One step at a time in story order, with just the identity the step points at.
    pub(super) fn reach(
        &mut self,
        forge: &forge::Domain,
        armed: u32,
        when: TourWhen,
        focus: Option<TourFocus>,
        wall: Wall,
    ) {
        let Some(next) = self.next(forge, armed) else { return };
        if next.when != when {
            return;
        }
        let step = reached(self.armed.get(armed).expect("bound tour")).checked_add(1).expect("bounded tour steps");
        self.keep_reach(armed, step, next, focus, wall);
    }

    fn keep_reach(&mut self, armed: u32, step: u8, next: &TourStep, focus: Option<TourFocus>, wall: Wall) {
        let focus = match &focus {
            Some(target) if next.points_at == Some(point(target)) => focus,
            Some(_) | None => None,
        };
        let row = self.armed.get_mut(armed).expect("bound tour");
        row.reached = Some(TourReached {
            step,
            revision: self.revision.checked_add(1).expect("playground revision space"),
            focus,
            since: Some(wall),
        });
        self.publish();
    }

    /// The connector joins the request's selected offer to its retained success.
    /// Neither a partially made milestone nor a replay supplies a new receipt.
    pub fn accepted(&mut self, forge: &forge::Domain, holder: u64, offer: u32, token: Token, wall: Wall) {
        if self.active(forge).is_none() {
            return;
        }
        for armed in 0..self.armed.len() {
            let row = self.armed.get(armed).expect("bounded armed tours");
            if row.chat != Some(holder) || row.offer != Some(offer) || row.work.is_some() {
                continue;
            }
            let outcome = forge.application_outcome(token);
            let (work, focus) = if let Some(forge::ApplicationOutcome::OfferStarted { task, goals, .. }) = outcome
                && !goals.is_empty()
            {
                (Accepted { task: *task, goals: goals.clone() }, work_focus(*task))
            } else if let Some(
                forge::ApplicationOutcome::OfferStarted { task, .. } | forge::ApplicationOutcome::OfferLanding { task },
            ) = outcome
            {
                (Accepted { task: *task, goals: Box::new([]) }, TourFocus::ChatWork { task: *task })
            } else {
                return;
            };
            self.armed.get_mut(armed).expect("bound tour").work = Some(work);
            self.reach(forge, armed, TourWhen::Accepted, Some(focus), wall);
        }
    }

    /// A new head can replace the failed head only through the same change's CI
    /// repair. An unchanged head can pass by an ordinary fresh check.
    pub fn repaired(&mut self, forge: &forge::Domain, task: u64, from: Commit, head: Commit) {
        if self.active(forge).is_none() {
            return;
        }
        for armed in 0..self.armed.len() {
            let row = self.armed.get_mut(armed).expect("bounded armed tours");
            if let Some(red) = &mut row.red
                && red.task == task
                && red.repaired_head.unwrap_or(red.failed_head) == from
            {
                red.repaired_head = Some(head);
            }
        }
    }

    fn standing(&mut self, forge: &forge::Domain, armed: u32) -> Option<TourFocus> {
        let row = self.armed.get_mut(armed)?;
        let chat = row.chat?;
        let way = &forge.playground_config()?.story.tours.get(usize::try_from(row.tour).expect("tour ordinal"))?.way;
        let copy = forge.copy(chat)?;
        if let Some(offer) = &copy.offer
            && standing_way(offer, way)
        {
            row.offer = Some(offer.number);
            return Some(TourFocus::Offer { chat, offer: offer.number });
        }
        for entry in &copy.offers {
            if standing_way(&entry.offer, way) {
                let offer = entry.offer.number;
                row.offer = Some(offer);
                return Some(TourFocus::Offer { chat, offer });
            }
        }
        None
    }

    fn concurrent_focus(&self, project: u32, armed: u32, snapshot: &RunContext, work_tasks: u32) -> Option<TourFocus> {
        let accepted = self.armed.get(armed)?.work.as_ref()?;
        if snapshot.project != project {
            return None;
        }
        let mut tasks = List::with_capacity(work_tasks);
        // A started goal stays active between its agent's runs, while its changes build and check: two
        // active at once run side by side, whether or not their agents' runs overlap at this read.
        for goal in &snapshot.delegates {
            if let Phase::Active(_) = &goal.phase
                && accepted.goals.contains(&goal.task)
            {
                tasks.push(goal.task).expect("room for the next running goal");
                if tasks.room() == 0 {
                    break;
                }
            }
        }
        if tasks.len() >= 2 { Some(TourFocus::Work { tasks: tasks.into_boxed() }) } else { None }
    }

    fn failed(&mut self, forge: &forge::Domain, instance: Instance, armed: u32) -> Option<TourFocus> {
        let repository = home(forge, instance)?.provider;
        let row = self.armed.get_mut(armed)?;
        let (goal, task, failed_head) = forge.failed_goal_change(repository, &row.work.as_ref()?.goals)?;
        row.red = Some(Red { goal, task, failed_head, repaired_head: None });
        Some(TourFocus::FailedCheck { task })
    }

    fn passed(&self, forge: &forge::Domain, armed: u32) -> Option<TourFocus> {
        let red = self.armed.get(armed)?.red.as_ref()?;
        let ci = forge.change_ci(red.task)?;
        if ci.status == temper_engine_domain_forge_change::Status::Passed
            && ci.head == red.repaired_head.unwrap_or(red.failed_head)
        {
            Some(work_focus(red.goal))
        } else {
            None
        }
    }

    /// A durable store acknowledgement can make the next Needs observation due
    /// without advancing any other engine work.
    #[must_use]
    pub fn needs_due(&self, forge: &forge::Domain, commit: u64, durable: u64) -> bool {
        if self.active(forge).is_none() || self.need.is_some() || commit != durable {
            return false;
        }
        for armed in 0..self.armed.len() {
            let row = self.armed.get(armed).expect("bounded armed tours");
            if row.work.is_some()
                && row.needs_at != Some(commit)
                && let Some(step) = self.next(forge, armed)
                && step.when == TourWhen::Question
            {
                return true;
            }
        }
        false
    }

    fn needs_ready(&self, armed: u32, commit: u64, durable: u64) -> bool {
        if self.need.is_some() || commit != durable {
            return false;
        }
        let row = self.armed.get(armed).expect("bound tour");
        row.needs_at != Some(commit) && row.work.is_some()
    }

    /// The person-scoped, admitted Needs census. The
    /// asker's credit alone cannot say that a question held by the chat is visible.
    pub fn issue_need(&mut self, forge: &forge::Domain, armed: u32, reply: Token, commit: u64) -> Work {
        let instance = self.active(forge).expect("the observation names the running playground");
        let row = self.armed.get_mut(armed).expect("bound tour");
        row.needs_at = Some(commit);
        let party = row.person;
        self.need = Some(NeedRead { reply, instance, armed, commit });
        let reader = Reader::Application { reply: ReplyTo::new(reply), party };
        let read = Read::Inbox {
            group: Group::Needs,
            filter: Filter { project: Some(instance.project), goal: None },
            from: None,
        };
        read_work(reader, read)
    }

    pub fn need_answered(
        &mut self,
        forge: &forge::Domain,
        reply: Token,
        facts: Option<&ApplicationFacts>,
        commit: u64,
        durable: u64,
        wall: Wall,
    ) -> bool {
        if let Some(read) = &self.need
            && read.reply == reply
        {
            let read = self.need.take().expect("named need read");
            if let Some(target) = self.answered_need(forge, &read, facts, commit, durable) {
                let row = self.armed.get_mut(read.armed).expect("bound tour");
                row.question = Some(Question { target, answered: false });
                let focus = TourFocus::Need { task: target.task, message: target.message };
                self.reach(forge, read.armed, TourWhen::Question, Some(focus), wall);
            }
            true
        } else {
            false
        }
    }

    fn answered_need(
        &self,
        forge: &forge::Domain,
        read: &NeedRead,
        facts: Option<&ApplicationFacts>,
        commit: u64,
        durable: u64,
    ) -> Option<TourQuestion> {
        if self.active(forge) != Some(read.instance) || commit != read.commit || durable != read.commit {
            return None;
        }
        let armed = self.armed.get(read.armed)?;
        let goals = &armed.work.as_ref()?.goals;
        let Some(ApplicationFacts::ProjectNeeds(needs)) = facts else { return None };
        for need in needs {
            if need.entry.project != read.instance.project {
                continue;
            }
            if need.entry.kind == people::EntryKind::PersonTask
                && let Some(chat) = armed.chat
                && let Some(card) = forge.chat_card(chat, need.entry.task)
                && goals.contains(&card.asker)
            {
                // Keep the focus naming the question at its holder.
                return Some(TourQuestion { task: chat, message: card.question, card: Some(card.card) });
            }
            if let Some(asker) = need.asker
                && goals.contains(&asker)
                && let people::EntryKind::Question { message } = need.entry.kind
            {
                return Some(TourQuestion { task: need.entry.task, message, card: None });
            }
        }
        None
    }

    /// Jig saves the accepted answer whether it was sent from a chat or Needs you.
    /// A vanished card or an agent's answer is not the person's decision.
    pub fn question_record(&mut self, forge: &forge::Domain, record: &tasks::TaskRecord, wall: Wall) {
        let Some(instance) = self.active(forge) else { return };
        if record.project != instance.project {
            return;
        }
        for armed in 0..self.armed.len() {
            let Some(next) = self.next(forge, armed) else { continue };
            if next.when != TourWhen::QuestionAnswered {
                continue;
            }
            let row = self.armed.get_mut(armed).expect("bound tour");
            let Some(question) = &mut row.question else { continue };
            let at = if question.target.card == Some(record.number)
                && let Some(answer) = record.person_answer()
                && answer.by == row.person
            {
                answer.at
            } else if question.target.task == record.number
                && person_resolved(record, question.target.message, row.person)
            {
                // The person answered the question itself, not the card carrying it.
                question.target.card = None;
                wall
            } else {
                continue;
            };
            question.answered = true;
            let work = row.work.as_ref().expect("a tour question comes from accepted work").task;
            self.reach(forge, armed, TourWhen::QuestionAnswered, Some(work_focus(work)), at);
        }
    }

    fn landed(&self, forge: &forge::Domain, instance: Instance, armed: u32) -> Option<TourFocus> {
        let task = self.armed.get(armed)?.work.as_ref()?.task;
        let home = home(forge, instance)?;
        if landed_on(forge, home.provider, &home.landing, task) { Some(TourFocus::ChatWork { task }) } else { None }
    }

    fn complete(&self, forge: &forge::Domain, project: u32, armed: u32) -> Option<TourFocus> {
        let row = forge.milestone(self.armed.get(armed)?.work.as_ref()?.task)?;
        if row.project == project && row.ended.as_ref()?.outcome == forge::MilestoneOutcome::Complete {
            Some(work_focus(row.task))
        } else {
            None
        }
    }
}

fn person_resolved(record: &tasks::TaskRecord, message: u64, person: u64) -> bool {
    for line in &record.question_lines {
        if line.message == message
            && let Some(resolution) = &line.resolution
            && resolution.by == tasks::QuestionAnswerer::Person(person)
        {
            return true;
        }
    }
    false
}

fn reached(row: &Armed) -> u8 {
    if let Some(reached) = &row.reached { reached.step } else { 0 }
}

fn point(focus: &TourFocus) -> TourPoint {
    match focus {
        TourFocus::Offer { .. } => TourPoint::Offer,
        TourFocus::ChatWork { .. } => TourPoint::ChatWork,
        TourFocus::Work { .. } => TourPoint::Work,
        TourFocus::Need { .. } => TourPoint::Need,
        TourFocus::FailedCheck { .. } => TourPoint::FailedCheck,
    }
}

fn standing_way(offer: &forge::CopyOffer, way: &[u8]) -> bool {
    offer.state == forge::CopyOfferState::Standing && offer.way.as_deref() == Some(way)
}

fn home(forge: &forge::Domain, instance: Instance) -> Option<&forge::Repository> {
    let home = forge.home(instance.project)?;
    if home.provider.forge == instance.forge { Some(home) } else { None }
}

fn landed_on(forge: &forge::Domain, repository: Repository, branch: &[u8], task: u64) -> bool {
    let Some(log) = forge.landing_log(repository) else { return false };
    if let Some(recent) = &log.recent_main
        && recent.branch.as_ref() == branch
    {
        for change in &recent.changes {
            if change.task == task {
                return true;
            }
        }
    }
    for landing in &log.landings {
        if landing.branch.as_ref() == branch {
            for change in &landing.changes {
                if change.task == task {
                    return true;
                }
            }
        }
    }
    false
}

fn work_focus(task: u64) -> TourFocus {
    TourFocus::Work { tasks: Box::new([task]) }
}
