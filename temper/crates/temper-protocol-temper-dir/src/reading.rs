//! The reads of one immutable tree (temper/docs/design/domain/forge/temper-dir.md, 2).
use crate::ci::tree::CiTree;
use crate::{
    CHARTERS, CI_TOML, CiFile, DIRECTORIES, FILE_BYTES, FILES, HOOKS, ROLES, ROOT, TOTAL_BYTES, WAYS, Workflows,
    read_ci,
};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people::settings::is_name;
use skein_forge::api::{Answer, Commit, Entry, EntryKind, Error, Read};
use skein_lib::{List, Map, bytes, usize_of};
use temper_protocol_hooks as hooks;

/// A listed method file read at the commit; the path is repository-relative.
#[derive(Debug, PartialEq, Eq)]
pub struct MethodFile {
    pub path: Box<[u8]>,
    pub bytes: Box<[u8]>,
}

/// The result did not answer the pending read. The reading is unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unread;

/// One caller-driven reading. The caller binds each result to its request.
#[derive(Hash, Debug)]
pub struct Reading {
    head: Commit,
    answer_bytes: u32,
    root_present: Option<bool>,
    pub(crate) root_cut: bool,
    delivery_hook: bool,
    pub(crate) entries: Map<Box<[u8]>, Kept>,
    asked: u32,
    bytes_read: u32,
    workflows: Workflows,
    pub(crate) ci_tree: Option<Box<CiTree>>,
}

#[derive(Clone, Hash, Debug)]
pub(crate) enum Kept {
    Directory { listed: bool, cut: bool },
    File { kind: Format, held: Held },
    Fault(Box<[u8]>),
}

#[derive(Clone, Hash, Debug)]
pub(crate) enum Held {
    Pending,
    Cut(u32),
    Bytes(Box<[u8]>),
    OverBudget,
    Missing,
}

#[derive(Clone, Copy, Hash, Debug)]
pub(crate) enum Format {
    Offers,
    Way,
    Charter,
    Hooks,
    Ci,
    Areas,
    Landing,
    Role,
}

impl Format {
    pub(crate) fn bound(self) -> u32 {
        match self {
            Self::Offers | Self::Way | Self::Charter | Self::Ci | Self::Areas | Self::Landing | Self::Role => {
                FILE_BYTES
            }
            Self::Hooks => u32::try_from(hooks::CONFIG_BYTES).expect("hook config limit fits a request"),
        }
    }
}

#[derive(Clone, Copy)]
enum Target {
    Directory,
    File(Format),
    Workflows,
    Branch,
}

impl Target {
    fn read(self, head: Commit, path: &[u8], answer_bytes: u32) -> Read {
        let bound = match self {
            Self::Directory | Self::Workflows => FILE_BYTES,
            Self::File(kind) => kind.bound(),
            Self::Branch => return Read::Branch { branch: bytes::copy_of(path) },
        };
        Read::File { head, path: bytes::copy_of(path), max_bytes: bound.min(answer_bytes) }
    }
}

impl Reading {
    /// Start a reading at `head`, limiting each answer to the caller's budget.
    #[must_use]
    pub fn new(head: Commit, answer_bytes: u32, workflows: Workflows) -> Self {
        // The root and its listed directories, with at least one byte charged per entry by the forge.
        let entries = answer_bytes
            .min(FILE_BYTES)
            .saturating_mul(u32::try_from(DIRECTORIES.len()).expect("listed directories").saturating_add(1));
        Self::empty(head, answer_bytes, entries, workflows)
    }

    fn empty(head: Commit, answer_bytes: u32, entries: u32, workflows: Workflows) -> Self {
        Self {
            head,
            answer_bytes,
            root_present: None,
            root_cut: false,
            delivery_hook: false,
            entries: Map::with_capacity(entries),
            asked: 0,
            bytes_read: 0,
            workflows,
            ci_tree: None,
        }
    }

    /// Rebuild the method portion of a tree from retained regular files.
    #[must_use]
    pub fn from_files(files: &[(&[u8], &[u8])]) -> Self {
        let count = u32::try_from(files.len()).expect("bounded revision files");
        let mut reading = Self::empty([0; 32], FILE_BYTES, count.saturating_add(3), Workflows::Forgejo);
        reading.keep_file_listing(ROOT, files, count);
        for path in [CHARTERS, ROLES, WAYS] {
            if let Some(Kept::Directory { .. }) = reading.entries.get(path) {
                reading.keep_file_listing(path, files, count);
            }
        }
        let mut bodies = Map::with_capacity(count);
        for &(path, body) in files {
            let _previous = bodies.insert(path, body).expect("one body per file");
        }
        while let Some((path, Target::File(kind))) = reading.pending() {
            let body = *bodies.get(path).expect("a listed regular file has a body");
            let path = bytes::copy_of(path);
            let bound = usize_of(kind.bound()).min(body.len());
            let prefix = body.get(..bound).expect("bounded file prefix");
            reading.keep_file(&path, kind, prefix, body.len() > bound);
        }
        reading
    }

    fn keep_file_listing(&mut self, parent: &[u8], files: &[(&[u8], &[u8])], count: u32) {
        let mut names = Map::with_capacity(count);
        for &(path, _) in files {
            let Some(rest) = path.strip_prefix(parent) else { continue };
            let Some(rest) = rest.strip_prefix(b"/") else { continue };
            let (name, kind) = match bytes::find(rest, b"/") {
                Some(end) => (rest.get(..end).expect("separator in path"), EntryKind::Directory),
                None => (rest, EntryKind::File),
            };
            if parent == ROOT && name == b"hooks" {
                continue;
            }
            let _previous = names.insert(name, kind).expect("one entry per distinct name");
        }
        let mut entries = List::with_capacity(names.len());
        for (&name, &kind) in &names {
            entries.push(Entry { name: bytes::copy_of(name), kind }).expect("one entry per name");
        }
        self.keep_directory(parent, entries.as_slice(), false);
    }

    /// A known-absent file under `ways/`, `charters/` or `roles/` whose directory can hold an addition.
    #[must_use]
    pub fn can_compose(&self, path: &[u8]) -> bool {
        let Some((directory, _)) = composed_kind(path) else { return false };
        if self.has_entry(path) {
            return false;
        }
        match self.entries.get(directory) {
            Some(Kept::Directory { listed, cut }) => *listed && !*cut,
            Some(Kept::File { .. } | Kept::Fault(_)) => false,
            None => self.root_present.is_some() && !self.root_cut,
        }
    }

    /// Add known-absent method files without losing any of the tree's forge evidence.
    #[must_use]
    pub fn with_composed_files(mut self, files: Box<[MethodFile]>) -> Self {
        if files.is_empty() {
            return self;
        }
        let extra = u32::try_from(files.len()).expect("bounded composed files");
        // The additions can also create their three parent directories.
        let capacity = self.entries.len().saturating_add(extra).saturating_add(3);
        self.entries.raise(self.entries.capacity().max(capacity));
        for file in files {
            let Some((directory, kind)) = composed_kind(&file.path) else { continue };
            if !self.can_compose(&file.path) {
                continue;
            }
            if !self.has_entry(directory) {
                let entry = Kept::Directory { listed: true, cut: false };
                let _earlier = self.entries.insert(directory.into(), entry).expect("room for the directories");
            }
            let length = u32::try_from(file.bytes.len()).unwrap_or(u32::MAX);
            let bound = kind.bound().min(self.answer_bytes);
            let held = if length > bound { Held::Cut(bound) } else { Held::Bytes(file.bytes) };
            let _earlier =
                self.entries.insert(file.path, Kept::File { kind, held }).expect("room for the composed files");
            self.root_present = Some(true);
        }
        self.rebound_files();
        self
    }

    fn rebound_files(&mut self) {
        // Added files can spend the budget before a file that the original read reached.
        self.asked = 0;
        self.bytes_read = 0;
        let mut displaced = List::uncapped();
        for (path, entry) in &self.entries {
            let Kept::File { kind, held } = entry else { continue };
            let next = if self.at_bound() {
                match held {
                    Held::Pending => None,
                    Held::Missing | Held::Bytes(_) | Held::Cut(_) | Held::OverBudget => Some(Held::Pending),
                }
            } else {
                self.asked = self.asked.saturating_add(1);
                match held {
                    Held::Cut(charge) => {
                        self.bytes_read = self.bytes_read.saturating_add(*charge);
                        None
                    }
                    Held::Bytes(body) => {
                        let length = u32::try_from(body.len()).expect("one file's read is bounded");
                        self.bytes_read = self.bytes_read.saturating_add(length);
                        (self.bytes_read > TOTAL_BYTES).then_some(Held::OverBudget)
                    }
                    Held::OverBudget => {
                        self.bytes_read = TOTAL_BYTES.saturating_add(1);
                        None
                    }
                    Held::Pending | Held::Missing => None,
                }
            };
            if let Some(held) = next {
                displaced.push((path.clone(), Kept::File { kind: *kind, held })).expect("one update per file");
            }
        }
        for (path, entry) in displaced.into_boxed() {
            let _earlier = self.entries.insert(path, entry).expect("updating a listed file");
        }
        if self.ci().is_none() {
            self.ci_tree = None;
        }
    }

    /// Copy the evidence of a finished tree read so it can be composed and judged again.
    ///
    /// # Panics
    /// The caller must pass a finished tree read.
    #[must_use]
    pub fn evidence(&self) -> Self {
        assert!(self.pending().is_none(), "only a completed tree has whole evidence");
        let mut entries = Map::with_capacity(self.entries.capacity());
        for (path, entry) in &self.entries {
            let _earlier = entries.insert(path.clone(), entry.clone()).expect("room for the original entries");
        }
        #[expect(clippy::manual_map, reason = "step code matches option variants instead of mapping a function")]
        let ci_tree = match &self.ci_tree {
            Some(ci) => Some(Box::new(ci.evidence())),
            None => None,
        };
        Self {
            head: self.head,
            answer_bytes: self.answer_bytes,
            root_present: self.root_present,
            root_cut: self.root_cut,
            delivery_hook: self.delivery_hook,
            entries,
            asked: self.asked,
            bytes_read: self.bytes_read,
            workflows: self.workflows,
            ci_tree,
        }
    }

    /// Commit whose immutable tree was read.
    #[must_use]
    pub const fn head(&self) -> Commit {
        self.head
    }

    /// The next request, or nothing once the tree is read or its bounds are reached.
    #[must_use]
    pub fn next(&self) -> Option<Read> {
        let (path, target) = self.pending()?;
        Some(target.read(self.head, path, self.answer_bytes))
    }

    /// Take the forge result for the request returned by `next`. The caller
    /// binds `Missing` and branch tips to that request; neither names a path.
    /// # Errors
    /// No request is left, or the answer's head, path or kind differs, or the call failed other than `Missing`.
    pub fn take(&mut self, answer: &Result<Answer, Error>) -> Result<(), Unread> {
        let (path, target) = self.pending().ok_or(Unread)?;
        match answer {
            Ok(answer) => match answer {
                Answer::Directory { head, path: found, entries, truncated } => {
                    if *head != self.head || found.as_ref() != path {
                        return Err(Unread);
                    }
                    match target {
                        Target::Directory => self.keep_directory(found, entries, *truncated),
                        Target::Workflows => {
                            let bound = FILE_BYTES.min(self.answer_bytes);
                            self.ci_tree_mut().keep_workflows(entries, bound, *truncated);
                        }
                        Target::File(_) | Target::Branch => return Err(Unread),
                    }
                }
                Answer::File { head, path: found, bytes, truncated } => {
                    if *head != self.head || found.as_ref() != path {
                        return Err(Unread);
                    }
                    match target {
                        Target::File(kind) => self.keep_file(found, kind, bytes, *truncated),
                        Target::Directory | Target::Workflows | Target::Branch => return Err(Unread),
                    }
                }
                Answer::Commit(_) => {
                    if let Target::Branch = target {
                        self.ci_tree_mut().finish_branch(true);
                    } else {
                        return Err(Unread);
                    }
                }
                Answer::Located { .. }
                | Answer::Items { .. }
                | Answer::Item { .. }
                | Answer::Pull(_)
                | Answer::Reviews { .. }
                | Answer::Statuses { .. }
                | Answer::Remarks { .. }
                | Answer::Branches(_)
                | Answer::PullFiles { .. }
                | Answer::Compare { .. }
                | Answer::Checks(_)
                | Answer::Job { .. }
                | Answer::JobState { .. }
                | Answer::Protection(_)
                | Answer::Settings(_)
                | Answer::Collaborators { .. }
                | Answer::Permission(_)
                | Answer::Created(_)
                | Answer::Commented(_)
                | Answer::Reviewed(_)
                | Answer::Merged(_)
                | Answer::Queued
                | Answer::Branch(_)
                | Answer::Runs { .. }
                | Answer::Run(_)
                | Answer::Tree { .. }
                | Answer::Commits { .. }
                | Answer::Done => return Err(Unread),
            },
            Err(error) => match error {
                Error::Missing => {
                    let path = bytes::copy_of(path);
                    self.gone(&path, target);
                }
                Error::Unavailable
                | Error::Timeout
                | Error::RateLimited { .. }
                | Error::Forbidden
                | Error::MissingJob
                | Error::TooLarge(_)
                | Error::Empty
                | Error::Full
                | Error::Exists
                | Error::NothingToMerge
                | Error::Closed
                | Error::Stale
                | Error::BaseMoved { .. }
                | Error::Conflict
                | Error::Protected
                | Error::Refused
                | Error::InvalidAnswer
                | Error::Busy
                | Error::NotConnected
                | Error::NotInstalled => return Err(Unread),
            },
        }
        Ok(())
    }

    /// Whether the `.temper/` listing exists, or `None` before it is read.
    #[must_use]
    pub const fn root_present(&self) -> Option<bool> {
        self.root_present
    }

    /// Whether the root listing names the method, without reading its files.
    /// An unread or cut listing may not establish absence.
    #[must_use]
    pub fn method_present(&self) -> Option<bool> {
        if self.has_method() {
            Some(true)
        } else if self.root_present.is_some() && !self.root_cut {
            Some(false)
        } else {
            None
        }
    }

    /// Whether the root listing names `ci.toml` as any kind of entry.
    /// An unread or cut listing may not establish absence.
    #[must_use]
    pub fn ci_present(&self) -> Option<bool> {
        self.present(CI_TOML)
    }

    /// Whether a complete listing establishes the presence or absence of `ways.toml`.
    #[must_use]
    pub fn ways_toml_present(&self) -> Option<bool> {
        self.present(crate::WAYS_TOML)
    }

    fn present(&self, path: &[u8]) -> Option<bool> {
        if self.has_entry(path) {
            Some(true)
        } else if self.root_present.is_some() && !self.root_cut {
            Some(false)
        } else {
            None
        }
    }

    /// Whether the hooks listing names a delivery hook. This does not read or follow it.
    #[must_use]
    pub const fn delivery_hook(&self) -> bool {
        self.delivery_hook
    }

    pub(crate) fn has_entry(&self, path: &[u8]) -> bool {
        match self.entries.get(path) {
            Some(Kept::File { held: Held::Missing, .. }) | None => false,
            Some(Kept::File { .. } | Kept::Directory { .. } | Kept::Fault(_)) => true,
        }
    }

    pub(crate) fn has_method(&self) -> bool {
        for path in crate::METHOD {
            if self.has_entry(path) {
                return true;
            }
        }
        false
    }

    /// The bytes of a complete method file, if read.
    #[must_use]
    pub fn method_file(&self, path: &[u8]) -> Option<&[u8]> {
        if let Some(Kept::File {
            kind: Format::Offers | Format::Way | Format::Charter | Format::Areas | Format::Landing | Format::Role,
            held: Held::Bytes(body),
        }) = self.entries.get(path)
        {
            Some(body)
        } else {
            None
        }
    }

    /// The bytes of `.temper/ci.toml` if it was read whole as a regular file.
    #[must_use]
    pub fn ci(&self) -> Option<&[u8]> {
        match self.entries.get(CI_TOML) {
            Some(Kept::File { kind: Format::Ci, held: Held::Bytes(body) }) => Some(body),
            Some(Kept::File { .. } | Kept::Directory { .. } | Kept::Fault(_)) | None => None,
        }
    }

    /// The CI file parsed on reading its bytes, if its form and format are valid.
    #[must_use]
    pub fn ci_file(&self) -> Option<&CiFile> {
        Some(&self.ci_tree.as_deref()?.file)
    }

    /// The complete method files read, in byte order of path. Cut files and
    /// the repository's own hooks and CI are not part of the revision's method files.
    #[must_use]
    pub fn method_files(&self) -> Box<[MethodFile]> {
        let mut kept = List::with_capacity(FILES);
        for (path, entry) in &self.entries {
            match entry {
                Kept::File {
                    kind:
                        Format::Offers | Format::Way | Format::Charter | Format::Areas | Format::Landing | Format::Role,
                    held: Held::Bytes(body),
                } => {
                    let file = MethodFile { path: path.clone(), bytes: body.clone() };
                    kept.push(file).expect("the reading takes at most FILES files");
                }
                Kept::Directory { .. }
                | Kept::Fault(_)
                | Kept::File { kind: Format::Hooks | Format::Ci, held: Held::Bytes(_) }
                | Kept::File { held: Held::Pending | Held::Cut(_) | Held::OverBudget | Held::Missing, .. } => {}
            }
        }
        kept.into_boxed()
    }

    fn pending(&self) -> Option<(&[u8], Target)> {
        if self.root_present.is_none() {
            return Some((ROOT, Target::Directory));
        }
        for path in DIRECTORIES {
            match self.entries.get(path) {
                Some(Kept::Directory { listed: false, .. }) => return Some((path, Target::Directory)),
                Some(Kept::Directory { listed: true, .. } | Kept::File { .. } | Kept::Fault(_)) | None => {}
            }
        }
        if !self.at_bound()
            && let Some((path, kind)) = self.next_file()
        {
            return Some((path, Target::File(kind)));
        }
        let ci = self.ci_tree.as_deref()?;
        if let Some(path) = ci.pending_workflows() {
            return Some((path, Target::Workflows));
        }
        Some((ci.pending_branch()?, Target::Branch))
    }

    fn next_file(&self) -> Option<(&[u8], Format)> {
        for (path, entry) in &self.entries {
            match entry {
                Kept::File { kind, held: Held::Pending } => return Some((path, *kind)),
                Kept::File { held: Held::Bytes(_) | Held::Cut(_) | Held::OverBudget | Held::Missing, .. }
                | Kept::Directory { .. }
                | Kept::Fault(_) => {}
            }
        }
        None
    }

    const fn at_bound(&self) -> bool {
        self.asked == FILES || self.bytes_read > TOTAL_BYTES
    }

    pub(crate) fn exceeded(&self) -> bool {
        self.bytes_read > TOTAL_BYTES || (self.asked == FILES && self.next_file().is_some())
    }

    fn gone(&mut self, path: &[u8], target: Target) {
        match target {
            Target::Directory => {
                if path == ROOT {
                    self.root_present = Some(false);
                    return;
                }
            }
            Target::File(kind) => {
                self.asked = self.asked.saturating_add(1);
                let slot = self.entries.get_mut(path).expect("the file was listed");
                *slot = Kept::File { kind, held: Held::Missing };
                return;
            }
            Target::Workflows => return self.ci_tree_mut().no_workflows(),
            Target::Branch => return self.ci_tree_mut().finish_branch(false),
        }
        self.entries.remove(path).expect("only a listed path can be pending below the root");
    }

    fn keep_directory(&mut self, path: &[u8], entries: &[Entry], truncated: bool) {
        let mut room = usize_of(self.answer_bytes.min(FILE_BYTES));
        let mut cut = truncated;
        for entry in entries {
            let charge = entry.name.len().saturating_add(1);
            let Some(left) = room.checked_sub(charge) else {
                cut = true;
                break;
            };
            room = left;
            if path == HOOKS && entry.name.as_ref() == b"deliver" {
                self.delivery_hook |= entry.kind == EntryKind::File || entry.kind == EntryKind::Link;
            }
            let Some(kept) = classify(path, entry) else { continue };
            let path = bytes::concat(&[path, b"/", &entry.name]);
            let _previous = self.entries.insert(path, kept).expect("the listings fit the forge answers");
        }
        if path == ROOT {
            self.root_present = Some(true);
            self.root_cut = cut;
        } else {
            let slot = self.entries.get_mut(path).expect("the directory was listed");
            *slot = Kept::Directory { listed: true, cut };
        }
    }

    fn keep_file(&mut self, path: &[u8], kind: Format, body: &[u8], cut: bool) {
        self.asked = self.asked.saturating_add(1);
        let length = u32::try_from(body.len()).unwrap_or(u32::MAX);
        self.bytes_read = self.bytes_read.saturating_add(length);
        let held = if cut || length > kind.bound().min(self.answer_bytes) {
            Held::Cut(length)
        } else if self.bytes_read > TOTAL_BYTES {
            Held::OverBudget
        } else {
            if let Format::Ci = kind
                && let Ok(file) = read_ci(body)
            {
                self.ci_tree = Some(Box::new(CiTree::new(file, self.workflows)));
            }
            Held::Bytes(bytes::copy_of(body))
        };
        let slot = self.entries.get_mut(path).expect("the file was listed");
        *slot = Kept::File { kind, held };
    }

    fn ci_tree_mut(&mut self) -> &mut CiTree {
        self.ci_tree.as_deref_mut().expect("CI tree reads follow a parsed CI file")
    }
}

fn composed_kind(path: &[u8]) -> Option<(&[u8], Format)> {
    if let Some(name) = path.strip_prefix(b".temper/ways/")
        && is_name(name.strip_suffix(b".toml")?)
    {
        return Some((WAYS, Format::Way));
    }
    if let Some(name) = path.strip_prefix(b".temper/charters/")
        && is_name(name.strip_suffix(b".md")?)
    {
        return Some((CHARTERS, Format::Charter));
    }
    if let Some(name) = path.strip_prefix(b".temper/roles/")
        && is_name(name.strip_suffix(b".toml")?)
    {
        return Some((ROLES, Format::Role));
    }
    None
}

fn classify(parent: &[u8], entry: &Entry) -> Option<Kept> {
    if parent == ROOT {
        return match entry.name.as_ref() {
            b"charters" | b"hooks" | b"roles" | b"ways" => Some(if entry.kind == EntryKind::Directory {
                Kept::Directory { listed: false, cut: false }
            } else {
                wrong_kind(entry.kind, b"temper reads a directory here")
            }),
            b"ways.toml" => Some(regular(entry.kind, Format::Offers)),
            b"ci.toml" => Some(regular(entry.kind, Format::Ci)),
            b"areas.toml" => Some(regular(entry.kind, Format::Areas)),
            b"landing.toml" => Some(regular(entry.kind, Format::Landing)),
            _ => None,
        };
    }
    if parent == HOOKS {
        if entry.name.as_ref() == b"config.toml" {
            return Some(regular(entry.kind, Format::Hooks));
        }
        return None;
    }
    if parent == ROLES {
        return Some(role_entry(entry));
    }
    let (suffix, kind, shape) = if parent == CHARTERS {
        (b".md".as_slice(), Format::Charter, b"temper reads a NAME.md regular file here".as_slice())
    } else {
        (b".toml".as_slice(), Format::Way, b"temper reads a NAME.toml regular file here".as_slice())
    };
    if entry.kind != EntryKind::File {
        return Some(wrong_kind(entry.kind, b"temper reads a regular file here"));
    }
    let Some(stem) = entry.name.strip_suffix(suffix) else {
        return Some(wrong_kind(entry.kind, shape));
    };
    if !is_name(stem) {
        return Some(Kept::Fault(temper_protocol_ways::judgement::name_words(stem)));
    }
    Some(regular(entry.kind, kind))
}

fn role_entry(entry: &Entry) -> Kept {
    let shape = b"temper reads a NAME.toml regular file here";
    if entry.kind != EntryKind::File {
        return wrong_kind(entry.kind, shape);
    }
    let Some(stem) = entry.name.strip_suffix(b".toml") else {
        return Kept::Fault(bytes::copy_of(shape));
    };
    if !is_name(stem) {
        return Kept::Fault(temper_protocol_ways::judgement::name_words(stem));
    }
    regular(entry.kind, Format::Role)
}

fn regular(kind: EntryKind, format: Format) -> Kept {
    if kind == EntryKind::File {
        Kept::File { kind: format, held: Held::Pending }
    } else {
        wrong_kind(kind, b"temper reads a regular file here")
    }
}

fn wrong_kind(kind: EntryKind, expected: &[u8]) -> Kept {
    let found: &[u8] = match kind {
        EntryKind::File => b"a regular file",
        EntryKind::Directory => b"a directory",
        EntryKind::Link => b"a symbolic link",
        EntryKind::Submodule => b"a submodule",
    };
    Kept::Fault(bytes::concat(&[found, b"; ", expected]))
}
