//! Cross-domain landing judgements (temper/docs/design/domain/landing-settings.md, 1.1, 1.4 and 1.5).
use alloc::boxed::Box;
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

pub(super) fn home_file_refusal(forge: &forge::Domain, asked: &settings::Asked) -> Option<Box<[u8]>> {
    if asked.kind != 2 && asked.kind != 4 {
        return None;
    }
    let settings::Edit::Set(value) = &asked.edit else { return None };
    let commit = forge.home_landing_revision(asked.scope)?.commit?;
    let stored = forge.setting(asked.kind, asked.scope, asked.number);
    let same = if let settings::Value::Landing(landing) = &value.value {
        let defaults = settings::ProjectLanding::default();
        let kept = match stored {
            Some(settings::SizedValue { value: settings::Value::Landing(landing), .. }) => landing,
            Some(_) | None => &defaults,
        };
        let with_unheld_fields = settings::ProjectLanding {
            combine_main: landing.combine_main,
            combine_other: landing.combine_other,
            hook_timeout_max_seconds: landing.hook_timeout_max_seconds,
            live_copies_per_person: landing.live_copies_per_person,
            ..kept.clone()
        };
        *landing == with_unheld_fields
    } else if let Some(kept) = stored {
        value.value == kept.value
    } else {
        false
    };
    if same {
        return None;
    }
    let commit = forge::commit_text(&commit);
    Some(words(&[
        b"a project's landing is in .temper/landing.toml at ",
        commit.get(..12).expect("a commit has at least twelve hex digits"),
        b": change it by a landing",
    ]))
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
