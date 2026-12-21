//! Drive neutral contents calls against the repository and commits raw callers use.

use skein_forge::api::{
    Answer, Bound, BranchCreation, CommitMessage, Entry, EntryKind, Error, Excess, File, Op, Read, TreeEntryKind, Write,
};
use skein_forge::measure::{ENTRY_BYTES, FILE_BYTES, STRING_BYTES, TREE_ENTRY_BYTES};
use skein_lib::{Wall, bytes, bytes::copy_of, usize_of};

use super::{ADDRESS, FACE};
use crate::api as raw;
use crate::commit_bytes;
use crate::neutral::{Bounds, Face};
use crate::tests::{ENGINE, FIRST, Harness, LIMITS, MAIN, PERSON, STRANGER, calm, files, names, setup};

const TOPIC: &[u8] = b"work";
const DEPLOY_A: &[u8] = b"deploy/a";
const DEPLOY_B: &[u8] = b"deploy/b";

fn face(rows: u32, answer_bytes: u32) -> Face {
    Face { bounds: Bounds { rows, answer_bytes, ..FACE.bounds }, ..FACE }
}

fn read(h: &mut Harness, face: &Face, op: Read) -> Result<Answer, Error> {
    h.call_neutral(face, ADDRESS, PERSON, Op::Read(op))
}

fn write(h: &mut Harness, user: u64, op: Write) -> Result<Answer, Error> {
    h.call_neutral(&FACE, ADDRESS, user, Op::Write(op))
}

fn create(branch: &[u8], commit: u64) -> Write {
    Write::CreateBranch { branch: copy_of(branch), commit: commit_bytes(commit) }
}

fn delete(branch: &[u8]) -> Write {
    Write::DeleteBranch { branch: copy_of(branch) }
}

fn with_tree(tree: &[(&[u8], &[u8])]) -> Harness {
    Harness::with(calm(), raw::Setup { tree: files(tree), ..setup() })
}

fn bytes_limit(limit: u32, size: u64) -> Error {
    Error::TooLarge(Excess::at_least(Bound::AnswerBytes, u64::from(limit), size))
}

#[test]
fn neutral_branch_writes_keep_raw_effects_and_errors() {
    let mut h = Harness::new(calm());
    let next = h.commit(FIRST, &[(b"README", b"revised")]);
    assert_eq!(write(&mut h, ENGINE, create(TOPIC, next)), Err(Error::Missing), "commit still local");
    h.push(ENGINE, b"upload", next).unwrap();
    assert_eq!(write(&mut h, PERSON, create(TOPIC, next)), Err(Error::Forbidden));
    assert_eq!(write(&mut h, ENGINE, create(TOPIC, next)), Ok(Answer::Branch(BranchCreation::Created)));
    assert_eq!(write(&mut h, ENGINE, create(TOPIC, FIRST)), Ok(Answer::Branch(BranchCreation::Exists)));
    let branch = Read::Branch { branch: copy_of(TOPIC) };
    assert_eq!(read(&mut h, &FACE, branch.clone()), Ok(Answer::Commit(commit_bytes(next))));
    assert_eq!(h.branch(TOPIC), Some(next));
    let raw::Answer::Created(pull) = h.open(TOPIC).expect("open a pull") else { panic!("expected a pull") };
    assert_eq!(write(&mut h, ENGINE, delete(MAIN)), Err(Error::Protected));
    assert_eq!(write(&mut h, PERSON, delete(TOPIC)), Err(Error::Forbidden));
    assert_eq!(write(&mut h, ENGINE, delete(TOPIC)), Ok(Answer::Done));
    assert_eq!(h.branch(TOPIC), None);
    assert_eq!(h.pull(pull).state, raw::State::Closed);
    assert_eq!(read(&mut h, &FACE, branch), Err(Error::Missing));
    assert_eq!(write(&mut h, ENGINE, delete(TOPIC)), Err(Error::Missing));
}

#[test]
fn neutral_branch_prefix_charges_only_matching_names_not_rows() {
    let mut h = Harness::new(calm());
    for branch in [DEPLOY_A, DEPLOY_B, b"other"] {
        write(&mut h, ENGINE, create(branch, FIRST)).expect("seed a branch");
    }
    let width = u32::try_from(2 * STRING_BYTES + DEPLOY_A.len() + DEPLOY_B.len()).unwrap();
    let op = Read::Branches { prefix: copy_of(b"deploy/") };
    let single_row = 1;
    assert_eq!(read(&mut h, &face(single_row, width), op.clone()), Ok(Answer::Branches(names(&[DEPLOY_A, DEPLOY_B]))));
    assert_eq!(read(&mut h, &face(single_row, width - 1), op.clone()), Err(bytes_limit(width - 1, u64::from(width))));
    assert_eq!(h.call_neutral(&FACE, ADDRESS, STRANGER, Op::Read(op)), Err(Error::Forbidden));
    assert_eq!(read(&mut h, &FACE, Read::Branches { prefix: copy_of(b"absent/") }), Ok(Answer::Branches(Box::new([]))));
    assert_eq!(read(&mut h, &FACE, Read::Branches { prefix: Box::new([]) }), Err(Error::Empty));
    let oversized_prefix = bytes::zeroed(usize_of(LIMITS.name_bytes) + 1);
    assert_eq!(
        read(&mut h, &FACE, Read::Branches { prefix: oversized_prefix }),
        Err(Error::TooLarge(Excess::unnamed()))
    );
}

#[test]
fn neutral_ref_requires_the_entire_full_name() {
    const REF: &[u8] = b"refs/notes/plan";
    let mut h = Harness::new(calm());
    let next = h.commit(FIRST, &[(b"plan", b"next")]);
    h.ok(ENGINE, raw::Op::Git(raw::Git::PushRef { reference: copy_of(REF), commit: next, expected: None }));
    for (name, expected) in [
        (REF, Ok(Answer::Commit(commit_bytes(next)))),
        (b"refs/heads/main", Ok(Answer::Commit(commit_bytes(FIRST)))),
        (b"refs/notes/pla", Err(Error::Missing)),
        (MAIN, Err(Error::Empty)),
    ] {
        assert_eq!(read(&mut h, &FACE, Read::Ref { name: copy_of(name) }), expected, "{name:?}");
    }
}

fn opened() -> (Harness, u64, u64) {
    let mut h = with_tree(&[(b"a", b"old"), (b"b", b"old"), (b"c", b"old"), (b"d", b"old")]);
    let tip = h.commit(FIRST, &[(b"a", b"new"), (b"b", b"new"), (b"c", b"new"), (b"d", b"new")]);
    h.push(ENGINE, TOPIC, tip).unwrap();
    let raw::Answer::Created(number) = h.open(TOPIC).unwrap() else { panic!("opened pull") };
    (h, number, tip)
}

#[test]
fn neutral_pull_files_reject_an_old_head_even_after_skip() {
    let (mut h, number, old) = opened();
    let next = h.commit(old, &[(b"b", b"later")]);
    h.push(ENGINE, TOPIC, next).unwrap();
    let op = Read::PullFiles { number, head: commit_bytes(old), page: 1, skip: LIMITS.page_size, sides: false };
    assert_eq!(read(&mut h, &FACE, op), Err(Error::Stale));
}

#[test]
fn neutral_pull_files_skip_inside_each_raw_page_and_project_sides() {
    let (mut h, number, tip) = opened();
    let head = commit_bytes(tip);
    let paths = |path| -> Box<[File]> { Box::from([File { path: copy_of(path), before: None, after: None }]) };
    let whole = Box::from([File { path: copy_of(b"d"), before: Some(copy_of(b"old")), after: Some(copy_of(b"new")) }]);
    for (page, skip, sides, files, more) in [
        (1, 1, false, paths(b"b"), true),
        (1, LIMITS.page_size, true, Box::new([]), true),
        (2, 1, false, paths(b"d"), false),
        (2, 1, true, whole, false),
    ] {
        let op = Read::PullFiles { number, head, page, skip, sides };
        let expected = Answer::PullFiles { head, files, more, cut: false };
        assert_eq!(read(&mut h, &FACE, op), Ok(expected), "page {page}, skip {skip}, sides {sides}");
    }
}

#[test]
fn neutral_pull_files_cut_whole_rows_at_the_byte_bound() {
    let one_with_sides = u32::try_from(FILE_BYTES + b"c".len() + b"old".len() + b"new".len()).unwrap();
    let (mut h, number, tip) = opened();
    let head = commit_bytes(tip);
    let op = Read::PullFiles { number, head, page: 2, skip: 0, sides: true };
    let files = Box::from([File { path: copy_of(b"c"), before: Some(copy_of(b"old")), after: Some(copy_of(b"new")) }]);
    let expected = Answer::PullFiles { head, files, more: true, cut: true };
    assert_eq!(read(&mut h, &face(FACE.bounds.rows, one_with_sides), op.clone()), Ok(expected));
    let low = one_with_sides - 1;
    assert_eq!(read(&mut h, &face(FACE.bounds.rows, low), op), Err(bytes_limit(low, u64::from(one_with_sides))));
}

#[test]
fn neutral_compare_counts_the_whole_diff_before_clipping_paths() {
    let mut h = with_tree(&[(b"a", b"old"), (b"bb", b"old"), (b"c", b"old")]);
    let tip = h.commit(FIRST, &[(b"a", b"new"), (b"bb", b"new"), (b"c", b"new")]);
    h.push(ENGINE, TOPIC, tip).unwrap();
    let before = commit_bytes(FIRST);
    let after = commit_bytes(tip);
    let two_short_paths = u32::try_from(2 * (STRING_BYTES + b"a".len())).unwrap();
    for (face, paths) in [
        (FACE, names(&[b"a", b"bb", b"c"])),
        (face(2, FACE.bounds.answer_bytes), names(&[b"a", b"bb"])),
        (face(3, two_short_paths), names(&[b"a"])),
    ] {
        let answer = Answer::Compare { before, after, ahead: 1, behind: 0, changed: 3, files: paths, base: None };
        assert_eq!(read(&mut h, &face, Read::Compare { before, after }), Ok(answer));
    }
}

#[test]
fn neutral_file_bytes_respect_request_and_path_adjusted_caps() {
    const PATH: &[u8] = b"README";
    const CONTENT: &[u8] = b"abcdef";
    let whole = u32::try_from(CONTENT.len()).unwrap();
    let path_width = u32::try_from(PATH.len()).unwrap();
    let mut h = with_tree(&[(PATH, CONTENT)]);
    let head = commit_bytes(FIRST);
    for (max_bytes, answer_bytes, bytes, truncated) in [
        (whole, path_width + whole, CONTENT, false),
        (3, path_width + whole, b"abc", true),
        (whole, path_width + 2, b"ab", true),
        (whole, path_width, b"", true),
    ] {
        let path = copy_of(PATH);
        let op = Read::File { head, path: path.clone(), max_bytes };
        let answer = Answer::File { head, path, bytes: copy_of(bytes), truncated };
        assert_eq!(read(&mut h, &face(FACE.bounds.rows, answer_bytes), op), Ok(answer));
    }
    let op = Read::File { head, path: copy_of(PATH), max_bytes: whole };
    assert_eq!(
        read(&mut h, &face(FACE.bounds.rows, path_width - 1), op),
        Err(bytes_limit(path_width - 1, u64::from(path_width)))
    );
}

#[test]
fn neutral_directory_fits_only_whole_entries_after_its_path() {
    const PATH: &[u8] = b"dir";
    let first_entry = u32::try_from(ENTRY_BYTES + b"a".len()).unwrap();
    let whole = u32::try_from(3 * ENTRY_BYTES + b"a".len() + b"link".len() + b"nest".len()).unwrap();
    let path_width = u32::try_from(PATH.len()).unwrap();
    let mut h = with_tree(&[(b"dir/a", b"a"), (b"dir/link", b"a"), (b"dir/nest/z", b"z")]);
    crate::directory_link(&mut h.domain, FIRST, b"dir/link").unwrap();
    let head = commit_bytes(FIRST);
    let a = Entry { name: copy_of(b"a"), kind: EntryKind::File };
    let link = Entry { name: copy_of(b"link"), kind: EntryKind::Link };
    let nest = Entry { name: copy_of(b"nest"), kind: EntryKind::Directory };
    for (max_bytes, answer_bytes, entries, truncated) in [
        (whole, path_width + whole, Box::<[Entry]>::from([a.clone(), link, nest]), false),
        (first_entry, path_width + whole, Box::from([a.clone()]), true),
        (whole, path_width + first_entry, Box::from([a]), true),
        (whole, path_width + first_entry - 1, Box::new([]), true),
    ] {
        let path = copy_of(PATH);
        let op = Read::File { head, path: path.clone(), max_bytes };
        let answer = Answer::Directory { head, path, entries, truncated };
        assert_eq!(read(&mut h, &face(1, answer_bytes), op), Ok(answer));
    }
}

fn tree_fixture() -> Harness {
    with_tree(&[(b"dir/a", b"a"), (b"dir/b", b"b"), (b"dir/c", b"c")])
}

#[test]
fn neutral_tree_continues_the_subtree_at_its_own_id() {
    let mut h = tree_fixture();
    let root = read(&mut h, &FACE, Read::Tree { object: commit_bytes(FIRST), page: 1 }).unwrap();
    let Answer::Tree { entries, more: false } = root else { panic!("single root entry") };
    let [directory] = entries.as_ref() else { panic!("one root directory") };
    assert_eq!((&*directory.name, directory.kind, directory.mode), (b"dir".as_slice(), TreeEntryKind::Tree, 0o040_000));
    for (page, expected, next) in [(1, names(&[b"a", b"b"]), true), (2, names(&[b"c"]), true), (3, names(&[]), false)] {
        let op = Read::Tree { object: directory.object, page };
        let Answer::Tree { entries, more } = read(&mut h, &FACE, op).unwrap() else { panic!("subtree entries") };
        assert_eq!(entries.len(), expected.len(), "subtree's page {page}");
        for (entry, name) in entries.into_iter().zip(expected) {
            assert_eq!((entry.name, entry.kind, entry.mode), (name, TreeEntryKind::Blob, 0o100_644));
        }
        assert_eq!(more, next, "subtree's page {page}");
    }
}

#[test]
fn neutral_tree_signals_continuation_for_an_exactly_full_page() {
    let mut h = with_tree(&[(b"a", b"a"), (b"b", b"b")]);
    let object = commit_bytes(FIRST);
    for (page, count, next) in [(1, LIMITS.page_size, true), (2, 0, false)] {
        let Answer::Tree { entries, more } = read(&mut h, &FACE, Read::Tree { object, page }).unwrap() else {
            panic!("tree page")
        };
        assert_eq!(entries.len(), usize::try_from(count).unwrap());
        assert_eq!(more, next);
    }
}

#[test]
fn neutral_tree_refuses_a_page_that_cannot_fit_whole() {
    let width = u32::try_from(TREE_ENTRY_BYTES + b"dir".len()).unwrap();
    let mut h = tree_fixture();
    let op = Read::Tree { object: commit_bytes(FIRST), page: 1 };
    read(&mut h, &face(FACE.bounds.rows, width), op.clone()).expect("whole page at the bound");
    assert_eq!(read(&mut h, &face(FACE.bounds.rows, width - 1), op), Err(bytes_limit(width - 1, u64::from(width))));
}

#[test]
fn neutral_commit_snapshots_are_paged_once_in_their_own_order() {
    const SECONDS: u64 = 12;
    let mut h = Harness::new(calm());
    h.env.wall = Wall::from_nanos(SECONDS * 1_000_000_000);
    h.domain.read_clock(&h.env);
    let mut parent = FIRST;
    let [one, two, three, four] = [b"one".as_slice(), b"two", b"three", b"four"].map(|message| {
        let id = crate::commit(&mut h.domain, &h.env.limits, parent, files(&[(b"story", message)]), message)
            .unwrap()
            .unwrap();
        let parents = Box::from([commit_bytes(parent)]);
        parent = id;
        CommitMessage { id: commit_bytes(id), time: SECONDS, parents, message: copy_of(message) }
    });
    h.push(ENGINE, TOPIC, parent).unwrap();
    let before = commit_bytes(FIRST);
    let after = commit_bytes(parent);
    let root = CommitMessage { id: before, time: 0, parents: Box::new([]), message: Box::new([]) };
    for (op, expected, more) in [
        (Read::History { head: after, page: 1 }, Box::<[_]>::from([four.clone(), three.clone(), two.clone()]), true),
        (Read::History { head: after, page: 2 }, Box::from([one.clone(), root]), false),
        (Read::Commits { before, after, page: 1 }, Box::from([one, two, three]), true),
        (Read::Commits { before, after, page: 2 }, Box::from([four]), false),
        (Read::Commits { before, after, page: 3 }, Box::new([]), false),
    ] {
        assert_eq!(read(&mut h, &FACE, op), Ok(Answer::Commits { commits: expected, more }));
    }
}

#[test]
fn neutral_contents_do_not_alias_an_unfamiliar_commit() {
    let mut h = tree_fixture();
    let mut foreign = commit_bytes(FIRST);
    *foreign.last_mut().unwrap() = 1;
    for read_op in [Read::History { head: foreign, page: 1 }, Read::Tree { object: foreign, page: 1 }] {
        assert_eq!(read(&mut h, &FACE, read_op), Err(Error::Missing));
    }
    assert_eq!(
        write(&mut h, ENGINE, Write::CreateBranch { branch: copy_of(TOPIC), commit: foreign }),
        Err(Error::Missing)
    );
    assert_eq!(h.branch(TOPIC), None);

    let op = Read::Tree { object: commit_bytes(FIRST), page: 1 };
    let Answer::Tree { entries, .. } = read(&mut h, &FACE, op).unwrap() else { panic!("root tree") };
    let [directory] = entries.as_ref() else { panic!("one root directory") };
    let mut object = directory.object;
    *object.last_mut().unwrap() = 1;
    assert_eq!(read(&mut h, &FACE, Read::Tree { object, page: 1 }), Err(Error::Missing));
}
