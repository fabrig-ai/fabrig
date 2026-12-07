//! Offered charter room for kept and prospective deployment settings.
use alloc::boxed::Box;
use jig_domain_contract::settings::{CatalogueModel, Charter, CharterFacts};
use jig_domain_core::{
    self as core,
    settings::{Current, Item, Setting, Value, charters as models},
};
use jig_domain_core_vocabulary::{engine::application::SettingsEntrance, people::Refusal, settings::preview::Preview};
use skein_lib::List;
use temper_engine_domain_forge::{CharterRoom, DeploymentCharters, FloorReviewer};
use temper_engine_domain_limits::{Limits, core_limits};
use temper_engine_domain_room::{HostPart, whole_room};
#[must_use]
pub fn snapshot(
    charters: &[CharterFacts],
    catalogue: &[CatalogueModel],
    reviewer: u32,
    limits: &Limits,
    host: &HostPart,
) -> DeploymentCharters {
    let bounds = core_limits(limits);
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
        let mut base = models::for_room(&facts.made, catalogue, &bounds);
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

#[must_use]
pub fn snapshot_preview(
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
        let Some(base) = current.charter_for_room(number, items, bounds) else { continue };
        // A hole prices the room without unnamed models, but the charter must still be offered.
        if base.policy.model.is_hole() && current.charter(number, items, bounds).is_none() {
            continue;
        }
        if let Some(room) = charter_room(base, current.value(items, setting), bounds, host) {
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

use jig_domain_core::settings::{Edit, check};
use skein_forge::api::Commit;
use skein_lib::{Overflow, Writer};
use temper_engine_domain_boundary::KindValue;
use temper_engine_domain_forge as forge;
use temper_engine_domain_room::{LimitChange, ModelLimits, RUN_BYTES_SETTING, journal_run_bytes};
use temper_protocol_temper_dir::Fault;

const FLOOR_REVIEWER: Setting = Setting::Application { kind: 3, scope: 0, number: 2 };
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

/// The current and proposed journal figures used to judge charter room.
#[must_use]
pub fn limit_change(forge: &forge::Domain, stock: ModelLimits, kinds: &[KindValue]) -> LimitChange {
    let mut set_run_bytes = stock.run_bytes;
    for kind in kinds {
        if (Setting::Application { kind: kind.kind, scope: kind.scope, number: kind.number }) == RUN_BYTES_SETTING
            && let forge::settings::Value::Limits(overrides) = &kind.value.value
        {
            set_run_bytes = journal_run_bytes(overrides, stock.run_bytes);
            break;
        }
    }
    let current_run_bytes =
        if let Some(forge::settings::SizedValue { value: forge::settings::Value::Limits(overrides), .. }) =
            forge.setting(22, 0, 1)
        {
            journal_run_bytes(overrides, stock.run_bytes)
        } else {
            stock.run_bytes
        };
    LimitChange { stock, current_run_bytes, set_run_bytes }
}

/// Guard the retained good reads only after the room check of the charters themselves.
#[must_use]
pub fn revision_refusal(
    forge: &forge::Domain,
    asked: &SettingsEntrance,
    kinds: &[KindValue],
    stock: ModelLimits,
    limits: &Limits,
    host: &HostPart,
) -> Option<Refusal> {
    let items = asked.items.as_ref();
    let (at, setting) = first_item(items)?;
    let current = asked.values.preview();
    // No prospective snapshot is needed until a retained method can be judged.
    let mut after = 0;
    let first = loop {
        let row = forge.next_temper_revision(after)?;
        if row.method && in_force(forge, row.project) {
            break row;
        }
        after = row.project;
    };
    let now = forge.deployment_charters();
    let live_limits = core_limits(limits);
    let limits = limit_change(forge, stock, kinds).after(current, items, &live_limits);
    let reviewer = reviewer_after(forge, items, kinds);
    let next = snapshot_preview(current, reviewer, &limits, host, items);
    // Charter, model and floor edits can take effect before next-start limits do.
    let live = if live_limits.run_bytes != limits.run_bytes
        || live_limits.settings.alternatives != limits.settings.alternatives
    {
        let live = snapshot_preview(current, reviewer, &live_limits, host, items);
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
        following = forge.next_temper_revision(row.project);
        if !row.method || !in_force(forge, row.project) {
            continue;
        }
        let Some(commit) = row.commit else { continue };
        let Some(name) = project_name(&asked.names, row.project) else { continue };
        if !forge.judge_temper_revision(row, now).faults.is_empty() {
            continue;
        }
        for deployment in [next, live] {
            let Some(deployment) = deployment else { continue };
            let verdict = forge.judge_temper_revision(row, deployment);
            if let Some(fault) = verdict.faults.first() {
                return Some(Refusal::Judged { at, setting, why: refusal_words(name.as_bytes(), commit, fault) });
            }
        }
    }
    None
}

fn in_force(forge: &forge::Domain, project: u32) -> bool {
    use temper_engine_domain_forge::InForce;
    match forge.temper_in_force(project) {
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
