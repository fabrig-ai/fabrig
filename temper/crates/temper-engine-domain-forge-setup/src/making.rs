//! The root's repository-making rows run on the setup host.
//!
//! The rows stay the root's. The routing reads each forge's next waiting row, and the adoption a made row is due,
//! into `Fact`; the coordinator picks, runs and retries them: one row per forge at a time, behind the forge's writing
//! run, once the forge is connected and available. A run's end becomes the root's making events.
use crate::runs::{Extra, Kind, Run};
use crate::setup::{Facts, Forge, Request, Setup, failure_text};
use alloc::boxed::Box;
use skein_forge_setup::host;
use skein_forge_setup::reconcile::{Failure, Outcome, Stage, Why};
use skein_lib::{Queue, Token};
use temper_engine_domain_forge_vocabulary as forge;
use temper_engine_domain_forge_vocabulary::{Connection, MakeFailure, MakeFrom, MakeStep, MakingFailed, MakingKey};

/// The runner label of the starter workflow: the forge record's first repository's label, else the mode's own (`temper-host` where
/// the box runs its own jobs, `docker` where the forge brings its runners).
#[must_use]
pub fn label(mode: forge::Mode, first: Option<&forge::First>) -> &[u8] {
    match first {
        Some(first) => &first.label,
        None => match mode {
            forge::Mode::Owned | forge::Mode::Fake => b"temper-host",
            forge::Mode::Managed | forge::Mode::Connected => b"docker",
        },
    }
}

/// A waiting row, as the routing read it off the root: its key, what it makes from, and the files the first commit
/// holds (the starter workflow, with the runner label of the forge's record or mode).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    pub key: MakingKey,
    pub from: MakeFrom,
    pub files: Box<[host::File]>,
}

/// What the routing reads off the root's rows of a forge.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fact {
    /// A made repository whose adoption has no act in flight.
    pub due: Option<MakingKey>,
    /// The oldest waiting row.
    pub next: Option<Row>,
}

/// The plan a row's run was started with, kept for the retry of a Busy stop.
#[derive(Debug)]
pub(crate) struct Held {
    plan: host::Plan,
    /// The host stopped the plan Busy: it runs again when the forge is available.
    waiting: bool,
}

impl Setup {
    /// The row a run makes.
    #[must_use]
    pub fn making_key(&self, run: Token) -> Option<&MakingKey> {
        self.runs.get(&run)?.extra.making.as_ref()
    }

    /// The run making the row.
    #[must_use]
    pub fn making_run(&self, key: &MakingKey) -> Option<Token> {
        for (token, run) in &self.runs {
            if run.extra.making.as_ref() == Some(key) {
                return Some(*token);
            }
        }
        None
    }

    /// The forge has a making run that the host stopped Busy.
    #[must_use]
    pub fn making_waiting(&self, forge: u16) -> bool {
        self.waiting_run(forge).is_some()
    }

    fn waiting_run(&self, forge: u16) -> Option<Token> {
        for (token, run) in &self.runs {
            if run.forge == forge
                && run.kind == Kind::Making
                && let Some(held) = self.held.get(token)
                && held.waiting
            {
                return Some(*token);
            }
        }
        None
    }

    /// Some forge has a row to retry, adopt or start now.
    #[must_use]
    pub fn making_ready(&self, facts: &Facts) -> bool {
        for (number, fact) in &facts.forges {
            let Some(rows) = available(facts, fact) else { continue };
            if self.waiting_run(*number).is_some()
                || !self.busy(*number) && (rows.due.is_some() || self.runs.len() < facts.figure && rows.next.is_some())
            {
                return true;
            }
        }
        false
    }

    /// What each forge is due of its rows, one forge at a time, behind a start's due step, while there is room to
    /// say it.
    pub(crate) fn tick_making(&mut self, facts: &Facts, out: &mut Queue<Request>) {
        for (number, fact) in &facts.forges {
            if fact.ended || out.room() < 4 {
                continue;
            }
            if self.making_retry(facts, *number, out) || self.local_due(*number) || self.busy(*number) {
                continue;
            }
            self.making_pull(facts, *number, out);
        }
    }

    /// A Busy stop's plan runs again once the forge is available.
    fn making_retry(&mut self, facts: &Facts, forge: u16, out: &mut Queue<Request>) -> bool {
        if rows(facts, forge).is_none() {
            return false;
        }
        let Some(run) = self.waiting_run(forge) else { return false };
        let held = self.held.get_mut(&run).expect("waiting making plan");
        held.waiting = false;
        out.push(Request::Run { run, plan: held.plan.clone() });
        true
    }

    /// The forge's made row is adopted, or its next waiting row starts, when the forge is free and the table has room.
    fn making_pull(&mut self, facts: &Facts, forge: u16, out: &mut Queue<Request>) -> bool {
        let Some(rows) = rows(facts, forge) else { return false };
        if let Some(key) = &rows.due {
            out.push(Request::Forge(Box::new(forge::Event::MakingAdopt { key: key.clone() })));
            return true;
        }
        if self.runs.full(facts.figure).is_some() {
            return false;
        }
        let Some(row) = &rows.next else { return false };
        let plan = match &row.from {
            MakeFrom::Empty => host::Plan::Create {
                forge,
                org: row.key.org.clone(),
                repository: row.key.name.clone(),
                files: row.files.clone(),
            },
            MakeFrom::Copy { address } => host::Plan::Copy {
                forge,
                org: row.key.org.clone(),
                repository: row.key.name.clone(),
                from: address.clone(),
                files: row.files.clone(),
            },
        };
        let run = self.name();
        let extra = Extra { making: Some(row.key.clone()), ..Extra::found(Connection::NotConnected) };
        self.runs
            .insert(run, Run { forge, kind: Kind::Making, internal: true, extra })
            .expect("making pull checks run room");
        self.held.insert(run, Held { plan: plan.clone(), waiting: false }).expect("one plan per admitted run");
        out.push(Request::Forge(Box::new(forge::Event::MakingStarted { key: row.key.clone() })));
        out.push(Request::Run { run, plan });
        true
    }

    /// The host tells the row's words: they reach the row on the stop.
    pub(crate) fn making_said(&mut self, run: Token, words: Box<[u8]>) {
        if let Some(active) = self.runs.get_mut(&run)
            && active.kind == Kind::Making
        {
            active.extra.words = Some(words);
        }
    }

    /// The host copies: the connector keeps the mark on the row.
    pub(crate) fn making_copying(&self, run: Token, out: &mut Queue<Request>) {
        let key = self.making_key(run).expect("copying belongs to a row").clone();
        out.push(Request::Forge(Box::new(forge::Event::MakingCopying { key })));
    }

    /// The row's run is done: the repository and its default branch are kept on the row.
    pub(crate) fn making_done(&mut self, token: Token, outcome: Outcome, out: &mut Queue<Request>) {
        let run = self.runs.remove(&token).expect("making run ended");
        self.held.remove(&token);
        let (Outcome::Created { id, branch } | Outcome::Copied { id, branch }) = outcome else {
            unreachable!("making returns the repository and default branch")
        };
        let key = run.extra.making.expect("making key");
        out.push(Request::Forge(Box::new(forge::Event::MakingMade { key, id: id.get(), branch })));
    }

    /// The row's run stopped: Busy waits for the forge, any other stop fails the row.
    pub(crate) fn making_stopped(&mut self, token: Token, failure: &Failure, out: &mut Queue<Request>) {
        if failure.why == Why::Busy {
            self.held.get_mut(&token).expect("busy making run").waiting = true;
            return;
        }
        let run = self.runs.remove(&token).expect("making run stopped");
        self.held.remove(&token);
        let step = match failure.step {
            Stage::Admin => MakeStep::Admin,
            Stage::Org => MakeStep::Org,
            Stage::File => MakeStep::File,
            Stage::Repository
            | Stage::Bot
            | Stage::Token
            | Stage::App
            | Stage::Installation
            | Stage::Person
            | Stage::State => MakeStep::Repository,
        };
        let reason = match failure.why {
            Why::Taken => MakeFailure::Taken,
            Why::Empty => MakeFailure::Empty,
            Why::TimedOut => MakeFailure::TimedOut,
            Why::Refused(status) => MakeFailure::Refused { status },
            Why::Missing
            | Why::NotAdmin
            | Why::BotIsAdmin
            | Why::Unmarked
            | Why::OtherUser
            | Why::OtherApp
            | Why::Unknown
            | Why::Busy
            | Why::Crowded
            | Why::Down
            | Why::Unexpected
            | Why::KeyForm => MakeFailure::Other,
        };
        let words = match run.extra.words {
            Some(words) => words,
            None => failure_text(failure),
        };
        let key = run.extra.making.expect("making key");
        out.push(Request::Forge(Box::new(forge::Event::MakingStopped {
            key,
            failed: MakingFailed { step, reason, words },
        })));
    }
}

/// The forge's rows, when it is connected and available to make them: served, reachable, not ended, and the host
/// runs.
fn available<'a>(facts: &Facts, fact: &'a Forge) -> Option<&'a Fact> {
    if facts.open && !fact.ended && fact.served && !fact.unreachable && fact.connected {
        fact.making.as_ref()
    } else {
        None
    }
}

/// The forge's rows, when it is configured and available to make them.
fn rows(facts: &Facts, forge: u16) -> Option<&Fact> {
    let fact = facts.forges.get(&forge)?;
    available(facts, fact)
}
