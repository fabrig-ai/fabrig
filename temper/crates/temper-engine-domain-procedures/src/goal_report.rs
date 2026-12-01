//! Closer reports from their fenced note ranges, held only while the read is live.
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core_vocabulary::notes;
use skein_lib::{Duration, Env, List, Map, Token, Wall};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_closer as c;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_store::{CoreRange, Key, Range, Record};
/// An observation can serve the containment and CI reads of one offered step.
/// A dependency admitted during a read invalidates it even if that work ends
/// before the read answers. Dependencies are retained in admission order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct At {
    pub step: u64,
    pub dependencies: usize,
}

#[derive(Hash, Debug)]
struct Observation {
    at: At,
    delay: Option<Duration>,
    state: Observed,
}

#[derive(Hash, Debug)]
enum Observed {
    Reading(Token),
    Read(c::ReportFields),
    Failed,
    Waiting(Wall),
}

#[derive(Hash, Debug)]
pub struct Flight {
    task: u64,
    scope: notes::Scope,
    phase: Phase,
    newest: Option<Newest>,
}

#[derive(Hash, Debug)]
struct Newest {
    changed: Wall,
    name: u64,
    fields: c::ReportFields,
}

#[derive(Hash, Debug)]
enum Phase {
    Index { after: Option<u64> },
    Entries { names: List<(u64, u32)>, at: u32, after: Option<u64> },
}

#[derive(Hash, Debug)]
pub struct Reports {
    observations: Map<u64, Observation>,
}
impl Default for Reports {
    fn default() -> Self {
        Self { observations: Map::uncapped() }
    }
}
impl Reports {
    pub fn begin(&mut self, task: u64, at: At, waiter: Option<Token>) {
        let delay = match self.observations.remove(&task) {
            Some(previous) => previous.delay,
            None => None,
        };
        let state = match waiter {
            Some(waiter) => Observed::Reading(waiter),
            None => Observed::Failed,
        };
        self.observations.insert(task, Observation { at, delay, state }).expect("one observation per live closer");
    }
    #[must_use]
    pub fn waiting(&self, task: u64) -> bool {
        if let Some(observation) = self.observations.get(&task)
            && let Observed::Waiting(_) = observation.state
        {
            true
        } else {
            false
        }
    }
    pub fn forget(&mut self, task: u64) -> Option<Token> {
        if let Some(observation) = self.observations.remove(&task)
            && let Observed::Reading(waiter) = observation.state
        {
            Some(waiter)
        } else {
            None
        }
    }
    pub fn finish(&mut self, waiter: Token, task: u64, answer: Result<c::ReportFields, ()>) -> bool {
        let Some(observation) = self.observations.get_mut(&task) else { return false };
        let Observed::Reading(owner) = observation.state else { return false };
        if owner != waiter {
            return false;
        }
        observation.state = match answer {
            Ok(fields) => {
                observation.delay = None;
                Observed::Read(fields)
            }
            Err(()) => Observed::Failed,
        };
        true
    }
}
impl Flight {
    #[must_use]
    pub fn new(task: u64, scope: notes::Scope) -> Self {
        Self { task, scope, phase: Phase::Index { after: None }, newest: None }
    }
    #[must_use]
    pub fn task(&self) -> u64 {
        self.task
    }
    #[expect(
        clippy::result_unit_err,
        reason = "the archive handoff only distinguishes a readable range from an unreadable one"
    )]
    pub fn accept(
        &mut self,
        rows: Box<[Record]>,
        next: Option<Key>,
        limits: &notes::Limits,
    ) -> Result<Option<Range>, ()> {
        match &self.phase {
            Phase::Index { after } => {
                let after = *after;
                index(self, rows, next, after, limits)
            }
            Phase::Entries { .. } => entry(self, rows, next, limits),
        }
    }
    #[must_use]
    pub fn into_fields(self) -> c::ReportFields {
        match self.newest {
            Some(newest) => newest.fields,
            None => c::ReportFields::empty(),
        }
    }
}

pub fn observed(
    reports: &mut Reports,
    forge: &mut forge::Domain,
    env: &Env<Limits>,
    task: u64,
    at: At,
) -> Option<c::ReportRead> {
    let Some(observation) = reports.observations.get_mut(&task) else { return Some(c::ReportRead::Unread) };
    match &observation.state {
        Observed::Reading(_) => None,
        Observed::Read(fields) if observation.at == at => Some(c::ReportRead::Read(fields.clone())),
        Observed::Read(_) => Some(c::ReportRead::Unread),
        Observed::Failed => {
            let client = &env.limits.forge.client;
            let delay = match observation.delay {
                Some(previous) => Duration::from_nanos(previous.as_nanos().saturating_mul(2)),
                None => client.backoff,
            };
            let delay = delay.min(client.poll_max);
            let until = Wall::from_nanos(env.wall.as_nanos().saturating_add(delay.as_nanos()));
            observation.delay = Some(delay);
            observation.state = Observed::Waiting(until);
            forge.wait_change(&env.with(env.limits.forge), task, Some(until));
            Some(c::ReportRead::Failed)
        }
        Observed::Waiting(until) => {
            // An unrelated wake does not shorten a failed read's wait.
            if env.wall < *until { Some(c::ReportRead::Failed) } else { Some(c::ReportRead::Unread) }
        }
    }
}

#[must_use]
pub fn index_range(scope: &notes::Scope, after: Option<u64>) -> Range {
    Range::Core(CoreRange::ApplicationNotes(notes::Range::Lines { scope: scope.clone(), after }))
}

fn index(
    flight: &mut Flight,
    rows: Box<[Record]>,
    next: Option<Key>,
    after: Option<u64>,
    limits: &notes::Limits,
) -> Result<Option<Range>, ()> {
    let mut last = after;
    let mut names = List::with_capacity(u32::try_from(rows.len()).expect("bounded note page"));
    for row in rows {
        let Record::Core(core::Record::Notes(notes::Record::Line(line))) = row else { return Err(()) };
        if line.scope != flight.scope || !notes::valid_line(&line, limits) || Some(line.name) <= last {
            return Err(());
        }
        last = Some(line.name);
        if line.description.starts_with(c::REPORT_OPENING) {
            names.push((line.name, line.revision)).expect("no more matches than lines");
        }
    }
    let after = if next.is_some() {
        if last == after {
            return Err(());
        }
        last
    } else {
        None
    };
    flight.phase = Phase::Entries { names, at: 0, after };
    Ok(next_range(flight))
}

#[expect(clippy::manual_map, reason = "step code matches optional note range bounds without closures")]
fn entry(
    flight: &mut Flight,
    rows: Box<[Record]>,
    next: Option<Key>,
    limits: &notes::Limits,
) -> Result<Option<Range>, ()> {
    let Phase::Entries { names, at, .. } = &mut flight.phase else { unreachable!("entry load has a name") };
    let &(name, revision) = names.get(*at).expect("requested candidate");
    if next.is_some() || rows.len() != 1 {
        return Err(());
    }
    let Some(Record::Core(core::Record::Notes(notes::Record::Entry(entry)))) = rows.into_iter().next() else {
        return Err(());
    };
    if entry.name != name
        || entry.scope != flight.scope
        || entry.revision != revision
        || !entry.description.starts_with(c::REPORT_OPENING)
        || !notes::valid_entry(&entry, limits)
    {
        return Err(());
    }
    let newer = match &flight.newest {
        Some(previous) => (entry.changed, name) > (previous.changed, previous.name),
        None => true,
    };
    if newer {
        let left = match c::goal_left(&entry.body) {
            Some(line) => Some(skein_lib::bytes::copy_of(line)),
            None => None,
        };
        let asked = match c::goal_asked(&entry.body) {
            Some(block) => Some(skein_lib::bytes::copy_of(block)),
            None => None,
        };
        flight.newest = Some(Newest { changed: entry.changed, name, fields: c::ReportFields { left, asked } });
    }
    *at = at.checked_add(1).expect("bounded candidate index");
    Ok(next_range(flight))
}

fn next_range(flight: &mut Flight) -> Option<Range> {
    let Phase::Entries { names, at, after } = &flight.phase else { unreachable!("candidate page selected") };
    if let Some(&(name, _revision)) = names.get(*at) {
        return Some(Range::Core(CoreRange::ApplicationNotes(notes::Range::Entry { name })));
    }
    let after = (*after)?;
    flight.phase = Phase::Index { after: Some(after) };
    Some(index_range(&flight.scope, Some(after)))
}
