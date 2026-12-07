//! Task continuations and root-numbered notices
//! (jig/docs/design/domain/engine/vocabulary.md, 1.4).

use crate::{Core, Limits};
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, Wall};

pub(crate) fn person_stall_due(core: &mut Core, env: &Env<Limits>, task: u64, pending: &mut Queue<tasks::Request>) {
    let Some(row) = core.tasks.task(task) else { return };
    let Some(wait) = row.person_wait() else { return };
    let offer = crate::admission::escalation::next_person_holder(core, &env.limits, row);
    let message = if wait.notice.is_none() {
        Some(crate::fresh(&mut core.counters, crate::Family::Message).expect("person stall number admitted"))
    } else {
        None
    };
    crate::routing::step::step_tasks(core, env, tasks::Event::PersonStallNotice { task, message, offer }, pending);
}

pub(crate) fn person_stall_restored(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    pending: &mut Queue<tasks::Request>,
) {
    let Some(row) = core.tasks.task(task) else { return };
    let may_pass = crate::admission::escalation::next_person_holder(core, &env.limits, row).is_some();
    crate::routing::step::step_tasks(core, env, tasks::Event::RearmPersonStall { task, may_pass }, pending);
}

pub(crate) fn question_owed_due(core: &mut Core, env: &Env<Limits>, task: u64, pending: &mut Queue<tasks::Request>) {
    let message = crate::fresh(&mut core.counters, crate::Family::Message).expect("question reminder number admitted");
    let mut follow = Queue::uncapped();
    crate::routing::step::step_tasks(core, env, tasks::Event::QuestionOwedNotice { task, message }, &mut follow);
    for _ in 0..follow.len() {
        pending.push(follow.pop().expect("question notice output count"));
    }
}

pub(crate) fn holding_entries_due(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    entries: Box<[tasks::HoldingEntry]>,
    pending: &mut Queue<tasks::Request>,
) {
    let mut numbered = List::with_capacity(u32::try_from(entries.len()).expect("bounded holding entries"));
    let mut follow = Queue::uncapped();
    for entry in entries {
        match &entry.holding {
            tasks::HoldingRef::Question { question } => {
                if let Some(pass) =
                    crate::runs::waits::alarm::pass_before_meeting(core, env, task, *question, &mut follow)
                {
                    crate::routing::step::step_tasks(core, env, pass, &mut follow);
                    continue;
                }
            }
            tasks::HoldingRef::Decision { decision } => {
                if let Some(stall) = decision.stall(&core.tasks, &env.limits.tasks, task, env.wall) {
                    follow.push(stall);
                    continue;
                }
            }
            tasks::HoldingRef::Connector { .. } | tasks::HoldingRef::Message { .. } => {}
        }
        let number = crate::fresh(&mut core.counters, crate::Family::Message).expect("holding entry number admitted");
        numbered.push(tasks::NumberedEntry { entry, number }).expect("holding entry batch fits");
    }
    if !numbered.is_empty() {
        crate::routing::step::step_tasks(
            core,
            env,
            tasks::Event::HoldingEntries { task, entries: numbered.into_boxed() },
            &mut follow,
        );
    }
    for _ in 0..follow.len() {
        pending.push(follow.pop().expect("holding entry output count"));
    }
}

pub(crate) fn nothing_awaited_due(core: &mut Core, env: &Env<Limits>, task: u64, pending: &mut Queue<tasks::Request>) {
    let message =
        crate::fresh(&mut core.counters, crate::Family::Message).expect("nothing-awaited notice number admitted");
    let mut follow = Queue::uncapped();
    crate::routing::step::step_tasks(core, env, tasks::Event::NothingAwaitedNotice { task, message }, &mut follow);
    for _ in 0..follow.len() {
        pending.push(follow.pop().expect("nothing-awaited notice output count"));
    }
}

pub(crate) fn question_ended_due(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    questions: Box<[u64]>,
    pending: &mut Queue<tasks::Request>,
) {
    let mut notices = List::uncapped();
    for question in questions {
        let message =
            crate::fresh(&mut core.counters, crate::Family::Message).expect("question notice number admitted");
        notices.push(tasks::QuestionNotice { question, message }).expect("bounded question batch");
    }
    let mut follow = Queue::uncapped();
    crate::routing::step::step_tasks(
        core,
        env,
        tasks::Event::QuestionEndedNotice { task, notices: notices.into_boxed() },
        &mut follow,
    );
    for _ in 0..follow.len() {
        pending.push(follow.pop().expect("question notice output count"));
    }
}

pub(crate) fn met_due(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    dependency: u64,
    removed: bool,
    by: tasks::Party,
    pending: &mut Queue<tasks::Request>,
) {
    let message = crate::fresh(&mut core.counters, crate::Family::Message).expect("met notice number admitted");
    let mut follow = Queue::uncapped();
    crate::routing::step::step_tasks(
        core,
        env,
        tasks::Event::MetNotice { task, dependency, removed, by, message },
        &mut follow,
    );
    for _ in 0..follow.len() {
        pending.push(follow.pop().expect("met notice output count"));
    }
}

pub(crate) fn notify(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    subscription: u64,
    target: u64,
    state: tasks::NoticeState,
    words: Box<[u8]>,
) -> Queue<tasks::Request> {
    let event = core.notice(task, subscription, target, state, words, env.wall);
    let mut follow = Queue::uncapped();
    crate::routing::step::step_tasks(core, env, event, &mut follow);
    follow
}

pub(crate) fn timer(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    subscription: u64,
    pending: &mut Queue<tasks::Request>,
) {
    let event = core.notice_timer(task, subscription, env.wall);
    deliver_hint(core, env, event, pending);
}

pub(crate) fn cadence(core: &mut Core, env: &Env<Limits>, task: u64, turn: Wall, pending: &mut Queue<tasks::Request>) {
    let Some(row) = core.tasks.task(task) else { return };
    let from = tasks::Party::Deployment { project: row.project };
    let number = crate::fresh(&mut core.counters, crate::Family::Message).expect("cadence number admitted");
    let event = tasks::Event::Notice {
        task,
        word: tasks::Word {
            forced: false,
            number,
            from,
            kind: tasks::MessageKind::Cadence { turn },
            words: Box::new([]),
            at: env.wall,
            hits: 1,
            eligible: false,
            each: false,
            passed: None,
        },
    };
    deliver_hint(core, env, event, pending);
}

fn deliver_hint(core: &mut Core, env: &Env<Limits>, event: tasks::Event, pending: &mut Queue<tasks::Request>) {
    let mut follow = Queue::uncapped();
    crate::routing::step::step_tasks(core, env, event, &mut follow);
    for _ in 0..follow.len() {
        pending.push(follow.pop().expect("hint output count"));
    }
}
