//! A piece at Work, without the Details reads (temper/docs/design/client/pages/piece.md, 1–3).
mod actions;
mod live;
mod needs;
mod parts;
pub mod timeline;

pub use actions::{Control, Offers};
pub use needs::Need;
pub(in crate::pages) use parts::task_end;
pub use parts::{End, Ending, Part, Progress};

use crate::pages::{self, Request, decided, project_ways, report, task};
use crate::{Address, Limits};
use alloc::boxed::Box;
use jig_client::{Client, Family, Handle, Latest, Readable, Readout, Told, Watchable, Why, contract as c};
use skein_lib::{Env, List, Map, Queue, Time, Wall, bytes::copy_of};
use temper_client_protocol_wire::v1 as w;

#[derive(Debug)]
pub struct TrailLink {
    pub task: u64,
    pub title: Box<[u8]>,
}
impl TrailLink {
    #[must_use]
    pub const fn address(&self) -> Address {
        Address::Work { task: self.task }
    }
}

/// Live facts use the same state policy as Home, without treating every success as a landing.
#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Live(pages::goals::State),
    Ended(Ending),
}

#[derive(Debug)]
pub struct Piece {
    number: u64,
    watch: Handle,
    retained: Option<Handle>,
    document: Option<Box<c::Task>>,
    document_read: task::DocumentRead,
    retained_at: Option<Wall>,
    trail: List<TrailLink>,
    ancestor_way: Option<Box<[u8]>>,
    ancestor: Option<(u64, Handle)>,
    requester: Option<(timeline::Title, Option<u64>)>,
    related: Option<Related>,
    actions: actions::Actions,
    timeline: timeline::Timeline,
}

#[derive(Debug)]
struct Related {
    tree: Handle,
    inbox: Handle,
    report: Handle,
    reporting: Flight,
    headline: Option<Box<[u8]>>,
    ways: project_ways::Watch,
    offered: List<w::WayRow>,
    change: Option<Handle>,
    pull: Option<super::pull::PullRequest>,
    live: Option<pages::tasks::Tasks>,
    parts: parts::Parts,
    needs: needs::Needs,
}

impl Piece {
    pub(in crate::pages) fn open(number: u64, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let watch = watch(Watchable::Jig(c::Subject::Task { task: number }), next, out);
        Self {
            number,
            watch,
            retained: None,
            document: None,
            document_read: task::DocumentRead::Reading,
            retained_at: None,
            trail: List::uncapped(),
            ancestor_way: None,
            ancestor: None,
            requester: None,
            related: None,
            actions: actions::Actions::new(),
            timeline: timeline::Timeline::new(),
        }
    }

    #[must_use]
    pub const fn number(&self) -> u64 {
        self.number
    }
    #[must_use]
    pub fn document(&self) -> Option<&c::Task> {
        self.document.as_deref()
    }
    #[must_use]
    pub const fn document_read(&self) -> task::DocumentRead {
        self.document_read
    }
    #[must_use]
    pub fn tasks_address(&self) -> Option<Address> {
        Some(pages::tasks::detail_address(self.document()?.project, self.number))
    }
    #[must_use]
    pub fn pull(&self) -> Option<&super::pull::PullRequest> {
        if !super::can_have_pull(self.document()?) {
            return None;
        }
        self.related.as_ref()?.pull.as_ref()
    }
    #[must_use]
    pub fn live(&self) -> Option<&pages::tasks::Tasks> {
        self.related.as_ref()?.live.as_ref()
    }
    #[must_use]
    pub fn trail(&self) -> &[TrailLink] {
        self.trail.as_slice()
    }
    #[must_use]
    pub fn parts(&self) -> &[Part] {
        match &self.related {
            Some(related) => related.parts(),
            None => &[],
        }
    }
    #[must_use]
    pub fn needs(&self) -> &[Need] {
        match &self.related {
            Some(related) => related.needs(),
            None => &[],
        }
    }
    #[must_use]
    pub fn ways(&self) -> &[w::WayRow] {
        match &self.related {
            Some(related) => related.ways(),
            None => &[],
        }
    }
    #[must_use]
    pub fn tag_place(&self, name: &[u8]) -> u32 {
        project_ways::place(self.ways(), name)
    }
    #[must_use]
    #[expect(clippy::manual_find, reason = "the step subset uses a loop for the retained name lookup")]
    pub fn way(&self) -> Option<&w::WayRow> {
        let task = self.document()?;
        let name = if task.work == self.number { &task.recipes.as_ref()?.name } else { self.ancestor_way.as_ref()? };
        for row in self.ways() {
            if row.name == *name {
                return Some(row);
            }
        }
        None
    }
    #[must_use]
    pub fn headline(&self) -> Option<&[u8]> {
        self.related.as_ref()?.headline.as_deref()
    }
    #[must_use]
    pub fn reds_owed(&self) -> Option<u32> {
        self.related.as_ref()?.parts.reds(self.number)
    }
    #[must_use]
    pub fn progress(&self) -> Progress {
        parts::progress(self.parts())
    }
    #[must_use]
    pub fn state(&self) -> Option<State> {
        let task = self.document()?;
        if let Some(end) = self.end() {
            return Some(State::Ended(end.state));
        }
        Some(State::Live(pages::goals::state(
            &task.chip,
            !self.needs().is_empty(),
            self.headline().is_some(),
            self.progress().shares.total,
        )))
    }
    #[must_use]
    pub fn since(&self) -> Option<Wall> {
        Some(self.document()?.made)
    }
    #[must_use]
    pub fn end(&self) -> Option<End> {
        let end = task_end(self.document()?, self.retained_at)?;
        Some(parts::timeline_end(end, self.timeline.outcome(self.number)))
    }
    #[must_use]
    pub const fn timeline(&self) -> &timeline::Timeline {
        &self.timeline
    }
    #[must_use]
    pub fn landing(&self) -> Option<&timeline::Landing> {
        self.timeline.outcome(self.number)?.landing()
    }

    pub(in crate::pages) fn show_earlier(&mut self, next: &mut u64, out: &mut Queue<Request>) {
        self.timeline.earlier(next, out);
        if let Some(related) = &mut self.related {
            related.parts.apply_history(&self.timeline);
        }
    }

    #[must_use]
    pub fn offers(&self, me: Option<&c::Me>) -> Offers {
        actions::offers(self.acting_document(), me)
    }
    #[must_use]
    pub fn words(&self) -> &[u8] {
        &self.actions.words
    }
    #[must_use]
    pub const fn beyond(&self) -> u64 {
        self.actions.beyond
    }
    #[must_use]
    pub const fn composer_focus(&self) -> u64 {
        self.actions.focus
    }
    #[must_use]
    pub fn outcome(&self) -> Option<&jig_client::Outcome> {
        self.actions.outcome.as_ref()
    }
    #[must_use]
    pub fn sending(&self, kind: task::Sending) -> bool {
        self.actions.sending(kind)
    }

    pub(in crate::pages) fn write(&mut self, words: Box<[u8]>, limits: &Limits) {
        (self.actions.words, self.actions.beyond) = pages::composer::held(words, limits.client.domain.long_text);
    }
    pub(in crate::pages) fn send(
        &mut self,
        kind: task::Sending,
        client: &Client,
        limits: &Limits,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) -> Option<jig_client::Key> {
        if kind == task::Sending::Message {
            self.actions.focus = self.actions.focus.checked_add(1).expect("focus count fits");
        }
        if self.document_read != task::DocumentRead::Ready {
            return None;
        }
        let task = self.document.as_deref()?;
        self.actions.send(task, kind, pages::accounts::current_me(client), limits, serial, out)
    }

    pub(in crate::pages) const fn next_deadline(&self) -> Option<Time> {
        let mut due = self.timeline.next_deadline();
        if let Some(related) = &self.related {
            due = pages::activity::earliest(due, related.ways.next_deadline());
            if let Some(live) = &related.live {
                due = pages::activity::earliest(due, live.next_deadline());
                due = pages::activity::earliest(due, live.next_age());
            }
        }
        due
    }

    pub(in crate::pages) fn fire(
        &mut self,
        env: &Env<Limits>,
        client: &Client,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) {
        self.timeline.fire(env.now, next, out);
        if let Some(related) = &mut self.related {
            related.ways.fire(client, next, env, out);
            if let Some(live) = &mut related.live {
                live.configure(env, client, next, out);
                live.advance_ages(env.now);
            }
            related.parts.apply_history(&self.timeline);
        }
    }

    fn acting_document(&self) -> Option<&c::Task> {
        if self.document_read == task::DocumentRead::Ready { self.document() } else { None }
    }

    pub(in crate::pages) fn leave(&mut self, out: &mut Queue<Request>) {
        pages::unwatch(self.watch, out);
        self.timeline.leave(out);
        if let Some(handle) = self.retained {
            pages::unwatch(handle, out);
        }
        if let Some((_, handle)) = self.ancestor {
            pages::unwatch(handle, out);
        }
        if let Some(related) = &mut self.related {
            related.leave(out);
        }
    }

    pub(in crate::pages) fn told(
        &mut self,
        client: &Client,
        env: &Env<Limits>,
        told: &Told,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> bool {
        match told {
            Told::Changed { handle } if *handle == self.watch => {
                if let Some(document) = client.document(*handle)
                    && document.too_large.is_none()
                    && let Some(Latest::Jig(c::Delivery::Task(task))) = document.latest
                    && task.chip.task == self.number
                {
                    let marked = self.receive(task, None, env, client, next, out);
                    self.sync_timeline(client, marked, next, out);
                }
                return true;
            }
            Told::Ended { handle, why } if *handle == self.watch => {
                if *why == Why::SubjectEnded || *why == Why::Unknown {
                    if self.retained.is_none() {
                        self.document_read = task::DocumentRead::Reading;
                        self.retained = Some(pages::read(c::Read::Task { task: self.number }, next, out));
                    }
                } else {
                    self.document_read = task::DocumentRead::Ended { why: watch_failure(*why), retry_at: None };
                    if *why == Why::NotAllowed || *why == Why::SignedOut {
                        self.document = None;
                        self.trail.clear();
                        self.requester = None;
                        self.ancestor_way = None;
                        self.timeline.leave(out);
                        self.timeline = timeline::Timeline::new();
                        if let Some((_, handle)) = self.ancestor.take() {
                            pages::unwatch(handle, out);
                        }
                        if let Some(mut related) = self.related.take() {
                            related.leave(out);
                        }
                    }
                }
                return true;
            }
            Told::Page { handle, page } if Some(*handle) == self.retained => {
                self.retained = None;
                if let Some((task, at)) = decided::task_read(page, self.number) {
                    let marked = self.receive(task, at, env, client, next, out);
                    self.sync_timeline(client, marked, next, out);
                } else {
                    self.document_read =
                        task::DocumentRead::Ended { why: pages::activity::read_end(client, page), retry_at: None };
                }
                return true;
            }
            Told::Page { handle, page } if Some(*handle) == self.ancestor_handle() => {
                let (number, _) = self.ancestor.take().expect("ancestor requested");
                if let Some((task, _)) = decided::task_read(page, number) {
                    self.receive_requester(task, next, out);
                    self.sync_timeline(client, false, next, out);
                }
                return true;
            }
            Told::Answered { key, outcome } => return self.actions.answered(*key, outcome),
            Told::Changed { .. }
            | Told::Ended { .. }
            | Told::Page { .. }
            | Told::Text { .. }
            | Told::Link { .. }
            | Told::Pending { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. } => {}
        }
        let Some(document) = &self.document else { return false };
        let Some(related) = &mut self.related else { return false };
        if self.timeline.told(env.now, told, next, out) {
            related.parts.apply_history(&self.timeline);
            return true;
        }
        if !related.told(document, client, env, told, next, out) {
            return false;
        }
        let marked = related.history_mark(client, told);
        self.sync_timeline(client, marked, next, out);
        true
    }

    fn sync_timeline(&mut self, client: &Client, marked: bool, next: &mut u64, out: &mut Queue<Request>) {
        let Some(document) = &self.document else { return };
        let Some(related) = &mut self.related else { return };
        let party = match pages::accounts::current_me(client) {
            Some(me) => Some(me.party.number),
            None => None,
        };
        let mut trail = Map::with_capacity(self.trail.len());
        for link in &self.trail {
            let title = timeline::Title { job: None, title: link.title.clone(), address: Some(link.address()) };
            trail.insert(link.task, title).expect("one history link per requester");
        }
        let context = timeline::Context {
            project: document.project,
            task: self.number,
            party,
            made_at: document.made,
            making: making(document.requester, party, self.requester.as_ref()),
            reds: related.parts.history_reds.clone(),
            ready: related.parts.history_ready(),
            head: timeline::Subject {
                title: timeline::Title {
                    job: None,
                    title: copy_of(document.chip.title.bytes()),
                    address: Some(Address::Work { task: self.number }),
                },
                forge: head_history(document),
                end: task_end(document, self.retained_at),
                closed_by: parts::closed_by(&document.chip),
            },
            direct: related.parts.history.clone(),
            trail,
        };
        self.timeline.sync(context, marked, next, out);
        related.parts.apply_history(&self.timeline);
    }

    fn receive(
        &mut self,
        task: &c::Task,
        at: Option<Wall>,
        env: &Env<Limits>,
        client: &Client,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> bool {
        let (activity, lineage) = if let Some(old) = &self.document {
            (
                old.last_activity != task.last_activity,
                (old.project, old.work, old.requester) != (task.project, task.work, task.requester),
            )
        } else {
            (true, true)
        };
        if lineage {
            if let Some((_, handle)) = self.ancestor.take() {
                pages::unwatch(handle, out);
            }
            self.trail.clear();
            self.ancestor_way = None;
            self.requester = None;
            if let c::Requester::Task(requester) = task.requester
                && requester != self.number
            {
                self.read_requester(requester, next, out);
            }
        }
        self.document = Some(Box::new(task.clone()));
        self.document_read = task::DocumentRead::Ready;
        self.retained_at = at;
        if let Some(related) = &self.related
            && related.parts.project() != task.project
        {
            self.related.take().expect("old project reads").leave(out);
            self.timeline.leave(out);
            self.timeline = timeline::Timeline::new();
        }
        if let Some(related) = &mut self.related {
            if activity {
                related.read_report(task, out);
                related.needs.refresh(task, out);
                related.parts.refresh(out);
            }
        } else {
            self.related = Some(Related::open(task, env, next, out));
        }
        let related = self.related.as_mut().expect("piece reads are open");
        related.sync_live(task, env, client, next, out);
        activity || lineage
    }

    fn ancestor_handle(&self) -> Option<Handle> {
        let (_, handle) = self.ancestor?;
        Some(handle)
    }

    fn read_requester(&mut self, number: u64, next: &mut u64, out: &mut Queue<Request>) {
        self.ancestor = Some((number, pages::read(c::Read::Task { task: number }, next, out)));
    }

    fn receive_requester(&mut self, task: &c::Task, next: &mut u64, out: &mut Queue<Request>) {
        let Some(document) = self.document() else { return };
        let number = task.chip.task;
        let same_work = task.project == document.project && task.work == document.work;
        let on_trail = same_work && task.work != 0 && document.work != self.number;
        let title = copy_of(task.chip.title.bytes());
        if document.requester == c::Requester::Task(number) {
            // A conversation is linked as the viewer's chat only for its owner.
            let chat_owner = if let c::Requester::Person(person) = task.requester
                && task.flags.conversation
            {
                Some(person)
            } else {
                None
            };
            let address = if on_trail { Address::Work { task: number } } else { Address::Task { task: number } };
            self.requester =
                Some((timeline::Title { job: None, title: title.clone(), address: Some(address) }, chat_owner));
        }
        if !on_trail {
            return;
        }
        if task.work == number {
            self.ancestor_way = match &task.recipes {
                Some(recipes) => Some(recipes.name.clone()),
                None => None,
            };
        }
        let mut link = TrailLink { task: number, title };
        for held in self.trail.iter_mut() {
            core::mem::swap(held, &mut link);
        }
        self.trail.push(link).expect("one link per readable requester");
        if task.work != number
            && let c::Requester::Task(requester) = task.requester
            && requester != self.number
        {
            for link in &self.trail {
                if link.task == requester {
                    return;
                }
            }
            self.read_requester(requester, next, out);
        }
    }
}

fn making(
    requester: c::Requester,
    party: Option<u64>,
    read: Option<&(timeline::Title, Option<u64>)>,
) -> timeline::Kind {
    match requester {
        c::Requester::Person(person) => timeline::Kind::Started { by_you: party == Some(person), chat: None },
        c::Requester::Task(task) => match read {
            Some((title, owner)) if owner.is_some() && *owner == party => timeline::Kind::Started {
                by_you: true,
                chat: Some(timeline::Title {
                    job: None,
                    title: title.title.clone(),
                    address: Some(Address::Chat { task }),
                }),
            },
            Some((title, _)) => timeline::Kind::PlannedBy { requester: Some(title.clone()) },
            None => timeline::Kind::PlannedBy { requester: None },
        },
        c::Requester::Deployment { .. } => timeline::Kind::Started { by_you: false, chat: None },
    }
}

impl Related {
    fn open(task: &c::Task, env: &Env<Limits>, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let limits = &env.limits;
        let window = limits.client.domain.rows;
        let tree = watch(Watchable::Jig(c::Subject::Tree { task: task.chip.task, window }), next, out);
        let inbox = watch(
            Watchable::Jig(c::Subject::Inbox { project: Some(task.project), window, parts: List::with_capacity(0) }),
            next,
            out,
        );
        let report = pages::handle(next);
        let ways = project_ways::Watch::new(task.project, next, env, out);
        let mut change = None;
        if head_history(task)
            && let Some(subject) =
                temper_client_domain_forge::forge::history::change_watching(task.project, task.chip.task)
        {
            change = Some(watch(subject, next, out));
        }
        let mut related = Self {
            tree,
            change,
            pull: None,
            live: None,
            inbox,
            report,
            ways,
            offered: List::with_capacity(0),
            reporting: Flight::Idle,
            headline: None,
            parts: parts::Parts::open(task, limits, next, out),
            needs: needs::Needs::open(task, next, out),
        };
        related.read_report(task, out);
        related
    }
    fn parts(&self) -> &[Part] {
        self.parts.rows.as_slice()
    }
    fn needs(&self) -> &[Need] {
        self.needs.rows.as_slice()
    }
    fn ways(&self) -> &[w::WayRow] {
        self.offered.as_slice()
    }
    fn read_report(&mut self, task: &c::Task, out: &mut Queue<Request>) {
        if self.reporting.begin() {
            read(self.report, report::read(task.project, task.chip.task), out);
        }
    }
    fn told(
        &mut self,
        task: &c::Task,
        client: &Client,
        env: &Env<Limits>,
        told: &Told,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> bool {
        if let Some(live) = &mut self.live
            && live.told(told, env, client, next, out)
        {
            return true;
        }
        match self.ways.told(told, client, env, out) {
            project_ways::Update::Unrelated => {}
            project_ways::Update::Shown(panel) => {
                self.offered = panel.offered;
                return true;
            }
            project_ways::Update::Behind => return true,
            project_ways::Update::TooLarge | project_ways::Update::Ended => {
                self.offered.clear();
                return true;
            }
        }
        let handled = match told {
            Told::Changed { handle } if *handle == self.tree || *handle == self.inbox => {
                self.needs.refresh(task, out);
                if *handle == self.tree {
                    self.parts.refresh(out);
                }
                true
            }
            Told::Changed { handle } if Some(*handle) == self.change => {
                self.pull = if super::can_have_pull(task) {
                    super::pull::watched(client, *handle, task.chip.task, env.limits.forge)
                } else {
                    None
                };
                true
            }
            Told::Ended { handle, .. } if Some(*handle) == self.change => {
                self.pull = None;
                true
            }
            Told::Page { handle, page } if *handle == self.report && self.reporting.active() => {
                if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(notes))) = page {
                    self.headline = match report::newest(&notes.rows) {
                        Some(note) => Some(copy_of(report::headline(note))),
                        None => None,
                    };
                }
                if self.reporting.finish() {
                    self.read_report(task, out);
                }
                true
            }
            Told::Changed { .. }
            | Told::Ended { .. }
            | Told::Page { .. }
            | Told::Text { .. }
            | Told::Answered { .. }
            | Told::Link { .. }
            | Told::Pending { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. } => {
                self.needs.told(task, told, next, out) || self.parts.told(client, &env.limits, told, next, out)
            }
        };
        if handled {
            self.decorate(task, client);
        }
        handled
    }
    fn decorate(&mut self, task: &c::Task, client: &Client) {
        let tree = match client.document(self.tree) {
            Some(document) => match document.latest {
                Some(Latest::Jig(c::Delivery::Tree(tree))) if document.too_large.is_none() => tree.rows.as_slice(),
                Some(Latest::Jig(_) | Latest::Family(_)) | None => &[],
            },
            None => &[],
        };
        for part in self.parts.rows.iter_mut() {
            part.waiting_on_you = part.waiting(pages::accounts::current_me(client), self.needs.rows.as_slice(), tree);
        }
        self.needs.titles(task.chip.task, tree, self.parts.rows.as_slice());
    }
    fn history_mark(&self, client: &Client, told: &Told) -> bool {
        let Told::Changed { handle } = told else { return false };
        if self.parts.history_mark(client, *handle) {
            return true;
        }
        if Some(*handle) == self.change {
            return family(client, *handle).is_some();
        }
        if (*handle == self.tree || *handle == self.inbox)
            && let Some(document) = client.document(*handle)
            && document.too_large.is_none()
            && let Some(Latest::Jig(c::Delivery::Tree(_) | c::Delivery::Inbox(_))) = document.latest
        {
            return true;
        }
        false
    }
    fn leave(&mut self, out: &mut Queue<Request>) {
        for handle in [Some(self.tree), Some(self.inbox), Some(self.report), self.change].into_iter().flatten() {
            pages::unwatch(handle, out);
        }
        if let Some(live) = &mut self.live {
            live.leave(out);
        }
        self.ways.leave(out);
        self.parts.leave(out);
        self.needs.leave(out);
    }
}

/// Coalesce marks while a read (possibly several pages) has the channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flight {
    Idle,
    Reading,
    Again,
}
impl Flight {
    fn begin(&mut self) -> bool {
        if *self == Self::Idle {
            *self = Self::Reading;
            true
        } else {
            *self = Self::Again;
            false
        }
    }
    const fn active(self) -> bool {
        match self {
            Self::Idle => false,
            Self::Reading | Self::Again => true,
        }
    }
    fn finish(&mut self) -> bool {
        core::mem::replace(self, Self::Idle) == Self::Again
    }
}

fn head_history(task: &c::Task) -> bool {
    if let c::TaskContractDocument::Change { connector, .. } = task.result_contract {
        return connector == temper_client_protocol_wire::FORGE;
    }
    parts::forge_history(&task.chip)
}

fn watch(subject: Watchable, next: &mut u64, out: &mut Queue<Request>) -> Handle {
    let handle = pages::handle(next);
    out.push(Request::Client(jig_client::Event::Watch { handle, subject }));
    handle
}
fn read(handle: Handle, read: c::Read, out: &mut Queue<Request>) {
    out.push(Request::Client(jig_client::Event::Read { handle, read: Readable::Jig(read) }));
}
fn family(client: &Client, handle: Handle) -> Option<&Family> {
    let document = client.document(handle)?;
    if document.too_large.is_none()
        && let Some(Latest::Family(record)) = document.latest
    {
        return Some(record);
    }
    None
}
fn watch_failure(why: Why) -> task::ReadEnd {
    match why {
        Why::NotServed => task::ReadEnd::NotServed,
        Why::Unknown | Why::SubjectEnded => task::ReadEnd::Unknown,
        Why::NotAllowed => task::ReadEnd::NotAllowed,
        Why::SignedOut => task::ReadEnd::SignedOut,
        Why::Limit => task::ReadEnd::Limit,
    }
}
