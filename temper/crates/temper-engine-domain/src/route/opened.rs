//! A person's own change, built and admitted as their Create batch
//! (temper/docs/design/domain/forge/change/opened.md, 2 and 3).
//! Landing targets use the adoption (temper/docs/design/domain/forge/adoption.md, 12).
use super::{Domain, forge, forge_route};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core_vocabulary::people;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Duration, Env, List, Queue, Token};

#[expect(clippy::too_many_arguments, reason = "the authenticated application envelope accompanies its value")]
pub(super) fn admitted(
    domain: &mut Domain,
    env: &Env<crate::Limits>,
    decision: &mut crate::Decision,
    request: Token,
    token: Token,
    retention: Duration,
    person: u64,
    call: forge::OpenChange,
    offer: Option<&super::work::CreatingOffer>,
) {
    let project = call.project;
    let member = member(domain, env, person, call, offer);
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

fn repository(domain: &Domain, call: &forge::OpenChange) -> Result<forge::Repository, forge::OpenRefusal> {
    let repositories = domain.forge.opening_repositories(call.project);
    if let Some(named) = &call.repository {
        for repository in &repositories {
            if repository.owner == named.owner && repository.name == named.name {
                return Ok((*repository).clone());
            }
        }
        return Err(forge::OpenRefusal::NotARepository);
    }
    if repositories.is_empty() {
        Err(forge::OpenRefusal::NoRepository)
    } else if let [repository] = repositories.as_ref() {
        Ok((*repository).clone())
    } else {
        let mut names = List::with_capacity(u32::try_from(repositories.len()).expect("bounded repositories"));
        for repository in &repositories {
            names
                .push(forge::DraftRepository { owner: repository.owner.clone(), name: repository.name.clone() })
                .expect("bounded repositories");
        }
        Err(forge::OpenRefusal::Several(names.into_boxed()))
    }
}

fn member(
    domain: &Domain,
    env: &Env<crate::Limits>,
    person: u64,
    call: forge::OpenChange,
    offer: Option<&super::work::CreatingOffer>,
) -> Result<people::Member, forge::ApplicationOutcome> {
    let repository = match repository(domain, &call) {
        Ok(repository) => repository,
        Err(why) => return Err(forge::ApplicationOutcome::OpenRefused(why)),
    };
    let base = match &call.into {
        Some(branch) => branch.clone(),
        None => repository.landing.clone(),
    };
    if base.starts_with(&repository.prefix) {
        return Err(forge::ApplicationOutcome::OpenRefused(forge::OpenRefusal::UnderPrefix {
            owner: repository.owner.clone(),
            name: repository.name.clone(),
            prefix: repository.prefix.clone(),
        }));
    }
    if call.branch.len() > skein_lib::usize_of(env.limits.forge.name_bytes)
        || base.len() > skein_lib::usize_of(env.limits.forge.name_bytes)
    {
        return Err(forge::ApplicationOutcome::OpenRefused(forge::OpenRefusal::NamePast {
            bound: env.limits.forge.name_bytes,
        }));
    }
    if forge::routing::copy_ref(&repository.prefix, &call.branch).is_some() {
        return Err(forge::ApplicationOutcome::OpenRefused(forge::OpenRefusal::CopyRef { branch: call.branch }));
    }
    let mut source = List::with_capacity(env.limits.forge.name_bytes.saturating_add(65));
    append(&mut source, &call.branch);
    if let Some(at) = &call.at {
        append(&mut source, b":");
        append(&mut source, at);
    }
    let words = words(person, &call, &base);
    let source = forge_route::OpenedSource { title: call.title, parameter: source.into_boxed(), handed: None };
    build(domain, env, offer, &repository, base, call.budget, words, source)
}

#[expect(
    clippy::too_many_arguments,
    reason = "the same builder takes the resolved repository and source of either opening"
)]
pub(super) fn build(
    domain: &Domain,
    env: &Env<crate::Limits>,
    offer: Option<&super::work::CreatingOffer>,
    repository: &forge::Repository,
    base: Box<[u8]>,
    budget: forge::OpenBudget,
    words: Box<[u8]>,
    source: forge_route::OpenedSource,
) -> Result<people::Member, forge::ApplicationOutcome> {
    let offer = match super::work::creating_offer(offer) {
        Ok(offer) => offer,
        Err(why) => return Err(forge::ApplicationOutcome::CoreRefused(why)),
    };
    let authority = core::task_authority(offer);
    let tasks_left = offer.delegation.tasks;
    let spend = match budget {
        forge::OpenBudget::Amount(amount) => amount,
        forge::OpenBudget::AsAllowed => offer.budget.spend,
    };
    let change = crate::ChangeCall::words(words, None);
    let origin = forge_route::ChangeOrigin { authority, tasks_left, source: Some(source) };
    let delegate = match temper_engine_domain_procedures::change::chat_change(
        &domain.forge,
        domain.config.forge_connector,
        env,
        &origin,
        &change,
        repository,
        base,
        None,
        spend,
    ) {
        Ok(delegate) => delegate,
        Err(why) => {
            return Err(forge::ApplicationOutcome::CoreRefused(refusal(
                domain,
                &origin,
                spend,
                forge_route::task_refusal(why),
            )));
        }
    };
    let mut parameters = List::with_capacity(env.limits.tasks.parameters);
    for parameter in delegate.spec.parameters {
        parameters
            .push(match parameter {
                tasks::Parameter::Number { name, value } => people::Parameter::Number { name, value },
                tasks::Parameter::Bytes { name, value } => people::Parameter::Bytes { name, value },
                tasks::Parameter::Resource { name, connector, resource } => {
                    people::Parameter::Resource { name, connector, resource }
                }
            })
            .expect("builder checked parameters");
    }
    let mut authority =
        core::authority_to_people(&core::tasks_authority(&delegate.authority)).expect("builder authority fits");
    // A core part takes the role's models; it carries no model-name context.
    authority.models = None;
    Ok(people::Member {
        charter: None,
        recipe: None,
        recipes: None,
        executor: people::TaskExecutor::Procedure {
            connector: domain.config.forge_connector,
            code: forge_route::CHANGE_CODE,
        },
        words: delegate.spec.words,
        parameters: parameters.into_boxed(),
        inputs: Box::new([]),
        contract: people::Contract::Change {
            connector: domain.config.forge_connector,
            kind: 1,
            words: env.limits.tasks.result_bytes,
        },
        authority,
        budget: match budget {
            forge::OpenBudget::Amount(_) => people::Budget::Named,
            forge::OpenBudget::AsAllowed => people::Budget::AsAllowed { cap: None },
        },
        deadline: people::Deadline::Named,
        wake: None,
        dependencies: Box::new([]),
        named: Box::new([]),
        symbols: Box::new([]),
        tracked: None,
        label: 0,
        flags: people::Flags::PLAIN,
        llm: None,
    })
}

fn refusal(domain: &Domain, origin: &forge_route::ChangeOrigin, spend: u64, why: tasks::Refusal) -> people::Refusal {
    let lacking = if why == tasks::Refusal::Tree {
        people::Lack::Tasks { left: origin.tasks_left }
    } else if why == tasks::Refusal::Depth {
        people::Lack::Depth { most: origin.authority.delegation.depth.saturating_sub(1) }
    } else if why == tasks::Refusal::Funding {
        people::Lack::Budget { needs: domain.work_settings.minimum_spend().saturating_add(1), left: spend }
    } else if why == tasks::Refusal::Executor {
        people::Lack::TaskKind { executor: None }
    } else {
        return people::Refusal::Limit { which: people::LimitKind::Spec };
    };
    people::Refusal::Authority { proposable: None, lacking }
}

fn append(out: &mut List<u8>, bytes: &[u8]) {
    for byte in bytes {
        out.push(*byte).expect("bounded opening words");
    }
}

fn words(person: u64, call: &forge::OpenChange, base: &[u8]) -> Box<[u8]> {
    // Fixed sentence, person digits, two bounded branch names, commit and body.
    let mut words = List::with_capacity(18_624);
    append(&mut words, b"Opened by person ");
    append(&mut words, &forge_route::decimal(person));
    append(&mut words, b" from ");
    append(&mut words, &call.branch);
    append(&mut words, b" at ");
    append(&mut words, call.at.as_deref().unwrap_or(b"its head"));
    append(&mut words, b" into ");
    append(&mut words, base);
    append(&mut words, b".");
    if let Some(body) = &call.body {
        append(&mut words, b"\n\n");
        append(&mut words, body);
    }
    words.into_boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_either_copy_ref_is_refused_before_creating_a_task() {
        let (mut domain, env, task) =
            crate::tests::live_task(None, tasks::Executor::Person(tasks::PersonAddress::Person(1)));
        let project = jig_domain_core::test_access::core(&domain.engine).tasks.task(task).unwrap().project;
        let mut repository = crate::tests::owned_repository(1);
        repository.project = project;
        repository.prefix = b"own/".as_slice().into();
        domain.forge.restore_begin(env.wall);
        let mut out = Queue::uncapped();
        forge::step(
            &mut domain.forge,
            &env.with(env.limits.forge),
            forge::Event::Restore { record: forge::Stored::Repository(repository) },
            &mut out,
        );
        for branch in [b"own/7/p7".as_slice(), b"own/7/o7"] {
            let call = forge::OpenChange {
                project,
                repository: None,
                branch: branch.into(),
                at: None,
                into: None,
                title: b"Fix a typo".as_slice().into(),
                body: None,
                budget: forge::OpenBudget::AsAllowed,
            };
            let Err(why) = member(&domain, &env, 1, call, None) else { panic!("copy source opened") };
            assert_eq!(
                why,
                forge::ApplicationOutcome::OpenRefused(forge::OpenRefusal::CopyRef { branch: branch.into() })
            );
        }
    }
}
