//! The committed `.goal/` of a design delivery (temper/docs/design/domain/forge/goal-plan.md, 3).
use crate::git;
use alloc::boxed::Box;

pub const FILES: u32 = 32;
pub const NAME_BYTES: usize = 128;
pub const FILE_BYTES: u32 = 65_536;
pub const TOTAL_BYTES: u32 = 262_144;

/// The exact reasons a plan entry can fail, apart from Markdown-only delivery.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Why {
    Link,
    Submodule,
    Directory,
    Name,
    FileBytes,
    Files,
    TotalBytes,
    Markdown,
    NotRegular,
}

impl Why {
    #[must_use]
    pub const fn words(self) -> &'static [u8] {
        match self {
            Self::Link => b"a link",
            Self::Submodule => b"a submodule",
            Self::Directory => b"in a directory",
            Self::Name => b"a name past 128 bytes",
            Self::FileBytes => b"past 65,536 bytes",
            Self::Files => b"past 32 files",
            Self::TotalBytes => b"past 262,144 bytes in all",
            Self::Markdown => b"not Markdown",
            Self::NotRegular => b"not a regular file",
        }
    }
}

/// The first relevant difference, or whether the full plan must be checked.
#[derive(Debug)]
pub enum Compared {
    Neither,
    First { path: Box<[u8]> },
    CheckPlan,
}

/// Searches a comparison in Git order. A design delivery checks Markdown
/// first; a prepare comparison just needs the first differing path.
#[derive(Debug)]
pub struct Compare {
    markdown: bool,
    compared: Compared,
}

impl Compare {
    #[must_use]
    pub const fn new(markdown: bool) -> Self {
        Self { markdown, compared: Compared::Neither }
    }

    pub fn path(&mut self, path: &[u8], deleted: bool) {
        if let Compared::First { .. } = self.compared {
            return;
        }
        if self.markdown || !path.ends_with(b".md") {
            self.compared = Compared::First { path: path.into() };
        } else if !deleted && path.starts_with(b".goal/") {
            self.compared = Compared::CheckPlan;
        }
    }

    #[must_use]
    pub const fn result(&self) -> &Compared {
        &self.compared
    }
}

/// A typed tree entry, not a file in the run's work tree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    Regular { bytes: u64 },
    Link,
    Submodule,
    Directory,
}

#[derive(Debug)]
struct Refusal {
    path: Box<[u8]>,
    why: Option<Why>,
}

/// The complete plan is checked in git's order, retaining no accepted entries.
#[derive(Debug)]
pub struct Scan {
    bounds: Bounds,
    directory: Option<Box<[u8]>>,
    first: Option<Refusal>,
}

impl Scan {
    #[must_use]
    pub const fn empty() -> Self {
        Self { bounds: Bounds::empty(), directory: None, first: None }
    }

    /// The listing may omit directory records when it has only leaf entries.
    pub fn entry(&mut self, path: &[u8], entry: Entry) {
        if self.first.is_some() {
            return;
        }
        let name = path.strip_prefix(b".goal/").expect("entries beneath .goal/");
        if let Some(directory) = &self.directory
            && not_child(path, directory)
        {
            self.first =
                Some(Refusal { path: self.directory.take().expect("pending directory"), why: Some(Why::Directory) });
            return;
        }
        if entry == Entry::Directory {
            // Name the first leaf under a directory, or the directory itself if empty.
            self.directory = Some(path.into());
            return;
        }
        let why = if name.contains(&b'/') {
            Some(Why::Directory)
        } else {
            match entry {
                Entry::Link => Some(Why::Link),
                Entry::Submodule => Some(Why::Submodule),
                Entry::Regular { bytes } => self.bounds.regular(name, bytes),
                Entry::Directory => unreachable!("directories are settled separately"),
            }
        };
        if let Some(why) = why {
            self.first = Some(Refusal { path: path.into(), why: if why == Why::Markdown { None } else { Some(why) } });
        }
    }

    #[must_use]
    pub fn done(&self) -> git::Done {
        if let Some(refusal) = &self.first {
            git::Done::Paths { files: Box::new([refusal.path.clone()]), goal_plan: refusal.why }
        } else if let Some(directory) = &self.directory {
            git::Done::Paths { files: Box::new([directory.clone()]), goal_plan: Some(Why::Directory) }
        } else {
            git::Done::paths(Box::new([]))
        }
    }
}

/// Ordered regular entries in either a committed plan or a plain documents snapshot.
#[derive(Debug)]
pub struct Bounds {
    files: u32,
    bytes: u64,
}

impl Bounds {
    #[must_use]
    pub const fn empty() -> Self {
        Self { files: 0, bytes: 0 }
    }

    pub fn regular(&mut self, name: &[u8], bytes: u64) -> Option<Why> {
        if let Some(why) = regular_name(name) {
            return Some(why);
        }
        if bytes > u64::from(FILE_BYTES) {
            return Some(Why::FileBytes);
        }
        self.files = self.files.checked_add(1).expect("previous count admitted");
        if self.files > FILES {
            return Some(Why::Files);
        }
        self.bytes = self.bytes.checked_add(bytes).expect("previous total and this file admitted");
        if self.bytes > u64::from(TOTAL_BYTES) {
            return Some(Why::TotalBytes);
        }
        None
    }
}

/// The filename checks shared by a work-tree file and a committed tree entry.
#[must_use]
pub fn regular_name(name: &[u8]) -> Option<Why> {
    if !name.ends_with(b".md") {
        Some(Why::Markdown)
    } else if name.len() > NAME_BYTES {
        Some(Why::Name)
    } else {
        None
    }
}

fn not_child(path: &[u8], directory: &[u8]) -> bool {
    match path.strip_prefix(directory) {
        Some(suffix) => !suffix.starts_with(b"/"),
        None => true,
    }
}
