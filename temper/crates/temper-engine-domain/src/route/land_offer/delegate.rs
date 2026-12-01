//! Start a copy's delegate exit (temper/docs/design/domain/copies/offers.md, 3.2).
use super::{Admission, Domain, Env, Limits, forge, people, refused, tasks, work};
use alloc::boxed::Box;
use jig_domain_contract::{
    Up,
    ops::Op,
    requests::{self, ApplicationScope, PartyIntent},
};
use skein_lib::{Decimal, List, Queue, bytes};
use temper_engine_domain_ways::{
    WorkValues,
    work::{bounded_text, party, tool_refusal_words},
};
use temper_protocol_temper_dir::{Command, Take};

#[expect(clippy::too_many_arguments, reason = "the accept envelope and the checked exit meet at the application part")]
pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    admission: Admission,
    person: u64,
    call: forge::AcceptOffer,
    offer: &forge::HandedOffer,
    after: Option<u64>,
    exit: work::DelegateExit,
    creating: Option<&work::CreatingOffer>,
    out: &mut Queue<forge::Request>,
) {
    let judge = crate::translate::environment_forge(env);
    let Admission { request, token, retention } = admission;
    let (member, documents) = match prepare(domain, env, person, call, offer, after, exit, creating) {
        Ok(prepared) => prepared,
        Err(why) => {
            domain.forge.opening(&judge, request, token, retention, Some(why), out);
            return;
        }
    };
    if documents.is_some()
        && let Some(task) = domain.deployment().tasks.checked_add(1)
        && !domain.forge.can_start_documents(task, call.task, env.limits.forge.name_bytes)
    {
        super::super::applications::finished(domain, request, Err(people::Again::Busy));
        return;
    }
    let start = forge::DelegateOpening { holder: call.task, offer: call.offer, after, documents };
    if domain.forge.delegate_opening(&judge, request, token, retention, start, out) {
        let intent = PartyIntent::one(
            ApplicationScope::Project(call.project),
            Op::Delegate { task: call.task, batch: Box::new([member]) },
        );
        super::super::forge_up(domain, Up::Requests(requests::Up::Part { request, intent }));
    }
}

#[expect(clippy::too_many_arguments, reason = "the selected offer and its admitted creating authority travel together")]
fn prepare(
    domain: &Domain,
    env: &Env<Limits>,
    person: u64,
    call: forge::AcceptOffer,
    offer: &forge::HandedOffer,
    after: Option<u64>,
    exit: work::DelegateExit,
    creating: Option<&work::CreatingOffer>,
) -> Result<(people::Member, Option<skein_forge::api::Commit>), forge::ApplicationOutcome> {
    let recipe = exit.resolved.recipes.named(&exit.resolved.start).expect("the resolution includes its start recipe");
    let command = match recipe.template.executor {
        tasks::RecipeExecutor::Procedure { connector, code }
            if connector == domain.config.forge_connector && code == super::forge_route::CHANGE_CODE =>
        {
            Command::Change
        }
        tasks::RecipeExecutor::Agent(_) => Command::Goal,
        tasks::RecipeExecutor::Procedure { .. } | tasks::RecipeExecutor::Person(_) => {
            return Err(refused(call, forge::LandRefusal::DelegateNotAccepted));
        }
    };
    let repository = domain
        .forge
        .repository_tag(call.project, offer.repository)
        .ok_or(forge::ApplicationOutcome::CoreRefused(people::Refusal::Unknown))?;
    let words = if exit.takes.contains(&Take::Words) {
        bytes::concat(&[&offer.offer.title, b"\n\n", &offer.offer.body])
    } else {
        offer.offer.title.clone()
    };
    let budget = match call.budget {
        forge::OpenBudget::Amount(amount) => tasks::TemplateBudget::Amount(amount),
        forge::OpenBudget::AsAllowed => tasks::TemplateBudget::AsAllowed { cap: None },
    };
    let start = crate::StartWork {
        project: call.project,
        command,
        way: None,
        words,
        repository: None,
        milestone: None,
        after: match after {
            Some(task) => Box::new([task]),
            None => Box::new([]),
        },
        values: WorkValues { budget: Some(budget), ..WorkValues::EMPTY },
        llm: None,
    };
    let mut documents = if exit.takes.contains(&Take::Documents) { offer.offer.documents } else { None };
    let work::Member { mut delegate, symbols, .. } = match work::delegate_exit_member(
        domain,
        env.wall,
        person,
        creating,
        &start,
        &repository,
        exit,
        offer.offer.commit,
    ) {
        Ok(member) => member,
        Err(why) => return Err(refusal(why)),
    };
    if command == Command::Change
        && let Some(commit) = documents.take()
    {
        let mut parameters = List::uncapped();
        for parameter in delegate.spec.parameters {
            parameters.push(parameter).expect("the change's parameters");
        }
        let value = bytes::concat(&[Decimal::of(call.task).as_bytes(), b":", &forge::commit_text(&commit)]);
        parameters
            .push(tasks::Parameter::Bytes { name: forge::routing::HANDED_DOCUMENTS, value })
            .expect("one handed documents parameter");
        delegate.spec.parameters = parameters.into_boxed();
    }
    match party(delegate, symbols) {
        Ok(member) => Ok((member, documents)),
        Err(why) => Err(refusal(why)),
    }
}

pub(super) fn refusal(why: work::Refusal) -> forge::ApplicationOutcome {
    if let work::Refusal::Core(why) = why {
        return forge::ApplicationOutcome::CoreRefused(why);
    }
    let words = bounded_text(
        tool_refusal_words(why),
        skein_lib::usize_of(temper_client_protocol_wire::v1::CEILINGS.work_refused_words),
    );
    forge::ApplicationOutcome::Work(forge::WorkOutcome::Refused { words })
}
