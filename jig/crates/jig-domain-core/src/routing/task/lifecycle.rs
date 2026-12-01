//! Recurring batches, ended tasks, and connector cleanup
//! (jig/docs/design/domain/engine/vocabulary.md, 1.4).

use crate::engine::{Peer, Request};
use crate::{Core, CoreKey, Key, Limits, Output, Write};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract as contract;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, Token};

pub(crate) fn closer_due(core: &mut Core, env: &Env<Limits>, task: u64, pending: &mut Queue<tasks::Request>) {
    if !core.tasks.closer_due(task) {
        return;
    }
    let number = crate::fresh(&mut core.counters, crate::Family::Task).expect("closer task number admitted");
    let mut follow = Queue::uncapped();
    crate::routing::step::step_tasks(core, env, tasks::Event::CloserBatch { task, number }, &mut follow);
    for _ in 0..follow.len() {
        pending.push(follow.pop().expect("closer output count"));
    }
}

pub(crate) fn recurring_due(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    period: u64,
    members: u32,
    pending: &mut Queue<tasks::Request>,
) {
    let Some(context) = core.tasks.delegation(task) else { return };
    let Some(template) = core.tasks.recurring_template(task) else { return };
    if members != u32::try_from(template.batch.len()).expect("bounded template") {
        return;
    }
    let Ok(bindings) = core.bind_batch(&env.limits, None, &template.batch, None) else { return };
    let mut asked = List::with_capacity(env.limits.tasks.batch);
    for (at, member) in template.batch.iter().enumerate() {
        let executor = match tasks::bound_executor(member.executor, &bindings, at) {
            tasks::Executor::Agent { charter } => authority::Executor::Charter(charter),
            tasks::Executor::Procedure { code, .. } => authority::Executor::Procedure(code),
            tasks::Executor::Job { .. } => return,
            tasks::Executor::Person(_) => unreachable!("person template refused at admission"),
        };
        asked
            .push(authority::Delegate {
                executor,
                authority: crate::translate::tasks_authority(&member.authority),
                symbolic: Box::new([]),
            })
            .expect("bounded template");
    }
    let checked = core.connector_batch_admit(
        context.project,
        &context.authority,
        tasks::Numbers { budget: context.authority.budget.spend, spent: 0, spent_below: 0, reserved: 0 },
        context.tasks_left,
        asked.into_boxed(),
        &mut Queue::uncapped(),
    );
    if checked.answer != authority::Answer::Allow {
        return;
    }
    // No per-occurrence refusal outcome exists. Invalid account hints become
    // typed next-run waits on the created task (domain/accounts-uses.md, 1.3).
    if let Err(why) = core.recurring_accounts(context.project, &template.batch) {
        if let tasks::Refusal::Account { .. } = why {
            // Keep this occurrence; run_choice rechecks the same facts for its wait.
        } else {
            return;
        }
    }
    let mut numbers = List::with_capacity(env.limits.tasks.batch);
    for _ in 0..members {
        let Some(number) = crate::fresh(&mut core.counters, crate::Family::Task) else { break };
        numbers.push(number).expect("bounded recurring batch");
    }
    if numbers.len() == members {
        let mut follow = Queue::uncapped();
        crate::routing::step::step_tasks_with_charters(
            core,
            env,
            tasks::Event::RecurringBatch { task, period, numbers: numbers.into_boxed() },
            &bindings,
            &mut follow,
        );
        for _ in 0..follow.len() {
            pending.push(follow.pop().expect("recurring output count"));
        }
    }
}

pub(crate) fn adopt(core: &mut Core, env: &Env<Limits>, task: u64, attempt: u64, kept: u32) {
    core.adopt(env, task, attempt, kept);
}

pub(crate) fn ended(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    recipient: (tasks::Party, bool),
    ending: tasks::Ending,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    drop(core.reported_waits.remove(&task));
    let _pending = core.pending_note_briefs.remove(&task);
    let position = core.ending_positions.remove(&task).expect("ended row assigned its result position");
    let mut ended = crate::routing::view::routes::route_view(
        core,
        env,
        jig_domain_views::Event::RunEnded { run: Token::new(task) },
    );
    for _ in 0..ended.len() {
        let request = ended.pop().expect("ended run outputs");
        out.push(request);
    }
    for key in core.retire_calls(task, u64::MAX, u32::MAX, env.limits.call_records) {
        out.push(Output::Port(Request::Write(Write::Erase(Key::Core(CoreKey::Call(key))))));
    }
    core.retire_parts(task, None, out);
    if let Some(proof) = core.proofs.remove(&task) {
        crate::runs::proofs::tell_dropped(&proof, out);
    }
    out.push(Output::Port(Request::Write(Write::Erase(Key::Core(CoreKey::RunProof(task))))));
    let (requester, wake) = recipient;
    match requester {
        tasks::Party::Person(person) => {
            out.push(Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Result {
                person,
                task,
                words: super::ending_words(ending),
            }))));
        }
        tasks::Party::Task(parent) => {
            let (kind, words) = super::result_notice(ending);
            let mut follow = Queue::uncapped();
            crate::routing::step::step_tasks(
                core,
                env,
                tasks::Event::DelegateResult {
                    task: parent,
                    wake,
                    word: tasks::Word {
                        number: position,
                        from: tasks::Party::Task(task),
                        kind: tasks::MessageKind::Result(kind),
                        words,
                        at: env.wall,
                        hits: 1,
                        eligible: false,
                        each: false,
                        passed: None,
                    },
                },
                &mut follow,
            );
            for _ in 0..follow.len() {
                pending.push(follow.pop().expect("delegate result output count"));
            }
        }
        tasks::Party::Deployment { .. } => {}
    }
}

pub(crate) fn close(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    ending: tasks::Ending,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    if core.connector_recipients.effects.is_empty() {
        super::follow(core, env, tasks::Event::EffectsSettled { task }, pending);
        return;
    }
    let ancestor_number = core.tasks.root(task).unwrap_or(task);
    for &connector in core.connector_recipients.effects.as_ref() {
        core.closing_connectors.insert((task, connector), ()).expect("bounded closing connectors");
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Effects(contract::effects::Ask::Close {
                task,
                root: ancestor_number,
                ending: ending.clone(),
            }),
        )));
    }
}

pub(crate) fn release(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    ending: tasks::Ending,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    let ancestor_number = core.tasks.root(task).unwrap_or(task);
    let count = u32::try_from(core.connector_recipients.effects.len()).expect("connector count fits u32");
    if count == 0 {
        super::follow(core, env, tasks::Event::Settled { task }, pending);
        return;
    }
    let mut entries = List::with_capacity(count);
    for &connector in core.connector_recipients.effects.as_ref() {
        let Some(entry) = crate::fresh(&mut core.counters, crate::Family::ConnectorRow) else {
            let mut follow = Queue::uncapped();
            crate::routing::step::step_tasks(
                core,
                env,
                tasks::Event::HoldTask { task, why: tasks::Hold::Budget },
                &mut follow,
            );
            for _ in 0..follow.len() {
                pending.push(follow.pop().expect("release budget output count"));
            }
            break;
        };
        entries.push((connector, entry)).expect("one outbox entry per connector");
    }
    if entries.len() != count {
        return;
    }
    let saved = &core.tasks.task(task).expect("a task is live until its releases settle").saved;
    for &(connector, entry) in &entries {
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Effects(contract::effects::Ask::Release {
                task,
                root: ancestor_number,
                ending: ending.clone(),
                entry,
                saved: saved.clone(),
            }),
        )));
    }
}

pub(crate) fn activate(core: &mut Core, task: u64) {
    // A suspension window can activate without publishing (domain/engine/executors.md, 6).
    if core.tasks.task(task).is_some() {
        core.wait_alarms.changed(task);
    }
    let needs_load = core.pending_note_briefs.get(&task) == Some(&crate::routing::NoteBrief::Activation);
    if core.settling || needs_load {
        let _pending = core.pending_note_briefs.remove(&task);
    }
    crate::routing::children::remember_due(core, task, needs_load);
}
