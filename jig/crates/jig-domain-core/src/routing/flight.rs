//! Child replies resume the continuation named by their handle.

use crate::Core;
use alloc::boxed::Box;
use skein_lib::{Id, List, Map, Queue, Set, Slab, SlabIter, Time, Token};

#[derive(Hash, Debug)]
pub(crate) enum Flight {
    Party { request: Token },
    PartyPart { application: Token, original: Token, connector: u16 },
    PersonTask { request: Token, route: crate::PersonTaskRoute },
    Goal { request: Token, route: crate::GoalRoute },
    PersonProposal(crate::PersonProposalRoute),
    Call { request: Token, route: crate::RoutedCall, effect: Option<(u16, Token)> },
    Made { request: Token, route: super::Made },
    PersonEscalation(super::PersonEscalation),
    ProcedureProposal { owner: Token, route: crate::effects::ProcedureProposal },
    Internal(Internal),
    Moving { request: Token, task: u64 },
    EndedMark { request: Token, route: super::ended_marks::Loaded },
    Key { request: Token, route: Option<super::party::key_routes::Flight> },
    Application { request: Token, route: super::application_routes::Flight },
    Watch { watcher: Token, binding: crate::WatchBinding },
    Delegating { request: Token, route: crate::Delegating },
    Saying { request: Token, task: u64, question: Option<u64> },
    ResultRead(super::run::results::ResultRead),
    CreatingInputs { request: Token, route: super::party::inputs::Inputs },
    Creating { request: Token, route: Option<super::Creation> },
    AwaitingResources(Option<crate::effects::resources::Batch>),
    Claim(Box<super::run::claim::Pending>),
    CreatingDelegates { request: Token, route: Option<super::DelegateCreation> },
    // The last answer takes the route immediately before retiring the slot.
    ProcedureCreation { route: Option<super::ProcedureCreation> },
    EffectStaging,
    Effect { route: Box<crate::effects::Flight> },
    Note(super::NoteRoute),
    SettingsOffering { by: jig_domain_people::Proposer, number: u32, value: crate::settings::Proposal },
    PublicAnswer { read: Token },
    ResumePublic { read: Token },
    ResumeHost { continuation: Box<crate::engine::hosts::Continuation>, bytes: u64 },
    ResumeStart(crate::start::AfterCommit),
    Retired,
}

#[derive(Hash, Debug)]
pub(crate) enum Internal {
    Admission,
    PersonQuestion(super::connectors::questions::Making),
    Deletion { project: u32 },
    // A queued procedure step, including the step that waits after an effect.
    Delegate,
    Funding,
    EffectInFlight,
    MoveStanding,
    Repair { number: u64 },
    Acknowledge,
    Answer { task: u64, attempt: u64 },
}

/// A proposal save carries no reply token. Only one offering waits for its save
/// or refusal, and the refusal must come from the request that owns it.
#[derive(Hash, Debug)]
struct SettingsOffer {
    request: Token,
    flight: Token,
}

/// The core's live continuations and their indexes.
#[derive(Hash, Debug)]
pub(crate) struct Flights {
    slots: Slab<Flight>,
    party_watches: Map<Token, Token>,
    edited_watches: Set<Token>,
    settings_offer: Option<SettingsOffer>,
}

impl Flights {
    pub(crate) fn new(limits: &crate::Limits) -> Self {
        Self {
            slots: Slab::with_capacity(u32::MAX),
            party_watches: Map::with_capacity(limits.views.watchers),
            edited_watches: Set::with_capacity(limits.views.watchers),
            settings_offer: None,
        }
    }

    pub(crate) fn get(&self, id: Id<Flight>) -> Option<&Flight> {
        self.slots.get(id)
    }

    pub(crate) fn get_mut(&mut self, id: Id<Flight>) -> Option<&mut Flight> {
        let flight = self.slots.get_mut(id)?;
        if let Flight::Watch { .. } = flight {
            let _added = self.edited_watches.insert(id.token()).expect("one ending candidate per watch");
        }
        Some(flight)
    }

    pub(crate) fn iter(&self) -> SlabIter<'_, Flight> {
        self.slots.iter()
    }

    // A sweep selects and moves each batch before a retry or refusal can change the tasks' reports.
    pub(crate) fn ready_batches(
        &mut self,
        tasks: &jig_domain_tasks::Domain,
        expiry: Option<Time>,
    ) -> Queue<(Id<Flight>, crate::effects::resources::Batch)> {
        let mut ready = Queue::uncapped();
        for (id, flight) in &mut self.slots {
            let Flight::AwaitingResources(slot) = flight else { continue };
            let Some(batch) = slot.as_ref() else { continue };
            if batch.ready(tasks, expiry)
                && let Some(batch) = slot.take()
            {
                ready.push((id, batch));
            }
        }
        ready
    }

    pub(crate) fn begin_effect(&mut self, id: Id<Flight>, route: crate::effects::Flight) {
        let slot = self.slots.get_mut(id).expect("start retains the staged slot");
        *slot = Flight::Effect { route: Box::new(route) };
    }

    pub(crate) fn abandon_preparation(&mut self, id: Id<Flight>) {
        let slot = self.slots.get_mut(id).expect("pending notes route");
        *slot = Flight::Note(super::NoteRoute::AbandonedPreparation);
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> u32 {
        self.slots.len()
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn has_settings_offer(&self) -> bool {
        self.settings_offer.is_some()
    }

    /// Includes the two indexes when tests compare live flights without the vacant slots.
    #[cfg(test)]
    pub(crate) fn indexes(&self) -> (&Map<Token, Token>, Option<(Token, Token)>) {
        let offer = match &self.settings_offer {
            Some(offer) => Some((offer.request, offer.flight)),
            None => None,
        };
        (&self.party_watches, offer)
    }
}

impl Core {
    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn inspection_flight_capacity(&self) -> u32 {
        self.flights.slots.capacity()
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    /// Returns the next slot cursor, the continuation's token, kind, and owning task if any.
    #[must_use]
    pub fn inspection_flight(&self, from: u32) -> Option<(u32, Token, &'static str, Option<u64>)> {
        let (next, id, flight) = self.flights.slots.live_from(from)?;
        let (kind, owner) = flight.inspection_owner()?;
        Some((next, id.token(), kind, owner))
    }

    /// Uncommitted batches waiting for connector reports.
    #[must_use]
    pub fn awaiting_resources_flights(&self) -> u32 {
        self.flights.count(Kind::AwaitingResources)
    }

    /// The parent application request naming connector state while this party part
    /// awaits its answer.
    #[must_use]
    pub fn application_part_request(&self, token: Token) -> Option<Token> {
        match self.flights.get(Id::from_token(token)) {
            Some(Flight::PartyPart { application, .. }) => Some(*application),
            Some(_) | None => None,
        }
    }
}

impl Flights {
    // Party requests may wait on external actions; their active work has separate flights.
    pub(crate) fn idle(&self) -> bool {
        for (_, flight) in &self.slots {
            match flight.kind() {
                Kind::Party | Kind::Key | Kind::Application | Kind::Watch | Kind::PublicAnswer | Kind::Resume => {}
                Kind::ProcedureCreation
                | Kind::Task
                | Kind::ProcedureStep
                | Kind::EndedMark
                | Kind::ResultRead
                | Kind::CreatingInputs
                | Kind::Creating
                | Kind::AwaitingResources
                | Kind::CreatingDelegates
                | Kind::Claim
                | Kind::EffectStaging
                | Kind::Effect
                | Kind::Note
                | Kind::SettingsOffering => return false,
            }
        }
        true
    }

    pub(crate) fn person_task_flights(&self) -> u32 {
        let mut count = 0_u32;
        for (_, flight) in &self.slots {
            if let Flight::PersonTask { .. } = flight {
                count = count.checked_add(1).expect("live flight count");
            }
        }
        count
    }

    pub(crate) fn procedure_proposal_flights(&self) -> u32 {
        let mut count = 0_u32;
        for (_, flight) in &self.slots {
            if let Flight::ProcedureProposal { .. } = flight {
                count = count.checked_add(1).expect("live flight count");
            }
        }
        count
    }

    pub(crate) fn fly_person_task(&mut self, request: Token, route: crate::PersonTaskRoute) -> Token {
        self.fly(Flight::PersonTask { request, route })
    }

    pub(crate) fn fly_goal(&mut self, request: Token, route: crate::GoalRoute) -> Token {
        self.fly(Flight::Goal { request, route })
    }

    pub(crate) fn fly_person_proposal(&mut self, route: crate::PersonProposalRoute) -> Token {
        self.fly(Flight::PersonProposal(route))
    }

    pub(crate) fn fly_call(&mut self, request: Token, route: crate::RoutedCall) -> Token {
        self.fly(Flight::Call { request, route, effect: None })
    }

    pub(crate) fn internal(&mut self, reason: Internal) -> Token {
        self.fly(Flight::Internal(reason))
    }

    pub(crate) fn fly(&mut self, flight: Flight) -> Token {
        let watcher = if let Flight::Watch { watcher, .. } = &flight { Some(*watcher) } else { None };
        let token = self.slots.insert(flight).expect("continuations grow with admitted work").token();
        if let Some(watcher) = watcher {
            let prior = self.party_watches.insert(watcher, token).expect("watch count checked at admission");
            assert!(prior.is_none(), "one flight per party watcher");
        }
        token
    }

    pub(crate) fn reclaim(&mut self, id: Id<Flight>) {
        self.slots.retire(id);
        self.slots.reclaim();
    }
}

impl Flight {
    // A request can name a task without being owned by it. For example, a
    // party's read of an ended conversation still owes a reply to the party.
    #[expect(clippy::too_many_lines, reason = "exhaustive inspection names each flight and its owner")]
    fn inspection_owner(&self) -> Option<(&'static str, Option<u64>)> {
        use super::{party::amendment_reads::Replay, run::results::ReadFor};
        use crate::{RoutedCall, effects::resources::Kind as Batch, routing::NoteRoute};
        Some(match self {
            Self::Party { .. } => ("party", None),
            Self::PartyPart { .. } => ("party part", None),
            Self::PersonTask { .. } => ("person task", None),
            Self::Goal { .. } => ("goal", None),
            Self::PersonProposal(_) => ("person proposal", None),
            Self::Call { route, .. } => {
                let key = match route {
                    RoutedCall::Escalation { key, .. }
                    | RoutedCall::Propose { key, .. }
                    | RoutedCall::Decide { key, .. }
                    | RoutedCall::Withdraw { key, .. }
                    | RoutedCall::Accepting { key, .. }
                    | RoutedCall::Message(key)
                    | RoutedCall::MarkRead(key)
                    | RoutedCall::RecordNote { key, .. }
                    | RoutedCall::Introduce(key)
                    | RoutedCall::Subscribe { key, .. }
                    | RoutedCall::Unsubscribe { key, .. }
                    | RoutedCall::Control { key, .. } => key,
                };
                ("call", Some(key.task))
            }
            Self::Made { .. } => ("made", None),
            Self::PersonEscalation(_) => ("person escalation", None),
            Self::ProcedureProposal { route, .. } => ("procedure proposal", Some(route.task)),
            Self::Internal(reason) => (
                match reason {
                    Internal::Admission => "admission",
                    Internal::PersonQuestion(_) => "person question",
                    Internal::Deletion { .. } => "deletion",
                    Internal::Delegate | Internal::Funding | Internal::EffectInFlight => "delegate",
                    Internal::MoveStanding => "move standing",
                    Internal::Repair { .. } => "repair",
                    Internal::Acknowledge => "acknowledge",
                    Internal::Answer { .. } => "answer",
                },
                None,
            ),
            Self::Moving { task, .. } => ("moving", Some(*task)),
            Self::Claim(claim) => ("claim", Some(claim.task)),
            Self::EndedMark { .. } => ("ended mark", None),
            Self::Key { .. } => ("key", None),
            Self::Application { .. } => ("application", None),
            Self::Watch { .. } => ("watch", None),
            Self::Delegating { route, .. } => ("delegating", Some(route.0.task)),
            Self::Saying { .. } => ("saying", None),
            Self::ResultRead(read) => (
                "result read",
                match &read.why {
                    ReadFor::Preparation { task, .. } => Some(*task),
                    ReadFor::Amendment(read) => match read.replay {
                        Replay::Agent { key, .. } => Some(key.task),
                        Replay::Person { .. } => None,
                    },
                    ReadFor::Delegate { .. }
                    | ReadFor::Conclude { .. }
                    | ReadFor::DeploymentClose { .. }
                    | ReadFor::Batch(_) => None,
                },
            ),
            Self::CreatingInputs { .. } => ("creating inputs", None),
            Self::Creating { .. } => ("creating", None),
            Self::AwaitingResources(Some(batch)) => (
                "awaiting resources",
                match &batch.kind {
                    Batch::Creation { creator: jig_domain_tasks::Party::Task(task), .. }
                    | Batch::ApplicationDelegate { task }
                    | Batch::Result { proposer: task, .. } => Some(*task),
                    Batch::Creation { .. } => None,
                },
            ),
            Self::CreatingDelegates { route, .. } => (
                "creating delegates",
                match route {
                    Some(route) => Some(route.key.task),
                    None => None,
                },
            ),
            Self::ProcedureCreation { route } => ("procedure creation", Some(route.as_ref()?.task)),
            Self::EffectStaging => ("effect staging", None),
            Self::Effect { route } => ("effect", route.inspection_owner()),
            Self::Note(route) => (
                "note",
                match route {
                    NoteRoute::Call { key, .. } | NoteRoute::CheckNow { key, .. } => Some(key.task),
                    NoteRoute::Brief { task } | NoteRoute::Preferences { task } | NoteRoute::Now { task } => {
                        Some(*task)
                    }
                    NoteRoute::Deletion { .. } | NoteRoute::Person { .. } | NoteRoute::AbandonedPreparation => None,
                },
            ),
            Self::SettingsOffering { .. } => ("settings offering", None),
            Self::PublicAnswer { .. } => ("public answer", None),
            Self::ResumePublic { .. } => ("public read resume", None),
            Self::ResumeHost { .. } => ("host resume", None),
            Self::ResumeStart(_) => ("start resume", None),
            Self::AwaitingResources(None) | Self::Retired => return None,
        })
    }
}

/// Bind a task request built during admission to the continuation allocated for it.
pub(crate) fn bind(mut event: jig_domain_tasks::Event, token: Token) -> jig_domain_tasks::Event {
    if let Some(reply) = reply_to(&mut event) {
        *reply = skein_lib::ReplyTo::new(token);
    }
    event
}

/// Inspect the core's correlation while retaining the child's one reply right.
pub(crate) fn request_token(event: &mut jig_domain_tasks::Event) -> Option<Token> {
    let reply = reply_to(event)?;
    let token = core::mem::replace(reply, skein_lib::ReplyTo::new(Token::new(0))).into_token();
    *reply = skein_lib::ReplyTo::new(token);
    Some(token)
}

pub(crate) fn take_reply(reply: &mut skein_lib::ReplyTo) -> skein_lib::ReplyTo {
    core::mem::replace(reply, skein_lib::ReplyTo::new(Token::new(0)))
}

#[expect(clippy::too_many_lines, reason = "exhaustive task events declare whether they carry a reply")]
fn reply_to(event: &mut jig_domain_tasks::Event) -> Option<&mut skein_lib::ReplyTo> {
    use jig_domain_tasks as tasks;
    match event {
        tasks::Event::Place { reply_to, .. }
        | tasks::Event::Lift { reply_to, .. }
        | tasks::Event::Compound { reply_to, .. }
        | tasks::Event::CloseForPerson { reply_to, .. }
        | tasks::Event::ProposePerson { reply_to, .. }
        | tasks::Event::DecidePersonProposal { reply_to, .. }
        | tasks::Event::Procedure { reply_to, .. }
        | tasks::Event::TakePerson { reply_to, .. }
        | tasks::Event::HandBackPerson { reply_to, .. }
        | tasks::Event::AnswerPerson { reply_to, .. }
        | tasks::Event::Propose { reply_to, .. }
        | tasks::Event::DecideProposal { reply_to, .. }
        | tasks::Event::WithdrawProposal { reply_to, .. }
        | tasks::Event::Conclude { reply_to, .. }
        | tasks::Event::Cancel { reply_to, .. }
        | tasks::Event::Fail { reply_to, .. }
        | tasks::Event::Release { reply_to, .. }
        | tasks::Event::Measure { reply_to, .. }
        | tasks::Event::Amend { reply_to, .. }
        | tasks::Event::AmendStanding { reply_to, .. }
        | tasks::Event::Move { reply_to, .. }
        | tasks::Event::Subscribe { reply_to, .. }
        | tasks::Event::SubscribeTopic { reply_to, .. }
        | tasks::Event::Unsubscribe { reply_to, .. }
        | tasks::Event::Introduce { reply_to, .. }
        | tasks::Event::Defer { reply_to, .. }
        | tasks::Event::Message { reply_to, .. }
        | tasks::Event::PersonQuestion { reply_to, .. }
        | tasks::Event::AnswerOfferedQuestion { reply_to, .. }
        | tasks::Event::PersonQuestionAnswer { reply_to, .. }
        | tasks::Event::ApplicationQuestionAnswer { reply_to, .. }
        | tasks::Event::Talk { reply_to, .. }
        | tasks::Event::Leave { reply_to, .. }
        | tasks::Event::AuthorizedMessage { reply_to, .. }
        | tasks::Event::InspectEscalations { reply_to, .. }
        | tasks::Event::RecheckEscalations { reply_to, .. }
        | tasks::Event::DecideEscalation { reply_to, .. }
        | tasks::Event::OpenPeriod { reply_to, .. }
        | tasks::Event::CarvePool { reply_to, .. }
        | tasks::Event::ResizePool { reply_to, .. }
        | tasks::Event::ResizePeriod { reply_to, .. }
        | tasks::Event::RecordWords { reply_to, .. }
        | tasks::Event::Turn { reply_to, .. }
        | tasks::Event::Make { reply_to, .. }
        | tasks::Event::MakeApplicationDelegate { reply_to, .. }
        | tasks::Event::MakeResultFollowups { reply_to, .. }
        | tasks::Event::Prepare { reply_to, .. }
        | tasks::Event::Claim { reply_to, .. }
        | tasks::Event::EffectInFlight { reply_to, .. }
        | tasks::Event::Activation { reply_to, .. }
        | tasks::Event::CancelQuestion { reply_to, .. } => Some(reply_to),
        tasks::Event::WithdrawPersonProposal { reply_to, .. }
        | tasks::Event::DecideSettingsProposal { reply_to, .. } => reply_to.as_mut(),
        tasks::Event::MoveToNewest { .. }
        | tasks::Event::MakeCard(_)
        | tasks::Event::CloseProject { .. }
        | tasks::Event::Charters { .. }
        | tasks::Event::ModelsMoved { .. }
        | tasks::Event::IdleBound { .. }
        | tasks::Event::Resource { .. }
        | tasks::Event::ResourceAccess { .. }
        | tasks::Event::Kinds { .. }
        | tasks::Event::Slots { .. }
        | tasks::Event::AllocationGone { .. }
        | tasks::Event::WakeProcedure { .. }
        | tasks::Event::TickRecurring { .. }
        | tasks::Event::RenewStanding { .. }
        | tasks::Event::CloserBatch { .. }
        | tasks::Event::RecurringBatch { .. }
        | tasks::Event::StalledProposal { .. }
        | tasks::Event::ReadingLost { .. }
        | tasks::Event::Notice { .. }
        | tasks::Event::DelegateResult { .. }
        | tasks::Event::RememberStub { .. }
        | tasks::Event::RoutedEscalation { .. }
        | tasks::Event::PeriodNext { .. }
        | tasks::Event::ChargeEffect { .. }
        | tasks::Event::NowWritten { .. }
        | tasks::Event::Refusals { .. }
        | tasks::Event::ReadAfresh { .. }
        | tasks::Event::EffectSettled { .. }
        | tasks::Event::Started { .. }
        | tasks::Event::RunGuides { .. }
        | tasks::Event::PreparationWaiting { .. }
        | tasks::Event::PreparationPaused { .. }
        | tasks::Event::PreparationCounted { .. }
        | tasks::Event::Hold { .. }
        | tasks::Event::Settle { .. }
        | tasks::Event::DeferHolding { .. }
        | tasks::Event::DeferSubject { .. }
        | tasks::Event::HoldTask { .. }
        | tasks::Event::HoldFrom { .. }
        | tasks::Event::EffectsSettled { .. }
        | tasks::Event::Retained { .. }
        | tasks::Event::Settled { .. }
        | tasks::Event::PersonStallNotice { .. }
        | tasks::Event::RearmPersonStall { .. }
        | tasks::Event::QuestionEndedNotice { .. }
        | tasks::Event::QuestionOwedNotice { .. }
        | tasks::Event::TakeWords { .. }
        | tasks::Event::PassQuestion { .. }
        | tasks::Event::RecheckQuestionLinks { .. }
        | tasks::Event::HoldingEntries { .. }
        | tasks::Event::RecheckStuck
        | tasks::Event::NothingAwaitedNotice { .. }
        | tasks::Event::MetNotice { .. }
        | tasks::Event::Restore { .. }
        | tasks::Event::Check
        | tasks::Event::ReleaseBudgetHolds
        | tasks::Event::Restored => None,
    }
}

impl Flights {
    pub(crate) fn take_ended_mark(&mut self, token: Token) -> Option<(Token, super::ended_marks::Loaded)> {
        match self.land_kind(token, Kind::EndedMark) {
            Some(Flight::EndedMark { request, route }) => Some((request, route)),
            Some(_) | None => None,
        }
    }
    pub(crate) fn key_mut(&mut self, token: Token) -> Option<(Token, &mut Option<super::party::key_routes::Flight>)> {
        match self.slots.get_mut(Id::from_token(token)) {
            Some(Flight::Key { request, route }) => Some((*request, route)),
            Some(_) | None => None,
        }
    }
    pub(crate) fn take_key(&mut self, token: Token) -> Option<(Token, Option<super::party::key_routes::Flight>)> {
        match self.land_kind(token, Kind::Key) {
            Some(Flight::Key { request, route }) => Some((request, route)),
            Some(_) | None => None,
        }
    }
    pub(crate) fn application_mut(&mut self, token: Token) -> Option<(Token, &mut super::application_routes::Flight)> {
        match self.slots.get_mut(Id::from_token(token)) {
            Some(Flight::Application { request, route }) => Some((*request, route)),
            Some(_) | None => None,
        }
    }
    pub(crate) fn take_application(&mut self, token: Token) -> Option<(Token, super::application_routes::Flight)> {
        match self.land_kind(token, Kind::Application) {
            Some(Flight::Application { request, route }) => Some((request, route)),
            Some(_) | None => None,
        }
    }
    pub(crate) fn take_creating_inputs(&mut self, token: Token) -> Option<(Token, super::party::inputs::Inputs)> {
        match self.land_kind(token, Kind::CreatingInputs) {
            Some(Flight::CreatingInputs { request, route }) => Some((request, route)),
            Some(_) | None => None,
        }
    }
    #[cfg(test)]
    pub(crate) fn key_flights(&self) -> u32 {
        self.count(Kind::Key)
    }
    pub(crate) fn watch_flights(&self) -> u32 {
        self.party_watches.len()
    }
    pub(crate) fn result_read_flights(&self) -> u32 {
        self.count(Kind::ResultRead)
    }
    pub(crate) fn creating_inputs_flights(&self) -> u32 {
        self.count(Kind::CreatingInputs)
    }
    pub(crate) fn creating_flights(&self) -> u32 {
        self.count(Kind::Creating)
    }
    #[cfg(test)]
    pub(crate) fn note_flights(&self) -> u32 {
        self.count(Kind::Note)
    }
    pub(crate) fn take_result_read(&mut self, token: Token) -> Option<super::run::results::ResultRead> {
        match self.land_kind(token, Kind::ResultRead) {
            Some(Flight::ResultRead(read)) => Some(read),
            Some(_) | None => None,
        }
    }
    pub(crate) fn take_note(&mut self, token: Token) -> Option<super::NoteRoute> {
        match self.land_kind(token, Kind::Note) {
            Some(Flight::Note(route)) => Some(route),
            Some(_) | None => None,
        }
    }
    /// Name a connector payload before handing it to the core's effect route.
    pub(crate) fn effect_owner(&mut self) -> Token {
        self.fly(Flight::EffectStaging)
    }

    pub(crate) fn watch_binding(&self, token: Token) -> Option<&crate::WatchBinding> {
        match self.slots.get(Id::from_token(token)) {
            Some(Flight::Watch { binding, .. }) => Some(binding),
            Some(_) | None => None,
        }
    }
    // Construction changes only document inputs. Identity edits go through get_mut.
    fn watch_document_mut(&mut self, token: Token) -> &mut crate::WatchBinding {
        let Some(Flight::Watch { binding, .. }) = self.slots.get_mut(Id::from_token(token)) else {
            unreachable!("document construction has a watch binding");
        };
        binding
    }

    pub(crate) fn watch_inbox_tasks(&mut self, token: Token) -> &mut List<u64> {
        &mut self.watch_document_mut(token).inbox_tasks
    }

    pub(crate) fn watch_inbox_needs(&mut self, token: Token) -> &mut List<u64> {
        &mut self.watch_document_mut(token).inbox_needs
    }

    pub(crate) fn watch_part_wait(&mut self, token: Token) -> &mut crate::reads::parts::retry::Wait {
        &mut self.watch_document_mut(token).parts
    }

    pub(crate) fn watch_part_inputs(
        &mut self,
        token: Token,
        goals: crate::reads::parts::goal::Inputs,
        origins: crate::reads::parts::origin::Inputs,
    ) {
        let binding = self.watch_document_mut(token);
        binding.goal_inputs = goals;
        binding.work_origins = origins;
    }
    pub(crate) fn watcher(&self, token: Token) -> Option<Token> {
        match self.slots.get(Id::from_token(token)) {
            Some(Flight::Watch { watcher, .. }) => Some(*watcher),
            Some(_) | None => None,
        }
    }
    pub(crate) const fn edited_watches(&self) -> &Set<Token> {
        &self.edited_watches
    }

    pub(crate) fn clear_edited_watches(&mut self) {
        self.edited_watches = Set::with_capacity(self.edited_watches.capacity());
    }

    pub(crate) fn watch_names(&self) -> &Map<Token, Token> {
        &self.party_watches
    }

    pub(crate) fn watch_flight_id(&self, watcher: Token) -> Option<Token> {
        self.party_watches.get(&watcher).copied()
    }

    pub(crate) fn stage_settings_offer(
        &mut self,
        request: Token,
        by: jig_domain_people::Proposer,
        number: u32,
        value: crate::settings::Proposal,
    ) {
        assert!(self.settings_offer.is_none(), "one settings offering");
        let flight = self.fly(Flight::SettingsOffering { by, number, value });
        self.settings_offer = Some(SettingsOffer { request, flight });
    }

    pub(crate) fn offered_settings(&mut self) -> Option<(jig_domain_people::Proposer, u32, crate::settings::Proposal)> {
        let token = self.settings_offer.as_ref()?.flight;
        let Some(Flight::SettingsOffering { by, number, value }) = self.land_kind(token, Kind::SettingsOffering) else {
            return None;
        };
        Some((by, number, value))
    }

    pub(crate) fn discard_settings_offer(&mut self, request: Token) {
        if let Some(offer) = &self.settings_offer
            && offer.request == request
        {
            drop(self.land_kind(offer.flight, Kind::SettingsOffering));
        }
    }
}

#[cfg(test)]
impl Flights {
    pub(crate) fn named_watch(&self, watcher: Token) -> Option<&crate::WatchBinding> {
        self.watch_binding(self.watch_flight_id(watcher)?)
    }
    pub(crate) fn named_watch_mut(&mut self, watcher: Token) -> Option<&mut crate::WatchBinding> {
        let token = self.watch_flight_id(watcher)?;
        let Flight::Watch { binding, .. } = self.get_mut(Id::from_token(token))? else { return None };
        Some(binding)
    }
}

impl Flights {
    pub(crate) fn people_request(&self, token: Token) -> Option<Token> {
        match self.slots.get(Id::from_token(token)) {
            Some(Flight::Party { request }) => Some(*request),
            Some(Flight::PartyPart { original, .. }) => Some(*original),
            Some(_) | None => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Claim,
    ProcedureCreation,
    ProcedureStep,
    Task,
    Party,
    EndedMark,
    Key,
    Application,
    Watch,
    ResultRead,
    CreatingInputs,
    Creating,
    AwaitingResources,
    CreatingDelegates,
    EffectStaging,
    Effect,
    Note,
    SettingsOffering,
    PublicAnswer,
    Resume,
}

impl Flight {
    fn kind(&self) -> Kind {
        match self {
            Self::PersonTask { .. }
            | Self::Goal { .. }
            | Self::PersonProposal(_)
            | Self::Call { .. }
            | Self::Made { .. }
            | Self::PersonEscalation(_)
            | Self::ProcedureProposal { .. }
            | Self::Internal(
                Internal::Admission
                | Internal::PersonQuestion(_)
                | Internal::Deletion { .. }
                | Internal::Funding
                | Internal::EffectInFlight
                | Internal::MoveStanding
                | Internal::Repair { .. }
                | Internal::Acknowledge
                | Internal::Answer { .. },
            )
            | Self::Moving { .. }
            | Self::Delegating { .. }
            | Self::Saying { .. }
            | Self::Retired => Kind::Task,
            Self::Claim(_) => Kind::Claim,
            Self::Party { .. } | Self::PartyPart { .. } => Kind::Party,
            Self::EndedMark { .. } => Kind::EndedMark,
            Self::Key { .. } => Kind::Key,
            Self::Application { .. } => Kind::Application,
            Self::Watch { .. } => Kind::Watch,
            Self::ResultRead(_) => Kind::ResultRead,
            Self::CreatingInputs { .. } => Kind::CreatingInputs,
            Self::Creating { .. } => Kind::Creating,
            Self::AwaitingResources(_) => Kind::AwaitingResources,
            Self::CreatingDelegates { .. } => Kind::CreatingDelegates,
            Self::ProcedureCreation { .. } => Kind::ProcedureCreation,
            Self::Internal(Internal::Delegate) => Kind::ProcedureStep,
            Self::EffectStaging => Kind::EffectStaging,
            Self::Effect { .. } => Kind::Effect,
            Self::Note(_) => Kind::Note,
            Self::SettingsOffering { .. } => Kind::SettingsOffering,
            Self::PublicAnswer { .. } => Kind::PublicAnswer,
            Self::ResumePublic { .. } | Self::ResumeHost { .. } | Self::ResumeStart(_) => Kind::Resume,
        }
    }
}

impl Flights {
    pub(crate) fn land_kind(&mut self, token: Token, kind: Kind) -> Option<Flight> {
        self.land_matching(token, &[kind])
    }

    pub(crate) fn land_task(&mut self, token: Token) -> Option<Flight> {
        self.land_matching(token, &[Kind::Task, Kind::ProcedureStep])
    }

    pub(crate) fn land_task_answer(&mut self, token: Token) -> Option<Flight> {
        self.land_matching(token, &[Kind::Task, Kind::ProcedureStep, Kind::Claim])
    }

    fn land_matching(&mut self, token: Token, kinds: &[Kind]) -> Option<Flight> {
        let id = Id::from_token(token);
        let slot = self.slots.get_mut(id)?;
        if !kinds.contains(&slot.kind()) {
            return None;
        }
        let flight = core::mem::replace(slot, Flight::Retired);
        self.reclaim(id);
        if let Flight::Watch { watcher, .. } = &flight {
            self.edited_watches.remove(&token);
            let indexed = self.party_watches.remove(watcher);
            assert!(indexed == Some(token), "watch flight owns its party watcher entry");
        }
        if let Flight::SettingsOffering { .. } = &flight {
            let offer = self.settings_offer.take().expect("only the admitted offering may land");
            assert!(offer.flight == token, "offering slot names its flight");
        }
        Some(flight)
    }
}

impl Flights {
    fn count(&self, kind: Kind) -> u32 {
        let mut count = 0_u32;
        for (_, flight) in &self.slots {
            if flight.kind() == kind {
                count = count.checked_add(1).expect("live flight count");
            }
        }
        count
    }
}
