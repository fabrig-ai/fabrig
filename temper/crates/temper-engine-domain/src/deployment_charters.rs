//! The room a deployment's named charters leave a project's words
//! (temper/docs/design/protocol/temper-dir.md, 8.1).
use crate::room::limit_change;
use crate::{Domain, KindValue};
use alloc::boxed::Box;
use jig_domain_contract::settings::{CatalogueModel, CharterFacts};
use jig_domain_core_vocabulary::engine::application::SettingsEntrance;
use jig_domain_core_vocabulary::people::Refusal;

impl Domain {
    pub(crate) fn give_deployment_charters(&mut self, charters: &[CharterFacts], catalogue: &[CatalogueModel]) {
        let reviewer = self.forge.charters().review;
        self.forge.give_deployment_charters(snapshot(charters, catalogue, reviewer, &self.limits, &self.host_part));
    }
}

pub use temper_engine_domain_settings::charter_room::snapshot_after;
pub(crate) use temper_engine_domain_settings::charter_room::snapshot_preview;
use temper_engine_domain_settings::charter_room::{first_item, refusal_words, reviewer_after, snapshot};

/// Guard the retained good reads only after the room check of the charters themselves.
pub(crate) fn revision_refusal(domain: &Domain, asked: &SettingsEntrance, kinds: &[KindValue]) -> Option<Refusal> {
    let items = asked.items.as_ref();
    let (at, setting) = first_item(items)?;
    let current = asked.values.preview();
    // No prospective snapshot is needed until a retained method can be judged.
    let mut after = 0;
    let first = loop {
        let row = domain.forge.next_temper_revision(after)?;
        if row.method && in_force(domain, row.project) {
            break row;
        }
        after = row.project;
    };
    let now = domain.forge.deployment_charters();
    let live_limits = crate::limits::core_limits(&domain.limits);
    let limits = limit_change(domain, kinds).after(current, items, &live_limits);
    let reviewer = reviewer_after(&domain.forge, items, kinds);
    let next = snapshot_preview(current, reviewer, &limits, &domain.host_part, items);
    // Charter, model and floor edits can take effect before next-start limits do.
    let live = if live_limits.run_bytes != limits.run_bytes
        || live_limits.settings.alternatives != limits.settings.alternatives
    {
        let live = snapshot_preview(current, reviewer, &live_limits, &domain.host_part, items);
        (live != *now && live != next).then_some(live)
    } else {
        None
    };
    let next = (&next != now).then_some(&next);
    let live = live.as_ref();
    if next.is_none() && live.is_none() {
        return None;
    }
    let mut following = Some(first);
    while let Some(row) = following {
        following = domain.forge.next_temper_revision(row.project);
        if !row.method || !in_force(domain, row.project) {
            continue;
        }
        let Some(commit) = row.commit else { continue };
        let Some(name) = project_name(&asked.names, row.project) else { continue };
        if !domain.forge.judge_temper_revision(row, now).faults.is_empty() {
            continue;
        }
        for deployment in [next, live] {
            let Some(deployment) = deployment else { continue };
            let verdict = domain.forge.judge_temper_revision(row, deployment);
            if let Some(fault) = verdict.faults.first() {
                return Some(Refusal::Judged { at, setting, why: refusal_words(name.as_bytes(), commit, fault) });
            }
        }
    }
    None
}

fn in_force(domain: &Domain, project: u32) -> bool {
    use temper_engine_domain_forge::InForce;
    match domain.forge.temper_in_force(project) {
        InForce::Revision(_) => true,
        InForce::Unread | InForce::Stock(_) => false,
    }
}

fn project_name(names: &[(u32, Box<str>)], project: u32) -> Option<&str> {
    for (number, name) in names {
        if *number == project {
            return Some(name);
        }
    }
    None
}
