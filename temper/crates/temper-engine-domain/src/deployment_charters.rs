//! The room a deployment's named charters leave a project's words
//! (temper/docs/design/protocol/temper-dir.md, 8.1).
use alloc::boxed::Box;
use jig_domain_contract::settings::{Charter, CharterFacts};
use jig_domain_core::{
    self as core,
    settings::{Current, Edit, Item, Setting, Value, check},
};
use jig_domain_core_vocabulary::{people::Refusal, settings::preview::Preview};
use skein_forge::api::Commit;
use skein_lib::List;
use skein_lib::{Overflow, Writer};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge::{CharterRoom, DeploymentCharters, FloorReviewer};
use temper_engine_domain_room::whole_room;
use temper_protocol_temper_dir::Fault;

use crate::room::{HostPart, RUN_BYTES_SETTING, limit_change};
use crate::{Domain, KindValue, Limits};

const FLOOR_REVIEWER: Setting = Setting::Application { kind: 3, scope: 0, number: 2 };

impl Domain {
    pub(crate) fn sync_deployment_charters(&mut self) {
        let reviewer = self.forge.charters().review;
        let snapshot = snapshot_preview(
            self.engine.settings_preview(),
            reviewer,
            &crate::limits::core_limits(&self.limits),
            &self.host_part,
            &[],
        );
        self.forge.give_deployment_charters(snapshot);
    }

    pub(crate) fn give_deployment_charters(&mut self, charters: &[CharterFacts]) {
        let reviewer = self.forge.charters().review;
        self.forge.give_deployment_charters(snapshot(charters, reviewer, &self.limits, &self.host_part));
    }
}

pub(crate) fn snapshot(
    charters: &[CharterFacts],
    reviewer: u32,
    limits: &Limits,
    host: &HostPart,
) -> DeploymentCharters {
    let bounds = crate::limits::core_limits(limits);
    let mut review = None;
    let mut offered = List::with_capacity(u32::try_from(charters.len()).expect("bounded charter numbers"));
    for facts in charters {
        let Some(charter) = &facts.offered else { continue };
        if charter.number == reviewer {
            review = Some(FloorReviewer {
                name: charter.name.clone(),
                instructions: charter.policy.instructions.clone(),
                parts: charter.parts.clone(),
            });
        }
        let Some(name) = &charter.name else { continue };
        let mut base = charter.as_ref().clone();
        if let Some(overlay) = &facts.overlay {
            base.policy.instructions.clone_from(&overlay.instructions);
            base.parts.clone_from(&overlay.parts);
        } else {
            base.policy.instructions = Box::new([]);
            base.parts = Box::new([]);
        }
        let (bytes, parts) = whole_room(&base, bounds.run_bytes, bounds.tasks.charter_parts);
        offered
            .push(CharterRoom { name: name.clone(), bytes, parts, wakes: host.word_rooms(&base) })
            .expect("bounded offered charters");
    }
    DeploymentCharters { offered: offered.into_boxed(), limit: bounds.tasks.charters, reviewer: review }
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
    snapshot_preview(Preview::new(current), reviewer, bounds, host, items)
}

pub(crate) fn snapshot_preview(
    current: Preview<'_>,
    reviewer: u32,
    bounds: &core::Limits,
    host: &HostPart,
    items: &[Item],
) -> DeploymentCharters {
    let settings = current.offered(items);
    let mut offered = List::with_capacity(settings.len());
    for &setting in &settings {
        let Setting::Charter(number) = setting else { continue };
        if let Some(base) = current.charter(number, items, bounds)
            && let Some(room) = charter_room(base, current.value(items, setting), bounds, host)
        {
            offered.push(room).expect("bounded offered charters");
        }
    }
    let reviewer = floor_reviewer(current.charter(reviewer, items, bounds).as_ref());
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
    let current = domain.engine.settings_preview();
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
        if !row.method {
            continue;
        }
        let Some(commit) = row.commit else { continue };
        let Some(name) = domain.engine.project_name(row.project) else { continue };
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
