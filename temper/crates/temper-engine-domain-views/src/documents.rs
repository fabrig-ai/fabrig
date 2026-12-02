//! Read a work's documents at immutable commits (temper/docs/design/domain/documents/README.md, 8).
use alloc::boxed::Box;
use jig_domain_core::reads::{Answer as TaskAnswer, Why};
use jig_domain_core_vocabulary::people::ApplicationScope;
use skein_forge::api::{Answer, Commit, CommitMessage, Entry, EntryKind, Error, Excess, Read, Repository};
use skein_lib::{Decimal, List, Map, ReplyTo, Writer, bytes, usize_of};
use temper_engine_domain_forge as forge;

const PAGE_ROWS: u32 = 50;
const SUBJECT_BYTES: usize = 16_384;

type Refusal = Box<[u8]>;

/// Reads of a work's documents (temper/docs/design/domain/documents/README.md, 8).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum DocumentsRead {
    TaskDetails,
    Show { at: Option<Box<[u8]>> },
    Versions { page: u32 },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TaskDetails {
    pub copy: Option<Box<forge::CopyView>>,
    pub documents: Option<DocumentsSummary>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DocumentsSummary {
    pub reference: Box<[u8]>,
    pub head: Option<Commit>,
    pub saved: Option<forge::CopySaveView>,
    pub unsaved_holding: Option<forge::HoldingView>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DocumentsVersion {
    pub commit: Commit,
    pub kept: bool,
    pub files: Box<[LinkedDocument]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LinkedDocument {
    pub name: Box<[u8]>,
    pub bytes: Box<[u8]>,
    pub link: Box<[u8]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DocumentsCommit {
    pub commit: Commit,
    pub time: u64,
    pub subject: Box<[u8]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DocumentsVersionsPage {
    pub commits: Box<[DocumentsCommit]>,
    pub more: bool,
}

#[derive(Debug)]
pub enum Response {
    Show(Result<Box<DocumentsVersion>, Refusal>),
    Versions(Result<Box<DocumentsVersionsPage>, Refusal>),
}

/// The task's project as seen by this party, if it is in scope.
///
/// # Errors
/// Keeps the task read's refusal, or returns `Unknown` if the task is outside scope.
pub fn scoped_project(answer: &TaskAnswer, scope: ApplicationScope) -> Result<u32, Why> {
    let Some(row) = crate::task_lineage::task_document(answer) else {
        let why = if let TaskAnswer::None(why) = answer { *why } else { Why::Unknown };
        return Err(why);
    };
    match scope {
        ApplicationScope::Deployment => Ok(row.project),
        ApplicationScope::Project(project) if project == row.project => Ok(project),
        ApplicationScope::Own | ApplicationScope::Project(_) => Err(Why::Unknown),
    }
}

/// The answer to a show or versions read for a task with no kept documents.
#[must_use]
pub fn no_documents(task: u64, query: &DocumentsRead) -> Response {
    let words = bytes::concat(&[b"task ", Decimal::of(task).as_bytes(), b" has no documents"]);
    match query {
        DocumentsRead::Show { .. } => Response::Show(Err(words)),
        DocumentsRead::Versions { .. } => Response::Versions(Err(words)),
        DocumentsRead::TaskDetails => unreachable!("task details hold optional documents"),
    }
}

#[derive(Debug, Hash)]
pub struct Reading {
    reply: ReplyTo,
    task: u64,
    repository: Repository,
    head: Commit,
    progress: Progress,
}

#[derive(Debug, Hash)]
enum Progress {
    Versions { page: u32, skip: u64, rows: List<DocumentsCommit> },
    Find { page: u32, at: Box<[u8]>, found: Option<Commit>, ambiguous: bool },
    Root { commit: Commit },
    Files { commit: Commit, files: Files },
}

#[derive(Debug, Hash)]
struct Files {
    names: Map<Box<[u8]>, ()>,
    read: List<LinkedDocument>,
    total: u32,
}

impl Reading {
    /// Start a forge read at the document ref's observed head.
    pub fn start(
        reply: ReplyTo,
        task: u64,
        repository: Repository,
        head: Commit,
        query: DocumentsRead,
    ) -> Result<Self, (ReplyTo, Response)> {
        let progress = match query {
            DocumentsRead::TaskDetails => unreachable!("task details are local"),
            DocumentsRead::Show { at: None } => Progress::Root { commit: head },
            DocumentsRead::Show { at: Some(at) } => {
                if !temper_client_protocol_wire::documents_selector(&at) {
                    return Err((reply, Response::Show(Err(no_version(task, &at)))));
                }
                if forge::commit_text(&head).eq_ignore_ascii_case(&at) {
                    Progress::Root { commit: head }
                } else {
                    Progress::Find { page: 1, at, found: None, ambiguous: false }
                }
            }
            DocumentsRead::Versions { page } => {
                let Some(index) = page.checked_sub(1) else {
                    return Err((reply, Response::Versions(Err(b"page starts at 1".as_slice().into()))));
                };
                Progress::Versions {
                    page: 1,
                    skip: u64::from(index).saturating_mul(u64::from(PAGE_ROWS)),
                    rows: List::with_capacity(PAGE_ROWS),
                }
            }
        };
        Ok(Self { reply, task, repository, head, progress })
    }

    pub fn reply(self) -> ReplyTo {
        self.reply
    }

    #[must_use]
    pub fn repository(&self) -> Repository {
        self.repository
    }

    /// The next read, pinned to the selected commit rather than a moving ref.
    #[must_use]
    pub fn next(&self, budget: u32) -> Read {
        match &self.progress {
            Progress::Versions { page, .. } | Progress::Find { page, .. } => {
                Read::History { head: self.head, page: *page }
            }
            Progress::Root { commit } => Read::File { head: *commit, path: Box::default(), max_bytes: budget },
            Progress::Files { commit, files } => Read::File {
                head: *commit,
                path: files.names.first().expect("at least one unread file").0.clone(),
                max_bytes: budget
                    .min(forge::GOAL_PLAN_FILE_BYTES)
                    .min(forge::GOAL_PLAN_TOTAL_BYTES.saturating_sub(files.total).max(1)),
            },
        }
    }

    pub fn accept(&mut self, forge: &forge::Domain, answer: Answer) -> Result<Option<Response>, Error> {
        match &mut self.progress {
            Progress::Versions { page, skip, rows } => {
                let Answer::Commits { commits, more } = answer else { return Err(Error::InvalidAnswer) };
                history_pin(self.head, *page, &commits, more)?;
                if *page == 1 && more {
                    // A nonterminal forge page is full. Jump ahead in units of the forge's own page size.
                    let count = skein_lib::len_u64(commits.len());
                    let pages = skip.checked_div(count).ok_or(Error::InvalidAnswer)?;
                    if pages > 0 {
                        *page = u32::try_from(pages.saturating_add(1)).or(Err(too_large()))?;
                        *skip = skip.checked_rem(count).ok_or(Error::InvalidAnswer)?;
                        return Ok(None);
                    }
                }
                for commit in commits {
                    if *skip > 0 {
                        *skip = skip.saturating_sub(1);
                    } else if rows.room() == 0 {
                        return Ok(Some(versions(rows, true)));
                    } else {
                        rows.push(version(commit)).expect("room on the page");
                    }
                }
                if !more || rows.room() == 0 {
                    return Ok(Some(versions(rows, more)));
                }
                *page = page.checked_add(1).ok_or(too_large())?;
                Ok(None)
            }
            Progress::Find { page, at, found, ambiguous } => {
                let Answer::Commits { commits, more } = answer else { return Err(Error::InvalidAnswer) };
                history_pin(self.head, *page, &commits, more)?;
                for commit in commits {
                    let text = forge::commit_text(&commit.id);
                    if text.eq_ignore_ascii_case(at) {
                        self.progress = Progress::Root { commit: commit.id };
                        return Ok(None);
                    }
                    if let Some(prefix) = text.get(..at.len())
                        && prefix.eq_ignore_ascii_case(at)
                    {
                        if found.is_some() && *found != Some(commit.id) {
                            *ambiguous = true;
                        }
                        *found = Some(commit.id);
                    }
                }
                if more {
                    *page = page.checked_add(1).ok_or(too_large())?;
                } else if let Some(commit) = *found
                    && !*ambiguous
                {
                    self.progress = Progress::Root { commit };
                } else {
                    return Ok(Some(Response::Show(Err(no_version(self.task, at)))));
                }
                Ok(None)
            }
            Progress::Root { commit } => {
                let Answer::Directory { head, path, entries, truncated } = answer else {
                    return Err(Error::InvalidAnswer);
                };
                if head != *commit || !path.is_empty() {
                    return Err(Error::InvalidAnswer);
                }
                if truncated {
                    return Err(too_large());
                }
                let files = Files::new(entries)?;
                if files.names.is_empty() {
                    return Ok(Some(shown(*commit, false, Box::default())));
                }
                self.progress = Progress::Files { commit: *commit, files };
                Ok(None)
            }
            Progress::Files { commit, files } => {
                let Answer::File { head, path, bytes, truncated } = answer else { return Err(Error::InvalidAnswer) };
                if head != *commit || files.names.first().expect("read a listed file").0 != &path {
                    return Err(Error::InvalidAnswer);
                }
                files.total = files.total.saturating_add(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
                if truncated
                    || bytes.len() > usize_of(forge::GOAL_PLAN_FILE_BYTES)
                    || files.total > forge::GOAL_PLAN_TOTAL_BYTES
                {
                    return Err(too_large());
                }
                assert!(files.names.remove(&path).is_some(), "read a listed file");
                let link = link(forge, self.repository, *commit, &path)?;
                files.read.push(LinkedDocument { name: path, bytes, link }).expect("bounded file count");
                if files.names.is_empty() {
                    let files = core::mem::replace(&mut files.read, List::with_capacity(0)).into_boxed();
                    return Ok(Some(shown(*commit, false, files)));
                }
                Ok(None)
            }
        }
    }

    /// A missing commit may still have kept documents. Other refusals stay visible.
    #[must_use]
    pub fn failed(&self, forge: &forge::Domain, error: Error) -> Response {
        if error == Error::Missing
            && let Progress::Root { commit } | Progress::Files { commit, .. } = self.progress
            && let Some(answer) = kept(forge, self.task, self.repository, commit)
        {
            return answer;
        }
        let words = forge::forge_error_words(error);
        match self.progress {
            Progress::Versions { .. } => Response::Versions(Err(words)),
            Progress::Find { .. } | Progress::Root { .. } | Progress::Files { .. } => Response::Show(Err(words)),
        }
    }
}

#[must_use]
#[expect(clippy::manual_map, reason = "step code matches an optional save without a closure")]
pub fn summary(row: &forge::Documents) -> DocumentsSummary {
    DocumentsSummary {
        reference: row.reference.clone(),
        head: row.head,
        unsaved_holding: match &row.unsaved_holding {
            Some(holding) => holding.view(),
            None => None,
        },
        saved: match &row.saved {
            Some(save) => Some(save.view()),
            None => None,
        },
    }
}

fn no_version(task: u64, at: &[u8]) -> Refusal {
    bytes::concat(&[at, b" is no version of task ", Decimal::of(task).as_bytes(), b"'s documents"])
}

fn too_large() -> Error {
    Error::TooLarge(Excess::unnamed())
}

impl Files {
    fn new(entries: Box<[Entry]>) -> Result<Self, Error> {
        let mut names = Map::with_capacity(forge::GOAL_PLAN_FILES);
        for entry in entries {
            if entry.kind != EntryKind::File
                || !entry.name.ends_with(b".md")
                || entry.name.len() > usize_of(forge::GOAL_PLAN_NAME_BYTES)
                || entry.name.contains(&b'/')
            {
                continue;
            }
            if names.insert(entry.name, ()).or(Err(too_large()))?.is_some() {
                return Err(Error::InvalidAnswer);
            }
        }
        let count = names.len();
        Ok(Self { names, read: List::with_capacity(count), total: 0 })
    }
}

fn history_pin(head: Commit, page: u32, commits: &[CommitMessage], more: bool) -> Result<(), Error> {
    if page == 1 {
        let first = commits.first().ok_or(Error::InvalidAnswer)?;
        if first.id != head {
            return Err(Error::InvalidAnswer);
        }
    }
    if more && commits.is_empty() {
        return Err(Error::InvalidAnswer);
    }
    Ok(())
}

fn version(commit: CommitMessage) -> DocumentsCommit {
    let subject = match bytes::find(&commit.message, b"\n") {
        Some(end) => commit.message.get(..end).expect("first line"),
        None => &commit.message,
    };
    let subject = subject.strip_suffix(b"\r").unwrap_or(subject);
    let subject = bytes::copy_of(subject.get(..SUBJECT_BYTES).unwrap_or(subject));
    DocumentsCommit { commit: commit.id, time: commit.time, subject }
}

fn versions(rows: &mut List<DocumentsCommit>, more: bool) -> Response {
    let commits = core::mem::replace(rows, List::with_capacity(0)).into_boxed();
    Response::Versions(Ok(Box::new(DocumentsVersionsPage { commits, more })))
}

fn shown(commit: Commit, kept: bool, files: Box<[LinkedDocument]>) -> Response {
    Response::Show(Ok(Box::new(DocumentsVersion { commit, kept, files })))
}

fn kept(forge: &forge::Domain, task: u64, repository: Repository, commit: Commit) -> Option<Response> {
    let row = forge.goal_plan(task)?;
    if row.repository != repository || row.commit != commit {
        return None;
    }
    let forge::KeptState::Kept { files, .. } = &row.state else { return None };
    let mut ordered = Map::with_capacity(forge::GOAL_PLAN_FILES);
    for file in files {
        ordered.insert(file.name.as_ref(), file.bytes.as_ref()).ok()?;
    }
    let mut linked = List::with_capacity(ordered.len());
    for (name, bytes) in &ordered {
        let link = link(forge, repository, commit, name).ok()?;
        linked.push(LinkedDocument { name: bytes::copy_of(name), bytes: bytes::copy_of(bytes), link }).ok()?;
    }
    Some(shown(commit, true, linked.into_boxed()))
}

fn link(forge: &forge::Domain, repository: Repository, commit: Commit, name: &[u8]) -> Result<Box<[u8]>, Error> {
    let adopted = forge.repository(repository).ok_or(Error::Missing)?;
    let configured = forge.configured(repository.forge).ok_or(Error::NotConnected)?;
    url(
        configured.kind,
        configured.web.as_deref().unwrap_or(&configured.git),
        (&adopted.owner, &adopted.name),
        commit,
        name,
    )
}

fn url(
    kind: forge::Kind,
    web: &[u8],
    repository: (&[u8], &[u8]),
    commit: Commit,
    name: &[u8],
) -> Result<Box<[u8]>, Error> {
    let (mut base, route): (&[u8], &[u8]) = match kind {
        forge::Kind::GitHub => (b"https://github.com", b"/blob/"),
        forge::Kind::Forgejo => (web, b"/src/commit/"),
    };
    while let Some(without_slash) = base.strip_suffix(b"/") {
        base = without_slash;
    }
    if base.is_empty() {
        return Err(Error::NotConnected);
    }
    let commit = forge::commit_text(&commit);
    let mut measure = Writer::measure(12_288);
    write_link(base, repository, route, &commit, name, &mut measure).or(Err(too_large()))?;
    let mut out = Writer::new(measure.written());
    write_link(base, repository, route, &commit, name, &mut out).expect("measured document link");
    Ok(out.finish())
}

fn write_link(
    base: &[u8],
    repository: (&[u8], &[u8]),
    route: &[u8],
    commit: &[u8],
    name: &[u8],
    out: &mut Writer,
) -> Result<(), skein_lib::Overflow> {
    use skein_forge::path::segment;
    out.put(base)?;
    out.put(b"/")?;
    segment(repository.0, out)?;
    out.put(b"/")?;
    segment(repository.1, out)?;
    out.put(route)?;
    out.put(commit)?;
    out.put(b"/")?;
    segment(name, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_links_use_the_provider_route_and_escape_the_name() {
        let commit = [0x12; 32];
        let digest = b"1212121212121212121212121212121212121212121212121212121212121212";
        for (kind, prefix) in [
            (forge::Kind::GitHub, b"https://github.com/org/repo/blob/".as_slice()),
            (forge::Kind::Forgejo, b"https://pages.example/git/org/repo/src/commit/".as_slice()),
        ] {
            let found = url(kind, b"https://pages.example/git/", (b"org", b"repo"), commit, b"draft #1.md").unwrap();
            assert_eq!(found, bytes::concat(&[prefix, digest, b"/draft%20%231.md"]));
        }
    }
}
