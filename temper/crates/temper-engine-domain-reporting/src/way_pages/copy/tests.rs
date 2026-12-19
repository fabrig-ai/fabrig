use super::*;
use crate::way_pages::batch;
use jig_domain_core_vocabulary::people::{Kind, Role};
use skein_forge::api::{Answer, Commit, Entry, EntryKind, Error};
use skein_forge_client::RecoveryClock;
use skein_lib::{Decimal, Env, Queue, Time, Wall, Writer, bytes};
use temper_engine_domain_boundary::WaysBatchRead;
use temper_engine_step_kit::project_charters::{HOME, IMPLEMENTER, PROJECT, revision};
use temper_engine_step_kit::{project_charters, start};

const SEED: u64 = 57;
const HEAD: Commit = [0x53; 32];
pub(in crate::way_pages) const SHIP: &[u8] = b"ship";
pub(in crate::way_pages) const CHANGE: &[u8] = b"change";
pub(in crate::way_pages) const SHIP_PATH: &[u8] = b".temper/ways/ship.toml";
pub(in crate::way_pages) const CHANGE_PATH: &[u8] = b".temper/ways/change.toml";
const REVIEWER: &[u8] = b".temper/charters/reviewer.md";
const SHIP_OFFER: &[u8] = b"offer = [\"ship\"]\n";
const CHANGE_OFFER: &[u8] = b"offer = [\"change\"]\n";
pub(in crate::way_pages) const BUILD_WORDS: &[u8] = b"Write the change.\n";
pub(in crate::way_pages) const REVIEW_WORDS: &[u8] = b"Review the change.\n";
const BAD_CHARTER: &[u8] = b"+++\nmodel = 'fast'\n+++\nWrite the change.\n";
const BAD_WAY_FAULT: &[u8] = b".temper/ways/ship.toml:1: unknown key `extra`";
const BAD_CHARTER_FAULT: &[u8] = b".temper/charters/implementer.md:2: unknown key `model`: a charter's file holds words alone; models, tools, wakes and budgets are settings";
const LONG_LINE_FAULT: &[u8] = b".temper/ways/ship.toml:1: `line` is 161 bytes; at most 160";
// One beyond the way-file line bound.
const LONG: usize = 161;
// Whole-file and report bounds.
const FAULT_WORD_BYTES: usize = 1024;
const FILE_BYTES: u32 = 65_536;
pub(in crate::way_pages) const FAULTS: usize = 16;

pub(in crate::way_pages) fn fixture(home: bool, files: Option<&[(&[u8], &[u8])]>) -> (forge::Domain, forge::Limits) {
    let limits = start::limits().forge;
    let env = Env { limits, now: Time::ZERO, wall: Wall::EPOCH };
    let config = forge::Config { namespace: b"copy-ways-test".as_slice().into(), writers: Box::default(), push: None };
    let forges = temper_limits_fixtures::start_forge::configured_forges();
    let mut domain = forge::Domain::new(&env.limits, SEED, config, &[], &forges, false).unwrap();
    domain.restore_begin(env.wall);
    let mut out = Queue::uncapped();
    if home {
        let repository = forge::Repository { project: PROJECT, ..project_charters::owned_repository(HOME.forge) };
        let record = forge::Stored::Repository(repository);
        forge::step(&mut domain, &env, forge::Event::Restore { record }, &mut out);
    }
    if let Some(files) = files {
        let temper_engine_domain_store::Record::Forge { row } = revision(files) else { panic!("a forge revision") };
        forge::step(&mut domain, &env, forge::Event::Restore { record: *row }, &mut out);
    }
    let offered = [b"implementer".as_slice(), b"reviewer"].map(|name| forge::CharterRoom {
        name: name.into(),
        bytes: Some(4096),
        parts: 8,
        wakes: forge::WakeRoom::UNBOUNDED,
    });
    domain.give_deployment_charters(forge::DeploymentCharters {
        offered: Box::new(offered),
        limit: 32,
        reviewer: None,
    });
    forge::step(&mut domain, &env, forge::Event::Restored { clock: RecoveryClock::Monotonic }, &mut out);
    (domain, env.limits)
}

pub(in crate::way_pages) fn facts() -> ProjectFacts {
    let config = jig_test_profile::start_values::core_config(SEED, PROJECT);
    ProjectFacts {
        role: Role::Owner,
        members: List::uncapped(),
        policy: config.seed_projects[0].policy.policy.clone(),
        templates: Box::default(),
        charters: List::uncapped(),
        models: List::uncapped(),
        offer: List::uncapped(),
        settings: jig_domain_core::reads::SettingsWindow { newest: 0, oldest: 0 },
        application_settings: List::uncapped(),
    }
}

pub(in crate::way_pages) fn charter_bases() -> [CharterBase; 2] {
    [(b"implementer".as_slice(), BUILD_WORDS), (b"reviewer", REVIEW_WORDS)].map(|(name, instructions)| CharterBase {
        name: name.into(),
        instructions: instructions.into(),
        parts: Box::default(),
    })
}

pub(in crate::way_pages) fn stock_change() -> &'static [u8] {
    for way in method::stock_ways() {
        if way.name == CHANGE {
            return way.text;
        }
    }
    panic!("change is one of the stock ways")
}

fn offer(name: &[u8]) -> Box<[Box<[u8]>]> {
    Box::new([name.into()])
}

fn ship_files<'a>(ship: &'a [u8], charter: &'a [u8]) -> [(&'a [u8], &'a [u8]); 4] {
    [(WAYS_TOML, SHIP_OFFER), (SHIP_PATH, ship), (IMPLEMENTER, charter), (REVIEWER, REVIEW_WORDS)]
}

fn with_reviewer_producing(good: &[u8]) -> Box<[u8]> {
    let implementer = b"agent = \"implementer\"";
    let executor = bytes::find(good, implementer).expect("stock change names the implementer");
    let (before, after) = good.split_at_checked(executor).expect("the executor is in the stock way");
    let after = after.strip_prefix(implementer).expect("the named executor starts at its match");
    bytes::concat(&[before, b"agent = \"reviewer\"", after])
}

pub(in crate::way_pages) fn long_way(good: &[u8]) -> Box<[u8]> {
    let headline = bytes::find(good, b"\n").expect("stock change has a headline").saturating_add(1);
    let tail = good.get(headline..).expect("stock begins with the headline");
    let line = bytes::find(tail, b"\n").expect("stock change has a line").saturating_add(1);
    bytes::concat(&[b"line = '", &[b'x'; LONG], b"'\n", &good[..headline], &tail[line..]])
}

pub(in crate::way_pages) fn boxed_files(files: &[(&[u8], &[u8])]) -> Box<[forge::DotTemperFile]> {
    let mut submitted = List::uncapped();
    for &(path, bytes) in files {
        if path != WAYS_TOML {
            submitted.push(forge::DotTemperFile { path: path.into(), bytes: bytes.into() }).unwrap();
        }
    }
    submitted.into_boxed()
}

fn fault_words(verdict: &method::Verdict) -> Box<[Box<[u8]>]> {
    let mut faults = List::uncapped();
    for fault in &verdict.faults {
        let mut size = Writer::measure(FAULT_WORD_BYTES);
        fault.write(&mut size).unwrap();
        let mut words = Writer::new(size.written());
        fault.write(&mut words).unwrap();
        faults.push(words.finish()).unwrap();
    }
    faults.into_boxed()
}

fn offered_from_checked_tree(
    files: &[(&[u8], &[u8])],
    own_path: &[u8],
    verdict: &method::Verdict,
    facts: &ProjectFacts,
) -> Option<ways::Path> {
    for fault in &verdict.faults {
        if fault.path.as_ref() == own_path {
            return None;
        }
    }
    let (landed, _) = fixture(true, Some(files));
    let published = project_ways::document(facts, &landed, PROJECT, Kind::Person);
    published.offered.first().expect("the checked way reads").path.clone()
}

#[test]
fn a_copy_batch_and_landing_judge_the_same_tree() {
    let good = stock_change();
    let bad = bytes::concat(&[b"extra = true\n", good]);
    // Replace the stock line, leaving the rest of the same landing way intact.
    let long = long_way(good);
    let good_copy = ship_files(good, BUILD_WORDS);
    let bad_way = ship_files(&bad, BUILD_WORDS);
    let reviewer_only = with_reviewer_producing(good);
    let bad_charter = ship_files(&reviewer_only, BAD_CHARTER);
    let [catalogue, way, _, reviewer] = bad_charter;
    let without_bad_charter = [catalogue, way, reviewer];
    let both_faults = ship_files(&bad, BAD_CHARTER);
    let long_line = ship_files(&long, BUILD_WORDS);
    let stock = [(WAYS_TOML, CHANGE_OFFER)];
    let stock_composed =
        [(WAYS_TOML, CHANGE_OFFER), (CHANGE_PATH, good), (IMPLEMENTER, BUILD_WORDS), (REVIEWER, REVIEW_WORDS)];

    let rows = [
        (SHIP, SHIP_PATH, &[][..], &good_copy[..], &good_copy[..], &[][..], true, &[][..], None),
        (SHIP, SHIP_PATH, &[][..], &bad_way[..], &bad_way[..], &[BAD_WAY_FAULT][..], false, &[][..], None),
        // A charter fault puts the retained tree on stock at start, so compare without the unused charter.
        (
            SHIP,
            SHIP_PATH,
            &[][..],
            &bad_charter[..],
            &bad_charter[..],
            &[BAD_CHARTER_FAULT][..],
            true,
            &[][..],
            Some(&without_bad_charter[..]),
        ),
        (
            SHIP,
            SHIP_PATH,
            &[][..],
            &both_faults[..],
            &both_faults[..],
            &[BAD_CHARTER_FAULT, BAD_WAY_FAULT][..],
            false,
            &[][..],
            None,
        ),
        (SHIP, SHIP_PATH, &[][..], &long_line[..], &long_line[..], &[LONG_LINE_FAULT][..], false, &[][..], None),
        (SHIP, SHIP_PATH, &long_line[..], &long_line[..], &long_line[..], &[][..], true, &[][..], None),
        (
            CHANGE,
            CHANGE_PATH,
            &[][..],
            &stock[..],
            &stock_composed[..],
            &[][..],
            true,
            &[IMPLEMENTER, REVIEWER, CHANGE_PATH][..],
            None,
        ),
    ];
    let facts = facts();
    for (name, own_path, base, read, whole, expected, path, additions, path_tree) in rows {
        let (forge, limits) = fixture(true, Some(base));
        let inputs = project_ways::inputs(&facts, &forge, PROJECT, Kind::Person, &[], None, None);
        let prepared = prepare(&forge, PROJECT, Reading::from_files(read)).unwrap();
        let composed = prepared.compose(&charter_bases());
        let copy = draw(&forge, &limits, composed, &inputs, &facts);
        let batch = WaysBatchRead { project: PROJECT, offer: offer(name), default: None, files: boxed_files(read) };
        let prepared = batch::prepare(&forge, batch).unwrap();
        let composed = prepared.compose(&charter_bases());
        let batch = batch::draw(&forge, composed, &inputs, &facts);
        let check =
            forge::judge_tree(&forge, HOME, &Reading::from_files(whole), &limits, Some(&Reading::from_files(base)));
        let [row] = copy.ways.as_ref() else { panic!("the copy draws the one offered way: {copy:?}") };
        let mut reported = List::uncapped();
        for fault in copy.faults.iter().chain(&row.faults) {
            reported.push(fault.clone()).unwrap();
        }
        assert_eq!(reported.len(), u32::try_from(expected.len()).expect("bounded faults"), "copy: {copy:?}");
        for (fault, want) in reported.as_slice().iter().zip(expected) {
            assert_eq!(fault.as_ref(), *want);
        }
        assert_eq!(fault_words(&check).as_ref(), reported.as_slice());
        let publishable = if let Some(path_tree) = path_tree {
            let (restored, _) = fixture(true, Some(whole));
            let forge::InForce::Stock(stock) = restored.temper_in_force(PROJECT) else {
                panic!("a retained tree with a charter fault runs on stock");
            };
            assert_eq!(&[stock.words.as_ref()], expected);
            path_tree
        } else {
            whole
        };
        assert_eq!(row.path, offered_from_checked_tree(publishable, own_path, &check, &facts));
        assert_eq!(
            (&copy.ways, &copy.faults, copy.past, &copy.exits),
            (&batch.ways, &batch.faults, batch.past, &batch.exits)
        );
        assert_eq!((row.name.as_ref(), row.path.is_some(), copy.read, copy.past, check.more), (name, path, true, 0, 0));
        assert_eq!(copy.composed.len(), additions.len());
        for (path, want) in copy.composed.iter().zip(additions) {
            assert_eq!(path.as_ref(), *want);
        }
    }
}

fn draw_copy(forge: &forge::Domain, limits: &forge::Limits, tree: Reading) -> CopyWays {
    let facts = facts();
    let inputs = project_ways::inputs(&facts, forge, PROJECT, Kind::Person, &[], None, None);
    let prepared = prepare(forge, PROJECT, tree).unwrap();
    draw(forge, limits, prepared.compose(&charter_bases()), &inputs, &facts)
}

#[test]
fn a_bad_catalogue_has_faults_and_no_rows_or_composition() {
    let (forge, limits) = fixture(true, Some(&[]));
    let tree = Reading::from_files(&[(WAYS_TOML, b"offer = ['change']\ndefault = 'unknown'\n")]);
    let answer = draw_copy(&forge, &limits, tree);
    assert!(!answer.read);
    assert!(answer.ways.is_empty());
    assert!(answer.composed.is_empty());
    let last = answer.faults.last().expect("a bad catalogue gives faults");
    assert_eq!(last.as_ref(), b".temper/ways.toml:2: `default` names `unknown`, which `offer` doesn't");
}

#[test]
fn an_absent_catalogue_draws_stock_without_restoring_home_files() {
    let base = ship_files(stock_change(), BUILD_WORDS);
    let (forge, limits) = fixture(true, Some(&base));
    let mut tree = Reading::new(HEAD, FILE_BYTES, method::Workflows::Forgejo);
    tree.take(&Err(Error::Missing)).unwrap();
    let answer = draw_copy(&forge, &limits, tree);
    let stock = [b"land".as_slice(), CHANGE, b"goal", b"milestone"];
    assert_eq!((answer.commit, answer.read, answer.ways.len()), (HEAD, true, stock.len()));
    for (row, name) in answer.ways.iter().zip(stock) {
        assert_eq!(row.name.as_ref(), name);
        assert!(row.path.is_some());
    }
    assert!(answer.composed.is_empty() && answer.faults.is_empty());
}

#[test]
fn a_removed_nonstock_way_is_not_overlaid_from_home() {
    let base = ship_files(stock_change(), BUILD_WORDS);
    let (forge, limits) = fixture(true, Some(&base));
    let answer = draw_copy(&forge, &limits, Reading::from_files(&[(WAYS_TOML, SHIP_OFFER)]));
    assert_eq!(
        answer.faults.as_ref(),
        &[Box::from(b".temper/ways.toml:1: `offer` names `ship`, and `.temper/ways/ship.toml` is missing".as_slice())]
    );
    assert!(answer.ways[0].path.is_none());
}

#[test]
fn the_sixteenth_fault_keeps_later_ways_from_drawing() {
    // Start at ten so each unknown key has two digits.
    const FIRST: usize = 10;
    let key = b"extra";
    let value = b" = true\n";
    let stock = stock_change();
    let bound = key.len().saturating_add(2).saturating_add(value.len());
    let size = stock.len().saturating_add(FAULTS.saturating_mul(bound));
    let mut bad = Writer::new(size);
    for index in FIRST..FIRST.saturating_add(FAULTS) {
        bad.put(key).unwrap();
        bad.put(Decimal::of(u64::try_from(index).unwrap()).as_bytes()).unwrap();
        bad.put(value).unwrap();
    }
    bad.put(stock).unwrap();
    let bad = bad.finish();
    let long = long_way(stock_change());
    let (forge, limits) = fixture(true, Some(&[]));
    let files = [
        (WAYS_TOML, b"offer = ['ship', 'change']\n".as_slice()),
        (CHANGE_PATH, &bad),
        (SHIP_PATH, &long),
        (IMPLEMENTER, BUILD_WORDS),
        (REVIEWER, REVIEW_WORDS),
    ];
    let answer = draw_copy(&forge, &limits, Reading::from_files(&files));
    let [ship, change] = answer.ways.as_ref() else { panic!("the reported and omitted rows remain offered") };
    assert_eq!((change.faults.len(), answer.past, answer.omitted.as_ref()), (FAULTS, 1, offer(SHIP).as_ref()));
    assert!(answer.faults.is_empty() && ship.faults.is_empty() && ship.path.is_none());
}

#[test]
fn a_copy_requires_its_homes_last_good_revision() {
    for (home, words) in [
        (false, b".temper/: this project has no home repository".as_slice()),
        (true, b".temper/: the home's tree isn't read yet"),
    ] {
        let (forge, _) = fixture(home, None);
        let refusal = prepare(&forge, PROJECT, Reading::from_files(&[])).unwrap_err();
        assert_eq!(refusal.as_ref(), words);
    }
}

fn answer_file(tree: &mut Reading, path: &[u8], body: &[u8]) {
    tree.take(&Ok(Answer::File { head: HEAD, path: path.into(), bytes: body.into(), truncated: false })).unwrap();
}

fn directory(tree: &mut Reading, path: &[u8], entries: &[(&[u8], EntryKind)], truncated: bool) {
    let mut listed = List::uncapped();
    for &(name, kind) in entries {
        listed.push(Entry { name: name.into(), kind }).unwrap();
    }
    tree.take(&Ok(Answer::Directory { head: HEAD, path: path.into(), entries: listed.into_boxed(), truncated }))
        .unwrap();
}

#[test]
fn stock_additions_keep_hooks_and_ci_workflow_judgements() {
    let mut tree = Reading::new(HEAD, FILE_BYTES, method::Workflows::Forgejo);
    directory(
        &mut tree,
        b".temper",
        &[(b"ci.toml", EntryKind::File), (b"hooks", EntryKind::Directory), (b"ways.toml", EntryKind::File)],
        false,
    );
    directory(&mut tree, b".temper/hooks", &[(b"config.toml", EntryKind::File), (b"deliver", EntryKind::File)], false);
    answer_file(
        &mut tree,
        method::CI_TOML,
        b"format = 1\n[[gates]]\nname = 'gate'\nworkflow = 'gate.yml'\nblocking = true\n",
    );
    answer_file(&mut tree, b".temper/hooks/config.toml", b"[pre-merg]\n");
    answer_file(&mut tree, WAYS_TOML, CHANGE_OFFER);
    directory(&mut tree, b".forgejo/workflows", &[(b"other.yml", EntryKind::File)], false);
    let (forge, limits) = fixture(true, Some(&[]));
    let answer = draw_copy(&forge, &limits, tree);
    assert_eq!(
        answer.faults.as_ref(),
        &[
            Box::from(
                b".temper/ci.toml:2: `workflow` names `gate.yml`, and .forgejo/workflows/gate.yml is missing"
                    .as_slice()
            ),
            Box::from(b".temper/hooks/config.toml:1: unknown table `pre-merg`".as_slice()),
        ]
    );
    assert_eq!(answer.commit, HEAD);
    assert!(answer.ways[0].path.is_some() && !answer.composed.is_empty());
}

#[test]
fn composition_does_not_replace_listed_links_or_cut_files() {
    let (forge, limits) = fixture(true, Some(&[]));
    for (kind, words) in [
        (EntryKind::Link, b".temper/ways/change.toml: a symbolic link; temper reads a regular file here".as_slice()),
        (EntryKind::File, b".temper/ways/change.toml: past what temper reads, 65,536 bytes"),
    ] {
        let mut tree = Reading::new(HEAD, FILE_BYTES, method::Workflows::Forgejo);
        directory(&mut tree, b".temper", &[(b"ways.toml", EntryKind::File), (b"ways", EntryKind::Directory)], false);
        directory(&mut tree, b".temper/ways", &[(b"change.toml", kind)], false);
        answer_file(&mut tree, WAYS_TOML, CHANGE_OFFER);
        if kind == EntryKind::File {
            tree.take(&Ok(Answer::File {
                head: HEAD,
                path: CHANGE_PATH.into(),
                bytes: Box::default(),
                truncated: true,
            }))
            .unwrap();
        }
        let answer = draw_copy(&forge, &limits, tree);
        let [row] = answer.ways.as_ref() else { panic!("the malformed way is still offered") };
        assert_eq!(row.faults.as_ref(), &[Box::from(words)]);
        assert!(row.path.is_none() && answer.composed.is_empty());
    }
}

const CHAT: u64 = 52;
const LAND: &[u8] = b"land";
const LAND_PATH: &[u8] = b".temper/ways/land.toml";
const LAND_AT_ONCE: &[u8] = b"headline = 'Land it'\nstart = 'accept'\ntakes = ['diff']\n[tasks.accept]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\nbudget = 1.05\ngates = []\nlanding = { ci = false, up_to_date = false }\n";
const CHANGE_LINE: &[u8] = b"Describe a change. One agent writes it, another reviews it, and temper lands it.";
const SHIP_LINE: &[u8] = b"Ship a checked patch.";
const MISSING_WAYS: &[u8] = b"chat 52's copy offers no way missing; its ways: land, ship, change";

/// One offered way as `read_ways` shows it: its name, whether it has a path, and its faults.
type SeenRow = (&'static [u8], bool, &'static [&'static [u8]]);

/// What a reader of a saved copy's ways sees.
enum Sees {
    /// The view drew the way: its line, and whether the project's own way of that name has the same path.
    Way { line: &'static [u8], current: bool },
    /// The view's one line of words.
    NotDrawn(&'static [u8]),
    /// The read of the copy's judgement: each offered way, whether it has a path, and its faults.
    Rows(&'static [SeenRow]),
}

enum Asked {
    View(&'static [u8]),
    ReadWays,
}

fn ship_with(line: &[u8]) -> Box<[u8]> {
    bytes::concat(&[b"line = '", line, b"'\n", LAND_AT_ONCE])
}

#[test]
fn a_saved_copys_ways_are_read_the_same_through_a_view_and_through_read_ways() {
    let long = [b'x'; LONG];
    let ship = ship_with(SHIP_LINE);
    let broken = ship_with(&long);
    let home = [(WAYS_TOML, b"offer = ['land']".as_slice()), (LAND_PATH, LAND_AT_ONCE)];
    let added = [
        (WAYS_TOML, b"offer = ['land', 'ship', 'change']".as_slice()),
        (SHIP_PATH, ship.as_ref()),
        (LAND_PATH, LAND_AT_ONCE),
    ];
    let faulty = [(WAYS_TOML, b"offer = ['ship']".as_slice()), (SHIP_PATH, broken.as_ref())];
    let rows = [
        (&added[..], Asked::View(SHIP), Sees::Way { line: SHIP_LINE, current: false }),
        (&added[..], Asked::View(LAND), Sees::Way { line: b"", current: true }),
        (&added[..], Asked::View(CHANGE), Sees::Way { line: CHANGE_LINE, current: false }),
        (&added[..], Asked::View(b"missing"), Sees::NotDrawn(MISSING_WAYS)),
        (&added[..], Asked::ReadWays, Sees::Rows(&[(LAND, true, &[]), (SHIP, true, &[]), (CHANGE, true, &[])])),
        (&faulty[..], Asked::View(SHIP), Sees::NotDrawn(LONG_LINE_FAULT)),
        (&faulty[..], Asked::ReadWays, Sees::Rows(&[(SHIP, false, &[LONG_LINE_FAULT])])),
    ];
    let facts = facts();
    for (saved, asked, sees) in rows {
        let (forge, limits) = fixture(true, Some(&home));
        let copy = draw_copy(&forge, &limits, Reading::from_files(saved));
        match (asked, sees) {
            (Asked::View(name), sees) => {
                let reader = Reader { party: 1, kind: Kind::Person };
                let ask = Ask { project: PROJECT, task: CHAT, asker: Asker::View { name: name.into(), reader } };
                match (view(&forge, &ask, Kind::Person, name, &copy, &facts), sees) {
                    (ways::View::Way(way), Sees::Way { line, current }) => {
                        assert_eq!((way.name.as_ref(), way.line.as_ref(), way.current), (name, line, current));
                    }
                    (ways::View::NotDrawn(words), Sees::NotDrawn(expected)) => assert_eq!(words.as_ref(), expected),
                    (drawn, wanted) => panic!("{name:?}: the view drew {drawn:?}, not {:?}", sees_kind(&wanted)),
                }
            }
            (Asked::ReadWays, Sees::Rows(rows)) => {
                assert_eq!(copy.ways.len(), rows.len(), "{:?}", copy.ways);
                if let [land, ship, _] = copy.ways.as_ref() {
                    assert_eq!(ship.path, land.path, "both ways land the handed patch on the same path");
                }
                for (row, &(name, drawn, faults)) in copy.ways.iter().zip(rows) {
                    assert_eq!((row.name.as_ref(), row.path.is_some()), (name, drawn));
                    assert_eq!(row.faults.len(), faults.len());
                    for (fault, expected) in row.faults.iter().zip(faults) {
                        assert_eq!(fault.as_ref(), *expected);
                    }
                }
            }
            (Asked::ReadWays, sees) => panic!("read_ways reads rows, not {:?}", sees_kind(&sees)),
        }
    }
}

fn sees_kind(sees: &Sees) -> &'static str {
    match sees {
        Sees::Way { .. } => "a way",
        Sees::NotDrawn(_) => "words",
        Sees::Rows(_) => "rows",
    }
}
