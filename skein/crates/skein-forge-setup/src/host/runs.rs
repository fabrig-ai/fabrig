//! The plans apart from their transport (skein/docs/design/forge/setup/README.md, 4.3): a run's admission,
//! deadline, states, draws and items. Each send goes up as a value and its reply comes down as one.
use super::{
    Event, Kind, Limits, Plan, Request, Settings, Unusable, about, bounds, configured, limits, run::Run, states,
};
use crate::{
    call::{Auth, Call},
    reconcile::{self, Failure, Reply, Stage, Why},
};
use alloc::boxed::Box;
use skein_lib::{CryptoRng, Env, List, Map, Queue, Secret, Time, Token, bytes, earliest, usize_of};

/// One send a run asks of its transport.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Outgoing {
    /// The request, in the forge's dialect.
    pub call: Call,
    /// Its credential.
    pub auth: Auth,
    /// A GitHub picker's welcome proof is asked for (`github.md`, 1.9).
    pub welcome: bool,
    /// The run has had no answer yet: the transport waits out a forge that is down or answers 5xx
    /// (`forgejo.md`, 1.4) rather than replying.
    pub retry: bool,
}

/// What the plans say: an owner's event, a send for the transport, or a send no longer wanted.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Out {
    Event(Event),
    Send { run: Token, forge: u16, send: Outgoing },
    Cancel { run: Token },
}

/// A service's setup plans without their transport: one writing run and one Reachable per forge (6.3).
pub struct Runs {
    pub(super) settings: Settings,
    pub(super) crypto: CryptoRng,
    pub(super) states: states::States,
    pub(super) live: Map<Token, Run>,
    pub(super) plan_out: Queue<reconcile::Need>,
    closing_tokens: List<Token>,
    wake: Option<Time>,
    closing: bool,
}
impl Runs {
    /// Checks the limits and settings as the host does (4.1).
    pub fn new(limits: &Limits, settings: Settings, crypto: CryptoRng) -> Result<Self, Unusable> {
        limits::check(limits, &settings)?;
        Ok(Self::checked(limits, settings, crypto))
    }
    pub(super) fn checked(limits: &Limits, mut settings: Settings, crypto: CryptoRng) -> Self {
        let forges = core::mem::replace(&mut settings.forges, List::with_capacity(limits.forges));
        for forge in forges.into_boxed() {
            settings.forges.push(forge).expect("checked forge count");
        }
        Self {
            settings,
            crypto,
            states: states::States::new(limits.states),
            live: Map::with_capacity(limits.runs),
            plan_out: Queue::uncapped(),
            closing_tokens: List::with_capacity(limits.runs),
            wake: None,
            closing: false,
        }
    }
    pub fn down(&mut self, env: &Env<Limits>, request: Request, up: &mut Queue<Out>) {
        if self.closing {
            return;
        }
        match request {
            Request::Add(forge) => {
                if self.settings.forges.room() > 0
                    && configured(&self.settings, forge.number()).is_none()
                    && limits::check_forge(&env.limits, &forge, &self.settings.user_agent).is_ok()
                {
                    self.settings.forges.push(forge).expect("forge room checked");
                }
            }
            Request::Remove { forge } => self.remove(forge, up),
            Request::Run { run, plan } => self.start(env, run, plan, up),
            Request::Answer { run, answer } => {
                if let Some(live) = self.live.get_mut(&run) {
                    live.answer(answer, &mut self.plan_out);
                }
            }
            Request::Close => self.close(up),
            Request::Abort => {
                self.closing_tokens.clear();
                for (token, _) in &self.live {
                    self.closing_tokens.push(*token).expect("bounded runs");
                }
                for index in 0..self.closing_tokens.len() {
                    let token = *self.closing_tokens.get(index).expect("listed run");
                    let run = self.live.remove(&token).expect("live run");
                    end(token, run, up, &mut self.plan_out);
                }
                self.close(up);
            }
        }
        self.drive(env, up);
    }
    /// The transport's reply to a run's send; `None` when it could not make the send at all.
    pub fn reply(&mut self, env: &Env<Limits>, run: Token, reply: Option<Reply>, up: &mut Queue<Out>) {
        if let Some(live) = self.live.get_mut(&run)
            && live.send.is_some()
        {
            match reply {
                Some(reply) => live.reply(reply, &mut self.plan_out),
                None => live.halt(Why::Unexpected, &mut self.plan_out),
            }
        }
        self.drive(env, up);
    }
    /// A forge's words for a run's refused send, said before the stop they lead to (4.3).
    pub fn said(&mut self, run: Token, words: Box<[u8]>, up: &mut Queue<Out>) {
        if let Some(live) = self.live.get(&run)
            && live.send.is_some()
        {
            up.push(Out::Event(Event::Said { run, words }));
        }
    }
    pub fn fire(&mut self, env: &Env<Limits>, up: &mut Queue<Out>) {
        self.drive(env, up);
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let mut next = self.wake;
        for (_, run) in &self.live {
            next = earliest(next, Some(run.deadline));
        }
        next
    }
    fn start(&mut self, env: &Env<Limits>, run: Token, plan: Plan, up: &mut Queue<Out>) {
        let forge = plan.forge();
        assert!(!self.live.contains_key(&run), "one live run per owner token");
        let Some(configured) = configured(&self.settings, forge) else {
            up.push(Out::Event(Event::Stop {
                run,
                failure: Failure { forge, step: Stage::Admin, subject: plan.name().into(), why: Why::Unexpected },
            }));
            return;
        };
        if let (Kind::Forgejo(given), Plan::Create { .. }) = (&configured.kind, &plan) {
            crate::given::check_create(&given.limits, env.limits.string_bytes, &plan)
                .expect("the owner checks a creation plan before sending it");
        }
        if let (Kind::Forgejo(given), Plan::Copy { .. }) = (&configured.kind, &plan) {
            crate::given::check_copy(&given.limits, env.limits.string_bytes, &plan)
                .expect("the owner checks a copy plan before sending it");
        }
        let refused = if configured.supports(&plan) {
            let mut busy = self.live.len() == self.live.capacity();
            for (_, live) in &self.live {
                busy |= live.forge == forge && live.writes == plan.writes();
            }
            if busy { Some(Why::Busy) } else { None }
        } else {
            Some(Why::Unexpected)
        };
        if let Some(why) = refused {
            up.push(Out::Event(Event::Stop { run, failure: about(configured, &plan, why) }));
            return;
        }
        match Run::new(
            configured,
            plan,
            bounds(&env.limits, configured),
            env,
            &mut self.crypto,
            &mut self.states,
            &mut self.plan_out,
        ) {
            Err(failure) => up.push(Out::Event(Event::Stop { run, failure })),
            Ok(mut live) => match live.pending.take() {
                Some(reconcile::Need::Stop(failure)) => {
                    live.discard_issued_state(&mut self.states, env.now);
                    up.push(Out::Event(Event::Stop { run, failure }));
                }
                Some(reconcile::Need::Done(outcome)) => up.push(Out::Event(Event::Done { run, outcome })),
                pending @ (Some(
                    reconcile::Need::Read(_)
                    | reconcile::Need::Write { .. }
                    | reconcile::Need::Send { .. }
                    | reconcile::Need::Draw(_),
                )
                | None) => {
                    live.pending = pending;
                    let previous = self.live.insert(run, live).expect("admitted run");
                    assert!(previous.is_none(), "fresh owner token");
                }
            },
        }
    }
    /// Removes only this forge's work and callback authority (4.3).
    fn remove(&mut self, forge: u16, up: &mut Queue<Out>) {
        self.closing_tokens.clear();
        for (token, run) in &self.live {
            if run.forge == forge {
                self.closing_tokens.push(*token).expect("bounded runs");
            }
        }
        for index in 0..self.closing_tokens.len() {
            let token = *self.closing_tokens.get(index).expect("listed run");
            let run = self.live.remove(&token).expect("owned run");
            end(token, run, up, &mut self.plan_out);
        }
        self.closing_tokens.clear();
        self.states.remove(forge);
        let capacity = self.settings.forges.capacity();
        let forges = core::mem::replace(&mut self.settings.forges, List::with_capacity(capacity));
        for held in forges.into_boxed() {
            if held.number() != forge {
                self.settings.forges.push(held).expect("removal stays within forge capacity");
            }
        }
    }
    /// Ends every run unheard (6.3).
    fn close(&mut self, up: &mut Queue<Out>) {
        self.closing = true;
        self.states.clear();
        for (token, run) in &self.live {
            if run.send.is_some() {
                up.push(Out::Cancel { run: *token });
            }
        }
        self.live = Map::with_capacity(self.live.capacity());
        up.push(Out::Event(Event::Closed));
    }
    fn drive(&mut self, env: &Env<Limits>, up: &mut Queue<Out>) {
        self.wake = None;
        for _ in 0_u32..256 {
            let mut next = None;
            for (token, run) in &self.live {
                if run.need_pending() || run.deadline <= env.now {
                    next = Some(*token);
                    break;
                }
            }
            let Some(token) = next else {
                return;
            };
            self.drive_run(token, env, up);
        }
        self.wake = Some(env.now);
    }
    fn drive_run(&mut self, token: Token, env: &Env<Limits>, up: &mut Queue<Out>) {
        let run = self.live.get_mut(&token).expect("live run");
        if let Some(need) = run.pending.take() {
            match need {
                reconcile::Need::Read(item) => {
                    let need = run.owner_need(super::Need::Read(item));
                    up.push(Out::Event(Event::Need { run: token, need }));
                }
                reconcile::Need::Write { item, bytes } => {
                    let need = run.owner_need(super::Need::Write { item, bytes });
                    up.push(Out::Event(Event::Need { run: token, need }));
                }
                reconcile::Need::Draw(count) => {
                    let mut drawn = bytes::zeroed(usize_of(count));
                    self.crypto.fill(&mut drawn);
                    run.step(reconcile::Event::Drawn(Secret::new(drawn)), &mut self.plan_out);
                }
                reconcile::Need::Send { request, auth } => {
                    let send = Outgoing { call: request, auth, welcome: run.welcome(), retry: !run.answered };
                    run.send = Some(send.clone());
                    up.push(Out::Send { run: token, forge: run.forge, send });
                }
                reconcile::Need::Done(outcome) => {
                    up.push(Out::Event(Event::Done { run: token, outcome }));
                    let _ended = self.live.remove(&token);
                }
                reconcile::Need::Stop(failure) => {
                    run.discard_issued_state(&mut self.states, env.now);
                    up.push(Out::Event(Event::Stop { run: token, failure }));
                    let _ended = self.live.remove(&token);
                }
            }
            return;
        }
        let why = run.deadline_why;
        cut(token, run, why, up, &mut self.plan_out);
    }
}
/// Ends a run at once with the given why, its send cancelled and its stop pending (6.3).
fn cut(token: Token, run: &mut Run, why: Why, up: &mut Queue<Out>, out: &mut Queue<reconcile::Need>) {
    if run.send.is_some() {
        up.push(Out::Cancel { run: token });
    }
    run.halt(why, out);
}
/// A removed or aborted run says the end it held, or else the stop of its halt (4.3).
fn end(token: Token, mut run: Run, up: &mut Queue<Out>, out: &mut Queue<reconcile::Need>) {
    match &run.pending {
        Some(reconcile::Need::Done(_) | reconcile::Need::Stop(_)) => {}
        Some(
            reconcile::Need::Read(_)
            | reconcile::Need::Write { .. }
            | reconcile::Need::Send { .. }
            | reconcile::Need::Draw(_),
        )
        | None => cut(token, &mut run, Why::Down, up, out),
    }
    match run.pending.take() {
        Some(reconcile::Need::Done(outcome)) => up.push(Out::Event(Event::Done { run: token, outcome })),
        Some(reconcile::Need::Stop(failure)) => up.push(Out::Event(Event::Stop { run: token, failure })),
        Some(
            reconcile::Need::Read(_)
            | reconcile::Need::Write { .. }
            | reconcile::Need::Send { .. }
            | reconcile::Need::Draw(_),
        )
        | None => unreachable!("a halted run holds its stop"),
    }
}
impl core::fmt::Debug for Runs {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Runs").field("live", &self.live.len()).field("closing", &self.closing).finish_non_exhaustive()
    }
}
