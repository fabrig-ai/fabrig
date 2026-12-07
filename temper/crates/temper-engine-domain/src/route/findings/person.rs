//! Parties' acceptance of claimed findings (temper/docs/design/domain/finding-proofs.md, 9).
use super::{Decision, Domain, Env, Filer, Limits, Notice, Roster, commit, forge, forge_route, reporting, roster};
use jig_domain_core_vocabulary::people::Role;
use skein_lib::Queue;

pub(in crate::route) fn ask_at_integration(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    number: u32,
    claim: u32,
) {
    let Some(row) = domain.forge.finding(project, number) else { return };
    let asked = match row.filer {
        Filer::Party(party) => {
            let roster = roster(domain, env, project);
            if reporting::role(roster.as_ref(), party).is_some() { Some(party) } else { None }
        }
        Filer::Task(_) => None,
    };
    let mut out = Queue::uncapped();
    domain.forge.ask_finding_at_integration(&env.limits.forge, project, number, claim, asked, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
}

pub(in crate::route) fn answer(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    call: forge::AnswerFinding,
    roster: Option<&Roster>,
) -> forge::AnswerFindingAnswer {
    let owner = reporting::role(roster, party) == Some(Role::Owner);
    let accept = call.accept;
    let result = domain.forge.prepare_answer_finding(call, party, owner, env.wall);
    let result = match result {
        Ok(write) if accept => Ok(super::commit_without_news(domain, env, decision, write)),
        Ok(write) => commit(domain, env, decision, write, Notice::Hand),
        Err(why) => Err(why),
    };
    match result {
        Ok(_) => forge::AnswerFindingAnswer::Answered,
        Err(why) => forge::AnswerFindingAnswer::Refused(why),
    }
}
