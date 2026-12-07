//! A named finding write joins the forge's mutation and its answer (domain/agent/tools.md).
use super::{CallAnswer, CallKey, Decision, Domain, Env, Limits, decide_call, findings, forge, host_route};
use crate::{FindingCall, FindingToolAnswer};
use alloc::boxed::Box;
use skein_lib::{List, ReplyTo};

#[expect(clippy::too_many_lines, reason = "one dispatcher renders each typed finding answer")]
pub(crate) fn call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: CallKey,
    call: FindingCall,
    facts: (&jig_domain_contract::requests::Caller, &[jig_domain_contract::requests::NamedTask]),
) {
    let (caller, named) = facts;
    let project = caller.context.project;
    let roster = Some(&caller.roster);
    let by = forge::Filer::Task(key.task);
    let reply = match call {
        FindingCall::File { kind, severity, area, title, body, proof, proof_why } => {
            let result = findings::file_finding(
                domain,
                env,
                decision,
                by,
                forge::FileFinding { project, kind, severity, area: area.clone(), title, body, proof, proof_why },
            );
            let (number, result) = match result {
                forge::FileFindingAnswer::Filed { number } => {
                    (number, Ok(forge::FindingDone::Filed(findings::holder(domain, project, area.as_deref(), roster))))
                }
                forge::FileFindingAnswer::Refused(why) => (0, Err(why)),
            };
            forge::FindingReply { project, number, area, result, more: Box::default(), landing: None }
        }
        FindingCall::Hand { number, area, why } => {
            let result = findings::hand_finding(
                domain,
                env,
                decision,
                by,
                forge::HandFinding { project, number, area: area.clone(), why },
                roster,
            );
            let result = match result {
                forge::HandFindingAnswer::Handed => {
                    Ok(forge::FindingDone::Handed(findings::holder(domain, project, Some(&area), roster)))
                }
                forge::HandFindingAnswer::Refused(why) => Err(why),
            };
            forge::FindingReply { project, number, area: Some(area), result, more: Box::default(), landing: None }
        }
        FindingCall::Return { number, why } => {
            let result = findings::return_finding(
                domain,
                env,
                decision,
                key.task,
                forge::ReturnFinding { project, number, why },
                &caller.roster,
            );
            forge::FindingReply { project, number, area: None, result, more: Box::default(), landing: None }
        }
        FindingCall::Triage { number, act } => {
            let (done, more, landing) = match &act {
                forge::Triage::Route(goal) => (Some(forge::FindingDone::Routed(*goal)), Box::default(), None),
                forge::Triage::Backlog => (Some(forge::FindingDone::Backlog), Box::default(), None),
                forge::Triage::Drop(_) => (Some(forge::FindingDone::Dropped), Box::default(), None),
                forge::Triage::Repair(act) => (None, act.more.clone(), None),
                forge::Triage::Escalate(act) => (None, act.more.clone(), None),
                forge::Triage::Proof(_) => (Some(forge::FindingDone::ProofChanged), Box::default(), None),
                forge::Triage::Blame(act) => (Some(forge::FindingDone::Blamed), Box::default(), act.landing),
            };
            let result = match findings::triage_finding(
                domain,
                env,
                decision,
                by,
                forge::TriageFinding { project, number, act },
                roster,
                named,
                Some(&caller.context),
            ) {
                forge::TriageFindingAnswer::Triaged => Ok(done.expect("a repair answers with its goal")),
                forge::TriageFindingAnswer::Repaired(goal) => Ok(forge::FindingDone::Repaired(goal)),
                forge::TriageFindingAnswer::Escalated(task) => Ok(forge::FindingDone::Escalated(task)),
                forge::TriageFindingAnswer::Refused(why) => Err(why),
            };
            forge::FindingReply { project, number, area: None, result, more, landing }
        }
        FindingCall::Defer { number, until, why } => {
            let result = findings::holdings::defer(domain, env, decision, key, (project, number), until, why);
            forge::FindingReply { project, number, area: None, result, more: Box::default(), landing: None }
        }
        FindingCall::List { state, mine } => {
            let mut document = findings::document(
                domain,
                project,
                0,
                forge::FindingsFilter::Triage { state: None, mine: false },
                roster,
            );
            // The party document is row-bounded; this tool counts every omitted row in its answer.
            let mut rows = List::with_capacity(env.limits.forge.findings_per_project);
            for (_, row) in domain.forge.findings(project).rev() {
                let holder = findings::holder(domain, project, row.area.as_deref(), roster);
                if (match state {
                    Some(state) => state != row.state,
                    None => false,
                }) || (mine && (row.needs_no_triage() || holder != forge::Holder::Task(key.task)))
                {
                    continue;
                }
                rows.push(row.row(holder)).expect("project finding bound");
            }
            document.rows = rows.into_boxed();
            document.cut = false;
            host_route::read(domain, to, CallAnswer::Finding(Box::new(FindingToolAnswer::List(document))));
            return;
        }
        FindingCall::Show { number } => {
            let funds = findings::triager_funds(domain, env, project, named, roster);
            let finding =
                match findings::read_by(domain, env, project, number, by, roster, Some(&caller.context), funds) {
                    Some(finding) => Some(Box::new(finding)),
                    None => None,
                };
            host_route::read(
                domain,
                to,
                CallAnswer::Finding(Box::new(FindingToolAnswer::Show { project, number, finding })),
            );
            return;
        }
    };
    decide_call(domain, env, decision, to, key, CallAnswer::Finding(Box::new(FindingToolAnswer::Write(reply))));
}
