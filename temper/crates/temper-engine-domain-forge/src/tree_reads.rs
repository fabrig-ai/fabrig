//! Working-set walks shared by readiness and a landing (temper/docs/design/domain/forge/tree-walk.md, 2 and 5).
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error, Read, Repository};
use skein_lib::{Deadlines, Duration, Env, List, Map, Queue, Reader as Bytes, Set, Time, Token, Writer};
use temper_protocol_temper_dir::Touch;

use crate::{Domain, Limits, Request, domain, landing, walk};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Pair {
    pub(crate) repository: Repository,
    pub(crate) before: Commit,
    pub(crate) after: Commit,
}

impl Pair {
    pub(crate) fn comparison(self) -> Read {
        Read::Compare { before: self.before, after: self.after }
    }

    pub(crate) fn with_merge_base(
        mut self,
        checks: Option<crate::HeadChecks>,
        comparison: Option<&Answer>,
        pull_base: Option<Commit>,
    ) -> Self {
        let mut merge_base = None;
        if let Some(Answer::Compare { before, after, base, behind, .. }) = comparison
            && *before == self.before
            && *after == self.after
        {
            if *behind == 0 {
                return self;
            }
            merge_base = *base;
        }
        let kept = match checks {
            Some(checks) if checks.head == self.after => checks.base,
            Some(_) | None => None,
        };
        self.before = kept.or(merge_base).or(pull_base).unwrap_or(self.before);
        self
    }

    pub(crate) fn first_page(self) -> Read {
        Read::Tree { object: self.before, page: 1 }
    }
}

pub(crate) fn pull_base(pull: Option<&skein_forge::api::Pull>, head: Commit) -> Option<Commit> {
    let pull = pull?;
    if pull.commit == head { pull.merge_base } else { None }
}

/// The category has its own completeness, independent of rules' folders.
fn temper(walked: &walk::Walked) -> Touch {
    if walked.temper_whole { temper_protocol_temper_dir::touched(&walked.paths, true) } else { Touch::Unknown }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum Scope {
    Change(u64),
    Candidate(u64, u16),
    Member(u64, u16),
}

#[derive(Clone, Copy, Hash, Debug)]
struct Reader {
    owner: Token,
    scope: Scope,
}

impl Reader {
    fn live(self, d: &Domain) -> bool {
        match self.scope {
            Scope::Change(_) => d.steps.contains_key(&self.owner),
            Scope::Candidate(..) | Scope::Member(..) => d.landing.pending.contains_key(&self.owner),
        }
    }
}

/// Sorted paths share their prefix with the preceding path. The kept
/// payload doesn't charge a directory's name once per changed descendant.
#[derive(Hash, Debug)]
pub(crate) struct Kept {
    pub(crate) touch: Touch,
    pub(crate) temper_whole: bool,
    pub(crate) whole: bool,
    count: u32,
    packed: Box<[u8]>,
}

impl Kept {
    fn new(walked: &walk::Walked, bound: u64) -> Self {
        let mut size = Writer::measure(usize::try_from(bound).unwrap_or(usize::MAX));
        pack(&mut size, &walked.paths);
        let mut bytes = Writer::new(size.written());
        pack(&mut bytes, &walked.paths);
        Self {
            touch: temper(walked),
            temper_whole: walked.temper_whole,
            whole: walked.whole,
            count: u32::try_from(walked.paths.len()).expect("walked paths are bounded"),
            packed: bytes.finish(),
        }
    }

    pub(crate) fn paths(&self) -> Box<[Box<[u8]>]> {
        let mut read = Bytes::new(&self.packed);
        let mut paths = List::<Box<[u8]>>::with_capacity(self.count);
        for _ in 0..self.count {
            let prefix = read.u32().expect("packed prefix length");
            let suffix = read.u32().expect("packed suffix length");
            let prior: &[u8] = if let Some(after) = paths.last() { after } else { b"" };
            let left = prior.get(..skein_lib::usize_of(prefix)).expect("recorded common prefix");
            let right = read.bytes(suffix).expect("packed suffix");
            let mut path = Writer::new(left.len().saturating_add(right.len()));
            path.put(left).expect("measured prefix");
            path.put(right).expect("measured suffix");
            paths.push(path.finish()).expect("counted packed paths");
        }
        paths.into_boxed()
    }
}

fn pack(out: &mut Writer, paths: &[Box<[u8]>]) {
    let mut previous: &[u8] = b"";
    for path in paths {
        let mut prefix = 0_u32;
        for (before, after) in previous.iter().zip(path) {
            if before != after {
                break;
            }
            prefix = prefix.checked_add(1).expect("bounded path length");
        }
        let suffix = path.get(skein_lib::usize_of(prefix)..).expect("common prefix fits both paths");
        let len = u32::try_from(suffix.len()).expect("bounded path length");
        // Each suffix introduces names and separators from counted entries,
        // whose per-entry measurement also pays for these two lengths.
        out.put(&prefix.to_be_bytes()).expect("prefix paid for by a read entry");
        out.put(&len.to_be_bytes()).expect("length paid for by a read entry");
        out.put(suffix).expect("suffix paid for by the read entries' names");
        previous = path;
    }
}

#[derive(Hash, Debug)]
enum State {
    Walking(walk::Walk),
    Kept(Kept),
    Failed,
}

#[derive(Hash, Debug)]
struct Entry {
    pair: Pair,
    patterns: Box<[Box<[u8]>]>,
    state: State,
    waiting: List<Reader>,
    retained: u32,
}

#[derive(Hash, Debug)]
pub(crate) struct Walks {
    entries: Map<Token, Entry>,
    retries: Deadlines<Token>,
    retained: Map<Scope, Token>,
    readers: u32,
}

impl Walks {
    pub(crate) fn new(limits: &Limits) -> Self {
        let readers = limits.changes.saturating_add(limits.landings);
        let retained =
            limits.changes.saturating_add(limits.landings.saturating_mul(limits.landing_members.saturating_mul(2)));
        let entries = retained.saturating_add(limits.client.inbox);
        Self {
            entries: Map::with_capacity(entries),
            retries: Deadlines::with_capacity(entries),
            retained: Map::with_capacity(retained),
            readers,
        }
    }

    pub(crate) fn deadline(&self) -> Option<Time> {
        self.retries.next()
    }

    pub(crate) fn retry_at(&self, d: &Domain, task: u64) -> Option<Time> {
        for (id, at) in self.retries.iter() {
            if self.serves(d, id, task) {
                return Some(at);
            }
        }
        None
    }

    pub(crate) fn reading(&self, owner: Token) -> bool {
        if let Some(entry) = self.entries.get(&owner) { entry.reading() } else { false }
    }

    pub(crate) fn serves(&self, d: &Domain, owner: Token, task: u64) -> bool {
        let Some(entry) = self.entries.get(&owner) else { return false };
        for &reader in &entry.waiting {
            let needed = match reader.scope {
                Scope::Change(task) | Scope::Candidate(task, _) | Scope::Member(task, _) => task,
            };
            if needed == task && reader.live(d) {
                return true;
            }
        }
        false
    }

    pub(crate) fn result(&self, id: Token) -> Option<&Kept> {
        match &self.entries.get(&id)?.state {
            State::Kept(kept) => Some(kept),
            State::Walking(_) | State::Failed => None,
        }
    }

    pub(crate) fn for_patterns(&self, id: Token, patterns: &[Box<[u8]>]) -> Option<&Kept> {
        let entry = self.entries.get(&id)?;
        covers(&entry.patterns, patterns).then_some(())?;
        self.result(id)
    }

    fn find(&self, pair: Pair, patterns: &[Box<[u8]>]) -> Option<Token> {
        for (id, entry) in &self.entries {
            if entry.pair == pair && covers(&entry.patterns, patterns) {
                return Some(*id);
            }
        }
        None
    }

    fn keep(&mut self, scope: Scope, id: Token) {
        if self.retained.get(&scope) != Some(&id) {
            self.drop(scope);
            let entry = self.entries.get_mut(&id).expect("walk just completed");
            entry.retained = entry.retained.checked_add(1).expect("bounded scopes retain one walk each");
            self.retained.insert(scope, id).expect("one walk per change or round slot");
        }
    }

    pub(crate) fn drop(&mut self, scope: Scope) {
        if let Some(id) = self.retained.remove(&scope) {
            let entry = self.entries.get_mut(&id).expect("scope retains its walk");
            entry.retained = entry.retained.checked_sub(1).expect("removed scope retained the walk");
            self.reclaim(id);
        }
    }

    pub(crate) fn drop_round(&mut self, task: u64, members: usize) {
        for index in 0..members {
            let slot = u16::try_from(index).expect("bounded members");
            self.drop(Scope::Candidate(task, slot));
            self.drop(Scope::Member(task, slot));
        }
    }

    fn reclaim(&mut self, id: Token) {
        if let Some(entry) = self.entries.get(&id)
            && entry.retained == 0
            && entry.waiting.is_empty()
            && !entry.reading()
        {
            self.entries.remove(&id);
        }
    }
}

impl Entry {
    fn reading(&self) -> bool {
        match self.state {
            State::Walking(_) => true,
            State::Kept(_) | State::Failed => false,
        }
    }
}

pub(crate) fn patterns(mut set: Set<Box<[u8]>>) -> Box<[Box<[u8]>]> {
    let mut patterns = List::with_capacity(set.len());
    for _ in 0..set.len() {
        patterns.push(set.pop_first().expect("counted pattern")).expect("one per pattern");
    }
    patterns.into_boxed()
}

fn covers(have: &[Box<[u8]>], need: &[Box<[u8]>]) -> bool {
    for pattern in need {
        if have.binary_search(pattern).is_err() {
            return false;
        }
    }
    true
}

pub(crate) fn start(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    scope: Scope,
    pair: Pair,
    patterns: Box<[Box<[u8]>]>,
    out: &mut Queue<Request>,
) {
    let reader = Reader { owner, scope };
    if let Some(id) = d.tree_walks.find(pair, &patterns) {
        if d.tree_walks.result(id).is_some() {
            d.tree_walks.keep(scope, id);
            resume(d, env, reader, Ok(id), out);
        } else {
            d.tree_walks.drop(scope);
            let entry = d.tree_walks.entries.get_mut(&id).expect("joined walk is in flight");
            if entry.waiting.push(reader).is_err() {
                resume(d, env, reader, Err(Error::Busy), out);
            }
        }
        return;
    }
    d.tree_walks.drop(scope);
    d.sequence = d.sequence.checked_add(1).expect("read sequence");
    let id = Token::new(d.sequence | (1_u64 << 62));
    let bounds = walk::Bounds { reads: env.limits.tree_reads, bytes: env.limits.tree_bytes };
    let walk = walk::Walk::new(pair.before, pair.after, patterns.clone(), bounds);
    let mut waiting = List::with_capacity(d.tree_walks.readers);
    waiting.push(reader).expect("a live reader fits");
    let entry = Entry { pair, patterns, state: State::Walking(walk), waiting, retained: 0 };
    if d.tree_walks.entries.insert(id, entry).is_err() {
        resume(d, env, reader, Err(Error::Busy), out);
    } else {
        advance(d, env, id, Error::InvalidAnswer, out);
    }
}

pub(crate) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    id: Token,
    answer: Result<Answer, Error>,
    out: &mut Queue<Request>,
) {
    let error = answer.as_ref().err().copied().unwrap_or(Error::InvalidAnswer);
    if error == Error::Busy && !d.stopping && has_reader(d, id) {
        // A local admission refusal leaves the walk and its readers intact.
        let at = env.now.saturating_add(Duration::from_secs(1));
        d.tree_walks.retries.arm(id, at).expect("one retry per walk");
        return;
    }
    let entry = d.tree_walks.entries.get_mut(&id).expect("walk owns the tree answer");
    let State::Walking(walk) = &mut entry.state else { unreachable!("ready walks read nothing") };
    walk.answered(answer);
    advance(d, env, id, error, out);
}

pub(crate) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    for _ in 0..d.tree_walks.retries.len() {
        let Some(id) = d.tree_walks.retries.expire(env.now) else { break };
        if !has_reader(d, id) {
            d.tree_walks.entries.remove(&id);
            continue;
        }
        let entry = d.tree_walks.entries.get(&id).expect("retry belongs to a kept walk");
        let State::Walking(walk) = &entry.state else { unreachable!("only a walking entry retries") };
        let read = walk.refused_read().expect("the walk still owes the refused page");
        let repository = entry.pair.repository;
        domain::child(d, env, skein_forge_client::Event::Read { owner: id, repository, read }, out);
    }
}

fn advance(d: &mut Domain, env: &Env<Limits>, id: Token, error: Error, out: &mut Queue<Request>) {
    if d.stopping || !has_reader(d, id) {
        d.tree_walks.entries.remove(&id);
        return;
    }
    let entry = d.tree_walks.entries.get_mut(&id).expect("active walk");
    let State::Walking(walk) = &mut entry.state else { unreachable!("only walking entries advance") };
    if let Some(read) = walk.next() {
        let repository = entry.pair.repository;
        domain::child(d, env, skein_forge_client::Event::Read { owner: id, repository, read }, out);
        return;
    }
    entry.state = match walk.outcome().expect("the walk either reads or finishes") {
        walk::Outcome::Walked(walked) => State::Kept(Kept::new(walked, env.limits.tree_bytes)),
        walk::Outcome::Failed => State::Failed,
    };
    let waiting = core::mem::replace(&mut entry.waiting, List::with_capacity(0)).into_boxed();
    let result = if d.tree_walks.result(id).is_some() { Ok(id) } else { Err(error) };
    // Take all owners before resuming either chain: a continuation can start a walk.
    if result.is_ok() && !d.stopping {
        for &reader in &waiting {
            if reader.live(d) {
                d.tree_walks.keep(reader.scope, id);
            }
        }
    } else {
        d.tree_walks.reclaim(id);
    }
    for reader in waiting {
        if reader.live(d) {
            resume(d, env, reader, result, out);
        }
    }
    d.tree_walks.reclaim(id);
}

fn has_reader(d: &Domain, id: Token) -> bool {
    let entry = d.tree_walks.entries.get(&id).expect("active walk");
    for &reader in &entry.waiting {
        if reader.live(d) {
            return true;
        }
    }
    false
}

fn resume(d: &mut Domain, env: &Env<Limits>, reader: Reader, result: Result<Token, Error>, out: &mut Queue<Request>) {
    match reader.scope {
        Scope::Change(_) => domain::step_walked(d, env, reader.owner, result, out),
        Scope::Candidate(..) | Scope::Member(..) => landing::walked(d, env, reader.owner, result, out),
    }
}
