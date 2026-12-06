//! Merge two paged tree streams in git's order, descending only into changed trees.
use super::{Candidate, CopyChangesQuery, CopyFileRename, DIFF_BYTES, FILE_LIMIT, Files, Object, Side, Walked};
use alloc::boxed::Box;
use core::cmp::Ordering;
use skein_forge::api::{Answer, Commit, Error, Read, TreeEntry, TreeEntryKind};
use skein_lib::{Buffer, List, Queue, Stack, bytes};

const TREE_PAGES: u32 = 256;
const CANDIDATES: u32 = FILE_LIMIT.saturating_mul(2).saturating_add(1);
const PATH_BYTES: u32 = temper_client_protocol_wire::v1::CEILINGS.copy_changed_file_path;

#[derive(Debug, Hash)]
pub(super) struct Walk {
    stack: Stack<Frame>,
    pending: Option<Side>,
    pages: u32,
    rows: usize,
    changed: List<Option<Candidate>>,
    cut: Option<Box<[u8]>>,
}

#[derive(Debug, Hash)]
struct Frame {
    path: Box<[u8]>,
    before: Option<Cursor>,
    after: Option<Cursor>,
}

#[derive(Debug, Hash)]
struct Cursor {
    object: Commit,
    page: u32,
    entries: Box<[TreeEntry]>,
    used: usize,
    more: bool,
}

enum Entry {
    End,
    Same,
    Changed(Node),
    Cut(Box<[u8]>),
}

struct Node {
    path: Box<[u8]>,
    before: Option<Object>,
    after: Option<Object>,
}

impl Walk {
    pub(super) fn start(from: Commit, to: Commit) -> Self {
        let mut stack = Stack::with_capacity(TREE_PAGES);
        if from != to {
            let root = Frame { path: Box::default(), before: Some(Cursor::new(from)), after: Some(Cursor::new(to)) };
            stack.push(root).expect("room for the root trees");
        }
        Self { stack, pending: None, pages: 0, rows: 0, changed: List::with_capacity(CANDIDATES), cut: None }
    }

    pub(super) fn next(&mut self) -> Option<Read> {
        assert!(self.pending.is_none(), "answer the pending tree page before advancing");
        // Each iteration consumes a row or pops a frame opened by consuming a row,
        // unless it issues a read or ends the walk. The root needs one extra pop.
        for _ in 0..self.rows.saturating_mul(2).saturating_add(2) {
            let frame = self.stack.top_mut()?;
            for side in [Side::Before, Side::After] {
                if let Some(cursor) = frame.cursor(side).as_ref()
                    && cursor.more
                    && cursor.front().is_none()
                {
                    if self.pages == TREE_PAGES {
                        self.cut = Some(frame.path.clone());
                        return None;
                    }
                    self.pages = self.pages.saturating_add(1);
                    self.pending = Some(side);
                    return Some(Read::Tree { object: cursor.object, page: cursor.page });
                }
            }
            match frame.take() {
                Entry::End => assert!(self.stack.pop().is_some(), "the exhausted tree is on top"),
                Entry::Same => {}
                Entry::Changed(node) => self.entry(node),
                Entry::Cut(path) => {
                    self.cut = Some(path);
                    return None;
                }
            }
            if self.changed.room() == 0 {
                return None;
            }
        }
        unreachable!("each tree step spends a row or advances the walk")
    }

    pub(super) fn accept(&mut self, answer: Answer) -> Result<(), Error> {
        let Answer::Tree { entries, more } = answer else { return Err(Error::InvalidAnswer) };
        let side = self.pending.take().expect("a tree page is in flight");
        let frame = self.stack.top_mut().expect("a frame holds the pending tree");
        let cursor = frame.cursor(side).as_mut().expect("the requested side is present");
        self.rows = self.rows.saturating_add(entries.len());
        cursor.accept(entries, more)
    }

    fn entry(&mut self, node: Node) {
        let Node { path, before, after } = node;
        let old = tree(before);
        let new = tree(after);
        if old.is_some() || new.is_some() {
            // File and tree keys end in different bytes, so a replacement
            // arrives as two nodes, in the order of the paths they yield.
            assert!(old.is_some() || before.is_none(), "only trees share a directory key");
            assert!(new.is_some() || after.is_none(), "only trees share a directory key");
            self.stack.push(Frame { path, before: old, after: new }).expect("depth is bounded by the pages read");
        } else {
            let file = Candidate { path, before, after, renamed: None };
            self.changed.push(Some(file)).expect("the walk stops at CANDIDATES");
        }
    }

    pub(super) fn finish(mut self) -> Walked {
        pair_renames(&mut self.changed);
        let mut candidates = List::with_capacity(FILE_LIMIT);
        for file in self.changed.into_boxed() {
            let Some(file) = file else { continue };
            if let Err(first_past) = candidates.push(file) {
                self.cut = Some(first_past.path);
                break;
            }
        }
        Walked { candidates: candidates.into_boxed(), cut: self.cut }
    }
}

impl Walked {
    pub(super) fn files(&self, query: &CopyChangesQuery) -> Files {
        let mut wanted = Queue::with_capacity(FILE_LIMIT);
        for file in &self.candidates {
            if selected(file, query.path.as_deref()) {
                wanted.try_push(file.clone()).expect("at most FILE_LIMIT files selected");
            }
        }
        Files {
            wanted,
            current: None,
            listed: List::with_capacity(FILE_LIMIT),
            cut: self.cut.clone(),
            diff: Buffer::with_capacity(if query.diff { DIFF_BYTES } else { 0 }),
            diff_cut: None,
        }
    }
}

fn tree(object: Option<Object>) -> Option<Cursor> {
    let object = object?;
    if object.kind == TreeEntryKind::Tree { Some(Cursor::new(object.id)) } else { None }
}

impl Cursor {
    fn new(object: Commit) -> Self {
        Self { object, page: 1, entries: Box::default(), used: 0, more: true }
    }

    fn front(&self) -> Option<&TreeEntry> {
        self.entries.get(self.used)
    }

    fn accept(&mut self, entries: Box<[TreeEntry]>, more: bool) -> Result<(), Error> {
        let mut previous = self.entries.last();
        for entry in &entries {
            if entry.name.is_empty()
                || entry.name.contains(&b'/')
                || entry.name.contains(&0)
                || entry.name.as_ref() == b"."
                || entry.name.as_ref() == b".."
            {
                return Err(Error::InvalidAnswer);
            }
            if let Some(last) = previous
                && order(last, entry) != Ordering::Less
            {
                return Err(Error::InvalidAnswer);
            }
            previous = Some(entry);
        }
        // An empty page preserves the ordering check across the next boundary.
        if !entries.is_empty() {
            self.entries = entries;
            self.used = 0;
        }
        self.more = more;
        self.page = self.page.saturating_add(1);
        Ok(())
    }
}

impl Frame {
    fn cursor(&mut self, side: Side) -> &mut Option<Cursor> {
        match side {
            Side::Before => &mut self.before,
            Side::After => &mut self.after,
        }
    }

    fn take(&mut self) -> Entry {
        let before = front(self.before.as_ref());
        let after = front(self.after.as_ref());
        let order = match before {
            Some(before) => match after {
                Some(after) => order(before, after),
                None => Ordering::Less,
            },
            None if after.is_some() => Ordering::Greater,
            None => return Entry::End,
        };
        let node = match order {
            Ordering::Less => make_node(&self.path, before, None),
            Ordering::Equal => make_node(&self.path, before, after),
            Ordering::Greater => make_node(&self.path, None, after),
        };
        if order != Ordering::Greater {
            advance(&mut self.before);
        }
        if order != Ordering::Less {
            advance(&mut self.after);
        }
        node
    }
}

fn front(cursor: Option<&Cursor>) -> Option<&TreeEntry> {
    cursor?.front()
}

fn advance(cursor: &mut Option<Cursor>) {
    let cursor = cursor.as_mut().expect("advance a present cursor");
    cursor.used = cursor.used.saturating_add(1);
}

// git's base_name_compare: a directory compares as if followed by '/'.
fn order(left: &TreeEntry, right: &TreeEntry) -> Ordering {
    let common = left.name.len().min(right.name.len());
    let left_start = left.name.get(..common).expect("common prefix width");
    let right_start = right.name.get(..common).expect("common prefix width");
    match left_start.cmp(right_start) {
        Ordering::Equal => sort_byte(left, common).cmp(&sort_byte(right, common)),
        unequal @ (Ordering::Less | Ordering::Greater) => unequal,
    }
}

fn sort_byte(entry: &TreeEntry, at: usize) -> Option<u8> {
    if let Some(byte) = entry.name.get(at) {
        Some(*byte)
    } else if entry.kind == TreeEntryKind::Tree {
        Some(b'/')
    } else {
        None
    }
}

fn make_node(path: &[u8], before: Option<&TreeEntry>, after: Option<&TreeEntry>) -> Entry {
    if before == after {
        return Entry::Same;
    }
    let entry = before.or(after).expect("at least one entry");
    let separator: &[u8] = if path.is_empty() { b"" } else { b"/" };
    let room = skein_lib::usize_of(PATH_BYTES).saturating_sub(path.len());
    let sep = separator.get(..room.min(separator.len())).expect("bounded separator");
    let name_room = room.saturating_sub(sep.len());
    let name = entry.name.get(..name_room.min(entry.name.len())).expect("bounded entry name");
    let path = bytes::concat(&[path, sep, name]);
    if sep != separator || name.len() != entry.name.len() {
        return Entry::Cut(path);
    }
    Entry::Changed(Node { path, before: object(before), after: object(after) })
}

#[expect(clippy::manual_map, reason = "step code has no callbacks")]
fn object(entry: Option<&TreeEntry>) -> Option<Object> {
    match entry {
        Some(entry) => Some(Object { id: entry.object, kind: entry.kind }),
        None => None,
    }
}

fn pair_renames(files: &mut List<Option<Candidate>>) {
    for added in 0..files.len() {
        let Some(file) = candidate(files, added) else { continue };
        let Some(target) = blob(file.after) else { continue };
        if file.before.is_some() {
            continue;
        }
        for removed in 0..files.len() {
            let Some(file) = candidate(files, removed) else { continue };
            if file.after.is_some() || blob(file.before) != Some(target) {
                continue;
            }
            let file = files.get_mut(removed).expect("removed index in list").take().expect("unpaired removal");
            let target = files.get_mut(added).expect("added index in list").as_mut().expect("addition remains");
            target.renamed = Some(CopyFileRename { from: file.path });
            break;
        }
    }
}

fn candidate(files: &List<Option<Candidate>>, index: u32) -> Option<&Candidate> {
    files.get(index)?.as_ref()
}

fn blob(object: Option<Object>) -> Option<Commit> {
    let object = object?;
    if object.kind == TreeEntryKind::Blob { Some(object.id) } else { None }
}

fn selected(file: &Candidate, path: Option<&[u8]>) -> bool {
    let Some(path) = path else { return true };
    if file.path.as_ref() == path {
        return true;
    }
    if let Some(rename) = &file.renamed { rename.from.as_ref() == path } else { false }
}
