//! Cross-domain landing judgements (temper/docs/design/domain/landing-settings.md, 1.1, 1.4).
use super::repairs;
use alloc::boxed::Box;
use jig_domain_contract::settings::Values;
use skein_lib::{Decimal, List};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge::settings;

/// Refuse turn-based landing when the deployment lacks the preparation job or its room.
#[must_use]
pub fn turn_refusal(
    landing: &settings::ProjectLanding,
    has_prepare: bool,
    prepare_capacity: (u32, u32),
    turn_capacity: Option<&'static [u8]>,
) -> Option<Box<[u8]>> {
    if landing.by == temper_engine_domain_forge_change::Way::Turn {
        if !has_prepare {
            return Some(words(&[b"by: turn needs prepare job kind 1"]));
        }
        let (spec, result) = prepare_capacity;
        for (field, has, needs) in
            [(b"tasks.spec_bytes".as_slice(), spec, 16_384), (b"tasks.result_bytes".as_slice(), result, 4_096)]
        {
            if has < needs {
                let has = Decimal::of(u64::from(has));
                let needs = Decimal::of(u64::from(needs));
                return Some(words(&[
                    field,
                    b": ",
                    has.as_bytes(),
                    b" bytes; by: turn prepare job kind 1 needs ",
                    needs.as_bytes(),
                ]));
            }
        }
        if let Some(why) = turn_capacity {
            return Some(why.into());
        }
    }
    None
}

/// Refuse unavailable repairs or funding below the deployment's floor.
#[must_use]
pub fn repair_refusal(
    values: &Values,
    limits: &jig_domain_core::Limits,
    settings: &settings::RepairSettings,
) -> Option<Box<[u8]>> {
    if let Err(field) = repairs::resolve(values, limits, settings) {
        return Some(words(&[b"repairs.", field, b": not offered by the deployment or charter"]));
    }
    if settings.goal.budget <= values.rules.minimum_run_spend {
        return Some(words(&[b"repairs.goal.budget: must be above minimum_run_spend"]));
    }
    None
}

#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
pub(super) fn gates_refusal(forge: &forge::Domain, asked: &settings::Asked, check_file: bool) -> Option<Box<[u8]>> {
    let settings::Edit::Set(value) = &asked.edit else { return None };
    if let settings::Value::Gates(gates) = &value.value {
        for row in &gates.repositories {
            let project = match forge.repository(row.repository) {
                Some(repo) => Some(repo.project),
                None => None,
            };
            if project != Some(asked.scope) {
                let forge = Decimal::of(u64::from(row.repository.forge));
                let repo = Decimal::of(u64::from(row.repository.repository));
                let project = Decimal::of(u64::from(asked.scope));
                return Some(words(&[
                    b"repositories: repository ",
                    forge.as_bytes(),
                    b"/",
                    repo.as_bytes(),
                    b" is not of project ",
                    project.as_bytes(),
                ]));
            }
        }
        if check_file {
            return file_refusal(forge, asked, gates);
        }
    }
    None
}

fn file_refusal(forge: &forge::Domain, asked: &settings::Asked, gates: &settings::ProjectGates) -> Option<Box<[u8]>> {
    let kept = match forge.setting(asked.kind, asked.scope, asked.number) {
        Some(settings::SizedValue { value: settings::Value::Gates(stored), .. }) => stored.repositories.as_ref(),
        Some(_) | None => &[],
    };
    for row in &gates.repositories {
        if let Some(revision) = forge.repository_revision(row.repository)
            && revision.ci().is_some()
            && let Some(commit) = revision.commit
            && !kept.contains(row)
        {
            let repository = forge.repository(row.repository).expect("the repository belongs to the project");
            let commit = forge::commit_text(&commit);
            return Some(words(&[
                b"repository ",
                &repository.owner,
                b"/",
                &repository.name,
                b"'s gates and tiers are in .temper/ci.toml at ",
                commit.get(..12).expect("a commit has at least twelve hex digits"),
                b": change them by a landing",
            ]));
        }
    }
    None
}

fn words(parts: &[&[u8]]) -> Box<[u8]> {
    let mut out = List::uncapped();
    for part in parts {
        for &byte in *part {
            out.push(byte).expect("bounded landing refusal");
        }
    }
    out.into_boxed()
}
