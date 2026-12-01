//! Hearth's decoder sweep inventory and its rules (tools/repository-step/design.md, 3).

use std::{collections::BTreeSet, io, path::Path};

use crate::snapshot::Snapshot;

/// A decoder, the sweep that exercises it, and the session that added it.
pub struct Row {
    pub decoder: &'static str,
    pub world: &'static str,
    pub file: &'static str,
    pub corpus: Option<&'static str>,
    pub session: &'static str,
}

pub const ROWS: &[Row] = &[
    Row { decoder: "JSON documents", world: "config", file: "documents.rs", corpus: None, session: "03.2" },
    Row { decoder: "declarations", world: "config", file: "declarations.rs", corpus: None, session: "35.2" },
    Row { decoder: "golden JSON", world: "config", file: "goldens.rs", corpus: Some("golden::"), session: "30.6" },
    Row { decoder: "expressions", world: "template", file: "expressions.rs", corpus: None, session: "05, 37" },
    Row {
        decoder: "templates and interpolated strings",
        world: "template",
        file: "templates.rs",
        corpus: None,
        session: "06, 36",
    },
    Row {
        decoder: "golden templates",
        world: "template",
        file: "goldens.rs",
        corpus: Some("golden::"),
        session: "30.6",
    },
    Row {
        decoder: "ls-tree, cat-file and hunks",
        world: "git",
        file: "git.rs",
        corpus: Some("recordings::"),
        session: "02, 34",
    },
    Row { decoder: "rev-parse and revision", world: "git", file: "revisions.rs", corpus: None, session: "30.6" },
    Row {
        decoder: "Inst, Packages and tails",
        world: "mmdebstrap",
        file: "mmdebstrap.rs",
        corpus: Some("recordings::"),
        session: "07, 38",
    },
    Row {
        decoder: "store, layer, cache and resolution frames (kinds 1, 2, 4, 5)",
        world: "tree",
        file: "tree.rs",
        corpus: None,
        session: "39, h01",
    },
    Row {
        decoder: "passwd, group, shadow and gshadow lines",
        world: "accounts",
        file: "accounts.rs",
        corpus: None,
        session: "h02",
    },
    Row { decoder: "store names", world: "builder", file: "inputs.rs", corpus: None, session: "30.6" },
    Row { decoder: "argument form and invocation", world: "builder", file: "inputs.rs", corpus: None, session: "30.6" },
];
// The builder's heap ceiling and whole-world scenarios exercise render, not a decoder.
pub const DOMAIN_REFERENCES: &[(&str, &str)] =
    &[("builder", "memory.rs"), ("builder", "protocol.rs"), ("builder", "simulation.rs")];

fn fuzzy_directory(world: &str) -> String {
    let binary = if world == "builder" { "simulated" } else { "suite" };
    format!("hearth/tests/{world}/tests/{binary}/fuzzy")
}

fn source<'a>(snapshot: &'a Snapshot, row: &Row) -> Result<&'a str, String> {
    let path = Path::new(&fuzzy_directory(row.world)).join(row.file);
    snapshot.text(&path).map_err(|error| format!("{}: {}: {error}", row.decoder, snapshot.root().join(path).display()))
}

fn read_error(snapshot: &Snapshot, directory: &str, error: &io::Error) -> String {
    format!("read {}: {error}", snapshot.root().join(directory).display())
}

fn names<'a>(snapshot: &'a Snapshot, directory: &str) -> Result<BTreeSet<&'a str>, String> {
    snapshot.check_directory(Path::new(directory)).map_err(|error| read_error(snapshot, directory, error))?;
    // The first component can be an inferred directory or a listed file.
    Ok(snapshot
        .under(directory)
        .iter()
        .map(|path| &path[directory.len() + 1..])
        .map(|tail| tail.split_once('/').map_or(tail, |(first, _)| first))
        .collect())
}

/// # Errors
/// A row's source is unreadable, has no test, or has no session in the inventory.
pub fn every_decoder_has_a_seeded_sweep_that_exists(snapshot: &Snapshot, rows: &[Row]) -> Result<(), String> {
    for row in rows {
        if !source(snapshot, row)?.contains("#[test]") || row.session.is_empty() {
            return Err(format!("{}: {} has no seeded sweep", row.decoder, row.file));
        }
    }
    Ok(())
}

/// # Errors
/// The world's sweep directories cannot be read, there are no sweeps, or a file is unlisted outside render.
pub fn every_fuzzy_file_is_a_row_or_a_domain_reference(
    snapshot: &Snapshot,
    rows: &[Row],
    domain_references: &[(&str, &str)],
) -> Result<(), String> {
    let mut found = false;
    for world in names(snapshot, "hearth/tests")? {
        let directory = fuzzy_directory(world);
        let files = snapshot.under(&directory);
        if files.is_empty() {
            continue;
        }
        match snapshot.check_directory(Path::new(&directory)) {
            Ok(()) => (),
            Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => continue,
            Err(error) => return Err(read_error(snapshot, &directory, error)),
        }
        for path in files {
            let file = &path[directory.len() + 1..];
            if file.contains('/') || Path::new(file).extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            found = true;
            if world != "render"
                && !rows.iter().any(|row| (row.world, row.file) == (world, file))
                && !domain_references.contains(&(world, file))
            {
                return Err(format!("{world}/{file} is absent from the inventory"));
            }
        }
    }
    if !found {
        return Err("the worlds have seeded sweeps".to_owned());
    }
    Ok(())
}

/// # Errors
/// The crates directory cannot be read, has no machine crates, or has one with no decoder world.
pub fn every_machine_crate_has_a_world_with_a_sweep(snapshot: &Snapshot, rows: &[Row]) -> Result<(), String> {
    // The records crate only writes records; it decodes no input (hearth 10).
    let crates = names(snapshot, "hearth/crates")?;
    let mut machines = crates.iter().filter_map(|name| name.strip_prefix("hearth-protocol-")).peekable();
    if machines.peek().is_none() {
        return Err("the workspace contains machine crates".to_owned());
    }
    for name in machines {
        if !rows.iter().any(|row| row.world == name) {
            return Err(format!("hearth-protocol-{name} has no decoder world"));
        }
    }
    Ok(())
}

/// # Errors
/// A row with a corpus has unreadable source or does not name that corpus in its source.
pub fn every_sweep_names_the_corpus_its_row_says(snapshot: &Snapshot, rows: &[Row]) -> Result<(), String> {
    for row in rows {
        if let Some(corpus) = row.corpus
            && !source(snapshot, row)?.contains(corpus)
        {
            return Err(format!("{}: {} does not name {corpus}", row.decoder, row.file));
        }
    }
    Ok(())
}
