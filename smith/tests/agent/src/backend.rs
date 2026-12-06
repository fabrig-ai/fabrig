//! Provider faces driven by the agent world's single loop (smith/docs/design/domain/run.md, section 12).
use crate::{Settings, translate};
use skein_fake_llm_domain as provider;
use skein_lib::{ReplyTo, Time, Token, Wall};
use skein_world::domain::{Ledger, Stage};
use smith_domain::{Event, Request, llm, run, tools};

/// A provider face under the shared agent loop (skein/docs/foundation/testing-strategy.md, section 2).
/// Implementations own lower progression and return only boundary observations.
pub trait Backend: core::fmt::Debug {
    /// Whether this fixture's credential can be renewed by its host.
    fn renewable(&self) -> bool {
        true
    }
    /// The event stream's logical name for a completion across its attempts.
    fn name_call(&mut self, _owner: Token, _name: &str) {}
    /// Retain the host's result rules, used only after the root admits its Start.
    fn contract(&mut self, _outcome: run::outcome::OutcomeSpec, _deliver: Option<run::outcome::ChangeSpec>) {}
    /// Admit the root's complete request without reconstructing its contract.
    fn start(&mut self, request: Request, now: Time, wall: skein_lib::Wall) -> Vec<provider::api::Query>;
    /// Advance lower work once under the world's clocks.
    fn advance(&mut self, now: Time, wall: skein_lib::Wall, finished: bool) -> Progress;
    /// Return true when the backend owes the cancellation terminal itself.
    fn cancel(&mut self, owner: Token, now: Time, wall: skein_lib::Wall) -> bool;
    /// Whether another round can make progress without advancing time.
    fn has_events(&self) -> bool;
    /// Whether all provider calls and physical resources have settled.
    fn is_settled(&self) -> bool;
    /// The next lower deadline.
    fn next_deadline(&self) -> Option<Time>;
    /// Verify all lower callback rights have been consumed.
    fn assert_settled(&self);
}

/// Boundary observations from one lower progression round.
#[derive(Debug, Default)]
pub struct Progress {
    /// Queries independently seen by the fake provider.
    pub queries: Vec<provider::api::Query>,
    /// One terminal per admitted completion owner.
    pub terminals: Vec<(Token, Event)>,
    /// More lower work is ready under the same clocks.
    pub immediate: bool,
    /// Typed neighbour replies traverse the fixture network schedule.
    pub delay_terminals: bool,
}

type Call = (tools::Grants, Box<[llm::Served]>, llm::Asker, Option<u32>);

/// The domain-only scripted provider, with finite failure injection.
#[derive(Debug)]
pub struct Typed {
    pub(crate) provider: provider::Domain,
    translation: smith_protocol_llm::Limits,
    finish: Finish,
    failure_bytes: u32,
    stage: Stage<provider::Config, provider::Event, provider::Request>,
    pub(crate) failure: Option<(llm::Failure, llm::Evidence)>,
    pub(crate) failure_report: llm::Report,
    pub(crate) failure_count: Option<u32>,
    calls: Ledger<Token, Call>,
    faults: Vec<(Time, Token, u32, provider::api::Error)>,
}

#[derive(Debug)]
enum Finish {
    Fixture,
    Contract(Option<run::outcome::OutcomeSpec>),
}

impl Typed {
    /// A caller's scripted provider with the hosted finish form and the shared typed lower boundary.
    #[must_use]
    pub fn with_domain(settings: &Settings, provider: provider::Domain) -> Self {
        let mut backend = Self::scripted(settings, Box::new([]));
        backend.provider = provider;
        backend.finish = Finish::Contract(None);
        backend
    }

    /// The fake provider's fault entrances for a composed backend.
    pub fn provider_mut(&mut self) -> &mut provider::Domain {
        &mut self.provider
    }

    /// Drain raw failures reported by the fake, before the client translation.
    pub fn take_faults(&mut self) -> Vec<(Time, Token, u32, provider::api::Error)> {
        core::mem::take(&mut self.faults)
    }

    fn completion(
        &self,
        answer: provider::api::Answer,
        grants: tools::Grants,
        served: &[llm::Served],
        asker: llm::Asker,
    ) -> llm::Completion {
        translate::completion_with(answer, |name, arguments| {
            // Owned file calls use the caller's receiving bounds; served
            // calls retain the typed host fixture's contract decoder.
            if name == b"finish"
                && served.contains(&llm::Served::Finish)
                && let Finish::Contract(contract) = &self.finish
            {
                smith_protocol_llm::decode_finish_call(
                    arguments,
                    contract.as_ref().expect("host outcome spec"),
                    &self.translation,
                )
            } else if matches!(name, b"read" | b"list" | b"search" | b"write" | b"edit" | b"remove") {
                smith_protocol_llm::decode(name, arguments, grants, served, asker, &self.translation)
            } else {
                translate::decode(name, arguments, grants, served, asker)
            }
        })
    }

    /// Build the typed provider with caller-supplied scripts and the usual boundaries.
    #[must_use]
    pub fn scripted(settings: &Settings, scripts: Box<[provider::api::Script]>) -> Self {
        Self::scripted_with_menu(
            settings,
            scripts,
            smith_session_world::provider::menu(),
            provider::api::Seeds::One(settings.seed ^ 0x25),
        )
    }

    /// Build a typed provider with a world's own menu and draw streams.
    #[must_use]
    pub fn scripted_with_menu(
        settings: &Settings,
        scripts: Box<[provider::api::Script]>,
        menu: provider::api::Menu,
        seeds: provider::api::Seeds,
    ) -> Self {
        let mut client = skein_llm_kit::limits();
        client.input = u32::try_from(settings.limits.session.answer_bytes).expect("domain call input fits u32");
        let stated = smith_protocol_llm::Stated::from_tools(&settings.limits.session.tools, client.input)
            .expect("domain tool declarations fit");
        Self {
            translation: smith_protocol_llm_fixtures::small(client, stated),
            finish: Finish::Fixture,
            failure_bytes: settings.limits.session.failure_bytes,
            provider: provider::Domain::drawn(
                &settings.provider,
                seeds,
                provider::api::Scripts { cued: scripts, asked: Box::new([]), otherwise: Box::new([]) },
                menu,
                provider::api::Rules { cued: Box::new([]), asked: Box::new([]) },
                provider::api::Capture::none(),
            )
            .expect("caller scripts obey provider admission"),
            stage: Stage::uncapped(settings.provider),
            failure: None,
            failure_report: llm::Report::none(),
            failure_count: None,
            calls: Ledger::new("fake provider call"),
            faults: Vec::new(),
        }
    }

    pub(crate) fn new(settings: &Settings) -> Self {
        Self::scripted(settings, crate::script::all())
    }
}
impl Backend for Typed {
    fn contract(&mut self, outcome: run::outcome::OutcomeSpec, _deliver: Option<run::outcome::ChangeSpec>) {
        if let Finish::Contract(contract) = &mut self.finish {
            *contract = Some(outcome);
        }
    }

    fn start(&mut self, request: Request, now: Time, wall: Wall) -> Vec<provider::api::Query> {
        let Request::Lower(smith_domain::Lower::Complete { owner, prompt, grant, .. }) = request else {
            panic!("backend accepts Complete")
        };
        self.stage.tick(now);
        self.stage.env.wall = wall;
        self.calls.open(owner, (prompt.tools, prompt.served.clone(), prompt.asker, grant.map(|name| name.account)));
        let mut query = translate::query(prompt);
        query.credential = grant.map(|name| name.account);
        self.stage.push(provider::Event::Call { reply_to: ReplyTo::new(owner), call: owner, query: query.clone() });
        vec![query]
    }

    fn advance(&mut self, now: Time, wall: Wall, _finished: bool) -> Progress {
        self.stage.tick(now);
        self.stage.env.wall = wall;
        while let Some(event) = self.stage.next_event() {
            if matches!(&event, provider::Event::Call { .. })
                && let Some(remaining) = self.failure_count.as_mut()
            {
                self.stage.env.limits.overloaded = if *remaining > 0 { 1000 } else { 0 };
                *remaining = remaining.saturating_sub(1);
            }
            provider::step(&mut self.provider, &self.stage.env, event, &mut self.stage.out);
        }
        while self.provider.is_due(now) {
            provider::fire(&mut self.provider, &self.stage.env, &mut self.stage.out);
        }
        let mut progress = Progress { delay_terminals: true, ..Progress::default() };
        while let Some(request) = self.stage.out.pop() {
            let provider::Request::Reply { to, result } = request else { panic!("typed provider returns a terminal") };
            let owner = to.into_token();
            let (grants, served, asker, credential) = self.calls.end(owner);
            let event = match result {
                Ok(answer) => Event::Below(smith_domain::Below::Completed {
                    owner,
                    completion: self.completion(answer, grants, &served, asker),
                }),
                Err(error) => {
                    if let Some(credential) = credential {
                        self.faults.push((now, owner, credential, error.error));
                    }
                    // Domain-face strikes stand for the OpenAI response column
                    // (skein/docs/design/testing/fakes/llm.md, 2.7).
                    let status = match &error.error {
                        provider::api::Error::SignedOut => Some(401),
                        provider::api::Error::Spent | provider::api::Error::Window { .. } => Some(429),
                        provider::api::Error::Unserved => Some(404),
                        _ => None,
                    };
                    let evidence = status
                        .map_or(llm::Evidence::Unknown, |status| llm::Evidence::Response { status: Some(status) });
                    let (failure, evidence) = self.failure.unwrap_or((translate::failure(error.error), evidence));
                    Event::Below(smith_domain::Below::Failed {
                        owner,
                        failure,
                        evidence,
                        detail: if matches!(self.finish, Finish::Contract(_)) {
                            skein_lib::bytes::utf8_prefix(
                                &error.message,
                                usize::try_from(self.failure_bytes).expect("failure cap fits"),
                            )
                            .into()
                        } else {
                            Box::default()
                        },
                        report: self.failure_report.clone(),
                    })
                }
            };
            progress.terminals.push((owner, event));
        }
        self.provider.reclaim();
        progress
    }
    fn cancel(&mut self, _owner: Token, _now: Time, _wall: Wall) -> bool {
        false
    }
    fn has_events(&self) -> bool {
        self.stage.has_events()
    }
    fn is_settled(&self) -> bool {
        self.provider.calls() == 0
    }
    fn next_deadline(&self) -> Option<Time> {
        self.provider.next_deadline()
    }
    fn assert_settled(&self) {
        self.calls.assert_settled();
    }
}
