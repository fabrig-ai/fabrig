//! Activation-local background work, independent of tool result collection.
//! Main's ordinary idle guard and channel notices share this ledger
//! (smith/docs/design/protocol/channel.md, 4; smith/docs/design/domain/run-messages.md, 1).

use alloc::boxed::Box;
use skein_lib::{Id, List, Map, Queue, Time, Token};

use crate::{Domain, ProgramBackground, Request, domain::StartContext, run};

const CUT_SHORT: u32 = 16;

#[derive(Debug)]
enum Source {
    Program { task_id: Option<Box<[u8]>>, until: Time, fallback: Box<[u8]> },
    Job { owner: Token },
}

#[derive(Debug)]
struct Command {
    description: Option<Box<[u8]>>,
    source: Source,
}

#[derive(Debug)]
pub(crate) struct Background {
    active: Map<u32, Command>,
    last: u32,
    closing: bool,
}

impl Background {
    pub(crate) fn new() -> Self {
        Self { active: Map::uncapped(), last: 0, closing: false }
    }

    fn started(&mut self, host_run: Token, command: Command, out: &mut Queue<Request>) -> Option<u32> {
        if self.closing {
            return None;
        }
        let number = self.last.checked_add(1)?;
        out.push(Request::Background { host_run, number, description: command.description.clone() });
        self.active.insert(number, command).expect("one slot per numbered background command");
        self.last = number;
        Some(number)
    }

    fn ended(&mut self, host_run: Token, number: u32, out: &mut Queue<Request>) {
        if !self.closing && self.active.remove(&number).is_some() {
            out.push(Request::BackgroundEnded { host_run, number });
        }
    }

    pub(crate) fn close(&mut self) {
        self.closing = true;
    }

    pub(crate) fn cut_short(&mut self) -> Box<[Box<[u8]>]> {
        self.close();
        let mut words = List::with_capacity(CUT_SHORT);
        for (_, command) in &self.active {
            if words.room() == 0 {
                break;
            }
            words.push(command.description.clone().unwrap_or_default()).expect("room for the command's words");
        }
        self.active = Map::uncapped();
        words.into_boxed()
    }

    pub(crate) fn held(&self) -> Option<run::HeldWork> {
        let mut first = None;
        let mut count = 0_u32;
        for (_, command) in &self.active {
            match &command.source {
                Source::Program { fallback, .. } => {
                    if first.is_none() {
                        first = Some(command.description.as_ref().unwrap_or(fallback).clone());
                    }
                    count = count.saturating_add(1);
                }
                Source::Job { .. } => {}
            }
        }
        Some(run::HeldWork::Background { words: first?, count })
    }

    fn deadline(&self) -> Option<Time> {
        if self.closing {
            return None;
        }
        let mut next = None;
        for (_, command) in &self.active {
            match &command.source {
                Source::Program { until, .. } => next = skein_lib::earliest(next, Some(*until)),
                Source::Job { .. } => {}
            }
        }
        next
    }

    pub(crate) fn expire(&mut self, host_run: Token, now: Time, out: &mut Queue<Request>) {
        if self.closing {
            return;
        }
        // Scan once in start order; the temporary list holds only the due numbers.
        let mut due = List::with_capacity(self.active.len());
        for (number, command) in &self.active {
            match &command.source {
                Source::Program { until, .. } if *until <= now => due.push(*number).expect("one number per command"),
                Source::Program { .. } | Source::Job { .. } => {}
            }
        }
        for number in &due {
            self.ended(host_run, *number, out);
        }
    }
}

fn follow(domain: &mut Domain, id: Id<StartContext>) {
    let context = domain.starts.get(id).expect("retained activation");
    match context.background.deadline() {
        Some(at) => domain.background_alarms.arm(id, at).expect("one alarm per activation"),
        None => domain.background_alarms.cancel(id),
    }
}

pub(crate) fn fire(domain: &mut Domain, now: Time, out: &mut Queue<Request>) {
    if let Some(id) = domain.background_alarms.expire(now) {
        expire(domain, id, now, out);
    }
}

pub(crate) fn expire(domain: &mut Domain, id: Id<StartContext>, now: Time, out: &mut Queue<Request>) {
    let context = domain.starts.get_mut(id).expect("retained activation");
    if let Some(deadline) = context.background.deadline()
        && deadline <= now
    {
        context.background.expire(context.host_run, now, out);
        follow(domain, id);
    }
}

pub(crate) fn close(domain: &mut Domain, id: Id<StartContext>) {
    domain.starts.get_mut(id).expect("retained activation").background.close();
    domain.background_alarms.cancel(id);
}

pub(crate) fn program_started(domain: &mut Domain, owner: Token, result: ProgramBackground) {
    let Some(host_run) = host_run(domain, owner) else { return };
    let Some(id) = crate::route::output_context(domain, host_run) else { return };
    let background = &mut domain.starts.get_mut(id).expect("retained activation").background;
    let ProgramBackground { task_id, description, fallback, until, ended } = result;
    let command = Command { description, source: Source::Program { task_id, until, fallback } };
    if let Some(number) = background.started(host_run, command, &mut domain.notices)
        && ended
    {
        background.ended(host_run, number, &mut domain.notices);
    }
    follow(domain, id);
}

pub(crate) fn program_ended(domain: &mut Domain, owner: Token, id: &[u8]) {
    let Some(host_run) = host_run(domain, owner) else { return };
    let Some(start) = crate::route::output_context(domain, host_run) else { return };
    let background = &mut domain.starts.get_mut(start).expect("retained activation").background;
    let mut ended = None;
    for (number, command) in &background.active {
        match &command.source {
            Source::Program { task_id, .. } if task_id.as_deref() == Some(id) => {
                ended = Some(*number);
                break;
            }
            Source::Program { .. } | Source::Job { .. } => {}
        }
    }
    if let Some(number) = ended {
        background.ended(host_run, number, &mut domain.notices);
        follow(domain, start);
    }
}

pub(crate) fn job_started(domain: &mut Domain, owner: Token, host_run: Token) {
    let Some(start) = crate::route::output_context(domain, host_run) else { return };
    let background = &mut domain.starts.get_mut(start).expect("retained activation").background;
    let command = Command { description: None, source: Source::Job { owner } };
    if let Some(number) = background.started(host_run, command, &mut domain.notices) {
        domain.background_jobs.insert(owner, (start, number)).expect("one entry per process owner");
    }
}

pub(crate) fn job_ended(domain: &mut Domain, owner: Token) {
    if let Some((start, number)) = domain.background_jobs.remove(&owner) {
        let context = domain.starts.get_mut(start).expect("a live job retains its activation");
        context.background.ended(context.host_run, number, &mut domain.notices);
    }
}

pub(crate) fn cut_short(domain: &mut Domain, start: Id<StartContext>) -> Box<[Box<[u8]>]> {
    close(domain, start);
    let context = domain.starts.get_mut(start).expect("retained activation");
    for (_, command) in &context.background.active {
        match command.source {
            Source::Job { owner } => drop(domain.background_jobs.remove(&owner)),
            Source::Program { .. } => {}
        }
    }
    context.background.cut_short()
}

pub(crate) fn host_run(domain: &Domain, session: Token) -> Option<Token> {
    let id = *domain.sessions.get(&session)?;
    let peer = domain.peers.get(id).expect("session retains its peer");
    if peer.is_main() { run::host_name(&domain.run, peer.conversation) } else { None }
}
