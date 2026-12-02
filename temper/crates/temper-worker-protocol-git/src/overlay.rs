//! Overlay a write job's files with Git objects, without a work tree or index
//! (temper/docs/design/domain/worker/jobs.md, 2).
use alloc::boxed::Box;
use skein_lib::{List, Map, Writer, bytes};
use temper_worker_domain_checkout::{git, write};

use crate::invocation::{self, Command, hex, words};
use crate::sequence::{self, Next};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    Hash { objects: List<Box<[u8]>> },
    List { dir: Dir, tree: Box<[u8]>, plan: Box<Plan> },
    Make { dir: Dir, entries: Box<[u8]>, plan: Box<Plan> },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Root,
    Temper,
    Ways,
    Charters,
}

impl Dir {
    const fn slot(self) -> usize {
        match self {
            Self::Root => 0,
            Self::Temper => 1,
            Self::Ways => 2,
            Self::Charters => 3,
        }
    }

    const fn entry(self) -> Option<(Self, &'static [u8])> {
        match self {
            Self::Root => None,
            Self::Temper => Some((Self::Root, b".temper")),
            Self::Ways => Some((Self::Temper, b"ways")),
            Self::Charters => Some((Self::Temper, b"charters")),
        }
    }

    const fn path(self) -> &'static [u8] {
        match self {
            Self::Root => b"",
            Self::Temper => b".temper",
            Self::Ways => b".temper/ways",
            Self::Charters => b".temper/charters",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Plan {
    listings: [Option<Box<[u8]>>; 4],
    edits: List<Edit>,
}

impl Plan {
    #[must_use]
    pub fn new(files_and_directories: u32) -> Self {
        Self { listings: [None, None, None, None], edits: List::with_capacity(files_and_directories) }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Edit {
    dir: Dir,
    name: Box<[u8]>,
    object: Box<[u8]>,
    mode: &'static [u8],
}

const TREE: &[u8] = b"040000 tree ";
const REGULAR: &[u8] = b"100644 blob ";
const EXECUTABLE: &[u8] = b"100755 blob ";

impl Step {
    pub(crate) const fn word(&self) -> &'static [u8] {
        match self {
            Self::Hash { .. } => b"hash-object",
            Self::List { .. } => b"ls-tree",
            Self::Make { .. } => b"mktree",
        }
    }

    pub(crate) const fn delimiter(&self) -> u8 {
        match self {
            Self::List { .. } => 0,
            Self::Hash { .. } | Self::Make { .. } => b'\n',
        }
    }

    pub(crate) const fn has_input(&self) -> bool {
        match self {
            Self::Hash { .. } | Self::Make { .. } => true,
            Self::List { .. } => false,
        }
    }

    pub(crate) fn arguments(&self, out: &mut List<Box<[u8]>>) {
        match self {
            Self::Hash { .. } => words(out, &[b"hash-object", b"-w", b"--no-filters", b"--stdin"]),
            Self::List { tree, .. } => words(out, &[b"ls-tree", b"-z", b"--full-tree", tree, b"--"]),
            Self::Make { .. } => words(out, &[b"mktree", b"--missing", b"-z"]),
        }
    }

    pub(crate) fn input(&self, op: &git::Op) -> Box<[u8]> {
        let git::Op::WriteFiles { request, .. } = op else { unreachable!("an overlay operation") };
        match self {
            Self::Hash { objects } => {
                request.files.get(skein_lib::usize_of(objects.len())).expect("one hash per file").text.clone()
            }
            Self::Make { entries, .. } => entries.clone(),
            Self::List { .. } => Box::new([]),
        }
    }
}

pub(crate) fn first(request: &write::Request) -> Command {
    let count = u32::try_from(request.files.len()).expect("admitted file count");
    Command::Overlay(Step::Hash { objects: List::with_capacity(count) })
}

pub(crate) fn after(op: &git::Op, step: &Step, code: u8, stdout: &[u8], tail: &[u8], cut: u64) -> Next {
    let git::Op::WriteFiles { tip, request, .. } = op else { unreachable!("an overlay operation") };
    if code == 0 {
        let next = match step {
            Step::Hash { objects } => hashed(*tip, request, objects, stdout),
            Step::List { dir, plan, .. } => {
                let mut plan = plan.clone();
                *listing(&mut plan, *dir) = Some(stdout.into());
                read(*tip, plan)
            }
            Step::Make { dir, plan, .. } => made(*tip, *dir, plan, stdout),
        };
        if let Some(next) = next {
            return next;
        }
    }
    sequence::failed(git::Fault::Broken, tail, cut)
}

fn hashed(tip: git::Commit, request: &write::Request, objects: &List<Box<[u8]>>, stdout: &[u8]) -> Option<Next> {
    let mut objects = objects.clone();
    objects.push(object(stdout)?.into()).expect("one hash per file");
    if skein_lib::usize_of(objects.len()) != request.files.len() {
        return Some(run(Step::Hash { objects }));
    }
    let mut plan = Plan::new(objects.len().checked_add(3).expect("bounded files and three directories"));
    for (file, object) in request.files.iter().zip(objects.into_boxed()) {
        let (dir, name) = write::split(&file.path).expect("admitted write path");
        let dir = match dir {
            write::Directory::Temper => Dir::Temper,
            write::Directory::Ways => Dir::Ways,
            write::Directory::Charters => Dir::Charters,
        };
        plan.edits.push(Edit { dir, name: name.into(), object, mode: REGULAR }).expect("one edit per file");
    }
    read(tip, Box::new(plan))
}

fn read(tip: git::Commit, mut plan: Box<Plan>) -> Option<Next> {
    for dir in [Dir::Root, Dir::Temper, Dir::Ways, Dir::Charters] {
        if listing(&mut plan, dir).is_some() || !needed(&plan, dir) {
            continue;
        }
        let Some((parent, name)) = dir.entry() else {
            return Some(run(Step::List { dir, tree: hex(tip), plan }));
        };
        let parent = listing(&mut plan, parent).as_deref().expect("parents are listed before children");
        if let Some(header) = find_entry(parent, name).ok()? {
            let Some(tree) = header.strip_prefix(TREE) else {
                let why = bytes::concat(&[dir.path(), b": not a directory"]);
                return Some(sequence::failed(git::Fault::Refused, &why, 0));
            };
            invocation::object(tree)?;
            return Some(run(Step::List { dir, tree: tree.into(), plan }));
        }
        *listing(&mut plan, dir) = Some(Box::new([]));
    }
    rebuild(plan)
}

fn needed(plan: &Plan, dir: Dir) -> bool {
    if dir == Dir::Root || dir == Dir::Temper {
        return true;
    }
    for edit in &plan.edits {
        if edit.dir == dir {
            return true;
        }
    }
    false
}

fn rebuild(mut plan: Box<Plan>) -> Option<Next> {
    for dir in [Dir::Ways, Dir::Charters, Dir::Temper, Dir::Root] {
        let Some(original) = listing(&mut plan, dir).take() else { continue };
        if let Change::Changed(entries) = patch(&original, &plan.edits, dir)? {
            return Some(run(Step::Make { dir, entries, plan }));
        }
    }
    Some(Next::End(git::Done::Unchanged))
}

fn made(tip: git::Commit, dir: Dir, plan: &Plan, stdout: &[u8]) -> Option<Next> {
    let object = object(stdout)?;
    if let Some((dir, name)) = dir.entry() {
        let mut plan = Box::new(plan.clone());
        plan.edits
            .push(Edit { dir, name: name.into(), object: object.into(), mode: TREE })
            .expect("one edit per directory");
        rebuild(plan)
    } else {
        Some(Next::Run(Command::CommitTree { tree: invocation::object(object)?, parent: tip, merging: None }))
    }
}

fn listing(plan: &mut Plan, dir: Dir) -> &mut Option<Box<[u8]>> {
    plan.listings.get_mut(dir.slot()).expect("a slot for each method directory")
}

struct Malformed;

fn find_entry<'a>(mut listing: &'a [u8], wanted: &[u8]) -> Result<Option<&'a [u8]>, Malformed> {
    for _ in 0..listing.len() {
        if listing.is_empty() {
            break;
        }
        let (row, rest) = next_row(listing).ok_or(Malformed)?;
        let (header, name) = header_name(row).ok_or(Malformed)?;
        if name == wanted {
            return Ok(Some(header));
        }
        listing = rest;
    }
    Ok(None)
}

enum Change {
    Changed(Box<[u8]>),
    Unchanged,
}

struct Replacement {
    object: Box<[u8]>,
    mode: &'static [u8],
    same: bool,
}

/// The two passes over the listing measure and then copy its untouched rows.
/// `mktree` sorts those rows and the replacement rows into tree order.
fn patch(original: &[u8], edits: &List<Edit>, dir: Dir) -> Option<Change> {
    let mut replacements = Map::with_capacity(edits.len());
    for edit in edits {
        if edit.dir == dir {
            replacements
                .insert(edit.name.clone(), Replacement { object: edit.object.clone(), mode: edit.mode, same: false })
                .ok()?;
        }
    }
    if replacements.is_empty() {
        return Some(Change::Unchanged);
    }
    let mut room = original.len();
    let mut rest = original;
    for _ in 0..original.len() {
        if rest.is_empty() {
            break;
        }
        let (row, next) = next_row(rest)?;
        let (header, name) = header_name(row)?;
        if let Some(replacement) = replacements.get_mut(name) {
            if replacement.mode == REGULAR && header.starts_with(EXECUTABLE) {
                replacement.mode = EXECUTABLE;
            }
            replacement.same = header.strip_prefix(replacement.mode) == Some(&replacement.object);
            room = room.checked_sub(row.len())?;
        }
        rest = next;
    }
    let mut changed = false;
    for (name, replacement) in &replacements {
        changed |= !replacement.same;
        for part in [replacement.mode, &replacement.object, b"\t", name, b"\0"] {
            room = room.checked_add(part.len())?;
        }
    }
    if !changed {
        return Some(Change::Unchanged);
    }
    let mut output = Writer::new(room);
    let mut rest = original;
    for _ in 0..original.len() {
        if rest.is_empty() {
            break;
        }
        let (row, next) = next_row(rest)?;
        let (_, name) = header_name(row)?;
        if !replacements.contains_key(name) {
            output.put(row).ok()?;
        }
        rest = next;
    }
    for (name, replacement) in &replacements {
        for part in [replacement.mode, &replacement.object, b"\t", name, b"\0"] {
            output.put(part).ok()?;
        }
    }
    Some(Change::Changed(output.finish()))
}

fn next_row(listing: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = bytes::find(listing, b"\0")?.checked_add(1)?;
    listing.split_at_checked(end)
}

fn header_name(row: &[u8]) -> Option<(&[u8], &[u8])> {
    let tab = bytes::find(row, b"\t")?;
    Some((row.get(..tab)?, row.get(tab.checked_add(1)?..)?.strip_suffix(b"\0")?))
}

fn object(stdout: &[u8]) -> Option<&[u8]> {
    let object = stdout.strip_suffix(b"\n")?;
    invocation::object(object)?;
    Some(object)
}

fn run(step: Step) -> Next {
    Next::Run(Command::Overlay(step))
}
