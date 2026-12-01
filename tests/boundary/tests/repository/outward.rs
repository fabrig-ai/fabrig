//! fabrig names nothing of whoever runs its development: no repository,
//! tool, machine or session of that lab (AGENTS.md, 1). The rule is absolute:
//! any name in a file the check reads fails it. The check reads git's tracked
//! files through the workspace snapshot, so `target/`, `.git/`
//! and other untracked build output are never listed. A symlink's text is its
//! target's path, as git stores it.
//!
//! The list, matching, left-out paths and verdict are tools/outward/design.md, 2–4.
//! Names live in tools/outward/names.txt, which both this test and the build-free
//! text check read. The list, this file and the fixture tests spell names.
//!
//! A file it cannot read is a failure, never a skip.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::ops::Range;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

use aho_corasick::{AhoCorasick, Match, PatternID};
use fabrig_boundary::{
    outward::{LIST, Name, Right, binary, left_out, parse, verdict},
    snapshot::{Snapshot, Stored},
};

use super::support;

const LIST_TEXT: &str = include_str!("../../../../tools/outward/names.txt");

fn entries() -> &'static [Name] {
    static ENTRIES: OnceLock<Vec<Name>> = OnceLock::new();
    ENTRIES.get_or_init(|| parse(LIST_TEXT).unwrap_or_else(|why| panic!("{why}")))
}

fn matcher() -> &'static Matcher<'static> {
    static MATCHER: OnceLock<Matcher<'static>> = OnceLock::new();
    MATCHER.get_or_init(|| Matcher::new(entries()))
}

/// One automaton over the names, with marks checked before choosing a match.
struct Matcher<'a> {
    entries: &'a [Name],
    candidates: AhoCorasick,
}

impl<'a> Matcher<'a> {
    fn new(entries: &'a [Name]) -> Self {
        let candidates = AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .build(entries.iter().map(|entry| &entry.text))
            .expect("the outward matcher builds");
        Self { entries, candidates }
    }

    fn ranges(&self, text: &[u8]) -> Vec<Range<usize>> {
        let mut result = Vec::new();
        let mut pending = BTreeMap::new();
        let mut consumed = 0;
        for hit in self.candidates.find_overlapping_iter(text) {
            // Hits arrive in end order. A later one cannot start before this frontier.
            let frontier = hit.end().saturating_sub(self.candidates.max_pattern_len());
            take_before(&mut pending, frontier, &mut consumed, &mut result);
            let start = hit.start();
            if start >= consumed
                && let Some(end) = self.marked_end(text, hit)
            {
                let best = pending.entry(start).or_insert((hit.pattern(), end));
                if hit.pattern() < best.0 {
                    *best = (hit.pattern(), end);
                }
            }
        }
        take_before(&mut pending, text.len(), &mut consumed, &mut result);
        result
    }

    fn marked_end(&self, text: &[u8], hit: Match) -> Option<usize> {
        let entry = &self.entries[hit.pattern().as_usize()];
        if entry.left && hit.start() > 0 && word(text[hit.start() - 1]) {
            return None;
        }
        let end = hit.end();
        match entry.right {
            Right::Any => Some(end),
            Right::Word => (!text.get(end).copied().is_some_and(word)).then_some(end),
            Right::Digits => {
                let digits = text[end..].iter().take_while(|byte| byte.is_ascii_digit()).count();
                (digits > 0).then_some(end + digits)
            }
        }
    }
}

fn take_before(
    pending: &mut BTreeMap<usize, (PatternID, usize)>,
    frontier: usize,
    consumed: &mut usize,
    result: &mut Vec<Range<usize>>,
) {
    while pending.first_key_value().is_some_and(|(&start, _)| start < frontier) {
        let (start, (_, end)) = pending.pop_first().expect("a pending hit");
        if start >= *consumed {
            result.push(start..end);
            *consumed = end;
        }
    }
}

fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The lab's names on `line`, left to right, never overlapping, each as the line spells it.
fn names(line: &[u8]) -> Vec<&[u8]> {
    matcher().ranges(line).into_iter().map(|range| &line[range]).collect()
}

/// Every name in a file's `text`: its line, from 1, and its text.
fn found(text: &[u8]) -> Vec<(usize, String)> {
    let mut previous = 0;
    let mut line = 1;
    matcher()
        .ranges(text)
        .into_iter()
        .map(|range| {
            line += text[previous..range.start].split(|&byte| byte == b'\n').count() - 1;
            previous = range.end;
            (line, String::from_utf8_lossy(&text[range]).into_owned())
        })
        .collect()
}

/// What the scan read: each text file's path and byte count, and the names of those that hold any.
struct Scan {
    read: Vec<String>,
    bytes: usize,
    found: BTreeMap<String, Vec<(usize, String)>>,
}

/// Read each listed path not left out. A symlink contributes its link text, and a binary file is skipped.
fn scan(snapshot: &Snapshot) -> Result<Scan, String> {
    let mut scan = Scan { read: Vec::new(), bytes: 0, found: BTreeMap::new() };
    for path in snapshot.paths() {
        if left_out(path) {
            continue;
        }
        let bytes = match snapshot.stored(Path::new(path)).map_err(|why| format!("{path}: {why}"))? {
            Stored::File(bytes) | Stored::Symlink(bytes) => bytes,
            Stored::Other => return Err(format!("{path}: neither a file nor a symlink")),
        };
        if binary(bytes) {
            continue;
        }
        scan.read.push(path.to_owned());
        scan.bytes += bytes.len();
        let names = found(bytes);
        if !names.is_empty() {
            scan.found.insert(path.to_owned(), names);
        }
    }
    Ok(scan)
}

#[test]
fn the_text_check_and_rust_give_one_verdict() {
    let scratch = skein_scratch::Scratch::new("outward-agreement");
    let root = scratch.path();
    git(root, &["init", "-q"]);
    let mut text = String::new();
    for entry in entries() {
        let name = std::str::from_utf8(&entry.text).expect("ASCII name");
        let suffix = match entry.right {
            Right::Digits => "123suffix",
            Right::Any | Right::Word => "",
        };
        writeln!(text, "({}{suffix})\r", name.to_ascii_uppercase()).expect("writing text");
        writeln!(text, "x{name}{suffix}!").expect("writing text with a left word neighbour");
        writeln!(text, "!{name}{suffix}_").expect("writing text with a right word neighbour");
    }
    text.push_str("fab and hel8\n");
    fs::write(root.join("names.md"), &text).expect("names of every entry kind");
    fs::write(root.join("binary"), [b"\0".as_slice(), text.as_bytes()].concat()).expect("a binary file");
    let plan = root.join("temper/docs/plan/example");
    fs::create_dir_all(&plan).expect("a plan directory");
    fs::write(plan.join("run.md"), &text).expect("a plan's names");
    fs::create_dir_all(root.join("tools/outward")).expect("the list's directory");
    fs::write(root.join(LIST), LIST_TEXT).expect("the list");
    std::os::unix::fs::symlink("/home/free/elsewhere", root.join("link")).expect("a target with a name");
    git(root, &["add", "."]);
    let command = skein_scratch::paths::workspace().join("tools/outward/outward.py");
    let check =
        || Command::new("python3").args(["-I", "-B"]).arg(&command).current_dir(root).output().expect("the text check");
    let rust = scan(&Snapshot::tracked(root).expect("the scratch paths")).expect("scanning the scratch repository");
    let failure = verdict(&rust.found).expect_err("the names must fail");
    let python = check();
    assert_eq!(python.status.code(), Some(1), "{}", String::from_utf8_lossy(&python.stderr));
    assert_eq!(String::from_utf8(python.stdout).expect("UTF-8 verdict"), failure);
    assert_eq!(python.stderr.as_slice(), b"");

    fs::write(root.join("names.md"), "Product prose\n").expect("taking the names out");
    fs::remove_file(root.join("link")).expect("taking out the symlink's name");
    std::os::unix::fs::symlink("product/elsewhere", root.join("link")).expect("a product target");
    let clean = scan(&Snapshot::tracked(root).expect("the scratch paths")).expect("scanning clean text");
    assert_eq!(verdict(&clean.found), Ok(()));
    let python = check();
    assert_eq!(python.status.code(), Some(0), "{}", String::from_utf8_lossy(&python.stderr));
    assert_eq!(python.stdout.as_slice(), b"");
    assert_eq!(python.stderr.as_slice(), b"");
}

#[test]
fn no_file_names_the_lab() {
    let scan = scan(support::snapshot()).unwrap_or_else(|why| panic!("the workspace's files: {why}"));
    for prefix in ["skein/", "smith/", "jig/", "temper/", "hearth/", "tools/", "tests/"] {
        assert!(scan.read.iter().any(|path| path.starts_with(prefix)), "the check reads {prefix}");
    }
    assert!(scan.read.iter().any(|path| path == "AGENTS.md"), "the check reads AGENTS.md");
    eprintln!("Read {} text files ({} bytes).", scan.read.len(), scan.bytes);
    eprintln!("Found {} names in {} files.", scan.found.values().map(Vec::len).sum::<usize>(), scan.found.len());
    if let Err(why) = verdict(&scan.found) {
        panic!("{why}");
    }
}

#[test]
fn each_name_of_the_lab_is_found() {
    for (line, expected) in [
        ("xFABRIG-ai/AGENTS!", vec!["FABRIG-ai/AGENTS"]),
        ("The agents repository's fab/cpu.py", vec!["agents repository", "fab"]),
        ("agents repo; AGENTS REPOS; agents repositories", vec!["agents repo", "AGENTS REPOS", "agents repositories"]),
        ("FAB_HOME=x heavy --gate", vec!["FAB_HOME", "heavy --"]),
        ("heavy cargo, HeAvY EnV", vec!["heavy cargo", "HeAvY EnV"]),
        (r#"["heavy", 'heavy']"#, vec!["\"heavy\"", "'heavy'"]),
        ("hel8, hetzner12 and debian-16gb-hel1-1", vec!["hel8", "hetzner12", "debian-16gb"]),
        ("HETZNER1234suffix status.fabrig.ai", vec!["HETZNER1234", "status.fabrig.ai"]),
        ("~/src/fabrig/x ~/src/rust/tmp/x /home/free/x", vec!["~/src/fabrig/", "~/src/rust/tmp/", "/home/free/"]),
        ("fabrig/qa fabrig/dogfood fabrig/debt", vec!["fabrig/qa", "fabrig/dogfood", "fabrig/debt"]),
        (
            "agents/loop agents/status agents/creds agents/ops",
            vec!["agents/loop", "agents/status", "agents/creds", "agents/ops"],
        ),
        ("(fab) fab's /fab/ éfabé", vec!["fab", "fab", "fab", "fab"]),
    ] {
        let expected: Vec<&[u8]> = expected.iter().map(|name| name.as_bytes()).collect();
        assert_eq!(names(line.as_bytes()), expected, "{line}");
        assert_eq!(
            found(line.as_bytes()),
            expected.iter().map(|name| (1, String::from_utf8_lossy(name).into_owned())).collect::<Vec<_>>(),
            "{line}"
        );
    }
    assert_eq!(found(b"one\nfab two\r\nhel8"), [(2, "fab".to_owned()), (3, "hel8".to_owned())]);
}

#[test]
fn names_on_a_line_never_overlap() {
    for (line, expected) in
        [("/home/free/src/rust/tmp/x", "/home/free/"), ("~/src/fabrig/qa", "~/src/fabrig/"), ("bin/fab", "fab")]
    {
        assert_eq!(names(line.as_bytes()), [expected.as_bytes()], "{line}");
    }
}

#[test]
fn priority_is_leftmost_then_first_eligible_entry() {
    let entries = parse(concat!(
        "w w ab\n- - abc\n- - xy\n- - xyz\n- - long\n- - lo\n- - pqrs\n- - q\n",
        "- - 23tail\n- - tail\nw w dupe\n- d dupe\n- d job",
    ))
    .expect("a list with overlapping names");
    let matcher = Matcher::new(&entries);
    for (line, expected) in [
        ("xabc ab", vec![(1, 4), (5, 7)]),
        ("abc", vec![(0, 3)]),
        ("xyz", vec![(0, 2)]),
        ("long", vec![(0, 4)]),
        ("pqrs", vec![(0, 4)]),
        ("job123tail", vec![(0, 6), (6, 10)]),
        ("jobtail", vec![(3, 7)]),
        ("xdupe91", vec![(1, 7)]),
    ] {
        let ranges = matcher.ranges(line.as_bytes());
        assert_eq!(ranges.into_iter().map(|range| (range.start, range.end)).collect::<Vec<_>>(), expected, "{line}");
    }
}

#[test]
fn names_in_raw_strings_and_comments_are_found() {
    let source = b"let s = r#\"fab\"#;\n/* HEL8 */\n// FaB\n";
    assert_eq!(found(source), [(1, "fab".to_owned()), (2, "HEL8".to_owned()), (3, "FaB".to_owned())]);
}

#[test]
fn invalid_utf8_is_scanned_as_bytes() {
    let scratch = skein_scratch::Scratch::new("outward-invalid-utf8");
    fs::write(scratch.path().join("source"), b"\xfffab\xfe").expect("writing a non-UTF-8 file");
    let snapshot = Snapshot::walked(scratch.path()).expect("the scratch paths");
    let scan = scan(&snapshot).expect("scanning a non-UTF-8 file");
    assert_eq!(scan.read, ["source"]);
    assert_eq!(scan.bytes, 5);
    assert_eq!(scan.found, BTreeMap::from([("source".to_owned(), vec![(1, "fab".to_owned())])]));
}

#[test]
fn product_words_pass() {
    for line in [
        "tool-heavy",
        "the director task",
        "/home/<user>/",
        "fabric",
        "fabrig",
        "prefab",
        "a heavy test",
        "a heavy environment",
        "heavy cargoes",
        "spawned agents report their errors",
        "the agent's repository",
        "smith/benchmarks/agents/codex",
        "hetzner",
        "hel80",
        "/home/freebsd/",
        "~/src/fabrig",
        "_fab fab_ 1fab fab2",
        "agents repository_",
        "heavy  cargo",
        "fabrig-ai/agents_report",
    ] {
        assert!(names(line.as_bytes()).is_empty(), "{line}");
    }
}

#[test]
fn the_prefilter_agrees_with_a_naive_search() {
    let mut texts = vec![Vec::new()];
    for (index, entry) in entries().iter().enumerate() {
        let mixed: Vec<u8> = entry
            .text
            .iter()
            .enumerate()
            .map(|(place, byte)| if place % 2 == 0 { byte.to_ascii_uppercase() } else { *byte })
            .collect();
        for name in [&entry.text, &entry.text.to_ascii_uppercase(), &mixed] {
            // Alone, at either edge, and between word and non-word neighbours.
            for (before, after) in [
                (b"".as_slice(), b"".as_slice()),
                (b"", b"x"),
                (b"", b"!"),
                (b"x", b"x"),
                (b"!", b"!"),
                (b"x", b""),
                (b"!", b""),
            ] {
                texts.push([before, name, after].concat());
            }
        }
        texts.push(entry.text[..entry.text.len() - 1].to_vec());
        let mut changed = entry.text.clone();
        *changed.last_mut().expect("a nonempty name") ^= 1;
        texts.push(changed);
        let other = &entries()[(index + 1) % entries().len()].text;
        texts.push([&entry.text[..entry.text.len() / 2], &other[other.len() / 2..]].concat());
    }
    for line in [
        "tool-heavy",
        "the director task",
        "/home/<user>/",
        "fabric",
        "fabrig",
        "prefab",
        "a heavy test",
        "a heavy environment",
        "heavy cargoes",
        "spawned agents report their errors",
        "the agent's repository",
        "smith/benchmarks/agents/codex",
        "hetzner",
        "hel80",
        "/home/freebsd/",
        "~/src/fabrig",
        "_fab fab_ 1fab fab2",
        "agents repository_",
        "heavy  cargo",
        "fabrig-ai/agents_report",
    ] {
        texts.push(line.as_bytes().to_vec());
    }
    let mut outcomes = [false; 2];
    for text in texts {
        let expected = entries()
            .iter()
            .any(|entry| text.windows(entry.text.len()).any(|part| part.eq_ignore_ascii_case(&entry.text)));
        outcomes[usize::from(expected)] = true;
        assert_eq!(matcher().candidates.is_match(&text), expected, "{:?}", String::from_utf8_lossy(&text));
    }
    assert_eq!(outcomes, [true, true], "the reference holds and refuses texts");
}

#[test]
fn a_symlinks_target_is_read_as_its_text() {
    let scratch = skein_scratch::Scratch::new("outward-symlink");
    git(scratch.path(), &["init", "-q"]);
    std::os::unix::fs::symlink("/home/free/elsewhere", scratch.path().join("link")).expect("creating the symlink");
    git(scratch.path(), &["add", "link"]);
    let snapshot = Snapshot::tracked(scratch.path()).expect("the scratch paths");
    let scan = scan(&snapshot).expect("reading the symlink's text");
    assert_eq!(scan.found, BTreeMap::from([("link".to_owned(), vec![(1, "/home/free/".to_owned())])]));
}

#[test]
fn a_tracked_symlink_is_read_after_retargeting() {
    let scratch = skein_scratch::Scratch::new("outward-retargeted-symlink");
    let root = scratch.path();
    git(root, &["init", "-q"]);
    let link = root.join("link");
    std::os::unix::fs::symlink("fab", &link).expect("the staged target");
    git(root, &["add", "link"]);
    fs::remove_file(&link).expect("removing the staged link");
    std::os::unix::fs::symlink("hel8", &link).expect("the new target");
    let snapshot = Snapshot::tracked(root).expect("the scratch paths");
    let scan = scan(&snapshot).expect("reading the new link text");
    assert_eq!(scan.found, BTreeMap::from([("link".to_owned(), vec![(1, "hel8".to_owned())])]));
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git").arg("-C").arg(root).args(args).output().expect("running git");
    assert!(output.status.success(), "git {args:?}: {}: {}", output.status, String::from_utf8_lossy(&output.stderr));
}
