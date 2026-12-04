//! Field-for-field document values (client/domain/contract/documents.md and client/domain/contract/reads.md, 1, and client/domain/contract/watches.md, 1).
use super::{Limits, Wall, c, too_large, w};
use crate::generated::client;

pub(crate) fn frame_party_fields(value: &w::MeParty, limits: &Limits) -> Result<c::MeParty, w::Problem> {
    client::me_party_to_domain(value.clone(), limits)
}

pub(crate) fn pool_ledger_fields(value: &w::PoolLedger) -> c::PoolLedger {
    client::pool_ledger_to_domain(value.clone())
}

pub(crate) fn project_role_fields(value: &w::MeProject, limits: &Limits) -> Result<c::MeProject, w::Problem> {
    let opt1 = match &value.pool {
        Some(item) => Some(pool_ledger_fields(item)),
        None => None,
    };
    Ok(c::MeProject {
        left_out: value.left_out,
        public: value.public,
        project: value.project,
        name: crate::translate::facts::document_text(&value.name, limits)?,
        role: crate::translate::answers::held_role(&value.role),
        members: value.members,
        pool: opt1,
        templates: super::me::templates(&value.templates, limits)?,
        creating: match &value.creating {
            Some(value) => Some(client::creating_bounds_to_domain(value.clone(), limits)?),
            None => None,
        },
        models: crate::translate::llm::models(&value.models, limits)?,
        defaults: crate::translate::llm::defaults(&value.defaults, limits)?,
    })
}

pub(crate) fn needs_fields(value: &w::Needs) -> c::Needs {
    client::needs_to_domain(value.clone())
}

pub(crate) fn count_fields(value: &w::Count) -> c::Count {
    client::count_to_domain(value.clone())
}

pub(crate) fn frame_fields(value: &w::Me, limits: &Limits) -> Result<c::Me, w::Problem> {
    let list0 = super::me::projects(&value.projects, limits)?;
    let opt1 = match &value.deployment_role {
        Some(item) => Some(crate::translate::answers::held_role(item)),
        None => None,
    };
    if value.key_bytes > limits.receiving().keyed_value_some
        || value.redirect_bytes > limits.receiving().keyed_value_some
    {
        return Err(too_large());
    }
    let mut charters = skein_lib::List::with_capacity(value.charters.len());
    for item in &value.charters {
        charters.push(client::me_charter_to_domain(item.clone())).expect("supplied charters");
    }
    Ok(c::Me {
        budgets: client::budgets_to_domain(value.budgets.clone()),
        charters,
        providers: super::catalogue::offers(&value.providers, limits, &mut super::document_room(limits))?,
        providers_cut: value.providers_cut,
        key_bytes: value.key_bytes,
        redirect_bytes: value.redirect_bytes,
        words_bytes: value.words_bytes,
        sign_in_expires: Wall::from_nanos(value.sign_in_expires),
        party: frame_party_fields(&value.party, limits)?,
        projects: list0,
        needs: needs_fields(&value.needs),
        needs_total: value.needs_total,
        updates: count_fields(&value.updates),
        results_seen: value.results_seen,
        cut: value.cut,
        retention: value.retention,
        deployment_role: opt1,
    })
}
