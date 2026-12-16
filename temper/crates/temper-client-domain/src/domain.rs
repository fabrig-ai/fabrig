//! Temper's pages and forge share one durable jig client.
use crate::{Event, Limits, Request, forge, route};
use skein_lib::{Env, Map, Queue, Rng, Time};
/// Pages held back from every build (temper/docs/design/client/root.md, 1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreleased {
    pub remembered: bool,
    pub told: bool,
}
impl Unreleased {
    pub const NONE: Self = Self { remembered: false, told: false };

    pub(crate) fn hides(self, address: &crate::Address) -> bool {
        (!self.remembered && *address == crate::Address::Remembered) || (!self.told && *address == crate::Address::Told)
    }
}

#[derive(Debug)]
pub struct Domain {
    unreleased: Unreleased,
    zone_minutes: i32,
    pub(crate) copy: crate::copy::Copy,
    pub(crate) pages: crate::pages::Pages,
    pub(crate) forge: forge::Side,
    pub(crate) terminal_change: crate::terminal_change::Read,
    pub(crate) playground: crate::playground::State,
    pub(crate) playground_restart: crate::playground_restart::Restart,
    pub(crate) client: jig_client::Client,
    pub(crate) home_watches: Map<jig_client::Handle, jig_client::Watchable>,
    pub(crate) unlinked: bool,
    pub(crate) tab: Option<jig_client::Key>,
    pub(crate) tab_revision: u64,
    pub(crate) authorization: Option<crate::authorize::Authorization>,
    pub(crate) authorizing: crate::authorize::Flight,
    pub(crate) authorization_revision: u64,
    pub(crate) approval: Option<crate::approve::Page>,
    pub(crate) approving: crate::approve::Flight,
    pub(crate) approval_revision: u64,
    pub(crate) asked: Option<crate::asked::State>,
    pub(crate) asked_port: Option<u16>,
    pub(crate) asked_secret: Option<skein_lib::Secret>,
    pub(crate) signed_out: bool,
    pub(crate) terminal: crate::pages::accounts::terminal_login::Terminal,
}
#[must_use]
pub fn new(limits: &Limits, seed: u64) -> Domain {
    build(limits, seed, Kind::Linked)
}
#[must_use]
pub fn unlinked(limits: &Limits, seed: u64) -> Domain {
    build(limits, seed, Kind::Unlinked)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Linked,
    Unlinked,
    Terminal,
}

fn build(limits: &Limits, seed: u64, kind: Kind) -> Domain {
    let unlinked = kind == Kind::Unlinked;
    assert!(crate::valid(limits), "root capacities are checked");
    let mut rng = Rng::new(seed);
    let client = if unlinked {
        jig_client::Client::unlinked(&limits.client, rng.next_u64())
    } else {
        jig_client::Client::new(&limits.client, rng.next_u64())
    }
    .expect("checked client limits");
    Domain {
        unreleased: Unreleased::NONE,
        zone_minutes: 0,
        copy: crate::copy::Copy::new(),
        pages: crate::pages::Pages::seeded(rng.next_u64()),
        terminal_change: crate::terminal_change::Read::new(),
        forge: if kind == Kind::Terminal {
            forge::Side::without_playground(&limits.forge, rng.next_u64())
        } else {
            forge::Side::new(&limits.forge, rng.next_u64())
        },
        playground: crate::playground::State::new(),
        playground_restart: crate::playground_restart::Restart::new(),
        client,
        home_watches: Map::with_capacity(limits.client.domain.handles),
        unlinked,
        tab: None,
        tab_revision: 0,
        authorization: None,
        authorizing: crate::authorize::Flight::Idle,
        authorization_revision: 0,
        approval: None,
        approving: crate::approve::Flight::Idle,
        approval_revision: 0,
        asked: None,
        asked_port: None,
        asked_secret: None,
        signed_out: false,
        terminal: crate::pages::accounts::terminal_login::Terminal::new(),
    }
}
impl Domain {
    #[must_use]
    pub fn terminal_change(&self) -> Option<u64> {
        Some(self.terminal_change.subject()?.task)
    }
    #[must_use]
    pub fn terminal_change_depth(&self) -> u32 {
        self.terminal_change.depth()
    }
    #[must_use]
    pub const fn terminal_change_refused(&self) -> Option<u64> {
        self.terminal_change.refused
    }
    #[must_use]
    pub fn terminal_change_task(&self) -> Option<&jig_client::contract::Task> {
        self.terminal_change.document(&self.client)
    }

    /// A native TUI session reads ordinary projects, not the browser's playground tours.
    #[must_use]
    pub fn for_terminal(limits: &Limits, seed: u64) -> Self {
        build(limits, seed, Kind::Terminal)
    }

    #[must_use]
    pub const fn unreleased(&self) -> Unreleased {
        self.unreleased
    }

    /// Select unreleased pages before starting a test or a gallery sample.
    pub fn release_for_tests(&mut self, unreleased: Unreleased) {
        self.unreleased = unreleased;
    }

    /// The offered terminal's current login (client/tui/box.md, Lending its terminal).
    #[must_use]
    pub fn terminal_login(&self) -> Option<&jig_client::contract::TerminalLogin> {
        self.terminal.login(&self.client)
    }
    /// A refused delivery to the offered terminal's login watch.
    #[must_use]
    pub fn terminal_login_too_large(&self) -> Option<jig_client::TooLarge> {
        self.terminal.too_large(&self.client)
    }
    /// The approval page (client/pages/README.md, The approval page).
    #[must_use]
    pub const fn approval(&self) -> Option<&crate::approve::Page> {
        self.approval.as_ref()
    }
    /// A native client's ask (client/sign-in.md, 1.1).
    #[must_use]
    pub const fn asked(&self) -> Option<crate::asked::State> {
        self.asked
    }
    #[must_use]
    pub const fn copy_label(&self) -> crate::copy::Label {
        self.copy.label()
    }
    /// Select display summaries for chat and talk reads, before the first navigation.
    pub fn enable_chat_thinking(&mut self) {
        self.pages.enable_chat_thinking();
    }

    /// Minutes east of universal time: the shell's input (temper/docs/design/client/view.md, 6).
    #[must_use]
    pub const fn zone_minutes(&self) -> i32 {
        self.zone_minutes
    }
    /// Set the shell's zone before its first event (temper/docs/design/client/web/shell.md, 1).
    pub fn set_zone_minutes(&mut self, zone_minutes: i32) {
        self.zone_minutes = zone_minutes;
    }

    /// The open project's live or ended goals or milestones (temper/docs/design/client/pages/milestone.md, 1).
    #[must_use]
    pub fn has_goals(&self, project: u32) -> bool {
        self.pages.has_goals(&self.client, project)
    }
    #[must_use]
    pub const fn authorization(&self) -> Option<&crate::authorize::Authorization> {
        self.authorization.as_ref()
    }
    #[must_use]
    pub const fn signed_out(&self) -> bool {
        self.signed_out
    }
    #[must_use]
    pub const fn pages(&self) -> &crate::pages::Pages {
        &self.pages
    }

    /// Use the launchpad as the terminal's destination for a held new-chat draft.
    #[must_use]
    pub fn launchpad_chat_prefill(&mut self) -> Option<crate::Address> {
        self.pages.launchpad_chat_prefill()
    }
    /// Take the answer the terminal will show on its quiet line.
    #[must_use]
    pub fn take_dial_toast(&mut self) -> Option<crate::pages::needs::Toasted> {
        self.pages.take_dial_toast()
    }
    /// Take the Config switch's answer for the terminal's notice.
    #[must_use]
    pub fn take_status_agent_answer(&mut self) -> Option<crate::pages::status_agent::Answer> {
        self.pages.take_status_agent_answer()
    }
    /// Take the confinement switch's answer for the terminal's notice.
    #[must_use]
    pub fn take_run_confinement_answer(&mut self) -> Option<crate::pages::run_confinement::Answer> {
        self.pages.take_run_confinement_answer()
    }
    #[must_use]
    pub const fn client(&self) -> &jig_client::Client {
        &self.client
    }
    #[must_use]
    pub const fn forges(&self) -> &forge::forges::State {
        self.forge.forges()
    }
    #[must_use]
    pub const fn forge(&self) -> &forge::Side {
        &self.forge
    }
    #[must_use]
    pub const fn forge_number(&self) -> u16 {
        temper_client_protocol_wire::number(temper_client_protocol_wire::Owner::Forge)
    }
}
pub fn step(root: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    let before = shown(root);
    route::event(root, env, event, out);
    route::welcome_progress(root, env, out);
    route::welcome_model_progress(root, out);
    route::playground_progress(root, env, out);
    if root.playground_restart_held() {
        welcome(root, out);
        return;
    }
    route::ways_progress(root, env, out);
    crate::authorize::progress(root, env, out);
    crate::approve::progress(root, env, out);
    crate::asked::progress(root);
    welcome(root, out);
    finish_routing(root, env, out, before);
}
pub fn fire(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let before = shown(root);
    root.copy.fire(env.now);
    let mut client = Queue::uncapped();
    if root.unlinked {
        root.client.fire_unlinked(env.now, env.wall, &mut client);
        route::route_unlinked(root, env, &mut client, out);
    } else {
        let mut client = Queue::uncapped();
        root.client.fire(env.now, env.wall, &mut client);
        route::route_client(root, env, &mut client, out);
    }
    route::fire_pages(root, env, out);
    route::fire_playground(root, env, out);
    route::welcome_progress(root, env, out);
    route::welcome_model_progress(root, out);
    route::playground_progress(root, env, out);
    if root.playground_restart_held() {
        welcome(root, out);
        return;
    }
    route::ways_progress(root, env, out);
    crate::authorize::progress(root, env, out);
    crate::approve::progress(root, env, out);
    crate::asked::progress(root);
    welcome(root, out);
    finish_routing(root, env, out, before);
}
/// Settle once after routing the iteration (jig/docs/design/client/domain/root.md, 3).
pub fn settle(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let before = shown(root);
    let mut client = Queue::uncapped();
    root.client.settle(env.now, env.wall, &mut client);
    route::route_client(root, env, &mut client, out);
    finish_routing(root, env, out, before);
}

fn finish_routing(root: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>, before: u64) {
    if crate::playground_restart::parked(root) {
        return;
    }
    route::admit_home_watches(root, env, out);
    let mut routed = route::Routed { root, out };
    if shown(routed.root) != before {
        crate::pages::home::dashboard::refresh(&mut routed, env.now);
    }
    crate::pages::read_ahead(&mut routed, env);
}

#[must_use]
pub fn next_deadline(root: &Domain) -> Option<Time> {
    [
        root.copy.next_deadline(),
        crate::approve::next_deadline(root),
        crate::pages::next_deadline(&root.pages),
        root.client.next_deadline(),
        forge::playground::next_deadline(&root.forge),
    ]
    .into_iter()
    .flatten()
    .min()
}
/// Reclaim only after every child's tells have been routed.
pub fn take(root: &mut Domain, _env: &Env<Limits>, _out: &mut Queue<Request>) {
    root.client.reclaim();
    forge::reclaim(&mut root.forge);
}
#[must_use]
pub fn shown(root: &Domain) -> u64 {
    let count = crate::pages::shown(&root.pages);
    count
        .checked_add(forge::shown(&root.forge))
        .expect("forge shown count fits")
        .checked_add(root.terminal_change.revision)
        .expect("change read revision fits")
        .checked_add(root.copy.shown)
        .expect("copy shown count fits")
        .checked_add(root.authorization_revision)
        .expect("authorization revision fits")
        .checked_add(root.approval_revision)
        .expect("approval revision fits")
        .checked_add(root.tab_revision)
        .expect("tab revision fits")
        .checked_add(root.playground.shown)
        .expect("playground revision fits")
        .checked_add(root.playground_restart.shown())
        .expect("playground restart revision fits")
}

fn welcome(root: &mut Domain, out: &mut Queue<Request>) {
    if root.authorization.is_some() || root.approval.is_some() {
        return;
    }
    if let crate::Address::Welcome { .. } = root.pages.address()
        && let Some(deployment) = root.forge.deployment()
        && !deployment.welcome
    {
        if !root.playground_restart_held() {
            out.push(Request::Show {
                address: crate::Address::Inbox { filter: crate::address::Filter::ALL },
                replace: true,
            });
        }
        return;
    }
    let crate::Address::Welcome { step: crate::Step::Welcome | crate::Step::WelcomeAsked } = root.pages.address()
    else {
        return;
    };
    let Some(page) = root.pages.welcome() else { return };
    if page.decided {
        return;
    }
    if let Some(state) = crate::pages::welcome::decision(root) {
        root.pages.decide_welcome();
        if root.playground_restart_held() {
            // The replacement worker uses the same decision to recognize its offer, not to navigate.
            return;
        }
        let address = match state {
            crate::pages::welcome::FirstRun::Empty => return,
            crate::pages::welcome::FirstRun::Unfinished { step } => {
                if *root.pages.address() == (crate::Address::Welcome { step: crate::Step::WelcomeAsked }) {
                    return;
                }
                crate::Address::Welcome { step }
            }
            crate::pages::welcome::FirstRun::Whole => crate::Address::Chats { filter: crate::ChatsFilter::All },
        };
        out.push(Request::Show { address, replace: true });
    }
}

impl crate::pages::Root for Domain {
    fn pages(&self) -> &crate::pages::Pages {
        Domain::pages(self)
    }
    fn client(&self) -> &jig_client::Client {
        Domain::client(self)
    }
    fn forge(&self) -> &forge::Side {
        Domain::forge(self)
    }
    fn forges(&self) -> &forge::forges::State {
        Domain::forges(self)
    }
    fn zone_minutes(&self) -> i32 {
        Domain::zone_minutes(self)
    }
}
