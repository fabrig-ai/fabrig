//! The Work page's ordered window (temper/docs/design/client/pages/piece.md, 4).
mod projection;
mod stream;

use super::{End, Ending};
use crate::Address;
use crate::pages::{self, Request, activity};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::{Told, contract as c};
use skein_lib::{Duration, List, Map, Queue, Set, Time, Wall};
use stream::{Event, Key, Reply, Source, Stream};

const WINDOW: u32 = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Title {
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
}

#[derive(Debug)]
pub(super) struct Context {
    pub project: u32,
    pub task: u64,
    pub party: Option<u64>,
    pub ready: bool,
    pub head: Subject,
    pub direct: Map<u64, Subject>,
    pub trail: Map<u64, Title>,
}

impl Context {
    fn same(&self, other: &Self) -> bool {
        self.project == other.project
            && self.task == other.task
            && self.party == other.party
            && self.ready == other.ready
            && self.head == other.head
            && self.direct.iter().eq(other.direct.iter())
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
    reopened: bool,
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
            reopened: false,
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
        let changed = match &self.context {
            Some(held) => !held.same(&context),
            None => true,
        };
        self.context = Some(context);
        if changed || marked {
            self.dirty = true;
            self.reopened = false;
        }
        // A newly discovered part or changed link must be included before publishing.
        let ready = match &self.build {
            Some(build) => build.ready,
            None => false,
        };
        if changed || (self.dirty && ready) {
            self.restart(out);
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
                build.unblock();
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
        let Some(pos) = build.pending(*handle) else { return false };
        let stream = build.all.get_mut(pos).expect("owned history stream");
        let context = self.context.as_ref().expect("an open history's scope");
        stream.handle = None;
        match stream.source.reply(page, context, stream) {
            Reply::Page { rows, after } => {
                for event in rows.into_boxed() {
                    if let Some(outcome) = projection::outcome(&event, context) {
                        build.outcomes.insert(event.key.task, outcome).expect("one ending per change");
                    }
                    stream.rows.push(event);
                }
                stream.finish_page(after);
            }
            Reply::Unavailable => stream.finish_page(None),
            Reply::Busy => {
                stream.blocked = true;
                self.backoff(now);
            }
            Reply::Expired => {
                self.restart(out);
                if self.reopened {
                    // Back off if even the replacement snapshot expired.
                    self.backoff(now);
                    return true;
                }
                self.reopened = true;
            }
        }
        self.advance(next, out);
        true
    }

    fn advance(&mut self, next: &mut u64, out: &mut Queue<Request>) {
        let Some(context) = &self.context else { return };
        let Some(build) = &mut self.build else { return };
        match build.advance(context, self.want, next, out) {
            Progress::Waiting | Progress::Blocked => {}
            Progress::Ready => {
                if context.ready {
                    self.lines.clear();
                    for line in build.lines.as_slice().iter().take(skein_lib::usize_of(self.want)) {
                        self.lines.push(line.clone()).expect("visible timeline window");
                    }
                    self.more = build.lines.len() > self.want;
                    self.outcomes = build.outcomes.clone();
                    self.reopened = false;
                    self.wait = activity::READ_FIRST;
                    self.retry_at = None;
                }
                if self.dirty {
                    self.restart(out);
                    self.advance(next, out);
                }
            }
        }
    }
}

#[derive(Debug)]
struct Build {
    all: List<Stream>,
    lines: List<Line>,
    outcomes: Map<u64, Outcome>,
    endings: Set<(u64, Ending)>,
    operations: Set<projection::Operation>,
    /// Position of this minute's combined delegate starts in the visible order.
    starts: Option<(u64, u32)>,
    ready: bool,
}

#[derive(Clone, Copy)]
enum Progress {
    Waiting,
    Blocked,
    Ready,
}

impl Build {
    fn new(context: &Context) -> Self {
        let mut all = List::uncapped();
        for source in [Source::Jig, Source::Reds] {
            all.push(Stream::new(source)).expect("history sources");
        }
        if context.head.forge {
            all.push(Stream::new(Source::Forge(context.task))).expect("piece change");
        }
        for (task, subject) in &context.direct {
            if subject.forge {
                all.push(Stream::new(Source::Forge(*task))).expect("direct change");
            }
        }
        all.push(stream::fallback(context)).expect("local ending facts");
        Self {
            all,
            lines: List::uncapped(),
            outcomes: Map::uncapped(),
            endings: Set::with_capacity(u32::MAX),
            operations: Set::with_capacity(u32::MAX),
            starts: None,
            ready: false,
        }
    }

    fn pending(&self, handle: jig_client::Handle) -> Option<u32> {
        for (pos, stream) in self.all.iter().enumerate() {
            if stream.handle == Some(handle) {
                return u32::try_from(pos).ok();
            }
        }
        None
    }

    fn leave(&self, out: &mut Queue<Request>) {
        for stream in &self.all {
            if let Some(handle) = stream.handle {
                pages::unwatch(handle, out);
            }
        }
    }

    fn unblock(&mut self) {
        for stream in self.all.iter_mut() {
            stream.blocked = false;
        }
    }

    /// Admit at most one change-history read at once, independently of Jig and reds.
    fn load(
        &mut self,
        context: &Context,
        lookahead: Option<Source>,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> Progress {
        let mut forge = true;
        let mut progress = Progress::Ready;
        for stream in &self.all {
            if let Source::Forge(_) = stream.source
                && stream.handle.is_some()
            {
                forge = false;
            }
        }
        for stream in self.all.iter_mut() {
            let source = stream.source;
            if stream.ended || (!stream.rows.is_empty() && Some(source) != lookahead) {
                continue;
            }
            if stream.blocked {
                if let Progress::Ready = progress {
                    progress = Progress::Blocked;
                }
                continue;
            }
            progress = Progress::Waiting;
            if stream.handle.is_some() {
                continue;
            }
            if let Source::Forge(_) = source {
                if !forge {
                    continue;
                }
                forge = false;
            }
            stream.read(context, next, out);
        }
        progress
    }

    fn advance(&mut self, context: &Context, want: u32, next: &mut u64, out: &mut Queue<Request>) -> Progress {
        self.ready = false;
        loop {
            // A lookahead line proves there is more. But a group already being
            // drawn is not sealed until every source has left its minute.
            let head = self.head();
            if self.lines.len() > want && self.starts.is_none() {
                break;
            }
            let progress = self.load(context, None, next, out);
            if let Progress::Waiting | Progress::Blocked = progress {
                return progress;
            }
            let Some((pos, key)) = head else {
                self.starts = None;
                break;
            };
            let minute = key.wall.0.as_secs() / 60;
            if let Some((held, _)) = self.starts
                && held != minute
            {
                self.starts = None;
                if self.lines.len() > want {
                    break;
                }
            }
            if let Some(forge) = self.ending_lookahead(pos, key) {
                return self.load(context, Some(forge), next, out);
            }
            let event = self.all.get_mut(pos).expect("ordered head's source").rows.pop().expect("ordered head");
            self.project(event, context);
        }
        self.ready = true;
        Progress::Ready
    }

    fn head(&self) -> Option<(u32, Key)> {
        let mut head = None;
        for (pos, stream) in self.all.iter().enumerate() {
            if let Some(event) = stream.head()
                && !older(head, event.key)
            {
                head = Some((u32::try_from(pos).expect("source list position"), event.key));
            }
        }
        head
    }

    fn ending_lookahead(&self, pos: u32, key: Key) -> Option<Source> {
        let head = self.all.get(pos)?.head()?;
        if !head.is_fallback_end() || self.outcomes.contains_key(&key.task) {
            return None;
        }
        let forge = Source::Forge(key.task);
        for stream in &self.all {
            if stream.source == forge && !stream.ended {
                return Some(forge);
            }
        }
        None
    }

    fn project(&mut self, event: Event, context: &Context) {
        use projection::Projected;
        let wall = event.key.wall.0;
        let task = event.key.task;
        match projection::line(event, context, &self.outcomes) {
            Projected::Skip => {}
            Projected::Line(kind) => self.push(wall, kind, None),
            Projected::End { kind, state, commit } => {
                if self.endings.insert((task, state)).expect("one line per ending of a task") {
                    self.push(wall, kind, commit);
                }
            }
            Projected::Check { operation, kind } => {
                if self.operations.insert(operation).expect("one check line per set") {
                    self.push(wall, kind, None);
                }
            }
            Projected::Start(title) => {
                if let Some((_, pos)) = self.starts
                    && let Some(Line { kind: Kind::PartsStarted { parts }, .. }) = self.lines.get_mut(pos)
                {
                    parts.push(title).expect("first starts in this minute");
                } else {
                    let pos = self.lines.len();
                    let mut parts = List::uncapped();
                    parts.push(title).expect("first start in this minute");
                    self.push(wall, Kind::PartsStarted { parts }, None);
                    self.starts = Some((wall.as_secs() / 60, pos));
                }
            }
        }
    }

    fn push(&mut self, wall: Wall, kind: Kind, commit: Option<[u8; 7]>) {
        self.lines.push(Line { wall, kind, commit }).expect("ordered timeline line");
    }
}

fn older(head: Option<(u32, Key)>, key: Key) -> bool {
    match head {
        Some((_, best)) => best <= key,
        None => false,
    }
}

const fn newest(wall: Wall) -> Reverse<Wall> {
    Reverse(wall)
}
