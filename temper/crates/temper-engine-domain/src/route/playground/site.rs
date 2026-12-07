//! The deployment facts a newly made playground lays (temper/docs/design/protocol/setup/playground-laying.md, 5.2).
use super::{Domain, Env, Limits};
use alloc::boxed::Box;
use jig_domain_core::{engine::application, tasks};
use skein_forge::api::Repository;
use skein_lib::List;
use temper_engine_domain_boundary::{PersonPool, Site, Standing};
use temper_engine_domain_forge as forge;
use temper_engine_domain_settings::{
    playground::person::{ROLE_TEMPLATE, STANDING_CHARTER},
    work::resolution::{Selection, StartRecipe, resolution_current},
};
use temper_engine_domain_ways::{
    Resolved, WorkValues,
    work::{
        change,
        offers::{self, Catalog},
    },
};

pub(super) fn read(domain: &mut Domain, env: &Env<Limits>) -> Option<Site> {
    let start = domain.playground_calls.start()?;
    let (project, person, forge, account) = (start.project?, start.signer.party, start.forge, start.account?);
    let application::Facts::ProjectFunding(funding) =
        super::super::application::facts(domain, env, application::Read::ProjectFunding { project, person })
    else {
        unreachable!("project funding answers its own read")
    };
    let funding = funding?;
    let application::Facts::DirectAccountSource(transcript_source) =
        super::super::application::facts(domain, env, application::Read::DirectAccountSource { account, project })
    else {
        unreachable!("account source answers its own read")
    };
    let story = &domain.forge.playground_config()?.story;
    let host = domain.forge.record(forge)?.place.api.host.clone();
    let standing = Standing {
        template: domain.work_settings.template(ROLE_TEMPLATE)?.clone(),
        wake: domain.work_settings.charter(STANDING_CHARTER)?.wake(),
        funding: match funding.pool {
            Some(kept) => PersonPool::Kept(kept),
            None => PersonPool::Unopened { budget: funding.pool_budget },
        },
    };
    let mut ways = List::with_capacity(5);
    let chat =
        resolve(domain, env, project, person, StartRecipe::Chat(Box::new(temper_protocol_temper_dir::stock_chat())))?;
    ways.push(chat).expect("stock copy way");
    let mut checking = None;
    for name in [b"milestone".as_slice(), b"goal", b"change", b"land"] {
        let way = offers::named(&story.project, &Catalog::Stock, name).ok()?;
        let resolved = resolve(domain, env, project, person, StartRecipe::Way(way))?;
        if name == b"change" {
            checking = Some(change_way(domain, &resolved, funding.authority.models)?);
        }
        ways.push(resolved).expect("four stock work ways");
    }
    Some(Site {
        forge,
        account,
        host,
        project,
        person,
        owner: story.owner.clone(),
        name: story.name.clone(),
        adoption_facts: None,
        // The fake numbers a setup's repositories from one (protocol/setup/playground.md, 7).
        repository: Repository { forge, repository: 1 },
        landing: story.landing.clone(),
        connector: domain.config.forge_connector,
        settings: domain.settings_revision(),
        charters: domain.work_settings.newest(project),
        authority: funding.authority,
        funding: funding.period,
        last_decision: 0,
        ask: domain.work_settings.template(5)?.clone(),
        triager: Some(standing),
        transcript_endpoint: domain.playground_endpoint?,
        transcript_source,
        limits: env.limits.tasks,
        ways: ways.into_boxed(),
        checking,
        review_charter: domain.forge.charters().review,
    })
}

fn resolve(domain: &Domain, env: &Env<Limits>, project: u32, person: u64, start: StartRecipe) -> Option<Resolved> {
    let selection = Selection { person, start, origin: Catalog::Stock.origin(), grant: None, roster: None };
    resolution_current(
        &domain.forge,
        &domain.work_settings,
        project,
        domain.config.forge_connector,
        env.limits.tasks.spec_bytes,
        &selection,
        &WorkValues::EMPTY,
    )
    .ok()
}

fn change_way(
    domain: &Domain,
    resolved: &Resolved,
    models: tasks::Models,
) -> Option<Box<forge::change_way::ChangeWay>> {
    let policy = change::Policy {
        charters: domain.work_settings.charters(),
        reviewer: None,
        models: domain.models(),
        set: None,
        work: None,
        exit: None,
    };
    for recipe in &resolved.recipes.recipes {
        if recipe.name == resolved.start {
            let text = change::change_text(&recipe.parameters, temper_engine_domain_ways::RECIPE_CHANGE)?;
            return Some(
                change::read_for_models(
                    policy,
                    models,
                    Some(&resolved.recipes.name),
                    text,
                    None,
                    domain.forge.charters().review,
                )?
                .way,
            );
        }
    }
    None
}
