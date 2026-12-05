//! The stock files a run's copy lacks (temper/docs/design/domain/agent/tools-ways.md, 4).
use super::composition::charter_path;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::engine::application::CharterBase;
use skein_lib::{List, Set, bytes};
use temper_engine_domain_boundary::{StockKind, TakenFile, TakenStock, WaysAnswer};
use temper_engine_domain_settings::stock_charters;
use temper_protocol_temper_dir::Reading;
use temper_protocol_ways::{GalleryKind, NoWayCopy, WayCopy, gallery, way_copy};

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub enum Stock {
    Way(WayCopy),
    Charter,
}

/// Resolve the gallery first, even if a deployment charter has the same name.
///
/// # Errors
/// Refuses a non-way gallery entry or a held way.
pub fn stock(name: &[u8]) -> Result<Stock, Box<[u8]>> {
    match way_copy(name) {
        Ok(way) => Ok(Stock::Way(way)),
        Err(NoWayCopy::Unknown) => Ok(Stock::Charter),
        Err(refusal @ (NoWayCopy::NotAWay { .. } | NoWayCopy::Held { .. })) => {
            Err(bytes::concat(&[b"read_ways: ", &refusal.words(name, b"read_docs way-gallery")]))
        }
    }
}

impl Stock {
    /// Deployment bases needed for missing files, or to tell a charter from an unknown name.
    #[must_use]
    pub fn charter_names(&self, tree: &Reading, name: &[u8]) -> Set<Box<[u8]>> {
        let mut names = Set::with_capacity(match self {
            Self::Way(way) => u32::try_from(way.charters.len()).expect("bounded way charters"),
            Self::Charter => 1,
        });
        match self {
            Self::Way(way) => {
                for charter in &way.charters {
                    if tree.can_compose(&charter_path(charter)) {
                        names.insert(charter.clone()).expect("one name per missing charter");
                    }
                }
            }
            Self::Charter => {
                names.insert(name.into()).expect("one named charter");
            }
        }
        names
    }

    #[must_use]
    pub fn answer(self, tree: &Reading, task: u64, name: Box<[u8]>, bases: &[CharterBase]) -> WaysAnswer {
        let mut files = List::uncapped();
        let kind = match self {
            Self::Way(way) => {
                for file in way.entry.files {
                    if tree.can_compose(file.path) {
                        let file = TakenFile { path: file.path.into(), content: Ok(file.text.into()) };
                        files.push(file).expect("bounded way files");
                    }
                }
                for charter in &way.charters {
                    let path = charter_path(charter);
                    if tree.can_compose(&path) {
                        let file = TakenFile { path, content: charter_content(charter, bases) };
                        files.push(file).expect("bounded way charters");
                    }
                }
                StockKind::Way
            }
            Self::Charter => {
                if !has_charter(&name, bases) {
                    return WaysAnswer::Refused(unknown(&name));
                }
                let path = charter_path(&name);
                if tree.can_compose(&path) {
                    let file = TakenFile { path, content: charter_content(&name, bases) };
                    files.push(file).expect("one charter file");
                }
                StockKind::Charter
            }
        };
        WaysAnswer::Take(Box::new(TakenStock { commit: tree.head(), task, name, kind, files: files.into_boxed() }))
    }
}

fn has_charter(name: &[u8], bases: &[CharterBase]) -> bool {
    for base in bases {
        if base.name.as_ref() == name {
            return true;
        }
    }
    false
}

fn charter_content(name: &[u8], bases: &[CharterBase]) -> Result<Box<[u8]>, Box<[u8]>> {
    // As in composition, the last copyable charter in settings order wins.
    let mut found = false;
    for base in bases.iter().rev() {
        if base.name.as_ref() == name {
            found = true;
            if let Some(text) = stock_charters::copy(&base.instructions, &base.parts) {
                return Ok(text);
            }
        }
    }
    if found {
        Err(bytes::concat(&[b"charter ", name, b"'s words can't be written as a file"]))
    } else {
        Err(bytes::concat(&[b"the deployment has no charter ", name]))
    }
}

fn unknown(name: &[u8]) -> Box<[u8]> {
    let mut parts = List::<&[u8]>::uncapped();
    for part in
        [b"read_ways: the gallery has no way named ".as_slice(), name, b", nor the deployment a charter; its ways: "]
    {
        parts.push(part).expect("refusal heading");
    }
    let mut separator = b"".as_slice();
    for entry in gallery() {
        if entry.kind == GalleryKind::Way && entry.needs.is_none() {
            parts.push(separator).expect("one separator per built way");
            parts.push(entry.name).expect("one name per built way");
            separator = b", ";
        }
    }
    bytes::concat(parts.as_slice())
}
