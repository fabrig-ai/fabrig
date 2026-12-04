//! A bounded comparison of two trees (temper/docs/design/domain/forge/tree-walk.md, 3–4).

use alloc::boxed::Box;
use skein_forge::{
    api::{Answer, Commit, Error, Read, TreeEntry, TreeEntryKind},
    measure,
};
use skein_lib::{List, Map, Stack};
use temper_protocol_reaches::may_match_below;

const TEMPER: &[u8] = b".temper";

#[derive(Clone, Copy, Hash, Debug)]
pub(crate) struct Bounds {
    pub(crate) reads: u32,
    pub(crate) bytes: u64,
}

#[derive(Hash, Debug)]
pub(crate) enum Outcome {
    Walked(Walked),
    Failed,
}

#[derive(Hash, Debug)]
pub(crate) struct Walked {
    pub(crate) paths: Box<[Box<[u8]>]>,
    pub(crate) temper_whole: bool,
    pub(crate) whole: bool,
}

#[derive(Hash, Debug)]
pub(crate) struct Walk {
    state: State,
}

#[derive(Hash, Debug)]
enum State {
    Walking(Box<Work>),
    Done(Outcome),
}

impl Walk {
    pub(crate) fn new(left: Commit, right: Commit, patterns: Box<[Box<[u8]>]>, bounds: Bounds) -> Self {
        let cap = u32::try_from(bounds.bytes).unwrap_or(u32::MAX);
        let state = if bounds.reads == 0 {
            State::Done(Outcome::Walked(Walked { paths: Box::new([]), temper_whole: false, whole: false }))
        } else {
            State::Walking(Box::new(Work {
                remaining: bounds,
                patterns,
                temper_whole: true,
                patterns_whole: true,
                path: List::with_capacity(cap),
                paths: List::with_capacity(cap),
                frames: Stack::with_capacity(bounds.reads),
                folder: Folder::new(Some(left), Some(right), cap),
            }))
        };
        Self { state }
    }

    pub(crate) fn next(&mut self) -> Option<Read> {
        let State::Walking(work) = &mut self.state else {
            return None;
        };
        let read = work.folder.next()?;
        work.remaining.reads = work.remaining.reads.checked_sub(1).expect("an offered page fits the read budget");
        Some(read)
    }

    /// Admission was refused before the forge saw the page. Retry the
    /// offered read without spending another page of the walk's budget.
    pub(crate) fn refused_read(&self) -> Option<Read> {
        let State::Walking(work) = &self.state else { return None };
        let page = match work.folder.in_flight? {
            Side::Left => work.folder.left?,
            Side::Right => work.folder.right?,
        };
        Some(page.read())
    }

    /// The caller routes the answer to this walk's in-flight call: a tree
    /// answer does not carry its object or page back.
    pub(crate) fn answered(&mut self, result: Result<Answer, Error>) {
        let State::Walking(work) = &mut self.state else {
            return;
        };
        self.state = match work.answered(result) {
            Progress::Read => return,
            Progress::Finished => State::Done(Outcome::Walked(work.finish())),
            Progress::Failed => State::Done(Outcome::Failed),
        };
    }

    pub(crate) fn outcome(&self) -> Option<&Outcome> {
        match &self.state {
            State::Walking(_) => None,
            State::Done(outcome) => Some(outcome),
        }
    }
}

#[derive(Hash, Debug)]
struct Work {
    remaining: Bounds,
    patterns: Box<[Box<[u8]>]>,
    temper_whole: bool,
    patterns_whole: bool,
    path: List<u8>,
    paths: List<Box<[u8]>>,
    frames: Stack<Frame>,
    folder: Folder,
}

enum Progress {
    Read,
    Finished,
    Failed,
}

impl Work {
    fn answered(&mut self, result: Result<Answer, Error>) -> Progress {
        let Some(side) = self.folder.in_flight.take() else {
            return Progress::Failed;
        };
        let answer = match result {
            Ok(answer) => answer,
            Err(error) => {
                if let Error::TooLarge(_) = error {
                    return self.unread();
                }
                return Progress::Failed;
            }
        };
        let measured = measure::answer(&answer);
        let Answer::Tree { entries, more } = answer else {
            return Progress::Failed;
        };
        let room = match measured {
            Some(bytes) => self.remaining.bytes.checked_sub(bytes),
            None => None,
        };
        let Some(bytes) = room else {
            // No later folder spends bytes after exhaustion, but the complete
            // listings already in hand still give facts about their entries.
            self.remaining.reads = 0;
            return self.unread();
        };
        self.remaining.bytes = bytes;
        if !self.folder.record(side, entries, more) {
            return Progress::Failed;
        }
        if self.folder.pending() {
            return if self.remaining.reads == 0 { self.unread() } else { Progress::Read };
        }
        let entries = core::mem::replace(&mut self.folder.entries, Map::with_capacity(self.path.capacity()));
        self.frames.push(Frame { depth: self.path.len(), entries }).expect("each frame took a read");
        self.advance()
    }

    fn unread(&mut self) -> Progress {
        // Never compare a partial listing to another side: absence from a
        // partial listing is not evidence that a path was removed or added.
        self.mark_unknown();
        self.advance()
    }

    fn mark_unknown(&mut self) {
        let path = self.path.as_slice();
        if path.is_empty() || path == TEMPER || path.starts_with(b".temper/") {
            self.temper_whole = false;
        }
        if path.is_empty() || self.relevant(path) {
            self.patterns_whole = false;
        }
    }

    fn relevant(&self, path: &[u8]) -> bool {
        for pattern in &self.patterns {
            if may_match_below(pattern, path) {
                return true;
            }
        }
        false
    }

    fn advance(&mut self) -> Progress {
        // Depth-first: suspended folders keep just their unexamined names,
        // not copies of the prefixes to all those names.
        for _ancestor in 0..self.frames.len() {
            let depth = self.frames.top().expect("counted frame").depth;
            for _entry in 0..self.frames.top().expect("counted frame").entries.len() {
                let Some((name, pair)) = self.frames.top_mut().expect("counted frame").take(self.patterns.is_empty())
                else {
                    break;
                };
                if pair.left == pair.right {
                    continue;
                }
                self.path.truncate(depth);
                if !append(&mut self.path, &name) {
                    return Progress::Failed;
                }
                let path = self.path.as_slice();
                if leaf(pair.left) || leaf(pair.right) {
                    self.paths.push(path.into()).expect("each path names an entry");
                }
                let left = tree(pair.left);
                let right = tree(pair.right);
                if (left.is_some() || right.is_some())
                    && (path == TEMPER || path.starts_with(b".temper/") || self.relevant(path))
                {
                    if self.remaining.reads == 0 {
                        self.mark_unknown();
                    } else {
                        self.folder = Folder::new(left, right, self.path.capacity());
                        return Progress::Read;
                    }
                }
            }
            drop(self.frames.pop());
        }
        Progress::Finished
    }

    fn finish(&mut self) -> Walked {
        let mut paths = core::mem::replace(&mut self.paths, List::with_capacity(0)).into_boxed();
        paths.sort_unstable();
        let whole = if self.patterns.is_empty() { self.temper_whole } else { self.patterns_whole };
        Walked { paths, temper_whole: self.temper_whole, whole }
    }
}

fn append(path: &mut List<u8>, name: &[u8]) -> bool {
    if !path.is_empty() && path.push(b'/').is_err() {
        return false;
    }
    for &byte in name {
        if path.push(byte).is_err() {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy, Hash, Debug)]
enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Hash, Debug)]
struct Page {
    object: Commit,
    number: u32,
}

impl Page {
    fn read(self) -> Read {
        Read::Tree { object: self.object, page: self.number }
    }
}

#[derive(Hash, Debug)]
struct Folder {
    left: Option<Page>,
    right: Option<Page>,
    in_flight: Option<Side>,
    entries: Map<Box<[u8]>, Pair>,
}

impl Folder {
    fn new(left: Option<Commit>, right: Option<Commit>, cap: u32) -> Self {
        Self { left: first_page(left), right: first_page(right), in_flight: None, entries: Map::with_capacity(cap) }
    }

    fn pending(&self) -> bool {
        self.left.is_some() || self.right.is_some()
    }

    fn next(&mut self) -> Option<Read> {
        if self.in_flight.is_some() {
            return None;
        }
        let (side, page) = if let Some(page) = self.left { (Side::Left, page) } else { (Side::Right, self.right?) };
        self.in_flight = Some(side);
        Some(page.read())
    }

    fn record(&mut self, side: Side, entries: Box<[TreeEntry]>, more: bool) -> bool {
        for TreeEntry { name, kind, mode, object } in entries {
            if name.is_empty() || name.contains(&b'/') || name.contains(&0) {
                return false;
            }
            let node = Node { kind, mode, object };
            if let Some(pair) = self.entries.get_mut(&name) {
                let slot = match side {
                    Side::Left => &mut pair.left,
                    Side::Right => &mut pair.right,
                };
                if slot.replace(node).is_some() {
                    return false;
                }
            } else {
                let pair = match side {
                    Side::Left => Pair { left: Some(node), right: None },
                    Side::Right => Pair { left: None, right: Some(node) },
                };
                let _: Option<Pair> = self.entries.insert(name, pair).expect("entries fit the measured answer budget");
            }
        }
        let request = match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        };
        if more {
            let page = request.as_mut().expect("an answered page was offered");
            page.number = page.number.saturating_add(1);
        } else {
            *request = None;
        }
        true
    }
}

fn first_page(object: Option<Commit>) -> Option<Page> {
    if let Some(object) = object { Some(Page { object, number: 1 }) } else { None }
}

#[derive(Hash, Debug)]
struct Frame {
    depth: u32,
    entries: Map<Box<[u8]>, Pair>,
}

impl Frame {
    fn take(&mut self, temper_only: bool) -> Option<(Box<[u8]>, Pair)> {
        if self.depth == 0 {
            if let Some(pair) = self.entries.remove(TEMPER) {
                return Some((TEMPER.into(), pair));
            }
            if temper_only {
                return None;
            }
        }
        // Git orders a directory as if it ended in '/'. Compare by raw name
        // instead, so a file that became a folder pairs with its old name.
        let name = self.entries.first()?.0.clone();
        let pair = self.entries.remove(&name).expect("first entry exists");
        Some((name, pair))
    }
}

#[derive(Hash, Debug)]
struct Pair {
    left: Option<Node>,
    right: Option<Node>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Node {
    kind: TreeEntryKind,
    mode: u32,
    object: Commit,
}

fn leaf(node: Option<Node>) -> bool {
    if let Some(node) = node { node.kind != TreeEntryKind::Tree } else { false }
}

fn tree(node: Option<Node>) -> Option<Commit> {
    if let Some(node) = node
        && node.kind == TreeEntryKind::Tree
    {
        Some(node.object)
    } else {
        None
    }
}
