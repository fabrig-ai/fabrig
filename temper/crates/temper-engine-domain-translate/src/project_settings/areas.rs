//! Kind 14 supplies owners, not names and words, while a home file holds the areas
//! (temper/docs/design/domain/areas.md, 2).
use alloc::boxed::Box;
use jig_domain_contract::settings::Facts;
use skein_lib::bytes;
use temper_engine_domain_forge::{self as forge, settings};

pub(super) fn file_refusal(facts: &Facts, forge: &forge::Domain, asked: &settings::Asked) -> Option<Box<[u8]>> {
    let settings::Edit::Set(value) = &asked.edit else { return None };
    let settings::Value::ProjectAreas(proposed) = &value.value else { return None };
    let areas = forge.project_areas(asked.scope);
    let source = areas.source?;
    let kept = forge.project_area_owners(asked.scope);
    for entry in &proposed.areas {
        if kept.contains(entry) {
            continue;
        }
        let mut found = false;
        for area in &areas.areas {
            if entry.name == area.name && entry.words == area.words {
                found = true;
                break;
            }
        }
        if !found {
            let home = forge.repository(source.home).expect("a file source is the project's home");
            let project = super::project_name(facts, asked.scope).expect("the setting belongs to a project");
            let commit = forge::commit_text(&source.revision.commit);
            return Some(bytes::concat(&[
                b"area `",
                &entry.name,
                b"`: ",
                project.as_bytes(),
                b"'s areas are in ",
                &home.owner,
                b"/",
                &home.name,
                b"'s .temper/areas.toml at ",
                commit.get(..12).expect("twelve hex digits of the commit"),
                b": change them by a landing; an entry here sets the owner of an area the file holds, with its words",
            ]));
        }
    }
    None
}
