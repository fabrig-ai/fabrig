//! A core-admitted keyed adoption and its retained terminal (domain/forge/adoption.md).
use crate::domain::{child, emit};
use crate::{
    Adopted, AdoptedRepository, Adoption, AdoptionRefusal, ApplicationOutcome, Domain, Key, Kinds, Limits, Protection,
    Repository, Request, Role, Stored, reason,
};
use alloc::boxed::Box;
use core::num::NonZeroU64;
use jig_domain_core_vocabulary::people;
use skein_forge::api;
use skein_lib::{Decimal, Duration, Env, List, Map, Queue, Token, Wall, bytes};

/// The description retained for a way's creation before jig supplies the task number.
#[derive(Hash, Debug)]
pub struct WorkDescription {
    pub way: Box<[u8]>,
    pub source: Box<[u8]>,
    pub ignored: Box<[Box<[u8]>]>,
    pub lands_first: bool,
}

/// A delegate accept's pinned inputs (temper/docs/design/domain/copies/offers.md, 3.2).
#[derive(Clone, Copy, Hash, Debug)]
pub struct DelegateOpening {
    pub holder: u64,
    pub offer: u32,
    pub after: Option<u64>,
    pub documents: Option<api::Commit>,
}

/// Where an admitted multi-act accept is working; the plan is held until its first act commits.
#[derive(Hash, Debug)]
pub struct MilestoneOpening {
    pub holder: u64,
    pub offer: u32,
    pub plan: Option<Box<crate::MilestoneStart>>,
    pub landing: Option<Box<crate::HandedOffer>>,
    pub work: Option<MilestoneWork>,
}

/// The fresh delegate's document input until its creation answers in this decision.
#[derive(Hash, Debug)]
pub enum MilestoneWork {
    Gathering { documents: Option<api::Commit> },
    Delegate { documents: Option<api::Commit> },
}

#[derive(Hash, Debug)]
pub(crate) enum Opening {
    Change,
    Ways { repository: api::Repository, files: [u8; 32] },
    Offer(Box<crate::HandedOffer>),
    Delegate(DelegateOpening),
    Milestone(MilestoneOpening),
    Work(WorkDescription),
}

#[derive(Hash, Debug)]
pub(crate) struct Pending {
    pub(crate) token: Token,
    pub(crate) retention: Duration,
    pub(crate) observed: Option<ApplicationOutcome>,
    pub(crate) opening: Option<Opening>,
}

#[derive(Hash, Debug)]
pub(crate) struct State {
    pending: Map<Token, Pending>,
    pub(crate) kept: Map<Token, (Wall, Kept)>,
}

/// A refused pending batch, with faults in the order the read gives them.
#[derive(Hash, Debug)]
pub struct WaysRefusal {
    pub faults: Box<[Box<[u8]>]>,
    pub past: u32,
}

#[derive(Hash, Debug)]
pub(crate) enum Kept {
    Stored(ApplicationOutcome),
    WaysRefused { faults: Box<[Box<[u8]>]>, past: u32 },
}

impl Kept {
    pub(crate) fn adopted_repository(&self) -> Option<api::Repository> {
        match self {
            Self::Stored(ApplicationOutcome::Adopted(row)) => Some(row.repository),
            Self::Stored(
                ApplicationOutcome::Follow(_)
                | ApplicationOutcome::CoreRefused(_)
                | ApplicationOutcome::ForgeRefused(_)
                | ApplicationOutcome::MakeKept
                | ApplicationOutcome::MakeRefused(_)
                | ApplicationOutcome::Opened { .. }
                | ApplicationOutcome::WaysPushed(_)
                | ApplicationOutcome::WaysWriting(_)
                | ApplicationOutcome::WaysWriteFailed(_)
                | ApplicationOutcome::OpenRefused(_)
                | ApplicationOutcome::Work(_)
                | ApplicationOutcome::File(_)
                | ApplicationOutcome::OfferLanding { .. }
                | ApplicationOutcome::LandRefused { .. }
                | ApplicationOutcome::OfferStarted { .. },
            )
            | Self::WaysRefused { .. } => None,
        }
    }
}

impl State {
    pub(crate) fn restore(
        &mut self,
        token: u64,
        until: Wall,
        outcome: ApplicationOutcome,
    ) -> Result<(), crate::RestoreFit> {
        let held = self.kept.len();
        let limit = self.kept.capacity();
        match self.kept.insert(Token::new(token), (until, Kept::Stored(outcome))) {
            Ok(_) => Ok(()),
            Err(_) => Err(crate::RestoreFit {
                family: Some(crate::RecordKind::Application),
                set: crate::RestoreSet::Rows(crate::RecordKind::Application),
                held: u64::from(held),
                additional: 1,
                limit: u64::from(limit),
            }),
        }
    }
    pub(crate) fn new(limits: &Limits) -> Self {
        Self { pending: Map::with_capacity(limits.adoptions), kept: Map::with_capacity(limits.applications) }
    }
}

impl Domain {
    /// Retain an opening's refusal, or correlate its synchronous creation part
    /// (temper/docs/design/domain/forge/change/opened.md, 3).
    pub fn opening(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        token: Token,
        retention: Duration,
        outcome: Option<ApplicationOutcome>,
        out: &mut Queue<Request>,
    ) -> bool {
        if outcome.is_none() && self.application.pending.len() >= env.limits.adoptions {
            again(request, people::Again::Busy, out);
            return false;
        }
        if !room(self, env, request, out) {
            return false;
        }
        let pending = Pending { token, retention, observed: None, opening: Some(Opening::Change) };
        if let Some(outcome) = outcome {
            finish(self, env, request, pending, outcome, out);
            return false;
        }
        self.application.pending.insert(request, pending).expect("reserved opening flight");
        true
    }

    /// Admit the mechanical procedure as the party, retaining the application key
    /// alongside that creation. The procedure, not the creation, answers Save.
    pub fn ways_opening(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        token: Token,
        retention: Duration,
        (repository, files): (api::Repository, [u8; 32]),
        out: &mut Queue<Request>,
    ) -> bool {
        if !self.opening(env, request, token, retention, None, out) {
            return false;
        }
        self.application.pending.get_mut(&request).expect("reserved Save").opening =
            Some(Opening::Ways { repository, files });
        true
    }

    #[must_use]
    pub fn ways_write(&self, task: u64) -> Option<(Token, &crate::WaysWriting)> {
        for (token, (_, kept)) in &self.application.kept {
            if let Kept::Stored(ApplicationOutcome::WaysWriting(row)) = kept
                && row.task == task
            {
                return Some((*token, row));
            }
        }
        None
    }

    #[must_use]
    pub fn ways_job(&self, job: u64) -> Option<(Token, &crate::WaysWriting)> {
        for (token, (_, kept)) in &self.application.kept {
            if let Kept::Stored(ApplicationOutcome::WaysWriting(row)) = kept
                && let Some(target) = &row.target
                && target.job == Some(job)
            {
                return Some((*token, row));
            }
        }
        None
    }

    /// Task numbers order the admitted Saves across projects sharing a provider repository.
    #[must_use]
    pub fn first_ways_write(&self, repository: api::Repository) -> Option<u64> {
        let mut first: Option<u64> = None;
        for (_, (_, kept)) in &self.application.kept {
            if let Kept::Stored(ApplicationOutcome::WaysWriting(row)) = kept
                && row.repository == repository
                && row.problem.is_none()
                && match first {
                    Some(task) => row.task < task,
                    None => true,
                }
            {
                first = Some(row.task);
            }
        }
        first
    }

    pub fn save_ways_write(&mut self, token: Token, outcome: ApplicationOutcome) -> Option<Stored> {
        let (until, kept) = self.application.kept.get_mut(&token)?;
        let Kept::Stored(ApplicationOutcome::WaysWriting(_)) = kept else { return None };
        let row = Stored::Application { token: token.raw(), until: *until, outcome: outcome.clone() };
        *kept = Kept::Stored(outcome);
        Some(row)
    }

    /// Keep a refusal without a store row (temper/docs/design/domain/forge/change/written.md, 2).
    pub fn refuse_ways(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        token: Token,
        retention: Duration,
        refusal: WaysRefusal,
        out: &mut Queue<Request>,
    ) {
        if room(self, env, request, out) {
            let until = Wall::from_nanos(env.wall.as_nanos().saturating_add(retention.as_nanos()));
            let WaysRefusal { faults, past } = refusal;
            self.application
                .kept
                .insert(token, (until, Kept::WaysRefused { faults, past }))
                .expect("reserved application outcome");
            out.push(Request::ApplicationDone { request, token });
        }
    }

    /// Keep the accepted offer across the synchronous creation part.
    pub fn offer_opening(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        token: Token,
        retention: Duration,
        offer: crate::HandedOffer,
        out: &mut Queue<Request>,
    ) -> bool {
        if !self.opening(env, request, token, retention, None, out) {
            return false;
        }
        self.application.pending.get_mut(&request).expect("reserved creation").opening =
            Some(Opening::Offer(Box::new(offer)));
        true
    }

    /// Accept a repair without creating a second change or reserving a second budget.
    #[expect(clippy::too_many_arguments, reason = "one keyed answer contains the selected offer and live change")]
    pub fn repair_opening(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        token: Token,
        retention: Duration,
        offer: &crate::HandedOffer,
        task: u64,
        out: &mut Queue<Request>,
    ) {
        if !self.opening(env, request, token, retention, None, out) {
            return;
        }
        let outcome = match super::domain::copy_repair::validate(self, offer, task) {
            Ok(update) => {
                super::domain::copy_repair::accept(self, env, task, update, out);
                ApplicationOutcome::OfferLanding { task }
            }
            Err(reason) => ApplicationOutcome::LandRefused { task: offer.holder, offer: offer.offer.number, reason },
        };
        let pending = self.application.pending.remove(&request).expect("reserved repair answer");
        finish_offer(self, env, request, pending, outcome, Some((offer.holder, offer.offer.number)), out);
    }

    /// Commit the preliminary update before starting the dependent work.
    pub fn preliminary_update(
        &mut self,
        env: &Env<Limits>,
        offer: &crate::HandedOffer,
        task: u64,
        out: &mut Queue<Request>,
    ) -> Result<(), crate::LandRefusal> {
        let update = super::domain::copy_repair::validate(self, offer, task)?;
        super::domain::copy_repair::accept(self, env, task, update, out);
        Ok(())
    }

    pub fn link_preliminary(&mut self, offer: &crate::HandedOffer, task: u64, wall: Wall, out: &mut Queue<Request>) {
        super::domain::copy_branch::link(self, offer, task, wall, out);
    }

    /// Retain the refusal and tell the chat without replacing its standing offer.
    #[expect(clippy::too_many_arguments, reason = "the keyed application envelope accompanies the refusal")]
    pub fn refuse_missing_goal_budget(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        token: Token,
        retention: Duration,
        call: crate::AcceptOffer,
        words: Box<[u8]>,
        out: &mut Queue<Request>,
    ) {
        if !room(self, env, request, out) {
            return;
        }
        let notice =
            bytes::concat(&[b"Accept of offer ", Decimal::of(u64::from(call.offer)).as_bytes(), b" refused: ", &words]);
        super::domain::copy_repair::news(self, call.task, crate::Class::Kept, &notice, out);
        let pending = Pending { token, retention, observed: None, opening: None };
        let reason = crate::LandRefusal::Words { words };
        let outcome = ApplicationOutcome::LandRefused { task: call.task, offer: call.offer, reason };
        finish(self, env, request, pending, outcome, out);
    }

    /// Retain the refusal and (if possible) replace the standing offer in the same decision.
    #[expect(clippy::too_many_arguments, reason = "the keyed application envelope accompanies the refusal")]
    pub fn refuse_stale_offer(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        token: Token,
        retention: Duration,
        call: crate::AcceptOffer,
        mut reason: crate::LandRefusal,
        replacement: Option<crate::OfferExit>,
        out: &mut Queue<Request>,
    ) {
        if !room(self, env, request, out) {
            return;
        }
        let again = match replacement {
            Some(exit) => super::domain::copy_branch::reoffer(self, call.task, call.offer, exit, env.wall, out),
            None => None,
        };
        let number = Decimal::of(u64::from(call.offer));
        let words = match &mut reason {
            crate::LandRefusal::WayNotExit { way, again: kept, .. } => {
                *kept = again;
                bytes::concat(&[
                    b"Accept of offer ",
                    number.as_bytes(),
                    b" refused: way `",
                    way,
                    b"` is no longer an exit",
                ])
            }
            crate::LandRefusal::RecipeChanged { way, offered_revision, current_revision, again: kept } => {
                *kept = again;
                bytes::concat(&[
                    b"Accept of offer ",
                    number.as_bytes(),
                    b" refused: way `",
                    way,
                    b"` changed at revision ",
                    Decimal::of(*current_revision).as_bytes(),
                    b" since revision ",
                    Decimal::of(*offered_revision).as_bytes(),
                ])
            }
            crate::LandRefusal::NoCopy
            | crate::LandRefusal::Ended
            | crate::LandRefusal::NotRequester { .. }
            | crate::LandRefusal::NoOffer
            | crate::LandRefusal::Superseded { .. }
            | crate::LandRefusal::Retired
            | crate::LandRefusal::Landing { .. }
            | crate::LandRefusal::Landed
            | crate::LandRefusal::NotLanded
            | crate::LandRefusal::Started { .. }
            | crate::LandRefusal::Busy { .. }
            | crate::LandRefusal::HeadMoved { .. }
            | crate::LandRefusal::Words { .. }
            | crate::LandRefusal::DelegateNotAccepted => {
                unreachable!("only a stale exit can be offered again")
            }
        };
        let words = match again {
            Some(number) => bytes::concat(&[
                &words,
                b"; offer ",
                Decimal::of(u64::from(number)).as_bytes(),
                b" stands for the same commit",
            ]),
            None => words,
        };
        super::domain::copy_repair::news(self, call.task, crate::Class::Kept, &words, out);
        let pending = Pending { token, retention, observed: None, opening: None };
        let outcome = ApplicationOutcome::LandRefused { task: call.task, offer: call.offer, reason };
        finish(self, env, request, pending, outcome, out);
    }

    #[must_use]
    pub fn opening_offer(&self, request: Token) -> Option<&crate::HandedOffer> {
        match self.application.pending.get(&request)?.opening.as_ref()? {
            Opening::Offer(offer) => Some(offer),
            Opening::Milestone(start) => start.landing.as_deref(),
            Opening::Change | Opening::Ways { .. } | Opening::Delegate(_) | Opening::Work(_) => None,
        }
    }

    pub fn delegate_opening(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        token: Token,
        retention: Duration,
        start: DelegateOpening,
        out: &mut Queue<Request>,
    ) -> bool {
        if !self.opening(env, request, token, retention, None, out) {
            return false;
        }
        self.application.pending.get_mut(&request).expect("reserved creation").opening = Some(Opening::Delegate(start));
        true
    }

    #[must_use]
    pub fn opening_delegate(&self, request: Token) -> Option<DelegateOpening> {
        match self.application.pending.get(&request)?.opening.as_ref()? {
            Opening::Delegate(start) => Some(*start),
            Opening::Change | Opening::Ways { .. } | Opening::Offer(_) | Opening::Milestone(_) | Opening::Work(_) => {
                None
            }
        }
    }

    pub fn milestone_opening(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        token: Token,
        retention: Duration,
        start: MilestoneOpening,
        out: &mut Queue<Request>,
    ) -> bool {
        if !self.opening(env, request, token, retention, None, out) {
            return false;
        }
        self.application.pending.get_mut(&request).expect("reserved accept").opening = Some(Opening::Milestone(start));
        true
    }

    pub fn opening_milestone(&mut self, request: Token) -> Option<&mut MilestoneOpening> {
        match self.application.pending.get_mut(&request)?.opening.as_mut()? {
            Opening::Milestone(start) => Some(start),
            Opening::Change | Opening::Ways { .. } | Opening::Offer(_) | Opening::Delegate(_) | Opening::Work(_) => {
                None
            }
        }
    }

    pub fn milestone_answered(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        outcome: Result<((u64, u32), ApplicationOutcome), people::Again>,
        out: &mut Queue<Request>,
    ) {
        let pending = self.application.pending.remove(&request).expect("reserved accept");
        match outcome {
            Ok((offer, answer)) => finish_offer(self, env, request, pending, answer, Some(offer), out),
            Err(why) => again(request, why, out),
        }
    }

    /// Reserve the retained answer before sending a way's creation part to jig.
    pub fn work_creation(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        token: Token,
        retention: Duration,
        description: WorkDescription,
        out: &mut Queue<Request>,
    ) -> bool {
        if !self.opening(env, request, token, retention, None, out) {
            return false;
        }
        self.application.pending.get_mut(&request).expect("reserved creation").opening =
            Some(Opening::Work(description));
        true
    }

    /// Finish a reserved move when jig has judged its replacement.
    pub fn work_moved(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        outcome: crate::WorkOutcome,
        out: &mut Queue<Request>,
    ) {
        let pending = self.application.pending.remove(&request).expect("reserved move");
        finish(self, env, request, pending, ApplicationOutcome::Work(outcome), out);
    }

    /// The repository located for this core-admitted application.
    #[must_use]
    pub fn applying(&self, request: Token) -> Option<api::Repository> {
        let pending = self.adoptions.get(&request)?;
        if pending.repository.repository == 0 { None } else { Some(pending.repository) }
    }

    /// The forge's outcome under the people child's token, while retained.
    #[must_use]
    pub fn application_outcome(&self, token: Token) -> Option<&ApplicationOutcome> {
        match self.application.kept.get(&token) {
            Some((_, Kept::Stored(outcome))) => Some(outcome),
            Some((_, Kept::WaysRefused { .. })) | None => None,
        }
    }
}

const FIRST_PREFIX: &[u8] = b"temper/";

pub(crate) fn start_first(
    d: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    token: Token,
    retention: Duration,
    first: crate::AdoptFirst,
    out: &mut Queue<Request>,
) {
    let landing = match first.source {
        crate::FirstSource::Made => b"main".as_slice().into(),
        crate::FirstSource::Selected { .. } => Box::default(),
    };
    start(
        d,
        env,
        request,
        token,
        retention,
        Adoption {
            project: first.project,
            home: true,
            forge: first.forge,
            host: first.host,
            owner: first.owner,
            name: first.name,
            prefix: FIRST_PREFIX.into(),
            role: Role::Owned,
            landing,
            ci: true,
            checks: Box::default(),
        },
        Some(first.source),
        out,
    );
}

/// The setup row supplies the ID to match at both admin access and bot locate.
fn first_made(d: &Domain, adoption: &Adoption) -> Option<NonZeroU64> {
    let forge = adoption.forge;
    let config = d.configured.get(&forge)?;
    let made = d.first.get(&forge)?;
    if config.kind != crate::Kind::Forgejo
        || config.mode == crate::Mode::Fake
        || d.forge_ended(forge)
        || made.org != adoption.owner
        || made.repository != adoption.name
        || made.playground
    {
        return None;
    }
    let crate::Connection::Connected { .. } = d.connection(forge) else { return None };
    let crate::FirstState::Made { id } = made.state else { return None };
    NonZeroU64::new(id)
}

fn first_refusal(
    d: &Domain,
    adoption: &Adoption,
    source: crate::FirstSource,
    expected: NonZeroU64,
) -> Option<AdoptionRefusal> {
    let current = match source {
        crate::FirstSource::Made => first_made(d, adoption) == Some(expected),
        crate::FirstSource::Selected { installation, .. } => {
            if let Some((_, login)) = crate::connect::welcome_account(d, adoption.forge, installation) {
                login.eq_ignore_ascii_case(&adoption.owner)
            } else {
                false
            }
        }
    };
    if !current {
        return Some(AdoptionRefusal::NotFound);
    }
    for (provider, held) in &d.repositories {
        if held.project == adoption.project || held.contexts.contains(&adoption.project) {
            return Some(AdoptionRefusal::HomeHeld);
        }
        if provider.forge == adoption.forge && u64::from(provider.repository) == expected.get() {
            return Some(AdoptionRefusal::AnotherProject);
        }
    }
    None
}

#[expect(clippy::too_many_arguments, reason = "first-home source stays beside the core-admitted keyed adoption")]
pub(crate) fn start(
    d: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    token: Token,
    retention: Duration,
    adoption: Adoption,
    first: Option<crate::FirstSource>,
    out: &mut Queue<Request>,
) {
    if d.application.pending.len() >= env.limits.adoptions || d.adoptions.len() >= env.limits.adoptions {
        return again(request, people::Again::Busy, out);
    }
    if !room(d, env, request, out) {
        return;
    }
    let pending = Pending { token, retention, observed: None, opening: None };
    if !d.identities.contains_key(&adoption.forge) && !d.writers.contains_key(&adoption.forge) {
        return finish(d, env, request, pending, ApplicationOutcome::ForgeRefused(AdoptionRefusal::NoSuchForge), out);
    }
    let connected = match d.connection(adoption.forge) {
        crate::Connection::Connected { .. } => true,
        crate::Connection::NotSetUp
        | crate::Connection::SettingUp { .. }
        | crate::Connection::SetUpFailed { .. }
        | crate::Connection::Connecting
        | crate::Connection::Stopped { .. } => false,
        // Direct domain worlds may supply writers; the service configures none.
        crate::Connection::NotConnected => d.writers.contains_key(&adoption.forge),
    };
    if d.forge_ended(adoption.forge) || !connected {
        return finish(
            d,
            env,
            request,
            pending,
            ApplicationOutcome::ForgeRefused(reason(api::Error::NotConnected)),
            out,
        );
    }
    if invalid_fields(&adoption, &env.limits, default_landing(first)) {
        return finish(d, env, request, pending, ApplicationOutcome::ForgeRefused(AdoptionRefusal::TooLarge), out);
    }
    let expected = match first {
        None => None,
        Some(source) => {
            let id = match source {
                crate::FirstSource::Made => first_made(d, &adoption),
                crate::FirstSource::Selected { repository, .. } => NonZeroU64::new(repository),
            };
            let Some(id) = id else {
                return finish(
                    d,
                    env,
                    request,
                    pending,
                    ApplicationOutcome::ForgeRefused(AdoptionRefusal::NotFound),
                    out,
                );
            };
            if let Some(why) = first_refusal(d, &adoption, source, id) {
                return finish(d, env, request, pending, ApplicationOutcome::ForgeRefused(why), out);
            }
            for (_, flight) in &d.adoptions {
                if flight.request.project == adoption.project
                    || (flight.repository.forge == adoption.forge
                        && (u64::from(flight.repository.repository) == id.get() || flight.expected == Some(id)))
                {
                    return again(request, people::Again::Busy, out);
                }
            }
            Some(id)
        }
    };
    assert!(d.application.pending.insert(request, pending).is_ok(), "reserved application flight");
    let repository = api::Repository { forge: adoption.forge, repository: 0 };
    let access = match d.configured.get(&adoption.forge) {
        Some(config) => match config.kind {
            crate::Kind::Forgejo => match config.mode {
                crate::Mode::Managed | crate::Mode::Owned => true,
                crate::Mode::Connected | crate::Mode::Fake => false,
            },
            crate::Kind::GitHub => false,
        },
        None => false,
    };
    let owner = adoption.owner.clone();
    let name = adoption.name.clone();
    let pending = PendingAdoption {
        request: adoption,
        repository,
        stage: if access { AdoptionStage::Access } else { AdoptionStage::Locate },
        expected,
        first,
        permission: None,
        settings: None,
        protection: Protection::Unknown,
        collaborators: List::with_capacity(env.limits.collaborators),
    };
    assert!(d.adoptions.insert(request, pending).is_ok(), "reserved adoption flight");
    if access {
        out.push(Request::AdoptAccess { forge: repository.forge, request, owner, name, expected });
    } else {
        let read = api::Read::Locate { owner, name };
        child(d, env, skein_forge_client::Event::Read { owner: request, repository, read }, out);
    }
}

/// Access precedes the bot's first read (temper/docs/design/domain/forge/adoption.md, 6).
pub(crate) fn accessed(
    d: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    answer: Result<(), AdoptionRefusal>,
    out: &mut Queue<Request>,
) {
    let Some(pending) = d.adoptions.get_mut(&request) else { return };
    if pending.stage != AdoptionStage::Access {
        return;
    }
    match answer {
        Ok(()) => {
            pending.stage = AdoptionStage::Locate;
            let repository = pending.repository;
            let read = api::Read::Locate { owner: pending.request.owner.clone(), name: pending.request.name.clone() };
            child(d, env, skein_forge_client::Event::Read { owner: request, repository, read }, out);
        }
        Err(why) => {
            d.adoptions.remove(&request);
            locate_refused(d, env, request, why, out);
        }
    }
}

/// Record exactly what the adoption reads decided before forwarding to the core.
pub(crate) fn adopted(d: &mut Domain, out: &mut Queue<Request>, reply_to: Token, result: Result<Adopted, api::Error>) {
    if let Some(pending) = d.application.pending.get_mut(&reply_to) {
        pending.observed = Some(match &result {
            Ok(adopted) => {
                let row = &adopted.repository;
                ApplicationOutcome::Adopted(AdoptedRepository {
                    repository: row.provider,
                    owner: row.owner.clone(),
                    name: row.name.clone(),
                    landing: row.landing.clone(),
                    role: row.role,
                    home: row.home,
                    kinds: row.kinds,
                    protection: row.protection.clone(),
                })
            }
            Err(error) => ApplicationOutcome::ForgeRefused(reason(*error)),
        });
    }
    // An act has no pending party application. Its caller hears this result
    // under jig's request token and later tells MakingActed (domain/forge/adoption.md, 9).
    out.push(Request::Adopted { reply_to, result });
}

// The core's part still sees the provider-shaped refusal; the application
// retains the admission decision, which the provider's Error cannot express.
fn refused(d: &mut Domain, out: &mut Queue<Request>, request: Token, why: AdoptionRefusal) {
    adopted(d, out, request, Err(api::Error::Refused));
    if let Some(pending) = d.application.pending.get_mut(&request) {
        pending.observed = Some(ApplicationOutcome::ForgeRefused(why));
    }
}

pub(crate) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    outcome: people::Outcome,
    out: &mut Queue<Request>,
) {
    let Some(mut pending) = d.application.pending.remove(&request) else { return };
    if let Some(opening) = pending.opening.take() {
        if let people::Outcome::Created { first, .. } = outcome {
            let mut selected = None;
            let answer = match opening {
                Opening::Change => ApplicationOutcome::Opened { task: first },
                Opening::Ways { repository, files } => ApplicationOutcome::WaysWriting(Box::new(crate::WaysWriting {
                    task: first,
                    files,
                    repository,
                    base: None,
                    target: None,
                    problem: None,
                })),
                Opening::Offer(offer) => {
                    selected = Some((offer.holder, offer.offer.number));
                    if d.change(first).is_some() {
                        crate::domain::copy_branch::link(d, &offer, first, env.wall, out);
                    }
                    ApplicationOutcome::OfferLanding { task: first }
                }
                Opening::Delegate(start) => {
                    selected = Some((start.holder, start.offer));
                    crate::domain::copy_branch::started(d, start.holder, start.offer, first, out);
                    ApplicationOutcome::OfferStarted { task: first, after: start.after, goals: Box::default() }
                }
                Opening::Milestone(_) => unreachable!("the engine answers the milestone accept"),
                Opening::Work(WorkDescription { way, source, ignored, lands_first }) => {
                    let task =
                        if lands_first { first.checked_add(1).expect("the batch made both roots") } else { first };
                    ApplicationOutcome::Work(crate::WorkOutcome::Started { task, way, source, ignored })
                }
            };
            finish_offer(d, env, request, pending, answer, selected, out);
        } else if let Some(people::Refused { at: None, why: people::Why::Refusal(why) }) = outcome.refusal() {
            let answer = if let (Opening::Work(_), people::Refusal::Dependency { dependency, how }) = (&opening, why) {
                // Jig's dependency refusal words (jig/docs/design/client/domain/contract/answers.md, 1).
                let (prefix, ending): (&[u8], &[u8]) = match how {
                    people::DependencyStatus::Done => (b"T", b" is done"),
                    people::DependencyStatus::Failed => (b"dependency T", b" failed"),
                    people::DependencyStatus::Cancelled => (b"dependency T", b" was cancelled"),
                };
                let words = bytes::concat(&[prefix, Decimal::of(*dependency).as_bytes(), ending]);
                ApplicationOutcome::Work(crate::WorkOutcome::Refused { words })
            } else {
                ApplicationOutcome::CoreRefused(why.clone())
            };
            finish(d, env, request, pending, answer, out);
        } else if let people::Outcome::Again(why) = outcome {
            again(request, why, out);
        } else {
            unreachable!("a creation part ends with a creation outcome");
        }
        return;
    }
    d.adoptions.remove(&request);
    let outcome = if let Some(ApplicationOutcome::ForgeRefused(why)) = &pending.observed {
        ApplicationOutcome::ForgeRefused(*why)
    } else if let Some(people::Refused { at: None, why: people::Why::Refusal(why) }) = outcome.refusal() {
        ApplicationOutcome::CoreRefused(why.clone())
    } else if let people::Outcome::Again(why) = outcome {
        return again(request, why, out);
    } else if let people::Outcome::Adopted { .. } = outcome {
        pending.observed.take().expect("adoption reads recorded the repository")
    } else {
        unreachable!("the core's adoption part ends with an adoption outcome");
    };
    finish(d, env, request, pending, outcome, out);
}

fn finish_offer(
    d: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    pending: Pending,
    outcome: ApplicationOutcome,
    selected: Option<(u64, u32)>,
    out: &mut Queue<Request>,
) {
    let token = pending.token;
    let accepted = if let ApplicationOutcome::OfferStarted { .. } | ApplicationOutcome::OfferLanding { .. } = &outcome {
        selected
    } else {
        None
    };
    finish(d, env, request, pending, outcome, out);
    if let Some((holder, offer)) = accepted {
        out.push(Request::OfferAccepted { holder, offer, token });
    }
}

pub(crate) fn finish(
    d: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    pending: Pending,
    outcome: ApplicationOutcome,
    out: &mut Queue<Request>,
) {
    let until = Wall::from_nanos(env.wall.as_nanos().saturating_add(pending.retention.as_nanos()));
    let row = Stored::Application { token: pending.token.raw(), until, outcome: outcome.clone() };
    assert!(
        d.application.kept.insert(pending.token, (until, Kept::Stored(outcome))).is_ok(),
        "reserved application outcome"
    );
    out.push(Request::Save { record: row, release: None, read_afresh: None });
    out.push(Request::ApplicationDone { request, token: pending.token });
}

fn again(request: Token, why: people::Again, out: &mut Queue<Request>) {
    out.push(Request::ApplicationAgain { request, why });
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum AdoptionStage {
    Access,
    Locate,
    Part,
    Permission,
    Branches,
    Settings,
    Protection,
    Collaborators(u32),
}

/// One admission read chain; only rows proven from current provider facts
/// can become durable adopted repositories.
#[derive(Hash, Debug)]
pub(crate) struct PendingAdoption {
    request: Adoption,
    pub(crate) repository: api::Repository,
    stage: AdoptionStage,
    expected: Option<NonZeroU64>,
    first: Option<crate::FirstSource>,
    permission: Option<api::Permission>,
    settings: Option<api::Settings>,
    protection: Protection,
    collaborators: List<api::Collaborator>,
}

#[expect(clippy::too_many_lines, reason = "first-home preconditions precede the ordinary adoption admission")]
pub(crate) fn adopt(d: &mut Domain, env: &Env<Limits>, reply_to: Token, out: &mut Queue<Request>) {
    let Some(mut pending) = d.adoptions.remove(&reply_to) else { return };
    let request = &pending.request;
    let repository = pending.repository;
    if let (Some(expected), Some(source)) = (pending.expected, pending.first)
        && let Some(why) = first_refusal(d, request, source, expected)
    {
        refused(d, out, reply_to, why);
        return;
    }
    let invalid = crate::domain::release::contains(d, repository)
        || (!d.repositories.contains_key(&repository)
            && d.repositories.len().saturating_add(crate::domain::release::reserved(d)) >= env.limits.repositories);
    if invalid {
        adopted(
            d,
            out,
            reply_to,
            Err(api::Error::TooLarge(api::Excess::exact(
                api::Bound::Forge,
                u64::from(env.limits.repositories),
                u64::from(d.repositories.len()).saturating_add(1),
            ))),
        );
        return;
    }
    if let Some(existing) = d.repositories.get(&repository)
        && existing.project != request.project
        && existing.role != Role::Context
        && request.role != Role::Context
    {
        refused(d, out, reply_to, AdoptionRefusal::AnotherProject);
        return;
    }
    let contexts = context_count(d.repository(repository), request);
    if contexts > u64::from(env.limits.judge_projects) {
        adopted(
            d,
            out,
            reply_to,
            Err(api::Error::TooLarge(api::Excess::exact(
                api::Bound::Forge,
                u64::from(env.limits.judge_projects),
                contexts,
            ))),
        );
        return;
    }
    if request.home && request.role == Role::Context {
        adopted(d, out, reply_to, Err(api::Error::Refused));
        return;
    }
    if !request.ci && request.checks.is_empty() {
        adopted(d, out, reply_to, Err(api::Error::Refused));
        return;
    }
    if request.checks.len() > skein_lib::usize_of(env.limits.change_policy.gates) || request.checks.contains(&0) {
        let excess = if request.checks.len() > skein_lib::usize_of(env.limits.change_policy.gates) {
            api::Excess::exact(
                api::Bound::Forge,
                u64::from(env.limits.change_policy.gates),
                skein_lib::len_u64(request.checks.len()),
            )
        } else {
            api::Excess::unnamed()
        };
        adopted(d, out, reply_to, Err(api::Error::TooLarge(excess)));
        return;
    }
    for (index, check) in request.checks.iter().enumerate() {
        if request.checks.get(..index).expect("index in checks").contains(check) {
            adopted(d, out, reply_to, Err(api::Error::Refused));
            return;
        }
    }
    if request.home {
        for (_, existing) in &d.repositories {
            if existing.project == request.project
                && existing.home
                && existing.provider != repository
                && !d.forge_ended(existing.provider.forge)
            {
                refused(d, out, reply_to, AdoptionRefusal::HomeHeld);
                return;
            }
        }
    }
    for (_, pending) in &d.adoptions {
        if pending.repository == repository {
            adopted(d, out, reply_to, Err(api::Error::Busy));
            return;
        }
    }
    let author = *d.writers.get(&request.forge).expect("application checked configured forge");
    pending.stage = AdoptionStage::Permission;
    d.adoptions.insert(reply_to, pending).expect("adoption capacity checked");
    child(
        d,
        env,
        skein_forge_client::Event::Read { owner: reply_to, repository, read: api::Read::Permission { user: author } },
        out,
    );
}

fn context_count(existing: Option<&Repository>, request: &Adoption) -> u64 {
    let mut contexts = u64::from(request.role == Role::Context);
    if let Some(existing) = existing {
        if existing.role == Role::Context && existing.project != request.project {
            contexts = contexts.saturating_add(1);
        }
        for project in &existing.contexts {
            if *project != request.project {
                contexts = contexts.saturating_add(1);
            }
        }
    }
    contexts
}

fn owns_branch(d: &Domain, repository: api::Repository, branch: &[u8]) -> bool {
    for (name, head) in &d.heads {
        if head.owned
            && name.forge == repository.forge
            && name.repository == repository.repository
            && crate::items::branch_matches(name, branch)
        {
            return true;
        }
    }
    false
}

fn fallback_prefix(d: &Domain, pending: &PendingAdoption) -> Option<Box<[u8]>> {
    match pending.first {
        Some(crate::FirstSource::Selected { .. }) if pending.request.prefix.as_ref() == FIRST_PREFIX => {
            let &bot = d.writers.get(&pending.repository.forge)?;
            Some(bytes::concat(&[b"temper", Decimal::of(bot).as_bytes(), b"/"]))
        }
        Some(crate::FirstSource::Selected { .. } | crate::FirstSource::Made) | None => None,
    }
}

fn adoption_branches(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingAdoption,
    branches: &[Box<[u8]>],
    out: &mut Queue<Request>,
) {
    let repository = pending.repository;
    let mut read = api::Read::Settings;
    pending.stage = AdoptionStage::Settings;
    for branch in branches {
        if branch.starts_with(&pending.request.prefix) && !owns_branch(d, repository, branch) {
            let Some(prefix) = fallback_prefix(d, &pending) else {
                return refused(d, out, owner, AdoptionRefusal::PrefixOccupied);
            };
            pending.request.prefix = prefix;
            if invalid_fields(&pending.request, &env.limits, default_landing(pending.first)) {
                return refused(d, out, owner, AdoptionRefusal::TooLarge);
            }
            pending.stage = AdoptionStage::Branches;
            read = api::Read::Branches { prefix: pending.request.prefix.clone() };
            break;
        }
    }
    d.adoptions.insert(owner, pending).expect("replaces read chain");
    child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
}

pub(crate) fn adoption_read(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    result: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    let Some(mut pending) = d.adoptions.remove(&owner) else { return };
    let repository = pending.repository;
    match pending.stage {
        AdoptionStage::Locate => located(d, env, owner, pending, result, out),
        AdoptionStage::Access | AdoptionStage::Part => {
            unreachable!("no read while the adoption waits for access or the core")
        }
        AdoptionStage::Permission => match result {
            Ok(api::Answer::Permission(permission)) => {
                if permission.permission == api::Permission::None {
                    adopted(d, out, owner, Err(api::Error::Forbidden));
                    return;
                }
                pending.permission = Some(permission.permission);
                let already_adopted = match d.repositories.get(&repository) {
                    Some(row) => row.role != Role::Context,
                    None => false,
                };
                let check_prefix = pending.request.role != Role::Context && !already_adopted;
                pending.stage = if check_prefix { AdoptionStage::Branches } else { AdoptionStage::Settings };
                let read = if check_prefix {
                    api::Read::Branches { prefix: pending.request.prefix.clone() }
                } else {
                    api::Read::Settings
                };
                d.adoptions.insert(owner, pending).expect("replaces read chain");
                child(d, env, skein_forge_client::Event::Read { owner, repository, read }, out);
            }
            Ok(_) => adopted(d, out, owner, Err(api::Error::InvalidAnswer)),
            Err(error) => adopted(d, out, owner, Err(error)),
        },
        AdoptionStage::Branches => match result {
            Ok(api::Answer::Branches(branches)) => adoption_branches(d, env, owner, pending, &branches, out),
            Ok(_) => adopted(d, out, owner, Err(api::Error::InvalidAnswer)),
            Err(error) => adopted(d, out, owner, Err(error)),
        },
        AdoptionStage::Settings => match result {
            Ok(api::Answer::Settings(settings)) => {
                if default_landing(pending.first) {
                    let branch = &settings.default_branch;
                    if !valid_default_branch(branch, &env.limits) {
                        refused(d, out, owner, AdoptionRefusal::InvalidAnswer);
                        return;
                    }
                    pending.request.landing.clone_from(branch);
                }
                pending.settings = Some(settings);
                pending.stage = AdoptionStage::Protection;
                let branch = pending.request.landing.clone();
                d.adoptions.insert(owner, pending).expect("replaces read chain");
                child(
                    d,
                    env,
                    skein_forge_client::Event::Read { owner, repository, read: api::Read::Protection { branch } },
                    out,
                );
            }
            Ok(_) => adopted(d, out, owner, Err(api::Error::InvalidAnswer)),
            Err(error) => adopted(d, out, owner, Err(error)),
        },
        AdoptionStage::Protection => {
            match result {
                Ok(api::Answer::Protection(Some(protection))) => {
                    pending.protection = Protection::Rule(protection);
                }
                Ok(api::Answer::Protection(None)) => pending.protection = Protection::Absent,
                Err(api::Error::Forbidden) => pending.protection = Protection::Unknown,
                Err(error) => {
                    adopted(d, out, owner, Err(error));
                    return;
                }
                Ok(_) => {
                    adopted(d, out, owner, Err(api::Error::InvalidAnswer));
                    return;
                }
            }
            pending.stage = AdoptionStage::Collaborators(1);
            d.adoptions.insert(owner, pending).expect("replaces read chain");
            child(
                d,
                env,
                skein_forge_client::Event::Read { owner, repository, read: api::Read::Collaborators { page: 1 } },
                out,
            );
        }
        AdoptionStage::Collaborators(page) => adoption_collaborators(d, env, owner, pending, page, result, out),
    }
}

fn located(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingAdoption,
    result: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    match result {
        Ok(api::Answer::Located { repository: id }) if id != 0 => {
            if let (Some(expected), Some(source)) = (pending.expected, pending.first) {
                if u64::from(id) != expected.get() {
                    return locate_refused(d, env, owner, AdoptionRefusal::NotFound, out);
                }
                if let Some(why) = first_refusal(d, &pending.request, source, expected) {
                    return locate_refused(d, env, owner, why, out);
                }
            }
            pending.repository.repository = id;
            pending.stage = AdoptionStage::Part;
            let repository = pending.repository;
            let adoption = pending.request.clone();
            d.adoptions.insert(owner, pending).expect("replaces locate flight");
            out.push(Request::ApplicationPart { request: owner, adoption, repository });
        }
        Err(error) => locate_refused(d, env, owner, reason(error), out),
        Ok(_) => locate_refused(d, env, owner, AdoptionRefusal::InvalidAnswer, out),
    }
}

fn adoption_collaborators(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut pending: PendingAdoption,
    page: u32,
    result: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    let repository = pending.repository;
    match result {
        Ok(api::Answer::Collaborators { collaborators, more }) => {
            for person in collaborators {
                if pending.collaborators.push(person).is_err() {
                    adopted(
                        d,
                        out,
                        owner,
                        Err(api::Error::TooLarge(api::Excess::at_least(
                            api::Bound::Forge,
                            u64::from(pending.collaborators.capacity()),
                            u64::from(pending.collaborators.capacity()).saturating_add(1),
                        ))),
                    );
                    return;
                }
            }
            if more {
                let Some(next) = page.checked_add(1) else {
                    adopted(d, out, owner, Err(api::Error::TooLarge(api::Excess::unnamed())));
                    return;
                };
                pending.stage = AdoptionStage::Collaborators(next);
                d.adoptions.insert(owner, pending).expect("replaces read chain");
                child(
                    d,
                    env,
                    skein_forge_client::Event::Read {
                        owner,
                        repository,
                        read: api::Read::Collaborators { page: next },
                    },
                    out,
                );
            } else {
                finish_adoption(d, env, owner, pending, out);
            }
        }
        Ok(_) => adopted(d, out, owner, Err(api::Error::InvalidAnswer)),
        Err(error) => adopted(d, out, owner, Err(error)),
    }
}

/// The forge's answers that an adoption keeps, apart from the repository's number.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AdoptionFacts {
    pub permission: api::Permission,
    pub protection: Protection,
    pub settings: api::Settings,
    pub workflows: Box<[Box<[u8]>]>,
}

/// Build the base repository row an adoption keeps, apart from existing contexts and refusals.
#[must_use]
pub fn adopted_repository(request: Adoption, repository: api::Repository, facts: AdoptionFacts) -> Repository {
    let writable = match facts.permission {
        api::Permission::Write | api::Permission::Admin => true,
        api::Permission::None | api::Permission::Read => false,
    } && request.role != Role::Context;
    let kinds = Kinds {
        read: true,
        push: writable,
        open: writable,
        land: writable && (facts.settings.merge || facts.settings.squash || facts.settings.rebase),
        review: writable,
        status: writable,
        comment: writable,
        issue: writable,
        branch: writable,
    };
    Repository {
        project: request.project,
        contexts: Box::default(),
        home: request.home,
        provider: repository,
        host: request.host,
        owner: request.owner,
        name: request.name,
        prefix: request.prefix,
        role: request.role,
        ci: request.ci,
        checks: request.checks,
        kinds,
        protection: facts.protection,
        settings: facts.settings,
        landing: request.landing,
        refusals: Box::default(),
        workflows: facts.workflows,
    }
}

fn finish_adoption(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    pending: PendingAdoption,
    out: &mut Queue<Request>,
) {
    if let (Some(expected), Some(source)) = (pending.expected, pending.first)
        && let Some(why) = first_refusal(d, &pending.request, source, expected)
    {
        refused(d, out, owner, why);
        return;
    }
    let Some(permission) = pending.permission else { unreachable!("permission read before collaborators") };
    let Some(settings) = pending.settings else { unreachable!("settings read before collaborators") };
    let workflows = match d.repositories.get(&pending.repository) {
        Some(row) => row.workflows.clone(),
        None => Box::default(),
    };
    let facts = AdoptionFacts { permission, protection: pending.protection, settings, workflows };
    let row = adopted_repository(pending.request, pending.repository, facts);
    let mut stored = row.clone();
    let mut contexts = List::with_capacity(env.limits.judge_projects);
    if let Some(existing) = d.repository(row.provider) {
        if existing.project == row.project {
            stored.refusals.clone_from(&existing.refusals);
        }
        if row.role == Role::Context && existing.project != row.project {
            stored = existing.clone();
            if !existing.contexts.contains(&row.project) {
                contexts.push(row.project).expect("context project admission checked");
            }
        } else if existing.project != row.project && existing.role == Role::Context {
            contexts.push(existing.project).expect("context project admission checked");
        }
        for project in &existing.contexts {
            if *project != stored.project {
                contexts.push(*project).expect("context project admission checked");
            }
        }
    }
    stored.contexts = contexts.into_boxed();
    let prior = d.repository(row.provider);
    let watch_changed = match prior {
        Some(prior) => prior.landing != stored.landing || prior.project != stored.project,
        None => true,
    };
    if watch_changed && let Err(error) = crate::domain::admission::adoption(d, &env.limits, &stored) {
        adopted(d, out, owner, Err(error));
        return;
    }
    let changed = prior != Some(&stored);
    let branch_changed = match prior {
        Some(prior) => prior.landing != stored.landing,
        None => false,
    };
    let replaced = owning_project(prior);
    if changed || row.role != Role::Context {
        let was_home = match d.repository(row.provider) {
            Some(previous) => previous.home,
            None => false,
        };
        if row.home || (was_home && !stored.home) {
            crate::temper_revision::provisional(d, row.provider, owner);
        }
        if row.project == stored.project {
            crate::repository_revision::provisional(d, row.provider, owner);
        }
        let project = stored.project;
        if branch_changed {
            crate::domain::warm::retarget(d, row.provider);
        }
        d.repositories.insert(row.provider, Box::new(stored.clone())).expect("adoption capacity checked");
        d.tier_ops.dirty |= watch_changed;
        emit(out, Request::Save { read_afresh: None, release: None, record: Stored::Repository(stored) });
        if changed {
            mark_projects(replaced, project, out);
        }
    }
    if row.role != Role::Context || d.repositories.get(&row.provider).expect("adopted row").project == row.project {
        crate::workflows::read(d, env, row.provider, None, out);
    }
    // The forges row lists its adoptions (client/forge/deployment.md).
    emit(out, Request::MarkedForges);
    let collaborators = human_collaborators(d, row.provider.forge, pending.collaborators);
    adopted(d, out, owner, Ok(Adopted { repository: row, collaborators }));
}

pub(crate) fn owning_project(repository: Option<&Repository>) -> Option<u32> {
    Some(repository?.project)
}

/// A different owning project also loses this repository's queues.
pub(crate) fn mark_projects(replaced: Option<u32>, project: u32, out: &mut Queue<Request>) {
    emit(out, Request::Marked { tasks: Box::new([crate::changes_subject(project)]) });
    if let Some(previous) = replaced
        && previous != project
    {
        emit(out, Request::Marked { tasks: Box::new([crate::changes_subject(previous)]) });
    }
}

#[expect(clippy::match_like_matches_macro, reason = "the step subset does not use matches!")]
fn default_landing(first: Option<crate::FirstSource>) -> bool {
    if let Some(crate::FirstSource::Selected { .. }) = first { true } else { false }
}

fn valid_default_branch(branch: &[u8], limits: &Limits) -> bool {
    if branch.len() > skein_lib::usize_of(limits.name_bytes)
        || branch == b"@"
        || branch.ends_with(b".")
        || branch.starts_with(b"-")
        || bytes::find(branch, b"..").is_some()
        || bytes::find(branch, b"@{").is_some()
    {
        return false;
    }
    let mut rest = branch;
    for _ in 0..=branch.len() {
        let slash = bytes::find(rest, b"/");
        let part = if let Some(at) = slash { rest.get(..at).expect("slash position") } else { rest };
        if part.is_empty() || part.starts_with(b".") || part.ends_with(b".lock") {
            return false;
        }
        for byte in part {
            if byte.is_ascii_control() || b" ~^:?*[\\".contains(byte) {
                return false;
            }
        }
        let Some(at) = slash else { return true };
        rest = rest.get(at.checked_add(1).expect("slash position")..).expect("after slash");
    }
    false
}

fn invalid_fields(request: &Adoption, limits: &Limits, default_landing: bool) -> bool {
    let bound = skein_lib::usize_of(limits.name_bytes);
    if !default_landing && (request.landing.is_empty() || request.landing.len() > bound) {
        return true;
    }
    for field in [&request.host, &request.owner, &request.name, &request.prefix] {
        if field.is_empty() || field.len() > bound {
            return true;
        }
    }
    // resource_name counts forge/host/owner/repository/branch first (five).
    // tree_branch appends <root>/<c|r|s><task>[-<attempt>] to the prefix:
    // two branch parts, plus one for every slash already in the prefix.
    let mut segments = 7_u64;
    for byte in &request.prefix {
        if *byte == b'/' {
            segments = segments.checked_add(1).expect("prefix length is bounded by u32 name_bytes");
        }
    }
    if segments > u64::from(limits.authority_segments) {
        return true;
    }
    request.checks.len() > skein_lib::usize_of(limits.change_policy.gates)
}

fn locate_refused(d: &mut Domain, env: &Env<Limits>, request: Token, why: AdoptionRefusal, out: &mut Queue<Request>) {
    let pending = d.application.pending.remove(&request).expect("locate belongs to an application");
    finish(d, env, request, pending, ApplicationOutcome::ForgeRefused(why), out);
}

/// Release adoptions after the core has erased the project's tasks
/// (jig/docs/design/domain/people/acts.md, 2; temper/docs/design/domain/forge/adoption-connection.md, 1).
pub(crate) fn release(d: &mut Domain, env: &Env<Limits>, project: u32, out: &mut Queue<Request>) {
    let mut repositories = List::with_capacity(d.repositories.capacity());
    for (provider, row) in &d.repositories {
        if row.project == project && (row.role != Role::Context || row.contexts.is_empty()) {
            repositories.push(*provider).expect("bounded adopted repositories");
        }
    }
    let mut changed = !repositories.is_empty();
    let mut shared = List::with_capacity(d.repositories.capacity());
    for (provider, row) in &d.repositories {
        if row.contexts.contains(&project)
            || (row.project == project && row.role == Role::Context && !row.contexts.is_empty())
        {
            shared.push(*provider).expect("bounded adopted repositories");
        }
    }
    for provider in &shared {
        if let Some(row) = d.repositories.get_mut(provider) {
            let transferred = if row.project == project {
                row.project = *row.contexts.first().expect("another context adopts the repository");
                Some(row.project)
            } else {
                None
            };
            let mut contexts = List::with_capacity(u32::try_from(row.contexts.len()).expect("bounded contexts"));
            for context in &row.contexts {
                if *context != project && *context != row.project {
                    contexts.push(*context).expect("fewer contexts");
                }
            }
            row.contexts = contexts.into_boxed();
            emit(
                out,
                Request::Save { read_afresh: None, release: None, record: Stored::Repository(row.as_ref().clone()) },
            );
            if let Some(inherited) = transferred {
                d.tier_ops.dirty = true;
                mark_projects(Some(project), inherited, out);
            }
            crate::domain::release::first_write(d);
            changed = true;
        }
    }
    for provider in &repositories {
        crate::domain::release::repository(d, env, *provider, out);
    }
    if changed {
        emit(out, Request::MarkedForges);
    }
    crate::removal::unnamed(d, env, out);
    let mut writes = Queue::uncapped();
    let out_project = &mut writes;
    d.erase_project_settings(project, out_project);
    crate::landing::erase_project_receipts(d, project, out_project);
    crate::follows::erase_project(d, project, out_project);
    crate::dismissed::erase_project(d, project, out_project);
    crate::status::erase_project(d, project, out_project);
    crate::temper_revision::erase_project(d, project, out_project);
    crate::repository_revision::erase_project(d, project, out_project);
    crate::away::erase_project(d, project, out_project);
    crate::findings::erase_project(d, project, out_project);
    crate::domain::release::project(d, project, writes, out);
}

/// An act already names the made repository (domain/forge/adoption.md, 9).
pub(crate) fn making_asked(
    d: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    adoption: Adoption,
    repository: api::Repository,
    out: &mut Queue<Request>,
) {
    if d.adoptions.len() >= env.limits.adoptions {
        again(request, people::Again::Busy, out);
        return;
    }
    if invalid_fields(&adoption, &env.limits, false) {
        adopted(d, out, request, Err(api::Error::TooLarge(api::Excess::unnamed())));
        return;
    }
    if d.forge_ended(repository.forge) || !d.writers.contains_key(&repository.forge) {
        adopted(d, out, request, Err(api::Error::NotConnected));
        return;
    }
    let pending = PendingAdoption {
        request: adoption,
        repository,
        stage: AdoptionStage::Part,
        expected: None,
        first: None,
        permission: None,
        settings: None,
        protection: Protection::Unknown,
        collaborators: List::with_capacity(env.limits.collaborators),
    };
    d.adoptions.insert(request, pending).expect("adoption capacity checked");
    adopt(d, env, request, out);
}

pub(crate) fn room(d: &mut Domain, env: &Env<Limits>, request: Token, out: &mut Queue<Request>) -> bool {
    let mut expired = List::with_capacity(d.application.kept.len());
    for (token, (until, kept)) in &d.application.kept {
        if *until <= env.wall && !writing(kept) {
            expired.push(*token).expect("bounded kept answers");
        }
    }
    for token in expired.into_boxed() {
        remove_kept(d, token, out);
    }
    while d.application.kept.len().saturating_add(d.application.pending.len()) >= env.limits.applications
        && !d.application.kept.is_empty()
    {
        let mut oldest = None;
        for (token, (until, kept)) in &d.application.kept {
            if writing(kept) {
                continue;
            }
            let candidate = (*until, *token);
            let earlier = match oldest {
                Some(kept) => candidate < kept,
                None => true,
            };
            if earlier {
                oldest = Some(candidate);
            }
        }
        let Some((_, token)) = oldest else { break };
        remove_kept(d, token, out);
    }
    if d.application.kept.len().saturating_add(d.application.pending.len()) >= env.limits.applications {
        again(request, people::Again::Busy, out);
        return false;
    }
    true
}

fn writing(kept: &Kept) -> bool {
    match kept {
        Kept::Stored(ApplicationOutcome::WaysWriting(row)) => row.problem.is_none(),
        Kept::Stored(
            ApplicationOutcome::Follow(_)
            | ApplicationOutcome::Adopted(_)
            | ApplicationOutcome::CoreRefused(_)
            | ApplicationOutcome::ForgeRefused(_)
            | ApplicationOutcome::MakeKept
            | ApplicationOutcome::MakeRefused(_)
            | ApplicationOutcome::Opened { .. }
            | ApplicationOutcome::OpenRefused(_)
            | ApplicationOutcome::Work(_)
            | ApplicationOutcome::File(_)
            | ApplicationOutcome::OfferLanding { .. }
            | ApplicationOutcome::LandRefused { .. }
            | ApplicationOutcome::OfferStarted { .. }
            | ApplicationOutcome::WaysPushed(_)
            | ApplicationOutcome::WaysWriteFailed(_),
        )
        | Kept::WaysRefused { .. } => false,
    }
}

fn remove_kept(d: &mut Domain, token: Token, out: &mut Queue<Request>) {
    match d.application.kept.remove(&token).expect("removing a retained answer") {
        (_, Kept::Stored(_)) => out.push(Request::Erase { key: Key::Application(token.raw()) }),
        (_, Kept::WaysRefused { .. }) => {}
    }
}

impl Domain {
    /// Whether this account is temper's retained writer on the forge, including while disconnected.
    #[must_use]
    pub fn is_writer(&self, forge: u16, account: u64) -> bool {
        self.writers.get(&forge) == Some(&account)
    }
}

fn human_collaborators(d: &Domain, forge: u16, collaborators: List<api::Collaborator>) -> Box<[api::Collaborator]> {
    let mut humans = List::with_capacity(collaborators.len());
    for collaborator in &collaborators {
        if !d.is_writer(forge, collaborator.user) && d.linked_person(forge, collaborator.user).is_none() {
            humans.push(collaborator.clone()).expect("bounded adoption collaborators");
        }
    }
    humans.into_boxed()
}

pub(crate) fn retire_repository(d: &mut Domain, repository: api::Repository) {
    let mut tokens = List::with_capacity(d.application.pending.len());
    for (token, pending) in &d.application.pending {
        let adopted = match &pending.observed {
            Some(ApplicationOutcome::Adopted(row)) => row.repository == repository,
            Some(
                ApplicationOutcome::Opened { .. }
                | ApplicationOutcome::WaysPushed(_)
                | ApplicationOutcome::WaysWriting(_)
                | ApplicationOutcome::WaysWriteFailed(_)
                | ApplicationOutcome::OpenRefused(_)
                | ApplicationOutcome::OfferLanding { .. }
                | ApplicationOutcome::OfferStarted { .. }
                | ApplicationOutcome::LandRefused { .. }
                | ApplicationOutcome::Work(_)
                | ApplicationOutcome::File(_)
                | ApplicationOutcome::CoreRefused(_)
                | ApplicationOutcome::ForgeRefused(_)
                | ApplicationOutcome::MakeKept
                | ApplicationOutcome::Follow(_)
                | ApplicationOutcome::MakeRefused(_),
            )
            | None => false,
        };
        if adopted {
            tokens.push(*token).expect("bounded pending applications");
        }
    }
    for token in tokens.into_boxed() {
        d.application.pending.remove(&token);
    }
}
