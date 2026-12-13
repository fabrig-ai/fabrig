//! One chat borrows its task and retains jig's bounded conversation projection
//! (temper/docs/design/client/pages/README.md and temper/docs/design/client/pages/chat/conversation.md, 2).
//! Resumes kept windows (temper/docs/design/client/tui/pages/kept-chats.md, 3).
mod copy;
pub(super) use copy::attend;
pub use copy::{ACCEPTS, Accept, Accepted, Copy, accept_answer, standing_offers};
pub mod document;
pub mod doing;
mod ended;
pub mod files;
mod request;
mod talking;
#[cfg(test)]
mod tests;
mod views;
use super::{Act, Request, activity::Asking, delegation};
use crate::pages::Root;
use crate::{Limits, limits::Opening, owner::Owner};
use alloc::boxed::Box;
use document::{Document, Mode, NoteWrite};
use jig_client::{
    Client, Handle, Key, Latest, Readable, Readout, Told, Watchable, contract as c,
    thread::{
        Kept, Reading, Thread,
        window::{Edge, End},
    },
};
use skein_lib::{Env, List, Map, Queue, Time, Wall};

pub(super) fn asking(client: &Client, task: &c::Task) -> bool {
    match latest(client, super::me_handle()) {
        Some(Latest::Jig(c::Delivery::Me(me))) => super::chats::asking(me, task.project, &task.chip.executor),
        Some(Latest::Jig(_) | Latest::Family(_)) | None => false,
    }
}

fn writing_tool(text: Option<&c::RunText>) -> Option<c::Text> {
    Some(text?.writing.as_ref()?.tool.clone())
}
fn run_began(text: Option<&c::RunText>) -> Option<Wall> {
    text?.began
}
pub use talking::Talking;
pub use views::Shown;

/// The older edge of the terminal's retained conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Earlier {
    Start,
    More,
    Bounded,
    Failed,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FirstHistory {
    Reading,
    Failed,
    Ready,
}

/// How far a chat opened from a kept window has caught up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatchUp {
    /// From opening until the task's document first comes.
    Checking,
    /// While the tail is read, until it meets the kept end or replaces the window.
    Loading,
    /// After a lasting failure of that read, until a later read of the end succeeds.
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sending {
    Message,
    Stop,
    Resume,
    Seen,
    Close,
}

/// What keeps Enter from sending this chat's composer (temper/docs/design/client/tui/pages/chat.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendBlock {
    Reading,
    LastMessage,
    Uploading,
    TaskRefused,
    NoMessage,
    NoFiles,
    Over { over: u64 },
    InvalidWords,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SendMode {
    Composer,
    Files,
    Supplied,
}
/// Each card's read follows the conversation's waits (client/pages/README.md, client/pages/settings.md, 2).
#[derive(Debug)]
struct CardRead {
    handle: Handle,
    asking: Asking,
    departed: bool,
}
// One fallback for the linked goal (temper/docs/design/client/pages/chat/document.md, 1).
#[derive(Debug)]
enum GoalRead {
    Unasked,
    Pending,
    Answered(Option<Box<c::Chip>>),
}
#[derive(Debug)]
enum CurrentCall {
    Making(Box<c::CurrentCall>),
    Writing(Box<c::CurrentCall>),
}

/// What a chat waits on (temper/docs/design/client/tui/pages/waiting.md, 3).
#[derive(Debug)]
pub struct Waited<'a> {
    /// Reconciled live delegates, named or not, and the offer's landing if awaited.
    pub count: u32,
    /// Live delegates in the order that most needs the person, then the offer's landing.
    pub named: List<NamedWait<'a>>,
}

#[derive(Clone, Copy, Debug)]
pub enum NamedWait<'a> {
    Delegate(WaitedDelegate<'a>),
    Landing(OfferLanding),
}

impl NamedWait<'_> {
    /// The task the wait's list row opens.
    #[must_use]
    pub const fn task(&self) -> u64 {
        match self {
            Self::Delegate(delegate) => delegate.task.chip.task,
            Self::Landing(landing) => landing.change,
        }
    }
}

/// The reported landing wait, read from Jig's task document or first wait on a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfferLanding {
    pub offer: u64,
    pub change: u64,
    pub since: Wall,
}

impl OfferLanding {
    #[must_use]
    pub fn from_wait(task: u64, wait: &c::Wait) -> Option<Self> {
        use c::waits::Bound;
        use temper_client_protocol_wire::waits::{COPY_LANDING, THING_OFFER};
        if wait.task != task || wait.kind != c::WaitKind::Step {
            return None;
        }
        let things = match &wait.object {
            c::WaitObject::Procedure { step: COPY_LANDING, things } => things,
            c::WaitObject::Procedure { .. }
            | c::WaitObject::Entry { .. }
            | c::WaitObject::Question { .. }
            | c::WaitObject::Task(_)
            | c::WaitObject::Resource { .. }
            | c::WaitObject::Run(_)
            | c::WaitObject::News { .. } => return None,
        };
        let change = match wait.bound {
            Bound::None(c::Unbounded::Behind(change)) => change,
            Bound::At { .. }
            | Bound::None(
                c::Unbounded::NoDeadline | c::Unbounded::Standing | c::Unbounded::OperatorHold | c::Unbounded::Outage,
            ) => return None,
        };
        for thing in things {
            if thing.what == THING_OFFER {
                return Some(Self { offer: thing.number, change, since: wait.since });
            }
        }
        None
    }

    #[must_use]
    pub fn in_task(task: &c::Task) -> Option<Self> {
        for wait in &task.waits {
            if let Some(landing) = Self::from_wait(task.chip.task, wait) {
                return Some(landing);
            }
        }
        None
    }
}

type OrderedDelegates<'a> = Map<(u8, core::cmp::Reverse<Wall>, u64), WaitedDelegate<'a>>;

#[derive(Clone, Copy, Debug)]
pub struct WaitedDelegate<'a> {
    pub task: &'a c::Task,
    pub tag: delegation::Tag<'a>,
    /// The delegate's phase is a person's, and its executor is the signed-in person.
    pub you: bool,
}

#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "departures are private to the chat refresh and exposed as a slice")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "document reading flags and a confirmed restart have independent lifecycles"
)]
pub struct Chat {
    pub mode: Mode,
    talking: Option<Talking>,
    pub restarting: bool,
    pub decided: Option<(u64, Wall)>,
    pub departed_proposal: Option<u64>,
    decisions: List<(Handle, c::ProposalKey)>,
    pub draft: Option<Document>,
    pub writing: bool,
    write_up: Option<Key>,
    asked_at: Option<Wall>,
    writing_tool: Option<c::Text>,
    run_began: Option<Wall>,
    // Keep run evidence even after paging moves it out of the conversation window.
    ran: bool,
    doing: doing::Held,
    pub wanted: bool,
    pub shown: Option<u32>,
    pub shown_count: u64,
    draft_read: Handle,
    goal_read: Handle,
    request: request::Reader,
    copy: Option<copy::Watching>,
    ended: Option<ended::Ended>,
    goal_watched: Option<u64>,
    goal_task: GoalRead,
    draft_asking: Asking,
    draft_project: Option<u32>,
    draft_out: bool,
    notes_seen: (u64, u32, u64),
    pub task: u64,
    pub document: Handle,
    pub activity: Handle,
    /// The latest activity read refusal, retained only for diagnostics.
    pub last_read_none: Option<c::ReadNone>,
    pub run: Option<Handle>,
    asking: Asking,
    current_run: Option<Box<c::RunState>>,
    // Draft reads follow the run state's note call, not the streamed snapshot.
    run_state_notes: bool,
    current_call: Option<CurrentCall>,
    pub next: u64,
    pub thread: Thread,
    to_end: u64,
    initial_pages: u32,
    opening: Opening,
    first_history: FirstHistory,
    history_window: u64,
    earlier_failed: bool,
    catch_up: Option<CatchUp>,
    discard_on_leave: bool,
    pub words: Box<[u8]>,
    files: files::Files,
    pub beyond: u64,
    pub composer_focus: u64,
    /// The proposal "Change something" was pressed on, until something is sent or it is decided (client/pages/settings.md, 2).
    pub change_asked: Option<c::ProposalKey>,
    pub pending: List<(Key, Sending)>,
    pub outcome: Option<jig_client::Outcome>,
    pub outcome_kind: Option<Sending>,
    /// Highest reply number this page has asked to mark seen, even if refused.
    pub seen: u64,
    pub cards: List<super::inbox::Card>,
    card_reads: List<CardRead>,
    views: views::Views,
    pub delegations: List<delegation::Delegation>,
    departures: List<c::ObjectKey>,
    pub closing: Option<c::Ask>,
    pub final_task: Option<Box<c::Task>>,
    reading_final_task: bool,
}
impl Chat {
    /// The first message's bytes and whether they are whole (client/view.md, 4).
    #[must_use]
    pub fn request<'a>(&'a self, client: &'a Client) -> Option<(&'a [u8], bool)> {
        if self.talking.is_some() {
            return None;
        }
        let words = &self.task(client)?.spec.specification.words;
        Some(self.request.words(words))
    }

    /// A standing role's talk (temper/docs/design/client/pages/talk.md, 2).
    #[must_use]
    pub fn talk(&self) -> Option<&Talking> {
        self.talking.as_ref()
    }

    /// The log's end request (temper/docs/design/client/pages/chat/conversation.md, 2).
    #[must_use]
    pub fn to_end(&self) -> u64 {
        self.to_end
    }

    /// Whether the terminal's first history page has yet to settle.
    #[must_use]
    pub const fn opening_history(&self) -> bool {
        match self.first_history {
            FirstHistory::Reading => true,
            FirstHistory::Ready | FirstHistory::Failed => false,
        }
    }

    /// Whether the first history read ended for good without a page.
    #[must_use]
    pub const fn opening_history_failed(&self) -> bool {
        match self.first_history {
            FirstHistory::Failed => true,
            FirstHistory::Reading | FirstHistory::Ready => false,
        }
    }

    /// The identity of the terminal window within this opening of the chat.
    #[must_use]
    pub const fn history_window(&self) -> u64 {
        self.history_window
    }

    /// `None` for a chat opened from nothing, and once it has caught up.
    #[must_use]
    pub const fn catch_up(&self) -> Option<CatchUp> {
        self.catch_up
    }

    #[must_use]
    pub fn earlier(&self) -> Earlier {
        if self.earlier_failed {
            Earlier::Failed
        } else if self.thread.lines.edges.reaches(End::After) {
            Earlier::Start
        } else if self.initial_pages == 0 {
            Earlier::Bounded
        } else {
            Earlier::More
        }
    }

    /// The terminal can read one more older page. Filling the body takes
    /// precedence; the background lead yields to other reads of this page.
    #[must_use]
    pub fn can_read_earlier(&self, client: &Client, filling_body: bool) -> bool {
        self.opening == Opening::Tail
            && self.first_history == FirstHistory::Ready
            && self.earlier() == Earlier::More
            && self.thread.reading.is_none()
            && (filling_body || !self.page_reading(client))
    }

    fn page_reading(&self, client: &Client) -> bool {
        if client.reading(self.document)
            || client.reading(self.goal_read)
            || self.draft_asking.reading()
            || self.request.reading()
            || self.views.reading()
            || self.copy_reading()
        {
            return true;
        }
        if let Some(talk) = &self.talking
            && talk.reading()
        {
            return true;
        }
        if let Some(ended) = &self.ended
            && ended.reading()
        {
            return true;
        }
        for (handle, _) in &self.decisions {
            if client.reading(*handle) {
                return true;
            }
        }
        for read in &self.card_reads {
            if read.asking.reading() {
                return true;
            }
        }
        for delegation in &self.delegations {
            if client.reading(delegation.handle) {
                return true;
            }
        }
        false
    }

    /// The supplied call being made, or else the one being written (client/pages/chat/conversation.md, 1).
    #[must_use]
    pub fn current_call(&self) -> Option<&c::CurrentCall> {
        match &self.current_call {
            Some(CurrentCall::Making(call) | CurrentCall::Writing(call)) => Some(call),
            None => None,
        }
    }

    /// The call being written, distinguished from a made call with no supplied start time.
    #[must_use]
    pub fn writing_call(&self) -> Option<&c::CurrentCall> {
        match &self.current_call {
            Some(CurrentCall::Writing(call)) => Some(call),
            Some(CurrentCall::Making(_)) | None => None,
        }
    }

    /// The run state's commands, unchanged by provisional text deliveries.
    #[must_use]
    pub fn background_commands(&self) -> &[c::Background] {
        match &self.current_run {
            Some(run) => run.background.as_slice(),
            None => &[],
        }
    }

    pub fn new(task: u64, first: u64, limits: &Limits, out: &mut Queue<Request>) -> Self {
        Self::conversation(task, first, limits, false, None, out)
    }

    pub(super) fn conversation(
        task: u64,
        first: u64,
        limits: &Limits,
        thinking: bool,
        kept: Option<Kept>,
        out: &mut Queue<Request>,
    ) -> Self {
        let document = handle(first);
        let activity = handle(first.checked_add(1).expect("chat handles fit"));
        let resumed = kept.is_some();
        let mut thread = conversation_thread(task, limits, thinking, kept);
        out.push(Request::Client(jig_client::Event::Watch {
            handle: document,
            subject: Watchable::Jig(c::Subject::Task { task }),
        }));
        let mut asking = Asking::new();
        if !resumed {
            let read = thread.latest();
            ask_activity(&mut asking, activity, read, out);
        }
        let ran = ran_in(&thread.lines.rows, task);
        Self {
            mode: Mode::Chat,
            talking: None,
            restarting: false,
            decided: None,
            departed_proposal: None,
            decisions: List::with_capacity(limits.client.domain.reads),
            draft: None,
            writing: false,
            write_up: None,
            asked_at: None,
            writing_tool: None,
            run_began: None,
            ran,
            doing: doing::Held::new(),
            wanted: false,
            shown: None,
            shown_count: 0,
            draft_read: handle(first.checked_add(2).expect("chat handles fit")),
            goal_read: handle(first.checked_add(3).expect("chat handles fit")),
            request: request::Reader::new(limits.client.domain.long_text),
            copy: None,
            ended: None,
            goal_watched: None,
            goal_task: GoalRead::Unasked,
            draft_asking: Asking::new(),
            draft_project: None,
            draft_out: false,
            notes_seen: (0, 0, 0),
            task,
            document,
            activity,
            last_read_none: None,
            asking,
            run: None,
            current_run: None,
            run_state_notes: false,
            current_call: None,
            next: first.checked_add(4).expect("chat handles fit"),
            initial_pages: thread.limits.lines,
            opening: limits.opening,
            first_history: if !resumed && limits.opening == Opening::Tail {
                FirstHistory::Reading
            } else {
                FirstHistory::Ready
            },
            history_window: 0,
            earlier_failed: false,
            catch_up: resumed.then_some(CatchUp::Checking),
            discard_on_leave: false,
            thread,
            to_end: 0,
            words: Box::default(),
            files: files::Files::new(),
            beyond: 0,
            composer_focus: 0,
            change_asked: None,
            pending: List::with_capacity(5),
            outcome: None,
            outcome_kind: None,
            seen: 0,
            cards: List::with_capacity(limits.client.domain.reads),
            card_reads: List::with_capacity(limits.client.domain.reads),
            views: views::Views::new(limits.forge),
            delegations: List::with_capacity(delegation::bound(limits)),
            departures: List::with_capacity(limits.client.domain.reads),
            closing: None,
            final_task: None,
            reading_final_task: false,
        }
    }
    pub fn fire(&mut self, now: Time, out: &mut Queue<Request>) -> bool {
        let changed = self.doing.due(now);
        self.doing_changed(now);
        self.asking.fire(now, self.activity, out);
        self.draft_asking.fire(now, self.draft_read, out);
        self.request.fire(now, out);
        self.views.fire(now, out);
        self.fire_copy_changes(now, out);
        self.files.download.fire(now, out);
        for read in self.card_reads.iter_mut() {
            read.asking.fire(now, read.handle, out);
        }
        changed
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let mut at = super::activity::earliest(self.asking.next_deadline(), self.draft_asking.next_deadline());
        at = super::activity::earliest(at, self.request.next_deadline());
        at = super::activity::earliest(at, self.views.next_deadline());
        at = super::activity::earliest(at, self.copy_changes_deadline());
        at = super::activity::earliest(at, self.files.download.next_deadline());
        at = super::activity::earliest(at, self.doing.deadline());
        for read in &self.card_reads {
            at = super::activity::earliest(at, read.asking.next_deadline());
        }
        at
    }
    pub(super) fn discard_on_leave(&mut self) {
        self.discard_on_leave = true;
    }

    pub(super) fn keep_on_leave(&self) -> bool {
        self.talking.is_none() && !self.discard_on_leave && !self.sending(Sending::Close)
    }

    pub(super) fn closed_here(&self) -> bool {
        let Some(outcome) = &self.outcome else { return false };
        self.talking.is_none() && self.outcome_kind == Some(Sending::Close) && super::seen_answered(outcome)
    }

    pub fn leave(&self, out: &mut Queue<Request>) -> u64 {
        for handle in [Some(self.document), Some(self.activity), Some(self.draft_read), self.run].into_iter().flatten()
        {
            unwatch(handle, out);
        }
        if self.goal_watched.is_some() {
            unwatch(self.goal_read, out);
        }
        if let Some(talk) = &self.talking {
            talk.leave(out);
        }
        self.request.leave(out);
        self.leave_copy(out);
        self.files.download.leave(out);
        if let Some(ended) = &self.ended {
            ended.leave(out);
        }
        self.views.leave(out);
        for (handle, _) in &self.decisions {
            unwatch(*handle, out);
        }
        for card in &self.cards {
            unwatch(card.handle, out);
        }
        for delegation in &self.delegations {
            unwatch(delegation.handle, out);
        }
        self.next
    }
    /// The newest of this person's starts, with the goal number breaking a clock tie.
    #[must_use]
    pub fn goal_from(&self, root: &dyn Root) -> Option<(u64, u64)> {
        self.goal_fact(root.client(), root.forge())
    }
    fn goal_fact(&self, client: &Client, forge: &crate::forge::Side) -> Option<(u64, u64)> {
        let project = self.task(client)?.project;
        let mut newest = None;
        for (goal, at) in forge.goals_from(project, self.task) {
            let newer = match newest {
                Some((prior_goal, prior_at)) => (at, goal) > (prior_at, prior_goal),
                None => true,
            };
            if newer {
                newest = Some((goal, at));
            }
        }
        newest
    }
    pub fn goal_watch(&mut self, client: &Client, forge: &crate::forge::Side, out: &mut Queue<Request>) {
        let next = match self.goal_fact(client, forge) {
            Some((goal, _)) => Some(goal),
            None => None,
        };
        if self.goal_watched == next {
            return;
        }
        if self.goal_watched.is_some() {
            unwatch(self.goal_read, out);
        }
        self.goal_watched = next;
        self.goal_task = GoalRead::Unasked;
        if let Some(goal) = next {
            out.push(Request::Client(jig_client::Event::Watch {
                handle: self.goal_read,
                subject: Watchable::Jig(c::Subject::Chips { tasks: List::from_boxed(Box::new([goal])) }),
            }));
        }
    }
    #[must_use]
    pub fn goal_chip<'a>(&self, root: &'a dyn Root) -> Option<&'a c::Chip> {
        let (goal, _) = self.goal_from(root)?;
        if self.goal_refusal(root.client()).is_some() {
            return None;
        }
        if let Some(document) = root.client().document(self.goal_read)
            && document.state != jig_client::State::Ended
            && let Some(Latest::Jig(c::Delivery::Chips(chips))) = document.latest
            && let Some(chip) = named_chip(chips, goal)
        {
            return Some(chip);
        }
        // Borrow the fallback from the root's current page, not the caller's chat.
        let chat = root.pages().chat()?;
        if chat.goal_read == self.goal_read
            && let GoalRead::Answered(Some(chip)) = &chat.goal_task
            && chip.task == goal
        {
            return Some(chip);
        }
        None
    }
    #[must_use]
    pub fn goal_refusal(&self, client: &Client) -> Option<jig_client::TooLarge> {
        self.goal_watched?;
        client.document(self.goal_read)?.too_large
    }
    #[must_use]
    pub fn task_refusal(&self, client: &Client) -> Option<jig_client::TooLarge> {
        client.document(self.document)?.too_large
    }
    #[must_use]
    pub fn run_refusal(&self, client: &Client) -> Option<jig_client::TooLarge> {
        client.document(self.run?)?.too_large
    }
    fn read_goal(&mut self, out: &mut Queue<Request>) {
        if let Some(task) = self.goal_watched
            && let GoalRead::Unasked = self.goal_task
        {
            self.goal_task = GoalRead::Pending;
            read(self.goal_read, Some(c::Read::Task { task }), out);
        }
    }
    fn goal_changed(&mut self, client: &Client, out: &mut Queue<Request>) {
        if let Some(goal) = self.goal_watched
            && let Some(document) = client.document(self.goal_read)
            && document.state == jig_client::State::Live
            && document.too_large.is_none()
            && let Some(Latest::Jig(c::Delivery::Chips(chips))) = document.latest
            && named_chip(chips, goal).is_none()
        {
            self.read_goal(out);
        }
    }
    fn goal_page(&mut self, page: Readout) {
        if let Some(goal) = self.goal_watched
            && let GoalRead::Pending = self.goal_task
        {
            let chip = match page_task(page, goal) {
                Some(task) if task.chip.task == goal => Some(Box::new(task.chip)),
                Some(_) | None => None,
            };
            self.goal_task = GoalRead::Answered(chip);
        }
    }
    #[must_use]
    pub fn task<'a>(&'a self, client: &'a Client) -> Option<&'a c::Task> {
        if let Some(task) = &self.final_task {
            return Some(task);
        }
        match client.document(self.document)?.latest? {
            Latest::Jig(c::Delivery::Task(task)) => Some(task),
            Latest::Jig(_) | Latest::Family(_) => None,
        }
    }
    /// A live chat's requester may name it where its document offers an amendment.
    #[must_use]
    pub fn renamable(&self, client: &Client) -> bool {
        let Some(person) = client.link().party else { return false };
        let Some(task) = self.task(client) else { return false };
        self.talk().is_none()
            && task.result.is_none()
            && !super::chats::ended(&task.chip)
            && task.requester == c::Requester::Person(person)
            && allowed(task, c::ActKind::Amend)
    }
    #[expect(clippy::too_many_lines, reason = "one dispatch routes the chat's independent read handles")]
    pub fn told(&mut self, now: Time, client: &Client, told: Told, out: &mut Queue<Request>) -> bool {
        let told = if let Some(ended) = &mut self.ended {
            let Some(told) = ended.told(client, told, out) else { return true };
            told
        } else {
            told
        };
        if let Some(talk) = &mut self.talking
            && talk.told(&told, out)
        {
            self.refresh_talk(client, out);
            return true;
        }
        if let Told::Page { handle, page } = &told
            && self.views.page(now, client, *handle, page)
        {
            return true;
        }
        let copy_tail_changed = match &told {
            Told::Changed { handle } | Told::Page { handle, .. } => {
                *handle == self.document || *handle == self.activity || Some(*handle) == self.run
            }
            Told::Text { handle } => Some(*handle) == self.run,
            Told::Ended { .. }
            | Told::Answered { .. }
            | Told::Pending { .. }
            | Told::Link { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. } => false,
        };
        match told {
            Told::Changed { handle } if handle == crate::forge::ways::handle() => {}
            Told::Changed { handle } if handle == self.document => {
                if let Some(document) = client.document(handle)
                    && document.too_large.is_none()
                    && let Some(Latest::Jig(c::Delivery::Task(task))) = document.latest
                {
                    self.activity_moved(task, out);
                    if self.talking.is_none() {
                        self.request.start(task, &mut self.next, out);
                    }
                    self.watch_run(task, out);
                    self.proposals(task, out);
                    if asking(client, task) {
                        self.open_draft(task.project, out);
                    }
                }
            }
            Told::Ended { handle, why: jig_client::Why::SubjectEnded | jig_client::Why::Unknown }
                if handle == self.document =>
            {
                self.reading_final_task = true;
                read(handle, Some(c::Read::Task { task: self.task }), out);
            }
            Told::Page { handle, page } if handle == self.document => {
                self.reading_final_task = false;
                if let Some(task) = page_task(page, self.task) {
                    self.activity_moved(&task, out);
                    if self.talking.is_none() {
                        self.request.start(&task, &mut self.next, out);
                    }
                    self.watch_run(&task, out);
                    self.proposals(&task, out);
                    if asking(client, &task) {
                        self.open_draft(task.project, out);
                    }
                    self.final_task = Some(task);
                }
            }
            Told::Changed { handle } | Told::Text { handle } if Some(handle) == self.run => {
                self.run_changed(client, handle, out);
            }
            Told::Page { handle, page } if Some(handle) == self.request.handle => {
                self.request.page(now, client, self.task, page, out);
            }
            Told::Page { handle, page } if handle == self.draft_read => {
                self.draft_page(now, client, page, out);
            }
            Told::Page { handle, page } if handle == self.activity => {
                self.activity_page(now, client, page, out);
            }
            Told::Answered { key, outcome } if self.pending_key(key) => self.answered(key, outcome),
            Told::Pending { key } if self.pending_key(key) => {}
            Told::Page { handle, page } if self.decision_handle(handle).is_some() => {
                self.decision_page(handle, page);
            }
            Told::Page { handle, page } if self.card_handle(handle) => {
                let transient = super::activity::read_end(client, &page).transient();
                for read in self.card_reads.iter_mut() {
                    if read.handle == handle {
                        if transient {
                            read.asking.ended(now);
                        } else {
                            read.asking.answered();
                        }
                        break;
                    }
                }
                for index in 0..self.cards.len() {
                    let card = self.cards.get_mut(index).expect("bounded card");
                    if card.handle == handle && !transient {
                        if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Ended(ended))) = &page
                            && ended.matches(card.object)
                            && let c::EndedValue::Proposal(history) = &ended.value
                        {
                            self.departed_proposal = Some(self.departed_proposal.unwrap_or(0).max(history.number));
                            if let c::ProposalHistoryState::Accepted { .. } = history.state
                                && let Some(at) = ended.at
                                && newer_decision(self.decided, history.number)
                            {
                                self.decided = Some((history.number, at));
                            }
                        }
                        card.page = None;
                        card.receive(page, client);
                        break;
                    }
                }
            }
            Told::Changed { handle } if handle == self.goal_read => self.goal_changed(client, out),
            Told::Ended { handle, why: jig_client::Why::SubjectEnded | jig_client::Why::Unknown }
                if handle == self.goal_read =>
            {
                self.read_goal(out);
            }
            Told::Ended { handle, .. } if handle == self.goal_read => {}
            Told::Page { handle, page } if handle == self.goal_read => self.goal_page(page),
            Told::Changed { handle } if self.delegation_handle(handle).is_some() => {}
            Told::Ended { handle, why: jig_client::Why::SubjectEnded | jig_client::Why::Unknown }
                if self.delegation_handle(handle).is_some() =>
            {
                let task = self.delegation_handle(handle).expect("delegation handle");
                read(handle, Some(c::Read::Task { task }), out);
            }
            Told::Page { handle, page } if self.delegation_handle(handle).is_some() => {
                for index in 0..self.delegations.len() {
                    let delegation = self.delegations.get_mut(index).expect("bounded delegation");
                    if delegation.handle == handle {
                        if let Some(task) = page_task(page, delegation.task) {
                            delegation.final_task = Some(task);
                        }
                        break;
                    }
                }
            }
            Told::Link { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Changed { .. }
            | Told::Text { .. }
            | Told::Ended { .. }
            | Told::Page { .. } => return false,
        }
        self.observe_file_close(client);
        if self.run.is_none() && self.thread.loaded >= self.thread.committed {
            self.thread.end_run();
        }
        self.doing_changed(now);
        self.note_calls(out);
        self.made_cards(client, out);
        self.delegations(client, out);
        self.sync_views(client, out);
        if copy_tail_changed {
            self.sync_copy_changes(client, out);
        }
        self.refresh_talk(client, out);
        true
    }
    pub(super) fn offers_draft(&self, client: &Client) -> bool {
        self.talking.is_none() && if let Some(task) = self.task(client) { asking(client, task) } else { false }
    }
    pub(super) fn me_changed(&mut self, client: &Client, out: &mut Queue<Request>) {
        if self.draft_project.is_none()
            && let Some(task) = self.task(client)
            && asking(client, task)
        {
            self.open_draft(task.project, out);
        }
    }
    fn open_draft(&mut self, project: u32, out: &mut Queue<Request>) {
        if self.talking.is_some() {
            return;
        }
        if self.draft_project.is_none() {
            self.draft_project = Some(project);
            self.ask_draft(out);
        }
    }
    fn ask_draft(&mut self, out: &mut Queue<Request>) {
        let Some(project) = self.draft_project else { return };
        if self.draft_out {
            self.wanted = true;
            return;
        }
        self.draft_out = true;
        self.draft_asking.ask(
            self.draft_read,
            c::Read::Notes { scope: c::NoteScope::Task { project, task: self.task }, description: None, after: None },
            out,
        );
    }
    fn draft_page(&mut self, now: Time, client: &Client, page: Readout, out: &mut Queue<Request>) {
        if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(page))) = page {
            let scope = c::NoteScope::Task { project: self.draft_project.expect("task arrived"), task: self.task };
            let mut lowest: Option<&c::Note> = None;
            let mut working = false;
            for note in &page.rows {
                if note.scope == scope && note.description.bytes().starts_with(b"work:") {
                    working = true;
                    continue;
                }
                if note.scope == scope
                    && match lowest {
                        Some(old) => note.number < old.number,
                        None => true,
                    }
                {
                    lowest = Some(note);
                }
            }
            if let Some(note) = lowest
                && let Ok(revision) = u32::try_from(note.revision.value)
            {
                self.draft = Some(Document {
                    note: note.number,
                    revision,
                    title: Box::from(note.description.bytes()),
                    body: Box::from(note.body.bytes()),
                    changed: note.changed,
                });
            } else if working {
                self.draft = None;
            }
            if lowest.is_none()
                && let Some(after) = &page.after
            {
                self.draft_asking.answered();
                self.draft_asking.ask(
                    self.draft_read,
                    c::Read::Notes { scope, description: None, after: Some(after.clone()) },
                    out,
                );
                return;
            }
        } else if super::activity::read_end(client, &page).transient() {
            self.draft_asking.ended(now);
            return;
        }
        self.draft_asking.answered();
        self.draft_out = false;
        if self.wanted {
            self.wanted = false;
            self.ask_draft(out);
        }
    }
    fn note_calls(&mut self, out: &mut Queue<Request>) {
        let mut newest = self.notes_seen;
        for line in &self.thread.lines() {
            if let jig_client::thread::Line::Turn { name, turn, .. } = line {
                for message in &turn.messages {
                    for block in &message.blocks {
                        if let c::Block::Call(call) = block
                            && document::writes(call.tool.bytes())
                        {
                            newest = newest.max((name.attempt, name.number, call.number));
                        }
                    }
                }
            }
        }
        if newest > self.notes_seen && self.draft_project.is_some() {
            self.notes_seen = newest;
            self.ask_draft(out);
        }
    }
    /// The newest successful note write in the retained conversation.
    #[must_use]
    pub fn newest_write(&self) -> Option<NoteWrite> {
        for line in self.thread.lines().iter().rev() {
            if let jig_client::thread::Line::Turn { turn, .. } = line {
                for message in turn.messages.iter().rev() {
                    for block in message.blocks.iter().rev() {
                        if let c::Block::Call(call) = block
                            && document::writes(call.tool.bytes())
                            && !call.failed
                            && let Some(outcome) = &call.outcome
                            && let Some(write) = document::tool_write(call.tool.bytes(), outcome.bytes())
                        {
                            return Some(write);
                        }
                    }
                }
            }
        }
        None
    }
    pub(super) const fn has_run(&self) -> bool {
        self.ran || self.thread.attempt.is_some()
    }

    fn activity_moved(&mut self, task: &c::Task, out: &mut Queue<Request>) {
        let read = self.thread.document(task);
        if self.catch_up == Some(CatchUp::Checking) && task.chip.task == self.task {
            self.catch_up = if self.thread.caught_up() { None } else { Some(CatchUp::Loading) };
        }
        self.ask_activity_or_catch_up(read, out);
    }

    fn ask_activity_or_catch_up(&mut self, read: Option<c::Read>, out: &mut Queue<Request>) {
        // If an older page was in flight at the first document, it may have
        // moved the window away from the newest end before the tail could read.
        let read = if read.is_none() && self.catch_up == Some(CatchUp::Loading) {
            if self.thread.lines.edges.reaches(End::Before) { self.thread.catch_up() } else { self.thread.latest() }
        } else {
            read
        };
        ask_activity(&mut self.asking, self.activity, read, out);
    }

    fn activity_page(&mut self, now: Time, client: &Client, page: Readout, out: &mut Queue<Request>) {
        if let Readout::Jig(c::ReadResult::None(why)) = &page {
            self.last_read_none = Some(*why);
        }
        let why = super::activity::read_end(client, &page);
        let tail = self.reading_latest();
        if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(page))) = page {
            self.asking.answered();
            self.ran = self.ran || ran_in(&page.rows, self.task);
            let read = match self.opening {
                Opening::Weight => self.accept_activity(*page),
                Opening::Tail => self.accept_tail(*page),
            };
            if tail && !self.reading_latest() {
                self.catch_up = match self.catch_up {
                    Some(CatchUp::Loading | CatchUp::Failed) => None,
                    checking @ (Some(CatchUp::Checking) | None) => checking,
                };
            }
            self.ask_activity_or_catch_up(read, out);
        } else if let Readout::Jig(c::ReadResult::None(c::ReadNone::SignedOut)) = page
            && client.link().state == jig_client::Link::Starting
            && super::awaits_first_read(&self.thread)
        {
            let read = self.asking.asked().cloned();
            ask_activity(&mut self.asking, self.activity, read, out);
        } else if why.transient() {
            self.asking.ended(now);
        } else {
            self.asking.answered();
            if self.opening == Opening::Weight || self.reading_older() {
                self.initial_pages = 0;
                self.earlier_failed = self.opening == Opening::Tail;
            }
            if self.first_history == FirstHistory::Reading {
                self.first_history = FirstHistory::Failed;
            }
            self.thread.failed();
            if tail && self.catch_up == Some(CatchUp::Loading) {
                self.catch_up = Some(CatchUp::Failed);
            }
            self.ask_activity_or_catch_up(None, out);
        }
    }
    fn accept_tail(&mut self, page: c::ActivityPage) -> Option<c::Read> {
        let older = self.reading_older();
        let opening = core::mem::replace(&mut self.first_history, FirstHistory::Ready) != FirstHistory::Ready;
        let last = if self.reading_latest()
            && let Some(row) = self.thread.lines.rows.get(0)
        {
            Some(row.source.position)
        } else {
            None
        };
        let previous = self.thread.lines.edges.after.clone();
        if older && !self.older_fits(&page) {
            self.initial_pages = 0;
            self.thread.reading = None;
            return self.thread.moved(self.thread.committed);
        }
        if opening || older {
            self.initial_pages = self.initial_pages.saturating_sub(1);
        }
        let empty = page.rows.is_empty();
        let mut read = self.thread.page(page);
        if empty && self.thread.loaded == 0 && !self.thread.lines.edges.reaches(End::After) {
            // An empty page can still advance by cursor; don't jump back to the tail.
            self.thread.reading = None;
            read = None;
        }
        // A tail that no longer meets the old end owns a new window.
        if let Some(last) = last
            && !self.holds_position(last)
        {
            self.history_window = self.history_window.checked_add(1).expect("history window count fits");
            self.initial_pages = self.thread.limits.lines.saturating_sub(1);
            self.earlier_failed = false;
        }
        if self.thread.lines.edges.reaches(End::After) {
            self.earlier_failed = false;
        } else if older && self.thread.lines.edges.after == previous {
            self.earlier_failed = true;
            self.initial_pages = 0;
        } else if self.thread.lines.rows.len() == self.thread.limits.lines
            || self.held_weight() >= self.thread.limits.bytes
        {
            self.initial_pages = 0;
        }
        read
    }

    fn holds_position(&self, position: u64) -> bool {
        for row in &self.thread.lines.rows {
            if row.source.position == position {
                return true;
            }
        }
        false
    }

    fn reading_latest(&self) -> bool {
        match self.thread.reading {
            Some(Reading::Latest { .. }) => true,
            Some(Reading::Older | Reading::Newer) | None => false,
        }
    }

    fn reading_older(&self) -> bool {
        match self.thread.reading {
            Some(Reading::Older) => true,
            Some(Reading::Latest { .. } | Reading::Newer) | None => false,
        }
    }

    fn held_weight(&self) -> u64 {
        let mut weight = 0_u64;
        for row in &self.thread.lines.rows {
            weight = weight.saturating_add(self.thread.activity_weight(row));
        }
        weight
    }

    fn older_fits(&self, page: &c::ActivityPage) -> bool {
        let mut weight = self.held_weight();
        for row in &page.rows {
            weight = weight.saturating_add(self.thread.activity_weight(row));
        }
        weight <= self.thread.limits.bytes
            && self.thread.lines.rows.len().saturating_add(page.rows.len()) <= self.thread.limits.lines
    }

    fn accept_activity(&mut self, page: c::ActivityPage) -> Option<c::Read> {
        let previous = self.thread.lines.edges.after.clone();
        let empty = page.rows.is_empty();
        let filling = self.initial_pages > 0;
        if self.initial_pages > 0 {
            if self.reading_older() && !self.older_fits(&page) {
                self.initial_pages = 0;
                self.thread.reading = None;
                return self.thread.moved(self.thread.committed);
            }
            self.initial_pages = self.initial_pages.saturating_sub(1);
        }
        if let Some(read) = self.thread.page(page) {
            // An empty initial page advances by cursor rather than rereading the tail.
            if filling && empty && self.thread.loaded == 0 && !self.thread.lines.edges.reaches(End::After) {
                self.thread.reading = None;
            } else {
                return Some(read);
            }
        }
        let weight = self.held_weight();
        let more = match &self.thread.lines.edges.after {
            Edge::More(_) => true,
            Edge::End | Edge::Dropped => false,
        };
        let held = weight >= OPENING_WEIGHT;
        if more
            && previous != self.thread.lines.edges.after
            && ((self.initial_pages > 0 && !held) || (!filling && empty))
            && self.thread.lines.edges.reaches(End::Before)
            && self.thread.lines.rows.len() < self.thread.limits.lines
            && weight < self.thread.limits.bytes
        {
            return self.thread.older();
        }
        // An empty chat keeps its remaining initial budget for its first committed history.
        if !empty || self.thread.loaded > 0 {
            self.initial_pages = 0;
        }
        None
    }
    fn run_changed(&mut self, client: &Client, handle: Handle, out: &mut Queue<Request>) {
        let Some(document) = client.document(handle) else { return };
        if document.too_large.is_some() {
            return;
        }
        match document.latest {
            Some(Latest::Jig(c::Delivery::RunState(run))) => {
                if run.attempt.is_none()
                    && match &self.current_run {
                        Some(prior) => prior.attempt.is_some(),
                        None => false,
                    }
                {
                    self.asked_at = None;
                }
                let notes = run_notes(run.call.as_ref());
                if self.run_state_notes && !notes {
                    self.ask_draft(out);
                }
                self.run_state_notes = notes;
                self.current_call = current_call(run.call.as_ref(), run.writing.as_ref());
                let text = client.text(handle).or(run.writing.as_ref());
                self.writing_tool = writing_tool(text);
                self.run_began = run_began(text).or(self.run_began);
                self.thread.run(run, text);
                self.current_run = Some(Box::new(c::RunState {
                    task: run.task,
                    attempt: run.attempt,
                    committed_turn: run.committed_turn,
                    background: run.background.clone(),
                    writing: None,
                    call: None,
                }));
            }

            Some(Latest::Jig(c::Delivery::Run(text))) => {
                let fallback = c::RunState {
                    task: self.task,
                    attempt: Some(text.attempt),
                    committed_turn: 0,
                    background: List::with_capacity(0),
                    writing: None,
                    call: None,
                };
                let text = client.text(handle).or(Some(text.as_ref()));
                self.writing_tool = writing_tool(text);
                self.run_began = run_began(text).or(self.run_began);
                self.thread.run(self.current_run.as_deref().unwrap_or(&fallback), text);
                self.current_call = current_call(streamed_call(text), text);
            }
            _ => {}
        }
    }
    fn answered(&mut self, key: Key, outcome: jig_client::Outcome) {
        if self.pending.as_slice().contains(&(key, Sending::Seen)) {
            let mut kept = List::with_capacity(self.pending.capacity());
            for row in &self.pending {
                if row.0 != key {
                    kept.push(*row).expect("remaining pending fits");
                }
            }
            self.pending = kept;
            return;
        }
        if let jig_client::Outcome::Answered(jig_client::Answered::Jig(answer)) = &outcome {
            self.thread.answered(key, answer);
        } else {
            self.thread.words.refused(key);
        }
        self.outcome_kind = None;
        let mut kept = List::with_capacity(self.pending.capacity());
        for row in &self.pending {
            if row.0 == key {
                self.outcome_kind = Some(row.1);
            } else {
                kept.push(*row).expect("remaining pending fits");
            }
        }
        self.pending = kept;
        if self.outcome_kind == Some(Sending::Close) && super::seen_answered(&outcome) {
            self.discard_on_leave();
        }
        if self.write_up == Some(key) {
            self.write_up = None;
            if !super::seen_answered(&outcome) {
                self.writing = false;
                self.asked_at = None;
            }
        }
        self.outcome = Some(outcome);
    }
    fn request_end(&mut self, out: &mut Queue<Request>) {
        self.to_end = self.to_end.checked_add(1).expect("end request count fits");
        if self.first_history == FirstHistory::Failed || !self.thread.lines.edges.reaches(End::Before) {
            let read = self.thread.latest();
            ask_activity(&mut self.asking, self.activity, read, out);
        } else if self.catch_up == Some(CatchUp::Failed) {
            let read = self.thread.catch_up();
            ask_activity(&mut self.asking, self.activity, read, out);
        }
    }
    #[must_use]
    pub fn delegation<'a>(&'a self, client: &'a Client, task: u64) -> Option<&'a c::Task> {
        for delegation in &self.delegations {
            if delegation.task == task {
                if let Some(task) = &delegation.final_task {
                    return Some(task);
                }
                return match latest(client, delegation.handle)? {
                    Latest::Jig(c::Delivery::Task(task)) => Some(task),
                    Latest::Jig(_) | Latest::Family(_) => None,
                };
            }
        }
        None
    }
    /// A delegation's task document, once it says this chat requested it: a result's words name
    /// a task by a number that may be a person's.
    #[must_use]
    pub fn requested<'a>(&'a self, client: &'a Client, task: u64) -> Option<&'a c::Task> {
        let document = self.delegation(client, task)?;
        if document.requester == c::Requester::Task(self.task) { Some(document) } else { None }
    }
    /// Reconcile independently delivered chat and card documents (client/pages/README.md).
    #[must_use]
    pub fn waiting_delegates(&self, client: &Client) -> u32 {
        let Some(task) = self.task(client) else { return 0 };
        self.waited_delegates(client, task, None).0
    }

    /// `me` is the signed-in person's party number, absent until `me` answers.
    #[must_use]
    pub fn waited<'a>(&'a self, client: &'a Client, me: Option<u64>) -> Waited<'a> {
        let Some(task) = self.task(client) else { return Waited { count: 0, named: List::with_capacity(0) } };
        let (delegates, ordered) = self.waited_delegates(client, task, me);
        let landing = OfferLanding::in_task(task);
        let mut named = List::with_capacity(ordered.len().saturating_add(u32::from(landing.is_some())));
        for (_, delegate) in &ordered {
            named.push(NamedWait::Delegate(*delegate)).expect("one slot per ordered delegate");
        }
        if let Some(landing) = landing {
            named.push(NamedWait::Landing(landing)).expect("one slot for the landing wait");
        }
        Waited { count: delegates.saturating_add(u32::from(landing.is_some())), named }
    }

    fn waited_delegates<'a>(
        &'a self,
        client: &'a Client,
        task: &'a c::Task,
        me: Option<u64>,
    ) -> (u32, OrderedDelegates<'a>) {
        let mut ended = 0_u32;
        let mut unlisted = 0_u32;
        let mut ordered = Map::with_capacity(self.delegations.len());
        for delegation in &self.delegations {
            let mut listed = false;
            for delegate in &task.delegates {
                if delegate.chip.task == delegation.task {
                    listed = true;
                    break;
                }
            }
            let document =
                if listed { self.delegation(client, delegation.task) } else { self.requested(client, delegation.task) };
            let Some(document) = document else { continue };
            let held = match delegation::facts(document).state {
                delegation::State::Running => false,
                delegation::State::Held => true,
                delegation::State::Landed
                | delegation::State::Cleared
                | delegation::State::Uncleared
                | delegation::State::Done
                | delegation::State::Failed
                | delegation::State::Cancelled
                | delegation::State::Ended => {
                    if listed {
                        ended = ended.saturating_add(1);
                    }
                    continue;
                }
            };
            if !listed {
                unlisted = unlisted.saturating_add(1);
            }
            let you = your_question(&document.chip, me);
            let need = if you {
                0_u8
            } else if held {
                1
            } else {
                match document.chip.details.details.retry {
                    Some(c::RetryNotice::Failed { .. } | c::RetryNotice::OwnerFailed { .. }) => 2,
                    Some(c::RetryNotice::Refused { .. }) | None => 3,
                }
            };
            let key = (need, core::cmp::Reverse(document.made), delegation.task);
            let _previous = ordered
                .insert(key, WaitedDelegate { task: document, tag: delegation::tag(document), you })
                .expect("one slot per watched delegate");
        }
        let count = task.chip.details.details.live_delegates.saturating_sub(ended).saturating_add(unlisted);
        (count, ordered)
    }
    fn heard_result(&self, task: u64) -> bool {
        for line in &self.thread.lines.rows {
            if delegation::heard(&line.source.line) == Some(task) {
                return true;
            }
        }
        false
    }
    fn delegation_handle(&self, handle: Handle) -> Option<u64> {
        for delegation in &self.delegations {
            if delegation.handle == handle {
                return Some(delegation.task);
            }
        }
        None
    }
    fn delegations(&mut self, client: &Client, out: &mut Queue<Request>) {
        let bound = self.delegations.capacity();
        let mut live = List::with_capacity(bound);
        if let Some(task) = self.task(client) {
            for delegate in &task.delegates {
                if live.push(delegate.chip.task).is_err() {
                    break;
                }
            }
        }
        let mut tasks = List::with_capacity(bound);
        let mut called = List::with_capacity(bound);
        // Thread's borrowed lines are chronological, so visit the anchors backwards.
        'turns: for line in self.thread.lines().iter().rev() {
            let turn = match line {
                jig_client::thread::Line::Turn { turn, .. } => turn,
                // A heard result names its delegate as a result block does, before
                // the chat's resumed turn carries one (client/view.md, 5).
                jig_client::thread::Line::Activity { line } => {
                    if let Some(task) = delegation::heard(&line.source.line)
                        && !tasks.as_slice().contains(&task)
                        && tasks.push(task).is_err()
                    {
                        break 'turns;
                    }
                    continue;
                }
                jig_client::thread::Line::Words { .. }
                | jig_client::thread::Line::Undecoded { .. }
                | jig_client::thread::Line::Provisional { .. } => continue,
            };
            for message in turn.messages.iter().rev() {
                for block in message.blocks.iter().rev() {
                    called.clear();
                    match block {
                        c::Block::Call(call) => {
                            delegation::delegated(call, &mut called);
                            delegation::started(call, &mut called);
                        }
                        c::Block::Result { summary, .. } => delegation::results(summary.bytes(), &mut called),
                        c::Block::Text(_) | c::Block::Thinking(_) | c::Block::Opaque { .. } => continue,
                    }
                    for task in &called {
                        if !tasks.as_slice().contains(task) && tasks.push(*task).is_err() {
                            break 'turns;
                        }
                    }
                }
            }
        }
        // The live delegates anchor follows the window's anchors (client/view.md, 5).
        for task in &live {
            if !tasks.as_slice().contains(task) && tasks.push(*task).is_err() {
                break;
            }
        }
        for delegation in &self.delegations {
            if !tasks.as_slice().contains(&delegation.task) {
                unwatch(delegation.handle, out);
            }
        }
        let mut ordered = List::with_capacity(bound);
        for task in &tasks {
            let mut kept = None;
            for index in 0..self.delegations.len() {
                let delegation = self.delegations.get_mut(index).expect("bounded delegation");
                if delegation.task == *task {
                    kept = Some(delegation::Delegation {
                        task: *task,
                        handle: delegation.handle,
                        final_task: delegation.final_task.take(),
                        result_read: delegation.result_read,
                    });
                    break;
                }
            }
            let mut delegation = if let Some(kept) = kept {
                kept
            } else {
                let handle = handle(self.next);
                self.next = self.next.checked_add(1).expect("chat handles fit");
                out.push(Request::Client(jig_client::Event::Watch {
                    handle,
                    subject: Watchable::Jig(c::Subject::Task { task: *task }),
                }));
                delegation::Delegation { task: *task, handle, final_task: None, result_read: false }
            };
            // Hearing the result proves the delegate ended; its watch may still
            // hold an earlier document. Read its durable result once (5.7).
            if !delegation.result_read
                && delegation.final_task.is_none()
                && self.delegation(client, *task).is_some()
                && self.heard_result(*task)
            {
                read(delegation.handle, Some(c::Read::Task { task: *task }), out);
                delegation.result_read = true;
            }
            ordered.push(delegation).expect("bounded delegations");
        }
        self.delegations = ordered;
    }
    fn decision_handle(&self, handle: Handle) -> Option<u32> {
        for index in 0..self.decisions.len() {
            if self.decisions.get(index)?.0 == handle {
                return Some(index);
            }
        }
        None
    }
    fn decision_page(&mut self, handle: Handle, page: Readout) {
        let index = self.decision_handle(handle).expect("departed proposal read");
        let (_, key) = self.decisions.swap_remove(index).expect("departed proposal");
        if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Ended(ended))) = page
            && ended.matches(c::ObjectKey::Proposal(key))
            && let c::EndedValue::Proposal(history) = ended.value
            && let c::ProposalHistoryState::Accepted { .. } = history.state
            && let Some(at) = ended.at
            && newer_decision(self.decided, key.number)
        {
            self.decided = Some((key.number, at));
        }
    }
    fn card_handle(&self, handle: Handle) -> bool {
        self.card_for_handle(handle).is_some()
    }
    fn card_for_handle(&self, handle: Handle) -> Option<&super::inbox::Card> {
        for index in 0..self.cards.len() {
            let card = self.cards.get(index)?;
            if card.handle == handle {
                return Some(card);
            }
        }
        None
    }
    fn card(&self, object: c::ObjectKey) -> Option<&super::inbox::Card> {
        for index in 0..self.cards.len() {
            let card = self.cards.get(index)?;
            if card.object == object {
                return Some(card);
            }
        }
        None
    }
    /// Proposals the last task document removed from this chat.
    #[must_use]
    pub fn departures(&self) -> &[c::ObjectKey] {
        self.departures.as_slice()
    }
    fn sending(&self, kind: Sending) -> bool {
        for (_, pending) in &self.pending {
            if *pending == kind {
                return true;
            }
        }
        false
    }
    fn proposals(&mut self, task: &c::Task, out: &mut Queue<Request>) {
        if let Some(proposal) = self.change_asked
            && !task.proposals.as_slice().contains(&proposal)
        {
            self.change_asked = None;
        }
        self.departures.clear();
        for card in &self.cards {
            let c::ObjectKey::Proposal(key) = card.object else { continue };
            if !task.proposals.as_slice().contains(&key) {
                if self.keeps_card(card) {
                    if let Some(c::ReadValue::Proposal(_)) = &card.page {
                        for read in self.card_reads.iter_mut() {
                            if read.handle == card.handle && !read.departed {
                                read.departed = true;
                                read.asking.ask(card.handle, c::Read::Proposal { proposal: key }, out);
                                break;
                            }
                        }
                    }
                    continue;
                }
                unwatch(card.handle, out);
                for index in 0..self.card_reads.len() {
                    if self.card_reads.get(index).expect("bounded card read").handle == card.handle {
                        self.card_reads.swap_remove(index).expect("bounded card read");
                        break;
                    }
                }
                self.departures.push(card.object).expect("removed cards fit their window");
                self.departed_proposal = Some(self.departed_proposal.unwrap_or(0).max(key.number));
                let handle = handle(self.next);
                self.next = self.next.checked_add(1).expect("chat handles fit");
                if self.decisions.push((handle, key)).is_ok() {
                    read(handle, Some(c::Read::Proposal { proposal: key }), out);
                }
            }
        }
        let mut ordered = Map::with_capacity(self.cards.capacity());
        for key in &task.proposals {
            let object = c::ObjectKey::Proposal(*key);
            if ordered.len() == ordered.capacity() {
                break;
            }
            if let Some(card) = self.card(object) {
                ordered.insert((key.number, card.handle.number), card.clone()).expect("retained cards fit");
                continue;
            }
            let handle = handle(self.next);
            self.next = self.next.checked_add(1).expect("chat handles fit");
            ordered
                .insert(
                    (key.number, handle.number),
                    super::inbox::Card {
                        launchpad: None,
                        withdraw_unread: false,
                        whole: None,
                        task: None,
                        object,
                        group: c::InboxGroup::Proposals,
                        project: Some(task.project),
                        position: None,
                        unread: None,
                        handle,
                        page: None,
                        words: None,
                        key: None,
                        outcome: None,
                    },
                )
                .expect("bounded cards");
        }
        for card in &self.cards {
            let c::ObjectKey::Proposal(key) = card.object else { continue };
            if !task.proposals.as_slice().contains(&key) && self.keeps_card(card) && ordered.len() < ordered.capacity()
            {
                ordered.insert((key.number, card.handle.number), card.clone()).expect("retained cards fit");
            }
        }
        self.cards.clear();
        for (_, card) in &ordered {
            self.cards.push(card.clone()).expect("ordered cards fit");
        }
        self.sync_card_reads(out);
    }
    // Retained answers survive task documents; an unanswered making line keeps its read too (5.13).
    fn keeps_card(&self, card: &super::inbox::Card) -> bool {
        if let Some(c::ReadValue::Ended(_)) = &card.page {
            return true;
        }
        if let Some(c::ReadValue::Proposal(proposal)) = &card.page
            && let c::ProposalAction::Settings(_) = &proposal.action
        {
            return true;
        }
        card.page.is_none() && self.making_line(card.object)
    }
    fn making_line(&self, object: c::ObjectKey) -> bool {
        for line in self.thread.lines().into_boxed() {
            if let jig_client::thread::Line::Activity { line } = line
                && let c::Activity::Decided { proposal: Some(c::DecidedProposal { number, made: true }), .. } =
                    line.source.line
                && object == c::ObjectKey::Proposal(c::ProposalKey { proposer: c::Proposer::Task(self.task), number })
            {
                return true;
            }
        }
        false
    }
    fn evictable(&self, card: &super::inbox::Card, client: &Client) -> bool {
        if self.making_line(card.object) {
            return false;
        }
        if let Some(c::ReadValue::Ended(_)) = &card.page {
            return true;
        }
        if card.page.is_some() {
            return false;
        }
        let c::ObjectKey::Proposal(key) = card.object else { return false };
        if let Some(task) = self.task(client)
            && task.proposals.as_slice().contains(&key)
        {
            return false;
        }
        true
    }
    /// Making lines bring back retained proposals independently of the live list (client/pages/settings.md, 2).
    fn made_cards(&mut self, client: &Client, out: &mut Queue<Request>) {
        let mut keys = List::with_capacity(self.thread.limits.lines);
        for line in self.thread.lines().into_boxed() {
            if let jig_client::thread::Line::Activity { line } = line
                && let c::Activity::Decided { proposal: Some(c::DecidedProposal { number, made: true }), .. } =
                    line.source.line
            {
                keys.push(c::ProposalKey { proposer: c::Proposer::Task(self.task), number })
                    .expect("making lines fit the window");
            }
        }
        let mut added = false;
        for key in &keys {
            let object = c::ObjectKey::Proposal(*key);
            if self.card(object).is_some() {
                continue;
            }
            if self.cards.room() == 0 {
                for index in 0..self.cards.len() {
                    let card = self.cards.get(index).expect("bounded card");
                    if self.evictable(card, client) {
                        self.cards.swap_remove(index).expect("bounded card");
                        break;
                    }
                }
            }
            if self.cards.room() == 0 {
                continue;
            }
            let handle = handle(self.next);
            self.next = self.next.checked_add(1).expect("chat handles fit");
            let project = match self.task(client) {
                Some(task) => Some(task.project),
                None => None,
            };
            self.cards
                .push(super::inbox::Card {
                    launchpad: None,
                    withdraw_unread: false,
                    whole: None,
                    task: None,
                    object,
                    group: c::InboxGroup::Proposals,
                    project,
                    position: None,
                    unread: None,
                    handle,
                    page: None,
                    words: None,
                    key: None,
                    outcome: None,
                })
                .expect("room for the made card");
            added = true;
        }
        if !added {
            return;
        }
        let mut ordered = Map::with_capacity(self.cards.capacity());
        for card in &self.cards {
            let c::ObjectKey::Proposal(key) = card.object else { continue };
            ordered.insert((key.number, card.handle.number), card.clone()).expect("ordered cards fit");
        }
        self.cards.clear();
        for (_, card) in &ordered {
            self.cards.push(card.clone()).expect("ordered cards fit");
        }
        self.sync_card_reads(out);
    }
    fn sync_card_reads(&mut self, out: &mut Queue<Request>) {
        for index in (0..self.card_reads.len()).rev() {
            let handle = self.card_reads.get(index).expect("bounded card read").handle;
            if !self.card_handle(handle) {
                unwatch(handle, out);
                self.card_reads.swap_remove(index).expect("bounded card read");
            }
        }
        for card in &self.cards {
            let mut known = false;
            for read in &self.card_reads {
                if read.handle == card.handle {
                    known = true;
                    break;
                }
            }
            if !known {
                let c::ObjectKey::Proposal(proposal) = card.object else { continue };
                let mut asking = Asking::new();
                asking.ask(card.handle, c::Read::Proposal { proposal }, out);
                self.card_reads
                    .push(CardRead { handle: card.handle, asking, departed: false })
                    .expect("one read per card");
            }
        }
    }

    pub fn prepare_close(&mut self, client: &Client) {
        use jig_client::shapes::Fate;

        self.closing = None;
        let Some(task) = self.task(client) else { return };
        if !allowed(task, c::ActKind::Cancel) || self.sending(Sending::Close) {
            return;
        }
        let Some(Latest::Jig(c::Delivery::Me(me))) = latest(client, super::me_handle()) else { return };
        let fate = match self.copy() {
            Copy::Held(_) => Fate::Move,
            Copy::None | Copy::Unknown => Fate::Cancel,
        };
        let mut delegates = List::with_capacity(task.delegates.len());
        for delegate in &task.delegates {
            if fate == Fate::Move && temper_client_domain_forge::parts::copy_person_delegate(delegate) {
                continue;
            }
            delegates.push(jig_client::shapes::Delegate { task: delegate.chip.task, fate }).expect("delegates fit");
        }
        let reason = c::Text::new(Box::from(*b"Chat closed"), u32::MAX).expect("bounded close reason");
        self.closing = jig_client::shapes::close_chat(me, task.project, self.task, delegates.as_slice(), reason).ok();
    }
    pub fn delegate_fate(&mut self, task: u64, fate: jig_client::shapes::Fate) {
        if let Some(c::Ask::Compound { project, operations }) = &mut self.closing {
            for index in 0..operations.len() {
                let operation = operations.get_mut(index).expect("bounded operation");
                match operation {
                    c::Operation::Cancel { task: number, reason, .. }
                    | c::Operation::Move { task: number, reason, .. }
                        if *number == task && task != self.task =>
                    {
                        *operation = match fate {
                            jig_client::shapes::Fate::Cancel => {
                                c::Operation::Cancel { project: *project, task, reason: reason.clone(), grace: None }
                            }
                            jig_client::shapes::Fate::Move => {
                                c::Operation::Move { project: *project, task, reason: reason.clone() }
                            }
                        };
                        break;
                    }
                    c::Operation::Message { .. }
                    | c::Operation::Amend { .. }
                    | c::Operation::Cancel { .. }
                    | c::Operation::Release { .. }
                    | c::Operation::Stop { .. }
                    | c::Operation::Move { .. } => {}
                }
            }
        }
    }
    pub fn close(&mut self, serial: &mut u64, out: &mut Queue<Request>) -> Option<Key> {
        let ask = self.closing.clone()?;
        if self.sending(Sending::Close) {
            return None;
        }
        *serial = serial.checked_add(1).expect("chat keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        self.pending.push((key, Sending::Close)).expect("one close fits");
        self.outcome = None;
        self.outcome_kind = None;
        out.push(Request::Client(jig_client::Event::Send {
            key,
            name: None,
            request: jig_client::Ask::Jig(Box::new(ask)),
        }));
        Some(key)
    }
    fn watch_run(&mut self, task: &c::Task, out: &mut Queue<Request>) {
        if let c::ChipPhaseFacts {
            phase:
                c::ChipPhase::Active(c::RunStage::Claimed { .. } | c::RunStage::Running { .. })
                | c::ChipPhase::Closing(c::ClosingStage::Run { .. }),
            ..
        } = task.chip.details.as_ref()
        {
            if self.run.is_none() {
                self.current_run = None;
                self.run_state_notes = false;
                self.current_call = None;
                self.writing_tool = None;
                self.run_began = None;
                let handle = handle(self.next);
                self.next = self.next.checked_add(1).expect("chat handles fit");
                self.run = Some(handle);
                out.push(Request::Client(jig_client::Event::Watch {
                    handle,
                    subject: Watchable::Jig(c::Subject::Run { task: self.task, turn: None, offset: 0 }),
                }));
            }
        } else if let Some(handle) = self.run.take() {
            self.current_run = None;
            self.run_state_notes = false;
            self.current_call = None;
            self.writing_tool = None;
            self.run_began = None;
            self.asked_at = None;
            unwatch(handle, out);
        }
    }
    fn pending_key(&self, key: Key) -> bool {
        for (pending, _) in &self.pending {
            if *pending == key {
                return true;
            }
        }
        false
    }
    #[expect(clippy::too_many_lines, reason = "the exhaustive conversation act routing stays in one match")]
    pub fn act(&mut self, env: &Env<Limits>, client: &Client, act: Act, serial: &mut u64, out: &mut Queue<Request>) {
        match act {
            Act::ChangeProposal { proposal } => {
                self.change_asked = Some(proposal);
                self.composer_focus = self.composer_focus.checked_add(1).expect("focus count fits");
            }
            Act::MessageWords { words } => {
                (self.words, self.beyond) = super::composer::held(words, env.limits.client.domain.long_text);
            }
            Act::Mode { mode } => self.set_mode(client, mode, out),
            Act::ShowSection { line } => {
                if !self.offers_draft(client) {
                    return;
                }
                if self.mode == Mode::Chat {
                    self.mode = Mode::Split;
                }
                self.shown = Some(line);
                self.shown_count = self.shown_count.checked_add(1).expect("shown count fits");
            }
            Act::Newer => ask_activity(&mut self.asking, self.activity, self.thread.newer(), out),
            Act::Older => {
                if self.opening == Opening::Weight || self.can_read_earlier(client, true) {
                    ask_activity(&mut self.asking, self.activity, self.thread.older(), out);
                }
            }
            Act::Latest => self.request_end(out),
            Act::AddDraft => {
                let Some(task) = self.task(client) else { return };
                if self.talking.is_some()
                    || !asking(client, task)
                    || self.draft.is_some()
                    || self.writing
                    || task.result.is_some()
                    || super::chats::ended(&task.chip)
                {
                    return;
                }
                if self.sending(Sending::Message) || self.sending_files() {
                    return;
                }
                if self.mode == Mode::Chat {
                    self.mode = Mode::Split;
                }
                self.send(env, client, Sending::Message, Some(document::WRITE_THIS_UP), serial, out);
                for (key, kind) in &self.pending {
                    if *kind == Sending::Message {
                        self.write_up = Some(*key);
                        self.writing = true;
                        self.asked_at = Some(env.wall);
                    }
                }
            }
            Act::Send => self.send_composer(env, client, files::AfterUpload::SendComposer, serial, out),
            Act::UploadFiles => self.send_composer(env, client, files::AfterUpload::LeaveComposer, serial, out),
            Act::Attach => self.pick_files(client, out),
            Act::Detach { name } => self.detach_file(client, &name),
            Act::Download { number } => self.download_file(number, out),
            Act::Stop => self.send(env, client, Sending::Stop, None, serial, out),
            Act::Resume => self.send(env, client, Sending::Resume, None, serial, out),
            Act::Switcher(_)
            | Act::ChatName(_)
            | Act::Decided(_)
            | Act::SetDial { .. }
            | Act::SetStatusAgent { .. }
            | Act::SetRunConfinement { .. }
            | Act::Terminal(_)
            | Act::Told(_)
            | Act::Remembered(_)
            | Act::Builders(_)
            | Act::Models(_)
            | Act::LimitSettings(_)
            | Act::Needs(_)
            | Act::TellWords { .. }
            | Act::Tell { .. }
            | Act::Choice(_)
            | Act::Accounts(_)
            | Act::ConnectModel(_)
            | Act::MakeDefault
            | Act::AdoptFirst
            | Act::CopyAgain { .. }
            | Act::AddOpen { .. }
            | Act::AddChoose { .. }
            | Act::AddWrite { .. }
            | Act::AddClose
            | Act::AddSubmit
            | Act::CopyOffered
            | Act::DefaultName { .. }
            | Act::OpenProject { .. }
            | Act::OpenDashboard { .. }
            | Act::Project { .. }
            | Act::SignOut
            | Act::AskLine { .. }
            | Act::AskWith { .. }
            | Act::ChatWith { .. }
            | Act::ChatWords { .. }
            | Act::AskQuestion(_)
            | Act::StartChat
            | Act::StartCopyChat
            | Act::ResetLaunchpadComposer
            | Act::AcceptOffer { .. }
            | Act::Attend { .. }
            | Act::WaysEdit { .. }
            | Act::Home(_)
            | Act::SkipToBegin
            | Act::OpenNewChatSheet { .. }
            | Act::CloseNewChatSheet
            | Act::RetryPlayground
            | Act::Playground
            | Act::Suggest { .. }
            | Act::MoreGoals
            | Act::ShowEarlierWork { .. }
            | Act::MoreEndedWork { .. }
            | Act::MoreWaits
            | Act::RefreshWaits
            | Act::TasksEarlier
            | Act::TasksRaw
            | Act::GoalsFilter { .. }
            | Act::ChatFilter { .. }
            | Act::ClosedChats
            | Act::Filter { .. }
            | Act::Decide { .. }
            | Act::CardWords { .. }
            | Act::Again { .. }
            | Act::Confirm
            | Act::Cancel
            | Act::Close
            | Act::CloseRow { .. }
            | Act::DeleteProject { .. }
            | Act::StartOver
            | Act::DelegateFate { .. }
            | Act::LeaveTalk
            | Act::ShowProcess { .. }
            | Act::Pause
            | Act::Amend
            | Act::AmendWords { .. }
            | Act::AmendTracked
            | Act::AmendPriority { .. }
            | Act::DiscardAmendment
            | Act::SendAmendment
            | Act::AmendAgain
            | Act::OpenResult { .. }
            | Act::ToggleWorkRow { .. }
            | Act::StepNeed { .. }
            | Act::Go { .. } => unreachable!("only conversation acts routed here"),
        }
        self.doing_changed(env.now);
    }
    pub fn see(&mut self, client: &Client, serial: &mut u64, out: &mut Queue<Request>) {
        if self.sending(Sending::Seen) {
            return;
        }
        let Some(party) = client.link().party else { return };
        if let Some(task) = self.task(client)
            && (!task.flags.conversation || task.requester != c::Requester::Person(party))
        {
            return;
        }
        let mut newest = self.seen;
        for row in &self.thread.lines.rows {
            if let c::Activity::Turn { reply, .. } = row.source.line {
                newest = newest.max(reply);
            }
        }
        if newest == self.seen {
            return;
        }
        *serial = serial.checked_add(1).expect("chat keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        self.seen = newest;
        self.pending.push((key, Sending::Seen)).expect("one seen fits");
        out.push(Request::Client(jig_client::Event::Send {
            key,
            name: None,
            request: jig_client::Ask::Jig(Box::new(c::Ask::Seen {
                through: c::SeenThrough::Conversation { task: self.task, through: self.seen },
            })),
        }));
    }
    #[must_use]
    pub fn send_block(&self, client: &Client, words: &[u8], beyond: u64) -> Option<SendBlock> {
        // A refused document can leave its previous value drawable, but not current.
        if self.task_refusal(client).is_some() {
            return Some(SendBlock::TaskRefused);
        }
        let mode = if self.attachments().is_empty() { SendMode::Composer } else { SendMode::Files };
        self.check_send(client, words, beyond, mode).err()
    }

    fn check_send<'a>(
        &'a self,
        client: &'a Client,
        words: &[u8],
        beyond: u64,
        mode: SendMode,
    ) -> Result<&'a c::Task, SendBlock> {
        let Some(task) = self.task(client) else {
            let ended = match client.document(self.document) {
                Some(doc) => doc.state == jig_client::State::Ended,
                None => false,
            };
            return Err(if self.task_refusal(client).is_some() || (ended && !self.reading_final_task) {
                SendBlock::TaskRefused
            } else {
                SendBlock::Reading
            });
        };
        // A file-only send needs no words allowance.
        let me = sending_me(client);
        if me.is_none() && (mode != SendMode::Files || !words.is_empty() || beyond != 0) {
            return Err(SendBlock::Reading);
        }
        if self.sending(Sending::Message) {
            return Err(SendBlock::LastMessage);
        }
        if self.sending_files() {
            return Err(SendBlock::Uploading);
        }
        let message = if self.talking.is_some() { c::ActKind::Talk } else { c::ActKind::Message };
        if !allowed(task, message) {
            return Err(SendBlock::NoMessage);
        }
        if mode == SendMode::Files && !self.takes_files(client) {
            return Err(SendBlock::NoFiles);
        }
        if mode != SendMode::Supplied
            && let Some(me) = me
        {
            let over = super::composer::over(words, beyond, me.words_bytes);
            if over != 0 {
                return Err(SendBlock::Over { over });
            }
        }
        if !skein_lib::bytes::is_utf8(words) {
            return Err(SendBlock::InvalidWords);
        }
        Ok(task)
    }

    fn send(
        &mut self,
        env: &Env<Limits>,
        client: &Client,
        kind: Sending,
        supplied: Option<&[u8]>,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) {
        let message = supplied.unwrap_or(&self.words);
        let task = if kind == Sending::Message {
            let mode = if supplied.is_some() { SendMode::Supplied } else { SendMode::Composer };
            let Ok(task) = self.check_send(client, message, self.beyond, mode) else { return };
            task
        } else {
            let Some(task) = self.task(client) else { return };
            task
        };
        let me = sending_me(client);
        let resumes = self.talking.is_none()
            && match me {
                Some(me) => paused(&task.chip, me) && allowed(task, c::ActKind::Release),
                None => false,
            };
        let words = match kind {
            Sending::Message if !message.is_empty() => {
                let Ok(words) = c::Text::new(message.into(), env.limits.client.domain.long_text) else { return };
                Some(words)
            }
            Sending::Message => return,
            Sending::Stop | Sending::Resume | Sending::Seen | Sending::Close => None,
        };
        let ask = match kind {
            Sending::Message => {
                let words = words.as_ref().expect("message words checked").clone();
                if let Some(talk) = &self.talking {
                    c::Ask::Talk { project: talk.project, task: talk.task, words }
                } else if resumes {
                    c::Ask::Compound {
                        project: task.project,
                        operations: List::from_boxed(Box::new([
                            c::Operation::Message { project: task.project, task: self.task, words },
                            c::Operation::Release {
                                project: task.project,
                                task: self.task,
                                revision: c::Revision {
                                    value: super::task::chip_hold(&task.chip).expect("paused is held"),
                                },
                                again: None,
                            },
                        ])),
                    }
                } else {
                    c::Ask::Message { project: task.project, task: self.task, words }
                }
            }
            Sending::Resume if resumes => c::Ask::Release {
                project: task.project,
                task: self.task,
                revision: c::Revision { value: super::task::chip_hold(&task.chip).expect("paused is held") },
                again: None,
            },
            Sending::Stop if allowed(task, c::ActKind::Stop) => super::task::pause(task.project, self.task),
            Sending::Stop | Sending::Resume | Sending::Seen | Sending::Close => return,
        };
        if kind != Sending::Message && self.sending(kind) {
            return;
        }
        *serial = serial.checked_add(1).expect("chat keys fit");
        let key = Key { asker: Owner::Pages.asker(), number: *serial };
        if let Some(words) = words {
            let Some(me) = me else { return };
            if !self.thread.sending(key, me.party.number, words, 0) {
                self.outcome = Some(jig_client::Outcome::Limit);
                self.outcome_kind = Some(kind);
                return;
            }
            if supplied.is_none() {
                self.words = Box::default();
                self.beyond = 0;
            }
            self.change_asked = None;
        }
        self.pending.push((key, kind)).expect("one request per chat act fits");
        self.outcome = None;
        self.outcome_kind = None;
        out.push(Request::Client(jig_client::Event::Send {
            key,
            name: None,
            request: jig_client::Ask::Jig(Box::new(ask)),
        }));
        if kind == Sending::Message && supplied.is_none() {
            self.request_end(out);
        }
    }
}
fn ran_in(rows: &List<c::DecodedActivityLine>, task: u64) -> bool {
    for row in rows {
        if row.source.task == task {
            match &row.source.line {
                c::Activity::RunBegan { .. } | c::Activity::RunEnded { .. } | c::Activity::Turn { .. } => return true,
                c::Activity::TalkOpened { .. }
                | c::Activity::TalkEnded { .. }
                | c::Activity::Words { .. }
                | c::Activity::Heard(_)
                | c::Activity::Notified { .. }
                | c::Activity::Decided { .. }
                | c::Activity::Milestone { .. }
                | c::Activity::NowWritten { .. }
                | c::Activity::Stood { .. }
                | c::Activity::SessionEnded { .. }
                | c::Activity::Kept { .. } => {}
            }
        }
    }
    false
}

pub(super) fn conversation_thread(task: u64, limits: &Limits, thinking: bool, kept: Option<Kept>) -> Thread {
    let thread = match kept {
        Some(window) => Thread::resume(window),
        None => Thread::new(task, &thread_limits(limits)),
    };
    let thread = thread.with_catch_up(limits.kept.catch_up);
    if thinking { thread.with_thinking() } else { thread }
}

/// A screen and a half as a chat's opening reads hold it: the held lines'
/// weight, a screen and a half of an 80 by 24 terminal
/// (temper/docs/design/client/pages/chat/conversation.md, 2).
pub const OPENING_WEIGHT: u64 = 2_880;
#[must_use]
pub fn thread_limits(limits: &Limits) -> jig_client::thread::Limits {
    let bytes = match limits.window_bytes {
        Some(window) => window,
        None => limits.draw_document_bytes(),
    };
    jig_client::thread::Limits {
        lines: u32::try_from(bytes.checked_div(u64::from(c::LINE_ROOM)).expect("line room is nonzero"))
            .unwrap_or(u32::MAX),
        bytes,
        text: limits.client.domain.long_text,
        live: limits.client.domain.long_text,
    }
}
fn your_question(chip: &c::Chip, me: Option<u64>) -> bool {
    match chip.details.phase {
        c::ChipPhase::Person { .. } => match chip.executor {
            c::ChipExecutor::Party { party } => me == Some(party),
            c::ChipExecutor::Agent { .. }
            | c::ChipExecutor::Procedure { .. }
            | c::ChipExecutor::Role { .. }
            | c::ChipExecutor::Job { .. } => false,
        },
        c::ChipPhase::Waiting { .. }
        | c::ChipPhase::Active(_)
        | c::ChipPhase::Closing(_)
        | c::ChipPhase::Held { .. }
        | c::ChipPhase::Ended => false,
    }
}

#[expect(clippy::manual_find, reason = "step code uses a loop without a closure")]
fn named_chip(chips: &List<c::Chip>, task: u64) -> Option<&c::Chip> {
    for chip in chips {
        if chip.task == task {
            return Some(chip);
        }
    }
    None
}

pub(crate) fn page_task(page: Readout, task: u64) -> Option<Box<c::Task>> {
    match page {
        Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(task))) => Some(task),
        Readout::Jig(c::ReadResult::Value(c::ReadValue::Ended(value))) if value.matches(c::ObjectKey::Task(task)) => {
            if let c::EndedValue::Task { mut document, result } = value.value {
                document.result = Some(c::TaskResult::Document(result));
                Some(document)
            } else {
                None
            }
        }
        Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => None,
    }
}
fn handle(number: u64) -> Handle {
    Handle { asker: Owner::Pages.asker(), number }
}
fn unwatch(handle: Handle, out: &mut Queue<Request>) {
    out.push(Request::Client(jig_client::Event::Unwatch { handle }));
}
fn read(handle: Handle, read: Option<c::Read>, out: &mut Queue<Request>) {
    if let Some(read) = read {
        out.push(Request::Client(jig_client::Event::Read { handle, read: Readable::Jig(read) }));
    }
}
#[must_use]
pub fn allowed(task: &c::Task, act: c::ActKind) -> bool {
    match jig_client::facts::offer(task.acts.as_slice(), act) {
        Some(c::Admission::Allowed | c::Admission::Bounded { .. }) => true,
        Some(c::Admission::Proposed { .. } | c::Admission::Refused(_)) | None => false,
    }
}
fn sending_me(client: &Client) -> Option<&c::Me> {
    match latest(client, super::me_handle()) {
        Some(Latest::Jig(c::Delivery::Me(me))) => Some(me.as_ref()),
        Some(Latest::Jig(_) | Latest::Family(_)) | None => None,
    }
}

fn latest(client: &Client, handle: Handle) -> Option<&Latest> {
    client.document(handle)?.latest
}

fn ask_activity(asking: &mut Asking, handle: Handle, read: Option<c::Read>, out: &mut Queue<Request>) {
    if let Some(read) = read {
        asking.ask(handle, read, out);
    }
}

fn streamed_call(text: Option<&c::RunText>) -> Option<&c::CurrentCall> {
    match text?.call.as_ref() {
        Some(c::LiveCall::Raw(call)) => Some(call),
        Some(c::LiveCall::Decoded(_)) | None => None,
    }
}

fn current_call(call: Option<&c::CurrentCall>, text: Option<&c::RunText>) -> Option<CurrentCall> {
    if let Some(call) = call {
        return Some(CurrentCall::Making(Box::new(call.clone())));
    }
    let text = text?;
    let writing = text.writing.as_ref()?;
    Some(CurrentCall::Writing(Box::new(c::CurrentCall {
        identity: c::CallIdentity {
            owner: skein_lib::Token::new(text.attempt),
            sequence: text.turn.number,
            retry: text.turn.retry,
            id: writing.id.clone(),
        },
        tool: writing.tool.clone(),
        input: if writing.from == 0 {
            writing.input.clone()
        } else {
            c::Text::new(Box::default(), 0).expect("empty input fits")
        },
        cut: writing.cut,
        began: None,
    })))
}

fn run_notes(call: Option<&c::CurrentCall>) -> bool {
    match call {
        Some(call) => document::writes(call.tool.bytes()),
        None => false,
    }
}

/// The person's own pause (client/pages/README.md): held by a placed hold of theirs, mode Stop, over the task's own subtree.
#[must_use]
pub fn paused(chip: &c::Chip, me: &c::Me) -> bool {
    let c::ChipPhaseFacts { phase, details } = chip.details.as_ref();
    match phase {
        c::ChipPhase::Held { .. } => {
            let Some(hold) = &details.hold else { return false };
            let Some(placed) = &hold.placed else { return false };
            placed.mode == c::HoldMode::Stop
                && placed.scope == (c::HoldScope::Subtree { task: chip.task })
                && !placed.lifted
                && placed.owner == (c::HoldOwner::Party { person: me.party.number })
        }
        c::ChipPhase::Waiting { .. }
        | c::ChipPhase::Active(_)
        | c::ChipPhase::Person { .. }
        | c::ChipPhase::Closing(_)
        | c::ChipPhase::Ended => false,
    }
}

fn newer_decision(decided: Option<(u64, Wall)>, number: u64) -> bool {
    match decided {
        Some((previous, _)) => number >= previous,
        None => true,
    }
}
