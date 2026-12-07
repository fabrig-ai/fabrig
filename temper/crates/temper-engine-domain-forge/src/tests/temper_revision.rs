//! The home reader over the fake forge, with the connector's own client and store requests.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary Rust fake forge harness and assertions"
)]

use super::*;
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_forge::api::{self, Answer, Commit, EntryKind, Error, Op, Read};
use skein_lib::ReplyTo;

pub(crate) const PROJECT: u32 = 5;
const REPOSITORY: &[u8] = b"org/repo";
const BRANCH: &[u8] = b"staging";
pub(crate) const SECOND: api::Repository = api::Repository { repository: REPO.repository + 1, ..REPO };
const SECOND_NAME: &[u8] = b"org/second";
pub(crate) const WAYS: &[u8] = b".temper/ways/build.toml";
pub(crate) const GOOD: &[u8] = b"headline = 'A way'\nstart = 'ask'\n[tasks.ask]\nexecutor = 'person'\n";

pub(crate) struct World {
    pub(crate) d: Domain,
    env: Env<Limits>,
    forge: fake::Domain,
    forge_env: Env<fake::Config>,
    calls: Vec<(Token, api::Repository, Read)>,
    seen: Vec<Read>,
    pub(super) subjects: Vec<api::Repository>,
    pub(crate) saved: Vec<DotTemperRevision>,
    pub(crate) saved_repositories: Vec<RepositoryRevision>,
    pub(crate) wakes: Vec<u64>,
    unreadable_areas: Vec<(u32, Commit)>,
    warnings: Vec<Box<[u8]>>,
    pub(super) erased: Vec<Key>,
    pub(super) plans: Vec<KeptDocuments>,
    pub(super) corrections: Vec<(u64, Commit, Commit, Box<DocumentsChange>)>,
}

impl World {
    pub(crate) fn new(seed: u64, files: Vec<raw::File>) -> Self {
        Self::with_env(seed, files, env())
    }

    pub(super) fn with_env(seed: u64, files: Vec<raw::File>, env: Env<Limits>) -> Self {
        Self::with_branch(seed, files, BRANCH, env)
    }

    pub(super) fn with_branch(seed: u64, files: Vec<raw::File>, branch: &[u8], mut env: Env<Limits>) -> Self {
        let mut config = fake::Config::test();
        config.latency_min = Duration::ZERO;
        config.latency_max = Duration::ZERO;
        config.limits.repositories = 2;
        config.limits.branches = 8;
        config.limits.files = 128;
        config.limits.commits = 128;
        config.limits.content_bytes = 65_536;
        config.limits.name_bytes = 4_096;
        let forge_env = env.with(config);
        let forge = fake::Domain::new(&forge_env.limits, seed);
        env.limits.client.answer_bytes = 131_072;
        let mut d = active_domain_with_limits(&env.limits);
        d.restore_begin(env.wall);
        let mut world = Self {
            d,
            env,
            forge,
            forge_env,
            calls: Vec::new(),
            seen: Vec::new(),
            subjects: Vec::new(),
            saved: Vec::new(),
            saved_repositories: Vec::new(),
            wakes: Vec::new(),
            unreadable_areas: Vec::new(),
            warnings: Vec::new(),
            erased: Vec::new(),
            plans: Vec::new(),
            corrections: Vec::new(),
        };
        world.add_repository(REPO, branch, files);
        world.connect();
        world
    }

    pub(crate) fn add_repository(&mut self, repository: api::Repository, branch: &[u8], files: Vec<raw::File>) {
        let name = repository_name(repository);
        fake::repository(
            &mut self.forge,
            &self.forge_env.limits,
            raw::Setup {
                id: repository.repository,
                name: name.into(),
                default: branch.into(),
                tree: files.into(),
                labels: Box::new([]),
                checks: self.forge_env.limits.made_checks.clone(),
                workflows: Box::new([]),
                protection: None,
                hooked: false,
            },
        );
        fake::grant(&mut self.forge, name, 7, raw::Permission::Admin);
    }

    pub(super) fn take(&mut self, mut out: Queue<Request>) {
        while let Some(request) = out.pop() {
            if let Request::Call { call, repository, op: Op::Read(read) } = request {
                self.seen.push(read.clone());
                self.subjects.push(repository);
                self.calls.push((call, repository, read));
            } else if let Request::SaveTemperRevision { row, .. } = request {
                self.saved.push(row);
            } else if let Request::UnreadableAreas { project, commit } = request {
                self.unreadable_areas.push((project, commit));
            } else if let Request::StartupWarning { line } = request {
                self.warnings.push(line);
            } else if let Request::Save { record: Stored::RepositoryRevision(row), .. } = request {
                self.saved_repositories.push(row);
            } else if let Request::Save { record: Stored::KeptDocuments(row), .. } = request {
                self.plans.push(row);
            } else if let Request::News { task, news: News::Documents { before, after, change }, .. } = request {
                self.corrections.push((task, before, after, change));
            } else if let Request::WakeProcedure { task } = request {
                self.wakes.push(task);
            } else if let Request::Erase { key } = request {
                self.erased.push(key);
            }
        }
    }

    pub(crate) fn event(&mut self, event: Event) {
        let mut out = Queue::uncapped();
        step(&mut self.d, &self.env, event, &mut out);
        self.take(out);
        self.d.reclaim();
    }

    pub(crate) fn restart(&mut self, previous: Option<DotTemperRevision>) {
        self.restart_with(previous.map(Stored::DotTemperRevision));
    }

    pub(super) fn restart_with(&mut self, previous: Option<Stored>) {
        self.restart_rows(previous.as_slice());
    }

    pub(super) fn restart_rows(&mut self, previous: &[Stored]) {
        let mut restored = vec![Stored::Repository(home())];
        restored.extend(previous.iter().cloned());
        self.restart_repository_rows(restored);
    }

    fn connect(&mut self) {
        self.event(Event::Connection { forge: REPO.forge, state: fixtures::connected() });
    }

    pub(crate) fn restart_repository_rows(&mut self, restored: Vec<Stored>) {
        self.calls.clear();
        let previous = core::mem::replace(&mut self.d, domain_with_limits(&self.env.limits));
        self.d.give_deployment_charters(*previous.deployment_charters);
        self.d.restore_begin(self.env.wall);
        for record in restored {
            self.event(Event::Restore { record });
        }
        self.event(Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        self.event(Event::CatchUp);
        self.connect();
    }

    pub(crate) fn restore_home(&mut self) {
        self.event(Event::Restore { record: Stored::Repository(home()) });
    }

    pub(super) fn tick(&mut self, by: Duration) {
        self.env.now = self.env.now.saturating_add(by);
        self.forge_env.now = self.env.now;
        let mut out = Queue::uncapped();
        fire(&mut self.d, &self.env, &mut out);
        self.take(out);
    }

    pub(crate) fn next(&mut self) -> Option<(Token, api::Repository, Read)> {
        for _ in 0..100_u32 {
            if !self.calls.is_empty() {
                return Some(self.calls.remove(0));
            }
            if !self.d.is_ready() {
                return None;
            }
            let mut out = Queue::uncapped();
            resume(&mut self.d, &self.env, &mut out);
            self.take(out);
        }
        panic!("the connector did not yield");
    }

    pub(crate) fn answer(&mut self, call: Token, result: Result<Answer, Error>) {
        self.event(Event::Client(skein_forge_client::Event::Answered { call, cost: 1, free: 0, rate: None, result }));
    }

    pub(crate) fn settle(&mut self) {
        for _ in 0..240_u32 {
            let Some((call, repository, read)) = self.next() else { return };
            let answer = self.answer_for(repository, &read);
            self.answer(call, answer);
        }
        panic!("the connector did not settle");
    }

    #[expect(clippy::too_many_lines, reason = "the fixture translates its scripted forge reads and answers together")]
    pub(crate) fn answer_for(&mut self, repository: api::Repository, read: &Read) -> Result<Answer, Error> {
        let raw_read = if let Read::Branch { branch } = read {
            raw::Read::Branch { branch: branch.clone() }
        } else if let Read::Ref { name } = read {
            raw::Read::Ref { name: name.clone() }
        } else if let Read::Commits { before, after, page: 1 } = read {
            raw::Read::Commits {
                before: fake::commit_count(before).unwrap(),
                after: fake::commit_count(after).unwrap(),
            }
        } else if let Read::File { head, path, .. } = read {
            raw::Read::File { commit: fake::commit_count(head).unwrap(), path: path.clone() }
        } else if let Read::Tree { object, page } = read {
            let object = match fake::commit_count(object) {
                Some(n) if fake::commit_bytes(n) == *object => raw::TreeOf::Commit(n),
                _ => raw::TreeOf::Tree(object[..20].try_into().unwrap()),
            };
            raw::Read::GitTree { object, page: *page, limit: self.env.limits.client.rows }
        } else if let Read::Compare { before, after } = read {
            raw::Read::Compare {
                base: fake::commit_count(before).unwrap(),
                head: fake::commit_count(after).unwrap(),
                page: 1,
                limit: 100,
            }
        } else if let Read::Items { .. } = read {
            // The world's inbox is empty; only the trees and their changes vary.
            return Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: self.env.now });
        } else {
            panic!("unexpected read: {read:?}");
        };
        let answer = match self.call_at(repository, raw::Op::Read(raw_read)) {
            Ok(answer) => answer,
            Err(raw::Error::Missing(_)) => return Err(Error::Missing),
            Err(raw::Error::Unavailable | raw::Error::Unreachable) => return Err(Error::Unavailable),
            Err(raw::Error::Forbidden) => return Err(Error::Forbidden),
            Err(raw::Error::Refused) => return Err(Error::Refused),
            Err(raw::Error::Timeout) => return Err(Error::Timeout),
            Err(
                error @ (raw::Error::RateLimited { .. }
                | raw::Error::TooLarge
                | raw::Error::Full
                | raw::Error::Exists
                | raw::Error::AlreadyQueued(_)
                | raw::Error::Circular
                | raw::Error::NothingToMerge
                | raw::Error::Empty
                | raw::Error::Closed
                | raw::Error::Stale
                | raw::Error::Conflict
                | raw::Error::Protected),
            ) => panic!("{read:?}: {error:?}"),
        };
        if let raw::Answer::Commit(tip) = answer {
            Ok(Answer::Commit(fake::commit_bytes(tip)))
        } else if let raw::Answer::Commits { commits } = answer {
            Ok(commit_page(commits, self.env.limits.client.rows))
        } else if let raw::Answer::Comparison { base, head, ahead, behind, files, .. } = answer {
            let changed = u64::try_from(files.len()).unwrap();
            Ok(Answer::Compare {
                base: None,
                before: fake::commit_bytes(base),
                after: fake::commit_bytes(head),
                ahead,
                behind,
                changed,
                files: files.into_vec().into_iter().map(|f| f.path).collect(),
            })
        } else if let raw::Answer::GitTree { entries, truncated } = answer {
            Ok(Answer::Tree {
                more: truncated || entries.len() == usize::try_from(self.env.limits.client.rows).unwrap(),
                entries: entries
                    .into_iter()
                    .map(|entry| {
                        let mut object = [0; 32];
                        object[..20].copy_from_slice(&entry.object);
                        api::TreeEntry {
                            name: entry.name,
                            mode: entry.mode,
                            object,
                            kind: match entry.kind {
                                raw::TreeEntryKind::Tree => api::TreeEntryKind::Tree,
                                raw::TreeEntryKind::Blob => api::TreeEntryKind::Blob,
                            },
                        }
                    })
                    .collect(),
            })
        } else if let Read::File { head, path, max_bytes } = read {
            if let raw::Answer::File(mut bytes) = answer {
                let max = usize::try_from(*max_bytes).unwrap();
                let truncated = bytes.len() > max;
                if truncated {
                    bytes = bytes[..max].into();
                }
                Ok(Answer::File { head: *head, path: path.clone(), bytes, truncated })
            } else if let raw::Answer::Directory(entries) = answer {
                let entries = entries
                    .into_vec()
                    .into_iter()
                    .map(|entry| api::Entry {
                        name: entry.name,
                        kind: match entry.kind {
                            raw::EntryKind::File => EntryKind::File,
                            raw::EntryKind::Directory => EntryKind::Directory,
                            raw::EntryKind::Link => EntryKind::Link,
                        },
                    })
                    .collect();
                Ok(Answer::Directory { head: *head, path: path.clone(), entries, truncated: false })
            } else {
                panic!("{read:?}: {answer:?}")
            }
        } else {
            panic!("{read:?}: {answer:?}")
        }
    }

    pub(crate) fn call(&mut self, op: raw::Op) -> Result<raw::Answer, raw::Error> {
        self.call_at(REPO, op)
    }

    fn call_at(&mut self, repository: api::Repository, op: raw::Op) -> Result<raw::Answer, raw::Error> {
        let mut out = Queue::uncapped();
        fake::step(
            &mut self.forge,
            &self.forge_env,
            fake::Event::Call {
                reply_to: ReplyTo::new(Token::new(7)),
                user: 7,
                repository: repository_name(repository).into(),
                op,
            },
            &mut out,
        );
        fake::fire(&mut self.forge, &self.forge_env, &mut out);
        self.forge.reclaim();
        let Some(fake::Request::Reply { result, .. }) = out.pop() else { panic!("fake forge did not answer") };
        result
    }

    pub(crate) fn tip(&self) -> Commit {
        self.branch_tip(BRANCH)
    }

    pub(crate) fn branch_tip(&self, branch: &[u8]) -> Commit {
        self.repository_tip(REPO, branch)
    }

    pub(crate) fn repository_tip(&self, repository: api::Repository, branch: &[u8]) -> Commit {
        fake::commit_bytes(self.forge.branch(repository_name(repository), branch).unwrap())
    }

    pub(crate) fn push(&mut self, branch: &[u8], path: &[u8], words: &[u8]) -> Commit {
        self.push_at(REPO, branch, path, words)
    }

    pub(crate) fn push_at(&mut self, repository: api::Repository, branch: &[u8], path: &[u8], words: &[u8]) -> Commit {
        fake::commit_bytes(
            fake::advance(&mut self.forge, &self.forge_env, repository_name(repository), branch, path, words, 7)
                .unwrap(),
        )
    }

    pub(super) fn reset(&mut self, repository: api::Repository, branch: &[u8], tip: Commit) {
        fake::reset_branch(
            &mut self.forge,
            &self.forge_env,
            repository_name(repository),
            branch,
            fake::commit_count(&tip).unwrap(),
            7,
        )
        .unwrap();
    }

    pub(crate) fn advance(&mut self, path: &[u8], words: &[u8]) -> Commit {
        self.push(BRANCH, path, words)
    }

    pub(super) fn observe(&mut self, repository: api::Repository, branch: &[u8], tip: Commit) {
        let mut out = Queue::uncapped();
        let name = crate::tiers::name(repository, branch);
        let resource =
            skein_forge_client::Resource { repository, what: skein_forge_client::What::Branch(branch.into()) };
        domain::record_branch_tip(&mut self.d, &self.env, name, &resource, tip, &mut out);
        self.take(out);
    }

    pub(crate) fn trigger(&mut self, tip: Option<Commit>) {
        self.trigger_on(BRANCH, tip);
    }

    pub(crate) fn trigger_on(&mut self, branch: &[u8], tip: Option<Commit>) {
        crate::temper_revision::landed(&mut self.d, &self.env, REPO, branch, tip);
    }

    pub(crate) fn revision(&self) -> &DotTemperRevision {
        self.d.temper_revision(PROJECT).unwrap()
    }

    pub(crate) fn trigger_repository(&mut self, repository: api::Repository, branch: &[u8], tip: Option<Commit>) {
        crate::repository_revision::landed(&mut self.d, &self.env, repository, branch, tip);
    }

    pub(super) fn taken(&mut self, repository: api::Repository, request: Token) {
        self.event(Event::TakeAdoption { repository, request });
    }

    pub(super) fn repository_roots(&self, repository: api::Repository) -> usize {
        self.subjects
            .iter()
            .zip(&self.seen)
            .filter(|(subject, read)| {
                **subject == repository && matches!(read, Read::File {path, ..} if path.as_ref() == b".temper")
            })
            .count()
    }

    pub(super) fn clear_reads(&mut self) {
        self.seen.clear();
        self.subjects.clear();
    }

    fn root_reads(&self) -> usize {
        self.seen.iter().filter(|read| matches!(read, Read::File { path, .. } if path.as_ref() == b".temper")).count()
    }
}

fn repository_name(repository: api::Repository) -> &'static [u8] {
    if repository == SECOND { SECOND_NAME } else { REPOSITORY }
}

fn commit_page(commits: Box<[raw::CommitMessage]>, limit: u32) -> Answer {
    let limit = usize::try_from(limit).unwrap();
    let more = commits.len() > limit;
    let commits = commits
        .into_iter()
        .take(limit)
        .map(|row| api::CommitMessage {
            id: fake::commit_bytes(row.id),
            time: row.time,
            parents: row.parents.into_iter().map(fake::commit_bytes).collect(),
            message: row.message,
        })
        .collect();
    Answer::Commits { commits, more }
}

pub(crate) fn file(path: &[u8], bytes: &[u8]) -> raw::File {
    raw::File { path: path.into(), content: bytes.into() }
}

fn home() -> Repository {
    Repository { landing: BRANCH.into(), ..adopted() }
}

#[test]
fn only_a_taken_home_adoption_reads_the_revision() {
    let request = Token::new(4);
    for (role, is_home, taken, beside_home) in [
        (Role::Adopted, true, true, false),
        (Role::Adopted, true, false, false),
        (Role::Context, false, true, false),
        (Role::Context, false, true, true),
        (Role::Adopted, false, true, false),
    ] {
        let mut w = World::new(1, vec![file(WAYS, GOOD)]);
        if beside_home {
            w.restore_home();
        }
        let project = if beside_home { PROJECT + 1 } else { PROJECT };
        let adoption = Adoption { project, role, home: is_home, landing: BRANCH.into(), ..fixtures::adoption() };
        fixtures::begin_adoption(&mut w.d, request, adoption);
        fixtures::answer_next(
            &mut w.d,
            Ok(Answer::Permission(api::UserPermission {
                user: 7,
                login: b"owner".as_slice().into(),
                permission: api::Permission::Admin,
            })),
        );
        if role != Role::Context {
            fixtures::answer_next(&mut w.d, Ok(Answer::Branches(Box::new([]))));
        }
        for answer in [Answer::Settings(adopted().settings), Answer::Protection(None)] {
            fixtures::answer_next(&mut w.d, Ok(answer));
        }
        let requests =
            fixtures::answer_next(&mut w.d, Ok(Answer::Collaborators { collaborators: Box::new([]), more: false }));
        assert!(requests.iter().any(|r| matches!(r, Request::Save { record: Stored::Repository(row), .. } if row.home == (is_home || beside_home))));
        assert!(requests.iter().any(|r| matches!(r, Request::Adopted { result: Ok(_), .. })));
        w.settle();
        assert_eq!(w.root_reads(), 0, "before root takes or forgets the adoption");
        w.clear_reads();
        if taken {
            w.event(Event::TakeAdoption { repository: REPO, request });
        } else {
            w.event(Event::ForgetAdoption { repository: REPO, restore: None });
        }
        w.settle();
        if is_home && taken {
            assert!(
                matches!(w.seen.iter().find(|read| matches!(read, Read::Branch { .. } | Read::File { .. })), Some(Read::Branch { branch }) if branch.as_ref() == BRANCH)
            );
            assert_eq!(w.root_reads(), 2, "the home and repository revisions read separately");
            assert_eq!(
                (w.revision().number, w.revision().home, w.revision().commit, w.revision().method),
                (1, REPO, Some(w.tip()), true)
            );
            assert_eq!(w.revision().files.as_ref(), &[DotTemperFile { path: WAYS.into(), bytes: GOOD.into() }]);
            assert_eq!(w.saved.len(), 1);
        } else {
            assert_eq!(w.root_reads(), usize::from(taken && role == Role::Adopted));
            assert_eq!(w.saved, []);
        }
    }
}

#[test]
fn only_relevant_home_landing_comparisons_read_the_revision() {
    enum Move {
        Temper,
        Unknown,
        Rewind,
        Unrelated,
        OtherBranch,
        OtherRepo,
    }
    for (movement, reads) in [
        (Move::Temper, 2),
        (Move::Unknown, 2),
        (Move::Rewind, 2),
        (Move::Unrelated, 0),
        (Move::OtherBranch, 0),
        (Move::OtherRepo, 1),
    ] {
        let mut w = World::new(9, vec![file(WAYS, GOOD)]);
        w.restore_home();
        let mut before = w.tip();
        let (repository, branch, after) = match movement {
            Move::Temper => (REPO, BRANCH, w.advance(WAYS, &[GOOD, b"# changed\n"].concat())),
            Move::Rewind => {
                let ahead = w.advance(WAYS, &[GOOD, b"# removed by rewind\n"].concat());
                fake::reset_branch(
                    &mut w.forge,
                    &w.forge_env,
                    REPOSITORY,
                    BRANCH,
                    fake::commit_count(&before).unwrap(),
                    7,
                )
                .unwrap();
                w.d.heads
                    .insert(
                        crate::tiers::name(REPO, BRANCH),
                        BranchHead { name: crate::tiers::name(REPO, BRANCH), commit: ahead, owned: false },
                    )
                    .unwrap();
                (REPO, BRANCH, before)
            }
            Move::Unknown | Move::Unrelated => (REPO, BRANCH, w.advance(b"README", b"unrelated")),
            Move::OtherBranch => (REPO, b"other".as_slice(), w.advance(WAYS, &[GOOD, b"# other\n"].concat())),
            Move::OtherRepo => {
                w.add_repository(SECOND, BRANCH, vec![]);
                before = w.repository_tip(SECOND, BRANCH);
                w.event(Event::Restore {
                    record: Stored::Repository(Repository { provider: SECOND, home: false, ..home() }),
                });
                (SECOND, BRANCH, w.push_at(SECOND, BRANCH, WAYS, GOOD))
            }
        };
        let name = crate::tiers::name(repository, branch);
        if !w.d.heads.contains_key(&name) {
            w.d.heads.insert(name.clone(), BranchHead { name, commit: before, owned: false }).unwrap();
        }
        w.observe(repository, branch, after);
        if let Move::Unknown = movement {
            let (call, _, read) = w.next().unwrap();
            assert!(matches!(read, Read::Compare { .. }));
            w.answer(call, Err(Error::Forbidden));
        }
        w.settle();
        assert_eq!(w.root_reads(), reads, "{branch:?} {repository:?} {:?}", w.seen);
        assert_eq!(w.saved.len(), usize::from(reads == 2), "only the home can save a home revision");
    }
}

#[test]
fn revision_keeps_last_good_and_retries_only_unread_trees() {
    let mut w = World::new(5, vec![file(WAYS, GOOD)]);
    w.restore_home();
    w.trigger(None);
    let (call, _, read) = w.next().unwrap();
    assert!(matches!(read, Read::Branch { .. }));
    w.answer(call, Err(Error::Forbidden));
    assert_eq!((w.revision().number, w.revision().commit, w.revision().observed), (0, None, 1));
    assert_eq!(w.revision().refused.as_ref().unwrap().words.as_ref(), b"forge refused permission");
    assert_eq!(w.revision().refused.as_ref().unwrap().commit, None);
    w.settle();
    assert_eq!(w.root_reads(), 0);
    w.tick(w.env.limits.client.backoff);
    w.settle();
    let good = w.revision().clone();
    assert_eq!((good.number, good.commit, good.observed, good.refused), (1, Some(w.tip()), 2, None));
    let equal = w.advance(b"README", b"not in the method");
    w.trigger(Some(equal));
    w.settle();
    assert_eq!((w.revision().number, w.revision().commit, w.revision().observed), (1, good.commit, 3));
    w.advance(WAYS, b"format = 2\n");
    let bad = w.advance(b".temper/ways/bad.txt", b"fault beside ways.toml");
    w.trigger(Some(bad));
    w.settle();
    let refused = w.revision().refused.as_ref().unwrap();
    assert_eq!((refused.commit, refused.observed), (Some(bad), 4));
    assert!(refused.words.starts_with(b".temper/ways/"), "{:?}", refused.words);
    assert!(refused.words.ends_with(b"(and 1 more)"));
    assert_eq!(w.revision().files, good.files);
    let reads = w.root_reads();
    w.tick(w.env.limits.client.backoff);
    w.settle();
    assert_eq!(w.root_reads(), reads, "a judgement fault does not arm a retry");
    fake::reset_branch(&mut w.forge, &w.forge_env, REPOSITORY, BRANCH, fake::commit_count(&equal).unwrap(), 7).unwrap();
    let changed = w.advance(WAYS, &[GOOD, b"# changed from the last good read\n"].concat());
    w.trigger(Some(changed));
    w.settle();
    assert_eq!((w.revision().number, w.revision().commit, w.revision().refused.as_ref()), (2, Some(changed), None));

    let mut hooks_only = World::new(6, vec![file(b".temper/hooks/config.toml", b"not toml")]);
    hooks_only.restore_home();
    hooks_only.trigger(None);
    hooks_only.settle();
    assert_eq!(
        (hooks_only.revision().number, hooks_only.revision().method, hooks_only.revision().refused.as_ref()),
        (1, false, None)
    );
}

#[test]
fn home_reads_log_warnings_only_when_first_good_or_moved() {
    const OFFERS: &[u8] = b".temper/ways.toml";
    const LAND: &[u8] = b".temper/ways/land.toml";
    const OLD: &[u8] = b"offer = ['build']\n[defaults]\nquestions = 'up'\n";
    const MOVED: &[u8] = b"offer = ['build']\n[defaults]\nquestions = 'up' # new bytes\n";
    const BAD: &[u8] = b"offer = ['build']\n[defaults]\nquestions = 'none'\n";
    let land = core::str::from_utf8(temper_protocol_temper_dir::STOCK_LAND.text)
        .expect("stock landing way is TOML")
        .replace("[tasks.land]\n", "[tasks.land]\nquestions = 'up'\n");
    let mut w = World::new(5, vec![file(WAYS, GOOD), file(OFFERS, OLD), file(LAND, land.as_bytes())]);
    w.restore_home();
    let first = w.tip();
    w.trigger(Some(first));
    w.settle();

    let equal = w.advance(b"README", b"not in the method");
    w.trigger(Some(equal));
    w.settle();

    let moved = w.advance(OFFERS, MOVED);
    w.trigger(Some(moved));
    w.settle();
    let kept = w.revision().clone();

    // A warning beside a fault does not get logged or replace the good revision.
    let bad = w.advance(OFFERS, BAD);
    w.trigger(Some(bad));
    w.settle();
    let refused = w.revision().clone();

    // A restart's first good read may stand on the revision stored before the restart.
    w.restart(Some(refused.clone()));
    w.settle();
    w.reset(REPO, BRANCH, moved);
    w.trigger(Some(moved));
    w.settle();
    assert_eq!((kept.number, refused.number, w.revision().number, w.revision().refused.as_ref()), (2, 2, 2, None));
    let fault = refused.refused.expect("faulted revision is refused");
    assert_eq!(fault.commit, Some(bad));
    assert_eq!(fault.words.as_ref(), b".temper/ways.toml:3: `questions`: questions always go up");
    assert_eq!(
        w.warnings,
        [first, moved, moved]
            .into_iter()
            .flat_map(|commit| {
                [(".temper/ways.toml", 3_u32), (".temper/ways/land.toml", 9_u32)].map(|(path, line)| {
                    let hex = commit_text(&commit);
                    let commit = core::str::from_utf8(&hex[..12]).unwrap();
                    format!(
                        "org/repo at {commit}: {path}:{line}: `questions`: questions always go up; read and ignored"
                    )
                    .into_bytes()
                    .into_boxed_slice()
                })
            })
            .collect::<Vec<_>>()
    );
}

#[test]
fn removing_the_home_file_returns_to_the_right_kind_four_sign_off() {
    use super::ci_start::setting;
    use crate::settings::{Asked, Edit, ProjectLanding, SizedValue, Value};
    use temper_protocol_temper_dir::LANDING_TOML;

    for from_file in [false, true] {
        let mut w = World::new(19, Vec::new());
        let without_file = w.tip();
        let mut stored = vec![setting(4, Value::Landing(ProjectLanding::default()))];
        if from_file {
            w.restore_home();
            let tip = w.advance(LANDING_TOML, check_temper_dir::SIGN_OFF_OFF);
            w.trigger(Some(tip));
            w.settle();
            stored.push(Stored::DotTemperRevision(w.revision().clone()));
        }
        w.restart_rows(&stored);
        assert_eq!(w.d.landing_file_in_force(PROJECT).is_some(), from_file);
        assert_eq!(w.d.temper_dir_sign_off_in_force(PROJECT), !from_file);
        if !from_file {
            // Kind 4 takes effect immediately when there is no landing file.
            let value = Value::Landing(ProjectLanding { temper_dir_sign_off: false, ..Default::default() });
            let asked = Asked { kind: 4, scope: PROJECT, number: 1, edit: Edit::Set(SizedValue { value, size: 0 }) };
            w.d.keep_settings(&w.env, 2, None, &[asked], &mut Queue::uncapped());
            assert!(!w.d.temper_dir_sign_off_in_force(PROJECT));
            let tip = w.advance(LANDING_TOML, check_temper_dir::SIGN_OFF_ON);
            w.trigger(Some(tip));
            w.settle();
            assert_eq!(w.revision().commit, Some(tip));
        }
        assert_eq!(w.d.temper_dir_sign_off_in_force(PROJECT), !from_file);
        w.reset(REPO, BRANCH, without_file);
        w.trigger(Some(without_file));
        w.settle();
        assert!(w.revision().landing_file().is_none());
        assert_eq!(w.d.temper_dir_sign_off_in_force(PROJECT), from_file);
    }
}

#[test]
fn a_home_revision_moves_on_delivery_hook_presence_alone() {
    const DELIVER: &[u8] = b".temper/hooks/deliver";
    let mut w = World::new(6, vec![file(WAYS, GOOD)]);
    let first = w.tip();
    w.restore_home();
    w.trigger(Some(first));
    w.settle();
    let absent = w.revision().clone();
    assert!(!absent.delivery_hook);

    let present = w.advance(DELIVER, b"not read");
    w.trigger(Some(present));
    w.settle();
    let good = w.revision().clone();
    assert_eq!(
        (good.delivery_hook, good.number, good.commit, &good.files),
        (true, absent.number + 1, Some(present), &absent.files)
    );

    w.reset(REPO, BRANCH, first);
    let bad = w.advance(
        WAYS,
        b"format = 2
",
    );
    w.trigger(Some(bad));
    w.settle();
    let refused = w.revision();
    assert_eq!(
        (refused.delivery_hook, refused.number, refused.commit, &refused.files),
        (true, good.number, good.commit, &good.files)
    );
    assert_eq!(refused.refused.as_ref().unwrap().commit, Some(bad));

    w.reset(REPO, BRANCH, first);
    w.trigger(Some(first));
    w.settle();
    let removed = w.revision();
    assert_eq!(
        (removed.delivery_hook, removed.number, removed.commit, &removed.files),
        (false, good.number + 1, Some(first), &good.files)
    );
    assert!(removed.refused.is_none());
}

#[test]
fn too_many_ci_gates_leave_the_last_good_home_revision() {
    use super::ci_checks::{GATE_A, GATE_B};
    use temper_protocol_temper_dir::CI_TOML;

    let mut env = env();
    env.limits.gates = 1;
    let mut w = World::with_env(
        23,
        vec![
            file(WAYS, GOOD),
            file(CI_TOML, GATE_A.as_bytes()),
            file(b".forgejo/workflows/alpha.yml", b""),
            file(b".forgejo/workflows/beta.yml", b""),
        ],
        env,
    );
    w.restore_home();
    let good = w.tip();
    w.trigger(Some(good));
    w.settle();

    assert!(w.seen.iter().any(|read| matches!(read, Read::File { head, path, .. }
        if *head == good && path.as_ref() == b".forgejo/workflows")));
    assert_eq!((w.revision().commit, &w.revision().refused), (Some(good), &None));

    let too_many = w.advance(CI_TOML, [GATE_A, GATE_B].concat().as_bytes());
    w.trigger(Some(too_many));
    w.settle();
    let row = w.revision();
    assert_eq!((row.number, row.commit, row.method), (1, Some(good), true));
    assert_eq!(row.files.as_ref(), [DotTemperFile { path: WAYS.into(), bytes: GOOD.into() }]);
    let refusal = row.refused.as_ref().unwrap();
    assert_eq!(refusal.commit, Some(too_many));
    assert_eq!(refusal.words.as_ref(), b".temper/ci.toml:5: gates: passes forge.gates");
}

#[test]
fn an_admitted_charter_settings_change_keeps_the_next_home_read_passing() {
    const CHARTER: &[u8] = b".temper/charters/careful.md";
    let mut w = World::new(17, vec![file(CHARTER, b"+++\nsettings = 'careful-impl'\n+++\nFollow the brief.\n")]);
    w.d.give_deployment_charters(DeploymentCharters {
        reviewer: None,
        offered: Box::new([CharterRoom {
            name: b"careful-impl".as_slice().into(),
            bytes: Some(100),
            parts: 8,
            wakes: WakeRoom::UNBOUNDED,
        }]),
        limit: 32,
    });
    w.restore_home();
    w.trigger(None);
    w.settle();
    let good = w.revision().clone();
    assert_eq!((good.number, good.commit, good.refused.as_ref()), (1, Some(w.tip()), None));
    let reads = w.root_reads();
    let saves = w.saved.len();
    let mut wakes = WakeRoom::UNBOUNDED;
    wakes[0].bytes = Some(17); // Exactly "Follow the brief." on the first wake.
    let narrowed = DeploymentCharters {
        reviewer: None,
        offered: Box::new([CharterRoom { name: b"careful-impl".as_slice().into(), bytes: Some(100), parts: 8, wakes }]),
        limit: 32,
    };
    // The settings entrance only sends bounds that leave this good revision passing.
    assert!(w.d.judge_temper_revision(&good, &narrowed).faults.is_empty());
    w.d.give_deployment_charters(narrowed);
    w.tick(w.env.limits.client.backoff);
    w.settle();
    assert_eq!((w.root_reads(), w.saved.len(), w.revision()), (reads, saves, &good));

    let same_words = w.advance(CHARTER, b"+++\nformat = 1\nsettings = 'careful-impl'\n+++\nFollow the brief.\n");
    w.trigger(Some(same_words));
    w.settle();
    assert_eq!((w.revision().number, w.revision().commit, w.revision().refused.as_ref()), (2, Some(same_words), None));

    let longer = w.advance(CHARTER, b"+++\nsettings = 'careful-impl'\n+++\nFollow the briefs.\n");
    w.trigger(Some(longer));
    w.settle();
    let revision = w.revision();
    assert_eq!(revision.commit, Some(same_words));
    let refusal = revision.refused.as_ref().expect("the next read judges against the new settings");
    assert_eq!(refusal.commit, Some(longer));
    assert_eq!(
        refusal.words.as_ref(),
        b".temper/charters/careful.md: on a first wake its words take 18 bytes owned; charter `careful-impl` leaves them 17"
    );
}

#[test]
fn restart_coalesces_triggers_and_drops_stale_or_retired_home_answers() {
    let mut w = World::new(21, vec![file(WAYS, GOOD)]);
    let first = w.tip();
    let row = DotTemperRevision {
        project: PROJECT,
        number: 7,
        home: REPO,
        commit: Some(first),
        method: true,
        delivery_hook: false,
        files: Box::new([DotTemperFile { path: WAYS.into(), bytes: GOOD.into() }]),
        observed: 83,
        refused: None,
    };
    w.restart(Some(row.clone()));
    w.settle();
    assert_eq!(w.root_reads(), 2);
    assert_eq!(w.revision(), &DotTemperRevision { observed: 84, ..row });
    w.trigger(Some(first));
    let (call, repository, read) = w.next().unwrap();
    assert!(matches!(&read, Read::File { head, path, .. } if *head == first && path.as_ref() == b".temper"));
    let result = w.answer_for(repository, &read);
    let latest = w.advance(WAYS, &[GOOD, b"# new tip\n"].concat());
    w.trigger(Some(latest));
    w.trigger(Some(latest));
    assert!(w.next().is_none());
    w.answer(call, result);
    w.settle();
    assert_eq!(w.root_reads(), 4);
    assert_eq!((w.revision().commit, w.revision().number, w.revision().observed), (Some(latest), 8, 86));

    w.trigger(Some(latest));
    let (call, repository, read) = w.next().unwrap();
    let result = w.answer_for(repository, &read);
    let protected = DotTemperRevision { observed: 87, delivery_hook: true, ..w.revision().clone() };
    w.event(Event::Restore { record: Stored::DotTemperRevision(protected.clone()) });
    let count = w.saved.len();
    w.answer(call, result);
    w.settle();
    assert_eq!(w.saved.len(), count);
    assert_eq!(w.revision(), &protected);

    w.trigger(Some(latest));
    let (call, repository, read) = w.next().unwrap();
    let result = w.answer_for(repository, &read);
    // The previous home is still adopted when an answer from it arrives.
    let other = api::Repository { repository: REPO.repository + 1, ..REPO };
    w.event(Event::Restore { record: Stored::Repository(Repository { home: false, ..home() }) });
    w.event(Event::Restore { record: Stored::Repository(Repository { provider: other, ..home() }) });
    w.answer(call, result);
    assert_eq!(w.revision(), &protected);

    w.event(Event::ForgetAdoption { repository: other, restore: None });
    w.trigger(None);
    w.settle();
    assert_eq!(w.saved.len(), count);
    assert_eq!(w.revision(), &protected);

    // Ending the forge cancels retries, not the project's revision.
    w.restore_home();
    w.event(Event::Restore { record: Stored::Forge(removal::record(REPO.forge, Mode::Fake)) });
    w.trigger(None);
    let (call, _, _) = w.next().unwrap();
    w.answer(call, Err(Error::Forbidden));
    let refused = w.revision().clone();
    let reads = w.root_reads();
    let mut out = Queue::uncapped();
    assert!(crate::removal::begin(&mut w.d, REPO.forge, &mut out));
    w.take(out);
    w.tick(w.env.limits.client.backoff);
    w.settle();
    assert_eq!(w.root_reads(), reads);
    assert_eq!(w.revision(), &refused);
    w.event(Event::Ask(contract::Ask::Lifecycle(contract::lifecycle::Ask::ReleaseProject { project: PROJECT })));
    assert!(w.erased.contains(&Key::DotTemperRevision { project: PROJECT }));
    assert!(w.d.temper_revision(PROJECT).is_none());
}

#[test]
fn refusal_and_tree_size_bounds_leave_the_last_good_revision() {
    let mut files = vec![file(WAYS, GOOD)];
    for n in 0..64_u32 {
        files.push(file(format!(".temper/ways/a{n:02}.toml").as_bytes(), GOOD));
    }
    let mut w = World::new(6, files);
    w.restore_home();
    w.trigger(None);
    w.settle();
    let row = w.revision();
    assert_eq!(row.number, 0);
    assert!(row.files.is_empty());
    let words = &row.refused.as_ref().unwrap().words;
    assert!(words.starts_with(b".temper/: past what temper reads: 64 files"), "{:?}", String::from_utf8_lossy(words));

    let mut body = GOOD.to_vec();
    body.push(b'#');
    body.resize(65_536, b'x');
    let files = (0..9_u32).map(|n| file(format!(".temper/ways/b{n}.toml").as_bytes(), &body)).collect();
    let mut w = World::new(7, files);
    w.restore_home();
    w.trigger(None);
    w.settle();
    assert_eq!(w.revision().number, 0);
    assert!(w.revision().refused.as_ref().unwrap().words.starts_with(b".temper/: past what temper reads: 64 files"));

    let long = vec![b'x'; 1500];
    let path = [b".temper/ways/".as_slice(), long.as_slice()].concat();
    let mut w = World::new(6, vec![file(&path, b"invalid file name")]);
    w.restore_home();
    w.trigger(None);
    w.settle();
    assert_eq!(w.revision().refused.as_ref().unwrap().words.len(), 1024);
}

const STOCK_WAYS: &[u8] = b".temper/ways.toml";
const STOCK_OFFER: &[u8] = b"offer = ['build']\n[defaults.reaches]\nwording = 'decide'\n";
const STOCK_CHARTER: &[u8] = b".temper/charters/careful.md";
const LONG_WORDS: &[u8] = b"+++\nsettings = 'careful-impl'\n+++\nFollow the brief.\n";
const SHORT_WORDS: &[u8] = b"+++\nsettings = 'careful-impl'\n+++\nFollow.\n";
const WAKE_FAULT: &[u8] =
    b".temper/charters/careful.md: on a first wake its words take 17 bytes owned; charter `careful-impl` leaves them 7";

fn deployment(first_wake_bytes: u64) -> DeploymentCharters {
    let mut wakes = WakeRoom::UNBOUNDED;
    wakes[0].bytes = Some(first_wake_bytes);
    DeploymentCharters {
        reviewer: None,
        offered: Box::new([CharterRoom { name: b"careful-impl".as_slice().into(), bytes: Some(100), parts: 8, wakes }]),
        limit: 32,
    }
}

fn stock_world() -> World {
    World::new(54, vec![file(STOCK_WAYS, STOCK_OFFER), file(WAYS, GOOD), file(STOCK_CHARTER, LONG_WORDS)])
}

fn kept_method(commit: Commit) -> DotTemperRevision {
    DotTemperRevision {
        project: PROJECT,
        home: REPO,
        number: 3,
        method: true,
        commit: Some(commit),
        delivery_hook: false,
        files: [(STOCK_CHARTER, LONG_WORDS), (STOCK_WAYS, STOCK_OFFER), (WAYS, GOOD)]
            .into_iter()
            .map(|(path, bytes)| DotTemperFile { path: path.into(), bytes: bytes.into() })
            .collect(),
        observed: 4,
        refused: Some(DotTemperRefusal { commit: None, observed: 4, words: b"unavailable".as_slice().into() }),
    }
}

#[test]
fn start_judges_the_retained_method_without_saving_it() {
    for first_wake_bytes in [17, 7] {
        let mut w = stock_world();
        let row = kept_method(w.tip());
        w.d.give_deployment_charters(deployment(first_wake_bytes));
        w.restart(Some(row.clone()));
        assert_eq!(w.revision(), &row);
        assert_eq!(w.saved.as_slice(), &[]);
        if first_wake_bytes == 17 {
            assert_eq!(w.d.temper_in_force(PROJECT), InForce::Revision(&row));
        } else {
            let stock = TemperStock { commit: w.tip(), words: WAKE_FAULT.into(), since: w.env.wall };
            assert_eq!(w.d.temper_in_force(PROJECT), InForce::Stock(&stock));
        }
    }
}

#[test]
fn a_forge_failure_leaves_the_home_unread_but_a_judged_fault_begins_stock() {
    let mut w = stock_world();
    w.d.give_deployment_charters(deployment(7));
    w.restore_home();
    w.trigger(None);
    let (call, _, _) = w.next().unwrap();
    w.answer(call, Err(Error::Forbidden));
    assert_eq!(w.revision().number, 0);
    assert_eq!(w.d.temper_in_force(PROJECT), InForce::Unread);

    let commit = w.tip();
    w.trigger(Some(commit));
    w.settle();
    assert_eq!(w.revision().number, 0);
    let refused = w.revision().refused.as_ref().unwrap();
    assert_eq!(refused.words.as_ref(), WAKE_FAULT);
    let since = w.env.wall;
    assert_eq!(w.d.temper_in_force(PROJECT), InForce::Stock(&TemperStock { commit, words: WAKE_FAULT.into(), since }));

    w.env.wall = Wall::from_nanos(since.as_nanos() + 1);
    let commit = w.advance(STOCK_CHARTER, &[LONG_WORDS, b" Again."].concat());
    w.trigger(Some(commit));
    w.settle();
    let refused = w.revision().refused.as_ref().unwrap();
    assert_ne!(refused.words.as_ref(), WAKE_FAULT);
    assert_eq!(
        w.d.temper_in_force(PROJECT),
        InForce::Stock(&TemperStock { commit, words: refused.words.clone(), since })
    );
    w.event(Event::ForgetAdoption { repository: REPO, restore: None });
    w.event(Event::Restore { record: Stored::Repository(Repository { provider: SECOND, ..home() }) });
    assert_eq!(w.d.temper_in_force(PROJECT), InForce::Unread);
}

#[test]
fn a_good_read_ends_stock_even_without_a_new_revision() {
    for changed in [false, true] {
        let mut w = stock_world();
        let row = kept_method(w.tip());
        w.d.give_deployment_charters(deployment(7));
        w.restart(Some(row.clone()));
        w.settle();
        let InForce::Stock(_) = w.d.temper_in_force(PROJECT) else { panic!("the retained tree faulted") };
        let commit = if changed {
            w.advance(STOCK_CHARTER, SHORT_WORDS)
        } else {
            w.d.give_deployment_charters(deployment(17));
            w.tip()
        };
        w.trigger(Some(commit));
        w.settle();
        let current = w.revision();
        assert_eq!(current.number, row.number + u64::from(changed));
        assert!(current.refused.is_none());
        assert_eq!(w.d.temper_in_force(PROJECT), InForce::Revision(current));

        let bad = w.advance(STOCK_CHARTER, b"+++\nsettings = 'missing'\n+++\nFollow.\n");
        w.trigger(Some(bad));
        w.settle();
        let current = w.revision();
        assert_eq!(current.refused.as_ref().unwrap().commit, Some(bad));
        assert_eq!(w.d.temper_in_force(PROJECT), InForce::Revision(current));
    }
}

#[test]
fn stock_uses_built_in_classes_and_the_stored_areas() {
    use crate::settings::{Area, AreaOwner, Edit, ProjectAreas, SizedValue, Value};
    use temper_engine_domain_ways::work::offers::{Catalog, catalog};
    use temper_protocol_reaches::Classes;

    let mut w = stock_world();
    let mut row = kept_method(w.tip());
    let path = temper_protocol_temper_dir::AREAS_TOML;
    let mut files = row.files.into_vec();
    files.insert(
        0,
        DotTemperFile {
            path: path.into(),
            bytes: b"[[areas]]\nname = 'file'\nwords = 'File area'\n".as_slice().into(),
        },
    );
    row.files = files.into_boxed_slice();
    let areas = ProjectAreas {
        areas: Box::new([Area {
            name: b"stored".as_slice().into(),
            words: b"Stored area".as_slice().into(),
            owner: AreaOwner::Role(0),
        }]),
    };
    let setting = Stored::Setting(crate::settings::SettingRow {
        key: crate::settings::SettingKey {
            kind: 14,
            scope: PROJECT,
            number: 1,
            slot: crate::settings::SettingSlot::Change,
        },
        edit: Edit::Set(SizedValue { value: Value::ProjectAreas(areas), size: 64 }),
    });
    w.d.give_deployment_charters(deployment(17));
    w.restart_rows(&[Stored::DotTemperRevision(row.clone()), setting.clone()]);
    assert_ne!(w.d.project_classes(PROJECT), Classes::stock());
    assert!(w.d.project_areas(PROJECT).source.is_some());

    w.d.give_deployment_charters(deployment(7));
    w.restart_rows(&[Stored::DotTemperRevision(row), setting]);
    let way = catalog(w.d.home(PROJECT), w.d.temper_in_force(PROJECT)).unwrap();
    assert!(matches!(way, Catalog::Stock));
    assert_eq!(w.d.project_classes(PROJECT), Classes::stock());
    let stock = w.d.project_areas(PROJECT);
    assert!(stock.source.is_none());
    assert_eq!(stock.areas[0].name.as_ref(), b"stored");
}

#[test]
fn the_home_file_supplies_order_words_and_admitted_area_names() {
    use crate::settings::{Area, AreaOwner, Asked, Edit, ProjectAreas, SizedValue, Value};

    const PATH: &[u8] = temper_protocol_temper_dir::AREAS_TOML;
    const FILE: &[u8] =
        b"[[areas]]\nname = 'store'\nwords = 'The store'\n[[areas]]\nname = 'core'\nwords = 'The protocol'\n";
    let mut w = World::new(30, vec![file(PATH, FILE)]);
    let kept = ProjectAreas {
        areas: vec![
            Area {
                name: b"core".as_slice().into(),
                words: b"Old core words".as_slice().into(),
                owner: AreaOwner::Role(1),
            },
            Area {
                name: b"stale".as_slice().into(),
                words: b"Stale words".as_slice().into(),
                owner: AreaOwner::Role(0),
            },
        ]
        .into_boxed_slice(),
    };
    let mut out = Queue::uncapped();
    w.d.keep_settings(
        &w.env,
        2,
        None,
        &[Asked {
            kind: 14,
            scope: PROJECT,
            number: 1,
            edit: Edit::Set(SizedValue { value: Value::ProjectAreas(kept), size: 64 }),
        }],
        &mut out,
    );
    let stock = w.d.project_areas(PROJECT);
    assert_eq!(stock.areas.iter().map(|row| row.name.as_ref()).collect::<Vec<_>>(), [b"core".as_slice(), b"stale"]);
    assert!(stock.source.is_none());
    w.restore_home();
    assert_eq!(w.d.project_areas(PROJECT), stock, "an unread home still gives kind 14");

    w.trigger(None);
    w.settle();
    let from_file = w.d.project_areas(PROJECT);
    assert_eq!(from_file.source.unwrap().revision, AreaRevision { number: 1, commit: w.tip() });
    assert_eq!(
        from_file.areas.iter().map(|row| (row.name.as_ref(), row.words.as_ref(), &row.owner)).collect::<Vec<_>>(),
        [(b"store".as_slice(), b"The store".as_slice(), &None), (b"core", b"The protocol", &Some(AreaOwner::Role(1)))]
    );

    let filer = Filer::Party(1);
    let call = |name: &[u8]| FileFinding {
        project: PROJECT,
        kind: FindingKind::Qa,
        severity: Severity::Low,
        area: Some(name.into()),
        title: b"A finding".as_slice().into(),
        body: b"What went wrong".as_slice().into(),
        proof: None,
        proof_why: None,
    };
    let write = w.d.prepare_file_finding(&w.env.limits, w.env.wall, filer, call(b"store")).expect("a file-only name");
    let number = write.row.number;
    w.d.commit_finding(&w.env.limits, write, &mut out);
    let hand =
        |name: &[u8]| HandFinding { project: PROJECT, number, area: name.into(), why: b"Scope".as_slice().into() };
    assert_eq!(w.d.prepare_hand_finding(filer, hand(b"core")).unwrap().row.area.as_deref(), Some(b"core".as_slice()));
    for refused in [
        w.d.prepare_file_finding(&w.env.limits, w.env.wall, filer, call(b"stale")),
        w.d.prepare_hand_finding(filer, hand(b"stale")),
    ] {
        let why = refused.expect_err("the file drops stale names");
        assert!(matches!(why, FindingRefusal::NoArea(_)));
        assert_eq!(
            why.words(PROJECT, number, b"stale").as_ref(),
            b"no area stale in project 5; its areas: store, core"
        );
    }

    let refused = w.advance(PATH, b"areas = false\n");
    w.trigger(Some(refused));
    w.settle();
    assert!(w.revision().refused.is_some());
    assert_eq!(w.d.project_areas(PROJECT), from_file);

    let empty = w.advance(PATH, b"# No areas\n");
    w.trigger(Some(empty));
    w.settle();
    let areas = w.d.project_areas(PROJECT);
    assert_eq!(areas.source.unwrap().revision.commit, empty);
    assert!(areas.areas.is_empty(), "an empty file overrides kind 14 too");
}

#[test]
fn an_unreadable_retained_area_file_falls_back_and_is_reported_once() {
    const PATH: &[u8] = temper_protocol_temper_dir::AREAS_TOML;
    const BAD: &[u8] = b"areas = false\n";
    let mut w = World::new(31, vec![file(PATH, BAD)]);
    let commit = w.tip();
    w.restart(Some(DotTemperRevision {
        project: PROJECT,
        number: 1,
        home: REPO,
        commit: Some(commit),
        method: true,
        delivery_hook: false,
        files: Box::new([DotTemperFile { path: PATH.into(), bytes: BAD.into() }]),
        observed: 1,
        refused: None,
    }));
    w.settle();
    assert_eq!(w.unreadable_areas, [(PROJECT, commit)]);
    assert!(w.d.project_areas(PROJECT).source.is_none());
    w.trigger(None);
    w.settle();
    assert!(w.d.project_areas(PROJECT).source.is_none());
    assert_eq!(w.unreadable_areas, [(PROJECT, commit)]);
}
