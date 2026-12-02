//! Draw a pending batch over the last good tree (temper/docs/design/domain/forge/temper-dir.md, 4.1).
use super::{forge, project_ways, ways};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::engine::application::CharterBase;
use skein_forge::api::Commit;
use skein_lib::{List, Map, Set, bytes};
use temper_engine_domain_boundary::{WaysBatchAnswer, WaysBatchRead};
use temper_protocol_temper_dir as method;
use temper_protocol_ways::{GalleryKind, batch_ways_toml, charter_names, gallery, judgement::way_path};
use ways::work::offers::{self, WAYS_TOML};

const FAULTS: u32 = 16;
const FAULT_BYTES: usize = 1024;

/// Compose the submitted and stock files over the home's retained tree, if it has been read.
///
/// # Errors
/// Returns a whole-batch refusal when the project has no home or its tree is unread.
pub fn prepare(forge: &forge::Domain, batch: WaysBatchRead) -> Result<Prepared, WaysBatchAnswer> {
    let project = batch.project;
    let Some(home) = forge.home(project) else {
        return Err(refused(b".temper/: this project has no home repository"));
    };
    let provider = home.provider;
    let Some(last) = forge.temper_revision(project) else {
        return Err(refused(b".temper/: the home's tree isn't read yet"));
    };
    if last.home != provider || last.number == 0 || last.commit.is_none() {
        return Err(refused(b".temper/: the home's tree isn't read yet"));
    }
    Ok(overlay(last, batch))
}

fn refused(words: &[u8]) -> WaysBatchAnswer {
    WaysBatchAnswer { ways: Box::default(), faults: Box::new([words.into()]), past: 0, exits: Box::default() }
}

/// A pending batch overlaid on the retained tree, ready to be judged and drawn.
#[derive(Debug)]
pub struct Composed {
    revision: forge::DotTemperRevision,
    offer: Box<[Box<[u8]>]>,
    first: bool,
    stock: Set<Box<[u8]>>,
    changed: Set<Box<[u8]>>,
    outside: Box<[Box<[u8]>]>,
}

impl Composed {
    /// Files added or changed by composition, in byte order of path.
    #[must_use]
    pub fn written(&self) -> Box<[forge::DotTemperFile]> {
        let mut files = List::uncapped();
        for file in &self.revision.files {
            if self.changed.contains(file.path.as_ref()) || self.stock(&file.path) {
                files.push(file.clone()).expect("one entry per changed file");
            }
        }
        files.into_boxed()
    }

    /// Whether composition took the whole file from the gallery or deployment.
    #[must_use]
    pub fn stock(&self, path: &[u8]) -> bool {
        self.stock.contains(path)
    }

    #[must_use]
    pub const fn first(&self) -> bool {
        self.first
    }

    #[must_use]
    pub fn commit(&self) -> Commit {
        self.revision.commit.expect("composition starts from a good revision")
    }
}

type Files = Map<Box<[u8]>, Box<[u8]>>;

/// The retained, submitted and gallery files, before filling any charter still missing.
#[derive(Debug)]
pub struct Prepared {
    tree: Files,
    batch: Composed,
}

impl Prepared {
    /// Deployment charter names needed to finish this tree.
    #[must_use]
    pub fn missing_charters(&self) -> Set<Box<[u8]>> {
        let mut names = Set::with_capacity(u32::MAX);
        for (path, text) in &self.tree {
            if let Some(name) = way_name(path)
                && let Ok(way) = method::read_way(name, text)
            {
                for name in charter_names(&way).into_boxed() {
                    if !self.tree.contains_key(charter_path(&name).as_ref()) {
                        names.insert(name).expect("bounded charter names");
                    }
                }
            }
        }
        names
    }

    /// Add the missing deployment texts, then finish the one tree for judging and writing.
    #[must_use]
    pub fn compose(mut self, charters: &[CharterBase]) -> Composed {
        // If a name occurs twice, the last copyable charter in settings order wins.
        for base in charters.iter().rev() {
            let path = charter_path(&base.name);
            if !self.tree.contains_key(path.as_ref())
                && let Some(text) = temper_engine_domain_settings::stock_charters::copy(&base.instructions, &base.parts)
            {
                self.batch.stock.insert(path.clone()).expect("one entry per added stock file");
                let _earlier = self.tree.insert(path, text).expect("one entry per stock file");
            }
        }
        let mut files = List::with_capacity(self.tree.len());
        for _ in 0..self.tree.len() {
            let path = self.tree.first().expect("one step per file").0.clone();
            let bytes = self.tree.remove(path.as_ref()).expect("the first file");
            files.push(forge::DotTemperFile { path, bytes }).expect("one file per path");
        }
        self.batch.revision.files = files.into_boxed();
        self.batch
    }
}

fn overlay(last: &forge::DotTemperRevision, batch: WaysBatchRead) -> Prepared {
    let WaysBatchRead { project: _, offer, default, files } = batch;
    let mut defaults = List::uncapped();
    for row in &default {
        defaults.push((row.command, row.way.as_ref())).expect("one entry per submitted default");
    }
    let old = offers::file(last, WAYS_TOML);
    let old_text = if let Some(file) = old { file.bytes.as_ref() } else { b"" };
    let text = batch_ways_toml(old_text, &offer, defaults.as_slice());
    let mut overlay = Map::uncapped();
    let mut outside = List::uncapped();
    for file in files {
        if batch_file(&file.path) {
            let _earlier = overlay.insert(file.path, file.bytes).expect("bounded batch files");
        } else {
            outside.push(file.path).expect("one fault per submitted file");
        }
    }
    let _earlier = overlay.insert(WAYS_TOML.into(), text).expect("composed catalogue");
    let changed = lay_over(&mut overlay, last);
    let mut stock = Set::with_capacity(u32::MAX);
    stock_ways(&mut overlay, &offer, &mut stock);
    let revision = forge::DotTemperRevision {
        project: last.project,
        number: last.number,
        home: last.home,
        commit: last.commit,
        method: true,
        files: Box::default(),
        observed: last.observed,
        refused: None,
    };
    Prepared {
        tree: overlay,
        batch: Composed { revision, offer, first: old.is_none(), stock, changed, outside: outside.into_boxed() },
    }
}

fn lay_over(overlay: &mut Files, last: &forge::DotTemperRevision) -> Set<Box<[u8]>> {
    let mut changed = Set::with_capacity(overlay.len());
    for (path, _) in &*overlay {
        changed.insert(path.clone()).expect("one entry per overlaid path");
    }
    for file in &last.files {
        if let Some(text) = overlay.get(file.path.as_ref()) {
            if *text == file.bytes {
                changed.remove(file.path.as_ref());
            }
        } else {
            let _earlier = overlay.insert(file.path.clone(), file.bytes.clone()).expect("bounded retained files");
        }
    }
    changed
}

fn stock_ways(tree: &mut Files, offer: &[Box<[u8]>], stock: &mut Set<Box<[u8]>>) {
    for name in offer {
        if tree.contains_key(way_path(name).as_ref()) {
            continue;
        }
        for entry in gallery() {
            if entry.kind == GalleryKind::Way && entry.name == name.as_ref() && entry.needs.is_none() {
                for file in entry.files {
                    add_stock(tree, file.path, file.text, stock);
                }
                break;
            }
        }
    }
}

fn charter_path(name: &[u8]) -> Box<[u8]> {
    bytes::concat(&[b".temper/charters/", name, b".md"])
}

fn add_stock(tree: &mut Files, path: &[u8], text: &[u8], stock: &mut Set<Box<[u8]>>) {
    if !tree.contains_key(path) {
        let _earlier = tree.insert(path.into(), text.into()).expect("one entry per stock file");
        stock.insert(path.into()).expect("one entry per added stock file");
    }
}

fn batch_file(path: &[u8]) -> bool {
    for (directory, extension) in [(b".temper/ways/".as_slice(), b".toml".as_slice()), (b".temper/charters/", b".md")] {
        if let Some(tail) = path.strip_prefix(directory)
            && let Some(name) = tail.strip_suffix(extension)
        {
            return !name.is_empty() && !name.contains(&b'/');
        }
    }
    false
}

struct Judged {
    by_path: Map<Box<[u8]>, List<Box<[u8]>>>,
    faults: List<Box<[u8]>>,
    omitted: Set<Box<[u8]>>,
    past: u32,
}

fn judge(forge: &forge::Domain, composed: &Composed) -> Judged {
    let (verdict, omitted) = forge.judge_temper_revision_with_omissions(&composed.revision);
    let mut by_path = Map::<Box<[u8]>, List<Box<[u8]>>>::uncapped();
    let mut faults = List::with_capacity(FAULTS);
    let mut room = FAULTS.saturating_sub(u32::try_from(verdict.faults.len()).expect("bounded judgement"));
    for fault in verdict.faults {
        let text = fault_text(&fault);
        if !offered_file(&composed.offer, &fault.path) {
            faults.push(text).expect("bounded judgement");
            continue;
        }
        if !by_path.contains_key(fault.path.as_ref()) {
            let _earlier = by_path.insert(fault.path.clone(), List::uncapped()).expect("bounded fault paths");
        }
        by_path.get_mut(fault.path.as_ref()).expect("fault path retained").push(text).expect("bounded faults");
    }
    let mut past = verdict.more;
    for path in &composed.outside {
        if room == 0 {
            past = past.saturating_add(1);
        } else {
            faults
                .push(bytes::concat(&[path, b": a batch holds ways' and charters' files alone"]))
                .expect("checked batch fault room");
            room = room.saturating_sub(1);
        }
    }
    Judged { by_path, faults, omitted, past }
}

/// The same faults the preview draws: offered ways first, then the batch.
#[must_use]
pub fn refusal(forge: &forge::Domain, composed: &Composed) -> Option<forge::WaysRefusal> {
    let Judged { by_path, faults: batch, omitted: _, mut past } = judge(forge, composed);
    let mut faults = List::with_capacity(FAULTS);
    for name in &composed.offer {
        if let Some(row) = by_path.get(way_path(name).as_ref()) {
            past = past.saturating_add(collect(&mut faults, row));
        }
    }
    past = past.saturating_add(collect(&mut faults, &batch));
    if faults.is_empty() && past == 0 { None } else { Some(forge::WaysRefusal { faults: faults.into_boxed(), past }) }
}

fn collect(into: &mut List<Box<[u8]>>, faults: &List<Box<[u8]>>) -> u32 {
    let mut past = 0_u32;
    for fault in faults {
        if into.len() < FAULTS {
            into.push(fault.clone()).expect("checked fault room");
        } else {
            past = past.saturating_add(1);
        }
    }
    past
}

#[must_use]
pub fn draw(forge: &forge::Domain, composed: Composed, inputs: &ways::Inputs) -> WaysBatchAnswer {
    let Judged { by_path, faults, omitted, past } = judge(forge, &composed);
    let Composed { revision, offer, .. } = composed;
    let deployment = forge.deployment_charters();
    let catalogue = offers::file(&revision, WAYS_TOML).expect("composed catalogue");
    let defaults = method::read_ways_toml(&catalogue.bytes).ok();
    let files = forge::revision_files(&revision);
    let charters = forge::project_charters(files.as_slice());
    let mut ways = List::uncapped();
    let mut readable = List::uncapped();
    for name in &offer {
        let path = way_path(name);
        let row_faults =
            if let Some(found) = by_path.get(path.as_ref()) { found.clone().into_boxed() } else { Box::default() };
        let mut row = ways::WayRow {
            name: name.clone(),
            headline: Box::default(),
            line: None,
            exit: None,
            takes: Box::default(),
            path: None,
            faults: Box::default(),
        };
        if let Some(file) = offers::file(&revision, &path)
            && let Ok(way) = method::read_way(name, &file.bytes)
        {
            if let Some(defaults) = &defaults
                && row_faults.is_empty()
                && !omitted.contains(path.as_ref())
            {
                row = project_ways::way_row(&way, defaults, deployment.reviewer.as_ref(), &charters, inputs);
            } else {
                row.headline.clone_from(&way.headline);
                row.line.clone_from(&way.line);
                if let Some(kind) = method::exit_kind(&way) {
                    row.exit = Some(offers::exit_kind_view(kind));
                }
                row.takes = offers::exit_takes_view(&way.takes);
            }
            readable.push(way).expect("one file per offered name");
        }
        row.faults = row_faults;
        ways.push(row).expect("one row per offered name");
    }
    WaysBatchAnswer {
        ways: ways.into_boxed(),
        faults: faults.into_boxed(),
        past,
        exits: offers::exit_views_from(method::exits(readable.as_slice())),
    }
}

fn offered_file(offer: &[Box<[u8]>], path: &[u8]) -> bool {
    if let Some(name) = way_name(path) {
        for offered in offer {
            if offered.as_ref() == name {
                return true;
            }
        }
    }
    false
}

fn way_name(path: &[u8]) -> Option<&[u8]> {
    path.strip_prefix(b".temper/ways/")?.strip_suffix(b".toml")
}

fn fault_text(fault: &method::Fault) -> Box<[u8]> {
    let words =
        if fault.line == 0 { bytes::concat(&[&fault.path, b": ", &fault.why]) } else { offers::fault_words(fault) };
    let text = bytes::utf8_replaced(&words);
    bytes::copy_of(bytes::utf8_prefix(&text, FAULT_BYTES))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_asks_only_for_charters_still_missing_after_the_overlay() {
        const IMPLEMENTER: &[u8] = b".temper/charters/implementer.md";
        const REVIEWER: &[u8] = b".temper/charters/reviewer.md";
        let last = forge::DotTemperRevision {
            project: 1,
            number: 1,
            home: skein_forge::api::Repository { forge: 1, repository: 1 },
            commit: None,
            method: false,
            files: Box::new([forge::DotTemperFile {
                path: IMPLEMENTER.into(),
                bytes: b"Kept words.".as_slice().into(),
            }]),
            observed: 0,
            refused: None,
        };
        let submitted: Box<[_]> =
            Box::new([forge::DotTemperFile { path: REVIEWER.into(), bytes: b"Submitted words.".as_slice().into() }]);
        for (files, missing_reviewer) in [(Box::default(), true), (submitted, false)] {
            let prepared = overlay(
                &last,
                WaysBatchRead {
                    project: 1,
                    offer: Box::new([b"hand-it-over".as_slice().into()]),
                    default: Box::default(),
                    files,
                },
            );
            let names = prepared.missing_charters();
            assert_eq!(names.len(), u32::from(missing_reviewer));
            assert_eq!(names.contains(b"reviewer".as_slice()), missing_reviewer);
        }
    }
}
