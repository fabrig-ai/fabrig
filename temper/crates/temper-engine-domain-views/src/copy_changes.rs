//! A chat's copy between two immutable commits (temper/docs/design/domain/copies/changes.md, 2–5).
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Read, TreeEntryKind};
use skein_lib::{Buffer, List, Queue, diff, usize_of};

mod walk;
use walk::Walk;

const FILE_LIMIT: u32 = 64;
pub const KEPT_WALKS: u32 = 16;
const SIDE_BYTES: u32 = 262_144;
const DIFF_BYTES: u32 = 262_144;
const BINARY_PROBE: usize = 8_000;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CopySince {
    Base,
    Turn,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyChangesQuery {
    pub since: CopySince,
    pub path: Option<Box<[u8]>>,
    pub diff: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CopyLineCounts {
    pub added: u32,
    pub removed: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CopyLines {
    Counted(CopyLineCounts),
    Binary,
    Cut,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyFileRename {
    pub from: Box<[u8]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CopyFileChange {
    Added,
    Removed,
    Modified,
    Renamed(CopyFileRename),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyChangedFile {
    pub path: Box<[u8]>,
    pub change: CopyFileChange,
    pub lines: CopyLines,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyChanges {
    pub from: Commit,
    pub to: Commit,
    pub files: Box<[CopyChangedFile]>,
    pub cut: Option<Box<[u8]>>,
    pub diff: Box<[u8]>,
    pub diff_cut: Option<Box<[u8]>>,
}

#[derive(Debug)]
pub enum Step {
    Read(Read),
    Done(Box<CopyChanges>),
}

/// The walk selects the bounded list before any of the listed files' sides are read.
#[derive(Debug, Hash)]
pub struct Comparison {
    from: Commit,
    to: Commit,
    query: CopyChangesQuery,
    progress: Progress,
    walked: Option<Walked>,
}

#[derive(Debug, Hash)]
enum Progress {
    Walk(Walk),
    Files(Files),
    Done,
}

#[derive(Clone, Copy, Debug, Hash)]
enum Side {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, Hash)]
struct Object {
    id: Commit,
    kind: TreeEntryKind,
}

/// The bounded file list and its cut, before selecting a query's path. No file sides are kept.
#[derive(Debug, Hash)]
pub struct Walked {
    candidates: Box<[Candidate]>,
    cut: Option<Box<[u8]>>,
}

#[derive(Clone, Debug, Hash)]
struct Candidate {
    path: Box<[u8]>,
    before: Option<Object>,
    after: Option<Object>,
    renamed: Option<CopyFileRename>,
}

#[derive(Debug, Hash)]
struct Files {
    wanted: Queue<Candidate>,
    current: Option<Current>,
    listed: List<CopyChangedFile>,
    cut: Option<Box<[u8]>>,
    diff: Buffer,
    diff_cut: Option<Box<[u8]>>,
}

#[derive(Debug, Hash)]
struct Current {
    file: Candidate,
    before: Option<Contents>,
    after: Option<Contents>,
}

#[derive(Debug, Hash)]
enum Contents {
    Text(Box<[u8]>),
    Binary,
    Cut,
}

impl Comparison {
    #[must_use]
    pub fn start(from: Commit, to: Commit, query: CopyChangesQuery) -> Self {
        Self { from, to, query, progress: Progress::Walk(Walk::start(from, to)), walked: None }
    }

    /// Start the file reads for the same pinned commits as the kept walk.
    #[must_use]
    pub fn from_walked(from: Commit, to: Commit, query: CopyChangesQuery, walked: &Walked) -> Self {
        let progress = Progress::Files(walked.files(&query));
        Self { from, to, query, progress, walked: None }
    }

    #[must_use]
    pub fn span(&self) -> (Commit, Commit) {
        (self.from, self.to)
    }

    /// Hand back the walk, once finished. A comparison started from a kept walk has none to hand back.
    #[must_use]
    pub fn take_walked(&mut self) -> Option<Walked> {
        self.walked.take()
    }

    /// Advance to a read or a terminal answer. Each read must be answered before advancing again.
    #[must_use]
    pub fn next(&mut self, answer_bytes: u32) -> Step {
        match core::mem::replace(&mut self.progress, Progress::Done) {
            Progress::Walk(mut walk) => {
                if let Some(read) = walk.next() {
                    self.progress = Progress::Walk(walk);
                    return Step::Read(read);
                }
                let walked = walk.finish();
                let files = walked.files(&self.query);
                self.walked = Some(walked);
                self.read_files(files, answer_bytes)
            }
            Progress::Files(files) => self.read_files(files, answer_bytes),
            Progress::Done => unreachable!("a completed comparison has answered"),
        }
    }

    pub fn accept(&mut self, answer: Answer) -> Result<(), Error> {
        match &mut self.progress {
            Progress::Walk(walk) => walk.accept(answer),
            Progress::Files(files) => {
                let current = files.current.as_mut().expect("a file read is in flight");
                current.accept(self.from, self.to, answer)
            }
            Progress::Done => unreachable!("a completed comparison has no read in flight"),
        }
    }

    fn read_files(&mut self, mut files: Files, answer_bytes: u32) -> Step {
        for _ in 0..=FILE_LIMIT {
            let current = if let Some(current) = files.current.take() {
                current
            } else if let Some(file) = files.wanted.pop() {
                Current { file, before: None, after: None }
            } else {
                return Step::Done(Box::new(CopyChanges {
                    from: self.from,
                    to: self.to,
                    files: files.listed.into_boxed(),
                    cut: files.cut,
                    diff: files.diff.to_boxed(),
                    diff_cut: files.diff_cut,
                }));
            };
            if let Some(side) = current.next() {
                let path = current.file.path.clone();
                let path_bytes = u32::try_from(path.len()).expect("bounded path");
                let max_bytes = SIDE_BYTES.min(answer_bytes.saturating_sub(path_bytes));
                let read = Read::File { head: side.head(self.from, self.to), path, max_bytes };
                files.current = Some(current);
                self.progress = Progress::Files(files);
                return Step::Read(read);
            }
            let file = current.finish(&mut files, self.query.diff);
            files.listed.push(file).expect("at most FILE_LIMIT selected files");
        }
        unreachable!("the bounded file list is walked whole")
    }
}

impl Side {
    fn head(self, from: Commit, to: Commit) -> Commit {
        match self {
            Self::Before => from,
            Self::After => to,
        }
    }
}

impl Candidate {
    fn known_lines(&self) -> Option<CopyLines> {
        if submodule(self.before) || submodule(self.after) {
            return Some(CopyLines::Binary);
        }
        if self.renamed.is_some() {
            return Some(CopyLines::Counted(CopyLineCounts { added: 0, removed: 0 }));
        }
        if let Some(before) = self.before
            && let Some(after) = self.after
            && before.id == after.id
        {
            return Some(CopyLines::Counted(CopyLineCounts { added: 0, removed: 0 }));
        }
        None
    }
}

fn submodule(object: Option<Object>) -> bool {
    if let Some(object) = object { object.kind == TreeEntryKind::Commit } else { false }
}

impl Current {
    fn next(&self) -> Option<Side> {
        if self.file.known_lines().is_some() {
            None
        } else if self.file.before.is_some() && self.before.is_none() {
            Some(Side::Before)
        } else if self.file.after.is_some() && self.after.is_none() {
            Some(Side::After)
        } else {
            None
        }
    }

    fn accept(&mut self, from: Commit, to: Commit, answer: Answer) -> Result<(), Error> {
        let side = self.next().expect("a side is in flight");
        let Answer::File { head, path, bytes, truncated } = answer else { return Err(Error::InvalidAnswer) };
        if head != side.head(from, to) || path != self.file.path {
            return Err(Error::InvalidAnswer);
        }
        let probe = bytes.get(..BINARY_PROBE).unwrap_or(&bytes);
        let contents = if truncated || bytes.len() > usize_of(SIDE_BYTES) {
            Contents::Cut
        } else if probe.contains(&0) {
            Contents::Binary
        } else {
            Contents::Text(bytes)
        };
        match side {
            Side::Before => self.before = Some(contents),
            Side::After => self.after = Some(contents),
        }
        Ok(())
    }

    fn finish(self, files: &mut Files, diff: bool) -> CopyChangedFile {
        let lines = match self.file.known_lines() {
            Some(lines) => lines,
            None => self.lines(files, diff),
        };
        let Candidate { path, before, after, renamed } = self.file;
        let change = if let Some(renamed) = renamed {
            CopyFileChange::Renamed(renamed)
        } else if before.is_none() {
            CopyFileChange::Added
        } else if after.is_none() {
            CopyFileChange::Removed
        } else {
            CopyFileChange::Modified
        };
        CopyChangedFile { path, change, lines }
    }

    fn lines(&self, files: &mut Files, diff: bool) -> CopyLines {
        let before = self.before.as_ref();
        let after = self.after.as_ref();
        if cut(before) || cut(after) {
            return CopyLines::Cut;
        }
        let Ok(before) = text(before) else { return CopyLines::Binary };
        let Ok(after) = text(after) else { return CopyLines::Binary };
        let counts = diff::counts(before, after);
        if diff && files.diff_cut.is_none() && diff::unified(&self.file.path, before, after, &mut files.diff) != 0 {
            files.diff_cut = Some(self.file.path.clone());
        }
        CopyLines::Counted(CopyLineCounts { added: counts.added, removed: counts.removed })
    }
}

fn cut(side: Option<&Contents>) -> bool {
    match side {
        Some(Contents::Cut) => true,
        Some(Contents::Text(_) | Contents::Binary) | None => false,
    }
}

fn text(side: Option<&Contents>) -> Result<Option<&[u8]>, ()> {
    match side {
        Some(Contents::Text(bytes)) => Ok(Some(bytes)),
        None => Ok(None),
        Some(Contents::Binary) => Err(()),
        Some(Contents::Cut) => unreachable!("cut sides do not enter the line diff"),
    }
}

#[cfg(test)]
mod tests;
