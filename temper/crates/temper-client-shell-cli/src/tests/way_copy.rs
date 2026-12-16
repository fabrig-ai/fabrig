use super::fixtures::{
    Frame,
    charter::{Case, Charter, NAME as IMPLEMENTER, NUMBER as IMPLEMENTER_NUMBER, Overlay, Part},
};
use jig_client_protocol_wire as w;
use skein_forge::api::{Answer, Entry, EntryKind, Read};
use skein_io::kernel::Exit;
use temper_engine_domain_forge_vocabulary::settings::Bounds;
use temper_protocol_temper_dir::{CharterRoom, DeploymentCharters, Home, Reading, Verdict, Workflows};
use temper_protocol_ways::{STOCK_LAND, gallery, read_ways_toml};

const CHANGE: &[u8] = b"change";
const WAY: &[u8] = b".temper/ways/change.toml";
const OFFERS: &[u8] = b".temper/ways.toml";
const BUILD: &[u8] = b".temper/charters/implementer.md";
const REVIEW: &[u8] = b".temper/charters/reviewer.md";
const DESIGN: &[u8] = b".temper/charters/goal.md";
const REVIEWER: &[u8] = b"reviewer";
const GOAL: &[u8] = b"goal";
const MILESTONE: &[u8] = b"milestone";
const LAND: &[u8] = b".temper/ways/land.toml";
const MILESTONE_PATH: &[u8] = b".temper/ways/milestone.toml";
const SECOND_OPINION: &[u8] = b"second-opinion";
const DATA_SAFETY: &[u8] = b".temper/charters/data-safety-reviewer.md";
const REVIEWER_NUMBER: u32 = IMPLEMENTER_NUMBER + 1;
const GOAL_NUMBER: u32 = REVIEWER_NUMBER + 1;
const COPY: &[&[u8]] = &[b"way", b"copy", CHANGE];
const BUILD_WORDS: &[u8] = b"Build it.\n";
const REVIEW_WORDS: &[u8] = b"Review it.\n\n## part, on: result\nRead the result.\n";
const GOAL_WORDS: &[u8] = b"Design the milestone.\n";

fn implementer() -> Charter {
    Charter {
        name: Some(IMPLEMENTER),
        instructions: b"Build it.\n\nUse the box.",
        parts: &[],
        overlay: Some(Overlay { instructions: b"Use the box.", parts: &[] }),
    }
}

fn reviewer() -> Charter {
    const PARTS: &[Part] = &[Part { on: 1 << 8, words: b"Read the result." }];
    Charter { name: Some(REVIEWER), instructions: b"Review it.", parts: PARTS, overlay: None }
}

fn deployment() -> Case {
    Case::new(implementer()).with_charter(reviewer()).with_charter(Charter {
        name: Some(GOAL),
        instructions: GOAL_WORDS.trim_ascii_end(),
        parts: &[],
        overlay: None,
    })
}

fn copy(words: &[&[u8]], case: Case) -> Frame {
    let mut frame = Frame::act(words);
    frame.charter = Some(case);
    frame.answer_sign_in_then_me();
    assert!(frame.act_attempts.is_empty(), "way copy sends no act");
    let case = frame.charter.as_ref().expect("the checkout");
    assert_eq!(frame.read_requests(), case.asked.len(), "way copy sends no other reads");
    frame
}

#[test]
fn copies_each_built_way_and_its_charters_into_an_empty_checkout() {
    const BUILD_FILE: (&[u8], &[u8], u32) = (BUILD, BUILD_WORDS, IMPLEMENTER_NUMBER);
    const REVIEW_FILE: (&[u8], &[u8], u32) = (REVIEW, REVIEW_WORDS, REVIEWER_NUMBER);
    const GOAL_FILE: (&[u8], &[u8], u32) = (DESIGN, GOAL_WORDS, GOAL_NUMBER);
    for (name, stock, own, landing, offer) in [
        (b"land".as_slice(), [].as_slice(), [].as_slice(), [].as_slice(), b"offer = [\"land\"]\n".as_slice()),
        (CHANGE, [BUILD_FILE, REVIEW_FILE].as_slice(), &[], &[], b"offer = [\"change\"]\n"),
        (GOAL, &[GOAL_FILE, BUILD_FILE], &[], &[(LAND, STOCK_LAND.text)], b"offer = [\"land\", \"goal\"]\n"),
        (MILESTONE, &[GOAL_FILE, BUILD_FILE], &[], &[(LAND, STOCK_LAND.text)], b"offer = [\"land\", \"milestone\"]\n"),
        (SECOND_OPINION, &[BUILD_FILE, REVIEW_FILE], &[DATA_SAFETY], &[], b"offer = [\"second-opinion\"]\n"),
        (b"hotfix", &[BUILD_FILE], &[], &[], b"offer = [\"hotfix\"]\n"),
        (b"careful-newcomer", &[BUILD_FILE, REVIEW_FILE], &[], &[], b"offer = [\"careful-newcomer\"]\n"),
    ] {
        let way = [b".temper/ways/", name, b".toml"].concat();
        let entry = gallery().iter().find(|entry| entry.name == name).expect("a built way");
        let mut files = vec![(way.as_slice(), entry.files[0].text)];
        files.extend_from_slice(landing);
        for &path in own {
            let charter = entry.files.iter().find(|file| file.path == path).expect("the gallery charter");
            files.push((path, charter.text));
        }
        files.extend(stock.iter().map(|&(path, words, _)| (path, words)));
        files.push((OFFERS, offer));
        let frame = copy(&[b"way", b"copy", name], deployment());
        assert_eq!(frame.exit(), Some(Exit::Code(0)), "{}", String::from_utf8_lossy(frame.stderr()));
        let case = frame.charter.as_ref().expect("the checkout");
        assert_eq!(case.published, files.iter().map(|&(path, _)| path).collect::<Vec<_>>());
        assert_eq!(case.tree.len(), files.len());
        let mut printed = Vec::new();
        for (path, bytes) in files {
            assert_eq!(case.tree[path], bytes, "{}", String::from_utf8_lossy(path));
            printed.extend_from_slice(path);
            printed.extend_from_slice(format!(" ({} bytes)\n", bytes.len()).as_bytes());
        }
        printed.extend_from_slice(b"The project switches to its own ways when .temper/ways.toml lands.\n");
        assert_eq!(frame.stdout(), printed);
        assert_eq!(case.asked.len(), 2 * stock.len());
        assert_eq!(charter_reads(case), stock.iter().map(|&(_, _, number)| number).collect::<Vec<_>>());
        assert_eq!(
            judge(case),
            Verdict { method: true, ci: false, faults: Box::default(), more: 0, warnings: Box::new([]) }
        );
    }
}

#[test]
fn appends_an_offer_without_changing_the_surrounding_bytes() {
    const INTO: &[u8] = b"checkout";
    let inputs: &[(&[u8], &[u8])] = &[
        (b"offer = [\"milestone\"]\n", b"offer = [\"milestone\", \"change\"]\n"),
        (
            b"# keep\r\n\"offer\" = [ 'milestone' , ] # keep this ] too\r\n[default]\r\nmilestone = 'milestone'",
            b"# keep\r\n\"offer\" = [ 'milestone', \"change\" , ] # keep this ] too\r\n[default]\r\nmilestone = 'milestone'",
        ),
    ];
    let path = [INTO, b"/", OFFERS].concat();
    for (before, after) in inputs {
        let mut case = deployment();
        case.seed_file(&path, before);
        let frame = copy(&[b"way", b"copy", CHANGE, b"--into", INTO], case);
        let case = frame.charter.as_ref().expect("the checkout");
        assert_eq!(frame.exit(), Some(Exit::Code(0)), "{}", String::from_utf8_lossy(frame.stderr()));
        let bytes = &case.tree[path.as_slice()];
        assert_eq!(bytes, after);
        let config = read_ways_toml(bytes).expect("both offers read back");
        assert_eq!(config.offer.as_ref(), [Box::from(b"milestone".as_slice()), Box::from(CHANGE)]);
    }
}

#[test]
fn appends_land_before_milestone_beside_change() {
    let mut case = deployment();
    let change = gallery().iter().find(|entry| entry.name == CHANGE).expect("stock change");
    case.seed_file(WAY, change.files[0].text);
    case.seed_file(OFFERS, b"# keep\r\noffer = [ 'change' , ] # keep\r\ndefault = 'change'\r\n");
    let frame = copy(&[b"way", b"copy", MILESTONE], case);
    assert_eq!(frame.exit(), Some(Exit::Code(0)), "{}", String::from_utf8_lossy(frame.stderr()));
    let case = frame.charter.as_ref().expect("the checkout");
    assert_eq!(
        case.tree[OFFERS],
        b"# keep\r\noffer = [ 'change', \"land\", \"milestone\" , ] # keep\r\ndefault = 'change'\r\n"
    );
    assert_eq!(case.tree[LAND], STOCK_LAND.text);
    assert_eq!(case.published, [MILESTONE_PATH, LAND, DESIGN, BUILD, OFFERS]);
}

#[test]
fn an_offered_landing_exit_needs_no_new_land_file() {
    for (name, path, before, after) in [
        (b"land".as_slice(), LAND, b"offer = ['land']\n".as_slice(), b"offer = ['land', \"milestone\"]\n".as_slice()),
        (b"ship", b".temper/ways/ship.toml", b"offer = ['ship']\n", b"offer = ['ship', \"milestone\"]\n"),
    ] {
        let mut case = deployment();
        let words = [b"# Our ", name, b"\n", STOCK_LAND.text].concat();
        case.seed_file(path, &words);
        case.seed_file(OFFERS, before);
        let frame = copy(&[b"way", b"copy", MILESTONE], case);
        assert_eq!(frame.exit(), Some(Exit::Code(0)), "{}", String::from_utf8_lossy(frame.stderr()));
        let case = frame.charter.as_ref().expect("the checkout");
        assert_eq!(case.tree[OFFERS], after);
        assert_eq!(case.tree[path], words);
        assert_eq!(case.published, [MILESTONE_PATH, DESIGN, BUILD, OFFERS]);
    }
}

#[test]
fn offers_an_existing_unoffered_land_file_without_rewriting_it() {
    let mut case = deployment();
    let words = [b"# Our landing\n".as_slice(), STOCK_LAND.text].concat();
    case.seed_file(LAND, &words);
    let frame = copy(&[b"way", b"copy", MILESTONE], case);
    assert_eq!(frame.exit(), Some(Exit::Code(0)), "{}", String::from_utf8_lossy(frame.stderr()));
    let case = frame.charter.as_ref().expect("the checkout");
    assert_eq!(case.tree[OFFERS], b"offer = [\"land\", \"milestone\"]\n");
    assert_eq!(case.tree[LAND], words);
    assert_eq!(case.published, [MILESTONE_PATH, DESIGN, BUILD, OFFERS]);
}

#[test]
fn inserts_land_before_a_delegate_that_is_already_named() {
    let mut case = deployment();
    case.seed_file(OFFERS, b"offer = [ 'milestone' ] # keep\n");
    let frame = copy(&[b"way", b"copy", MILESTONE], case);
    assert_eq!(frame.exit(), Some(Exit::Code(0)), "{}", String::from_utf8_lossy(frame.stderr()));
    let case = frame.charter.as_ref().expect("the checkout");
    assert_eq!(case.tree[OFFERS], b"offer = [\"land\",  'milestone' ] # keep\n");
    assert_eq!(case.published, [MILESTONE_PATH, LAND, DESIGN, BUILD, OFFERS]);
}

#[test]
fn keeps_a_charter_file_already_in_the_checkout() {
    const OUR_WORDS: &[u8] = b"Build it our way.\n";
    let mut case = deployment();
    case.seed_file(BUILD, OUR_WORDS);
    let frame = copy(COPY, case);
    assert_eq!(frame.exit(), Some(Exit::Code(0)));
    let case = frame.charter.as_ref().expect("the checkout");
    assert_eq!(case.tree[BUILD], OUR_WORDS);
    assert_eq!(case.published, [WAY, REVIEW, OFFERS]);
    assert_eq!(charter_reads(case), [REVIEWER_NUMBER]);
}

#[test]
fn keeps_a_gallery_charter_file_already_in_the_checkout() {
    const OUR_WORDS: &[u8] = b"+++\nformat = 1\nsettings = \"reviewer\"\n+++\nOur review.\n";
    let mut case = deployment();
    case.seed_file(DATA_SAFETY, OUR_WORDS);
    let frame = copy(&[b"way", b"copy", SECOND_OPINION], case);
    assert_eq!(frame.exit(), Some(Exit::Code(0)));
    let case = frame.charter.as_ref().expect("the checkout");
    assert_eq!(case.tree[DATA_SAFETY], OUR_WORDS);
    assert_eq!(case.published, [b".temper/ways/second-opinion.toml".as_slice(), BUILD, REVIEW, OFFERS]);
    assert_eq!(charter_reads(case), [IMPLEMENTER_NUMBER, REVIEWER_NUMBER]);
}

#[test]
fn names_only_the_built_ways_when_an_unknown_name_is_refused() {
    const AVAILABLE: &str = "land, change, goal, milestone, second-opinion, hotfix, careful-newcomer";
    for name in ["hand-it-over", "pair", "owner-approved-milestone", "night-batch", "one-landing-milestone"] {
        let why = format!("temper ctl: the gallery has no way named {name}; its ways: {AVAILABLE}\n");
        refused_from_gallery(name.as_bytes(), why.as_bytes());
    }
}

#[test]
fn names_the_kind_when_an_entry_is_not_a_way() {
    for (name, why) in [
        (b"docs-fast-lane".as_slice(), b"temper ctl: docs-fast-lane is a default of ways.toml, not a way; temper help way-gallery shows its files\n".as_slice()),
        (b"sensitive-paths", b"temper ctl: sensitive-paths is a default of ways.toml, not a way; temper help way-gallery shows its files\n"),
        (b"standing-triage", b"temper ctl: standing-triage is a standing role's grant, not a way; temper help way-gallery shows its files\n"),
    ] {
        refused_from_gallery(name, why);
    }
}

#[test]
fn refuses_to_write_over_a_way_already_there() {
    let mut case = deployment();
    case.seed_file(WAY, b"The project's own way.\n");
    refused(COPY, case, b"temper ctl: .temper/ways/change.toml exists; way copy never writes over a way's file\n");
}

#[test]
fn refuses_to_rewrite_an_offer_it_cannot_append_to() {
    let mut case = deployment();
    case.seed_file(OFFERS, b"offer = [\n  \"milestone\",\n]\n");
    refused(
        COPY,
        case,
        b"temper ctl: .temper/ways.toml: cannot append to offer in place; write this line instead:\noffer = [\"milestone\", \"change\"]\n",
    );
}

#[test]
fn refuses_unwritable_words_before_writing_any_file() {
    let case = Case::new(implementer())
        .with_charter(Charter { instructions: b"Use the result.\n## part, on: first", ..reviewer() });
    refused(COPY, case, b"temper ctl: charter 3:2: instructions: a line begins `## part, on:`\n");
}

fn refused_from_gallery(name: &[u8], why: &[u8]) {
    let frame = refused(&[b"way", b"copy", name], deployment(), why);
    let case = frame.charter.as_ref().expect("the checkout");
    assert!(!case.destination_opened);
    assert_eq!(frame.requests(), 0);
}

fn refused(words: &[&[u8]], case: Case, why: &[u8]) -> Frame {
    let before = case.tree.clone();
    let directories = case.directories().clone();
    let frame = copy(words, case);
    assert_eq!(frame.exit(), Some(Exit::Code(1)));
    assert_eq!(frame.stderr(), why, "{}", String::from_utf8_lossy(frame.stderr()));
    assert_eq!(frame.stdout(), b"");
    let case = frame.charter.as_ref().expect("the checkout");
    assert_eq!(case.published, [] as [Vec<u8>; 0]);
    assert_eq!(case.tree, before);
    assert_eq!(*case.directories(), directories);
    frame
}

fn charter_reads(case: &Case) -> Vec<u32> {
    let mut numbers = Vec::new();
    for read in &case.asked {
        if let w::Read::Setting(setting) = read {
            let w::Setting::Charter(key) = &setting.setting else { panic!("not a charter read") };
            numbers.push(key.number);
        } else {
            assert_eq!(*read, w::Read::Settings);
        }
    }
    numbers
}

fn judge(case: &Case) -> Verdict {
    const HEAD: [u8; 32] = [0x53; 32];
    const FILE_BYTES: u32 = 65_536; // temper/docs/design/protocol/temper-dir.md, 3.
    const CHARTER_FILES: u32 = 3;
    const BOUNDS: Bounds = Bounds {
        role_budget: 10_000,
        landing_members: 4,
        rerun_processes: 2,
        repositories: 6,
        landing_gates: 8,
        tiers: 4,
        ignored_paths: 4,
        landing_rules: 4,
        gates: 2,
        roles: 3,
        segments: 6,
        segment_bytes: 32,
        follows: 4,
        dependencies: 4,
        follow_paths: 4,
        name_bytes: 64,
    };
    let mut reading = Reading::new(HEAD, FILE_BYTES, Workflows::Forgejo);
    while let Some(request) = reading.next() {
        let Read::File { head, path, max_bytes } = request else { panic!("not a file read") };
        let result = if let Some(bytes) = case.tree.get(path.as_ref()) {
            assert!(bytes.len() <= max_bytes as usize);
            Ok(Answer::File { head, path, bytes: bytes.as_slice().into(), truncated: false })
        } else if case.directories().contains(path.as_ref()) {
            let mut entries = Vec::new();
            for (paths, kind) in [
                (case.directories().iter().collect::<Vec<_>>(), EntryKind::Directory),
                (case.tree.keys().collect(), EntryKind::File),
            ] {
                for child in paths {
                    if let Some(slash) = child.iter().rposition(|byte| *byte == b'/')
                        && &child[..slash] == path.as_ref()
                    {
                        entries.push(Entry { name: child[slash + 1..].into(), kind });
                    }
                }
            }
            Ok(Answer::Directory { head, path, entries: entries.into_boxed_slice(), truncated: false })
        } else {
            Err(skein_forge::api::Error::Missing)
        };
        reading.take(&result).expect("checkout answer");
    }
    let offered = [IMPLEMENTER, REVIEWER, GOAL, b"pair"].map(|name| CharterRoom {
        name: name.into(),
        bytes: Some(u64::from(FILE_BYTES)),
        parts: 4,
        wakes: temper_protocol_temper_dir::WakeRoom::UNBOUNDED,
    });
    reading.judge(
        Home::Here,
        &DeploymentCharters { reviewer: None, offered: Box::new(offered), limit: CHARTER_FILES },
        &BOUNDS,
        Some(&reading),
    )
}
