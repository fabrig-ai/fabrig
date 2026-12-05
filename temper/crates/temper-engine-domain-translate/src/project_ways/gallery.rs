//! Draw the gallery over the project (temper/docs/design/protocol/way-gallery.md, 2).
use super::{Preview, forge, read_card_lines, way_row, ways};
use alloc::boxed::Box;
use skein_lib::List;
use temper_protocol_temper_dir::{FloorReviewer, WaysToml, read_way, read_ways_toml};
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
    if let Some(home) = forge.home(project)
        && let Some(row) = forge.temper_revision(project)
        && row.home == home.provider
        && row.number != 0
        && row.commit.is_some()
    {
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
    let mut inputs = inputs.clone();
    inputs.card_charters.project = read_card_lines(tree);
    for entry in gallery() {
        rows.push(row(entry, tree, defaults, reviewer, &inputs, preview)).expect("one row per gallery entry");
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
    if entry.kind == GalleryKind::Way {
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
    let mut way = None;
    let mut override_defaults = None;
    for file in entry.files {
        files.push((file.path, file.text)).expect("one entry per gallery file");
        if file.path == WAYS_TOML {
            override_defaults = Some(read_ways_toml(file.text).ok()?);
        }
        if let Some(name) = file.path.strip_prefix(b".temper/ways/")
            && name.strip_suffix(b".toml") == Some(entry.name)
        {
            way = Some(read_way(entry.name, file.text).ok()?);
        }
    }
    let way = way?;
    let mut inputs = inputs.clone();
    inputs.card_charters.gallery = read_card_lines(files.as_slice());
    for &(path, body) in tree {
        if !sets_file(entry, path) {
            files.push((path, body)).expect("one entry per retained file not replaced");
        }
    }
    let charters = forge::project_charters(files.as_slice());
    way_row(&way, override_defaults.as_ref().unwrap_or(defaults), reviewer, &charters, &inputs, preview).path
}

fn sets_file(entry: &GalleryEntry, path: &[u8]) -> bool {
    for file in entry.files {
        if file.path == path {
            return true;
        }
    }
    false
}
