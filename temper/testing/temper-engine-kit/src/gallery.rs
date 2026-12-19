//! The way gallery's entries, copied into the project's home as `temper ctl way copy` does it: the entry's own
//! files, the stock charters its ways name, and the offer that makes a way a person may start.
use crate::D;
use temper_engine_domain_world::starting;
use temper_protocol_ways::{AgentCharter, Executor, GalleryKind, gallery, read_way, read_ways_toml, stock_ways};

const WAYS: &[u8] = b".temper/ways.toml";

/// A built entry of the way gallery: what a person can copy into a home.
#[derive(Clone, Debug)]
pub struct BuiltEntry {
    pub name: String,
    /// The entry's files that live in the home's `.temper/`, as path and bytes.
    pub files: Vec<(Vec<u8>, Vec<u8>)>,
    /// Whether the entry is one way the stock lacks, which the home must offer by name.
    pub is_way: bool,
    /// Whether the entry brings the home's `ways.toml` of defaults.
    pub brings_defaults: bool,
}

/// The gallery's entries that are built and that a home can copy, in the gallery's order.
#[must_use]
pub fn built_gallery() -> Vec<BuiltEntry> {
    gallery()
        .iter()
        .filter(|entry| entry.needs.is_none() && entry.kind != GalleryKind::Grant)
        .map(|entry| BuiltEntry {
            name: String::from_utf8_lossy(entry.name).into_owned(),
            files: entry
                .files
                .iter()
                .filter(|file| file.path.starts_with(b".temper/"))
                .map(|file| (file.path.to_vec(), file.text.to_vec()))
                .collect(),
            is_way: entry.kind == GalleryKind::Way && !stock_ways().iter().any(|way| way.name == entry.name),
            brings_defaults: entry.files.iter().any(|file| file.path == WAYS),
        })
        .collect()
}

impl D {
    /// Copy the gallery entries `names` into the project's home and wait for its read of them. A way the project
    /// does not otherwise offer is offered; the stock charters the ways name are written beside them.
    pub fn add_gallery(&mut self, names: &[&str]) {
        let mut files: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
        let mut ways_only = true;
        for name in names {
            let entry = gallery().iter().find(|entry| entry.name == name.as_bytes()).expect("a gallery entry");
            assert!(entry.needs.is_none(), "the gallery entry {name} is held");
            ways_only &= entry.kind == GalleryKind::Way;
            for file in entry.files.iter().filter(|file| file.path.starts_with(b".temper/")) {
                files.push((file.path.to_vec(), file.text.to_vec()));
            }
        }
        let mut charters = std::collections::BTreeSet::new();
        for (path, text) in &files {
            let recipes = if path == WAYS {
                read_ways_toml(text).expect("gallery defaults").tasks
            } else if let Some(name) = path.strip_prefix(b".temper/ways/").and_then(|path| path.strip_suffix(b".toml"))
            {
                read_way(name, text).expect("gallery way").tasks
            } else {
                continue;
            };
            for recipe in recipes {
                if let Executor::Agent { charter: AgentCharter::Named(name), .. } = recipe.executor {
                    charters.insert(name);
                }
            }
        }
        for charter in starting::stock_defaults().charters {
            let Some(name) = charter.name.as_deref().filter(|name| charters.contains(*name)) else { continue };
            let path = [b".temper/charters/".as_slice(), name, b".md"].concat();
            if files.iter().all(|(have, _)| *have != path) {
                let text = [b"+++\nsettings = '".as_slice(), name, b"'\n+++\n", &charter.policy.instructions, b"\n"];
                files.push((path, text.concat()));
            }
        }
        let stock = names.iter().all(|name| stock_ways().iter().any(|way| way.name == name.as_bytes()));
        if ways_only && !stock && files.iter().all(|(path, _)| path != WAYS) {
            files.push((WAYS.to_vec(), format!("offer = {names:?}\n").into_bytes()));
        }
        let files: Vec<(&[u8], &[u8])> = files.iter().map(|(path, text)| (path.as_slice(), text.as_slice())).collect();
        self.add_way(&files);
    }
}
