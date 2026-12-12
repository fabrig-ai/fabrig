//! The browser's tour selection and signed step acts (temper/docs/design/client/pages/welcome.md, 2).
use super::{Scope, featured, scope};
use crate::{Address, Domain, Limits, Request, address, forge, owner::Owner, pages, route};
use alloc::boxed::Box;
use jig_client::{
    Key, Latest, Link, Outcome, Told,
    contract::{Delivery, ObjectKey, ReadValue, Requester},
};
use skein_lib::{Env, List, Queue};
use temper_client_protocol_wire::v1 as w;

#[derive(Debug)]
pub(super) struct Panel {
    selected: Option<Box<[u8]>>,
    flight: Option<Flight>,
    settled: List<Settled>,
    draft: Option<Draft>,
}

#[derive(Debug)]
struct Draft {
    words: Box<[u8]>,
    beyond: u64,
}

#[derive(Debug)]
struct Flight {
    step: StepAt,
    doing: Doing,
    superseded: bool,
}

#[derive(Debug)]
enum Doing {
    Arm { key: Key },
    StartChat { key: Key },
    ReadOffer { chat: u64, offer: u32 },
    Accept { key: Key, chat: u64 },
    ReadNeed { filter: address::Filter, task: u64, message: u64 },
    Open { address: Address },
}

#[derive(Debug, PartialEq, Eq)]
struct StepAt {
    name: Box<[u8]>,
    revision: Option<u32>,
}

#[derive(Debug)]
struct Settled {
    step: StepAt,
    result: ResultOfStep,
}

#[derive(Debug)]
enum ResultOfStep {
    // Do not write again while the read still advertises this step.
    Taken { failure: Option<PlaygroundStepFailure> },
    // Only the client with the successful arm receipt may retry a known chat refusal.
    Retry { armed_here: bool, failure: PlaygroundStepFailure },
}

/// Refusal vocabulary for the displayed step, not for a later step or another tour.
#[derive(Debug)]
pub enum PlaygroundStepFailure {
    Tour,
    CopyStart(pages::chats::CopyRefusal),
    Accept(pages::chat::Accepted),
    Unconfirmed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Move {
    Send,
    Offer { chat: u64, offer: u32 },
    Need { task: u64, message: u64 },
}

impl Panel {
    pub(super) fn new() -> Self {
        Self { selected: None, flight: None, settled: List::uncapped(), draft: None }
    }

    fn result(&self, name: &[u8], revision: Option<u32>) -> Option<&ResultOfStep> {
        for entry in &self.settled {
            if entry.step.name.as_ref() == name && entry.step.revision == revision {
                return Some(&entry.result);
            }
        }
        None
    }

    fn remember(&mut self, step: StepAt, result: ResultOfStep) {
        for entry in self.settled.iter_mut() {
            if entry.step.name == step.name {
                *entry = Settled { step, result };
                return;
            }
        }
        self.settled.push(Settled { step, result }).expect("one result per tour");
    }
}

impl Domain {
    /// A browser selection, the last reached tour, or the first tour of a fresh story.
    #[must_use]
    pub fn playground_panel_tour(&self) -> Option<&forge::PlaygroundTour> {
        let panel = panel(self)?;
        let playground = self.forge.playground()?;
        if let Some(name) = &panel.selected
            && let Some(tour) = named(playground, name)
        {
            return Some(tour);
        }
        featured(playground).or(playground.tours.first())
    }

    /// Whether the shown Needs you detail is the current tour's question or its chat card.
    #[must_use]
    pub fn playground_question_here(&self) -> bool {
        let Some(tour) = self.playground_panel_tour() else { return false };
        let Some(Move::Need { task, message }) = move_at(tour) else { return false };
        question_here(self, task, message)
    }

    /// Disable tour choices and steps while this client awaits the ordinary answer or destination.
    #[must_use]
    pub fn playground_step_pending(&self) -> bool {
        if let Some(panel) = panel(self) { panel.flight.is_some() } else { false }
    }

    /// Whether a tour card can select a tour on the current, verified page.
    #[must_use]
    pub fn playground_can_select_tour(&self) -> bool {
        if let Some(panel) = panel(self) { panel.flight.is_none() && verified_page(self) } else { false }
    }

    /// Whether the panel can offer its person's move, including retry of a known refusal.
    #[must_use]
    pub fn playground_step_can_take(&self) -> bool {
        if let Some(tour) = self.playground_panel_tour() { offered(self, tour).is_some() } else { false }
    }

    #[must_use]
    pub fn playground_step_failure(&self) -> Option<&PlaygroundStepFailure> {
        let panel = panel(self)?;
        let tour = self.playground_panel_tour()?;
        if panel.flight.is_some() {
            return None;
        }
        move_at(tour)?;
        match panel.result(&tour.name, revision(tour))? {
            ResultOfStep::Taken { failure } => failure.as_ref(),
            ResultOfStep::Retry { failure, .. } => Some(failure),
        }
    }

    /// The ordinary act's own refusal words, if it returned any. Typed refusals use the phrasebook.
    #[must_use]
    pub fn playground_step_refusal(&self) -> Option<&[u8]> {
        match self.playground_step_failure()? {
            PlaygroundStepFailure::CopyStart(pages::chats::CopyRefusal::Work(words)) => Some(words),
            PlaygroundStepFailure::Accept(pages::chat::Accepted::Refused(w::LandRefusal::Words(why))) => {
                Some(&why.words)
            }
            PlaygroundStepFailure::Tour
            | PlaygroundStepFailure::CopyStart(pages::chats::CopyRefusal::Core(_))
            | PlaygroundStepFailure::Accept(_)
            | PlaygroundStepFailure::Unconfirmed => None,
        }
    }
}

fn panel(root: &Domain) -> Option<&Panel> {
    if root.pages.launchpad_enabled() {
        return None;
    }
    let guide = root.playground.guide.as_ref()?;
    if scope(root)? == guide.scope { Some(&guide.panel) } else { None }
}

#[expect(clippy::manual_find, reason = "the subset searches tour names without a closure")]
fn named<'a>(playground: &'a forge::Playground, name: &[u8]) -> Option<&'a forge::PlaygroundTour> {
    for tour in &playground.tours {
        if tour.name.as_ref() == name {
            return Some(tour);
        }
    }
    None
}

fn revision(tour: &forge::PlaygroundTour) -> Option<u32> {
    Some(tour.reached.as_ref()?.revision)
}

// A reached step is numbered from one. The offer and question require visible read targets.
fn move_at(tour: &forge::PlaygroundTour) -> Option<Move> {
    let Some(reached) = &tour.reached else {
        return if tour.chat.is_none() && tour.steps.first()?.when == forge::TourWhen::Request {
            Some(Move::Send)
        } else {
            None
        };
    };
    let step = tour.steps.get(usize::from(reached.step.checked_sub(1)?))?;
    match step.when {
        forge::TourWhen::Offer => {
            let forge::TourFocus::Offer { chat, offer } = *reached.focus.as_ref()? else { return None };
            if tour.chat == Some(chat) { Some(Move::Offer { chat, offer }) } else { None }
        }
        forge::TourWhen::Question => {
            let forge::TourFocus::Need { task, message } = *reached.focus.as_ref()? else { return None };
            Some(Move::Need { task, message })
        }
        forge::TourWhen::Request
        | forge::TourWhen::Accepted
        | forge::TourWhen::ConcurrentGoals
        | forge::TourWhen::CiFailed
        | forge::TourWhen::CiPassedAgain
        | forge::TourWhen::QuestionAnswered
        | forge::TourWhen::Landed
        | forge::TourWhen::MilestoneEnded => None,
    }
}

fn offered(root: &Domain, tour: &forge::PlaygroundTour) -> Option<(Move, bool)> {
    let panel = panel(root)?;
    if root.client.link().state != Link::Live || panel.flight.is_some() || !verified_page(root) {
        return None;
    }
    let action = move_at(tour)?;
    if let Move::Need { task, message } = action
        && question_here(root, task, message)
    {
        return None;
    }
    let armed_here = match panel.result(&tour.name, revision(tour)) {
        Some(ResultOfStep::Taken { .. }) => return None,
        Some(ResultOfStep::Retry { armed_here, .. }) => *armed_here,
        None => false,
    };
    if action == Move::Send && tour.started && !armed_here {
        return None;
    }
    Some((action, armed_here))
}

fn verified_page(root: &Domain) -> bool {
    let address = root.pages.address();
    let project = root.pages.project();
    let task = if let Address::Chat { .. } = address {
        if let Some(chat) = root.pages.chat() { chat.task(&root.client) } else { None }
    } else if let Address::Task { .. } = address {
        if let Some(task) = root.pages.task() { task.document(&root.client) } else { None }
    } else if let Address::Work { .. } = address {
        if let Some(piece) = root.pages.piece() { piece.document() } else { None }
    } else if let Some(filter) = address.inbox_filter() {
        return filter.project == project;
    } else {
        return address.project().or(project) == project;
    };
    if let Some(task) = task { Some(task.project) == project } else { false }
}

pub(super) fn select(root: &mut Domain, name: Box<[u8]>) {
    if !root.playground_can_select_tour() {
        return;
    }
    let Some(panel) = panel(root) else { return };
    let Some(playground) = root.forge.playground() else { return };
    let Some(tour) = named(playground, &name) else { return };
    if tour.started || tour.reached.is_some() || tour.chat.is_some() {
        return;
    }
    if let Some(ResultOfStep::Taken { .. } | ResultOfStep::Retry { armed_here: true, .. }) = panel.result(&name, None) {
        return;
    }
    let guide = root.playground.guide.as_mut().expect("the selected tour has its guide");
    guide.panel.selected = Some(name);
    guide.open = false;
    root.playground.changed();
}

pub(super) fn take(
    root: &mut Domain,
    env: &Env<Limits>,
    scope: Scope,
    name: Box<[u8]>,
    revision: Option<u32>,
    out: &mut Queue<Request>,
) {
    let step = StepAt { name, revision };
    let Some(tour) = displayed(root, &step) else { return };
    let Some((action, armed_here)) = offered(root, tour) else { return };
    match action {
        Move::Send if armed_here => start_chat(root, env, step, out),
        Move::Send => {
            let mut child = Queue::uncapped();
            if let Some(request) = forge::playground::start_tour(
                &mut root.forge,
                env.limits.forge,
                scope.project,
                step.name.clone(),
                &mut child,
            ) {
                let key = Key { asker: Owner::Forge.asker(), number: request.raw() };
                fly(root, step, Doing::Arm { key });
                route::route_forge(root, env, &mut child, out);
            }
        }
        Move::Offer { chat, offer } => {
            let address = Address::Chat { task: chat };
            fly(root, step, Doing::ReadOffer { chat, offer });
            if root.pages.address() != &address {
                out.push(Request::Show { address, replace: false });
            }
        }
        Move::Need { task, message } => {
            let filter = address::Filter { project: Some(scope.project), ..address::Filter::ALL };
            if let Some(address) = need_address(root, filter, task, message) {
                open(root, step, address, false, out);
            } else {
                let address = Address::Inbox { filter };
                fly(root, step, Doing::ReadNeed { filter, task, message });
                if root.pages.address() != &address {
                    out.push(Request::Show { address, replace: false });
                }
            }
        }
    }
}

fn displayed<'a>(root: &'a Domain, step: &StepAt) -> Option<&'a forge::PlaygroundTour> {
    let tour = root.playground_panel_tour()?;
    if tour.name == step.name && revision(tour) == step.revision { Some(tour) } else { None }
}

fn fly(root: &mut Domain, step: StepAt, doing: Doing) {
    let guide = root.playground.guide.as_mut().expect("a tour flight has a guide");
    guide.panel.flight = Some(Flight { step, doing, superseded: false });
    root.playground.changed();
}

fn remember(root: &mut Domain, step: StepAt, result: ResultOfStep) {
    let guide = root.playground.guide.as_mut().expect("a tour result has a guide");
    guide.panel.remember(step, result);
    root.playground.changed();
}

fn open(root: &mut Domain, step: StepAt, address: Address, replace: bool, out: &mut Queue<Request>) {
    if root.pages.address() != &address {
        fly(root, step, Doing::Open { address: address.clone() });
        out.push(Request::Show { address, replace });
    }
}

fn start_chat(root: &mut Domain, env: &Env<Limits>, step: StepAt, out: &mut Queue<Request>) {
    let words = if let Some(tour) = displayed(root, &step)
        && move_at(tour) == Some(Move::Send)
    {
        tour.request.clone()
    } else {
        // If this arm succeeded, no later read alone grants permission to start its chat.
        remember(root, step, ResultOfStep::Taken { failure: None });
        return;
    };
    let mut child = Queue::uncapped();
    if let Some(key) = root.pages.start_tour_chat(env, &root.client, &words, &mut child) {
        fly(root, step, Doing::StartChat { key });
        route::route_pages(root, env, &mut child, out);
    } else {
        remember(root, step, ResultOfStep::Retry { armed_here: true, failure: PlaygroundStepFailure::Unconfirmed });
    }
}

// Use the opened detail card, not the global watch's window.
// A relay's bounded path may be omitted; its person task names the holder.
fn question_here(root: &Domain, task: u64, message: u64) -> bool {
    let Address::InboxDetail { detail: address::InboxDetail::Need(_), .. } = root.pages.address() else {
        return false;
    };
    let Some(inbox) = root.pages.inbox() else { return false };
    let Some(need) = root.pages.needs().open_all(inbox, root.forge.approvals()) else { return false };
    let direct = address::NeedKey::Task { task, at: Some(address::TaskNeed::Question(message)) };
    if need.key() == Some(direct) {
        return true;
    }
    let pages::findings::Need::Existing(need @ pages::needs::Need::Card(card)) = need else { return false };
    if let Some(ReadValue::PersonTask(person)) = &card.page
        && card.object == ObjectKey::PersonTask(person.task.task)
        && card.project == root.pages.project()
        && person.requester == Requester::Task(task)
        && let Some(relay) = pages::needs::chat_card(root, need)
    {
        return relay.question == message;
    }
    false
}

// On the way to Needs you, the watch can locate a question or its chat card.
fn need_address(root: &Domain, filter: address::Filter, task: u64, message: u64) -> Option<Address> {
    let inbox = root.pages.inbox()?;
    let Latest::Jig(Delivery::Inbox(watched)) = root.client.document(inbox.entries)?.latest? else { return None };
    let mut through_chat = None;
    for row in &watched.needs {
        if filter.project.is_some() && row.project != filter.project {
            continue;
        }
        if row.card_key() == (ObjectKey::Question { task, message }) {
            let at = address::NeedKey::Task { task, at: Some(address::TaskNeed::Question(message)) };
            return Some(Address::InboxDetail { filter, detail: address::InboxDetail::Need(at) });
        }
        if let ObjectKey::PersonTask(number) = row.card_key()
            && let Some(part) = crate::parts::need(row)
            && let Some(card) = part.card
            && card.question == message
            && let Some(holder) = part.path.as_slice().last()
            && holder.kind == w::NeedNodeKind::Chat
            && holder.task == task
        {
            let at = address::NeedKey::Task { task: number, at: Some(address::TaskNeed::PersonTask) };
            through_chat = Some(Address::InboxDetail { filter, detail: address::InboxDetail::Need(at) });
        }
    }
    through_chat
}

fn progress_need(root: &mut Domain, filter: address::Filter, task: u64, message: u64, out: &mut Queue<Request>) {
    if root.pages.address() != &(Address::Inbox { filter }) || root.client.link().state != Link::Live {
        return;
    }
    let Some(panel) = panel(root) else { return };
    let Some(flight) = &panel.flight else { return };
    if let Some(tour) = displayed(root, &flight.step)
        && move_at(tour) == Some(Move::Need { task, message })
    {
        if let Some(address) = need_address(root, filter, task, message) {
            let flight = take_flight(root);
            open(root, flight.step, address, true, out);
        } else if let Some(inbox) = root.pages.inbox()
            && inbox.known()
            && inbox.delivered(&root.client)
        {
            let flight = take_flight(root);
            remember(
                root,
                flight.step,
                ResultOfStep::Retry { armed_here: false, failure: PlaygroundStepFailure::Tour },
            );
        }
    } else {
        take_flight(root);
    }
}

/// Only an explicit press waiting for its exact chat may continue after ordinary page facts arrive.
pub(super) fn progress(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some(scope) = scope(root) else { return };
    let Some(panel) = panel(root) else { return };
    if let Some(Flight { doing: Doing::ReadNeed { filter, task, message }, .. }) = &panel.flight {
        progress_need(root, *filter, *task, *message, out);
        return;
    }
    let Some(Flight { step, doing: Doing::ReadOffer { chat, offer }, .. }) = &panel.flight else { return };
    let (chat, offer) = (*chat, *offer);
    if let Some(tour) = displayed(root, step)
        && move_at(tour) == Some(Move::Offer { chat, offer })
    {
        if root.pages.address() != &(Address::Chat { task: chat }) || root.client.link().state != Link::Live {
            return;
        }
    } else {
        take_flight(root);
        return;
    }
    let mut child = Queue::uncapped();
    match root.pages.accept_tour_offer(env, &root.client, scope.project, chat, offer, &mut child) {
        pages::TourOffer::Reading => {}
        pages::TourOffer::Stale => {
            let flight = take_flight(root);
            remember(
                root,
                flight.step,
                ResultOfStep::Retry { armed_here: false, failure: PlaygroundStepFailure::Tour },
            );
        }
        pages::TourOffer::Sent(key) => {
            let flight = take_flight(root);
            fly(root, flight.step, Doing::Accept { key, chat });
            route::route_pages(root, env, &mut child, out);
        }
    }
}

fn take_flight(root: &mut Domain) -> Flight {
    let guide = root.playground.guide.as_mut().expect("the checked flight has a guide");
    let flight = guide.panel.flight.take().expect("the checked flight is held");
    root.playground.changed();
    flight
}

pub(super) fn told(root: &mut Domain, env: &Env<Limits>, told: &Told, out: &mut Queue<Request>) -> bool {
    let (key, outcome) = match told {
        Told::Answered { key, outcome } => (*key, outcome),
        Told::Pending { key } if pending_unknown(root, *key) => (*key, &Outcome::Unknown),
        Told::Pending { .. }
        | Told::Link { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. }
        | Told::Changed { .. }
        | Told::Text { .. }
        | Told::Ended { .. }
        | Told::Page { .. } => return false,
    };
    let Some(guide) = &root.playground.guide else { return false };
    let Some(flight) = &guide.panel.flight else { return false };
    match flight.doing {
        Doing::Arm { key: waiting } | Doing::StartChat { key: waiting } | Doing::Accept { key: waiting, .. }
            if waiting == key => {}
        Doing::Arm { .. }
        | Doing::StartChat { .. }
        | Doing::Accept { .. }
        | Doing::ReadOffer { .. }
        | Doing::ReadNeed { .. }
        | Doing::Open { .. } => return false,
    }
    let flight = take_flight(root);
    if flight.superseded || panel(root).is_none() {
        remember(root, flight.step, ResultOfStep::Taken { failure: None });
        return true;
    }
    match flight.doing {
        Doing::Arm { .. } => arm_answer(root, env, flight.step, outcome, out),
        Doing::StartChat { .. } => chat_answer(root, env, flight.step, outcome, out),
        Doing::Accept { .. } => accept_answer(root, env, flight.step, outcome),
        Doing::ReadOffer { .. } | Doing::ReadNeed { .. } | Doing::Open { .. } => {
            unreachable!("page reads and navigation have no write key")
        }
    }
    true
}

fn pending_unknown(root: &Domain, key: Key) -> bool {
    if let Some(pending) = root.client.pending(key) { pending.progress == jig_client::Progress::Unknown } else { false }
}

fn arm_answer(root: &mut Domain, env: &Env<Limits>, step: StepAt, outcome: &Outcome, out: &mut Queue<Request>) {
    let answer = forge::family::outcome(outcome, env.limits.forge);
    if answer == Some(w::Outcome::TourStarted) {
        start_chat(root, env, step, out);
    } else if displayed(root, &step).is_none() {
        remember(root, step, ResultOfStep::Taken { failure: None });
    } else if answer == Some(w::Outcome::TourRefused) {
        remember(root, step, ResultOfStep::Taken { failure: Some(PlaygroundStepFailure::Tour) });
    } else {
        record_unconfirmed(root, step, outcome, false);
    }
}

fn chat_answer(root: &mut Domain, env: &Env<Limits>, step: StepAt, outcome: &Outcome, out: &mut Queue<Request>) {
    use pages::chats::CopyStartAnswer;
    match pages::chats::copy_start_answer(outcome, &env.limits) {
        CopyStartAnswer::Started(task) => {
            let follow = if let Some(tour) = root.playground_panel_tour()
                && tour.name == step.name
            {
                tour.chat == Some(task) || move_at(tour) == Some(Move::Send)
            } else {
                false
            };
            if follow {
                open(
                    root,
                    StepAt { name: step.name.clone(), revision: step.revision },
                    Address::Chat { task },
                    false,
                    out,
                );
            }
            remember(root, step, ResultOfStep::Taken { failure: None });
        }
        CopyStartAnswer::Refused(why) => remember(
            root,
            step,
            ResultOfStep::Retry { armed_here: true, failure: PlaygroundStepFailure::CopyStart(why) },
        ),
        CopyStartAnswer::Other(outcome) => record_unconfirmed(root, step, &outcome, true),
    }
}

fn accept_answer(root: &mut Domain, env: &Env<Limits>, step: StepAt, outcome: &Outcome) {
    use pages::chat::Accepted;
    let result = match pages::chat::accept_answer(outcome, env.limits.forge) {
        Accepted::Started { .. } | Accepted::Landing { .. } => ResultOfStep::Taken { failure: None },
        answer @ Accepted::Refused(
            w::LandRefusal::Superseded(_)
            | w::LandRefusal::NoOffer
            | w::LandRefusal::Retired
            | w::LandRefusal::Started(_)
            | w::LandRefusal::Ended
            | w::LandRefusal::Landing(_)
            | w::LandRefusal::Landed
            | w::LandRefusal::NotLanded,
        ) => ResultOfStep::Taken { failure: Some(PlaygroundStepFailure::Accept(answer)) },
        answer @ (Accepted::Refused(_) | Accepted::CoreRefused(_)) => {
            ResultOfStep::Retry { armed_here: false, failure: PlaygroundStepFailure::Accept(answer) }
        }
        Accepted::Asked | Accepted::Lost => return record_unconfirmed(root, step, outcome, false),
    };
    remember(root, step, result);
}

fn record_unconfirmed(root: &mut Domain, step: StepAt, outcome: &Outcome, armed_here: bool) {
    let result = match outcome {
        Outcome::Limit
        | Outcome::Held
        | Outcome::Unsent
        | Outcome::Full { .. }
        | Outcome::Answered(jig_client::Answered::Jig(jig_client::contract::Answer::Refused { .. })) => {
            ResultOfStep::Retry { armed_here, failure: PlaygroundStepFailure::Unconfirmed }
        }
        Outcome::Answered(_) | Outcome::NotKept | Outcome::Unknown | Outcome::Unconfirmed | Outcome::Lost => {
            ResultOfStep::Taken { failure: Some(PlaygroundStepFailure::Unconfirmed) }
        }
    };
    remember(root, step, result);
}

pub(super) fn navigating(root: &mut Domain, to: Option<&Address>) {
    let same_page = to == Some(root.pages.address());
    if let Some(address) = to {
        let project = if let Some(filter) = address.inbox_filter() { filter.project } else { address.project() };
        if let Some(project) = project
            && let Some(guide) = &mut root.playground.guide
            && project != guide.scope.project
        {
            clear_authority(&mut guide.panel);
        }
    }
    let Some(guide) = &mut root.playground.guide else { return };
    let Some(flight) = &mut guide.panel.flight else { return };
    match flight.doing {
        Doing::ReadOffer { chat, .. } | Doing::Accept { chat, .. } if to == Some(&Address::Chat { task: chat }) => {
            return;
        }
        Doing::Open { ref address } if to == Some(address) => return,
        Doing::ReadNeed { filter, .. } if to == Some(&Address::Inbox { filter }) => return,
        Doing::Arm { .. } | Doing::StartChat { .. } | Doing::Accept { .. } if !same_page && !flight.superseded => {
            flight.superseded = true;
        }
        Doing::ReadOffer { .. } | Doing::ReadNeed { .. } | Doing::Open { .. } if !same_page => {
            guide.panel.flight = None;
        }
        Doing::Arm { .. }
        | Doing::StartChat { .. }
        | Doing::ReadOffer { .. }
        | Doing::Accept { .. }
        | Doing::ReadNeed { .. }
        | Doing::Open { .. } => return,
    }
    root.playground.changed();
}

fn clear_authority(panel: &mut Panel) {
    panel.draft = None;
    for entry in panel.settled.iter_mut() {
        if let ResultOfStep::Retry { armed_here: true, .. } = entry.result {
            entry.result = ResultOfStep::Taken { failure: None };
        }
    }
}

pub(super) fn left_scope(root: &mut Domain) {
    if let Some(guide) = &mut root.playground.guide {
        clear_authority(&mut guide.panel);
    }
    navigating(root, None);
}

pub(super) fn will_navigate(root: &mut Domain, next: &Address) {
    let Some(guide) = &mut root.playground.guide else { return };
    let Some(flight) = &guide.panel.flight else { return };
    let keeps_words = match flight.doing {
        Doing::Open { ref address } => next == address,
        Doing::ReadOffer { chat, .. } => *next == (Address::Chat { task: chat }),
        Doing::ReadNeed { filter, .. } => *next == (Address::Inbox { filter }),
        Doing::Arm { .. } | Doing::StartChat { .. } | Doing::Accept { .. } => false,
    };
    if keeps_words && let Some((words, beyond)) = root.pages.take_new_chat_words() {
        guide.panel.draft = Some(Draft { words, beyond });
    }
}

pub(super) fn navigated(root: &mut Domain) {
    let current = scope(root);
    let Some(guide) = &mut root.playground.guide else { return };
    if Some(guide.scope) != current {
        return;
    }
    if let Some(Flight { doing: Doing::Open { address }, .. }) = &guide.panel.flight
        && address == root.pages.address()
    {
        guide.panel.flight = None;
        root.playground.changed();
    }
    if root.pages.address() == &Address::NewChat
        && let Some(guide) = &mut root.playground.guide
        && let Some(draft) = guide.panel.draft.take()
    {
        root.pages.restore_new_chat_words(draft.words, draft.beyond);
    }
}
