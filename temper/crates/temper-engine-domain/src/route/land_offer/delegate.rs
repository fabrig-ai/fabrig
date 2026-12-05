//! Start a copy's delegate exit (temper/docs/design/domain/copies/offers.md, 3.2).
use super::{Admission, Domain, Env, Limits, forge, people, tasks, work};
use alloc::boxed::Box;
use jig_domain_contract::{
    Up,
    ops::Op,
    recipes::WorkOrigin,
    requests::{self, ApplicationScope, PartyIntent},
};
use skein_lib::{Decimal, List, Queue, bytes};
use temper_engine_domain_ways::work::{
    accept::{DelegateExit, offer_inputs, offer_start},
    bounded_text,
    offers::{StartExecutor, recipe_executor},
    party, tool_refusal_words,
};

#[expect(clippy::too_many_arguments, reason = "the accept envelope and the checked exit meet at the application part")]
pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    admission: Admission,
    person: u64,
    call: forge::AcceptOffer,
    offer: &forge::HandedOffer,
    after: Option<u64>,
    exit: DelegateExit,
    source: Option<WorkOrigin>,
    creating: Option<&work::CreatingOffer>,
    out: &mut Queue<forge::Request>,
) {
    let judge = crate::translate::environment_forge(env);
    let Admission { request, token, retention } = admission;
    let (words, documents) = offer_inputs(&offer.offer, &exit.takes);
    let input = Inputs {
        call,
        after,
        words,
        documents,
        repository: offer.repository,
        commit: offer.offer.commit,
        exit,
        source,
    };
    let (member, documents) = match member(domain, env, person, creating, input) {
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

pub(super) struct Inputs {
    pub call: forge::AcceptOffer,
    pub after: Option<u64>,
    pub words: Box<[u8]>,
    pub documents: Option<skein_forge::api::Commit>,
    pub repository: u64,
    pub commit: skein_forge::api::Commit,
    pub exit: DelegateExit,
    pub source: Option<WorkOrigin>,
}

pub(super) fn member(
    domain: &Domain,
    env: &Env<Limits>,
    person: u64,
    creating: Option<&work::CreatingOffer>,
    Inputs { call, after, words, mut documents, repository, commit, mut exit, source }: Inputs,
) -> Result<(people::Member, Option<skein_forge::api::Commit>), forge::ApplicationOutcome> {
    let recipe = exit.resolved.recipes.named(&exit.resolved.start).expect("the resolution includes its start recipe");
    let executor = recipe_executor(recipe, domain.config.forge_connector, super::forge_route::CHANGE_CODE);
    let repository = domain
        .forge
        .repository_tag(call.project, repository)
        .ok_or(forge::ApplicationOutcome::CoreRefused(people::Refusal::Unknown))?;
    let start = if executor == StartExecutor::Gathering {
        // The gathering takes no dependency; its goals do.
        temper_engine_domain_ways::work::creation(call.project, words)
    } else {
        offer_start(call, words, after)
    };
    exit.resolved.recipes.origin = source;
    let work::Member { mut delegate, symbols, .. } =
        match work::delegate_exit_member(domain, env.wall, person, creating, &start, &repository, exit, commit) {
            Ok(member) => member,
            Err(why) => return Err(refusal(why)),
        };
    if executor == StartExecutor::Gathering {
        // The accept, not the recipe's default, supplies the gathering's funding.
        delegate.budget = match call.budget {
            forge::OpenBudget::Amount(amount) => {
                delegate.authority.budget.spend = amount;
                people::Budget::Named
            }
            forge::OpenBudget::AsAllowed => people::Budget::AsAllowed { cap: None },
        };
    }
    if executor == StartExecutor::Change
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
