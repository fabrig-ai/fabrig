//! The host child domain's state and its entry points (section 3).

use crate::{Event, Hosting, LinkDown, LinkUp, Reason, Request};
use alloc::boxed::Box;
use skein_lib::{Env, Id, Map, Queue, Slab, Token};

use crate::call::{self, Call};
use crate::facts::{Fact, Facts};
use crate::hosted::{self, Hosted};
use crate::limits::{self, Limits};
use crate::turns::Turns;

/// The host child domain's state.
#[derive(Debug)]
pub struct Hub {
    /// Whether the root has asked for a hello since construction or link loss.
    pub(crate) link_up: bool,
    pub(crate) job_kinds: Box<[crate::JobBound]>,
    pub(crate) sources: crate::sources::Domain,
    /// The run slots.
    pub(crate) hosted: Slab<Hosted>,
    /// The runs not yet answered, by the engine's names for them.
    pub(crate) names: Map<Token, Id<Hosted>>,
    /// Host calls in flight, across runs.
    pub(crate) calls: Slab<Call>,
    /// Runs to cancel, each for its reason, one per resume.
    pub(crate) ready: Map<Id<Hosted>, Reason>,
    pub(crate) facts: Facts,
    pub(crate) turns: Turns,
    pub(crate) output_room_bytes: u64,
    pub(crate) answers: Map<(Token, Token), Id<Hosted>>,
    /// A drain or shutdown cancel has begun: it admits no more runs, and
    /// attributes interrupted work to shutdown (domain/hosts/hub.md, 7, 9).
    pub(crate) shut: bool,
    pub(crate) pause: jig_domain_link::PauseState,
    pub(crate) local_places: u32,
    reported_full: bool,
    pub(crate) refusals_lost: u64,
}

impl Hub {
    /// A domain with room for `limits`.
    #[must_use]
    pub fn new(limits: &Limits) -> Hub {
        let calls = limits::calls(limits).expect("valid_hub accepted the limits");
        Hub {
            link_up: false,
            job_kinds: Box::new([]),
            sources: crate::sources::Domain::new(limits.program_sources),
            hosted: Slab::with_capacity(limits.slots),
            names: Map::with_capacity(limits.slots),
            calls: Slab::with_capacity(calls),
            ready: Map::with_capacity(limits.slots),
            facts: Facts::with_capacity(limits.facts, limits.told),
            turns: Turns::new(limits),
            output_room_bytes: limits.output_room_bytes,
            answers: Map::with_capacity(limits.slots),
            shut: false,
            pause: jig_domain_link::PauseState::Taking,
            local_places: u32::MAX,
            reported_full: false,
            refusals_lost: 0,
        }
    }

    #[must_use]
    pub fn next_deadline(&self) -> Option<skein_lib::Time> {
        self.sources.next_deadline()
    }
    #[must_use]
    pub fn sources_settled(&self) -> bool {
        self.sources.settled()
    }

    /// Grant names held by attempts, including those awaiting acknowledgement (protocol/channel/README.md, 7).
    #[must_use]
    pub fn holds_grant(&self, account: u32, generation: u64) -> bool {
        if self.sources.holds_grant(account, generation) {
            return true;
        }
        for (_, entry) in &self.hosted {
            for grant in entry.grants() {
                if grant.account == account
                    && grant.generation == generation
                    && grant.form.table() == jig_domain_link::GrantTable::Accounts
                {
                    return true;
                }
            }
        }
        false
    }

    /// The link pause for this process, independent of shutdown.
    #[must_use]
    pub const fn pause_state(&self) -> jig_domain_link::PauseState {
        self.pause
    }

    /// Capacity available on this machine, independent of an owner's pause.
    pub fn set_local_places(&mut self, places: u32, out: &mut Queue<Request>) {
        self.local_places = places;
        self.report_capacity(out);
    }

    fn reported_pause(&self) -> jig_domain_link::PauseState {
        if self.pause == jig_domain_link::PauseState::Taking && self.hosted() >= self.local_places {
            jig_domain_link::PauseState::Paused
        } else {
            self.pause
        }
    }

    fn report_capacity(&mut self, out: &mut Queue<Request>) {
        let full = self.hosted() >= self.local_places;
        if full != self.reported_full {
            self.reported_full = full;
            if self.link_up && !self.shut && self.pause == jig_domain_link::PauseState::Taking {
                out.push(Request::Up(LinkUp::Paused { state: self.reported_pause() }));
            }
        }
    }

    /// Runs hosted: the slots taken, closed runs included until they are
    /// reclaimed.
    #[must_use]
    pub fn hosted(&self) -> u32 {
        self.hosted.len()
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn hosted_at(&self, index: u32) -> Option<(Token, Token)> {
        let mut position = 0_u32;
        for (_, entry) in &self.hosted {
            if position == index {
                return Some((entry.run, entry.attempt));
            }
            position = position.checked_add(1).expect("hosted slots fit in a u32");
        }
        None
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    /// Returns the next slot cursor, the run and attempt, and whether a terminal is retained.
    #[must_use]
    pub fn inspection_slot(&self, from: u32) -> Option<(u32, Token, Token, bool)> {
        let (next, _, entry) = self.hosted.live_from(from)?;
        Some((next, entry.run, entry.attempt, entry.answer.is_some()))
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_relay(&self, mut from: u32) -> Option<(u32, Token, Token, &[u8])> {
        for _ in 0..self.calls.len() {
            let (next, _, call) = self.calls.live_from(from)?;
            from = next;
            match call.state {
                call::State::Relayed { .. } | call::State::Settling => {
                    if let Some(name) = call.name.as_deref()
                        && let Some(hosted) = self.hosted.get(call.hosted)
                    {
                        return Some((next, hosted.run, hosted.attempt, name));
                    }
                }
                call::State::Delivering { .. } | call::State::JobDelivering | call::State::Closed => {}
            }
        }
        None
    }

    /// Runs that have not answered yet: those hosted, closed ones aside.
    #[must_use]
    pub fn unanswered(&self) -> u32 {
        self.names.len()
    }

    /// Host calls in flight, closed ones included until they are reclaimed.
    #[must_use]
    pub fn calls(&self) -> u32 {
        self.calls.len()
    }

    /// The engine's names for the hosted run `owner` (the token the host's
    /// requests for it carry) and where it is in its lifecycle, while it is
    /// hosted: for its parent to tell the engine what the run's agent says
    /// beside the host, its facts.
    #[must_use]
    pub fn hosting(&self, owner: Token) -> Option<Hosting> {
        hosted::hosting(self, owner)
    }

    /// Whether the attempt is already hosted: wire retries are deduplicated
    /// before handing an assignment down.
    #[must_use]
    pub fn is_hosting(&self, run: Token, attempt: Token) -> bool {
        hosted::is_hosting(self, run, attempt)
    }

    /// Whether an answer names a pending relay of this exact attempt.
    #[must_use]
    pub fn owns_relay(&self, run: Token, attempt: Token, call: &[u8]) -> bool {
        hosted::find_relay(self, run, attempt, call).is_some()
    }

    /// Whether an engine answer names this attempt's pending call.
    #[must_use]
    pub fn is_relayed_for(&self, run: Token, attempt: Token, call: &[u8]) -> bool {
        self.owns_relay(run, attempt, call)
    }

    /// Whether this call still waits for the engine's answer.
    #[must_use]
    pub fn is_relayed(&self, run: Token, attempt: Token, call: &[u8]) -> bool {
        let Some(id) = hosted::find_relay(self, run, attempt, call) else {
            return false;
        };
        match self.calls.get(id).expect("found relay").state {
            call::State::Relayed { .. } => true,
            call::State::JobDelivering
            | call::State::Delivering { .. }
            | call::State::Settling
            | call::State::Closed => false,
        }
    }

    /// Whether a run is ready to be cancelled. While one is, the loop resumes
    /// the root domain, which calls [`resume`], at the start of the
    /// domain's stage, before its input events.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        !self.ready.is_empty() || drained(self)
    }

    /// The oldest fact not yet drained. The parent drains them at its own
    /// pace; what does not fit meanwhile is dropped and counted.
    pub fn pop_fact(&mut self) -> Option<Fact> {
        self.facts.pop()
    }

    /// How many facts were dropped for want of room, since the domain was
    /// made.
    #[must_use]
    pub fn facts_lost(&self) -> u64 {
        self.facts.lost()
    }

    /// The oldest activity or still-current live piece waiting for the engine.
    /// Pieces whose attempts ended or whose turns were taken are fenced here.
    pub fn pop_activity(&mut self) -> Option<LinkUp> {
        crate::live::pop_activity(self)
    }

    /// Activity dropped for lack of room.
    #[must_use]
    pub const fn activity_lost(&self) -> u64 {
        self.facts.activity_lost()
    }

    /// Live pieces dropped for lack of room in the activity queue.
    #[must_use]
    pub const fn pieces_lost(&self) -> u64 {
        self.facts.pieces_lost()
    }

    /// Live pieces dropped at admission or drain for a failed attempt, ask,
    /// size or turn fence.
    #[must_use]
    pub const fn pieces_fenced(&self) -> u64 {
        self.facts.pieces_fenced()
    }

    /// Turns and parts retained until the engine commits them.
    #[must_use]
    pub fn retained_turns(&self) -> u32 {
        self.turns.len()
    }

    /// Whether a turn is still retained for retry.
    #[must_use]
    pub fn has_turn(&self, run: Token, attempt: Token, turn: u32) -> bool {
        self.turns.holds(run, attempt, turn)
    }

    /// Whether any turn or part of this attempt remains unacknowledged.
    #[must_use]
    pub fn has_turns_for(&self, run: Token, attempt: Token) -> bool {
        self.turns.has_run(run, attempt)
    }

    /// A transmission copy of a retained turn.
    #[must_use]
    pub fn turn(&self, run: Token, attempt: Token, turn: u32) -> Option<crate::Turn> {
        self.turns.get(run, attempt, turn)
    }

    /// A transmission copy of a retained turn or part in telling order, for reconnecting.
    #[must_use]
    pub fn turn_at(&self, index: u32) -> Option<LinkUp> {
        self.turns.nth(index)
    }

    /// A transmission copy of a retained part, for a busy retry.
    #[must_use]
    pub fn part(&self, run: Token, attempt: Token, number: u32) -> Option<jig_domain_link::Part> {
        self.turns.part(run, attempt, number)
    }

    /// A transmission copy of a job's output record not yet kept, for a busy retry.
    #[must_use]
    pub fn output(&self, run: Token, attempt: Token, number: u32) -> Option<jig_domain_link::Output> {
        let entry = self.hosted.get(*self.names.get(&run)?)?;
        if entry.attempt != attempt {
            return None;
        }
        entry.job.as_ref()?.output.get(number)
    }

    /// Output records retained until the engine commits them, separate from turns and parts.
    #[must_use]
    pub fn retained_outputs(&self) -> u64 {
        crate::output::retained(self)
    }

    /// A transmission copy of a retained output record, in number order within each attempt.
    #[must_use]
    pub fn output_at(&self, index: u64) -> Option<LinkUp> {
        crate::output::at(self, index)
    }

    #[must_use]
    pub fn kept_answers(&self) -> u32 {
        crate::answers::kept(self)
    }

    #[must_use]
    pub fn answer_at(&self, index: u32) -> Option<LinkUp> {
        crate::answers::at(self, index)
    }

    /// The report to send immediately before a replayed answer, if there is one.
    #[must_use]
    pub fn guides_at(&self, index: u32) -> Option<LinkUp> {
        crate::answers::guides_at(self, index)
    }

    /// Turns abandoned after shutdown past the contact grace.
    pub fn give_up_turns(&mut self) {
        self.turns.give_up();
    }

    /// How many turns were abandoned.
    #[must_use]
    pub const fn turns_abandoned(&self) -> u64 {
        self.turns.abandoned()
    }

    /// Refusals dropped beyond the per-run inbox bound.
    #[must_use]
    pub const fn refusals_lost(&self) -> u64 {
        self.refusals_lost
    }

    /// The reclaim point: frees what closed in this iteration.
    pub fn reclaim(&mut self) {
        self.hosted.reclaim();
        self.calls.reclaim();
    }
}

/// Handles one event and emits its requests.
#[expect(clippy::too_many_lines, reason = "the hub routes the complete event vocabulary in one step")]
pub fn step(domain: &mut Hub, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    match event {
        Event::Ask { run, attempt, bytes } => crate::asks::ask(domain, env, run, attempt, bytes, out),
        Event::LinkLost => {
            domain.link_up = false;
            hosted::renewals(domain, true, out);
            crate::asks::lost(domain, out);
            crate::sources::lost(&mut domain.sources, out);
        }
        Event::UsageRead { read, outcome } => crate::sources::usage_read(&mut domain.sources, env, read, outcome, out),
        Event::ListRead { read, outcome } => crate::sources::list_read(&mut domain.sources, env, read, outcome, out),
        Event::SourceAnswered { owner, answer } => {
            crate::sources::answered(&mut domain.sources, env, owner, answer, out);
        }
        Event::SourceLost => crate::sources::lost(&mut domain.sources, out),
        Event::Agent(crate::FromAgent::Called { owner, call, ask }) => {
            hosted::called(domain, env, owner, call, ask, out);
        }
        Event::Agent(crate::FromAgent::Withdrawn { owner, call }) => hosted::withdrawn(domain, owner, call, out),
        Event::Agent(crate::FromAgent::Part { owner, part }) => hosted::parted(domain, env, owner, part, out),
        Event::Agent(crate::FromAgent::Turn { owner, turn }) => hosted::turned(domain, env, owner, turn, out),
        Event::Agent(crate::FromAgent::Piece { owner, piece }) => crate::live::reported(domain, env, owner, piece),
        Event::Agent(crate::FromAgent::Activity { owner, activity }) => {
            crate::activity::reported(domain, owner, activity);
        }
        Event::Agent(crate::FromAgent::Background { owner, change }) => {
            crate::activity::background(domain, owner, change);
        }
        Event::Agent(crate::FromAgent::Unauthorized { owner, account, generation }) => {
            crate::activity::unauthorized(domain, owner, account, generation, out);
        }
        Event::Agent(crate::FromAgent::Usage { owner, account, window }) => {
            crate::activity::usage(domain, owner, account, window, out);
        }
        Event::Agent(crate::FromAgent::Limited { owner, account, reset }) => {
            crate::activity::limited(domain, owner, account, reset, out);
        }
        Event::Agent(crate::FromAgent::AccountRefused { owner, account, code, reason }) => {
            crate::activity::account_refused(domain, owner, account, code, reason, out);
        }
        Event::Agent(crate::FromAgent::Finished { owner, turns, spent, read, finish, stopped }) => {
            hosted::finished(domain, env, owner, hosted::Last { turns, spent, finish, read, stopped }, out);
        }
        Event::RelayCancelled { run, attempt, call } => hosted::relay_cancelled(domain, run, attempt, &call, out),
        Event::DrainPassed => {
            if !domain.shut && domain.pause == jig_domain_link::PauseState::Draining {
                hosted::cancel_all(domain, Reason::Shutdown);
            }
        }
        Event::Drain => {
            shutting_down(domain, out);
            hosted::drain(domain, env.limits.drain_grace, out);
        }
        Event::CancelAll { reason } => {
            if reason == Reason::Shutdown {
                shutting_down(domain, out);
            }
            hosted::cancel_all(domain, reason);
        }
        Event::Opened { stop_bound, workstreams, bounds, jobs, application } => {
            assert!(
                application.len() <= skein_lib::usize_of(jig_domain_link::HELLO_APPLICATION_BYTES),
                "the root supplies bounded hello application bytes"
            );
            domain.link_up = true;
            hosted::renewals(domain, false, out);
            hosted::carried(domain);
            domain.job_kinds = jobs;
            crate::answers::opened(domain, env.limits.slots, stop_bound, workstreams, bounds, application, out);
            if domain.shut {
                out.push(Request::Up(LinkUp::Draining));
            } else if domain.reported_pause() != jig_domain_link::PauseState::Taking {
                out.push(Request::Up(LinkUp::Paused { state: domain.reported_pause() }));
            }
        }
        Event::Job(event) => crate::jobs::reported(domain, env, event, out),
        Event::Prepared { owner, workspace } => {
            if crate::jobs::owns(domain, owner) {
                crate::jobs::prepared(domain, owner, workspace, out);
            } else {
                hosted::prepared(domain, owner, workspace, out);
            }
        }
        Event::Unprepared { owner, failure, detail } => {
            if crate::jobs::owns(domain, owner) {
                crate::jobs::unprepared(domain, env, owner, failure, detail, out);
            } else {
                hosted::unprepared(domain, env, owner, failure, detail, out);
            }
        }
        Event::Agent(crate::FromAgent::Decoded { owner, contract }) => hosted::decoded(domain, owner, contract),
        Event::Agent(crate::FromAgent::Started { owner, agent }) => hosted::started(domain, env, owner, agent, out),
        Event::Agent(crate::FromAgent::StartBusy { owner }) => hosted::start_busy(domain, env, owner, out),
        Event::Agent(crate::FromAgent::StartTransient { owner, why }) => {
            hosted::start_transient(domain, env, owner, why, out);
        }
        Event::Agent(crate::FromAgent::StartVersion { owner, mismatch }) => {
            hosted::start_version(domain, env, owner, mismatch, out);
        }
        Event::Agent(crate::FromAgent::StartRefused { owner, why, cause }) => {
            hosted::start_refused(domain, env, owner, why, cause, out);
        }
        Event::Agent(crate::FromAgent::Refused { owner, name, reason }) => {
            hosted::refused_message(domain, owner, name, reason, out);
        }
        Event::Agent(crate::FromAgent::Yielded { owner }) => hosted::yielded(domain, owner, out),
        Event::Agent(crate::FromAgent::Faulted { owner, fault }) => hosted::faulted(domain, env, owner, fault, out),
        Event::Agent(crate::FromAgent::Gone { owner, detail }) => hosted::gone(domain, env, owner, detail, out),
        Event::Delivered { owner, delivery } => {
            if crate::jobs::delivery_owner(domain, owner) {
                crate::jobs::delivered(domain, owner, delivery, out);
            } else {
                hosted::delivered(domain, owner, delivery, out);
            }
        }
        Event::Saved { owner, at } => hosted::saved(domain, owner, at, out),
        Event::Guides { owner, bytes } => {
            if let Some(run) = domain.hosted.get_mut(Id::from_token(owner))
                && run.job.is_none()
                && run.guides.is_none()
                && run.answer.is_none()
            {
                run.guides = Some(bytes);
            }
        }
        Event::AssignFinishing { assignment } => hosted::assign(domain, env, assignment, true, out),
        Event::Down(down) => match down {
            LinkDown::Asked { run, attempt, number, answer } => {
                crate::asks::asked(domain, env, run, attempt, number, answer, out);
            }
            LinkDown::ReadUsage { read, source } => {
                crate::sources::usage(&mut domain.sources, env, read, source, out);
            }
            LinkDown::ReadList { read, endpoint, grant } => {
                crate::sources::read(&mut domain.sources, env, read, endpoint, grant, out);
            }
            LinkDown::Sources { sources } => crate::sources::replace(&mut domain.sources, env, sources, out),
            LinkDown::Check { name } => crate::sources::check(&mut domain.sources, env, name, out),
            LinkDown::SignOut { name } => crate::sources::sign_out(&mut domain.sources, env, name, out),
            LinkDown::Message { run, attempt, name, sender, words, finish_requested } => {
                hosted::inbound_named(
                    domain,
                    env,
                    run,
                    attempt,
                    hosted::NamedEvent { name, event: words, sender: Some(sender), finish_requested },
                    out,
                );
            }
            LinkDown::AssignJob { job } => crate::jobs::assign(domain, env, job, out),
            LinkDown::Assign { assignment } => hosted::assign(domain, env, assignment, false, out),
            LinkDown::PartKept { run, attempt, part } => {
                domain.turns.acknowledge_part(run, attempt, part);
                domain.turns.admit(run, attempt, false, &env.limits, out);
            }
            LinkDown::OutputKept { run, attempt, output } => {
                crate::jobs::output_kept(domain, run, attempt, output, out);
            }
            LinkDown::TurnKept { run, attempt, turn } => hosted::acknowledge_turn(domain, env, run, attempt, turn, out),
            LinkDown::Grant { run, attempt, grant } => hosted::grant(domain, run, attempt, grant, out),
            LinkDown::Pause { mode } => pause(domain, env.limits.drain_grace, mode, out),
            LinkDown::Cancel { run, attempt } => hosted::cancel(domain, env, run, attempt, out),
            LinkDown::Relayed { run, attempt, call, answer } => {
                hosted::relayed(domain, run, attempt, &call, answer, out);
            }
            LinkDown::ModelGiven { run, attempt, call, answer } => {
                hosted::relay_answer(domain, run, attempt, &call, crate::CallAnswer::Model(answer), out);
            }
            LinkDown::Acknowledge { run, attempt } => crate::answers::acknowledge(domain, run, attempt),
        },
    }
    check_drained(domain, out);
    domain.report_capacity(out);
}

// jig/docs/design/domain/hosts/hub.md, 7, Paused over the link.
fn pause(
    domain: &mut Hub,
    drain_grace: skein_lib::Duration,
    mode: jig_domain_link::PauseMode,
    out: &mut Queue<Request>,
) {
    use jig_domain_link::{PauseMode, PauseState};
    if domain.shut {
        return;
    }
    let state = match mode {
        PauseMode::Resume => PauseState::Taking,
        PauseMode::Pause => match domain.pause {
            PauseState::Taking => PauseState::Paused,
            PauseState::Paused | PauseState::Draining | PauseState::Drained => domain.pause,
        },
        PauseMode::Drain => match domain.pause {
            PauseState::Taking | PauseState::Paused => PauseState::Draining,
            PauseState::Draining | PauseState::Drained => domain.pause,
        },
    };
    let changed = state != domain.pause;
    say_pause(domain, state, out);
    if changed && state == PauseState::Draining {
        hosted::drain(domain, drain_grace, out);
    }
}

fn say_pause(domain: &mut Hub, state: jig_domain_link::PauseState, out: &mut Queue<Request>) {
    let changed = state != domain.pause;
    domain.pause = state;
    out.push(Request::Up(LinkUp::Paused { state: domain.reported_pause() }));
    if changed {
        out.push(Request::Paused { state });
    }
}

fn drained(domain: &Hub) -> bool {
    !domain.shut
        && domain.pause == jig_domain_link::PauseState::Draining
        && domain.hosted() == 0
        && domain.retained_turns() == 0
        && domain.kept_answers() == 0
}

fn check_drained(domain: &mut Hub, out: &mut Queue<Request>) {
    if drained(domain) {
        say_pause(domain, jig_domain_link::PauseState::Drained, out);
    }
}

fn shutting_down(domain: &mut Hub, out: &mut Queue<Request>) {
    if !domain.shut {
        out.push(Request::Up(LinkUp::Draining));
        crate::sources::close(&mut domain.sources, out);
        domain.shut = true;
    }
}

/// Cancels a run on the ready list, if one is, for its drain or `CancelAll` reason.
/// Also fires due source checks, independently of the run slots.
pub fn resume(domain: &mut Hub, env: &Env<Limits>, out: &mut Queue<Request>) {
    resume_runs(domain, env, out);
    fire_sources(domain, env, out);
}

/// Cancels a run on the ready list, if one is: `resume` without the
/// source checks, for a root that admits those as new work.
pub fn resume_runs(domain: &mut Hub, env: &Env<Limits>, out: &mut Queue<Request>) {
    hosted::resume(domain, env, out);
    check_drained(domain, out);
}

/// Fires the source checks that are due: new work, which a root admits
/// at its watermark; a check not fired stays due.
pub fn fire_sources(domain: &mut Hub, env: &Env<Limits>, out: &mut Queue<Request>) {
    crate::sources::fire(&mut domain.sources, env, out);
}

/// Whether a source check is due at `now`.
#[must_use]
pub fn sources_due(domain: &Hub, now: skein_lib::Time) -> bool {
    match domain.sources.next_deadline() {
        Some(deadline) => deadline <= now,
        None => false,
    }
}
