//! Jig's checks on the decoded description, before its connector gets the call.

use crate::engine::host::{AdmissionDetail, AdmissionRefusal, CallCheck};
use crate::{CallKey, CallPart, Core, Limits, translate};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract::{ops, requests::Caller};
use skein_lib::{Env, List, Queue};

pub(super) fn judge(
    core: &Core,
    env: &Env<Limits>,
    key: CallKey,
    caller: &Caller,
    checks: Box<[CallCheck]>,
) -> Option<Box<AdmissionRefusal>> {
    for check in checks {
        if let Some(refusal) = check_call(core, env, key, caller, check) {
            return Some(Box::new(refusal));
        }
    }
    None
}

fn check_call(
    core: &Core,
    env: &Env<Limits>,
    key: CallKey,
    caller: &Caller,
    check: CallCheck,
) -> Option<AdmissionRefusal> {
    let mut findings = Queue::uncapped();
    let (answer, detail) = match check {
        CallCheck::Tool(kind) => {
            let part = core.authorize_tool(key, kind)?;
            let CallPart::ToolDenied { answer, findings } = part else { unreachable!("tool authority denial") };
            return Some(refused(ops::Why::Denied { answer, findings }, AdmissionDetail::Tool));
        }
        CallCheck::Note(scope) => {
            if core.note_readable(key.task, &scope) {
                return None;
            }
            findings.push(authority::Finding::Scope { source: authority::Source::Task });
            (authority::Answer::Refuse, AdmissionDetail::Note(scope))
        }
        CallCheck::Read(effect) => (core.connector_read_admit(key.task, *effect, &mut findings), AdmissionDetail::Read),
        CallCheck::RunWrite(effect) => (
            core.connector_call_write_admit(key, &caller.context, *effect, env.wall, &mut findings),
            AdmissionDetail::RunWrite,
        ),
        CallCheck::Choice { charter, choice } => {
            let fault = core.tasks.check_llm_with_detail(charter, caller.delegation.authority.models, &choice).err()?;
            return Some(refused(
                ops::Why::Problem(ops::Problem::new(Some(key.task), fault.why)),
                AdmissionDetail::Choice { charter, speed: fault.speed },
            ));
        }
        CallCheck::Delegate(tasks) => return delegation(core, caller, tasks),
    };
    denied(answer, findings, detail)
}

fn delegation(core: &Core, caller: &Caller, tasks: Box<[authority::Delegate]>) -> Option<AdmissionRefusal> {
    let snapshot = &caller.delegation;
    let ask = authority::BatchAsk {
        project: snapshot.project,
        creator: translate::tasks_authority(&snapshot.authority),
        numbers: translate::authority_numbers(snapshot.numbers),
        tasks_left: snapshot.tasks_left,
        tasks,
    };
    let mut findings = Queue::uncapped();
    let mut names = Queue::uncapped();
    let checked = authority::check_named_batch(&core.authority, &ask, &mut findings, &mut names);
    let mut executors = List::with_capacity(names.len());
    for _ in 0..names.len() {
        executors.push(names.pop().expect("name count")).expect("name room");
    }
    denied(checked.answer, findings, AdmissionDetail::Delegation(executors.into_boxed()))
}

fn denied(
    answer: authority::Answer,
    mut findings: Queue<authority::Finding>,
    detail: AdmissionDetail,
) -> Option<AdmissionRefusal> {
    if answer == authority::Answer::Allow {
        return None;
    }
    let mut kept = List::with_capacity(findings.len());
    for _ in 0..findings.len() {
        kept.push(findings.pop().expect("finding count")).expect("finding room");
    }
    Some(refused(ops::Why::Denied { answer, findings: kept.into_boxed() }, detail))
}

fn refused(why: ops::Why, detail: AdmissionDetail) -> AdmissionRefusal {
    AdmissionRefusal { refused: ops::Refused { at: None, why }, detail }
}
