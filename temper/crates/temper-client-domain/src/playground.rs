//! Playground controls (temper/docs/design/client/forge/family.md, 7 and 7.1;
//! temper/docs/design/client/tui/box.md, 6).
use crate::{Address, Domain, Limits, PlaygroundAct, Request, Step, forge, owner::Owner, pages, route};
use alloc::boxed::Box;
use jig_client::{Handle, Key, Link, Told};
use skein_lib::{Env, Queue};
use temper_client_protocol_wire::v1 as w;

#[derive(Debug)]
pub(crate) struct State {
    setup: Setup,
    guide: Option<Guide>,
    draft: Option<Draft>,
    private_page: bool,
    pub(crate) shown: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Setup {
    Idle,
    Starting { party: u64, replace: bool },
    Restarting { party: u64 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Scope {
    party: u64,
    project: u32,
}

#[derive(Debug)]
struct Guide {
    scope: Scope,
    open: bool,
    reached: Option<u32>,
    arm: Arm,
}

#[derive(Debug)]
enum Arm {
    Idle,
    Sent { key: Key, words: Box<[u8]> },
    Opening { words: Box<[u8]> },
    LaunchpadAnswer(LaunchpadTourReply),
    Failed,
}

/// The acknowledgement of an arm from the native launchpad, not a chat start.
#[derive(Debug)]
pub enum LaunchpadTourReply {
    Draft { words: Box<[u8]> },
    Refused,
}

#[derive(Debug)]
struct Draft {
    scope: Scope,
    composer: Handle,
}

impl State {
    pub(crate) const fn new() -> Self {
        Self { setup: Setup::Idle, guide: None, draft: None, private_page: false, shown: 0 }
    }

    fn changed(&mut self) {
        self.shown = self.shown.checked_add(1).expect("playground shown count fits");
    }
}

impl Domain {
    /// The welcome holds its cards until the start fails or the playground can open.
    #[must_use]
    pub fn playground_start_busy(&self) -> bool {
        !self.forge.leaving()
            && self.forge.playground_failure().is_none()
            && (self.forge.playground_starting() || starting_here(self))
    }

    /// The running playground's project, while it belongs to this person.
    #[must_use]
    pub fn playground_project(&self) -> Option<u32> {
        let project = running_project(self)?;
        Some(member_scope(self, project)?.project)
    }

    /// The launchpad waits for at most one keyed arm at a time.
    #[must_use]
    pub fn launchpad_tour_pending(&self) -> bool {
        if !self.pages.launchpad_enabled() {
            return false;
        }
        let Some(guide) = &self.playground.guide else { return false };
        match guide.arm {
            Arm::Sent { .. } => true,
            Arm::Idle | Arm::Opening { .. } | Arm::LaunchpadAnswer(_) | Arm::Failed => false,
        }
    }

    /// The host owns the native box: it takes the reply and decides whether that box still stands.
    #[must_use]
    pub fn take_launchpad_tour_reply(&mut self) -> Option<LaunchpadTourReply> {
        let guide = self.playground.guide.as_mut()?;
        if let Arm::LaunchpadAnswer(_) = guide.arm {
            let Arm::LaunchpadAnswer(reply) = core::mem::replace(&mut guide.arm, Arm::Idle) else {
                unreachable!("the launchpad arm answered")
            };
            return Some(reply);
        }
        None
    }

    /// Whether this client offers the playground guide on the current page.
    #[must_use]
    pub fn playground_guide_open(&self) -> bool {
        let Some(guide) = &self.playground.guide else { return false };
        guide.open && scope(self) == Some(guide.scope)
    }

    /// The featured tour is the read's highest reached revision, not the last button pressed.
    #[must_use]
    pub fn playground_tour(&self) -> Option<&forge::PlaygroundTour> {
        scope(self)?;
        featured(self.forge.playground()?)
    }

    /// The guide's last arm did not succeed.
    #[must_use]
    pub fn playground_tour_failed(&self) -> bool {
        let Some(guide) = &self.playground.guide else { return false };
        let Arm::Failed = guide.arm else { return false };
        scope(self) == Some(guide.scope)
    }
}

fn featured(playground: &forge::Playground) -> Option<&forge::PlaygroundTour> {
    let mut latest = None;
    let mut revision = None;
    for tour in &playground.tours {
        if let Some(reached) = &tour.reached
            && Some(reached.revision) > revision
        {
            revision = Some(reached.revision);
            latest = Some(tour);
        }
    }
    latest
}

fn featured_revision(playground: &forge::Playground) -> Option<u32> {
    Some(featured(playground)?.reached.as_ref()?.revision)
}

fn person(root: &Domain) -> Option<&jig_client::contract::Me> {
    if root.signed_out {
        return None;
    }
    pages::accounts::current_me(&root.client)
}

fn running_project(root: &Domain) -> Option<u32> {
    if root.forge.leaving() || !root.forge.playground_running() {
        return None;
    }
    root.forge.playground()?.project
}

fn scope(root: &Domain) -> Option<Scope> {
    if !root.playground.private_page {
        return None;
    }
    if let Address::Welcome { .. } | Address::AllHome = root.pages.address() {
        return None;
    }
    let project = running_project(root)?;
    if root.pages.project() != Some(project) {
        return None;
    }
    member_scope(root, project)
}

fn member_scope(root: &Domain, project: u32) -> Option<Scope> {
    let me = person(root)?;
    for row in &me.projects {
        if row.project == project {
            return Some(Scope { party: me.party.number, project });
        }
    }
    None
}

pub(crate) fn in_project(root: &Domain) -> bool {
    scope(root).is_some()
}

pub(crate) fn page(root: &mut Domain, private: bool) {
    root.playground.private_page = private;
}

fn starting_here(root: &Domain) -> bool {
    match root.playground.setup {
        Setup::Starting { party, .. } => {
            let Some(me) = person(root) else { return false };
            me.party.number == party
        }
        Setup::Idle | Setup::Restarting { .. } => false,
    }
}

pub(crate) fn start(root: &mut Domain, env: &Env<Limits>, retry: bool, out: &mut Queue<Request>) {
    if !root.playground.private_page || root.playground_start_busy() {
        return;
    }
    let Some(me) = person(root) else { return };
    let party = me.party.number;
    if retry {
        if root.forge.playground_failure().is_none() {
            return;
        }
    } else if pages::welcome::playground_offered(root) != Some(true) {
        return;
    }
    setup(root, env, party, out);
}

fn setup(root: &mut Domain, env: &Env<Limits>, party: u64, out: &mut Queue<Request>) {
    if root.forge.playground_request().is_some() {
        return;
    }
    route::forge(root, env, forge::Event::Act { act: forge::Act::StartPlayground }, out);
    if root.forge.playground_request().is_some() {
        let wait = if let Address::Welcome { step: Step::Welcome | Step::WelcomeAsked } = root.pages.address() {
            None
        } else {
            Some(Address::Welcome { step: Step::WelcomeAsked })
        };
        // Home replaces only the welcome entry made for this start.
        root.playground.setup = Setup::Starting { party, replace: wait.is_some() };
        if let Some(address) = wait {
            out.push(Request::Show { address, replace: false });
        }
    }
}

pub(crate) fn reset(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    discard(root);
    let setup_intent = core::mem::replace(&mut root.playground.setup, Setup::Idle);
    if let Setup::Restarting { party } = setup_intent {
        if let Some(me) = person(root)
            && me.party.number == party
        {
            setup(root, env, party, out);
        }
    } else {
        out.push(Request::Show { address: Address::Welcome { step: Step::Forge { forge: None } }, replace: false });
    }
}

pub(crate) fn act(root: &mut Domain, env: &Env<Limits>, act: PlaygroundAct, out: &mut Queue<Request>) {
    let Some(scope) = scope(root) else { return };
    match act {
        PlaygroundAct::OpenGuide => visible(root, true),
        PlaygroundAct::CloseGuide => visible(root, false),
        PlaygroundAct::StartTour { name } => arm(root, env, scope, name, out),
        PlaygroundAct::StartOver => {
            root.playground.setup = Setup::Restarting { party: scope.party };
            route::forge(root, env, forge::Event::Act { act: forge::Act::EndPlayground }, out);
        }
    }
}

fn visible(root: &mut Domain, open: bool) {
    if let Some(guide) = &mut root.playground.guide
        && guide.open != open
    {
        guide.open = open;
        root.playground.changed();
    }
}

fn arm(root: &mut Domain, env: &Env<Limits>, scope: Scope, name: Box<[u8]>, out: &mut Queue<Request>) {
    if root.pages.launchpad_enabled()
        && (root.pages.address() != &(Address::Home { project: scope.project })
            || root.client.link().state != Link::Live)
    {
        return;
    }
    let Some(guide) = &mut root.playground.guide else { return };
    if let Arm::Sent { .. } | Arm::Opening { .. } | Arm::LaunchpadAnswer(_) = guide.arm {
        return;
    }
    let Some(playground) = root.forge.playground() else { return };
    for tour in &playground.tours {
        if tour.name == name && !tour.started {
            let words = tour.request.clone();
            let mut child = Queue::uncapped();
            let Some(request) =
                forge::playground::start_tour(&mut root.forge, env.limits.forge, scope.project, name, &mut child)
            else {
                return;
            };
            guide.arm = Arm::Sent { key: Key { asker: Owner::Forge.asker(), number: request.raw() }, words };
            root.playground.changed();
            route::route_forge(root, env, &mut child, out);
            return;
        }
    }
}

pub(crate) fn told(root: &mut Domain, env: &Env<Limits>, told: &Told, out: &mut Queue<Request>) -> bool {
    let Told::Answered { key, outcome } = told else { return false };
    let current = scope(root);
    let Some(guide) = &mut root.playground.guide else { return false };
    let Arm::Sent { key: waiting, .. } = &guide.arm else { return false };
    if waiting != key {
        return false;
    }
    let Arm::Sent { words, .. } = core::mem::replace(&mut guide.arm, Arm::Idle) else {
        unreachable!("the keyed arm was sent")
    };
    if current == Some(guide.scope) {
        let started = forge::family::outcome(outcome, env.limits.forge) == Some(w::Outcome::TourStarted);
        if root.pages.launchpad_enabled() {
            let reply = if started { LaunchpadTourReply::Draft { words } } else { LaunchpadTourReply::Refused };
            guide.arm = Arm::LaunchpadAnswer(reply);
        } else if started {
            guide.arm = Arm::Opening { words };
            guide.open = false;
            if root.pages.address() != &Address::NewChat {
                out.push(Request::Show { address: Address::NewChat, replace: false });
            }
        } else {
            guide.arm = Arm::Failed;
            guide.open = true;
        }
        root.playground.changed();
    }
    true
}

fn discard(root: &mut Domain) {
    if root.playground.guide.take().is_some() {
        root.playground.changed();
    }
    discard_draft(root);
}

fn discard_draft(root: &mut Domain) {
    if let Some(draft) = root.playground.draft.take() {
        root.pages.clear_new_chat_draft(draft.composer);
    }
}

/// A project switch can supersede an arm before the shell acknowledges navigation.
pub(crate) fn navigating(root: &mut Domain, address: &Address) {
    if let Some(project) = address.project()
        && let Some(guide) = &mut root.playground.guide
        && project != guide.scope.project
    {
        guide.arm = Arm::Idle;
    }
}

/// Supersede the requested composer if a different page arrived instead.
pub(crate) fn navigated(root: &mut Domain) {
    if root.pages.address() != &Address::NewChat
        && let Some(guide) = &mut root.playground.guide
        && let Arm::Opening { .. } = guide.arm
    {
        guide.arm = Arm::Idle;
    }
}

pub(crate) fn progress(root: &mut Domain, limits: &Limits, out: &mut Queue<Request>) {
    if root.signed_out || root.client.link().state == Link::SignedOut {
        root.playground.setup = Setup::Idle;
        discard(root);
        return;
    }
    match root.playground.setup {
        Setup::Starting { party, replace } => {
            let superseded = if let Some(me) = person(root) { me.party.number != party } else { false };
            if superseded
                || root.forge.leaving()
                || root.forge.playground_failure().is_some()
                || (!root.forge.playground_starting()
                    && !root.forge.playground_running()
                    && !root.forge.playground_read_pending())
            {
                root.playground.setup = Setup::Idle;
                root.playground.changed();
            } else if starting_here(root)
                && let Some(project) = running_project(root)
                && pages::select_playground(&mut root.pages, &root.client, project)
            {
                root.playground.setup = Setup::Idle;
                root.playground.changed();
                out.push(Request::Show { address: Address::Home { project }, replace });
            }
        }
        Setup::Restarting { .. } if !root.forge.leaving() => root.playground.setup = Setup::Idle,
        Setup::Idle | Setup::Restarting { .. } => {}
    }
    guide_progress(root, limits);
}

fn guide_progress(root: &mut Domain, limits: &Limits) {
    let current = scope(root);
    if let Some(draft) = &root.playground.draft {
        if Some(draft.scope) != current {
            discard_draft(root);
        } else if let Address::NewChat | Address::Chats { .. } = root.pages.address() {
            // These two ordinary pages share the composer.
        } else {
            discard_draft(root);
        }
    }
    let Some(scope) = current else {
        if let Some(guide) = &mut root.playground.guide {
            guide.arm = Arm::Idle;
        }
        return;
    };
    let reached = match root.forge.playground() {
        Some(playground) => featured_revision(playground),
        None => None,
    };
    let Some(guide) = &mut root.playground.guide else {
        show_arrival(root, scope, reached);
        return;
    };
    if guide.scope != scope {
        show_arrival(root, scope, reached);
        return;
    }
    let opened = reached > guide.reached;
    if opened {
        guide.reached = reached;
        guide.open = true;
    }
    if root.pages.address() == &Address::NewChat
        && let Arm::Opening { .. } = guide.arm
    {
        let Arm::Opening { words } = core::mem::replace(&mut guide.arm, Arm::Idle) else {
            unreachable!("the arm requested this composer")
        };
        if let Some(composer) = root.pages.prefill_new_chat(scope.project, words, limits) {
            root.playground.draft = Some(Draft { scope, composer });
        }
    }
    if opened {
        root.playground.changed();
    }
}

fn show_arrival(root: &mut Domain, scope: Scope, reached: Option<u32>) {
    root.playground.guide = Some(Guide { scope, open: true, reached, arm: Arm::Idle });
    root.playground.changed();
}
