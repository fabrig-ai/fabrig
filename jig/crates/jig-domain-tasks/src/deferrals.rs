//! Admission and disarming of holding deferrals (jig/docs/design/domain/tasks/deferrals.md, 3 and 6).

use crate::domain::{Domain, entrance, record, task_mut};
use crate::{
    DeferUntil, Deferral, DeferralRefusal, HoldingState, Limits, Problem, QuestionCredit, Refusal, Request,
    Subscription, SubscriptionKind,
};
use alloc::boxed::Box;
use skein_lib::{Duration, Env, Queue, ReplyTo, Set, Wall};

/// Maximum UTF-8 bytes in a deferral's reason.
pub const DEFERRAL_WORDS: usize = 200;

/// The longest a holding can be deferred.
pub const DEFERRAL_HORIZON: Duration = Duration::from_secs(6 * 60 * 60);

pub(crate) fn horizon(since: Wall) -> Wall {
    Wall::from_nanos(since.as_nanos().saturating_add(DEFERRAL_HORIZON.as_nanos()))
}

/// A timed deferral meets through its own timer, including at the horizon.
pub(crate) fn ends_at(deferral: &Deferral) -> Option<Wall> {
    match deferral.until {
        DeferUntil::Answer { .. } | DeferUntil::Task { .. } if deferral.met.is_none() => Some(horizon(deferral.since)),
        DeferUntil::Answer { .. } | DeferUntil::Task { .. } | DeferUntil::At { .. } => None,
    }
}

pub(crate) struct Act {
    pub project: u32,
    pub task: u64,
    pub attempt: u32,
    pub asker: u64,
    pub question: u64,
    pub until: DeferUntil,
    pub words: Box<[u8]>,
    pub at: Wall,
    pub bound: Option<Wall>,
    pub subscription: Option<u64>,
    pub reads_project: bool,
}

pub(crate) fn defer(domain: &mut Domain, env: &Env<Limits>, to: ReplyTo, act: Act, out: &mut Queue<Request>) {
    let to = match entrance(domain, to, act.task) {
        Ok(to) => to,
        Err((to, why)) => return crate::domain::refused(to, Some(act.task), why, out),
    };
    let subscription = match check(domain, &env.limits, &act) {
        Ok(subscription) => subscription,
        Err(problem) => return crate::capacity::refused(domain, env, to, *problem, out),
    };
    let question = act.question;
    install(domain, env, act, subscription);
    out.push(Request::Deferred { reply_to: to, message: question, subject: None });
}

pub(crate) fn install(domain: &mut Domain, env: &Env<Limits>, act: Act, subscription: Option<Subscription>) {
    let row = credit(domain, act.asker, act.question).expect("admitted live question");
    let old = condition_number(domain, act.asker, row);
    let condition = replace_condition(domain, env, act.task, old, subscription);
    let (place, owner) = holding_slot(domain, act.task, act.asker, act.question).expect("admitted current holding");
    let holding = place.get_or_insert(HoldingState::EMPTY);
    holding.deferral = Some(Deferral {
        until: act.until,
        words: act.words,
        since: act.at,
        attempt: act.attempt,
        condition,
        met: None,
    });
    crate::questions::changed(domain, owner);
    crate::questions::holdings::pace::changed(domain, act.task);
    if let Some(target) = crate::questions::holdings::escalation::deferred_to(domain, act.task, act.until) {
        domain.link_question(act.task, act.asker, act.question, target);
    }
}

fn condition_number(domain: &Domain, asker: u64, credit: &QuestionCredit) -> Option<u64> {
    current_deferral(domain, asker, credit)?.condition
}

fn check(domain: &Domain, limits: &Limits, act: &Act) -> Result<Option<Subscription>, Box<Problem>> {
    let holder = record(domain, act.task).expect("deferring task live");
    if holder.project != act.project || !crate::moving::mutable(&holder.phase) {
        return Err(Box::new(Problem::new(Some(act.task), Refusal::State)));
    }
    let Some(open) = credit(domain, act.asker, act.question) else {
        if let Some(why) = domain.late_task_answer(act.asker, act.task, act.question) {
            return Err(Box::new(Problem::new(Some(act.asker), why)));
        }
        // Numbers are deployment-wide. A question live on a different credit is not held here.
        let why = if domain.question_owners.contains_key(&act.question) {
            DeferralRefusal::NotHeld { question: act.question }
        } else {
            DeferralRefusal::NotOpen { question: act.question }
        };
        return Err(refusal(act.task, why));
    };
    let asker = record(domain, act.asker).expect("open question's asker is live");
    if asker.project != act.project || open.ticket(act.asker).current_task() != Some(act.task) {
        return Err(refusal(act.task, DeferralRefusal::NotHeld { question: act.question }));
    }
    let Some(bound) = act.bound else {
        return Err(refusal(act.task, DeferralRefusal::NoBound { question: act.question }));
    };
    if !valid_words(&act.words) {
        return Err(refusal(act.task, DeferralRefusal::Words));
    }
    let subscription = check_until(
        domain,
        limits,
        holder,
        UntilCheck {
            until: act.until,
            at: act.at,
            bound: Some(UntilBound::Question { question: act.question, at: bound }),
            subscription: act.subscription,
            reads_project: act.reads_project,
            replacing: condition_number(domain, act.asker, open),
        },
    )?;
    if closes_circle(domain, limits, act.question, act.until) {
        let mut problem = Problem::new(Some(act.task), Refusal::Circle { cut: false });
        problem.set_deferral(Some(DeferralRefusal::Circle { question: act.question }), None);
        return Err(Box::new(problem));
    }
    Ok(subscription)
}

pub(crate) enum UntilBound {
    Question { question: u64, at: Wall },
    Stall { at: Wall },
}

impl UntilBound {
    fn refuse_at(self, at: Wall) -> Option<DeferralRefusal> {
        match self {
            Self::Question { question, at: bound } if at >= bound => Some(DeferralRefusal::AtBound { question, bound }),
            Self::Stall { at: stall } if at >= stall => Some(DeferralRefusal::AtStall { stall }),
            Self::Question { .. } | Self::Stall { .. } => None,
        }
    }
}

pub(crate) struct UntilCheck {
    pub until: DeferUntil,
    pub at: Wall,
    pub bound: Option<UntilBound>,
    pub subscription: Option<u64>,
    pub reads_project: bool,
    pub replacing: Option<u64>,
}

pub(crate) fn check_until(
    domain: &Domain,
    limits: &Limits,
    holder: &crate::TaskRecord,
    check: UntilCheck,
) -> Result<Option<Subscription>, Box<Problem>> {
    let number = holder.number;
    let kind = match check.until {
        DeferUntil::Answer { question } => {
            if question_credit(holder, question).is_none() {
                return Err(refusal(number, DeferralRefusal::Answer { question }));
            }
            return Ok(None);
        }
        DeferUntil::Task { task } => SubscriptionKind::Task { target: task, held: false, result: true },
        DeferUntil::At { at } => {
            if at <= check.at {
                return Err(refusal(number, DeferralRefusal::AtPast));
            }
            if let Some(bound) = check.bound
                && let Some(why) = bound.refuse_at(at)
            {
                return Err(refusal(number, why));
            }
            let horizon = horizon(check.at);
            if at > horizon {
                return Err(refusal(number, DeferralRefusal::AtHorizon { horizon: horizon.as_nanos() }));
            }
            SubscriptionKind::Timer { at, period: None }
        }
    };
    let subscription = Subscription { number: check.subscription.unwrap_or(0), kind };
    if let Err(mut problem) = crate::subscriptions::check(
        domain,
        limits,
        number,
        subscription,
        (crate::subscriptions::Admission::Own, check.reads_project),
        check.replacing,
    ) {
        if let DeferUntil::Task { task } = check.until {
            problem.set_deferral(Some(DeferralRefusal::Task { task }), None);
        }
        return Err(problem);
    }
    Ok(Some(subscription))
}

/// Replace an admitted condition without publishing a partial decision.
pub(crate) fn replace_condition(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    old: Option<u64>,
    new: Option<Subscription>,
) -> Option<u64> {
    if let Some(old) = old {
        disarm(domain, &env.limits, task, old);
    }
    if let Some(subscription) = new {
        crate::subscriptions::install(domain, env, task, subscription);
        crate::questions::changed(domain, task);
        return Some(subscription.number);
    }
    None
}

pub(crate) fn refusal(task: u64, why: DeferralRefusal) -> Box<Problem> {
    let mut problem = Problem::new(Some(task), Refusal::State);
    problem.set_deferral(Some(why), None);
    Box::new(problem)
}

pub(crate) fn valid_words(words: &[u8]) -> bool {
    if words.is_empty() || words.len() > DEFERRAL_WORDS {
        return false;
    }
    if !skein_lib::bytes::is_utf8(words) {
        return false;
    }
    for line_break in [b"\n".as_slice(), b"\r", b"\x0b", b"\x0c", b"\xc2\x85", b"\xe2\x80\xa8", b"\xe2\x80\xa9"] {
        if skein_lib::bytes::find(words, line_break).is_some() {
            return false;
        }
    }
    true
}

#[expect(clippy::manual_find, reason = "a bounded scan of the asker's credits without closures")]
fn question_credit(row: &crate::TaskRecord, question: u64) -> Option<&QuestionCredit> {
    for credit in &row.questions {
        if credit.number == question {
            return Some(credit);
        }
    }
    None
}

pub(crate) fn credit(domain: &Domain, asker: u64, question: u64) -> Option<&QuestionCredit> {
    question_credit(record(domain, asker)?, question)
}

#[expect(clippy::manual_find, reason = "a bounded scan of the asker's credits without closures")]
pub(crate) fn credit_mut(domain: &mut Domain, asker: u64, question: u64) -> Option<&mut QuestionCredit> {
    for credit in &mut task_mut(domain, asker)?.record.questions {
        if credit.number == question {
            return Some(credit);
        }
    }
    None
}

/// The current holding's slot and the task that saves it.
pub(crate) fn holding_slot(
    domain: &mut Domain,
    holder: u64,
    asker: u64,
    question: u64,
) -> Option<(&mut Option<HoldingState>, u64)> {
    let credit = credit(domain, asker, question)?;
    if credit.ticket(asker).current_task() != Some(holder) {
        return None;
    }
    if credit.offer.is_none() {
        return Some((first_holding_mut(domain, holder, question)?, holder));
    }
    let offer = credit_mut(domain, asker, question)?.offer.as_mut()?;
    Some((&mut offer.holding, asker))
}

fn first_holding_mut(domain: &mut Domain, holder: u64, question: u64) -> Option<&mut Option<HoldingState>> {
    for line in &mut task_mut(domain, holder)?.record.question_lines {
        if line.message == question && line.answer.is_none() {
            return Some(&mut line.holding);
        }
    }
    None
}

impl Domain {
    /// The deferral in the question's current holding, not its pass-up context.
    #[must_use]
    pub fn question_deferral(&self, asker: u64, question: u64) -> Option<&Deferral> {
        self.question_holding(asker, question)?.deferral.as_ref()
    }

    /// State of a question's current task holding, not its pass-up context.
    #[must_use]
    pub fn question_holding(&self, asker: u64, question: u64) -> Option<&HoldingState> {
        current_holding(self, asker, credit(self, asker, question)?)
    }
}

fn current_deferral<'a>(domain: &'a Domain, asker: u64, credit: &'a QuestionCredit) -> Option<&'a Deferral> {
    current_holding(domain, asker, credit)?.deferral.as_ref()
}

pub(crate) fn current_holding<'a>(
    domain: &'a Domain,
    asker: u64,
    credit: &'a QuestionCredit,
) -> Option<&'a HoldingState> {
    let task = credit.ticket(asker).current_task()?;
    if let Some(offer) = &credit.offer {
        return offer.holding.as_ref();
    }
    for line in &record(domain, task)?.question_lines {
        if line.message == credit.number && line.answer.is_none() {
            return line.holding.as_ref();
        }
    }
    None
}

pub(crate) fn disarm(domain: &mut Domain, limits: &Limits, task: u64, condition: u64) {
    if crate::subscriptions::disarm(domain, limits, task, condition) {
        crate::questions::changed(domain, task);
    }
}

/// Disarm the current holding and leave only the reason as possible pass-up context.
/// On settlement `credit` is the removed credit; on other exits it is still live.
pub(crate) fn leave(domain: &mut Domain, limits: &Limits, asker: u64, credit: &QuestionCredit) -> Option<Deferral> {
    let task = credit.ticket(asker).current_task()?;
    let mut deferral = if let Some(offer) = &credit.offer {
        let deferral = offer.holding.as_ref()?.deferral.clone();
        if let Some(live) = credit_mut(domain, asker, credit.number)
            && let Some(offer) = &mut live.offer
        {
            offer.holding = None;
            crate::questions::changed(domain, asker);
        }
        deferral
    } else {
        let mut holding = first_holding_mut(domain, task, credit.number)?.take()?;
        crate::questions::changed(domain, task);
        holding.deferral.take()
    };
    if let Some(deferral) = &mut deferral {
        if let Some(condition) = deferral.condition.take() {
            disarm(domain, limits, task, condition);
        }
        deferral.met = None;
    }
    crate::questions::holdings::pace::changed(domain, task);
    deferral
}

fn closes_circle(domain: &Domain, limits: &Limits, question: u64, until: DeferUntil) -> bool {
    let mut walk = Circle {
        question,
        closed: false,
        found: Set::with_capacity(limits.tree_tasks),
        next: Queue::with_capacity(limits.tree_tasks),
    };
    if walk.found.insert(question).is_err() || !walk.extend(domain, until) {
        return false;
    }
    for _ in 0..limits.tree_tasks {
        if walk.closed {
            return true;
        }
        let Some(number) = walk.next.pop() else { return false };
        let Some(asker) = domain.question_owners.get(&number) else { continue };
        let Some(credit) = credit(domain, *asker, number) else { continue };
        if let Some(deferral) = current_deferral(domain, *asker, credit)
            && !walk.extend(domain, deferral.until)
        {
            return false;
        }
    }
    false
}

struct Circle {
    question: u64,
    closed: bool,
    found: Set<u64>,
    next: Queue<u64>,
}

impl Circle {
    fn extend(&mut self, domain: &Domain, until: DeferUntil) -> bool {
        match until {
            DeferUntil::Answer { question } => {
                let Some(asker) = domain.question_owners.get(&question) else { return true };
                let Some(credit) = credit(domain, *asker, question) else { return true };
                self.add(*asker, credit)
            }
            DeferUntil::Task { task } => {
                let Some(ending) = record(domain, task) else { return true };
                for credit in &ending.questions {
                    if credit.addressed() == ending.requester && !self.add(task, credit) {
                        return false;
                    }
                    if self.closed {
                        return true;
                    }
                }
                true
            }
            DeferUntil::At { .. } => true,
        }
    }

    fn add(&mut self, asker: u64, credit: &QuestionCredit) -> bool {
        // A party has no holding to follow. The question's own number stays the same at a pass-up.
        if credit.ticket(asker).current_task().is_none() {
            return true;
        }
        if credit.number == self.question {
            self.closed = true;
            return true;
        }
        match self.found.insert(credit.number) {
            Ok(true) => self.next.push(credit.number),
            Ok(false) => {}
            Err(_) => return false,
        }
        true
    }
}
