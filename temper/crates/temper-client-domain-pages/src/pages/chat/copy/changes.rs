//! The copy pane's two reads (temper/docs/design/client/tui/pages/copy.md, 10).
use super::{Request, handle, unwatch};
use crate::{
    forge,
    pages::{
        activity::{READ_FIRST, READ_MOST, earliest, read_end},
        chat::document::Mode,
    },
};
use alloc::boxed::Box;
use jig_client::{Client, Family, Handle, Readable, Readout, contract as c};
use skein_lib::{Duration, Queue, Reader, Time};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Commits {
    base: [u8; 32],
    head: [u8; 32],
}

#[derive(Debug)]
enum State {
    Pending,
    Retry(Time),
    Ended,
}

#[derive(Debug)]
struct Reading {
    handle: Handle,
    commits: Commits,
    diff: bool,
    state: State,
    wait: Duration,
}

#[derive(Debug)]
struct Span {
    since: w::CopySince,
    latest: Option<Reading>,
    shown: Option<Box<w::CopyChangesShown>>,
}

#[derive(Debug)]
pub(super) struct Spans {
    base: Span,
    turn: Span,
    task: u64,
    limits: forge::Limits,
    pub(super) moved: bool,
}

impl Spans {
    pub(super) const fn new(task: u64, limits: forge::Limits) -> Self {
        Self { base: Span::new(w::CopySince::Base), turn: Span::new(w::CopySince::Turn), task, limits, moved: false }
    }

    pub(super) fn shown(&self, since: w::CopySince) -> Option<&w::CopyChangesShown> {
        match since {
            w::CopySince::Base => self.base.shown.as_deref(),
            w::CopySince::Turn => self.turn.shown.as_deref(),
        }
    }

    pub(super) fn sync(&mut self, copy: &w::CopyAnswer, mode: Mode, next: &mut u64, out: &mut Queue<Request>) {
        let commits = Commits { base: copy.base, head: copy.head };
        for span in [&mut self.base, &mut self.turn] {
            let Some(diff) = wanted(mode, &span.since) else { continue };
            // A diff read already includes the counts a counts-only read would ask for.
            if let Some(latest) = &span.latest
                && latest.commits == commits
                && (latest.diff || !diff)
            {
                continue;
            }
            let Some(read) = reading(self.task, &span.since, diff, self.limits) else { continue };
            span.leave(out);
            // A page already queued for the superseded read must not answer this one.
            let handle = handle(*next);
            *next = next.checked_add(1).expect("chat handles fit");
            span.latest = Some(Reading { handle, commits, diff, state: State::Pending, wait: READ_FIRST });
            out.push(Request::Client(jig_client::Event::Read { handle, read }));
        }
    }

    pub(super) fn page(
        &mut self,
        now: Time,
        client: &Client,
        handle: Handle,
        page: &Readout,
        copy: Option<&w::CopyAnswer>,
        mode: &mut Mode,
    ) -> bool {
        for span in [&mut self.base, &mut self.turn] {
            let Some(latest) = &mut span.latest else { continue };
            if latest.handle != handle || !pending(&latest.state) {
                continue;
            }
            if read_end(client, page).transient() {
                latest.state = State::Retry(now.saturating_add(latest.wait));
                latest.wait = latest.wait.saturating_mul(2).min(READ_MOST);
                return true;
            }
            latest.state = State::Ended;
            if let Some(shown) = answer(page, self.limits)
                && stands(&shown, copy, &span.since)
            {
                if span.since == w::CopySince::Base && !self.moved && *mode == Mode::Chat && lists_files(&shown) {
                    *mode = Mode::Split;
                    self.moved = true;
                }
                span.shown = Some(Box::new(shown));
            }
            return true;
        }
        false
    }

    pub(super) fn fire(&mut self, mode: Mode, now: Time, out: &mut Queue<Request>) {
        for span in [&mut self.base, &mut self.turn] {
            let Some(diff) = wanted(mode, &span.since) else { continue };
            let Some(latest) = &mut span.latest else { continue };
            match latest.state {
                State::Retry(at) if at <= now => {}
                State::Retry(_) | State::Pending | State::Ended => continue,
            }
            latest.state = State::Ended;
            if let Some(read) = reading(self.task, &span.since, diff, self.limits) {
                latest.state = State::Pending;
                latest.diff = diff;
                out.push(Request::Client(jig_client::Event::Read { handle: latest.handle, read }));
            }
        }
    }

    pub(super) fn next_deadline(&self, mode: Mode) -> Option<Time> {
        let turn = match wanted(mode, &w::CopySince::Turn) {
            Some(_) => self.turn.next_deadline(),
            None => None,
        };
        earliest(self.base.next_deadline(), turn)
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        self.base.leave(out);
        self.turn.leave(out);
    }
}

impl Span {
    const fn new(since: w::CopySince) -> Self {
        Self { since, latest: None, shown: None }
    }

    fn next_deadline(&self) -> Option<Time> {
        match self.latest.as_ref()?.state {
            State::Retry(at) => Some(at),
            State::Pending | State::Ended => None,
        }
    }

    fn leave(&self, out: &mut Queue<Request>) {
        if let Some(latest) = &self.latest
            && pending(&latest.state)
        {
            unwatch(latest.handle, out);
        }
    }
}

const fn pending(state: &State) -> bool {
    match state {
        State::Pending => true,
        State::Retry(_) | State::Ended => false,
    }
}

fn wanted(mode: Mode, since: &w::CopySince) -> Option<bool> {
    match since {
        w::CopySince::Base => Some(mode != Mode::Chat),
        w::CopySince::Turn => match mode {
            Mode::Chat => None,
            Mode::Split => Some(true),
            Mode::Draft => Some(false),
        },
    }
}

fn reading(task: u64, since: &w::CopySince, diff: bool, limits: forge::Limits) -> Option<Readable> {
    let bounds = forge::wire_limits(&limits)?;
    let request =
        w::Reading { read: w::Read::CopyChanges(w::CopyChangesRead { task, since: since.clone(), path: None, diff }) };
    Some(Readable::Family {
        scope: c::Scope::Deployment,
        window: c::Window { rows: 0, after: None },
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: request.encode(&bounds).ok()? },
    })
}

fn answer(page: &Readout, limits: forge::Limits) -> Option<w::CopyChangesShown> {
    let Readout::Family { family: wire::FORGE, record: Some(bytes) } = page else { return None };
    let mut reader = Reader::new(bytes);
    let answer = w::CopyChangesAnswer::decode(&forge::wire_limits(&limits)?, &mut reader).ok()?;
    if reader.is_empty() { Some(answer.result) } else { None }
}

fn stands(shown: &w::CopyChangesShown, copy: Option<&w::CopyAnswer>, since: &w::CopySince) -> bool {
    match shown {
        w::CopyChangesShown::Changes(changes) => {
            let Some(copy) = copy else { return false };
            changes.to == copy.head && (*since != w::CopySince::Base || changes.from == copy.base)
        }
        w::CopyChangesShown::Refused(_) => true,
    }
}

fn lists_files(shown: &w::CopyChangesShown) -> bool {
    match shown {
        w::CopyChangesShown::Changes(changes) => !changes.files.is_empty(),
        w::CopyChangesShown::Refused(_) => false,
    }
}
