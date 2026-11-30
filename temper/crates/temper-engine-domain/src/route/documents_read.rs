//! Read a work's documents at immutable commits (temper/docs/design/domain/documents/README.md, 8).
use super::{Decision, Domain, Env, Limits, Work, emit, forge, people};
use crate::{
    Delivery, DocumentsCommit, DocumentsRead, DocumentsSummary, DocumentsVersion, DocumentsVersionsPage,
    ForgeReadAnswer, LinkedDocument, TaskDetails,
};
use alloc::boxed::Box;
use jig_domain_core::{
    documents::Document,
    engine::{In, party},
    reads::{Answer as TaskAnswer, EndedValue, Read as TaskRead, Reader, Why},
};
use skein_forge::api::{Answer, Commit, CommitMessage, Entry, EntryKind, Error, Excess, Read, Repository};
use skein_lib::{Decimal, List, Map, ReplyTo, Writer, bytes, usize_of};

const PAGE_ROWS: u32 = 50;
const SUBJECT_BYTES: usize = 16_384;

type Refusal = Box<[u8]>;

#[derive(Debug, Hash)]
pub(crate) struct Admission {
    pub(super) sign_in: u64,
    pub(super) scope: people::ApplicationScope,
    pub(super) task: u64,
    pub(super) query: DocumentsRead,
}

#[derive(Debug, Hash)]
pub(crate) struct Reading {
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

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    admission: Admission,
) {
    let token = reply.into_token();
    let reply = ReplyTo::new(token);
    let (sign_in, task) = (admission.sign_in, admission.task);
    if domain.documents_admitting.contains_key(&token) || domain.documents_admitting.insert(token, admission).is_err() {
        refuse_task(decision, env, reply, Why::Busy);
        return;
    }
    // Use the same read as task show, including for a task retained only in the store.
    domain.work.push(Work::Engine(In::Party(party::In::Read {
        reader: Reader::Party { reply, sign_in },
        read: TaskRead::Task { task },
    })));
}

fn refuse_task(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, why: Why) {
    emit(decision, &env.limits, Delivery::Read { reply, answer: TaskAnswer::None(why) });
}

pub(super) fn admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    admission: Admission,
    answer: TaskAnswer,
) {
    let project = if let TaskAnswer::Document(document) = &answer
        && let Document::Task(task) = document.as_ref()
    {
        task.project
    } else if let TaskAnswer::Ended(ended) = &answer
        && let EndedValue::Task { document, .. } = &ended.value
    {
        document.project
    } else {
        let why = if let TaskAnswer::None(why) = answer { why } else { Why::Unknown };
        return refuse_task(decision, env, reply, why);
    };
    match admission.scope {
        people::ApplicationScope::Deployment => {}
        people::ApplicationScope::Project(scoped) if project == scoped => {}
        people::ApplicationScope::Own | people::ApplicationScope::Project(_) => {
            return refuse_task(decision, env, reply, Why::Unknown);
        }
    }
    let task = admission.task;
    let row = domain.forge.documents(task);
    if let DocumentsRead::TaskDetails = admission.query {
        let documents = match row {
            Some(row) => Some(summary(row)),
            None => None,
        };
        let copy = super::copy_read::read(domain, env, admission.sign_in, admission.scope, task);
        deliver(decision, env, reply, ForgeReadAnswer::TaskDetails(Box::new(TaskDetails { copy, documents })));
        return;
    }
    let Some(row) = row else { return no_documents(decision, env, reply, task, &admission.query) };
    let Some(head) = row.head else { return no_documents(decision, env, reply, task, &admission.query) };
    let repository = row.repository;
    let progress = match admission.query {
        DocumentsRead::TaskDetails => unreachable!("task details are local"),
        DocumentsRead::Show { at: None } => Progress::Root { commit: head },
        DocumentsRead::Show { at: Some(at) } => {
            if !temper_client_protocol_wire::documents_selector(&at) {
                return deliver(decision, env, reply, ForgeReadAnswer::DocumentsShow(Err(no_version(task, &at))));
            }
            if forge::commit_text(&head).eq_ignore_ascii_case(&at) {
                Progress::Root { commit: head }
            } else {
                Progress::Find { page: 1, at, found: None, ambiguous: false }
            }
        }
        DocumentsRead::Versions { page } => {
            let Some(index) = page.checked_sub(1) else {
                return deliver(
                    decision,
                    env,
                    reply,
                    ForgeReadAnswer::DocumentsVersions(Err(b"page starts at 1".as_slice().into())),
                );
            };
            Progress::Versions {
                page: 1,
                skip: u64::from(index).saturating_mul(u64::from(PAGE_ROWS)),
                rows: List::with_capacity(PAGE_ROWS),
            }
        }
    };
    let reading = Reading { reply, task, repository, head, progress };
    match domain.forge.repository(repository) {
        Some(adopted) if adopted.project == project && adopted.kinds.read => issue(domain, env, decision, reading),
        Some(_) => failed(domain, env, decision, reading, Error::Forbidden),
        None => failed(domain, env, decision, reading, Error::Missing),
    }
}

fn summary(row: &forge::Documents) -> DocumentsSummary {
    DocumentsSummary {
        reference: row.reference.clone(),
        head: row.head,
        saved: match &row.saved {
            Some(save) => Some(save.view()),
            None => None,
        },
    }
}

fn no_version(task: u64, at: &[u8]) -> Refusal {
    bytes::concat(&[at, b" is no version of task ", Decimal::of(task).as_bytes(), b"'s documents"])
}

fn no_documents(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, task: u64, query: &DocumentsRead) {
    let words = bytes::concat(&[b"task ", Decimal::of(task).as_bytes(), b" has no documents"]);
    let answer = match query {
        DocumentsRead::Show { .. } => ForgeReadAnswer::DocumentsShow(Err(words)),
        DocumentsRead::Versions { .. } => ForgeReadAnswer::DocumentsVersions(Err(words)),
        DocumentsRead::TaskDetails => unreachable!("task details hold optional documents"),
    };
    deliver(decision, env, reply, answer);
}

fn deliver(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, answer: ForgeReadAnswer) {
    emit(decision, &env.limits, Delivery::ForgeRead { reply, answer });
}

fn issue(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, reading: Reading) {
    if domain.documents_reading.len() == domain.documents_reading.capacity() {
        return failed(domain, env, decision, reading, Error::Busy);
    }
    let Some(serial) = domain.next_effect_owner.checked_add(1) else {
        return failed(domain, env, decision, reading, Error::Busy);
    };
    let Some(owner) = forge::root_read(serial) else { return failed(domain, env, decision, reading, Error::Busy) };
    domain.next_effect_owner = serial;
    let budget = env.limits.forge.client.answer_bytes;
    let read = match &reading.progress {
        Progress::Versions { page, .. } | Progress::Find { page, .. } => {
            Read::History { head: reading.head, page: *page }
        }
        Progress::Root { commit } => Read::File { head: *commit, path: Box::default(), max_bytes: budget },
        Progress::Files { commit, files } => Read::File {
            head: *commit,
            path: files.names.first().expect("at least one unread file").0.clone(),
            max_bytes: budget
                .min(forge::GOAL_PLAN_FILE_BYTES)
                .min(forge::GOAL_PLAN_TOTAL_BYTES.saturating_sub(files.total).max(1)),
        },
    };
    let repository = reading.repository;
    assert!(domain.documents_reading.insert(owner, reading).is_ok(), "room for a fresh read");
    domain.work.push(Work::Forge(forge::Event::Client(skein_forge_client::Event::Read { owner, repository, read })));
}

pub(super) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut reading: Reading,
    answer: Result<Answer, Error>,
) {
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => return failed(domain, env, decision, reading, error),
    };
    match reading.accept(domain, answer) {
        Ok(None) => issue(domain, env, decision, reading),
        Ok(Some(answer)) => deliver(decision, env, reading.reply, answer),
        Err(error) => failed(domain, env, decision, reading, error),
    }
}

impl Reading {
    fn accept(&mut self, domain: &Domain, answer: Answer) -> Result<Option<ForgeReadAnswer>, Error> {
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
                    return Ok(Some(ForgeReadAnswer::DocumentsShow(Err(no_version(self.task, at)))));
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
                let link = link(domain, self.repository, *commit, &path)?;
                files.read.push(LinkedDocument { name: path, bytes, link }).expect("bounded file count");
                if files.names.is_empty() {
                    let files = core::mem::replace(&mut files.read, List::with_capacity(0)).into_boxed();
                    return Ok(Some(shown(*commit, false, files)));
                }
                Ok(None)
            }
        }
    }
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

fn versions(rows: &mut List<DocumentsCommit>, more: bool) -> ForgeReadAnswer {
    let commits = core::mem::replace(rows, List::with_capacity(0)).into_boxed();
    ForgeReadAnswer::DocumentsVersions(Ok(Box::new(DocumentsVersionsPage { commits, more })))
}

fn shown(commit: Commit, kept: bool, files: Box<[LinkedDocument]>) -> ForgeReadAnswer {
    ForgeReadAnswer::DocumentsShow(Ok(Box::new(DocumentsVersion { commit, kept, files })))
}

fn failed(domain: &Domain, env: &Env<Limits>, decision: &mut Decision, reading: Reading, error: Error) {
    if error == Error::Missing
        && let Progress::Root { commit } | Progress::Files { commit, .. } = reading.progress
        && let Some(answer) = kept(domain, reading.task, reading.repository, commit)
    {
        return deliver(decision, env, reading.reply, answer);
    }
    let words = forge::forge_error_words(error);
    let answer = match reading.progress {
        Progress::Versions { .. } => ForgeReadAnswer::DocumentsVersions(Err(words)),
        Progress::Find { .. } | Progress::Root { .. } | Progress::Files { .. } => {
            ForgeReadAnswer::DocumentsShow(Err(words))
        }
    };
    deliver(decision, env, reading.reply, answer);
}

fn kept(domain: &Domain, task: u64, repository: Repository, commit: Commit) -> Option<ForgeReadAnswer> {
    let row = domain.forge.goal_plan(task)?;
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
        let link = link(domain, repository, commit, name).ok()?;
        linked.push(LinkedDocument { name: bytes::copy_of(name), bytes: bytes::copy_of(bytes), link }).ok()?;
    }
    Some(shown(commit, true, linked.into_boxed()))
}

fn link(domain: &Domain, repository: Repository, commit: Commit, name: &[u8]) -> Result<Box<[u8]>, Error> {
    let adopted = domain.forge.repository(repository).ok_or(Error::Missing)?;
    let configured = domain.forge.configured(repository.forge).ok_or(Error::NotConnected)?;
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
