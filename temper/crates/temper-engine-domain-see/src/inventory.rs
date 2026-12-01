//! Settings inventory context (temper/docs/design/domain/agent/agents.md, 1).
use crate::{ForgePerson, OfferedModel};
use alloc::boxed::Box;
use jig_domain_core::engine::host;
use skein_lib::List;
use temper_engine_domain_forge::Domain as Forge;

/// Translate the engine's offer into the inventory's display rows.
#[must_use]
pub fn offer(models: Box<[host::OfferedModel]>) -> Box<[OfferedModel]> {
    let mut offer = List::with_capacity(u32::try_from(models.len()).expect("bounded model offer"));
    for host::OfferedModel { name, provider, efforts, effort } in models {
        offer.push(OfferedModel { name, provider, efforts, effort }).expect("one row per offered model");
    }
    offer.into_boxed()
}

/// Owned forge logins are named once per readable host in the caller's project.
#[must_use]
pub fn forge_people(forge: &Forge, project: u32) -> Box<[ForgePerson]> {
    let repositories = forge.readable_repositories(project);
    let mut people =
        List::<ForgePerson>::with_capacity(u32::try_from(repositories.len()).expect("bounded repositories"));
    for repository in &repositories {
        let Some(login) = forge.owned_person(repository.provider.forge) else { continue };
        let mut named = false;
        for person in &people {
            named |= person.host == repository.host;
        }
        if !named {
            people
                .push(ForgePerson { host: repository.host.clone(), login: login.into() })
                .expect("at most one person per host");
        }
    }
    people.into_boxed()
}
