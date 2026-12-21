//! Draw a pending batch over the last good tree.
pub mod written;

use super::composition::{Composition, Files, last_good, way_name};
use super::{forge, project_ways, ways};
use alloc::boxed::Box;
use jig_domain_core::reads::ProjectFacts;
use jig_domain_core_vocabulary::engine::application::CharterBase;
use skein_forge::api::Commit;
use skein_lib::{List, Map, Set, bytes};
use temper_engine_domain_boundary::{WaysBatchAnswer, WaysBatchRead};
use temper_protocol_temper_dir as method;
use temper_protocol_ways::{batch_ways_toml, judgement::way_path};
use ways::work::offers::{self, WAYS_TOML};

const FAULTS: u32 = 16;
const FAULT_BYTES: usize = 1024;

/// Compose the submitted and stock files over the home's retained tree, if it has been read.
///
/// # Errors
/// Returns a whole-batch refusal when the project has no home or its tree is unread.
pub fn prepare(forge: &forge::Domain, batch: WaysBatchRead) -> Result<Prepared, WaysBatchAnswer> {
    match last_good(forge, batch.project) {
        Ok(last) => Ok(overlay(last, batch)),
        Err(words) => {
            Err(WaysBatchAnswer { ways: Box::default(), faults: Box::new([words]), past: 0, exits: Box::default() })
        }
    }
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

/// The retained, submitted and gallery files, before filling any charter still missing.
#[derive(Debug)]
pub struct Prepared {
    tree: Composition,
    batch: Composed,
}

impl Prepared {
    /// Deployment charter names needed to finish this tree.
    #[must_use]
    pub fn missing_charters(&self) -> Set<Box<[u8]>> {
        self.tree.missing_charters()
    }

    /// Add the missing deployment texts, then finish the one tree for judging and writing.
    #[must_use]
    pub fn compose(mut self, charters: &[CharterBase]) -> Composed {
        self.tree.fill_charters(charters);
        let (files, stock) = self.tree.into_batch();
        self.batch.revision.files = files;
        self.batch.stock = stock;
        self.batch
    }
}

fn overlay(last: &forge::DotTemperRevision, batch: WaysBatchRead) -> Prepared {
    let WaysBatchRead { project: _, offer, default, files } = batch;
    let old = offers::file(last, WAYS_TOML);
    let old_text = if let Some(file) = old { file.bytes.as_ref() } else { b"" };
    let text = batch_ways_toml(old_text, &offer, default.as_deref());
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
    let tree = Composition::prepare(overlay, &offer, None);
    let revision = forge::DotTemperRevision {
        project: last.project,
        number: last.number,
        home: last.home,
        commit: last.commit,
        method: true,
        delivery_hook: last.delivery_hook,
        files: Box::default(),
        roles: Box::default(),
        observed: last.observed,
        refused: None,
    };
    Prepared {
        tree,
        batch: Composed {
            revision,
            offer,
            first: old.is_none(),
            stock: Set::with_capacity(0),
            changed,
            outside: outside.into_boxed(),
        },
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

pub(super) struct Judged {
    by_path: Map<Box<[u8]>, List<Box<[u8]>>>,
    pub(super) faults: List<Box<[u8]>>,
    omitted: Set<Box<[u8]>>,
    pub(super) past: u32,
}

impl Judged {
    pub(super) fn new(offer: &[Box<[u8]>], verdict: method::Verdict, omitted: Set<Box<[u8]>>) -> Self {
        let mut by_path = Map::<Box<[u8]>, List<Box<[u8]>>>::uncapped();
        let mut faults = List::with_capacity(FAULTS);
        for fault in verdict.faults {
            let text = fault_text(&fault);
            if !offered_file(offer, &fault.path) {
                faults.push(text).expect("bounded judgement");
                continue;
            }
            if !by_path.contains_key(fault.path.as_ref()) {
                let _earlier = by_path.insert(fault.path.clone(), List::uncapped()).expect("bounded fault paths");
            }
            by_path.get_mut(fault.path.as_ref()).expect("fault path retained").push(text).expect("bounded faults");
        }
        Self { by_path, faults, omitted, past: verdict.more }
    }

    pub(super) fn omitted_names(&self, offer: &[Box<[u8]>]) -> Box<[Box<[u8]>]> {
        let mut names = List::uncapped();
        for name in offer {
            let path = way_path(name);
            if self.omitted.contains(path.as_ref()) && !self.by_path.contains_key(path.as_ref()) {
                names.push(name.clone()).expect("one entry per offered way");
            }
        }
        names.into_boxed()
    }
}

fn judge(forge: &forge::Domain, composed: &Composed) -> Judged {
    let (verdict, omitted) = forge.judge_temper_revision_with_omissions(&composed.revision);
    let mut room = FAULTS.saturating_sub(u32::try_from(verdict.faults.len()).expect("bounded judgement"));
    let mut judged = Judged::new(&composed.offer, verdict, omitted);
    for path in &composed.outside {
        if room == 0 {
            judged.past = judged.past.saturating_add(1);
        } else {
            judged
                .faults
                .push(bytes::concat(&[path, b": a batch holds ways' and charters' files alone"]))
                .expect("checked batch fault room");
            room = room.saturating_sub(1);
        }
    }
    judged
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
pub fn draw(forge: &forge::Domain, composed: Composed, inputs: &ways::Inputs, facts: &ProjectFacts) -> WaysBatchAnswer {
    let judged = judge(forge, &composed);
    let Composed { revision, offer, .. } = composed;
    let catalogue = offers::file(&revision, WAYS_TOML).expect("composed catalogue");
    let defaults = method::read_ways_toml(&catalogue.bytes).ok();
    let files = forge::revision_files(&revision);
    let preview = project_ways::Preview { delivery_hook: revision.delivery_hook, facts: Some(facts) };
    let (ways, exits) = draw_rows(forge, &offer, defaults.as_ref(), files.as_slice(), &judged, inputs, preview);
    WaysBatchAnswer { ways, faults: judged.faults.into_boxed(), past: judged.past, exits }
}

pub(super) fn draw_rows(
    forge: &forge::Domain,
    offer: &[Box<[u8]>],
    defaults: Option<&method::WaysToml>,
    files: &[(&[u8], &[u8])],
    judged: &Judged,
    inputs: &ways::Inputs,
    preview: project_ways::Preview<'_>,
) -> (Box<[ways::WayRow]>, Box<[forge::CopyExitView]>) {
    let deployment = forge.deployment_charters();
    let charters = forge::project_charters(files);
    let mut ways = List::uncapped();
    let mut readable = List::uncapped();
    for name in offer {
        let path = way_path(name);
        let row_faults = if let Some(found) = judged.by_path.get(path.as_ref()) {
            found.clone().into_boxed()
        } else {
            Box::default()
        };
        let mut row = ways::WayRow {
            name: name.clone(),
            headline: Box::default(),
            line: None,
            exit: None,
            takes: Box::default(),
            path: None,
            faults: Box::default(),
        };
        if let Some(text) = file_text(files, &path)
            && let Ok(way) = method::read_way(name, text)
        {
            if let Some(defaults) = defaults
                && row_faults.is_empty()
                && !judged.omitted.contains(path.as_ref())
            {
                row = project_ways::way_row(&way, defaults, deployment.reviewer.as_ref(), &charters, inputs, preview);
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
    (ways.into_boxed(), offers::exit_views_from(method::exits(readable.as_slice())))
}

fn file_text<'a>(files: &[(&[u8], &'a [u8])], path: &[u8]) -> Option<&'a [u8]> {
    for &(found, text) in files {
        if found == path {
            return Some(text);
        }
    }
    None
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
            delivery_hook: false,
            files: Box::new([forge::DotTemperFile {
                path: IMPLEMENTER.into(),
                bytes: b"Kept words.".as_slice().into(),
            }]),
            roles: Box::default(),
            observed: 0,
            refused: None,
        };
        let submitted: Box<[_]> =
            Box::new([forge::DotTemperFile { path: REVIEWER.into(), bytes: b"Submitted words.".as_slice().into() }]);
        for (files, missing_reviewer) in [(Box::default(), true), (submitted, false)] {
            let prepared = overlay(
                &last,
                WaysBatchRead { project: 1, offer: Box::new([b"change".as_slice().into()]), default: None, files },
            );
            let names = prepared.missing_charters();
            assert_eq!(names.len(), u32::from(missing_reviewer));
            assert_eq!(names.contains(b"reviewer".as_slice()), missing_reviewer);
        }
    }

    #[test]
    fn a_batch_over_no_home_or_an_unread_home_is_refused_whole() {
        use super::super::copy::tests::fixture;
        use temper_engine_step_kit::project_charters::PROJECT;
        for (home, words) in [
            (false, b".temper/: this project has no home repository".as_slice()),
            (true, b".temper/: the home's tree isn't read yet"),
        ] {
            let (forge, _) = fixture(home, None);
            let batch = WaysBatchRead {
                project: PROJECT,
                offer: Box::new([b"change".as_slice().into()]),
                default: None,
                files: Box::default(),
            };
            let refused = prepare(&forge, batch).expect_err("a home that cannot be judged");
            assert_eq!(refused.faults.as_ref(), [Box::<[u8]>::from(words)].as_slice(), "home {home}");
            assert_eq!((refused.ways.len(), refused.past, refused.exits.len()), (0, 0, 0), "home {home}");
        }
    }

    #[test]
    fn a_bad_way_is_named_with_its_fault_and_the_other_ways_are_still_drawn() {
        use super::super::copy::tests::{
            BUILD_WORDS, CHANGE, CHANGE_PATH, REVIEW_WORDS, SHIP, SHIP_PATH, boxed_files, charter_bases, facts,
            fixture, stock_change,
        };
        use jig_domain_core_vocabulary::people::Kind;
        let good = stock_change();
        let bad = bytes::concat(&[b"extra = true\n", good]);
        let files: [(&[u8], &[u8]); 4] = [
            (CHANGE_PATH, good),
            (SHIP_PATH, &bad),
            (b".temper/charters/implementer.md", BUILD_WORDS),
            (b".temper/charters/reviewer.md", REVIEW_WORDS),
        ];
        let (forge, _) = fixture(true, Some(&[]));
        let facts = facts();
        let inputs = project_ways::inputs(&facts, &forge, 1, Kind::Person, &[], None, None);
        let read = WaysBatchRead {
            project: 1,
            offer: Box::new([CHANGE.into(), SHIP.into()]),
            default: None,
            files: boxed_files(&files),
        };
        let composed = prepare(&forge, read).unwrap().compose(&charter_bases());
        let answer = draw(&forge, composed, &inputs, &facts);
        let [change, ship] = answer.ways.as_ref() else { panic!("both offered ways have rows: {answer:?}") };
        assert!(change.path.is_some() && change.faults.is_empty(), "the good way is drawn: {change:?}");
        assert!(ship.path.is_none(), "the bad way is not drawn");
        let [fault] = ship.faults.as_ref() else { panic!("the bad way names its one fault: {ship:?}") };
        assert_eq!(fault.as_ref(), b".temper/ways/ship.toml:1: unknown key `extra`");
        assert!(answer.faults.is_empty(), "the batch has no fault of its own: {:?}", answer.faults);
        assert_eq!(answer.past, 0);
    }

    #[test]
    fn a_batch_counts_judgement_faults_past_the_sixteenth_and_omits_the_rest() {
        use super::super::copy::tests::{
            BUILD_WORDS, CHANGE, CHANGE_PATH, FAULTS, REVIEW_WORDS, SHIP, SHIP_PATH, boxed_files, charter_bases, facts,
            fixture, long_way, stock_change,
        };
        use jig_domain_core_vocabulary::people::Kind;
        use skein_lib::Decimal;
        // Seventeen unknown keys: one more than a report keeps.
        let stock = stock_change();
        let mut bad = skein_lib::Writer::new(stock.len() + 15 * (FAULTS + 1));
        // From ten, so that each key has two digits.
        for index in 10..=10 + FAULTS {
            bad.put(b"extra").unwrap();
            bad.put(Decimal::of(u64::try_from(index).unwrap()).as_bytes()).unwrap();
            bad.put(b" = true\n").unwrap();
        }
        bad.put(stock).unwrap();
        let bad = bad.finish();
        let long = long_way(stock_change());
        let files: [(&[u8], &[u8]); 4] = [
            (CHANGE_PATH, &bad),
            (SHIP_PATH, &long),
            (b".temper/charters/implementer.md", BUILD_WORDS),
            (b".temper/charters/reviewer.md", REVIEW_WORDS),
        ];
        let (forge, _) = fixture(true, Some(&[]));
        let facts = facts();
        let inputs = project_ways::inputs(&facts, &forge, 1, Kind::Person, &[], None, None);
        let read = WaysBatchRead {
            project: 1,
            offer: Box::new([SHIP.into(), CHANGE.into()]),
            default: None,
            files: boxed_files(&files),
        };
        let composed = prepare(&forge, read).unwrap().compose(&charter_bases());
        let answer = draw(&forge, composed, &inputs, &facts);
        let [ship, change] = answer.ways.as_ref() else { panic!("both offered ways have rows: {answer:?}") };
        assert_eq!(change.faults.len(), FAULTS, "the way keeps sixteen of its faults");
        assert_eq!(answer.past, 2, "the seventeenth fault and the ship way's are counted, not kept");
        assert!(change.path.is_none());
        assert!(
            ship.path.is_none() && ship.faults.is_empty(),
            "a way whose fault went unreported has no path: {ship:?}"
        );
        assert!(answer.faults.is_empty(), "the batch has no fault beside the ways': {:?}", answer.faults);
    }
}

#[cfg(test)]
mod cases;
