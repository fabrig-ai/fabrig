//! The room a deployment's named charters leave a project's words
//! (temper/docs/design/protocol/temper-dir.md, 8.1).
use alloc::boxed::Box;
use jig_domain_core::{
    self as core, Charter, Core,
    settings::{Current, Edit, Item, Setting, Value, catalogue, charters, check},
};
use jig_domain_people::Refusal;
use skein_forge::api::Commit;
use skein_lib::{List, Overflow, Writer};
use temper_engine_domain_forge::{self as forge, CharterRoom, DeploymentCharters, FloorReviewer};
use temper_engine_domain_room::whole_room;
use temper_protocol_temper_dir::Fault;

use crate::room::{HostPart, RUN_BYTES_SETTING, limit_change};
use crate::{Domain, KindValue, Limits};

const FLOOR_REVIEWER: Setting = Setting::Application { kind: 3, scope: 0, number: 2 };

impl Domain {
    pub(crate) fn give_deployment_charters(&mut self) {
        let reviewer = self.forge.charters().review;
        self.forge.give_deployment_charters(snapshot(self.engine.core(), reviewer, &self.limits, &self.host_part));
    }
}

pub(crate) fn snapshot(core: &Core, reviewer: u32, limits: &Limits, host: &HostPart) -> DeploymentCharters {
    // The core has resolved this catalogue at construction, settings apply, or Switch.
    let bounds = crate::limits::core_limits(limits);
    let mut offered = List::with_capacity(core.current.resolved.len());
    for (&number, base) in &core.current.resolved {
        let setting = Setting::Charter(number);
        if base.name.is_some()
            && let Some(room) = charter_room(base.clone(), core.current.value(setting), &bounds, host)
        {
            offered.push(room).expect("bounded resolved charters");
        }
    }
    let reviewer = floor_reviewer(core.current.resolved_charter(reviewer));
    DeploymentCharters { offered: offered.into_boxed(), limit: bounds.tasks.charters, reviewer }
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
    let models = catalogue::overlay(current, false, items);
    let mut offered = List::with_capacity(settings.len());
    for &setting in &settings {
        let Setting::Charter(number) = setting else { continue };
        let Some(base) = current.made_charter(number, false, items) else { continue };
        if base.name.is_some()
            && let Some(base) = charters::resolved(&base, &models, bounds)
            && let Some(room) = charter_room(base, check::overlay_value(current, false, items, setting), bounds, host)
        {
            offered.push(room).expect("bounded offered charters");
        }
    }
    let reviewer = if let Some(base) = current.made_charter(reviewer, false, items) {
        floor_reviewer(charters::resolved(&base, &models, bounds).as_ref())
    } else {
        None
    };
    DeploymentCharters { offered: offered.into_boxed(), limit: bounds.tasks.charters, reviewer }
}

fn charter_room(
    mut base: Charter,
    value: Option<&Value>,
    bounds: &core::Limits,
    host: &HostPart,
) -> Option<CharterRoom> {
    let name = base.name.take()?;
    if let Some(Value::Overlay(overlay)) = value {
        base.policy.instructions.clone_from(&overlay.instructions);
        base.parts.clone_from(&overlay.parts);
    } else {
        base.policy.instructions = Box::new([]);
        base.parts = Box::new([]);
    }
    let (bytes, parts) = whole_room(&base, bounds.run_bytes, bounds.tasks.charter_parts);
    Some(CharterRoom { name, bytes, parts, wakes: host.word_rooms(&base) })
}

fn floor_reviewer(charter: Option<&Charter>) -> Option<FloorReviewer> {
    let charter = charter?;
    Some(FloorReviewer {
        name: charter.name.clone(),
        instructions: charter.policy.instructions.clone(),
        parts: charter.parts.clone(),
    })
}

/// Guard the retained good reads only after the room check of the charters themselves.
pub(crate) fn revision_refusal(domain: &Domain, items: &[Item], kinds: &[KindValue]) -> Option<Refusal> {
    let (at, setting) = first_item(items)?;
    let core = domain.engine.core();
    // No prospective snapshot is needed until a retained method can be judged.
    let mut after = 0;
    let first = loop {
        let row = domain.forge.next_temper_revision(after)?;
        if row.method && row.commit.is_some() {
            break row;
        }
        after = row.project;
    };
    let now = domain.forge.deployment_charters();
    let live_limits = crate::limits::core_limits(&domain.limits);
    let limits = limit_change(domain, kinds).after(&core.current, items, &live_limits);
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
    let mut following = Some(first);
    while let Some(row) = following {
        following = domain.forge.next_temper_revision(row.project);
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
