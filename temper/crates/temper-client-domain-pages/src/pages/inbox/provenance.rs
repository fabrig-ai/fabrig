//! The addressed card's independent part read (temper/docs/design/client/forge/parts.md, 5).
use super::{Request, activity, client};
use alloc::boxed::Box;
use jig_client::{Client, Event, Handle, Told};
use skein_lib::{Duration, Queue, Time};
use temper_client_domain_forge::parts;
use temper_client_protocol_wire::v1::NeedPart;

#[derive(Debug)]
pub(super) struct Read {
    task: u64,
    project: u32,
    handle: Handle,
    state: State,
    wait: Duration,
}

#[derive(Debug)]
enum State {
    Reading,
    RetryAt(Time),
    Answered(Option<Box<NeedPart>>),
}

impl Read {
    pub(super) fn new(task: u64, project: u32, handle: Handle, out: &mut Queue<Request>) -> Self {
        let read = Self { task, project, handle, state: State::Reading, wait: activity::READ_FIRST };
        read.send(out);
        read
    }

    pub(super) const fn target(&self) -> (u64, u32) {
        (self.task, self.project)
    }

    fn send(&self, out: &mut Queue<Request>) {
        client(out, Event::Read { handle: self.handle, read: parts::read_need(self.project, self.task) });
    }

    pub(super) fn told(&mut self, source: &Client, now: Time, told: &Told) -> bool {
        if let State::Reading = self.state
            && let Told::Page { handle, page } = told
            && *handle == self.handle
        {
            self.state = if activity::read_end(source, page).transient() {
                let at = now.saturating_add(self.wait);
                self.wait = self.wait.saturating_mul(2).min(activity::READ_MOST);
                State::RetryAt(at)
            } else if let Some(part) = parts::need_answer(page) {
                State::Answered(Some(Box::new(part)))
            } else {
                State::Answered(None)
            };
            return true;
        }
        false
    }

    pub(super) fn part(&self) -> Option<&NeedPart> {
        let State::Answered(part) = &self.state else { return None };
        part.as_deref()
    }

    pub(super) const fn settled(&self) -> bool {
        match self.state {
            State::Answered(_) => true,
            State::Reading | State::RetryAt(_) => false,
        }
    }

    pub(super) const fn next_deadline(&self) -> Option<Time> {
        if let State::RetryAt(at) = self.state { Some(at) } else { None }
    }

    pub(super) fn fire(&mut self, now: Time, out: &mut Queue<Request>) {
        if let State::RetryAt(at) = self.state
            && at <= now
        {
            self.state = State::Reading;
            self.send(out);
        }
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        if let State::Reading = self.state {
            client(out, Event::Unwatch { handle: self.handle });
        }
    }
}
