//! Admit a change written from a judged batch (temper/docs/design/domain/forge/change/written.md, 2 and 4).
use super::{Decision, Domain, Env, Limits, forge, forge_route, people, work};
use crate::WaysBatchRead;
use alloc::boxed::Box;
use jig_domain_contract::requests::PartyFacts;
use skein_lib::Queue;
use temper_engine_domain_procedures::written::{member_room, restrict, way_fault};
use temper_engine_domain_reporting::way_pages::batch::written::{Draft, draft};
use temper_engine_domain_settings::work::resolution::{Selection, StartRecipe};
use temper_engine_domain_ways::work::{self as ways_work, offers::landing_exit};

pub(super) fn admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: work::Admission,
    person: u64,
    batch: WaysBatchRead,
    facts: &PartyFacts,
) {
    let project = batch.project;
    let composed = match super::ways::batch::compose(domain, env, batch) {
        Ok(composed) => composed,
        Err(answer) => {
            return refuse(
                domain,
                env,
                decision,
                admission,
                forge::WaysRefusal { faults: answer.faults, past: answer.past },
            );
        }
    };
    let draft = match draft(&domain.forge, project, person, &composed, env.limits.tasks.spec_bytes) {
        Ok(draft) => draft,
        Err(why) => return refuse(domain, env, decision, admission, why),
    };
    let catalog = match work::catalog(domain, project) {
        Ok(catalog) => catalog,
        Err(why) => return refuse(domain, env, decision, admission, way_fault(why)),
    };
    let way = match landing_exit(&catalog) {
        Ok(Some(way)) => way,
        Ok(None) => {
            return super::publication::admitted(domain, env, decision, admission, project, draft.parameter, facts);
        }
        Err(why) => return refuse(domain, env, decision, admission, way_fault(why)),
    };
    let selection = Selection {
        person,
        start: StartRecipe::Way(way),
        origin: catalog.origin(),
        grant: None,
        roster: facts.roster.as_ref(),
    };
    let member = match make(domain, env, decision, project, &selection, facts.creating_offer.as_deref(), draft) {
        Ok(member) => member,
        Err(work::Refusal::Core(why)) => {
            submit(domain, env, decision, admission, project, Err(forge::ApplicationOutcome::CoreRefused(why)));
            return;
        }
        Err(why) => return refuse(domain, env, decision, admission, way_fault(why)),
    };
    if let Some(why) = member_room(&member, env.limits.tasks.spec_bytes) {
        return refuse(domain, env, decision, admission, why);
    }
    let member = match ways_work::party(member.delegate, member.symbols) {
        Ok(member) => Ok(member),
        Err(work::Refusal::Core(why)) => Err(forge::ApplicationOutcome::CoreRefused(why)),
        Err(why) => return refuse(domain, env, decision, admission, way_fault(why)),
    };
    submit(domain, env, decision, admission, project, member);
}

fn submit(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: work::Admission,
    project: u32,
    member: Result<people::Member, forge::ApplicationOutcome>,
) {
    let work::Admission { request, token, retention } = admission;
    let outcome = match &member {
        Ok(_) => None,
        Err(outcome) => Some(outcome.clone()),
    };
    let mut out = Queue::uncapped();
    let ready =
        domain.forge.opening(&crate::translate::environment_forge(env), request, token, retention, outcome, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
    if ready {
        let intent = jig_domain_contract::requests::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create {
                batch: jig_domain_contract::ops::Batch::People(Box::new([member.expect("prepared opening")])),
            },
        );
        super::forge_up(
            domain,
            jig_domain_contract::Up::Requests(jig_domain_contract::requests::Up::Part { request, intent }),
        );
    }
}

fn make(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    selection: &Selection<'_>,
    offer: Option<&work::CreatingOffer>,
    draft: Draft,
) -> Result<work::Member, work::Refusal> {
    if let Err(why) = work::creating_offer(offer) {
        return Err(work::Refusal::Core(why));
    }
    let call = ways_work::creation(project, draft.words);
    let resolved = work::resolution(domain, env, decision, project, selection, &call.values)?;
    let home = domain.forge.home(project).expect("composed over this project's home");
    let values =
        work::Making { call: &call, requester: work::Requester::Person(selection.person), offer, caller: None };
    let source = temper_engine_domain_procedures::work_members::HandedChange {
        repository: home.clone(),
        input: forge_route::OpenedInput::Written(draft.parameter),
        title: Some(draft.title),
        holder: None,
    };
    let mut member = temper_engine_domain_procedures::work_members::resolved_root(
        work::members::inputs(domain),
        env,
        values,
        resolved,
        Some(source),
    )?;
    restrict(domain.config.forge_connector, env, home, &mut member)?;
    Ok(member)
}

fn refuse(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: work::Admission,
    why: forge::WaysRefusal,
) {
    let mut out = Queue::uncapped();
    domain.forge.refuse_ways(
        &crate::translate::environment_forge(env),
        admission.request,
        admission.token,
        admission.retention,
        why,
        &mut out,
    );
    forge_route::outputs(domain, env, decision, &mut out);
}
