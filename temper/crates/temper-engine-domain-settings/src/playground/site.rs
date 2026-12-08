//! Assemble a playground's laying site from the deployment facts (temper/docs/design/protocol/setup/playground-laying.md, 5.2).
use crate::work::{
    WorkSettings,
    resolution::{Selection, StartRecipe, resolution_current},
};
use alloc::boxed::Box;
use jig_domain_core::{Model, engine::application::ProjectFunding, tasks};
use skein_forge::api::Repository;
use skein_lib::List;
use temper_engine_domain_boundary::{PersonPool, Site, Standing};
use temper_engine_domain_forge as forge;
use temper_engine_domain_ways::{
    Resolved, WorkValues,
    work::{
        change,
        offers::{self, Catalog},
    },
};

use super::person::{ROLE_TEMPLATE, STANDING_CHARTER};

/// The deployment and project facts gathered by the root for a start.
#[derive(Debug)]
pub struct Facts {
    pub forge: u16,
    pub account: u32,
    pub project: u32,
    pub person: u64,
    pub connector: u16,
    pub revision: u32,
    pub funding: ProjectFunding,
    pub transcript_endpoint: u32,
    pub transcript_source: Option<u32>,
    pub limits: tasks::Limits,
}

/// Resolve the seed's stock ways and collect the settings its rows name.
/// # Panics
/// The stock ways exceed the one chat and four work slots.
#[must_use]
pub fn build(facts: Facts, forges: &forge::Domain, settings: &WorkSettings, models: &[Model]) -> Option<Site> {
    let Facts {
        forge,
        account,
        project,
        person,
        connector,
        revision,
        transcript_endpoint,
        transcript_source,
        limits,
        ..
    } = facts;
    let story = &forges.playground_config()?.story;
    let host = forges.record(forge)?.place.api.host.clone();
    let template = settings.template(ROLE_TEMPLATE)?.clone();
    let wake = settings.charter(STANDING_CHARTER)?.wake();
    let mut ways = List::with_capacity(5);
    let chat =
        resolve(forges, settings, &facts, StartRecipe::Chat(Box::new(temper_protocol_temper_dir::stock_chat())))?;
    ways.push(chat).expect("stock copy way");
    let mut checking = None;
    for name in [b"milestone".as_slice(), b"goal", b"change", b"land"] {
        let way = offers::named(&story.project, &Catalog::Stock, name).ok()?;
        let resolved = resolve(forges, settings, &facts, StartRecipe::Way(way))?;
        if name == b"change" {
            checking = Some(change_way(forges, settings, models, &resolved, facts.funding.authority.models)?);
        }
        ways.push(resolved).expect("four stock work ways");
    }
    let funding = facts.funding;
    let standing = Standing {
        template,
        wake,
        funding: match funding.pool {
            Some(kept) => PersonPool::Kept(kept),
            None => PersonPool::Unopened { budget: funding.pool_budget },
        },
    };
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
        connector,
        settings: revision,
        charters: settings.newest(project),
        authority: funding.authority,
        funding: funding.period,
        last_decision: 0,
        ask: settings.template(5)?.clone(),
        triager: Some(standing),
        transcript_endpoint,
        transcript_source,
        limits,
        ways: ways.into_boxed(),
        checking,
        review_charter: forges.charters().review,
    })
}

fn resolve(forges: &forge::Domain, settings: &WorkSettings, facts: &Facts, start: StartRecipe) -> Option<Resolved> {
    let selection =
        Selection { person: facts.person, start, origin: Catalog::Stock.origin(), grant: None, roster: None };
    resolution_current(
        forges,
        settings,
        facts.project,
        facts.connector,
        facts.limits.spec_bytes,
        &selection,
        &WorkValues::EMPTY,
    )
    .ok()
}

fn change_way(
    forges: &forge::Domain,
    settings: &WorkSettings,
    models: &[Model],
    resolved: &Resolved,
    funding_models: tasks::Models,
) -> Option<Box<forge::change_way::ChangeWay>> {
    let policy =
        change::Policy { charters: settings.charters(), reviewer: None, models, set: None, work: None, exit: None };
    for recipe in &resolved.recipes.recipes {
        if recipe.name == resolved.start {
            let text = change::change_text(&recipe.parameters, temper_engine_domain_ways::RECIPE_CHANGE)?;
            return Some(
                change::read_for_models(
                    policy,
                    funding_models,
                    Some(&resolved.recipes.name),
                    text,
                    None,
                    forges.charters().review,
                )?
                .way,
            );
        }
    }
    None
}
