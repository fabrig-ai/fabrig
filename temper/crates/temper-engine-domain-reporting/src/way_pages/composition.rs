//! Stock additions for a batch or a copy (temper/docs/design/domain/forge/temper-dir.md, 4.1).
use super::forge;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::engine::application::CharterBase;
use skein_lib::{List, Map, Set, bytes};
use temper_protocol_temper_dir::{self as method, MethodFile, Reading};
use temper_protocol_ways::{GalleryKind, charter_names, gallery, judgement::way_path};

pub(super) type Files = Map<Box<[u8]>, Box<[u8]>>;

/// The home revision a batch or copy needs before it can be judged.
///
/// # Errors
/// Refuses a project with no home, or one whose home's tree is unread.
pub fn last_good(forge: &forge::Domain, project: u32) -> Result<&forge::DotTemperRevision, Box<[u8]>> {
    let Some(home) = forge.home(project) else {
        return Err(b".temper/: this project has no home repository".as_slice().into());
    };
    if let Some(last) = forge.temper_revision(project)
        && last.home == home.provider
        && last.number != 0
        && last.commit.is_some()
    {
        return Ok(last);
    }
    Err(b".temper/: the home's tree isn't read yet".as_slice().into())
}

/// The readable files and paths supplied by composition so far.
#[derive(Debug)]
pub(super) struct Composition {
    files: Files,
    stock: Set<Box<[u8]>>,
    missing: Set<Box<[u8]>>,
}

impl Composition {
    pub(super) fn prepare(files: Files, offer: &[Box<[u8]>], original: Option<&Reading>) -> Self {
        let mut tree = Self { files, stock: Set::with_capacity(u32::MAX), missing: Set::with_capacity(u32::MAX) };
        for name in offer {
            if !tree.absent(way_path(name).as_ref(), original) {
                continue;
            }
            for entry in gallery() {
                if entry.kind == GalleryKind::Way && entry.name == name.as_ref() && entry.needs.is_none() {
                    for file in entry.files {
                        if tree.absent(file.path, original) {
                            tree.add(file.path.into(), file.text.into());
                        }
                    }
                    break;
                }
            }
        }
        tree.find_missing_charters(original);
        tree
    }

    fn absent(&self, path: &[u8], original: Option<&Reading>) -> bool {
        !self.files.contains_key(path) && if let Some(tree) = original { tree.can_compose(path) } else { true }
    }

    fn add(&mut self, path: Box<[u8]>, text: Box<[u8]>) {
        self.stock.insert(path.clone()).expect("one entry per stock file");
        let _earlier = self.files.insert(path, text).expect("one entry per stock file");
    }

    fn find_missing_charters(&mut self, original: Option<&Reading>) {
        for (path, text) in &self.files {
            if let Some(name) = way_name(path)
                && let Ok(way) = method::read_way(name, text)
            {
                for name in charter_names(&way).into_boxed() {
                    if self.absent(charter_path(&name).as_ref(), original) {
                        self.missing.insert(name).expect("bounded charter names");
                    }
                }
            }
        }
    }

    pub(super) fn missing_charters(&self) -> Set<Box<[u8]>> {
        let mut names = Set::with_capacity(self.missing.len());
        for name in &self.missing {
            names.insert(name.clone()).expect("one entry per missing charter");
        }
        names
    }

    pub(super) fn fill_charters(&mut self, charters: &[CharterBase]) {
        // If a name occurs twice, the last copyable charter in settings order wins.
        for base in charters.iter().rev() {
            if self.missing.contains(base.name.as_ref())
                && let Some(text) = temper_engine_domain_settings::stock_charters::copy(&base.instructions, &base.parts)
            {
                self.missing.remove(base.name.as_ref());
                self.add(charter_path(&base.name), text);
            }
        }
    }

    pub(super) fn into_batch(mut self) -> (Box<[forge::DotTemperFile]>, Set<Box<[u8]>>) {
        let mut files = List::with_capacity(self.files.len());
        for _ in 0..self.files.len() {
            let path = self.files.first().expect("one step per file").0.clone();
            let bytes = self.files.remove(path.as_ref()).expect("the first file");
            files.push(forge::DotTemperFile { path, bytes }).expect("one file per path");
        }
        (files.into_boxed(), self.stock)
    }

    pub(super) fn apply_to(mut self, tree: Reading) -> (Reading, Box<[Box<[u8]>]>) {
        let mut files = List::with_capacity(self.stock.len());
        let mut paths = List::with_capacity(self.stock.len());
        for path in &self.stock {
            let bytes = self.files.remove(path.as_ref()).expect("each added path has its text");
            files.push(MethodFile { path: path.clone(), bytes }).expect("one file per added path");
            paths.push(path.clone()).expect("one entry per added path");
        }
        (tree.with_composed_files(files.into_boxed()), paths.into_boxed())
    }
}

pub(super) fn charter_path(name: &[u8]) -> Box<[u8]> {
    bytes::concat(&[b".temper/charters/", name, b".md"])
}

pub(super) fn way_name(path: &[u8]) -> Option<&[u8]> {
    path.strip_prefix(b".temper/ways/")?.strip_suffix(b".toml")
}
