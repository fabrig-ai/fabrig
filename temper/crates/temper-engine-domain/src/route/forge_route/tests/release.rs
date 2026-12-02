//! The root holds a closing task with the forge's release account (domain/forge/releases.md, 2).

use super::super::{
    CHANGE_CODE,
    change_holds::is_release,
    delegate_record::{release, start},
};
use super::{adopted, change_start_fixture, connector_event, restore_forge, task_change_row, task_event};
use crate::{Decision, Work, route::forge_route::forge};
use alloc::boxed::Box;
use jig_domain_contract::{Up, ops::DueReason, resources};
use jig_domain_core::test_access;
use jig_domain_tasks as tasks;
use skein_lib::{Decimal, Queue, bytes};

#[test]
fn release_failure_holds_with_the_forge_words_and_optional_entry() {
    for (entry, account) in [
        (Some(90), b"close item: forge refused permission; resource org/repo #1".as_slice()),
        (None, b"close item: not sent: the repository is context; resource org/repo #1".as_slice()),
    ] {
        let (mut domain, env, context) = change_start_fixture();
        let task = context.task;
        let mut record = test_access::core(&domain.engine).tasks.task(task).unwrap().clone();
        let ledger = *test_access::core(&domain.engine).tasks.funding(record.funder).unwrap();
        record.phase = tasks::Phase::Closing(tasks::Closing {
            stage: tasks::Stage::Releases,
            ending: tasks::Ending::Failed { reason: Box::from(b"failed".as_slice()) },
        });
        let mut fresh = crate::Domain::new(crate::tests::resume_fixture::config(7), &env.limits).unwrap();
        ::core::mem::swap(
            &mut test_access::core_mut(&mut domain.engine).tasks,
            &mut test_access::core_mut(&mut fresh.engine).tasks,
        );
        for event in [
            tasks::Event::Restore { record: tasks::Stored::Live(Box::new(record)) },
            tasks::Event::Restore { record: tasks::Stored::Ledger(ledger) },
            tasks::Event::Check,
            tasks::Event::Restored,
        ] {
            task_event(&mut domain, &env, event);
        }
        assert_eq!(test_access::core(&domain.engine).tasks.restore_failure(), None);
        let mut row = task_change_row(task, Some(1));
        row.repository = adopted(1).provider;
        restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));

        let mut out = Queue::uncapped();
        out.push(forge::Request::ReleaseFailed { task, entry, words: Box::from(account) });
        let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
        super::super::outputs(&mut domain, &env, &mut decision, &mut out);
        let Some(Work::Connector(connector, up @ Up::Resources(resources::Up::Hold { .. }))) = domain.work.pop() else {
            panic!("the root asks for a task hold")
        };
        assert!(domain.work.is_empty());
        connector_event(&mut domain, &env, connector, up);
        let tasks::Phase::Held { was: tasks::Was::Closing(_), why: tasks::Hold::EffectFailed, source: Some(source) } =
            &test_access::core(&domain.engine).tasks.task(task).unwrap().phase
        else {
            panic!("failed effect holds the close")
        };
        let tasks::HoldSource::Account { connector, entry: kept, words } = source.as_ref() else {
            panic!("release account")
        };
        assert_eq!(*connector, domain.config.forge_connector);
        assert_eq!(*kept, entry);
        if entry.is_some() {
            assert_eq!(words.as_ref(), account, "the outbox account is kept verbatim");
        } else {
            assert!(words.starts_with(account), "the account comes from the forge");
            let tail = words.get(account.len()..).unwrap();
            let prefix = bytes::concat(&[
                b" for branch temper/7 in org/repo; resolve this reason, then task release ",
                Decimal::of(task).as_bytes(),
                b" --hold ",
            ]);
            assert!(tail.starts_with(&prefix), "{tail:?}");
        }
    }
}

#[test]
fn a_release_told_before_start_still_reaches_the_offered_step() {
    let (mut domain, env, mut context) = change_start_fixture();
    let task = context.task;
    let step = 9;
    let connector = domain.config.forge_connector;
    context.phase = tasks::Phase::Active(tasks::Active::Due);
    context.due_reason = DueReason::Released;
    context.revisions.hold = 3;
    context.phase_since = env.wall;
    let row = task_change_row(task, Some(1));
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    if let Some((_, _, offered)) = domain.forge.offered_step(task) {
        domain.forge.answer_procedure_step(task, offered);
    }
    domain.forge.keep_procedure_context(context.clone());
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    assert!(release(&mut domain, &env, &mut decision, task));
    assert!(!is_release(&domain.forge, task), "the release is already durable");
    assert!(domain.forge_delegating.is_empty(), "the notice precedes the offer");

    domain.forge.offer_procedure_step(connector, CHANGE_CODE, step, context.clone());
    assert!(!start(&mut domain, &env, &mut decision, &context), "there is no terminal to load");
    let pending = domain.forge_delegating.remove(&(task, step)).expect("the offer carries the release");
    assert!(pending.released);

    context.due_reason = DueReason::Changed;
    let later = step + 1;
    domain.forge.offer_procedure_step(connector, CHANGE_CODE, later, context.clone());
    assert!(!start(&mut domain, &env, &mut decision, &context));
    assert!(!domain.forge_delegating.contains_key(&(task, later)), "a wake cannot replay the release");
}
