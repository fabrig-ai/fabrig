//! The selected task's document, committed calls and job output, independent of the census
//! (temper/docs/design/client/pages/tasks.md, 3).
mod person;

use super::{
    Act, Request,
    activity::{self, Asking},
    chat, handle,
    task::ReadEnd,
    task_output::{Navigate, Output},
    tasks::RowClock,
    work::{
        self,
        pull::{self, PullRequest},
    },
};
use crate::Limits;
use alloc::boxed::Box;
use jig_client::{Client, Handle, Latest, Link, Readout, Told, Watchable, Why, contract as c, thread::Thread};
use person::Person;
use skein_lib::{Queue, Time, Wall};

/// Read and ending state, separate from the task's last supplied phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Pending,
    Unavailable(ReadEnd),
    Live,
    /// A known ending, waiting for its retained document. The last authorized facts may still be visible.
    ReadingEnd,
    /// The task supplied an outcome in its document or chip.
    Ended,
    /// The task ended without a supplied outcome. This is neither success nor failure.
    EndUnavailable,
}

#[derive(Debug)]
enum Source {
    Watch { too_large: bool },
    Read { ended: bool },
    Retained { ended: bool },
    Unavailable { why: ReadEnd, ended: bool },
}

#[derive(Debug)]
struct Calls {
    thread: Thread,
    asking: Asking,
}

#[derive(Debug)]
pub struct TaskDetail {
    project: u32,
    number: u64,
    document: Option<Handle>,
    activity: Handle,
    change: Option<Handle>,
    pull: Option<PullRequest>,
    forge_limits: crate::forge::Limits,
    processes: Handle,
    log: Handle,
    source: Source,
    task: Option<Box<c::Task>>,
    calls: Option<Box<Calls>>,
    output: Option<Box<Output>>,
    person: Option<Box<Person>>,
    long_text: u32,
    end_read: Asking,
    limits: jig_client::thread::Limits,
}

impl TaskDetail {
    /// Only the document watch is opened before the task has been checked.
    pub(super) fn open(project: u32, number: u64, next: &mut u64, limits: &Limits, out: &mut Queue<Request>) -> Self {
        let document = handle(next);
        out.push(Request::Client(jig_client::Event::Watch {
            handle: document,
            subject: Watchable::Jig(c::Subject::Task { task: number }),
        }));
        Self {
            project,
            number,
            document: Some(document),
            activity: handle(next),
            change: None,
            pull: None,
            forge_limits: limits.forge,
            processes: handle(next),
            log: handle(next),
            source: Source::Watch { too_large: false },
            task: None,
            calls: None,
            output: None,
            person: None,
            long_text: limits.client.domain.long_text,
            end_read: Asking::new(),
            limits: chat::thread_limits(limits),
        }
    }

    #[must_use]
    pub fn task(&self) -> Option<&c::Task> {
        self.task.as_deref()
    }

    #[must_use]
    pub const fn pull(&self) -> Option<&PullRequest> {
        self.pull.as_ref()
    }

    #[must_use]
    pub fn end(&self) -> Option<work::piece::End> {
        work::piece::task_end(self.task()?, None)
    }

    #[must_use]
    pub fn thread(&self) -> Option<&Thread> {
        Some(&self.calls.as_ref()?.thread)
    }

    #[must_use]
    pub fn output(&self) -> Option<&Output> {
        self.output.as_deref()
    }

    #[must_use]
    pub fn person_words(&self) -> Option<&[u8]> {
        self.person.as_ref()?.words(self.task()?)
    }

    #[must_use]
    pub fn person_wall(&self, now: Time) -> Option<Wall> {
        Some(self.person.as_ref()?.wall_at(now))
    }

    #[must_use]
    pub fn person_result(&self) -> Option<&c::Result> {
        self.person.as_ref()?.result(self.task()?)
    }

    #[must_use]
    pub fn person_answer(&self) -> Option<&c::ResultValue> {
        self.person.as_ref()?.answer(self.task()?)
    }

    #[must_use]
    pub fn whole_report(&self) -> Option<&[u8]> {
        self.person.as_ref()?.whole_report()
    }

    #[must_use]
    pub fn state(&self) -> State {
        if self.has_confirmed_outcome() {
            return State::Ended;
        }
        let ended = self.known_end();
        match self.source {
            Source::Read { .. } if ended => State::ReadingEnd,
            Source::Retained { .. } | Source::Watch { .. } if ended && self.person.is_some() => State::Ended,
            Source::Watch { .. } | Source::Retained { .. } | Source::Unavailable { .. } if ended => {
                State::EndUnavailable
            }
            Source::Unavailable { why, .. } => State::Unavailable(why),
            Source::Watch { .. } | Source::Retained { .. } if self.task.is_some() => State::Live,
            Source::Watch { too_large: true } => State::Unavailable(ReadEnd::TooLarge),
            Source::Read { .. } | Source::Watch { too_large: false } | Source::Retained { .. } => State::Pending,
        }
    }

    fn has_confirmed_outcome(&self) -> bool {
        self.person_result().is_some()
            || if let Some(task) = self.task() {
                if let c::ChipExecutor::Procedure { .. } = task.chip.executor
                    && task.chip.details.phase != c::ChipPhase::Ended
                {
                    return false;
                }
                has_outcome(task)
            } else {
                false
            }
    }

    /// Cancel this selection's watch and in-flight reads. A later selection uses new handles.
    pub fn leave(mut self, out: &mut Queue<Request>) {
        self.release(out);
    }

    /// The root forwards terminal link states even when the document watch has already ended.
    /// Reopen with fresh handles if a new sign-in should restore the selection.
    pub fn link(&mut self, link: Link, out: &mut Queue<Request>) {
        match link {
            Link::SignedOut => self.refuse(ReadEnd::SignedOut, out),
            Link::OutOfDate => self.refuse(ReadEnd::NotServed, out),
            Link::Starting | Link::Live | Link::Offline => {}
        }
    }

    /// Ask for the next earlier page without resetting the held window.
    pub fn earlier(&mut self, out: &mut Queue<Request>) {
        if let Some(calls) = &mut self.calls
            && let Some(read) = calls.thread.older()
        {
            calls.asking.ask(self.activity, read, out);
        }
    }

    pub(super) fn navigate(&mut self, act: &Act, out: &mut Queue<Request>) {
        let Some(navigation) = Navigate::for_act(act) else { return };
        if let Some(output) = &mut self.output {
            output.navigate(navigation, out);
        } else if navigation == Navigate::Newer
            && let Some(calls) = &mut self.calls
            && let Some(read) = calls.thread.newer()
        {
            calls.asking.ask(self.activity, read, out);
        }
    }

    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let activity = match &self.calls {
            Some(calls) => calls.asking.next_deadline(),
            None => None,
        };
        let output = match &self.output {
            Some(output) => output.next_deadline(),
            None => None,
        };
        let age = match &self.person {
            Some(person) => person.next_age(),
            None => None,
        };
        activity::earliest(activity::earliest(self.end_read.next_deadline(), activity), activity::earliest(output, age))
    }

    pub fn fire(&mut self, now: Time, out: &mut Queue<Request>) -> bool {
        if let Some(document) = self.document {
            self.end_read.fire(now, document, out);
        }
        if let Some(calls) = &mut self.calls {
            calls.asking.fire(now, self.activity, out);
        }
        if let Some(output) = &mut self.output {
            output.fire(now, out);
        }
        if let Some(person) = &mut self.person { person.advance_age(now) } else { false }
    }

    pub(super) fn owns(&self, handle: Handle) -> bool {
        self.is_document(handle)
            || self.change == Some(handle)
            || (self.calls.is_some() && self.activity == handle)
            || self.owns_output(handle)
            || self.person_owns(handle)
    }

    fn owns_output(&self, handle: Handle) -> bool {
        if let Some(output) = &self.output { output.owns(handle) } else { false }
    }

    pub(super) fn is_document(&self, handle: Handle) -> bool {
        Some(handle) == self.document
    }

    fn person_owns(&self, handle: Handle) -> bool {
        if let Some(person) = &self.person { person.owns(handle) } else { false }
    }

    pub fn told(
        &mut self,
        clock: RowClock,
        now: Time,
        client: &Client,
        told: Told,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> bool {
        match told {
            Told::Changed { handle } if Some(handle) == self.document && self.watching() => {
                if let Some(document) = client.document(handle) {
                    if document.too_large.is_some() {
                        self.source = Source::Watch { too_large: true };
                    } else if let Some(Latest::Jig(c::Delivery::Task(task))) = document.latest {
                        self.source = Source::Watch { too_large: false };
                        self.accept(task.clone(), clock, now, next, out);
                    }
                }
            }
            Told::Ended { handle, why } if Some(handle) == self.document && self.watching() => {
                self.watch_ended(handle, why, out);
            }
            Told::Changed { handle } if Some(handle) == self.change => {
                self.pull = pull::watched(client, handle, self.number, self.forge_limits);
            }
            Told::Ended { handle, .. } if Some(handle) == self.change => self.close_change(out),
            Told::Page { handle, page } if Some(handle) == self.document => match self.source {
                Source::Read { ended } => self.end_page(clock, now, client, page, ended, next, out),
                Source::Watch { .. } | Source::Retained { .. } | Source::Unavailable { .. } => return false,
            },
            Told::Page { handle, page } if handle == self.activity && self.calls.is_some() => {
                self.activity_page(now, client, page, out);
            }
            Told::Page { handle, page } if self.person_owns(handle) => {
                if let (Some(person), Some(task)) = (&mut self.person, &self.task) {
                    person.page(task, handle, page, self.long_text, next, out);
                }
            }
            Told::Page { handle, page } if self.owns_output(handle) => {
                self.output.as_mut().expect("output owns this handle").page(now, client, handle, page, out);
            }
            Told::Link { .. }
            | Told::Changed { .. }
            | Told::Ended { .. }
            | Told::Page { .. }
            | Told::Text { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. } => return false,
        }
        true
    }

    fn watching(&self) -> bool {
        match self.source {
            Source::Watch { .. } => true,
            Source::Read { .. } | Source::Retained { .. } | Source::Unavailable { .. } => false,
        }
    }

    fn known_end(&self) -> bool {
        if let Some(task) = self.task()
            && task.chip.phase.class() == c::PhaseClass::Ended
        {
            return true;
        }
        match self.source {
            Source::Read { ended } | Source::Retained { ended } | Source::Unavailable { ended, .. } => ended,
            Source::Watch { .. } => false,
        }
    }

    fn watch_ended(&mut self, handle: Handle, why: Why, out: &mut Queue<Request>) {
        let ended = match why {
            Why::SubjectEnded => true,
            Why::Unknown => {
                // No visible subject is not proof of an ending. A retained read must authorize it anew.
                self.task = None;
                self.close_calls(out);
                self.close_output(out);
                self.close_person(out);
                self.close_change(out);
                false
            }
            Why::NotAllowed => return self.refuse(ReadEnd::NotAllowed, out),
            Why::SignedOut => return self.refuse(ReadEnd::SignedOut, out),
            Why::NotServed => return self.refuse(ReadEnd::NotServed, out),
            Why::Limit => return self.refuse(ReadEnd::Limit, out),
        };
        if ended && self.has_confirmed_outcome() {
            self.source = Source::Retained { ended };
        } else {
            self.source = Source::Read { ended };
            self.end_read.ask(handle, c::Read::Task { task: self.number }, out);
        }
        if ended && let Some(person) = &mut self.person {
            person.stop_age();
        }
        if ended && let Some(output) = &mut self.output {
            output.finish(out);
        }
    }

    #[expect(clippy::too_many_arguments, reason = "the retained read has its own receipt clock and ending knowledge")]
    fn end_page(
        &mut self,
        clock: RowClock,
        now: Time,
        client: &Client,
        page: Readout,
        ended: bool,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) {
        let why = activity::read_end(client, &page);
        if let Some(task) = chat::page_task(page, self.number) {
            self.end_read.answered();
            self.source = Source::Retained { ended };
            self.accept(task, clock, now, next, out);
        } else if why == ReadEnd::NotAllowed || why == ReadEnd::SignedOut || why == ReadEnd::SignIn {
            self.refuse(why, out);
        } else if why.transient() {
            self.end_read.ended(now);
        } else {
            self.end_read.answered();
            self.source = Source::Unavailable { why, ended };
        }
    }

    fn accept(&mut self, task: Box<c::Task>, clock: RowClock, now: Time, next: &mut u64, out: &mut Queue<Request>) {
        if task.chip.task != self.number || task.project != self.project {
            self.refuse(ReadEnd::NotAllowed, out);
            return;
        }
        match task.chip.executor {
            c::ChipExecutor::Agent { .. } => {
                self.close_person(out);
                self.close_output(out);
                if let Some(calls) = &mut self.calls {
                    if let Some(read) = calls.thread.document(&task) {
                        calls.asking.ask(self.activity, read, out);
                    }
                } else {
                    // Both Tasks transcript modes display committed summaries from the same thread.
                    let mut thread = Thread::new(self.number, &self.limits).with_thinking();
                    let mut asking = Asking::new();
                    let read = match thread.document(&task) {
                        Some(read) => read,
                        None => thread.latest().expect("new thread can ask for its tail"),
                    };
                    asking.ask(self.activity, read, out);
                    self.calls = Some(Box::new(Calls { thread, asking }));
                }
            }
            c::ChipExecutor::Job { .. } => {
                self.close_person(out);
                self.close_calls(out);
                if let Some(output) = &mut self.output {
                    output.changed(&task, out);
                } else {
                    self.output = Some(Box::new(Output::new(&task, self.processes, self.log, self.limits.bytes, out)));
                }
            }
            c::ChipExecutor::Party { .. } | c::ChipExecutor::Role { .. } => {
                self.close_calls(out);
                self.close_output(out);
                let ended = has_outcome(&task) || task.chip.phase.class() == c::PhaseClass::Ended || self.known_end();
                if self.person.is_none() {
                    self.person = Some(Box::new(Person::new(&task, now, clock)));
                }
                self.person.as_mut().expect("person task has its reader").changed(&task, ended, next, out);
            }
            c::ChipExecutor::Procedure { .. } => {
                self.close_calls(out);
                self.close_output(out);
                self.close_person(out);
            }
        }
        if work::can_have_pull(&task) {
            if self.change.is_none()
                && let Some(subject) = crate::forge::history::change_watching(self.project, self.number)
            {
                let handle = handle(next);
                self.change = Some(handle);
                out.push(Request::Client(jig_client::Event::Watch { handle, subject }));
            }
        } else {
            self.close_change(out);
        }
        self.task = Some(task);
    }

    fn activity_page(&mut self, now: Time, client: &Client, page: Readout, out: &mut Queue<Request>) {
        let why = activity::read_end(client, &page);
        let Some(calls) = &mut self.calls else { return };
        if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(page))) = page
            && belongs(&page, self.number)
        {
            calls.asking.answered();
            let empty_with_more = page.rows.is_empty() && page.before.is_some();
            if let Some(read) = calls.thread.page(*page) {
                calls.asking.ask(self.activity, read, out);
            } else if empty_with_more && let Some(read) = calls.thread.older() {
                calls.asking.ask(self.activity, read, out);
            }
        } else if why == ReadEnd::SignedOut || why == ReadEnd::SignIn {
            self.refuse(why, out);
        } else if why.transient() {
            calls.asking.ended(now);
        } else {
            calls.asking.answered();
            calls.thread.failed();
        }
    }

    fn refuse(&mut self, why: ReadEnd, out: &mut Queue<Request>) {
        self.task = None;
        self.release(out);
        self.end_read.answered();
        self.source = Source::Unavailable { why, ended: false };
    }

    fn close_calls(&mut self, out: &mut Queue<Request>) {
        if self.calls.take().is_some() {
            unwatch(self.activity, out);
        }
    }

    fn close_output(&mut self, out: &mut Queue<Request>) {
        if let Some(output) = self.output.take() {
            output.leave(out);
        }
    }

    fn close_person(&mut self, out: &mut Queue<Request>) {
        if let Some(person) = self.person.take() {
            person.leave(out);
        }
    }

    fn close_change(&mut self, out: &mut Queue<Request>) {
        if let Some(handle) = self.change.take() {
            unwatch(handle, out);
        }
        self.pull = None;
    }

    fn release(&mut self, out: &mut Queue<Request>) {
        if let Some(document) = self.document.take() {
            unwatch(document, out);
        }
        self.close_calls(out);
        self.close_output(out);
        self.close_person(out);
        self.close_change(out);
    }
}

fn unwatch(handle: Handle, out: &mut Queue<Request>) {
    out.push(Request::Client(jig_client::Event::Unwatch { handle }));
}

fn has_outcome(task: &c::Task) -> bool {
    task.result.is_some() || task.chip.details.details.ending.is_some()
}

fn belongs(page: &c::ActivityPage, number: u64) -> bool {
    for row in &page.rows {
        if row.source.task != number {
            return false;
        }
        if let Some(turn) = &row.decoded
            && turn.task != number
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests;
