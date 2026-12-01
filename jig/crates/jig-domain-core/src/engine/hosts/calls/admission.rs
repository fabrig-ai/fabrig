//! Jig's checks on the decoded description, before its connector gets the call.

use crate::engine::host::{AdmissionDetail, AdmissionRefusal, CallCheck};
use crate::{CallKey, CallPart, Core, Limits};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract::{ops, requests::Caller};
use skein_lib::{Env, Queue};

pub(super) fn judge(
    core: &Core,
    env: &Env<Limits>,
    key: CallKey,
    caller: &Caller,
    checks: Box<[CallCheck]>,
) -> Option<Box<AdmissionRefusal>> {
    for (check_position, check) in checks.into_iter().enumerate() {
        if let Some((why, detail)) = check_call(core, env, key, caller, check) {
            return Some(Box::new(AdmissionRefusal {
                check_position,
                refused: ops::Refused { at: None, why },
                detail,
            }));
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
) -> Option<(ops::Why, AdmissionDetail)> {
    let mut findings = Queue::uncapped();
    let (answer, detail) = match check {
        CallCheck::Tool(kind) => {
            let family = kind.family();
            let part = core.authorize_tool(key, kind)?;
            let CallPart::ToolDenied { answer, findings } = part else { unreachable!("tool authority denial") };
            return Some((ops::Why::Denied { answer, findings }, AdmissionDetail::Tool(family)));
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
            return Some((
                ops::Why::Problem(ops::Problem::new(Some(key.task), fault.why)),
                AdmissionDetail::Choice { charter, speed: fault.speed },
            ));
        }
        CallCheck::Delegate(tasks) => return delegation(core, caller, tasks),
    };
    denied(answer, findings, detail)
}

fn delegation(core: &Core, caller: &Caller, tasks: Box<[authority::Delegate]>) -> Option<(ops::Why, AdmissionDetail)> {
    // An explicit batch is checked as asked against the stored creator and each live ceiling.
    let mut findings = Queue::uncapped();
    let mut names = Queue::uncapped();
    let checked =
        core.check_named_delegation(&caller.delegation, &caller.context.authority, tasks, &mut findings, &mut names);
    denied(checked.answer, findings, AdmissionDetail::Delegation(names.into_boxed()))
}

fn denied(
    answer: authority::Answer,
    findings: Queue<authority::Finding>,
    detail: AdmissionDetail,
) -> Option<(ops::Why, AdmissionDetail)> {
    if answer == authority::Answer::Allow {
        return None;
    }
    Some((ops::Why::Denied { answer, findings: findings.into_boxed() }, detail))
}
