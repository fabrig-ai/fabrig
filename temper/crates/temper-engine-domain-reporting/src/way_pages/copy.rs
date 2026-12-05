//! Judge a copy's whole tree (temper/docs/design/domain/copies/ways.md, 3).
use super::batch::{Judged, draw_rows};
use super::composition::{Composition, Files};
use super::{forge, project_ways, ways};
use alloc::boxed::Box;
use jig_domain_core::reads::ProjectFacts;
use jig_domain_core_vocabulary::engine::application::CharterBase;
use skein_forge::api::Commit;
use skein_lib::{List, Set};
use temper_protocol_temper_dir::{self as method, Reading};
use ways::work::offers::{self, WAYS_TOML};

pub use super::composition::last_good;

#[derive(Debug)]
pub struct Prepared {
    last: forge::DotTemperRevision,
    tree: Reading,
    composition: Option<Composition>,
}

#[derive(Debug)]
pub struct Composed {
    last: forge::DotTemperRevision,
    tree: Reading,
    paths: Box<[Box<[u8]>]>,
}

/// The judgement and the offered paths at the copy's head.
#[derive(Debug)]
pub struct CopyWays {
    pub commit: Commit,
    pub read: bool,
    pub ways: Box<[ways::WayRow]>,
    pub omitted: Box<[Box<[u8]>]>,
    pub faults: Box<[Box<[u8]>]>,
    pub past: u32,
    pub exits: Box<[forge::CopyExitView]>,
    pub composed: Box<[Box<[u8]>]>,
}

/// Prepare an already completed copy reading, without overlaying any home files.
///
/// # Errors
/// Refuses a project with no home, or one whose home's tree is unread.
pub fn prepare(forge: &forge::Domain, project: u32, tree: Reading) -> Result<Prepared, Box<[u8]>> {
    let last = last_good(forge, project)?.clone();
    let composition = if let Some(text) = tree.method_file(WAYS_TOML)
        && let Ok(catalogue) = method::read_ways_toml(text)
    {
        let mut files = Files::uncapped();
        for file in tree.method_files() {
            let _earlier = files.insert(file.path, file.bytes).expect("one file per read path");
        }
        Some(Composition::prepare(files, &catalogue.offer, Some(&tree)))
    } else {
        None
    };
    Ok(Prepared { last, tree, composition })
}

impl Prepared {
    /// Deployment charter names not already held by the copy or gallery additions.
    #[must_use]
    pub fn missing_charters(&self) -> Set<Box<[u8]>> {
        if let Some(composition) = &self.composition { composition.missing_charters() } else { Set::with_capacity(0) }
    }

    /// Add any requested deployment charter text and keep the original forge evidence.
    #[must_use]
    pub fn compose(self, charters: &[CharterBase]) -> Composed {
        let Self { last, tree, composition } = self;
        if let Some(mut composition) = composition {
            composition.fill_charters(charters);
            let (tree, paths) = composition.apply_to(tree);
            Composed { last, tree, paths }
        } else {
            Composed { last, tree, paths: Box::default() }
        }
    }
}

/// Judge the composed copy and draw its offered ways, without reading the forge.
#[must_use]
pub fn draw(
    forge: &forge::Domain,
    limits: &forge::Limits,
    composed: Composed,
    inputs: &ways::Inputs,
    facts: &ProjectFacts,
) -> CopyWays {
    let Composed { last, tree, paths } = composed;
    let (verdict, omitted) = forge.judge_temper_copy(&last, &tree, limits);
    let preview = project_ways::Preview { delivery_hook: tree.delivery_hook(), facts: Some(facts) };
    let catalogue = if let Some(text) = tree.method_file(WAYS_TOML) { method::read_ways_toml(text).ok() } else { None };
    let stock = tree.ways_toml_present() == Some(false);
    let read = stock || catalogue.is_some();
    let offer = if let Some(catalogue) = &catalogue { catalogue.offer.as_ref() } else { &[] };
    let judged = Judged::new(offer, verdict, omitted);
    let (ways, exits) = if let Some(defaults) = &catalogue {
        let files = tree.method_files();
        let mut texts = List::uncapped();
        for file in &files {
            texts.push((file.path.as_ref(), file.bytes.as_ref())).expect("one entry per file");
        }
        draw_rows(forge, offer, Some(defaults), texts.as_slice(), &judged, inputs, preview)
    } else if stock {
        draw_stock(forge, inputs, preview)
    } else {
        (Box::default(), Box::default())
    };
    CopyWays {
        commit: tree.head(),
        read,
        ways,
        omitted: judged.omitted_names(offer),
        faults: judged.faults.into_boxed(),
        past: judged.past,
        exits,
        composed: paths,
    }
}

fn draw_stock(
    forge: &forge::Domain,
    inputs: &ways::Inputs,
    preview: project_ways::Preview<'_>,
) -> (Box<[ways::WayRow]>, Box<[forge::CopyExitView]>) {
    let stock = offers::read_offered(&offers::Catalog::Stock).expect("the stock catalogue reads");
    let defaults = temper_protocol_ways::stock_ways_toml();
    let reviewer = forge.deployment_charters().reviewer.as_ref();
    let mut rows = List::uncapped();
    for way in &stock {
        let row = project_ways::way_row(way, &defaults, reviewer, &[], inputs, preview);
        rows.push(row).expect("one row per stock way");
    }
    (rows.into_boxed(), offers::exit_views_from(method::exits(&stock)))
}

#[cfg(test)]
mod tests;
