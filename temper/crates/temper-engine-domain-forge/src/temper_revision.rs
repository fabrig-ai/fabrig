//! Whole reads of the project's home (temper/docs/design/domain/forge/temper-dir.md, 2–3).
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Read, Repository};
use skein_lib::{Decimal, Env, List, Map, Queue, Set, Time, Token, Wall, bytes, len_u64};
use temper_protocol_temper_dir::{Fault, Reading, Touch, Verdict};

use crate::{
    Domain, DotTemperFile, DotTemperRefusal, DotTemperRevision, InForce, Key, Limits, Request, Role, TemperStock,
    effect_words,
};

const WORDS: usize = 1024;

impl Domain {
    /// Replace the volatile bounds used at the next judgement, without triggering a read.
    pub fn give_deployment_charters(&mut self, charters: crate::DeploymentCharters) {
        if *self.deployment_charters != charters {
            *self.deployment_charters = charters;
            self.charter_revision = self.charter_revision.saturating_add(1);
        }
    }

    #[must_use]
    pub fn deployment_charters(&self) -> &crate::DeploymentCharters {
        &self.deployment_charters
    }

    /// Each forge the project can push to, in writable repository order,
    /// with the host of its first repository.
    #[must_use]
    pub fn writable_forges(&self, project: u32) -> Box<[(u16, &[u8])]> {
        let repositories = self.writable_repositories(project);
        let capacity = u32::try_from(repositories.len()).expect("bounded repositories");
        let mut seen = Set::with_capacity(capacity);
        let mut forges = List::with_capacity(capacity);
        for repository in repositories {
            let forge = repository.provider.forge;
            if seen.insert(forge).expect("one entry per writable forge") {
                forges.push((forge, repository.host.as_ref())).expect("bounded writable forges");
            }
        }
        forges.into_boxed()
    }
}

#[derive(Hash, Debug)]
struct Pending {
    project: u32,
    home: Repository,
    branch: Box<[u8]>,
    observed: u64,
    tree: Option<Tree>,
    ask: Option<Read>,
    poll: Option<Movement>,
    again: bool,
}

#[derive(Hash, Debug)]
struct Tree {
    commit: Commit,
    reading: Reading,
}

#[derive(Clone, Copy, Hash, Debug)]
struct Watch {
    home: Repository,
    tip: Commit,
    at: Time,
}

#[derive(Hash, Debug)]
enum Movement {
    Tip(Commit),
    Paths { before: Commit, after: Commit },
}

#[derive(Hash, Debug)]
struct Retry {
    home: Repository,
    at: Time,
}

// An absent entry is unread; an entry without a stock cause takes the row.
#[derive(Hash, Debug)]
struct Taken {
    home: Repository,
    stock: Option<TemperStock>,
}

#[derive(Hash, Debug)]
pub(crate) struct State {
    pub(crate) rows: Map<u32, DotTemperRevision>,
    in_force: Map<u32, Taken>,
    provisional: Map<Repository, Token>,
    stamped: Map<u32, u64>,
    read_good: Set<u32>,
    reads: Map<Token, Pending>,
    retries: Map<u32, Retry>,
    watches: Map<u32, Watch>,
}

impl State {
    pub(crate) fn new(limits: &Limits) -> Self {
        Self {
            rows: Map::with_capacity(limits.judge_projects),
            in_force: Map::with_capacity(limits.judge_projects),
            provisional: Map::with_capacity(limits.repositories),
            stamped: Map::with_capacity(limits.judge_projects),
            read_good: Set::with_capacity(limits.judge_projects),
            reads: Map::with_capacity(limits.judge_projects),
            retries: Map::with_capacity(limits.judge_projects),
            watches: Map::with_capacity(limits.judge_projects),
        }
    }

    pub(crate) fn reading(&self, owner: Token) -> bool {
        self.reads.contains_key(&owner)
    }

    #[cfg(test)]
    pub(crate) fn has_pending_read(&self) -> bool {
        !self.reads.is_empty()
    }

    fn observed(&self, project: u32) -> u64 {
        match self.rows.get(&project) {
            Some(row) => row.observed,
            None => 0,
        }
    }
}

impl Domain {
    /// The retained repository revision, including observations before the first good read.
    #[must_use]
    pub fn temper_revision(&self, project: u32) -> Option<&DotTemperRevision> {
        self.temper_revisions.rows.get(&project)
    }

    /// The project's home `.temper/` in force; `temper_revision` stays the stored record.
    #[must_use]
    pub fn temper_in_force(&self, project: u32) -> InForce<'_> {
        let Some(home) = self.home(project) else { return InForce::Unread };
        let Some(taken) = self.temper_revisions.in_force.get(&project) else { return InForce::Unread };
        if taken.home != home.provider {
            return InForce::Unread;
        }
        if let Some(stock) = &taken.stock {
            return InForce::Stock(stock);
        }
        InForce::Revision(self.temper_revision(project).expect("a revision in force was taken"))
    }

    /// The current home's revision in force, when it holds a landing file.
    #[must_use]
    pub fn home_landing_revision(&self, project: u32) -> Option<&DotTemperRevision> {
        let InForce::Revision(revision) = self.temper_in_force(project) else { return None };
        revision.commit?;
        revision.landing_file()?;
        Some(revision)
    }

    /// The next retained revision in project order, for the root's start.
    #[must_use]
    pub fn next_temper_revision(&self, after: u32) -> Option<&DotTemperRevision> {
        let first = after.checked_add(1)?;
        let (_, row) = self.temper_revisions.rows.range(first..).next()?;
        Some(row)
    }
}

pub(crate) fn provisional(d: &mut Domain, repository: Repository, request: Token) {
    d.temper_revisions.provisional.insert(repository, request).expect("one mark per adopted repository");
}

pub(crate) fn forget(d: &mut Domain, repository: Repository) {
    d.temper_revisions.provisional.remove(&repository);
}

pub(crate) fn adopted(d: &mut Domain, env: &Env<Limits>, home: Repository, request: Token, out: &mut Queue<Request>) {
    if d.temper_revisions.provisional.get(&home) != Some(&request) {
        return;
    }
    forget(d, home);
    let Some(row) = d.repository(home) else { return };
    if row.home && row.role != Role::Context {
        read(d, env, row.project, None);
    } else {
        retire(d, home, out);
    }
}

fn home(d: &Domain, project: u32) -> Option<&crate::Repository> {
    let row = d.home(project)?;
    d.configured(row.provider.forge)?;
    if row.role == Role::Context || d.temper_revisions.provisional.contains_key(&row.provider) {
        return None;
    }
    Some(row)
}

fn is_home(d: &Domain, project: u32, repository: Repository) -> bool {
    if let Some(row) = home(d, project) {
        return row.provider == repository;
    }
    false
}

/// Judge the kept trees before fresh reads, without writing any observation.
pub(crate) fn restore(d: &mut Domain, wall: Wall, out: &mut Queue<Request>) {
    let since = d.restore_started.unwrap_or(wall);
    let mut in_force = Map::with_capacity(d.temper_revisions.rows.capacity());
    let mut ways = List::with_capacity(crate::MARKED);
    let mut stock_ask = false;
    for (&project, row) in &d.temper_revisions.rows {
        let Some(commit) = row.commit else { continue };
        if row.number == 0 || !is_home(d, project, row.home) {
            continue;
        }
        let verdict = d.judge_temper_revision(row, d.deployment_charters());
        let stock = if let Some(words) = fault_words(&verdict) {
            stock_ask = true;
            ways.push(temper_engine_domain_ways::subject(project)).expect("bounded ways marks");
            if ways.room() == 0 {
                out.push(Request::Marked { tasks: ways.into_boxed() });
                ways = List::with_capacity(crate::MARKED);
            }
            Some(TemperStock { commit, words, since })
        } else {
            None
        };
        in_force.insert(project, Taken { home: row.home, stock }).expect("one per kept revision");
    }
    d.temper_revisions.in_force = in_force;
    if !ways.is_empty() {
        out.push(Request::Marked { tasks: ways.into_boxed() });
    }
    if stock_ask {
        mark_approvals(out);
    }
}

pub(crate) fn restart(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    for (&project, row) in &d.temper_revisions.rows {
        if let Some(commit) = row.commit
            && let Some(file) = crate::findings::areas_bytes(row)
            && temper_protocol_temper_dir::read_areas(file).is_err()
        {
            out.push(Request::UnreadableAreas { project, commit });
        }
    }
    let mut projects = List::with_capacity(d.repositories.len());
    for (_, row) in &d.repositories {
        if row.home && !projects.as_slice().contains(&row.project) {
            projects.push(row.project).expect("one project per home");
        }
    }
    for project in projects.into_boxed() {
        read(d, env, project, None);
    }
}

pub(crate) fn watches_branch(d: &Domain, repository: Repository, branch: &[u8]) -> bool {
    let Some(row) = d.repository(repository) else { return false };
    row.landing.as_ref() == branch && is_home(d, row.project, repository)
}

pub(crate) fn landed(d: &mut Domain, env: &Env<Limits>, repository: Repository, branch: &[u8], tip: Option<Commit>) {
    if watches_branch(d, repository, branch) {
        let project = d.repository(repository).expect("watched home").project;
        read(d, env, project, tip);
    }
}

pub(crate) fn touched(files: Option<&[Box<[u8]>]>, behind: bool) -> bool {
    if behind {
        return true;
    }
    let Some(files) = files else { return true };
    match temper_protocol_temper_dir::touched(files, true) {
        Touch::Ci | Touch::Method | Touch::Temper | Touch::Unknown => true,
        Touch::None => false,
    }
}

fn read(d: &mut Domain, env: &Env<Limits>, project: u32, tip: Option<Commit>) {
    queue(d, env, project, tip, None);
}

fn queue(d: &mut Domain, env: &Env<Limits>, project: u32, tip: Option<Commit>, poll: Option<Movement>) {
    if d.stopping {
        return;
    }
    let Some(row) = home(d, project) else { return };
    for (owner, pending) in &d.temper_revisions.reads {
        if pending.project == project {
            let owner = *owner;
            d.temper_revisions.reads.get_mut(&owner).expect("in-flight project read").again = true;
            return;
        }
    }
    let repository = row.provider;
    let branch = row.landing.clone();
    let Some(sequence) = d.sequence.checked_add(1) else { return };
    if sequence >= 1_u64 << 60_u32 {
        return;
    }
    if !d.temper_revisions.rows.contains_key(&project)
        && d.temper_revisions.rows.len() == d.temper_revisions.rows.capacity()
    {
        return;
    }
    let last = d.temper_revisions.stamped.get(&project).copied().unwrap_or(0).max(d.temper_revisions.observed(project));
    let Some(observed) = last.checked_add(1) else { return };
    if d.temper_revisions.stamped.insert(project, observed).is_err() {
        return;
    }
    d.temper_revisions.retries.remove(&project);
    d.temper_revisions.watches.remove(&project);
    d.sequence = sequence;
    let owner = Token::new(sequence | (1_u64 << 60_u32));
    let (tree, read) = match tip {
        Some(commit) => {
            let tree = tree(d, env, repository, commit);
            let read = tree.reading.next().expect("a new tree asks for its root");
            (Some(tree), read)
        }
        None => (None, Read::Branch { branch: branch.clone() }),
    };
    let pending = Pending { project, home: repository, branch, observed, tree, ask: Some(read), poll, again: false };
    d.temper_revisions.reads.insert(owner, pending).expect("one read per observed project");
}

fn tree(d: &Domain, env: &Env<Limits>, repository: Repository, commit: Commit) -> Tree {
    let reading = crate::workflows::temper_reading(d, env, repository, commit).expect("watched home is configured");
    Tree { commit, reading }
}

fn next(d: &Domain) -> Option<Token> {
    if d.temper_revisions.reads.is_empty() || !d.room_for_revision_read() {
        return None;
    }
    let mut next = None;
    for (owner, pending) in &d.temper_revisions.reads {
        pending.ask.as_ref()?;
        if next.is_none() {
            next = Some(*owner);
        }
    }
    next
}

pub(crate) fn ready(d: &Domain) -> bool {
    next(d).is_some()
}

pub(crate) fn resume(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some(owner) = next(d) else { return };
    let ready = d.temper_revisions.reads.get(&owner).expect("waiting read");
    if !watches_branch(d, ready.home, &ready.branch) {
        d.temper_revisions.reads.remove(&owner);
        return;
    }
    let pending = d.temper_revisions.reads.get_mut(&owner).expect("waiting read");
    let repository = pending.home;
    let read = pending.ask.take().expect("waiting read has an ask");
    crate::domain::child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}

pub(crate) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    result: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let Some(mut pending) = d.temper_revisions.reads.remove(&owner) else { return };
    let project = pending.project;
    let same = watches_branch(d, pending.home, &pending.branch)
        && d.repository(pending.home).expect("watched home").project == project;
    if !d.stopping && same && pending.observed > d.temper_revisions.observed(project) {
        let result = match pending.poll.take() {
            Some(Movement::Tip(before)) => match result {
                Ok(Answer::Commit(after)) if before == after => {
                    rearm(d, env, &pending, after);
                    return;
                }
                Ok(Answer::Commit(after)) => {
                    pending.ask = Some(Read::Compare { before, after });
                    pending.poll = Some(Movement::Paths { before, after });
                    d.temper_revisions.reads.insert(owner, pending).expect("poll retains its place");
                    return;
                }
                other => other,
            },
            Some(Movement::Paths { before, after }) => {
                if let Ok(Answer::Compare { before: from, after: to, changed, files, behind, .. }) = &result
                    && *from == before
                    && *to == after
                    && *changed == len_u64(files.len())
                    && !touched(Some(files), *behind > 0)
                {
                    rearm(d, env, &pending, after);
                    return;
                }
                Ok(Answer::Commit(after))
            }
            None => result,
        };
        let mut error = None;
        if let Some(tree) = &mut pending.tree {
            if tree.reading.take(&result).is_err() {
                error = Some(result.err().unwrap_or(Error::InvalidAnswer));
            }
        } else if let Ok(Answer::Commit(commit)) = result {
            pending.tree = Some(tree(d, env, pending.home, commit));
        } else {
            error = Some(result.err().unwrap_or(Error::InvalidAnswer));
        }
        if let Some(error) = error {
            let commit = match &pending.tree {
                Some(tree) => Some(tree.commit),
                None => None,
            };
            let refused = refusal(commit, pending.observed, effect_words::error_words(error));
            take(d, env, &pending, Observation::Failed(refused), out);
            if !pending.again {
                let retry = Retry { home: pending.home, at: env.now.saturating_add(env.limits.client.backoff) };
                d.temper_revisions.retries.insert(project, retry).expect("one retry per observed project");
            }
        } else if let Some(tree) = &pending.tree {
            if let Some(next) = tree.reading.next() {
                pending.ask = Some(next);
                d.temper_revisions.reads.insert(owner, pending).expect("read retains its place");
                return;
            }
            let judged =
                crate::domain::temper_dir::judge_tree(d, pending.home, &tree.reading, &env.limits, Some(&tree.reading));
            let tip = tree.commit;
            let method = judged.method;
            let observation = match judgement(&tree.reading, judged) {
                Ok(good) => Observation::Good(tip, good),
                Err(words) => Observation::Fault(tip, words),
            };
            take(d, env, &pending, observation, out);
            if method {
                watch(d, env, &pending, tip);
            }
        }
    }
    if pending.again {
        read(d, env, project, None);
    }
}

struct Good {
    method: bool,
    delivery_hook: bool,
    files: Box<[DotTemperFile]>,
    warnings: Box<[Fault]>,
}

fn judgement(reading: &Reading, verdict: Verdict) -> Result<Good, Box<[u8]>> {
    if verdict.method
        && let Some(words) = fault_words(&verdict)
    {
        return Err(words);
    }
    let method_files = reading.method_files();
    let mut files = List::with_capacity(u32::try_from(method_files.len()).expect("bounded method files"));
    for file in method_files {
        files.push(DotTemperFile { path: file.path, bytes: file.bytes }).expect("one row per method file");
    }
    Ok(Good {
        method: verdict.method,
        delivery_hook: reading.delivery_hook(),
        files: files.into_boxed(),
        warnings: verdict.warnings,
    })
}

pub(crate) fn fault_words(verdict: &Verdict) -> Option<Box<[u8]>> {
    let first = verdict.faults.first()?;
    let after = len_u64(verdict.faults.len()).saturating_add(u64::from(verdict.more)).saturating_sub(1);
    let count = Decimal::of(after);
    let suffix = if after == 0 { Box::default() } else { bytes::concat(&[b" (and ", count.as_bytes(), b" more)"]) };
    Some(diagnostic_words(first, &suffix))
}

fn diagnostic_words(first: &Fault, suffix: &[u8]) -> Box<[u8]> {
    let line = Decimal::of(u64::from(first.line));
    let number = if first.line == 0 { Box::default() } else { bytes::concat(&[b":", line.as_bytes()]) };
    let path_room = WORDS.saturating_sub(suffix.len()).saturating_sub(number.len()).saturating_sub(2);
    let path = prefix(&first.path, path_room);
    let why = prefix(&first.why, path_room.saturating_sub(path.len()));
    bytes::concat(&[path, &number, b": ", why, suffix])
}

pub(crate) fn refusal(commit: Option<Commit>, observed: u64, words: Box<[u8]>) -> DotTemperRefusal {
    let words = if words.len() > WORDS { bytes::copy_of(prefix(&words, WORDS)) } else { words };
    DotTemperRefusal { commit, observed, words }
}

fn prefix(words: &[u8], room: usize) -> &[u8] {
    words.get(..words.len().min(room)).expect("prefix is within the slice")
}

enum Observation {
    Good(Commit, Good),
    Fault(Commit, Box<[u8]>),
    Failed(DotTemperRefusal),
}

fn take(d: &mut Domain, env: &Env<Limits>, pending: &Pending, observation: Observation, out: &mut Queue<Request>) {
    let project = pending.project;
    let mut old_areas = None;
    let mut changed = false;
    let mut ways_moved = false;
    let next = match &observation {
        Observation::Good(_, good) => {
            let in_force = d.temper_in_force(project);
            changed = match in_force {
                InForce::Revision(row) => differs(row, pending, good),
                InForce::Stock(_) | InForce::Unread => true,
            };
            ways_moved = changed;
            if changed {
                old_areas = Some(d.project_areas(project));
            }
            Some(Taken { home: pending.home, stock: None })
        }
        Observation::Fault(commit, words) => {
            let in_force = d.temper_in_force(project);
            let since = match in_force {
                InForce::Revision(_) => None,
                InForce::Unread => {
                    ways_moved = true;
                    Some(env.wall)
                }
                InForce::Stock(stock) => Some(stock.since),
            };
            if let Some(since) = since {
                let stock = TemperStock { commit: *commit, words: words.clone(), since };
                changed = in_force != InForce::Stock(&stock);
                Some(Taken { home: pending.home, stock: Some(stock) })
            } else {
                None
            }
        }
        Observation::Failed(_) => None,
    };
    let mut row = d.temper_revisions.rows.remove(&project).unwrap_or(DotTemperRevision {
        project,
        number: 0,
        home: pending.home,
        commit: None,
        method: false,
        delivery_hook: false,
        files: Box::default(),
        observed: 0,
        refused: None,
    });
    let previous = row.number;
    let previous_home = row.home;
    row.observed = pending.observed;
    match observation {
        Observation::Good(commit, good) => {
            if differs(&row, pending, &good) {
                row.number = row.number.saturating_add(1);
                row.home = pending.home;
                row.commit = Some(commit);
                row.method = good.method;
                row.delivery_hook = good.delivery_hook;
                row.files = good.files;
            }
            row.refused = None;
            let first_good = d.temper_revisions.read_good.insert(project).expect("one mark per observed project");
            if (first_good || row.number != previous) && !good.warnings.is_empty() {
                let repository = d.repository(pending.home).expect("accepted observation of the home");
                log_warnings(repository, &commit, &good.warnings, out);
            }
        }
        Observation::Fault(commit, words) => row.refused = Some(refusal(Some(commit), row.observed, words)),
        Observation::Failed(refused) => row.refused = Some(refused),
    }
    d.temper_revisions.rows.insert(project, row.clone()).expect("one revision per observed project");
    if let Some(taken) = next {
        d.temper_revisions.in_force.insert(project, taken).expect("one per observed project");
    }
    let old_areas = match old_areas {
        Some(before) if areas_moved(&before, &d.project_areas(project)) => Some(before.areas),
        Some(_) | None => None,
    };
    let moved = row.number != previous;
    out.push(Request::SaveTemperRevision { row, moved, ways_moved, old_areas });
    if ways_moved {
        take_landing_rules(d, env, project, previous_home, pending.home, out);
    }
    if changed {
        mark_approvals(out);
    }
}

fn differs(row: &DotTemperRevision, pending: &Pending, good: &Good) -> bool {
    row.number == 0
        || row.home != pending.home
        || row.method != good.method
        || row.delivery_hook != good.delivery_hook
        || row.files != good.files
}

fn mark_approvals(out: &mut Queue<Request>) {
    out.push(Request::Marked { tasks: Box::new([crate::APPROVALS_SUBJECT]) });
}

fn take_landing_rules(
    d: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    previous_home: Repository,
    home: Repository,
    out: &mut Queue<Request>,
) {
    use crate::landing::project_file;
    let rules = if let Some(revision) = d.home_landing_revision(project)
        && let Some(bytes) = revision.landing_file()
    {
        let file = temper_protocol_temper_dir::read_landing_file(bytes).expect("the taken tree was judged");
        Some(project_file::rules(project, file.rules))
    } else {
        None
    };
    if previous_home != home {
        d.held_rules.file_projects.remove(&project);
    }
    d.keep_file_rules(env, project, rules, out);
}

fn log_warnings(repository: &crate::Repository, commit: &Commit, warnings: &[Fault], out: &mut Queue<Request>) {
    let hex = crate::commit_text(commit);
    let commit = hex.get(..12).expect("commit has twelve digits");
    for warning in warnings {
        let words = diagnostic_words(warning, b"");
        let line = bytes::concat(&[&repository.owner, b"/", &repository.name, b" at ", commit, b": ", &words]);
        out.push(Request::StartupWarning { line });
    }
}

fn areas_moved(before: &crate::AreasInForce, after: &crate::AreasInForce) -> bool {
    // A revision of other method files does not move the areas.
    let before_home = match before.source {
        Some(source) => Some(source.home),
        None => None,
    };
    let after_home = match after.source {
        Some(source) => Some(source.home),
        None => None,
    };
    before_home != after_home || before.areas != after.areas
}

// Only a home known to have method has its own branch observer. Its tip
// does not consume a shared watch place or write the task branch-head cache.
fn watch(d: &mut Domain, env: &Env<Limits>, pending: &Pending, tip: Commit) {
    let at = d.poll_at(env, pending.home);
    d.temper_revisions
        .watches
        .insert(pending.project, Watch { home: pending.home, tip, at })
        .expect("at most one watch per revision");
}

fn rearm(d: &mut Domain, env: &Env<Limits>, pending: &Pending, tip: Commit) {
    watch(d, env, pending, tip);
    if pending.again {
        read(d, env, pending.project, None);
    }
}

pub(crate) fn hinted(d: &mut Domain, env: &Env<Limits>, hint: &skein_forge::api::Hint) {
    let branch = match &hint.change {
        skein_forge::api::Change::Branch(branch) | skein_forge::api::Change::BranchMoved { branch, .. } => branch,
        skein_forge::api::Change::Item(_) | skein_forge::api::Change::Commit(_) => return,
    };
    if !watches_branch(d, hint.repository, branch) {
        return;
    }
    let project = d.repository(hint.repository).expect("home branch").project;
    if let Some(watch) = d.temper_revisions.watches.get_mut(&project) {
        watch.at = watch.at.min(env.now.saturating_add(env.limits.client.hinted));
    }
}

pub(crate) fn deadline(d: &Domain) -> Option<Time> {
    let mut next: Option<Time> = None;
    for (_, watch) in &d.temper_revisions.watches {
        next = skein_lib::earliest(next, Some(watch.at));
    }
    for (_, retry) in &d.temper_revisions.retries {
        next = Some(match next {
            Some(at) => at.min(retry.at),
            None => retry.at,
        });
    }
    next
}

pub(crate) fn fire(d: &mut Domain, env: &Env<Limits>) {
    let mut due = List::with_capacity(d.temper_revisions.retries.len());
    for (project, retry) in &d.temper_revisions.retries {
        if retry.at <= env.now {
            due.push((*project, retry.home)).expect("one retry per project");
        }
    }
    for (project, repository) in due.into_boxed() {
        d.temper_revisions.retries.remove(&project);
        if is_home(d, project, repository) {
            read(d, env, project, None);
        }
    }
    let mut due = List::with_capacity(d.temper_revisions.watches.len());
    for (project, watch) in &d.temper_revisions.watches {
        if watch.at <= env.now {
            due.push((*project, *watch)).expect("one poll per project");
        }
    }
    for (project, watch) in due.into_boxed() {
        d.temper_revisions.watches.remove(&project);
        if is_home(d, project, watch.home) {
            queue(d, env, project, None, Some(Movement::Tip(watch.tip)));
        }
    }
}

pub(crate) fn retire(d: &mut Domain, repository: Repository, out: &mut Queue<Request>) {
    forget(d, repository);
    let mut taken = None;
    for (project, state) in &d.temper_revisions.in_force {
        if state.home == repository {
            taken = Some(*project);
            break;
        }
    }
    if let Some(project) = taken {
        d.temper_revisions.in_force.remove(&project);
        mark_project(project, out);
    }
    let mut watched = None;
    for (project, watch) in &d.temper_revisions.watches {
        if watch.home == repository {
            watched = Some(*project);
            break;
        }
    }
    if let Some(project) = watched {
        d.temper_revisions.watches.remove(&project);
    }
    let mut reads = List::with_capacity(d.temper_revisions.reads.len());
    for (owner, pending) in &d.temper_revisions.reads {
        if pending.home == repository {
            reads.push(*owner).expect("one owner per read");
        }
    }
    for owner in reads.into_boxed() {
        d.temper_revisions.reads.remove(&owner);
    }
    let mut retries = List::with_capacity(d.temper_revisions.retries.len());
    for (project, retry) in &d.temper_revisions.retries {
        if retry.home == repository {
            retries.push(*project).expect("one retry per project");
        }
    }
    for project in retries.into_boxed() {
        d.temper_revisions.retries.remove(&project);
    }
}

fn mark_project(project: u32, out: &mut Queue<Request>) {
    out.push(Request::Marked {
        tasks: Box::new([temper_engine_domain_ways::subject(project), crate::APPROVALS_SUBJECT]),
    });
}

pub(crate) fn erase_project(d: &mut Domain, project: u32, out: &mut Queue<Request>) {
    if let Some(taken) = d.temper_revisions.in_force.remove(&project)
        && taken.stock.is_some()
    {
        mark_project(project, out);
    }
    crate::landing::project_file::erase(d, project);
    d.temper_revisions.watches.remove(&project);
    d.temper_revisions.stamped.remove(&project);
    d.temper_revisions.read_good.remove(&project);
    d.temper_revisions.retries.remove(&project);
    let mut reading = None;
    for (owner, pending) in &d.temper_revisions.reads {
        if pending.project == project {
            reading = Some(*owner);
            break;
        }
    }
    if let Some(owner) = reading {
        d.temper_revisions.reads.remove(&owner);
    }
    if d.temper_revisions.rows.remove(&project).is_some() {
        out.push(Request::Erase { key: Key::DotTemperRevision { project } });
    }
}
