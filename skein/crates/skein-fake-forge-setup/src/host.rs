//! The fake host: `skein-forge-setup`'s `host::Request` and `host::Event`, without transport.
use crate::{
    key,
    replies::{self, Codes, Peer},
    run::{self, Machine, Owner, Run},
    states::{Purpose, States},
};
use alloc::boxed::Box;
use skein_fake_forge_domain::{self as fake, apps};
use skein_forge::github::setup::{self, Access};
use skein_forge_setup::{
    adopt::Adopt,
    check::Check,
    copy::Copy,
    create::Create,
    github::{
        accept::Accept, convert::Convert, given::Given, install::Install, limits::STATE_LIFE_MAX, manifest::Manifest,
        paste::Paste, reachable::Reachable, reconcile::Reconcile,
    },
    host::{self, Answer, Event, Forge, Plan, Repository, Request},
    item::{self, Bounds},
    plan::{self, Failure, Need as Planned, Stage, Why},
    reconcile::Reconcile as ForgejoReconcile,
    take_over::TakeOver,
};
use skein_lib::{Env, List, Map, Queue, Rng, Secret, Time, Token, bytes};

/// A plan's machine, with the state it drew and whether it proves Welcome.
struct Started {
    machine: Machine,
    drawn: Option<(Purpose, Box<[u8]>)>,
    welcome: bool,
}

/// The setup host in memory: its forges, live runs, states and conversion codes, and the
/// configuration of the domain it plays over, for the repositories and files it makes there.
#[derive(Debug)]
pub struct FakeHost {
    forges: List<Forge>,
    runs: Map<Token, Run>,
    config: fake::Config,
    states: States,
    codes: Codes,
    rng: Rng,
    closing: bool,
}
impl FakeHost {
    #[must_use]
    pub fn new(limits: &host::Limits, config: &fake::Config, seed: u64) -> Self {
        Self {
            forges: List::with_capacity(limits.forges),
            runs: Map::with_capacity(limits.runs),
            config: config.clone(),
            states: States::new(limits.states),
            codes: Codes::new(limits.states),
            rng: Rng::new(seed),
            closing: false,
        }
    }

    /// The person makes the App on GitHub: it wants `PERMISSIONS` and `EVENTS`, hears at
    /// `https://<slug>.invalid/` and acts as the user `bot`. Returns its id and the one-time code
    /// the manifest's callback carries, living the first GitHub forge's `state_life`.
    ///
    /// # Errors
    /// The domain's, for an owner it does not have, a slug it does not fit, or no room.
    pub fn make_app(
        &mut self,
        env: &Env<host::Limits>,
        domain: &mut fake::Domain,
        owner: u64,
        slug: &[u8],
        bot: u64,
    ) -> Result<(u64, Secret), fake::api::Error> {
        let mut permissions = List::with_capacity(u32::try_from(setup::PERMISSIONS.len()).expect("wanted count"));
        for (name, access) in setup::PERMISSIONS {
            let access = match access {
                Access::Read => apps::Access::Read,
                Access::Write => apps::Access::Write,
                Access::Admin => apps::Access::Admin,
            };
            permissions.push((bytes::copy_of(name), access)).expect("wanted permission");
        }
        let mut events = List::with_capacity(u32::try_from(setup::EVENTS.len()).expect("wanted count"));
        for name in setup::EVENTS {
            events.push(bytes::copy_of(name)).expect("wanted event");
        }
        let id = fake::create_app(domain, owner, slug, bot, permissions.into_boxed(), events.into_boxed())?;
        let hook = bytes::concat(&[b"https://", slug, b".invalid/"]);
        fake::set_hook(domain, id, Some(hook))?;
        let mut random = [0_u8; 16];
        self.fill(&mut random);
        let code = hex_text(&random);
        let life = match self.first_github() {
            Some(given) => given.limits.state_life,
            None => STATE_LIFE_MAX,
        };
        self.codes.issue(code.clone(), id, env.now.saturating_add(life));
        Ok((id, Secret::new(code)))
    }

    /// App `app`'s key: what `AppKey` holds for it, and what a person pastes.
    #[must_use]
    pub fn key(app: u64) -> Secret {
        key::der(app)
    }

    pub fn down(
        &mut self,
        env: &Env<host::Limits>,
        domain: &mut fake::Domain,
        request: Request,
        up: &mut Queue<Event>,
    ) {
        if self.closing {
            return;
        }
        match request {
            Request::Add(forge) => {
                if self.forges.room() > 0 && self.configured(forge.number()).is_none() {
                    self.forges.push(forge).expect("forge room checked");
                }
            }
            Request::Remove { forge } => self.remove(forge, up),
            Request::Run { run, plan } => self.start(env, domain, run, plan, up),
            Request::Answer { run, answer } => self.answer(env, domain, run, answer, up),
            Request::Close | Request::Abort => {
                self.closing = true;
                self.runs = Map::with_capacity(self.runs.capacity());
                self.states.clear();
                self.codes.clear();
                up.push(Event::Closed);
            }
        }
    }

    fn fill(&mut self, out: &mut [u8]) {
        replies::fill(&mut self.rng, out);
    }

    #[expect(clippy::manual_find, reason = "step code uses explicit traversal instead of closures")]
    fn configured(&self, number: u16) -> Option<&Forge> {
        for forge in &self.forges {
            if forge.number() == number {
                return Some(forge);
            }
        }
        None
    }

    fn first_github(&self) -> Option<&Given> {
        for forge in &self.forges {
            if let Some(given) = forge.github() {
                return Some(given);
            }
        }
        None
    }

    fn remove(&mut self, forge: u16, up: &mut Queue<Event>) {
        let mut ended = List::with_capacity(self.runs.capacity());
        for (token, run) in &self.runs {
            if run.forge == forge {
                ended.push(*token).expect("bounded runs");
            }
        }
        for token in ended.as_slice() {
            if let Some(run) = self.runs.remove(token) {
                let failure = Failure { forge, step: Stage::App, subject: run.name.into(), why: Why::Down };
                up.push(Event::Stop { run: *token, failure });
            }
        }
        self.states.remove(forge);
        let capacity = self.forges.capacity();
        let held = core::mem::replace(&mut self.forges, List::with_capacity(capacity));
        for forge_held in held.into_boxed() {
            if forge_held.number() != forge {
                self.forges.push(forge_held).expect("removal stays within forge capacity");
            }
        }
    }

    /// Admits the plan as the real host does, then plays its machine.
    fn start(
        &mut self,
        env: &Env<host::Limits>,
        domain: &mut fake::Domain,
        token: Token,
        plan: Plan,
        up: &mut Queue<Event>,
    ) {
        let number = plan_forge(&plan);
        let name = run::name(&plan);
        let Some(forge) = self.configured(number) else {
            let failure = Failure { forge: number, step: Stage::Admin, subject: name.into(), why: Why::Unexpected };
            up.push(Event::Stop { run: token, failure });
            return;
        };
        let Some(given) = forge.github() else {
            // A Forgejo forge plays its own plans; a GitHub plan on it stops `Unexpected`.
            let subject = match forge.forgejo() {
                Some(given) => given.admin_name.clone(),
                None => name.into(),
            };
            self.start_forgejo(env, domain, token, plan, subject, up);
            return;
        };
        let given = given.clone();
        let writes = run::writes(&plan);
        let busy = self.busy(number, writes);
        let refusal = if !supported(&plan) {
            Some(Why::Unexpected)
        } else if busy {
            Some(Why::Busy)
        } else {
            None
        };
        if let Some(why) = refusal {
            let failure = Failure { forge: number, step: Stage::App, subject: name.into(), why };
            up.push(Event::Stop { run: token, failure });
            return;
        }
        let bounds = Bounds {
            token_bytes: env.limits.token_bytes,
            name_bytes: given.limits.name_bytes,
            key_bytes: given.limits.key_bytes,
            installations: given.limits.installations,
        };
        match self.machine(env, &given, plan) {
            Ok(Started { machine, drawn, welcome }) => {
                let run = Run { forge: number, writes, name, machine, owner: None, bounds, welcome, drawn };
                self.runs.insert(token, run).expect("a free run slot");
                self.advance(env, domain, token, plan::Event::Begin, up);
            }
            Err(failure) => up.push(Event::Stop { run: token, failure }),
        }
    }

    /// Whether no run slot is free, or a run of the forge already reads, or writes, as the plan does.
    fn busy(&self, forge: u16, writes: bool) -> bool {
        let mut busy = self.runs.len() == self.runs.capacity();
        for (_, live) in &self.runs {
            busy |= live.forge == forge && live.writes == writes;
        }
        busy
    }

    /// A Forgejo forge's plan: its Check, Reconcile, `TakeOver`, Adopt, Create and Copy are played; a
    /// GitHub plan stops `Unexpected` at its admin.
    fn start_forgejo(
        &mut self,
        env: &Env<host::Limits>,
        domain: &mut fake::Domain,
        token: Token,
        plan: Plan,
        subject: Box<[u8]>,
        up: &mut Queue<Event>,
    ) {
        let number = plan_forge(&plan);
        let name = run::name(&plan);
        let writes = run::writes(&plan);
        let unexpected = Failure { forge: number, step: Stage::Admin, subject: subject.clone(), why: Why::Unexpected };
        let machine = match plan {
            Plan::Check { forge } => Machine::Check(Check::new(forge)),
            Plan::Reconcile { adopted, .. } => {
                let made = match forgejo_of(self.configured(number)) {
                    Some(given) => {
                        let mut given = given.clone();
                        given.adopted = adopted;
                        ForgejoReconcile::new(&given).ok()
                    }
                    None => None,
                };
                let Some(machine) = made else {
                    up.push(Event::Stop { run: token, failure: unexpected });
                    return;
                };
                Machine::ForgejoReconcile(Box::new(machine))
            }
            Plan::Adopt { repository, .. } => {
                let made = match forgejo_of(self.configured(number)) {
                    Some(given) => match repository {
                        Repository::Id(id) => Adopt::new(given, id.get()).ok(),
                        Repository::Path { owner, name, expected } => Adopt::at(given, owner, name, expected).ok(),
                    },
                    None => None,
                };
                let Some(machine) = made else {
                    up.push(Event::Stop { run: token, failure: unexpected });
                    return;
                };
                Machine::Adopt(Box::new(machine))
            }
            Plan::Create { org, repository, files, .. } => {
                let made = match forgejo_of(self.configured(number)) {
                    Some(given) => Create::new(given, org, repository, files).ok(),
                    None => None,
                };
                let Some(machine) = made else {
                    up.push(Event::Stop { run: token, failure: unexpected });
                    return;
                };
                Machine::Create(Box::new(machine))
            }
            Plan::TakeOver { admin_token, .. } => {
                let made = match forgejo_of(self.configured(number)) {
                    Some(given) => TakeOver::new(given, admin_token).ok(),
                    None => None,
                };
                let Some(machine) = made else {
                    up.push(Event::Stop { run: token, failure: unexpected });
                    return;
                };
                Machine::TakeOver(Box::new(machine))
            }
            Plan::Copy { org, repository, from, files, .. } => {
                let made = match forgejo_of(self.configured(number)) {
                    Some(given) => Copy::new(given, org, repository, from, files).ok(),
                    None => None,
                };
                let Some(machine) = made else {
                    up.push(Event::Stop { run: token, failure: unexpected });
                    return;
                };
                Machine::Copy(Box::new(machine))
            }
            Plan::Reachable { .. }
            | Plan::WelcomeRepository { .. }
            | Plan::Manifest { .. }
            | Plan::Convert { .. }
            | Plan::Paste { .. }
            | Plan::Install { .. }
            | Plan::Accept { .. } => {
                up.push(Event::Stop { run: token, failure: unexpected });
                return;
            }
        };
        if self.busy(number, writes) {
            let failure = Failure { forge: number, step: Stage::Admin, subject, why: Why::Busy };
            up.push(Event::Stop { run: token, failure });
            return;
        }
        let bounds = Bounds { token_bytes: env.limits.token_bytes, name_bytes: 0, key_bytes: 0, installations: 0 };
        let run = Run { forge: number, writes, name, machine, owner: None, bounds, welcome: false, drawn: None };
        self.runs.insert(token, run).expect("a free run slot");
        self.advance(env, domain, token, plan::Event::Begin, up);
    }

    /// The plan's machine, with the state it drew and whether it proves Welcome.
    fn machine(&mut self, env: &Env<host::Limits>, given: &Given, plan: Plan) -> Result<Started, Failure> {
        let forge = given.forge;
        let now = env.now;
        let name = run::name(&plan);
        let unexpected = Failure { forge, step: Stage::App, subject: name.into(), why: Why::Unexpected };
        match plan {
            Plan::Manifest { target, .. } => {
                let state = self.draw_state(given, Purpose::Convert, now, name)?;
                let mut draw = [0_u8; 3];
                self.fill(&mut draw);
                if let Ok(machine) = Manifest::new(given, &target, &state, draw) {
                    return Ok(Started {
                        machine: Machine::Manifest(machine),
                        drawn: Some((Purpose::Convert, state)),
                        welcome: false,
                    });
                }
                let _taken = self.states.take(forge, Purpose::Convert, &state, now);
                Err(unexpected)
            }
            Plan::Convert { code, state, .. } => {
                self.states.take(forge, Purpose::Convert, &state, now)?;
                match Convert::new(given, code.expose()) {
                    Ok(machine) => Ok(Started { machine: Machine::Convert(machine), drawn: None, welcome: false }),
                    Err(_) => Err(unexpected),
                }
            }
            Plan::Paste { app, .. } => match Paste::new(given, app) {
                Ok(machine) => Ok(Started { machine: Machine::Paste(Box::new(machine)), drawn: None, welcome: false }),
                Err(_) => Err(unexpected),
            },
            Plan::Install { .. } => {
                let state = self.draw_state(given, Purpose::Accept, now, name)?;
                if let Ok(machine) = Install::new(given, &state) {
                    return Ok(Started {
                        machine: Machine::Install(machine),
                        drawn: Some((Purpose::Accept, state)),
                        welcome: false,
                    });
                }
                let _taken = self.states.take(forge, Purpose::Accept, &state, now);
                Err(unexpected)
            }
            Plan::Accept { installation, state, .. } => {
                if let Some(state) = &state {
                    self.states.take(forge, Purpose::Accept, state, now)?;
                }
                match Accept::new(given, installation) {
                    Ok(machine) => Ok(Started { machine: Machine::Accept(machine), drawn: None, welcome: false }),
                    Err(_) => Err(unexpected),
                }
            }
            Plan::Reconcile { adopted, .. } => {
                if !adopted.is_empty() {
                    return Err(unexpected);
                }
                match Reconcile::new(given, env.wall) {
                    Ok(machine) => {
                        Ok(Started { machine: Machine::Reconcile(Box::new(machine)), drawn: None, welcome: false })
                    }
                    Err(_) => Err(unexpected),
                }
            }
            Plan::Reachable { installation, page, .. } => {
                let Some(id) = installation else {
                    let subject = bytes::copy_of(b"none");
                    return Err(Failure { forge, step: Stage::Installation, subject, why: Why::Unexpected });
                };
                match Reachable::new(given, id, page.get()) {
                    Ok(machine) => Ok(Started { machine: Machine::Reachable(machine), drawn: None, welcome: false }),
                    Err(_) => Err(unexpected),
                }
            }
            Plan::WelcomeRepository { installation, account, login, .. } => {
                match Reachable::welcome(given, installation, account, login) {
                    Ok(machine) => Ok(Started { machine: Machine::Reachable(machine), drawn: None, welcome: true }),
                    Err(_) => Err(unexpected),
                }
            }
            Plan::Check { .. }
            | Plan::TakeOver { .. }
            | Plan::Adopt { .. }
            | Plan::Create { .. }
            | Plan::Copy { .. } => Err(unexpected),
        }
    }

    fn draw_state(&mut self, given: &Given, purpose: Purpose, now: Time, subject: &[u8]) -> Result<Box<[u8]>, Failure> {
        let mut random = [0_u8; 16];
        self.fill(&mut random);
        self.states.issue(given.forge, purpose, &random, now, given.limits.state_life, subject)
    }

    fn answer(
        &mut self,
        env: &Env<host::Limits>,
        domain: &mut fake::Domain,
        token: Token,
        answer: Answer,
        up: &mut Queue<Event>,
    ) {
        let Some(live) = self.runs.get_mut(&token) else { return };
        let Some(owner) = live.owner.take() else { return };
        let event = match answer {
            Answer::Written => plan::Event::Written,
            Answer::Read(value) => {
                let mut value = value;
                if let Owner::Read(item) = owner {
                    value = run::fitted(item, value, &live.bounds);
                    if item == item::Item::Pasted
                        && let Some(pasted) = value
                    {
                        value = Some(key::pasted(pasted));
                    }
                }
                plan::Event::Read(value)
            }
        };
        self.advance(env, domain, token, event, up);
    }

    /// Steps the run's machine until it waits for its owner or ends, answering its sends.
    fn advance(
        &mut self,
        env: &Env<host::Limits>,
        domain: &mut fake::Domain,
        token: Token,
        first: plan::Event,
        up: &mut Queue<Event>,
    ) {
        let Some(mut live) = self.runs.remove(&token) else { return };
        let mut event = first;
        loop {
            let mut out = Queue::uncapped();
            live.machine.step(event, &mut out);
            let Some(need) = out.pop() else {
                break;
            };
            match need {
                Planned::Read(item) => {
                    live.owner = Some(Owner::Read(item));
                    up.push(Event::Need { run: token, need: host::Need::Read(item) });
                    self.keep(token, live);
                    return;
                }
                Planned::Write { item, bytes } => {
                    live.owner = Some(Owner::Write);
                    up.push(Event::Need { run: token, need: host::Need::Write { item, bytes } });
                    self.keep(token, live);
                    return;
                }
                Planned::Send { request, auth } => {
                    let reply = match request {
                        skein_forge_setup::call::Call::GitHub(request) => {
                            let mut peer = Peer { domain, codes: &mut self.codes, now: env.now, wall: env.wall };
                            peer.answer(request, &auth, live.welcome)
                        }
                        skein_forge_setup::call::Call::Forgejo(request) => {
                            let domain_env = env.with(self.config.clone());
                            replies::forgejo(domain, &domain_env, &mut self.rng, &request, &auth)
                        }
                    };
                    event = plan::Event::Reply(reply);
                }
                Planned::Draw(count) => {
                    let mut drawn = bytes::zeroed(skein_lib::usize_of(count));
                    self.fill(&mut drawn);
                    event = plan::Event::Drawn(Secret::new(drawn));
                }
                Planned::Done(outcome) => {
                    up.push(Event::Done { run: token, outcome });
                    return;
                }
                Planned::Stop(failure) => {
                    if let Some((purpose, state)) = live.drawn.take() {
                        let _taken = self.states.take(live.forge, purpose, &state, env.now);
                    }
                    up.push(Event::Stop { run: token, failure });
                    return;
                }
            }
        }
        self.keep(token, live);
    }

    fn keep(&mut self, token: Token, live: Run) {
        let _previous = self.runs.insert(token, live).expect("the run's own slot");
    }
}

fn forgejo_of(forge: Option<&Forge>) -> Option<&skein_forge_setup::given::Given> {
    match forge {
        Some(forge) => forge.forgejo(),
        None => None,
    }
}

fn plan_forge(plan: &Plan) -> u16 {
    match plan {
        Plan::Reconcile { forge, .. }
        | Plan::Check { forge }
        | Plan::TakeOver { forge, .. }
        | Plan::Adopt { forge, .. }
        | Plan::Create { forge, .. }
        | Plan::Copy { forge, .. }
        | Plan::Reachable { forge, .. }
        | Plan::WelcomeRepository { forge, .. }
        | Plan::Manifest { forge, .. }
        | Plan::Convert { forge, .. }
        | Plan::Paste { forge, .. }
        | Plan::Install { forge }
        | Plan::Accept { forge, .. } => *forge,
    }
}

/// Whether a GitHub forge plays the plan.
fn supported(plan: &Plan) -> bool {
    match plan {
        Plan::Check { .. } | Plan::TakeOver { .. } | Plan::Adopt { .. } | Plan::Create { .. } | Plan::Copy { .. } => {
            false
        }
        Plan::Manifest { .. }
        | Plan::Convert { .. }
        | Plan::Paste { .. }
        | Plan::Install { .. }
        | Plan::Accept { .. }
        | Plan::Reconcile { .. }
        | Plan::Reachable { .. }
        | Plan::WelcomeRepository { .. } => true,
    }
}

fn hex_text(random: &[u8; 16]) -> Box<[u8]> {
    let mut text = [0_u8; 32];
    for ([high, low], byte) in text.as_chunks_mut::<2>().0.iter_mut().zip(random) {
        *high = bytes::hex_digit(byte.wrapping_shr(4));
        *low = bytes::hex_digit(*byte);
    }
    text.into()
}
