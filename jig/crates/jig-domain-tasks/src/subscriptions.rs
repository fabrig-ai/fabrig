//! Standing task and timer interests with merged inbox hints (domain/tasks/inbox.md, section 1,
//! and domain/tasks/messages.md, section 4). Each subscription stays in its owner's task row.
//! Root assigns numbers and translates state/timer requests into messages in
//! the same decision; connector topics are routed through the application.
use crate::domain::{Domain, entrance, publish, record, refused, task_mut};
use crate::{
    Hint, Limits, MessageFamily, MessageKind, NewsClass, NoticeState, Phase, Problem, Refusal, Request, Subscription,
    SubscriptionKind, Word,
};
use alloc::boxed::Box;
use skein_lib::{Duration, Env, List, Queue, ReplyTo, Set, Wall};

pub(crate) fn hint_of(kind: &MessageKind) -> Option<u64> {
    match crate::message_family(kind) {
        MessageFamily::Hint(
            Hint::Notice { subscription, .. } | Hint::Timer { subscription } | Hint::News { subscription, .. },
        ) => Some(subscription),
        MessageFamily::Hint(Hint::Cadence)
        | MessageFamily::Spoken(_)
        | MessageFamily::Slot(_)
        | MessageFamily::Separate(_)
        | MessageFamily::Result
        | MessageFamily::Virtual => None,
    }
}

pub(crate) fn credit(task: &crate::TaskRecord, limits: &Limits) -> Option<(usize, usize)> {
    let (count, bytes) = credit_replacing(task, limits, None)?;
    Some((count.checked_add(crate::cadence::credit(task.cadence(), &task.inbox))?, bytes))
}

pub(crate) fn credit_replacing(
    task: &crate::TaskRecord,
    limits: &Limits,
    replacing: Option<u64>,
) -> Option<(usize, usize)> {
    let mut count = 0_usize;
    let mut bytes = 0_usize;
    // A separate news event does not fill the subscription's merged slot.
    // A tracked goal keeps one merged core-news slot, numbered zero because
    // externally assigned subscriptions are nonzero (domain/connectors.md, 8).
    if task.tracked.is_some() {
        let mut waiting = false;
        for word in &task.inbox {
            waiting |= !word.each && hint_of(&word.kind) == Some(0);
        }
        if !waiting {
            count = count.checked_add(1)?;
            bytes = bytes.checked_add(usize::try_from(limits.message_bytes).ok()?)?;
        }
    }
    for subscription in &task.subscriptions {
        if replacing == Some(subscription.number) {
            continue;
        }
        let mut waiting = false;
        for word in &task.inbox {
            if !word.each && hint_of(&word.kind) == Some(subscription.number) {
                waiting = true;
            }
        }
        if !waiting {
            count = count.checked_add(1)?;
            bytes = bytes.checked_add(usize::try_from(limits.result_bytes.max(limits.message_bytes)).ok()?)?;
        }
    }
    Some((count, bytes))
}

fn find(task: &crate::TaskRecord, number: u64) -> Option<Subscription> {
    for subscription in &task.subscriptions {
        if subscription.number == number {
            return Some(*subscription);
        }
    }
    None
}

fn arm(domain: &mut Domain, env: &Env<Limits>, subscription: Subscription) {
    match subscription.kind {
        SubscriptionKind::Timer { at, .. } => {
            let due = env.now.saturating_add(Duration::from_nanos(at.as_nanos().saturating_sub(env.wall.as_nanos())));
            assert!(domain.timers.arm(subscription.number, due).is_ok(), "timer subscription room admitted");
        }
        SubscriptionKind::Task { .. } | SubscriptionKind::Topic { .. } => {}
    }
}

pub(crate) enum Admission {
    Own,
    Topic,
}

/// The shared admission room for a live task's standing interests.
#[must_use]
pub fn kept_capacity(limits: &Limits) -> Option<u32> {
    limits.subscriptions.checked_add(1)
}

pub(crate) fn subscribe(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    number: u64,
    subscription: Subscription,
    (admission, reads_project): (Admission, bool),
    out: &mut Queue<Request>,
) {
    let to = match entrance(domain, to, number) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(number), why, out),
    };
    if let Err(problem) = check(domain, &env.limits, number, subscription, (admission, reads_project), None) {
        return crate::capacity::refused(domain, env, to, *problem, out);
    }
    install(domain, env, number, subscription);
    publish(domain, env, number, out);
    match subscription.kind {
        SubscriptionKind::Task { target, held: true, .. } => {
            let watched = record(domain, target).expect("watched target live");
            match watched.phase {
                Phase::Held { .. } => out.push(Request::Notify {
                    task: number,
                    subscription: subscription.number,
                    target,
                    state: NoticeState::Held { revision: watched.revisions.hold },
                    words: Box::new([]),
                }),
                Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => {}
            }
        }
        SubscriptionKind::Task { .. } | SubscriptionKind::Timer { .. } | SubscriptionKind::Topic { .. } => {}
    }
    out.push(Request::Done { reply_to: to });
}

/// Preflight the ordinary subscription rules without changing the row. A replacement
/// may reuse the old condition's subscription, timer and inbox room.
pub(crate) fn check(
    domain: &Domain,
    limits: &Limits,
    number: u64,
    subscription: Subscription,
    (admission, reads_project): (Admission, bool),
    replaces: Option<u64>,
) -> Result<(), Box<Problem>> {
    let task = record(domain, number).expect("subscriber live");
    let problem = Problem::new(Some(number), Refusal::Subscription);
    if !crate::moving::mutable(&task.phase) {
        return Err(Box::new(Problem { why: Refusal::State, ..problem }));
    }
    let old = check_count(limits, task, subscription.number, replaces)?;
    let connector_topic = match admission {
        Admission::Own => false,
        Admission::Topic => true,
    };
    let timer = match subscription.kind {
        SubscriptionKind::Task { target, held, result } => {
            let why = Problem { why: Refusal::Reference, ..problem.clone() };
            let Some(watched) = record(domain, target) else { return Err(Box::new(why)) };
            let reachable =
                crate::refs::allows(domain, number, target) || reads_project && watched.project == task.project;
            if !reachable || (!held && !result) {
                return Err(Box::new(why));
            }
            false
        }
        SubscriptionKind::Timer { period, .. } => {
            if period == Some(Duration::ZERO) {
                return Err(Box::new(problem));
            }
            true
        }
        SubscriptionKind::Topic { .. } => {
            if !connector_topic {
                return Err(Box::new(problem));
            }
            false
        }
    };
    let old_kind = if let Some(old) = old { Some(old.kind) } else { None };
    let replacing_timer = match old_kind {
        Some(SubscriptionKind::Timer { .. }) => true,
        Some(SubscriptionKind::Task { .. } | SubscriptionKind::Topic { .. }) | None => false,
    };
    if timer && !replacing_timer && domain.timer_subscriptions == domain.timer_capacity {
        return Err(Box::new(Problem { why: Refusal::Busy, ..problem }));
    }
    check_inbox(domain, limits, number, subscription.number, old, (0, 0))
}

/// Check a subscription's kept room, including any result credits made with it.
pub(crate) fn check_room(
    domain: &Domain,
    limits: &Limits,
    task: &crate::TaskRecord,
    subscription: u64,
    replaces: Option<u64>,
    (additional_count, additional_bytes): (u32, usize),
) -> Result<(), Box<Problem>> {
    let old = check_count(limits, task, subscription, replaces)?;
    check_inbox(domain, limits, task.number, subscription, old, (additional_count, additional_bytes))
}

fn check_count(
    limits: &Limits,
    task: &crate::TaskRecord,
    subscription: u64,
    replaces: Option<u64>,
) -> Result<Option<Subscription>, Box<Problem>> {
    let number = task.number;
    if subscription == 0 || find(task, subscription).is_some() {
        return Err(Box::new(Problem::new(Some(number), Refusal::Subscription)));
    }
    let old = find(task, replaces.unwrap_or(0));
    let count_limit = kept_capacity(limits).expect("validated subscriptions");
    let capacity = crate::Capacity {
        project: Some(task.project),
        by: crate::Party::Task(number),
        action: crate::CapacityAction::Subscription { number: subscription },
        cause: crate::CapacityCause::Subscriptions { limit: count_limit },
    };
    if task.subscriptions.len().saturating_sub(usize::from(old.is_some())) >= skein_lib::usize_of(count_limit) {
        return Err(Box::new(Problem::capacity(Some(number), Refusal::Busy, capacity)));
    }
    Ok(old)
}

fn check_inbox(
    domain: &Domain,
    limits: &Limits,
    number: u64,
    subscription: u64,
    old: Option<Subscription>,
    (additional_count, additional_bytes): (u32, usize),
) -> Result<(), Box<Problem>> {
    let reserve = skein_lib::usize_of(limits.result_bytes.max(limits.message_bytes));
    let replacing = if let Some(old) = old { Some(old.number) } else { None };
    if !crate::inbox::room_replacing_subscription(
        domain,
        limits,
        number,
        1_u32.saturating_add(additional_count),
        reserve.saturating_add(additional_bytes),
        replacing,
    ) {
        return Err(Box::new(Problem::capacity(
            Some(number),
            Refusal::Busy,
            crate::Capacity {
                project: Some(record(domain, number).expect("subscriber live").project),
                by: crate::Party::Task(number),
                action: crate::CapacityAction::Subscription { number: subscription },
                cause: crate::capacity::inbox(number, limits),
            },
        )));
    }
    Ok(())
}

/// Install an admitted subscription in its owner's row, without publishing a partial decision.
pub(crate) fn install(domain: &mut Domain, env: &Env<Limits>, number: u64, subscription: Subscription) {
    let row = task_mut(domain, number).expect("subscriber live");
    let count_limit = kept_capacity(&env.limits).expect("validated subscriptions");
    let mut next = List::with_capacity(count_limit);
    for old in &row.record.subscriptions {
        next.push(*old).expect("bounded subscriptions");
    }
    next.push(subscription).expect("subscription room preflighted");
    row.record.subscriptions = next.into_boxed();
    if let SubscriptionKind::Timer { .. } = subscription.kind {
        domain.timer_subscriptions = domain.timer_subscriptions.checked_add(1).expect("timer room admitted");
    }
    arm(domain, env, subscription);
}

pub(crate) fn unsubscribe(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    number: u64,
    subscription: u64,
    out: &mut Queue<Request>,
) {
    let to = match entrance(domain, to, number) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(number), why, out),
    };
    if !crate::questions::holdings::conditions::subscription_ended(domain, env, number, subscription, out)
        && !disarm(domain, &env.limits, number, subscription)
    {
        return refused(to, Some(number), Refusal::Subscription, out);
    }
    publish(domain, env, number, out);
    out.push(Request::Done { reply_to: to });
}

/// Remove a condition and any undelivered hint. A condition may already have fired.
pub(crate) fn disarm(domain: &mut Domain, limits: &Limits, number: u64, subscription: u64) -> bool {
    let Some(row) = task_mut(domain, number) else { return false };
    let Some(removed) = find(&row.record, subscription) else { return false };
    forget(&mut row.record, subscription);
    let mut inbox = List::with_capacity(limits.inbox_messages);
    for word in &row.record.inbox {
        if hint_of(&word.kind) != Some(subscription) {
            inbox.push(word.clone()).expect("inbox subset bounded");
        }
    }
    row.record.inbox = inbox.into_boxed();
    release_timer(domain, removed);
    true
}

fn forget(task: &mut crate::TaskRecord, subscription: u64) {
    let mut next = List::with_capacity(u32::try_from(task.subscriptions.len()).expect("bounded subscriptions"));
    for old in &task.subscriptions {
        if old.number != subscription {
            next.push(*old).expect("subscription subset bounded");
        }
    }
    task.subscriptions = next.into_boxed();
}

pub(crate) fn reading_lost(domain: &Domain, project: u32, parties: &[u64], out: &mut Queue<Request>) {
    let mut lost = Set::with_capacity(u32::try_from(parties.len()).expect("bounded previous roster"));
    for party in parties {
        assert!(lost.insert(*party).is_ok(), "one set place per previous holder");
    }
    for (number, _) in &domain.names {
        let task = record(domain, *number).expect("indexed subscriber");
        if task.project != project || task.subscriptions.is_empty() {
            continue;
        }
        let Some(root) = record(domain, task.root) else { continue };
        match root.requester {
            crate::Party::Person(party) if lost.contains(&party) => {}
            crate::Party::Person(_) | crate::Party::Task(_) | crate::Party::Deployment { .. } => continue,
        }
        for subscription in &task.subscriptions {
            match subscription.kind {
                SubscriptionKind::Task { target, .. } if !crate::refs::allows(domain, *number, target) => {
                    out.push(Request::Notify {
                        task: *number,
                        subscription: subscription.number,
                        target,
                        state: NoticeState::Unreadable,
                        words: Box::new([]),
                    });
                }
                SubscriptionKind::Task { .. } | SubscriptionKind::Timer { .. } | SubscriptionKind::Topic { .. } => {}
            }
        }
    }
}

pub(crate) fn release_timer(domain: &mut Domain, subscription: Subscription) {
    match subscription.kind {
        SubscriptionKind::Timer { .. } => {
            domain.timers.cancel(subscription.number);
            domain.timer_subscriptions = domain.timer_subscriptions.checked_sub(1).expect("live timer held room");
        }
        SubscriptionKind::Task { .. } | SubscriptionKind::Topic { .. } => {}
    }
}

fn matches_kind(kind: &MessageKind, subscription: &SubscriptionKind) -> bool {
    match crate::message_family(kind) {
        MessageFamily::Hint(Hint::Notice { target, .. }) => match subscription {
            SubscriptionKind::Task { target: watched, .. } => target == *watched,
            SubscriptionKind::Timer { .. } | SubscriptionKind::Topic { .. } => false,
        },
        MessageFamily::Hint(Hint::Timer { .. }) => match subscription {
            SubscriptionKind::Timer { .. } => true,
            SubscriptionKind::Task { .. } | SubscriptionKind::Topic { .. } => false,
        },
        MessageFamily::Hint(Hint::News { class, .. }) => match subscription {
            SubscriptionKind::Topic { .. } => class != NewsClass::Dropped,
            SubscriptionKind::Task { .. } | SubscriptionKind::Timer { .. } => false,
        },
        MessageFamily::Hint(Hint::Cadence)
        | MessageFamily::Spoken(_)
        | MessageFamily::Slot(_)
        | MessageFamily::Separate(_)
        | MessageFamily::Result
        | MessageFamily::Virtual => false,
    }
}

pub(crate) fn notice(domain: &mut Domain, env: &Env<Limits>, number: u64, word: Word, out: &mut Queue<Request>) {
    let Some(task) = record(domain, number) else { return };
    let Some(subscription_number) = hint_of(&word.kind) else { return };
    let subscription = match find(task, subscription_number) {
        Some(subscription) => subscription,
        None => {
            if subscription_number != 0
                || task.tracked.is_none()
                || word.kind != (MessageKind::News { subscription: 0, class: NewsClass::Kept })
                || word.words.len() > skein_lib::length::usize_of(env.limits.message_bytes)
            {
                return;
            }
            Subscription { number: 0, kind: SubscriptionKind::Topic { connector: 0, topic: 0 } }
        }
    };
    let matching = matches_kind(&word.kind, &subscription.kind);
    if !matching
        || word.number == 0
        || word.number <= task.last_message
        || word.words.len() > skein_lib::length::usize_of(env.limits.result_bytes.max(env.limits.message_bytes))
    {
        return;
    }
    if domain.repeated_news(&env.limits, number, &word)
        || deferral_notice(domain, env, number, subscription_number, &word.kind, out)
    {
        return;
    }
    let prepared = crate::inbox::prepare(domain, &env.limits, number, word, crate::inbox::Admission::Merged)
        .expect("subscribed hint has a merged inbox slot");
    let disarm = if let MessageKind::Notice { state: NoticeState::Unreadable, .. } = prepared.word.kind {
        Some(subscription_number)
    } else {
        None
    };
    keep_hint(domain, env, number, prepared, disarm, out);
    match subscription.kind {
        SubscriptionKind::Timer { period: Some(period), .. } => {
            let at = Wall::from_nanos(env.wall.as_nanos().saturating_add(period.as_nanos()));
            let row = task_mut(domain, number).expect("subscriber live");
            let mut next =
                List::with_capacity(u32::try_from(row.record.subscriptions.len()).expect("bounded subscriptions"));
            for old in &row.record.subscriptions {
                if old.number == subscription_number {
                    next.push(Subscription {
                        number: old.number,
                        kind: SubscriptionKind::Timer { at, period: Some(period) },
                    })
                    .expect("bounded subscriptions");
                } else {
                    next.push(*old).expect("bounded subscriptions");
                }
            }
            row.record.subscriptions = next.into_boxed();
            publish(domain, env, number, out);
            arm(
                domain,
                env,
                Subscription {
                    number: subscription_number,
                    kind: SubscriptionKind::Timer { at, period: Some(period) },
                },
            );
        }
        SubscriptionKind::Timer { period: None, .. } => {
            let row = task_mut(domain, number).expect("subscriber live");
            let mut next =
                List::with_capacity(u32::try_from(row.record.subscriptions.len()).expect("bounded subscriptions"));
            for old in &row.record.subscriptions {
                if old.number != subscription_number {
                    next.push(*old).expect("bounded subscriptions");
                }
            }
            row.record.subscriptions = next.into_boxed();
            release_timer(domain, subscription);
            publish(domain, env, number, out);
        }
        SubscriptionKind::Task { .. } | SubscriptionKind::Topic { .. } => {}
    }
    crate::closer::ask(domain, number, out);
}

/// Keep a numbered merged hint in its reservation, then apply its normal wake rule.
pub(crate) fn keep_hint(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    prepared: crate::inbox::Prepared,
    disarm: Option<u64>,
    out: &mut Queue<Request>,
) {
    let row = task_mut(domain, number).expect("hint recipient live");
    row.record.last_message = prepared.word.number;
    row.record.inbox = prepared.inbox;
    // The final notice uses the watch’s reserved slot before releasing it.
    if let Some(subscription) = disarm {
        forget(&mut row.record, subscription);
    }
    crate::activity::message(&mut row.record, &prepared.activity_word, env.limits.inbox_messages, out);
    publish(domain, env, number, out);
    crate::wake::received(domain, env, number, prepared.previous, prepared.word, out);
}

fn deferral_notice(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    subscription: u64,
    kind: &MessageKind,
    out: &mut Queue<Request>,
) -> bool {
    use crate::questions::holdings::conditions;
    match crate::message_family(kind) {
        MessageFamily::Hint(Hint::Notice { state: NoticeState::Unreadable, .. }) => {
            conditions::subscription_ended(domain, env, task, subscription, out)
        }
        MessageFamily::Hint(
            Hint::Timer { .. }
            | Hint::Notice { state: NoticeState::Done | NoticeState::Failed | NoticeState::Cancelled, .. },
        ) => conditions::subscription_met(domain, task, subscription, out),
        MessageFamily::Hint(
            Hint::Cadence | Hint::News { .. } | Hint::Notice { state: NoticeState::Held { .. }, .. },
        )
        | MessageFamily::Spoken(_)
        | MessageFamily::Slot(_)
        | MessageFamily::Separate(_)
        | MessageFamily::Result
        | MessageFamily::Virtual => false,
    }
}

pub(crate) fn notify_state(
    domain: &Domain,
    target: u64,
    state: NoticeState,
    words: &[u8],
    out: &mut Queue<Request>,
) -> bool {
    let mut emitted = false;
    for (number, _) in &domain.names {
        let task = record(domain, *number).expect("indexed subscriber");
        for subscription in &task.subscriptions {
            match subscription.kind {
                SubscriptionKind::Task { target: watched, held, result } if watched == target => {
                    let interested = match state {
                        NoticeState::Held { .. } => held,
                        NoticeState::Done | NoticeState::Failed | NoticeState::Cancelled => result,
                        NoticeState::Unreadable => false,
                    };
                    if interested {
                        out.push(Request::Notify {
                            task: *number,
                            subscription: subscription.number,
                            target,
                            state,
                            words: words.into(),
                        });
                        emitted = true;
                    }
                }
                SubscriptionKind::Task { .. } | SubscriptionKind::Timer { .. } | SubscriptionKind::Topic { .. } => {}
            }
        }
    }
    emitted
}

pub(crate) fn timer_due(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some(subscription) = domain.timers.expire(env.now) else { return };
    for (number, _) in &domain.names {
        let task = record(domain, *number).expect("indexed task");
        if let Some(found) = find(task, subscription) {
            match found.kind {
                SubscriptionKind::Timer { .. } => out.push(Request::Timer { task: *number, subscription }),
                SubscriptionKind::Task { .. } | SubscriptionKind::Topic { .. } => {}
            }
            return;
        }
    }
}

pub(crate) fn restore(domain: &mut Domain, env: &Env<Limits>) {
    let numbers = crate::domain::snapshot(domain, env.limits.tasks);
    for number in numbers.into_boxed() {
        let task = record(domain, number).expect("restored task live");
        for subscription in task.subscriptions.clone() {
            arm(domain, env, subscription);
        }
    }
}
