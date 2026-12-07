//! A changed tier keeps its live run; the next range uses the new definition.
use super::{Domain, Env, Limits, List, Queue, Repository, Request, Tier, TierRow, p};
use alloc::boxed::Box;

#[derive(Hash, Debug)]
pub(super) struct RunSettings {
    number: u64,
    pub(super) tier: Tier,
    pub(super) policy: p::Settings,
}

pub(super) fn for_run<'a>(d: &'a Domain, row: &TierRow) -> Option<&'a RunSettings> {
    let number = row.record.run.as_ref()?.number;
    let settings = d.tier_ops.run_settings.get(&(row.repository, row.tier.clone()))?;
    (settings.number == number).then_some(settings)
}

#[derive(Debug)]
pub(crate) struct Before {
    key: (Repository, Box<[u8]>),
    tier: Option<Tier>,
    policy: Option<p::Settings>,
}

pub(crate) fn before(d: &Domain, project: u32) -> List<Before> {
    let mut before = List::with_capacity(d.tiers.len());
    for (key, row) in &d.tiers {
        let Some(repository) = d.repository(row.repository) else { continue };
        if repository.project != project {
            continue;
        }
        let (tier, policy) = match super::setting(d, key.0, &key.1) {
            Some((_, tier)) => (Some(tier.clone()), Some(super::current_settings(d, row))),
            None => (None, None),
        };
        before.push(Before { key: key.clone(), tier, policy }).expect("one entry per tier row");
    }
    before
}

pub(crate) fn after(d: &mut Domain, env: &Env<Limits>, before: List<Before>, out: &mut Queue<Request>) {
    for old in before.into_boxed() {
        let row = d.tiers.get(&old.key).expect("configuration does not remove rows");
        let Some((_, tier)) = super::setting(d, old.key.0, &old.key.1) else {
            if let Some(task) = row.task
                && old.tier.is_some()
            {
                out.push(Request::WakeProcedure { task });
            }
            continue;
        };
        let rekey = match &old.tier {
            Some(prior) => super::definition(prior) != super::definition(tier),
            None => true,
        };
        if let (Some(run), Some(prior), Some(policy)) = (&row.record.run, old.tier, old.policy)
            && (rekey || policy != super::current_settings(d, row))
            && for_run(d, row).is_none()
        {
            let settings = RunSettings { number: run.number, tier: prior, policy };
            d.tier_ops.run_settings.insert(old.key.clone(), settings).expect("one setting per running tier");
        }
        if rekey {
            d.tier_ops.tip_keys.remove(&old.key);
            let row = d.tiers.get_mut(&old.key).expect("tier row");
            if let Some(baseline) = &mut row.baseline {
                baseline.key = None;
            }
            for landing in &mut row.pending {
                landing.key = None;
            }
            super::save(row, out);
            super::walk(d, env, &old.key, out);
        }
    }
}
