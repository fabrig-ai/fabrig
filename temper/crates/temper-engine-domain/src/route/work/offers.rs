//! Read the last good home revision and pass it to the way catalog.
use super::{Domain, Refusal};
use crate::WorkWays;
use skein_lib::Decimal;
use temper_engine_domain_ways::work::offers::{self, Catalog};
use temper_protocol_temper_dir::{Recipe, Way};

pub(in crate::route) fn catalog(domain: &Domain, project: u32) -> Result<Catalog<'_>, Refusal> {
    offers::catalog(domain.forge.home(project), domain.forge.temper_revision(project))
}

pub(super) fn select(
    domain: &Domain,
    project: u32,
    catalog: &Catalog<'_>,
    wanted: Option<&[u8]>,
) -> Result<Way, Refusal> {
    let digits = Decimal::of(u64::from(project));
    offers::select(project_name(domain, project, &digits), catalog, wanted)
}

pub(super) fn select_direct(
    domain: &Domain,
    project: u32,
    catalog: &Catalog<'_>,
    wanted: Option<&[u8]>,
    from: bool,
) -> Result<Way, Refusal> {
    let digits = Decimal::of(u64::from(project));
    offers::select_direct(project_name(domain, project, &digits), catalog, wanted, from)
}

pub(super) fn select_chat(domain: &Domain, project: u32, catalog: &Catalog<'_>) -> Result<Recipe, Refusal> {
    let digits = Decimal::of(u64::from(project));
    offers::select_chat(project_name(domain, project, &digits), catalog)
}

pub(super) fn named(domain: &Domain, project: u32, catalog: &Catalog<'_>, wanted: &[u8]) -> Result<Way, Refusal> {
    let digits = Decimal::of(u64::from(project));
    offers::named(project_name(domain, project, &digits), catalog, wanted)
}

pub(in crate::route) fn project_name<'a>(domain: &'a Domain, project: u32, digits: &'a Decimal) -> &'a [u8] {
    match domain.work_settings.project_name(project) {
        Some(name) => name,
        None => digits.as_bytes(),
    }
}

pub(in crate::route) fn ways(domain: &Domain, project: u32) -> WorkWays {
    let mut refused = None;
    if domain.forge.home(project).is_some()
        && let Some(row) = domain.forge.temper_revision(project)
        && let Some(last) = &row.refused
    {
        refused = Some(last.words.clone());
    }
    let catalog = catalog(domain, project);
    let set = match &catalog {
        Ok(Catalog::Own { row, .. }) => domain.work_settings.set(project, row.number),
        Ok(Catalog::Stock) | Err(_) => None,
    };
    offers::offerings(
        catalog,
        refused,
        skein_lib::usize_of(temper_client_protocol_wire::v1::CEILINGS.ways_refused_some),
        set,
        domain.work_settings.charters(),
        &domain.models,
    )
}

pub(super) use offers::fault_words;
