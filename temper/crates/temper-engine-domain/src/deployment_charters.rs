//! The room a deployment's named charters leave a project's words
//! (temper/docs/design/protocol/temper-dir.md, 8.1).
use alloc::boxed::Box;
use jig_domain_core::{
    self as core, Charter, Core,
    settings::{Current, Edit, Item, Setting, Value, check},
};
use jig_domain_core_vocabulary::limits::{parts_owned_bytes, policy_owned_bytes};
use jig_domain_people::Refusal;
use skein_forge::api::Commit;
use skein_lib::{List, Overflow, Writer};
use temper_engine_domain_forge::{self as forge, CharterRoom, DeploymentCharters, FloorReviewer};
use temper_protocol_temper_dir::Fault;

use crate::room::{HostPart, RUN_BYTES_SETTING, carried_charter, next_limits};
use crate::{Domain, KindValue, Limits};

const FLOOR_REVIEWER: Setting = Setting::Application { kind: 3, scope: 0, number: 2 };

impl Domain {
    pub(crate) fn give_deployment_charters(&mut self) {
        let reviewer = self.forge.charters().review;
        self.forge.give_deployment_charters(snapshot(self.engine.core(), reviewer, &self.limits, &self.host_part));
    }
}

pub(crate) fn snapshot(core: &Core, reviewer: u32, limits: &Limits, host: &HostPart) -> DeploymentCharters {
    snapshot_after(&core.current, reviewer, &crate::limits::core_limits(limits), host, &[])
}

/// The room for project charters in the deployment that the settings items would make.
#[must_use]
pub fn snapshot_after(
    current: &Current,
    reviewer: u32,
    bounds: &core::Limits,
    host: &HostPart,
    items: &[Item],
) -> DeploymentCharters {
    let settings = check::offered(current, false, items);
    let mut offered = List::with_capacity(settings.len());
    for &setting in &settings {
        let Setting::Charter(number) = setting else { continue };
        let Some(mut base) = carried_charter(current, number, items, bounds) else { continue };
        let Some(name) = &base.name else { continue };
        if let Some(Value::Overlay(overlay)) = check::overlay_value(current, false, items, setting) {
            base.policy.instructions.clone_from(&overlay.instructions);
            base.parts.clone_from(&overlay.parts);
        } else {
            base.policy.instructions = Box::new([]);
            base.parts = Box::new([]);
        }
        let held = u32::try_from(base.parts.len()).expect("bounded overlay parts");
        let parts = bounds.tasks.charter_parts.saturating_sub(held);
        let bytes = if held > bounds.tasks.charter_parts { None } else { whole_room(&base, bounds.run_bytes) };
        offered
            .push(CharterRoom { name: name.clone(), bytes, parts, wakes: host.word_rooms(&base) })
            .expect("bounded offered charters");
    }
    let reviewer = if let Some(charter) = carried_charter(current, reviewer, items, bounds) {
        Some(FloorReviewer { name: charter.name, instructions: charter.policy.instructions, parts: charter.parts })
    } else {
        None
    };
    DeploymentCharters { offered: offered.into_boxed(), limit: bounds.tasks.charters, reviewer }
}

/// Guard the retained good reads only after the room check of the charters themselves.
pub(crate) fn revision_refusal(domain: &Domain, items: &[Item], kinds: &[KindValue]) -> Option<Refusal> {
    let (at, setting) = first_item(items)?;
    let core = domain.engine.core();
    let now = domain.forge.deployment_charters();
    let live_limits = crate::limits::core_limits(&domain.limits);
    let limits = next_limits(domain, items, kinds, &live_limits);
    let reviewer = reviewer_after(&domain.forge, items, kinds);
    let next = snapshot_after(&core.current, reviewer, &limits, &domain.host_part, items);
    // Charter, model and floor edits can take effect before next-start limits do.
    let live = if live_limits.run_bytes != limits.run_bytes
        || live_limits.settings.alternatives != limits.settings.alternatives
    {
        let live = snapshot_after(&core.current, reviewer, &live_limits, &domain.host_part, items);
        (live != *now && live != next).then_some(live)
    } else {
        None
    };
    let next = (&next != now).then_some(&next);
    let live = live.as_ref();
    if next.is_none() && live.is_none() {
        return None;
    }
    let mut after = 0;
    while let Some(row) = domain.forge.next_temper_revision(after) {
        after = row.project;
        if !row.method {
            continue;
        }
        let Some(commit) = row.commit else { continue };
        let Some(name) = core.project_name(row.project) else { continue };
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

fn first_item(items: &[Item]) -> Option<(u32, Setting)> {
    for (at, item) in items.iter().enumerate() {
        if let Setting::Charter(_) | Setting::Model(_) | Setting::Limits | RUN_BYTES_SETTING | FLOOR_REVIEWER =
            item.setting
        {
            return Some((u32::try_from(at).expect("bounded settings items"), item.setting));
        }
    }
    None
}

fn reviewer_after(forge: &forge::Domain, items: &[Item], kinds: &[KindValue]) -> u32 {
    match check::edit(items, FLOOR_REVIEWER) {
        Some(Edit::Reset) => forge.default_floor_reviewer(),
        Some(Edit::Removed) => 0,
        Some(Edit::Set(_)) => {
            for kind in kinds {
                if (Setting::Application { kind: kind.kind, scope: kind.scope, number: kind.number }) == FLOOR_REVIEWER
                    && let forge::settings::Value::Charter(number) = &kind.value.value
                {
                    return *number;
                }
            }
            forge.charters().review // The settings judge answers a missing typed value.
        }
        None => forge.charters().review,
    }
}

fn refusal_words(project: &[u8], commit: Commit, fault: &Fault) -> Box<[u8]> {
    let commit = forge::commit_text(&commit);
    let short = commit.get(..12).expect("both commit formats have twelve digits");
    let mut size = Writer::measure(usize::MAX);
    write_refusal(&mut size, project, short, fault).expect("measurable revision refusal");
    let mut words = Writer::new(size.written());
    write_refusal(&mut words, project, short, fault).expect("measured revision refusal");
    words.finish()
}

fn write_refusal(words: &mut Writer, project: &[u8], commit: &[u8], fault: &Fault) -> Result<(), Overflow> {
    words.put(b"project ")?;
    words.put(project)?;
    words.put(b"'s .temper/ at ")?;
    words.put(commit)?;
    words.put(b" would fail: ")?;
    fault.write(words)
}

fn whole_room(base: &Charter, run_bytes: u32) -> Option<u64> {
    // All project words could be instructions. Reserve their join to the
    // overlay; parts already pay their own joins in jig's count.
    let join = if base.policy.instructions.is_empty() { 0 } else { 2 };
    let jig = policy_owned_bytes(&base.policy)?.checked_add(parts_owned_bytes(&base.parts)?)?;
    Some(u64::from(run_bytes).checked_sub(jig)?.saturating_sub(join))
}
