//! A chat's copy, accepts and attendance (temper/docs/design/client/tui/pages/copy.md, 2, 5 and 8).
mod changes;
use super::{Chat, Request, document::Mode, handle, unwatch};
use crate::{Limits, forge, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Client, Family, Handle, Key, Latest, Progress, Retry, Told, Watchable, contract as c};
use skein_lib::{Env, List, Map, Queue, Time, Wall};
use temper_client_protocol_wire::{self as wire, v1 as w};

#[derive(Debug, PartialEq, Eq)]
pub enum Copy<'a> {
    Unknown,
    None,
    Held(&'a w::CopyAnswer),
}

pub const ACCEPTS: u32 = 16;

#[derive(Debug, PartialEq, Eq)]
pub struct Accept {
    pub offer: w::StandingOffer,
    pub exit: Option<w::ChatExit>,
    pub place: u32,
    pub asked: Wall,
    pub busy: bool,
    pub again: bool,
    pub answer: Accepted,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Accepted {
    Asked,
    Landing {
        task: u64,
    },
    Started {
        task: u64,
        after: Option<u64>,
        goals: Box<[u64]>,
    },
    Refused(w::LandRefusal),
    /// Jig's refusal record, kept whole for the caller to word.
    CoreRefused(Box<[u8]>),
    Lost,
}

#[derive(Debug)]
enum Read {
    Unknown,
    None,
    Held(Box<w::CopyAnswer>),
}

impl Read {
    fn held(&self) -> Option<&w::CopyAnswer> {
        match self {
            Self::Unknown | Self::None => None,
            Self::Held(copy) => Some(copy),
        }
    }
}

#[derive(Debug)]
pub(super) struct Watching {
    handle: Handle,
    read: Read,
    accepts: List<Accept>,
    pending: Option<Key>,
    changes: Option<changes::Spans>,
}

impl Chat {
    /// The latest copy answer.
    #[must_use]
    pub fn copy(&self) -> Copy<'_> {
        let Some(copy) = &self.copy else { return Copy::Unknown };
        match &copy.read {
            Read::Unknown => Copy::Unknown,
            Read::None => Copy::None,
            Read::Held(copy) => Copy::Held(copy),
        }
    }

    /// The copy's work names the person task that asks about each of its questions.
    #[must_use]
    pub fn has_card(&self, task: u64) -> bool {
        if let Copy::Held(copy) = self.copy() {
            for work in &copy.started {
                for question in &work.questions {
                    if question.card == Some(task) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// The latest accepts this page sent, in sending order.
    #[must_use]
    pub fn accepts(&self) -> &[Accept] {
        match &self.copy {
            Some(copy) => copy.accepts.as_slice(),
            None => &[],
        }
    }

    /// The last answer taken for this span, kept while a newer one is read.
    #[must_use]
    pub fn copy_changes(&self, since: w::CopySince) -> Option<&w::CopyChangesShown> {
        self.copy.as_ref()?.changes.as_ref()?.shown(since)
    }

    /// Whether this span awaits its diff without a diff already held.
    #[must_use]
    pub fn copy_diff_loading(&self, since: w::CopySince) -> bool {
        let Some(copy) = &self.copy else { return false };
        let Some(changes) = &copy.changes else { return false };
        changes.diff_loading(since)
    }

    /// The turn span last taken for this ended run, for the life of the page.
    #[must_use]
    pub fn copy_run_changes(&self, attempt: u64) -> Option<&w::CopyChangesShown> {
        self.copy.as_ref()?.changes.as_ref()?.run(attempt)
    }

    pub(in crate::pages) fn watch_copy(&mut self, changes: Option<forge::Limits>, out: &mut Queue<Request>) {
        if self.copy.is_some() {
            return;
        }
        let handle = handle(self.next);
        self.next = self.next.checked_add(1).expect("chat handles fit");
        self.copy = Some(Watching {
            handle,
            read: Read::Unknown,
            accepts: List::with_capacity(ACCEPTS),
            pending: None,
            changes: match changes {
                Some(limits) => Some(changes::Spans::new(self.task, limits)),
                None => None,
            },
        });
        let bytes = wire::watching(&w::Watching { watch: w::Watch::Copy(w::CopySubject { task: self.task }) });
        out.push(Request::Client(jig_client::Event::Watch {
            handle,
            subject: Watchable::Family {
                scope: c::Scope::Deployment,
                window: c::Window { rows: 1, after: None },
                record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
            },
        }));
    }

    pub(super) fn copy_reading(&self) -> bool {
        let Some(copy) = &self.copy else { return false };
        let Some(changes) = &copy.changes else { return false };
        changes.reading()
    }

    pub(super) fn leave_copy(&self, out: &mut Queue<Request>) {
        if let Some(copy) = &self.copy {
            unwatch(copy.handle, out);
            if let Some(changes) = &copy.changes {
                changes.leave(out);
            }
        }
    }

    pub(super) fn set_mode(&mut self, client: &Client, mode: Mode, out: &mut Queue<Request>) {
        let allowed = match self.copy() {
            Copy::Held(_) => true,
            Copy::Unknown | Copy::None => self.offers_draft(client),
        };
        if !allowed {
            return;
        }
        self.mode = mode;
        self.sync_copy_changes(client, out);
    }

    pub(super) fn sync_copy_changes(&mut self, client: &Client, out: &mut Queue<Request>) {
        let Some(copy) = &self.copy else { return };
        if copy.changes.is_none() || copy.read.held().is_none() {
            return;
        }
        let ended = self.finished_copy_run(client);
        let copy = self.copy.as_mut().expect("copy watch held");
        copy.sync_changes(self.mode, ended, &mut self.next, out);
    }

    fn finished_copy_run(&self, client: &Client) -> Option<u64> {
        use jig_client::thread::window::End;

        // The engine serves only its latest attempt. Older pages and a tail still being
        // caught up cannot establish which ended run owns a new answer.
        if !self.thread.caught_up() || !self.thread.lines.edges.reaches(End::Before) {
            return None;
        }
        let mut ended = None;
        for row in &self.thread.lines.rows {
            if let c::Activity::RunEnded { attempt, .. } = row.source.line {
                ended = Some(attempt);
                break;
            }
            if let c::Activity::RunBegan { .. } | c::Activity::Turn { .. } = row.source.line {
                return None;
            }
        }
        let ended = ended?;
        if let Some(task) = self.task(client)
            && let c::ChipPhase::Active(c::RunStage::Claimed { attempt } | c::RunStage::Running { attempt })
            | c::ChipPhase::Closing(c::ClosingStage::Run { attempt }) = task.chip.details.phase
            && attempt > ended
        {
            return None;
        }
        if self.thread.attempt > Some(ended) {
            return None;
        }
        Some(ended)
    }

    pub(super) fn fire_copy_changes(&mut self, now: Time, out: &mut Queue<Request>) {
        if let Some(copy) = &mut self.copy
            && copy.read.held().is_some()
            && let Some(changes) = &mut copy.changes
        {
            changes.fire(self.mode, now, out);
        }
    }

    pub(super) fn copy_changes_deadline(&self) -> Option<Time> {
        let copy = self.copy.as_ref()?;
        copy.read.held()?;
        copy.changes.as_ref()?.next_deadline()
    }

    pub(in crate::pages) fn tour_offer_ready(&self, client: &Client, project: u32, number: u32) -> Option<bool> {
        let copy = self.copy.as_ref()?;
        let task_state = state(client.document(self.document));
        let copy_state = state(client.document(copy.handle));
        if task_state == Some(jig_client::State::Ended) || copy_state == Some(jig_client::State::Ended) {
            return Some(false);
        }
        if task_state == Some(jig_client::State::Live) && copy_state == Some(jig_client::State::Live) {
            let ours = if let Some(task) = self.task(client) {
                task.project == project && task.chip.task == self.task
            } else {
                false
            };
            if ours
                && copy.pending.is_none()
                && let Some(held) = copy.read.held()
            {
                return Some(standing(held, number).is_some());
            }
            return Some(false);
        }
        None
    }

    pub(in crate::pages) fn accept_offer(
        &mut self,
        number: u32,
        client: &Client,
        env: &Env<Limits>,
        serial: &mut u64,
        out: &mut Queue<Request>,
    ) -> Option<Key> {
        if let Some(copy) = &mut self.copy
            && copy.pending.is_some()
        {
            copy.last_sent_mut().again = true;
            return None;
        }
        let project = self.task(client)?.project;
        let copy = self.copy.as_mut()?;
        let held = copy.read.held()?;
        let standing = standing_offers(held);
        let offer = *standing.get(&number)?;
        let mut place = 1_u32;
        for (&newer, _) in standing.iter().rev() {
            if newer == number {
                break;
            }
            place = place.saturating_add(1);
        }
        let request = w::Request::AcceptOffer(w::AcceptOffer {
            project,
            task: self.task,
            offer: number,
            budget: w::OpenBudget::AsAllowed,
        });
        let request = forge::family::scoped_request(c::Scope::Project(project), request, &env.limits.forge)?;
        let accept = Accept {
            offer: offer.clone(),
            exit: exit(held, offer).cloned(),
            place,
            asked: env.wall,
            busy: false,
            again: false,
            answer: Accepted::Asked,
        };
        if let Err(mut accept) = copy.accepts.push(accept) {
            // Shift from the newest end so the pending accept stays last.
            for previous in copy.accepts.iter_mut().rev() {
                core::mem::swap(previous, &mut accept);
            }
        }
        let key = send(request, serial, out);
        copy.pending = Some(key);
        Some(key)
    }

    pub(in crate::pages) fn copy_told(
        &mut self,
        client: &Client,
        told: &Told,
        env: &Env<Limits>,
        out: &mut Queue<Request>,
    ) -> bool {
        let Some(copy) = &self.copy else { return false };
        let ended = if let Told::Page { handle, .. } = told
            && let Some(changes) = &copy.changes
            && changes.taking_turn(*handle)
            && copy.read.held().is_some()
        {
            self.finished_copy_run(client)
        } else {
            None
        };
        let copy = self.copy.as_mut().expect("copy watch held");
        match told {
            Told::Changed { handle } if *handle == copy.handle => {
                if !copy.changed(client, env.limits.forge, &mut self.files) {
                    return false;
                }
                let head = match copy.read.held() {
                    Some(held) => Some(held.head),
                    None => None,
                };
                self.observe_file_close(client);
                self.sync_copy_changes(client, out);
                if let Some(head) = head {
                    self.views.copy_head(self.task, head, out);
                }
                true
            }
            Told::Page { handle, page } => {
                let Some(changes) = &mut copy.changes else { return false };
                changes.page(env.now, client, *handle, page, copy.read.held(), ended)
            }
            Told::Ended { handle, why } if *handle == copy.handle => {
                if *why == jig_client::Why::SubjectEnded {
                    self.files.remember_never_reached(copy.read.held());
                }
                copy.read = Read::Unknown;
                true
            }
            Told::Pending { key } if Some(*key) == copy.pending => {
                if let Some(pending) = client.pending(*key)
                    && let Progress::Retrying { why: Retry::Busy | Retry::Full { .. } | Retry::TableFull(_) } =
                        pending.progress
                {
                    copy.last_sent_mut().busy = true;
                }
                true
            }
            Told::Answered { key, outcome } if Some(*key) == copy.pending => {
                copy.pending = None;
                copy.last_sent_mut().answer = accept_answer(outcome, env.limits.forge);
                true
            }
            Told::Changed { .. }
            | Told::Ended { .. }
            | Told::Answered { .. }
            | Told::Pending { .. }
            | Told::Link { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Text { .. } => false,
        }
    }
}

impl Watching {
    fn last_sent_mut(&mut self) -> &mut Accept {
        let tail = self.accepts.len().checked_sub(1).expect("pending accept is the last sent");
        self.accepts.get_mut(tail).expect("pending accept is the last sent")
    }

    pub(super) fn held(&self) -> Option<&w::CopyAnswer> {
        self.read.held()
    }

    fn sync_changes(&mut self, mode: Mode, ended: Option<u64>, next: &mut u64, out: &mut Queue<Request>) {
        if let Some(changes) = &mut self.changes
            && let Some(copy) = self.read.held()
        {
            changes.sync(copy, mode, ended, next, out);
        }
    }

    fn changed(&mut self, client: &Client, limits: forge::Limits, files: &mut super::files::Files) -> bool {
        let Some(Latest::Family(record)) = super::latest(client, self.handle) else { return false };
        if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
            return false;
        }
        // A visible task holding no copy delivers an empty family record.
        if record.bytes.is_empty() {
            if let Some(copy) = self.read.held() {
                files.remember_never_reached(Some(copy));
            }
            self.read = Read::None;
            return true;
        }
        let Some(bounds) = forge::wire_limits(&limits) else { return false };
        let Some(answer) = wire::decode_copy_answer(&record.bytes, &bounds) else { return false };
        self.read = Read::Held(Box::new(answer));
        true
    }
}

fn state(document: Option<jig_client::Document<'_>>) -> Option<jig_client::State> {
    Some(document?.state)
}

/// The two sources of standing offers share one number space, ordered by offer number.
#[must_use]
pub fn standing_offers(copy: &w::CopyAnswer) -> Map<u32, &w::StandingOffer> {
    let mut standing = Map::with_capacity(copy.offers.len().saturating_add(1));
    for offer in copy.offer.iter().chain(copy.offers.iter()) {
        if offer.way.is_some() {
            let _prior = standing.insert(offer.number, offer).expect("both parts of the copy fit");
        }
    }
    standing
}

#[expect(clippy::manual_find, reason = "the subset searches the standing offers without a closure")]
fn standing(copy: &w::CopyAnswer, number: u32) -> Option<&w::StandingOffer> {
    if let Some(offer) = &copy.offer
        && offer.number == number
        && offer.way.is_some()
    {
        return Some(offer);
    }
    for offer in &copy.offers {
        if offer.number == number && offer.way.is_some() {
            return Some(offer);
        }
    }
    None
}

#[expect(clippy::manual_find, reason = "step code scans exits by name without a closure")]
fn exit<'a>(copy: &'a w::CopyAnswer, offer: &w::StandingOffer) -> Option<&'a w::ChatExit> {
    let way = offer.way.as_ref()?;
    for exit in &copy.exits {
        if way == &exit.name {
            return Some(exit);
        }
    }
    None
}

#[must_use]
pub fn accept_answer(outcome: &jig_client::Outcome, limits: forge::Limits) -> Accepted {
    let answer = forge::findings::outcome(outcome, limits);
    if let Some(w::Outcome::OfferLanding(landed)) = answer {
        return Accepted::Landing { task: landed.task };
    }
    if let Some(w::Outcome::OfferStarted(started)) = answer {
        return Accepted::Started { task: started.task, after: started.after, goals: started.goals.into_boxed() };
    }
    if let Some(w::Outcome::LandRefused(refused)) = answer {
        return Accepted::Refused(refused.reason);
    }
    if let Some(w::Outcome::CoreRefused(refused)) = answer {
        return Accepted::CoreRefused(refused.refusal);
    }
    Accepted::Lost
}

pub(in crate::pages) fn attend(
    chat: u64,
    leave: bool,
    limits: forge::Limits,
    serial: &mut u64,
    out: &mut Queue<Request>,
) {
    let request = w::Request::Attend(w::Attend { chat, leave });
    if let Some(request) = forge::family::scoped_request(c::Scope::Own, request, &limits) {
        send(request, serial, out);
    }
}

fn send(request: jig_client::Ask, serial: &mut u64, out: &mut Queue<Request>) -> Key {
    *serial = serial.checked_add(1).expect("page keys fit");
    let key = Key { asker: Owner::Pages.asker(), number: *serial };
    out.push(Request::Client(jig_client::Event::Send { key, name: None, request }));
    key
}
