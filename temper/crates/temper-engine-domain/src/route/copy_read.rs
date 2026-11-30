//! A holder's readable copy (temper/docs/design/domain/copies/README.md, 6; offers.md, 7).
use super::{Domain, Limits, forge, people, tasks};
use alloc::boxed::Box;
use skein_lib::{Env, Wall};
use temper_engine_domain_views::copy;
use temper_engine_domain_ways::work::{change, offers::exit_views};

pub(super) fn read(
    domain: &Domain,
    env: &Env<Limits>,
    sign_in: u64,
    scope: people::ApplicationScope,
    task: u64,
) -> Option<Box<forge::CopyView>> {
    let party = super::kinds::read_party(domain, env, sign_in)?;
    document(domain, env, scope, task, party).ok()?
}

pub(super) fn document(
    domain: &Domain,
    env: &Env<Limits>,
    scope: people::ApplicationScope,
    task: u64,
    party: u64,
) -> Result<Option<Box<forge::CopyView>>, jig_domain_views::End> {
    use jig_domain_views::End;
    let holder = domain.tasks().task(task).ok_or(End::Gone)?;
    match scope {
        people::ApplicationScope::Project(project) if project == holder.project => {}
        people::ApplicationScope::Deployment => {}
        people::ApplicationScope::Own | people::ApplicationScope::Project(_) => return Err(End::NotAllowed),
    }
    if !domain.core().open_project(holder.project) || super::kinds::read_role(domain, party, holder.project).is_none() {
        return Err(End::NotAllowed);
    }
    Ok(view(domain, env, holder, party))
}

fn copies(domain: &Domain) -> copy::Copies<'_> {
    copy::Copies { core: domain.core(), forge: &domain.forge, depth: domain.limits.tasks.depth }
}

pub(super) fn chat_person(domain: &Domain, task: u64) -> Option<u64> {
    copy::chat_person(&copies(domain), task)
}

pub(super) fn offers(domain: &Domain, wall: Wall, party: u64) -> forge::Offers {
    copy::offers(&copies(domain), wall, party)
}

fn view(domain: &Domain, env: &Env<Limits>, holder: &tasks::TaskRecord, party: u64) -> Option<Box<forge::CopyView>> {
    let mut view = copy::view(&copies(domain), env.wall, env.limits.forge.name_bytes, holder, party)?;
    view.exits = read_exits(domain, holder.project);
    if let Some(offer) = &mut view.offer
        && offer.way.is_none()
        && offer.prompt.is_none()
        && let Some(text) = super::land_offer::legacy_change_text(domain, holder)
        && let Some(context) = domain.tasks().run_context(holder.number)
        && let Some(recorded) = change::read(domain.core(), &context, text, None, domain.forge.charters().review)
    {
        offer.prompt = Some(copy::landing_waits(&recorded.way.landing));
    }
    Some(view)
}

fn read_exits(domain: &Domain, project: u32) -> Box<[forge::CopyExitView]> {
    let Ok(catalogue) = super::work::catalog(domain, project) else { return Box::default() };
    exit_views(&catalogue)
}

#[cfg(test)]
mod tests;
