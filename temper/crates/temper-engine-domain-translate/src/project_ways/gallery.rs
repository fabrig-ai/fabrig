//! Draw the gallery over the project (temper/docs/design/protocol/way-gallery.md, 2).
use super::{Preview, forge, way_row, ways};
use alloc::boxed::Box;
use skein_lib::List;
use temper_protocol_temper_dir::{FloorReviewer, LANDING_TOML, WaysToml, read_landing_file, read_way, read_ways_toml};
use temper_protocol_ways::{GalleryEntry, GalleryKind, gallery, stock_ways_toml};
use ways::work::offers::WAYS_TOML;

pub(super) fn document(
    forge: &forge::Domain,
    project: u32,
    inputs: &ways::Inputs,
    preview: Preview<'_>,
) -> Box<[ways::GalleryRow]> {
    let mut tree = List::uncapped();
    let mut defaults = None;
    if let forge::InForce::Revision(row) = forge.temper_in_force(project) {
        for file in &row.files {
            tree.push((file.path.as_ref(), file.bytes.as_ref())).expect("one entry per retained file");
            if file.path.as_ref() == WAYS_TOML {
                defaults = read_ways_toml(&file.bytes).ok();
            }
        }
    }
    let defaults = match defaults {
        Some(defaults) => defaults,
        None => stock_ways_toml(),
    };
    let reviewer = forge.deployment_charters().reviewer.as_ref();
    rows(tree.as_slice(), &defaults, reviewer, inputs, preview)
}

pub(super) fn rows(
    tree: &[(&[u8], &[u8])],
    defaults: &WaysToml,
    reviewer: Option<&FloorReviewer>,
    inputs: &ways::Inputs,
    preview: Preview<'_>,
) -> Box<[ways::GalleryRow]> {
    let mut rows = List::uncapped();
    for entry in gallery() {
        rows.push(row(entry, tree, defaults, reviewer, inputs, preview)).expect("one row per gallery entry");
    }
    rows.into_boxed()
}

pub(super) fn row(
    entry: &GalleryEntry,
    tree: &[(&[u8], &[u8])],
    defaults: &WaysToml,
    reviewer: Option<&FloorReviewer>,
    inputs: &ways::Inputs,
    preview: Preview<'_>,
) -> ways::GalleryRow {
    let mut row = ways::GalleryRow {
        name: entry.name.into(),
        kind: entry.kind,
        line: entry.line.into(),
        needs: None,
        files: Box::default(),
        path: None,
    };
    if let Some(needs) = entry.needs {
        row.needs = Some(needs.into());
        return row;
    }
    let mut files = List::uncapped();
    for file in entry.files {
        files.push(file.path.into()).expect("one path per gallery file");
    }
    row.files = files.into_boxed();
    if entry.kind == GalleryKind::Way || entry.kind == GalleryKind::Defaults {
        row.path = path(entry, tree, defaults, reviewer, inputs, preview);
    }
    row
}

fn path(
    entry: &GalleryEntry,
    tree: &[(&[u8], &[u8])],
    defaults: &WaysToml,
    reviewer: Option<&FloorReviewer>,
    inputs: &ways::Inputs,
    preview: Preview<'_>,
) -> Option<ways::Path> {
    let mut files = List::uncapped();
    let mut override_defaults = None;
    for file in entry.files {
        files.push((file.path, file.text)).expect("one entry per gallery file");
        if file.path == WAYS_TOML {
            override_defaults = Some(read_ways_toml(file.text).ok()?);
        }
    }
    // Defaults have no single path: show their effect on the first accompanying offer.
    let name = match entry.kind {
        GalleryKind::Way => entry.name,
        GalleryKind::Defaults => override_defaults.as_ref()?.offer.first()?.as_ref(),
        GalleryKind::Grant | GalleryKind::Floor => return None,
    };
    let mut way = None;
    let mut drawing = inputs.clone();
    for file in entry.files {
        if let Some(key) = file.path.strip_prefix(b".temper/ways/")
            && key.strip_suffix(b".toml") == Some(name)
        {
            way = Some(read_way(name, file.text).ok()?);
        }
        if file.path == LANDING_TOML {
            let landing = read_landing_file(file.text).ok()?;
            drawing.by = landing.landing.by;
            drawing.rules = file_rules(&inputs.rules, landing.rules);
        }
    }
    let way = way?;
    for &(path, body) in tree {
        if !sets_file(entry, path) {
            files.push((path, body)).expect("one entry per retained file not replaced");
        }
    }
    let charters = forge::project_charters(files.as_slice());
    way_row(&way, override_defaults.as_ref().unwrap_or(defaults), reviewer, &charters, &drawing, preview).path
}

pub(super) fn file_rules(
    current: &[forge::settings::Held],
    file_rules: Box<[temper_protocol_temper_dir::FileRule]>,
) -> Box<[forge::settings::Held]> {
    let mut rules = List::uncapped();
    let mut project = None;
    for held in current {
        if held.scope == 0 {
            rules.push(held.clone()).expect("bounded deployment rules");
        } else {
            project = Some(held.scope);
        }
    }
    if file_rules.is_empty()
        && let Some(project) = project
    {
        for rule in forge::settings::Held::stock_project(project) {
            rules.push(rule).expect("stock project rules");
        }
    }
    for (file, number) in file_rules.into_iter().zip(1_u32..) {
        // The example does not install these rules. Its stops only read them.
        rules.push(forge::settings::Held { scope: 0, number, rule: file.rule }).expect("bounded example rules");
    }
    rules.into_boxed()
}

fn sets_file(entry: &GalleryEntry, path: &[u8]) -> bool {
    for file in entry.files {
        if file.path == path {
            return true;
        }
    }
    false
}
