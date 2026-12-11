//! The Work page's ordered window (temper/docs/design/client/pages/piece.md, 4).
mod projection;
mod stream;

use super::{End, Ending};
use crate::Address;
use crate::pages::{self, Request, activity};
use alloc::boxed::Box;
use jig_client::{Told, contract as c};
use skein_lib::{Duration, List, Map, Queue, Set, Time, Wall};
pub(super) use stream::Red;
use stream::{Fact, Forge, Jig, Key};

const WINDOW: u32 = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Title {
    pub job: Option<u32>,
    pub title: Box<[u8]>,
    /// A known title can survive the loss of its link target.
    pub address: Option<Address>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing {
    pub branch: Option<Box<[u8]>>,
    pub landing_branch: Option<bool>,
    pub commit: Option<[u8; 7]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub wall: Wall,
    pub kind: Kind,
    pub commit: Option<[u8; 7]>,
}

/// The renderer owns the sentences, local clock and links' presentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Started { by_you: bool, chat: Option<Title> },
    PlannedBy { requester: Option<Title> },
    PartsPlanned { count: u32, titles: List<Title> },
    PartsAdded { parts: List<Title> },
    PlanningStarted,
    PartsStarted { parts: List<Title> },
    Ended { part: Option<Title>, state: Ending, by_you: bool, branch: Option<Box<[u8]>> },
    NeedAsked { asker: Option<Title>, question: c::TimelineQuestion },
    NeedAnswered { by_you: bool, choice: Option<Box<[u8]>> },
    Words { by_you: bool, snippet: Option<Box<[u8]>> },
    Amended { by_you: bool, by: Option<Title> },
    Held { by_you: bool, why: c::HoldCategory },
    Released { by_you: bool },
    Ready { part: Option<Title> },
    Conflict { part: Option<Title>, branch: Option<Box<[u8]>>, earlier: bool },
    Resolved { part: Option<Title>, branch: Option<Box<[u8]>>, earlier: bool },
    ChecksStarted { part: Option<Title> },
    ChecksPassed { part: Option<Title> },
    RedFiled { piece: Option<Title>, tests: Option<u32> },
    RedCleared { piece: Option<Title> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dot {
    Start,
    Step,
    Good,
    Ask,
    You,
    Red,
    Aside,
}

impl Kind {
    #[must_use]
    pub const fn dot(&self) -> Dot {
        match self {
            Self::Started { .. } => Dot::Start,
            Self::NeedAsked { .. } => Dot::Ask,
            Self::NeedAnswered { by_you: true, .. }
            | Self::Words { by_you: true, .. }
            | Self::Amended { by_you: true, .. }
            | Self::Held { by_you: true, .. }
            | Self::Released { by_you: true } => Dot::You,
            Self::Ended { state: Ending::Landed | Ending::Done, .. }
            | Self::ChecksPassed { .. }
            | Self::RedCleared { .. } => Dot::Good,
            Self::Conflict { .. } | Self::RedFiled { .. } | Self::Ended { state: Ending::Failed, .. } => Dot::Red,
            Self::Ended { state: Ending::SetAside | Ending::Closed, .. } => Dot::Aside,
            Self::PlannedBy { .. }
            | Self::PartsPlanned { .. }
            | Self::PartsAdded { .. }
            | Self::PlanningStarted
            | Self::PartsStarted { .. }
            | Self::Ended { state: Ending::Ended, .. }
            | Self::NeedAnswered { by_you: false, .. }
            | Self::Words { by_you: false, .. }
            | Self::Amended { by_you: false, .. }
            | Self::Held { by_you: false, .. }
            | Self::Released { by_you: false }
            | Self::Ready { .. }
            | Self::Resolved { .. }
            | Self::ChecksStarted { .. } => Dot::Step,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Subject {
    pub title: Title,
    pub forge: bool,
    pub end: Option<End>,
    pub closed_by: Option<u64>,
}

#[derive(Debug)]
pub(super) struct Context {
    pub project: u32,
    pub task: u64,
    pub party: Option<u64>,
    pub ready: bool,
    pub head: Subject,
    pub made_at: Wall,
    pub making: Kind,
    pub reds: List<Red>,
    pub direct: Map<u64, Subject>,
    pub trail: Map<u64, Title>,
}

impl Context {
    fn same_reads(&self, other: &Self) -> bool {
        self.project == other.project
            && self.task == other.task
            && self.ready == other.ready
            && self.head.forge == other.head.forge
            && self.direct.iter().eq(other.direct.iter())
    }

    fn same(&self, other: &Self) -> bool {
        self.same_reads(other)
            && self.party == other.party
            && self.head == other.head
            && self.made_at == other.made_at
            && self.making == other.making
            && self.reds == other.reds
            && self.trail.iter().eq(other.trail.iter())
    }

    fn subject(&self, task: u64) -> Option<&Subject> {
        if task == self.task { Some(&self.head) } else { self.direct.get(&task) }
    }
}

/// Preserve the published window while a new snapshot replaces it.
#[derive(Debug)]
pub struct Timeline {
    context: Option<Context>,
    build: Option<Build>,
    lines: List<Line>,
    outcomes: Map<u64, Outcome>,
    want: u32,
    more: bool,
    dirty: bool,
    retry_at: Option<Time>,
    wait: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Landed { at: Wall, landing: Landing },
    SetAside { at: Wall },
}

impl Outcome {
    pub(super) const fn landing(&self) -> Option<&Landing> {
        match self {
            Self::Landed { landing, .. } => Some(landing),
            Self::SetAside { .. } => None,
        }
    }

    pub(super) fn refine(&self, old: End) -> End {
        match self {
            Self::Landed { at, landing } => {
                End { state: Ending::Landed, at: Some(*at), commit: landing.commit.or(old.commit) }
            }
            Self::SetAside { at } => End { state: Ending::SetAside, at: Some(*at), commit: None },
        }
    }
}

impl Timeline {
    pub(super) fn new() -> Self {
        Self {
            context: None,
            build: None,
            lines: List::uncapped(),
            outcomes: Map::uncapped(),
            want: WINDOW,
            more: false,
            dirty: false,
            retry_at: None,
            wait: activity::READ_FIRST,
        }
    }

    #[must_use]
    pub fn lines(&self) -> &[Line] {
        self.lines.as_slice()
    }

    #[must_use]
    pub const fn more(&self) -> bool {
        self.more
    }

    pub(super) fn outcome(&self, task: u64) -> Option<&Outcome> {
        self.outcomes.get(&task)
    }

    pub(super) fn sync(&mut self, context: Context, marked: bool, next: &mut u64, out: &mut Queue<Request>) {
        let (reads_changed, changed) = match &self.context {
            Some(held) => (!held.same_reads(&context), !held.same(&context)),
            None => (true, true),
        };
        self.context = Some(context);
        self.dirty |= marked;
        let ready = match &self.build {
            Some(build) => build.ready,
            None => false,
        };
        if reads_changed || (self.dirty && ready) {
            self.restart(out);
        }
        if changed || marked {
            self.advance(next, out);
        }
    }

    pub(in crate::pages) fn earlier(&mut self, next: &mut u64, out: &mut Queue<Request>) {
        if !self.more {
            return;
        }
        // Repeated clicks while one window is loading do not stack demand.
        if self.want == self.lines.len() {
            self.want = self.want.saturating_add(WINDOW);
        }
        self.advance(next, out);
    }

    pub(super) const fn next_deadline(&self) -> Option<Time> {
        self.retry_at
    }

    pub(super) fn fire(&mut self, now: Time, next: &mut u64, out: &mut Queue<Request>) {
        if let Some(at) = self.retry_at
            && at <= now
        {
            self.retry_at = None;
            if let Some(build) = &mut self.build {
                build.jig.retry();
                build.forge.blocked = false;
            }
            self.advance(next, out);
        }
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        if let Some(build) = &self.build {
            build.leave(out);
        }
    }

    fn restart(&mut self, out: &mut Queue<Request>) {
        self.leave(out);
        self.build = match &self.context {
            Some(context) if context.ready => Some(Build::new(context)),
            Some(_) | None => None,
        };
        self.dirty = false;
        self.retry_at = None;
    }

    fn backoff(&mut self, now: Time) {
        if self.retry_at.is_none() {
            self.retry_at = Some(now.saturating_add(self.wait));
            self.wait = self.wait.saturating_mul(2).min(activity::READ_MOST);
        }
    }

    pub(super) fn told(&mut self, now: Time, told: &Told, next: &mut u64, out: &mut Queue<Request>) -> bool {
        let Told::Page { handle, page } = told else { return false };
        let Some(build) = &mut self.build else { return false };
        let context = self.context.as_ref().expect("an open history's scope");
        if build.jig.handle == Some(*handle) {
            build.jig.page(page, context.task, &mut build.facts);
        } else if build.forge.handle == Some(*handle) {
            build.forge.page(page, context, &mut build.facts);
        } else {
            return false;
        }
        if build.jig.blocked || build.forge.blocked {
            self.backoff(now);
        }
        self.advance(next, out);
        true
    }

    fn advance(&mut self, next: &mut u64, out: &mut Queue<Request>) {
        let Some(context) = &self.context else { return };
        let Some(build) = &mut self.build else { return };
        build.ready = false;
        if !build.jig.started {
            build.jig.read(context.task, next, out);
        }
        if build.forge.load(context.project, next, out) || build.jig.handle.is_some() || build.jig.blocked {
            return;
        }
        let window = ordered(&build.facts, context, self.want);
        if build.jig.after.is_some() && window.needs_earlier(build.jig.oldest) {
            build.jig.read(context.task, next, out);
            return;
        }
        self.more = window.more || build.jig.after.is_some();
        self.lines = window.lines;
        self.outcomes = window.outcomes;
        build.ready = true;
        self.wait = activity::READ_FIRST;
        self.retry_at = None;
        if self.dirty {
            self.restart(out);
            self.advance(next, out);
        }
    }
}

#[derive(Debug)]
struct Build {
    jig: Jig,
    forge: Forge,
    facts: Map<Key, Fact>,
    ready: bool,
}

impl Build {
    fn new(context: &Context) -> Self {
        Self { jig: Jig::new(), forge: Forge::new(context), facts: Map::uncapped(), ready: false }
    }

    fn leave(&self, out: &mut Queue<Request>) {
        for handle in [self.jig.handle, self.forge.handle].into_iter().flatten() {
            pages::unwatch(handle, out);
        }
    }
}

struct Window {
    lines: List<Line>,
    outcomes: Map<u64, Outcome>,
    cutoff: Option<Key>,
    last_start: Option<u64>,
    more: bool,
}

impl Window {
    fn needs_earlier(&self, oldest: Option<Key>) -> bool {
        let (Some(cutoff), Some(oldest)) = (self.cutoff, oldest) else { return true };
        // This is a demand boundary, not a validation of either page's order.
        cutoff > oldest || self.last_start == Some(oldest.wall.0.as_secs() / 60)
    }
}

fn ordered(facts: &Map<Key, Fact>, context: &Context, want: u32) -> Window {
    let mut outcomes = Map::uncapped();
    for (key, fact) in facts {
        if let Fact::Forge(event) = fact
            && !outcomes.contains_key(&key.task)
            && let Some(outcome) = projection::outcome(event, context)
        {
            outcomes.insert(key.task, outcome).expect("one ending per change");
        }
    }
    let mut window = Window { lines: List::uncapped(), outcomes, cutoff: None, last_start: None, more: false };
    let mut endings = Set::with_capacity(u32::MAX);
    let mut operations = Set::with_capacity(u32::MAX);
    let mut starts = None;
    let local = stream::local(context);
    let mut remote = facts.iter().peekable();
    let mut local = local.iter().peekable();
    loop {
        let entry = match (remote.peek(), local.peek()) {
            (Some((a, _)), Some((b, _))) if a < b => remote.next(),
            (Some(_) | None, Some(_)) => local.next(),
            (Some(_), None) => remote.next(),
            (None, None) => break,
        };
        let (key, fact) = entry.expect("one source has a fact");
        let wall = key.wall.0;
        let line = match projection::line(key.task, fact, context, &window.outcomes) {
            projection::Projected::Skip => continue,
            projection::Projected::Line(kind) => Line { wall, kind, commit: None },
            projection::Projected::End { kind, commit } => {
                if !endings.insert(key.task).expect("one end per task") {
                    continue;
                }
                Line { wall, kind, commit }
            }
            projection::Projected::Check { operation, kind } => {
                if !operations.insert(operation).expect("one check line per operation") {
                    continue;
                }
                Line { wall, kind, commit: None }
            }
            projection::Projected::Start(title) => {
                let minute = wall.as_secs() / 60;
                if let Some((held, pos)) = starts
                    && minute == held
                    && let Some(Line { kind: Kind::PartsStarted { parts }, .. }) = window.lines.get_mut(pos)
                {
                    parts.push(title).expect("first starts in this minute");
                    continue;
                }
                let mut parts = List::uncapped();
                parts.push(title).expect("first start in this minute");
                if !window.more && window.lines.len() < want {
                    starts = Some((minute, window.lines.len()));
                    window.last_start = Some(minute);
                }
                Line { wall, kind: Kind::PartsStarted { parts }, commit: None }
            }
        };
        if window.lines.len() < want {
            window.lines.push(line).expect("ordered timeline line");
            if window.lines.len() == want {
                window.cutoff = Some(*key);
            }
        } else {
            window.more = true;
            // Look no further than the first hidden line, unless a visible
            // start could still get another title from this minute.
            if window.last_start != Some(wall.as_secs() / 60) {
                break;
            }
        }
    }
    window
}
