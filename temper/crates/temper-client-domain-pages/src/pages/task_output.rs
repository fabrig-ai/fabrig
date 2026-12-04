//! A job's process list and the selected output window (temper/docs/design/client/pages/task-output.md, 2–4).

mod window;

use super::{
    Request,
    activity::{self, Asking},
    task::{ReadEnd, unwatch},
};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Readout, contract as c};
use skein_lib::{List, Queue, Time};
use window::Window;

const PROCESSES: u32 = 256;
type Process = (u64, u32);

/// The answer to a list or output read (temper/docs/design/client/pages/task-output.md, 2–3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadState {
    Unanswered,
    Ready,
    Gone,
    Failed,
}

/// What is held for a job's task page (temper/docs/design/client/pages/task-output.md, 2–4).
#[derive(Debug)]
pub struct Output {
    task: u64,
    list: Processes,
    log: Log,
    frontier: Option<c::OutputFrontier>,
    phase: Phase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Live,
    Finishing,
    Ended,
}

/// The selected process (temper/docs/design/client/pages/task-output.md, 3).
#[derive(Debug)]
pub struct Shown {
    place: c::OutputProcess,
    chosen: bool,
    state: ReadState,
    window: Window,
    quiet: Option<Demand>,
}

#[derive(Debug)]
struct Log {
    handle: Handle,
    asking: Asking,
    asked_for: Demand,
    shown: Option<Shown>,
    navigation: Option<Navigate>,
    bytes: u64,
}

/// What can have moved the selected process past the held tail. An empty answer
/// to a read issued before a delivery does not settle that delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Demand {
    Live(Option<c::OutputFrontier>),
    Later,
    Final,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Navigate {
    Show { attempt: u64, process: u32 },
    Older,
    Newer,
    Latest,
}

impl Navigate {
    pub(super) fn for_act(act: &super::Act) -> Option<Self> {
        if *act == super::Act::Older {
            Some(Self::Older)
        } else if *act == super::Act::Newer {
            Some(Self::Newer)
        } else if *act == super::Act::Latest {
            Some(Self::Latest)
        } else if let super::Act::ShowProcess { attempt, process } = act {
            Some(Self::Show { attempt: *attempt, process: *process })
        } else {
            None
        }
    }
}

impl Shown {
    /// The process's latest read place, including its attempt and process numbers
    /// (temper/docs/design/client/pages/task-output.md, 2–3).
    #[must_use]
    pub const fn place(&self) -> &c::OutputProcess {
        &self.place
    }

    /// Whether a row press chose this process (temper/docs/design/client/pages/task-output.md, 3).
    #[must_use]
    pub const fn chosen(&self) -> bool {
        self.chosen
    }

    /// The result of reading this process (temper/docs/design/client/pages/task-output.md, 3).
    #[must_use]
    pub const fn state(&self) -> ReadState {
        self.state
    }

    /// Copies the held window's records in stream order (temper/docs/design/client/pages/task-output.md, 3).
    #[must_use]
    pub fn records(&self) -> Box<[c::OutputRecord]> {
        self.window.records()
    }

    /// Whether the window holds its head (temper/docs/design/client/pages/task-output.md, 3).
    #[must_use]
    pub fn holds_head(&self) -> bool {
        self.window.holds_head()
    }

    /// Whether the window is at the following end, rather than in earlier pages
    /// (temper/docs/design/client/pages/task-output.md, 3–4).
    #[must_use]
    pub const fn holds_end(&self) -> bool {
        self.window.holds_end()
    }

    fn learn(&mut self, place: &c::OutputProcess) {
        if process_key(place) == process_key(&self.place) && freshness(place) > freshness(&self.place) {
            self.place = place.clone();
            self.quiet = None;
        }
    }
}

impl Output {
    /// Processes ordered by attempt and process, each with its freshest read place
    /// (temper/docs/design/client/pages/task-output.md, 2).
    #[must_use]
    pub fn processes(&self) -> &[c::OutputProcess] {
        self.list.held.as_slice()
    }

    /// Whether there were more than the list could hold (temper/docs/design/client/pages/task-output.md, 2).
    #[must_use]
    pub const fn processes_cut(&self) -> bool {
        self.list.cut
    }

    /// The list's read state (temper/docs/design/client/pages/task-output.md, 2).
    #[must_use]
    pub const fn processes_state(&self) -> ReadState {
        self.list.state
    }

    /// The process on display (temper/docs/design/client/pages/task-output.md, 3).
    #[must_use]
    pub const fn shown(&self) -> Option<&Shown> {
        self.log.shown.as_ref()
    }

    /// Whether a read of the shown process is out (temper/docs/design/client/pages/task-output.md, 3–4).
    #[must_use]
    pub const fn reading(&self) -> bool {
        self.log.asking.reading()
    }

    /// The live frontier; an ended document or watch has none (temper/docs/design/client/pages/task-output.md, 4).
    #[must_use]
    pub const fn frontier(&self) -> Option<c::OutputFrontier> {
        self.frontier
    }

    #[must_use]
    pub fn is_ended(&self) -> bool {
        self.phase != Phase::Live
    }

    pub(super) fn new(task: &c::Task, list: Handle, output: Handle, bytes: u64, out: &mut Queue<Request>) -> Self {
        let ended = ended(task);
        let mut this = Self {
            task: task.chip.task,
            list: Processes::new(list),
            log: Log {
                handle: output,
                asking: Asking::new(),
                asked_for: Demand::Live(None),
                shown: None,
                navigation: None,
                bytes,
            },
            frontier: if ended { None } else { task.output },
            phase: if ended { Phase::Ended } else { Phase::Live },
        };
        this.list.refresh = true;
        this.advance(out);
        this
    }

    pub(super) fn changed(&mut self, task: &c::Task, out: &mut Queue<Request>) {
        if self.phase == Phase::Live && !ended(task) {
            self.frontier = task.output;
            self.advance(out);
        } else {
            self.finish(out);
        }
    }

    pub(super) fn finish(&mut self, out: &mut Queue<Request>) {
        if self.phase == Phase::Live {
            self.phase = Phase::Finishing;
        }
        self.frontier = None;
        self.advance(out);
    }

    pub(super) fn navigate(&mut self, navigation: Navigate, out: &mut Queue<Request>) {
        if let Navigate::Show { attempt, process } = navigation {
            if lookup(&self.list.held, (attempt, process)).is_none() {
                return;
            }
            if let Some(shown) = &mut self.log.shown
                && process_key(&shown.place) == (attempt, process)
            {
                shown.chosen = true;
                self.log.navigation = None;
                return;
            }
        }
        // A scroll of the old log must not undo a queued row press.
        if let Some(Navigate::Show { .. }) = self.log.navigation
            && (navigation == Navigate::Older || navigation == Navigate::Newer)
        {
            return;
        }
        // A Latest already out is the same request, not another jump.
        if navigation == Navigate::Latest
            && let Some(c::Read::Output { from: c::OutputFrom::End, .. }) = self.log.asking.asked()
        {
            self.log.navigation = None;
            return;
        }
        self.log.navigation = Some(navigation);
        self.advance(out);
    }

    pub(super) fn owns(&self, handle: Handle) -> bool {
        self.list.handle == handle || self.log.handle == handle
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        unwatch(self.list.handle, out);
        unwatch(self.log.handle, out);
    }

    pub(super) fn fire(&mut self, now: Time, out: &mut Queue<Request>) {
        self.list.asking.fire(now, self.list.handle, out);
        if let Some(at) = self.log.asking.next_deadline()
            && at <= now
        {
            self.log.asked_for = self.demand();
            self.log.asking.fire(now, self.log.handle, out);
        }
    }

    pub(super) const fn next_deadline(&self) -> Option<Time> {
        activity::earliest(self.list.asking.next_deadline(), self.log.asking.next_deadline())
    }

    pub(super) fn page(&mut self, now: Time, client: &Client, handle: Handle, page: Readout, out: &mut Queue<Request>) {
        let why = activity::read_end(client, &page);
        if handle == self.list.handle && self.list.asking.reading() {
            if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Processes(page))) = page {
                self.list.page(self.task, *page, out);
                if let Some(shown) = &mut self.log.shown
                    && let Some(place) = lookup(&self.list.held, process_key(&shown.place))
                {
                    shown.learn(place);
                }
            } else {
                refused(&mut self.list.asking, &mut self.list.state, why, now);
                if why == ReadEnd::Gone && self.list.loading.len() > self.list.held.len() {
                    self.list.publish(false);
                }
            }
        } else if handle == self.log.handle && self.log.asking.reading() {
            self.output_page(now, why, page);
        }
        self.advance(out);
    }

    fn output_page(&mut self, now: Time, why: ReadEnd, page: Readout) {
        let Some(c::Read::Output { from, .. }) = self.log.asking.asked() else { return };
        let Some(shown) = &mut self.log.shown else { return };
        if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Output(page))) = page
            && process_key(&page.process) == process_key(&shown.place)
            && window::advances(from, &page)
        {
            self.list.learn(&page.process);
            shown.learn(&page.process);
            let quiet = match from {
                c::OutputFrom::After(_) => page.records.is_empty(),
                c::OutputFrom::End => self.log.asked_for == Demand::Later,
                c::OutputFrom::Before(_) | c::OutputFrom::Start => false,
            };
            if quiet {
                shown.quiet = Some(self.log.asked_for);
            }
            shown.window.page(from, *page, &shown.place);
            shown.state = ReadState::Ready;
            self.log.asking.answered();
        } else {
            refused(&mut self.log.asking, &mut shown.state, why, now);
            if why == ReadEnd::Unknown {
                self.list.refresh = true;
            }
        }
    }

    fn demand(&self) -> Demand {
        if self.phase == Phase::Finishing {
            return Demand::Final;
        }
        if let Some(shown) = &self.log.shown {
            let key = process_key(&shown.place);
            if let Some(latest) = self.list.held.last()
                && process_key(latest) > key
            {
                return Demand::Later;
            }
            if let Some(frontier) = self.frontier {
                let other = frontier_key(frontier);
                if other > key {
                    return Demand::Later;
                }
                if other == key {
                    return Demand::Live(Some(frontier));
                }
            }
        }
        Demand::Live(None)
    }

    fn advance(&mut self, out: &mut Queue<Request>) {
        // A deferred retry belongs to the old selection, but an out read still
        // owns the log's handle until it answers.
        if let Some(Navigate::Show { .. }) = self.log.navigation
            && self.log.asking.next_deadline().is_some()
        {
            self.log.asking.answered();
        }
        if self.log.asking.asked().is_none() {
            self.apply_navigation(out);
        }
        if self.log.asking.asked().is_none() && !self.follow(out) {
            if self.phase == Phase::Finishing {
                self.phase = Phase::Ended;
                self.list.refresh = true;
            }
            if let Some(latest) = self.list.held.last()
                && wants_default(self.log.shown.as_ref(), latest)
            {
                self.select(latest.clone(), false, out);
            }
        }
        let missing = match self.frontier {
            Some(frontier) if lookup(&self.list.held, frontier_key(frontier)).is_none() => Some(frontier_key(frontier)),
            Some(_) | None => None,
        };
        if self.list.asking.asked().is_none()
            && (self.list.refresh || (missing.is_some() && self.list.asked_for != missing))
        {
            self.list.begin(self.task, missing, out);
        }
    }

    fn apply_navigation(&mut self, out: &mut Queue<Request>) {
        let Some(navigation) = self.log.navigation.take() else { return };
        if let Navigate::Show { attempt, process } = navigation {
            if let Some(place) = lookup(&self.list.held, (attempt, process)) {
                self.select(place.clone(), true, out);
            }
            return;
        }
        let Some(shown) = &self.log.shown else { return };
        let from = match navigation {
            Navigate::Older => {
                let Some(before) = shown.window.before() else { return };
                Some(c::OutputFrom::Before(before.clone()))
            }
            Navigate::Newer if !shown.window.holds_end() => {
                let Some(after) = shown.window.after() else { return };
                Some(c::OutputFrom::After(after.clone()))
            }
            Navigate::Latest => Some(c::OutputFrom::End),
            Navigate::Newer | Navigate::Show { .. } => None,
        };
        if let Some(from) = from {
            self.read(from, out);
        }
    }

    fn select(&mut self, place: c::OutputProcess, chosen: bool, out: &mut Queue<Request>) {
        self.log.shown = Some(Shown {
            place,
            chosen,
            state: ReadState::Unanswered,
            window: Window::new(self.log.bytes),
            quiet: None,
        });
        self.read(c::OutputFrom::End, out);
    }

    fn read(&mut self, from: c::OutputFrom, out: &mut Queue<Request>) {
        let Some(shown) = &self.log.shown else { return };
        self.log.asked_for = self.demand();
        self.log.asking.ask(
            self.log.handle,
            c::Read::Output { task: self.task, attempt: shown.place.attempt, process: shown.place.process, from },
            out,
        );
    }

    fn follow(&mut self, out: &mut Queue<Request>) -> bool {
        let Some(shown) = &self.log.shown else { return false };
        if self.phase == Phase::Ended || shown.state != ReadState::Ready || !shown.window.holds_end() {
            return false;
        }
        let demand = self.demand();
        let (reach, has_end) = shown.window.reach();
        if shown.quiet == Some(demand) || has_end {
            return false;
        }
        let announced = match demand {
            Demand::Live(Some(frontier)) => frontier.length > reach || frontier.ended,
            Demand::Live(None) => false,
            Demand::Later | Demand::Final => true,
        };
        if (announced || shown.place.length > reach || shown.place.end.is_some())
            && let Some(after) = shown.window.after()
        {
            self.read(c::OutputFrom::After(after.clone()), out);
            return true;
        }
        false
    }
}

#[derive(Debug)]
struct Processes {
    handle: Handle,
    asking: Asking,
    // Publish a list together, so its default is not an intermediate page's latest.
    held: List<c::OutputProcess>,
    loading: List<c::OutputProcess>,
    state: ReadState,
    cut: bool,
    gone: bool,
    asked_for: Option<Process>,
    refresh: bool,
}

impl Processes {
    fn new(handle: Handle) -> Self {
        Self {
            handle,
            asking: Asking::new(),
            held: List::with_capacity(PROCESSES),
            loading: List::with_capacity(PROCESSES),
            state: ReadState::Unanswered,
            cut: false,
            gone: false,
            asked_for: None,
            refresh: false,
        }
    }

    fn begin(&mut self, task: u64, missing: Option<Process>, out: &mut Queue<Request>) {
        self.loading.clear();
        self.gone = false;
        self.asked_for = missing;
        self.refresh = false;
        self.asking.ask(self.handle, c::Read::Processes { task, after: None }, out);
    }

    fn page(&mut self, task: u64, page: c::ProcessPage, out: &mut Queue<Request>) {
        let repeated = match self.asking.asked() {
            Some(c::Read::Processes { after, .. }) => page.after.is_some() && page.after == *after,
            Some(_) | None => false,
        };
        self.asking.answered();
        if repeated || (page.after.is_some() && page.processes.is_empty()) {
            self.state = ReadState::Failed;
            return;
        }
        self.gone |= page.gone;
        let mut cut = false;
        for mut place in page.processes.into_boxed() {
            if let Some(previous) = self.loading.last()
                && process_key(previous) >= process_key(&place)
            {
                self.state = ReadState::Failed;
                return;
            }
            if let Some(held) = lookup(&self.held, process_key(&place))
                && freshness(held) > freshness(&place)
            {
                place = held.clone();
            }
            if self.loading.push(place).is_err() {
                cut = true;
                break;
            }
        }
        if let Some(after) = page.after {
            if self.loading.room() > 0 {
                self.asking.ask(self.handle, c::Read::Processes { task, after: Some(after) }, out);
                return;
            }
            cut = true;
        }
        self.state = if self.gone { ReadState::Gone } else { ReadState::Ready };
        self.publish(cut);
    }

    fn publish(&mut self, cut: bool) {
        self.cut = cut;
        core::mem::swap(&mut self.held, &mut self.loading);
        self.loading.clear();
    }

    fn learn(&mut self, place: &c::OutputProcess) {
        freshen(&mut self.held, place);
        freshen(&mut self.loading, place);
    }
}

fn ended(task: &c::Task) -> bool {
    task.result.is_some() || super::chats::ended(&task.chip)
}

const fn process_key(place: &c::OutputProcess) -> Process {
    (place.attempt, place.process)
}

const fn frontier_key(frontier: c::OutputFrontier) -> Process {
    (frontier.attempt, frontier.process)
}

const fn freshness(place: &c::OutputProcess) -> (u64, bool, u64) {
    (place.length, place.end.is_some(), place.gaps)
}

#[expect(clippy::manual_find, reason = "step code uses a loop without a closure")]
fn lookup(list: &List<c::OutputProcess>, key: Process) -> Option<&c::OutputProcess> {
    for place in list {
        if process_key(place) == key {
            return Some(place);
        }
    }
    None
}

fn freshen(list: &mut List<c::OutputProcess>, place: &c::OutputProcess) {
    for held in list.iter_mut() {
        if process_key(held) == process_key(place) {
            if freshness(place) > freshness(held) {
                *held = place.clone();
            }
            return;
        }
    }
}

fn wants_default(shown: Option<&Shown>, latest: &c::OutputProcess) -> bool {
    match shown {
        Some(shown) => !shown.chosen && process_key(&shown.place) != process_key(latest),
        None => true,
    }
}

fn refused(asking: &mut Asking, state: &mut ReadState, why: ReadEnd, now: Time) {
    if why.transient() {
        *state = ReadState::Unanswered;
        asking.ended(now);
    } else {
        *state = if why == ReadEnd::Gone { ReadState::Gone } else { ReadState::Failed };
        asking.answered();
    }
}
