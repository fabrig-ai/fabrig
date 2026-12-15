//! Producing terminals feed the change result (domain/forge/change/README.md, 2, step 7).

use super::super::{Domain, Limits, Work, change_decision, change_results, delegate_record, forge, forge_change};
use super::{change_start_fixture, restore_forge, task_change_row};
use jig_domain_contract::{Up, procedures};
use jig_domain_core::{Record, test_access};
use jig_domain_tasks as tasks;
use skein_lib::Env;

const MERGE: [u8; 32] = [9; 32];
const PULL: u64 = 7;
const STEP: u64 = 1;
const PRODUCER: u64 = 10;
const REPAIR: u64 = 11;
const RESOLUTION: u64 = 12;
const GATE: u64 = 13;

fn fixture() -> (Domain, Env<Limits>, u64) {
    let (mut domain, env, mut context) = change_start_fixture();
    let task = context.task;
    let connector = domain.config.forge_connector;
    context.contract =
        tasks::Contract::Change { connector, kind: 1, words: env.limits.tasks.result_bytes, choices: Box::new([]) };
    domain.forge.offer_procedure_step(connector, super::super::CHANGE_CODE, STEP, context);
    let mut row = task_change_row(task, Some(PULL));
    row.change.state = forge_change::State::Producing { requested: true };
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    (domain, env, task)
}

fn hear(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut crate::Decision,
    task: u64,
    child: u64,
    role: forge_change::Delegate,
    ending: tasks::Ending,
) {
    let mut row = domain.forge.change(task).unwrap().clone();
    let mut ended = test_access::core(&domain.engine).tasks.task(task).unwrap().clone();
    ended.requester = tasks::Party::Task(task);
    ended.number = child;
    ended.contract = if let forge_change::Delegate::Gate { .. } = role {
        tasks::Contract::Verdict { choices: Box::new([]) }
    } else {
        tasks::Contract::Change {
            connector: domain.config.forge_connector,
            kind: 2,
            words: env.limits.tasks.result_bytes,
            choices: Box::new([]),
        }
    };
    row.delegate = Some((child, role));
    restore_forge(domain, env, forge::Stored::Change(Box::new(row)));
    ended.phase = tasks::Phase::Ended(ending);
    delegate_record::saved(domain, env, decision, &Record::Tasks(tasks::Stored::Ended(Box::new(ended))));
}

fn changed(domain: &Domain, raised: &[u8]) -> tasks::Ending {
    tasks::Ending::Done(tasks::TaskResult::Change {
        raised: Box::from(raised),
        connector: domain.config.forge_connector,
        kind: 2,
        resource: 0,
        title: tasks::ChangeTitle::new(b"Changed".as_slice().into()),
        words: Box::new([]),
    })
}

fn complete(domain: &mut Domain, env: &Env<Limits>, task: u64, choice: forge_change::Decision) -> tasks::TaskResult {
    change_decision(domain, env, task, choice);
    while let Some(work) = domain.work.pop() {
        if let Work::Connector(_, Up::Procedures(procedures::Up::Step { task: step_task, decision, .. })) = work
            && step_task == task
            && let procedures::StepEnd::Result(result) = decision.end
        {
            return result;
        }
    }
    panic!("the terminal change step returned no result");
}

#[test]
fn a_landed_change_passes_on_production_ci_repair_and_resolution_lines_in_order() {
    let (mut domain, env, task) = fixture();
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    for (child, role, lines) in [
        (PRODUCER, forge_change::Delegate::Produce, b"a".as_slice()),
        (REPAIR, forge_change::Delegate::Repair(forge_change::Repair::Ci), b"b"),
        (RESOLUTION, forge_change::Delegate::Resolve { base: [3; 32] }, b"a\nc"),
    ] {
        let ending = changed(&domain, lines);
        hear(&mut domain, &env, &mut decision, task, child, role, ending);
    }
    let result = complete(&mut domain, &env, task, forge_change::Decision::Finish { merge: MERGE });
    let tasks::TaskResult::Change { raised, .. } = result else { panic!("expected a landed change") };
    assert_eq!(raised.as_ref(), b"a\nb\nc");
}

#[test]
fn a_no_change_result_keeps_what_its_producer_raised() {
    let (mut domain, env, task) = fixture();
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let words = b"Already built".as_slice();
    let lines = b"a".as_slice();
    hear(
        &mut domain,
        &env,
        &mut decision,
        task,
        PRODUCER,
        forge_change::Delegate::Produce,
        tasks::Ending::Done(tasks::TaskResult::NoChange { words: words.into(), raised: lines.into() }),
    );
    let mut context = domain.forge.procedure_context(task).unwrap().clone();
    context.inbox = Box::new([tasks::Word {
        number: 1,
        from: tasks::Party::Task(PRODUCER),
        at: env.wall,
        hits: 1,
        eligible: true,
        each: false,
        forced: true,
        passed: None,
        kind: tasks::MessageKind::Result(tasks::ResultKind::NoChange { raised: lines.into() }),
        words: words.into(),
    }]);
    change_results(&mut domain, &context, None);
    let Some(Work::Forge(event @ forge::Event::DelegateResult { .. })) = domain.work.pop() else {
        panic!("producer's no-change terminal");
    };
    crate::route::forge_event(&mut domain, &env, &mut decision, event);
    let result = complete(&mut domain, &env, task, forge_change::Decision::NoChange);
    assert_eq!(result, tasks::TaskResult::NoChange { words: words.into(), raised: lines.into() });
}

#[test]
fn a_failed_change_does_not_pass_on_retained_lines() {
    let (mut domain, env, task) = fixture();
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let ending = changed(&domain, b"a");
    hear(&mut domain, &env, &mut decision, task, PRODUCER, forge_change::Delegate::Produce, ending);
    let mut row = domain.forge.change(task).unwrap().clone();
    assert_eq!(row.raised.lines.as_ref(), b"a");
    let reason = b"Source is no longer available".as_slice();
    row.ending = Some(forge::Ending::Failed { line: reason.into() });
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    let result = complete(&mut domain, &env, task, forge_change::Decision::Failed);
    assert_eq!(result, tasks::TaskResult::Failure { reason: reason.into() });
    assert_eq!(result.raised(), []);
}

#[test]
fn a_reviews_raised_lines_do_not_pass_into_the_change_result() {
    let (mut domain, env, task) = fixture();
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let ending = changed(&domain, b"a");
    hear(&mut domain, &env, &mut decision, task, PRODUCER, forge_change::Delegate::Produce, ending);
    hear(
        &mut domain,
        &env,
        &mut decision,
        task,
        GATE,
        forge_change::Delegate::Gate { head: MERGE, number: 1 },
        tasks::Ending::Done(tasks::TaskResult::Verdict {
            code: 1,
            words: Box::new([]),
            fields: Box::new([]),
            raised: b"reviewer's line".as_slice().into(),
        }),
    );
    let result = complete(&mut domain, &env, task, forge_change::Decision::Finish { merge: MERGE });
    assert_eq!(result.raised(), b"a");
}

#[test]
fn a_small_change_result_keeps_whole_raised_lines_with_a_cut_count() {
    const BOUND: usize = 128;
    const MARKER: &[u8] = b"\n[2 lines cut]";
    const E_ACUTE: &[u8] = "é".as_bytes();
    let (mut domain, env, task) = fixture();
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let first = skein_lib::bytes::concat(&[&[b'x'; BOUND - MARKER.len() - E_ACUTE.len()], E_ACUTE]);
    let full = skein_lib::bytes::concat(&[&first, b"\n", &[b'y'; MARKER.len() - 1]]);
    assert_eq!(usize::try_from(env.limits.tasks.result_bytes).unwrap(), BOUND);
    assert_eq!(full.len(), BOUND);
    let ending = changed(&domain, &full);
    hear(&mut domain, &env, &mut decision, task, PRODUCER, forge_change::Delegate::Produce, ending);
    assert_eq!(domain.forge.change(task).unwrap().raised.result(env.limits.tasks.result_bytes), full);
    let ending = changed(&domain, b"later");
    hear(
        &mut domain,
        &env,
        &mut decision,
        task,
        REPAIR,
        forge_change::Delegate::Repair(forge_change::Repair::Ci),
        ending,
    );
    let result = complete(&mut domain, &env, task, forge_change::Decision::Finish { merge: MERGE });
    assert_eq!(result.raised(), skein_lib::bytes::concat(&[&first, MARKER]).as_ref());
    assert_eq!(result.raised().len(), BOUND);
}
