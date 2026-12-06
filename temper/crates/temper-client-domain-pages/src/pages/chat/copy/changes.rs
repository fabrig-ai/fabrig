//! The copy pane's two reads and the conversation's kept turn answers (temper/docs/design/client/tui/pages/copy.md, 10).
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
use skein_lib::{Duration, Map, Queue, Reader, Time};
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
    ended: Option<u64>,
    diff: bool,
    state: State,
    wait: Duration,
}

#[derive(Debug)]
struct Span {
    since: w::CopySince,
    latest: Option<Reading>,
    shown: Option<Shown>,
}

#[derive(Debug)]
enum Shown {
    Span(Box<Held>),
    Run(u64),
}

#[derive(Debug)]
struct Held {
    answer: w::CopyChangesShown,
    diff: bool,
}

#[derive(Debug)]
pub(super) struct Spans {
    base: Span,
    turn: Span,
    task: u64,
    limits: forge::Limits,
    runs: Map<u64, Box<Held>>,
}

impl Spans {
    pub(super) fn new(task: u64, limits: forge::Limits) -> Self {
        Self {
            base: Span::new(w::CopySince::Base),
            turn: Span::new(w::CopySince::Turn),
            task,
            limits,
            runs: Map::uncapped(),
        }
    }

    pub(super) fn reading(&self) -> bool {
        for span in [&self.base, &self.turn] {
            if let Some(read) = &span.latest
                && pending(&read.state)
            {
                return true;
            }
        }
        false
    }

    fn span(&self, since: &w::CopySince) -> &Span {
        match since {
            w::CopySince::Base => &self.base,
            w::CopySince::Turn => &self.turn,
        }
    }

    fn held(&self, since: &w::CopySince) -> Option<&Held> {
        match self.span(since).shown.as_ref()? {
            Shown::Span(held) => Some(held),
            Shown::Run(attempt) => Some(self.runs.get(attempt)?.as_ref()),
        }
    }

    pub(super) fn shown(&self, since: w::CopySince) -> Option<&w::CopyChangesShown> {
        Some(&self.held(&since)?.answer)
    }

    pub(super) fn diff_loading(&self, since: w::CopySince) -> bool {
        let span = self.span(&since);
        let Some(read) = &span.latest else { return false };
        if !read.diff {
            return false;
        }
        match read.state {
            State::Pending | State::Retry(_) => match self.held(&since) {
                Some(held) => !held.diff,
                None => true,
            },
            State::Ended => false,
        }
    }

    pub(super) fn run(&self, attempt: u64) -> Option<&w::CopyChangesShown> {
        Some(&self.runs.get(&attempt)?.answer)
    }

    pub(super) fn taking_turn(&self, handle: Handle) -> bool {
        if let Some(read) = &self.turn.latest { read.handle == handle && pending(&read.state) } else { false }
    }

    pub(super) fn sync(
        &mut self,
        copy: &w::CopyAnswer,
        mode: Mode,
        ended: Option<u64>,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) {
        let commits = Commits { base: copy.base, head: copy.head };
        let kept = match ended {
            Some(attempt) => self.runs.contains_key(&attempt),
            None => false,
        };
        for span in [&mut self.base, &mut self.turn] {
            let ended = if span.since == w::CopySince::Turn { ended } else { None };
            let diff = wanted(mode, &span.since);
            if !span.needs(mode, commits, ended, kept, diff) {
                continue;
            }
            let Some(read) = reading(self.task, &span.since, diff, self.limits) else { continue };
            span.leave(out);
            // A page already queued for the superseded read must not answer this one.
            let handle = handle(*next);
            *next = next.checked_add(1).expect("chat handles fit");
            span.latest = Some(Reading { handle, commits, ended, diff, state: State::Pending, wait: READ_FIRST });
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
        ended: Option<u64>,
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
                let shown = Box::new(Held { answer: shown, diff: latest.diff });
                span.shown = Some(
                    if let Some(attempt) = latest.ended
                        && Some(attempt) == ended
                    {
                        self.runs.insert(attempt, shown).expect("run answers fit memory");
                        Shown::Run(attempt)
                    } else {
                        Shown::Span(shown)
                    },
                );
            }
            return true;
        }
        false
    }

    pub(super) fn fire(&mut self, mode: Mode, now: Time, out: &mut Queue<Request>) {
        for span in [&mut self.base, &mut self.turn] {
            let diff = wanted(mode, &span.since);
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

    pub(super) fn next_deadline(&self) -> Option<Time> {
        earliest(self.base.next_deadline(), self.turn.next_deadline())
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

    fn needs(&self, mode: Mode, commits: Commits, ended: Option<u64>, kept: bool, diff: bool) -> bool {
        let Some(latest) = &self.latest else { return true };
        if self.since == w::CopySince::Turn {
            // An end is new even without a head move. Once taken, a folded turn
            // needs no more reads, except to catch up with a late copy delivery.
            let new_end = ended.is_some() && latest.ended != ended;
            if mode == Mode::Chat {
                return new_end || (ended.is_some() && !kept && latest.commits != commits);
            }
            if new_end {
                return true;
            }
        }
        latest.commits != commits || (diff && !latest.diff)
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

fn wanted(mode: Mode, since: &w::CopySince) -> bool {
    match since {
        w::CopySince::Base => mode != Mode::Chat,
        w::CopySince::Turn => mode == Mode::Split,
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
