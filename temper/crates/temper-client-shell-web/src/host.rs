//! One client host shared by the browser and the journeys' replay (client/web/journeys.md, 2).
use crate::{PlaygroundEntry, limits, records};
use jig_client_protocol_http::Heard as Above;
use jig_client_shell_web::adapter::{Asked, Heard};
use skein_lib::{Env, List, Queue, Secret, Time, Wall};
use skein_ui::{Act, NodeId, Patch};
use skein_ui_web::{Look, mapping::Primary, page::Page};
use temper_client_domain::{
    self as root, Address, Event, Place, Request,
    address::{Filter, parse, print, project_name},
    pages::terminal::{Look as PageLook, Night},
};
use temper_client_view as view;

mod files;
pub use files::{FileAct, FileReport};

/// One report of a turn, as the shell gives it to the host (client/web/journeys.md, 2).
pub enum Report {
    Push(root::pages::told::Report),
    Screen(skein_ui_web::screen::Report),
    Copied { token: u32, written: root::copy::Written },
    File(FileReport),
    Start,
    Due,
    TabRefused,
    Act { node: NodeId, act: Act },
    Place { path: Box<[u8]> },
    Returned { path: Box<[u8]> },
    Heard(Heard),
    Visibility(skein_ui_web::hidden::Report),
    Carried { reports: Vec<skein_ui_web::transport::Carried>, writes: u32 },
}

impl Report {
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn returning(&self) -> bool {
        matches!(self, Self::Place { .. } | Self::Returned { .. })
    }
}

/// A sign-in's tab, carried before the transport (client/web/shell.md, 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabAct {
    Open { words: Box<[u8]> },
    Point { to: Box<[u8]> },
    Close,
}

/// What a history move does to the viewport (client/web/addresses.md, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewport {
    Top,
    Restore,
    Keep,
    InPlace,
}

/// What the host asks after one report.
#[derive(Debug, Default)]
pub struct Duties {
    pub push: Vec<root::pages::told::Duty>,
    pub screen: Option<bool>,
    pub keep_look: Option<Box<[u8]>>,
    pub tab: Vec<TabAct>,
    pub copy: Option<(u32, Box<[u8]>)>,
    pub files: Vec<FileAct>,
    pub asked: Vec<Asked>,
    pub writes: u32,
    pub navigate: Option<Box<[u8]>>,
    pub replace: Option<Box<[u8]>>,
    pub reload: bool,
    pub show: Option<(Box<[u8]>, bool)>,
    pub viewport: Option<Viewport>,
}

impl Duties {
    /// Whether carrying these duties leaves this page (client/web/journeys-recordings.md, 1.1).
    #[must_use]
    pub fn departs(&self) -> bool {
        self.navigate.is_some() || self.replace.is_some() || self.reload
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RestartFrame {
    Ordinary,
    Held,
}

pub struct Host {
    root: root::Domain,
    view: view::View,
    pub bounds: view::Limits,
    env: Env<root::Limits>,
    out: Queue<Request>,
    patches: Queue<Patch>,
    address: Address,
    waiting_path: bool,
    playground_entry: PlaygroundEntry,
    playground_mount: &'static str,
    restart_frame: RestartFrame,
    path: Option<Box<[u8]>>,
    hidden: bool,
    mapping: jig_client_protocol_http::Mapping,
    stream: jig_client_protocol_http::Stream,
    tickets: jig_client_shell_web::adapter::Exchanges,
    next: u32,
    navigate: Option<Box<[u8]>>,
    replace: Option<Box<[u8]>>,
    reload: bool,
    show: Option<(Box<[u8]>, bool)>,
    copy: Option<(u32, Box<[u8]>)>,
    keep_look: Option<Box<[u8]>>,
    screen: Option<bool>,
    push: Vec<root::pages::told::Duty>,
}
fn tasks_list_project(address: &Address) -> Option<u32> {
    let Address::Tasks { project, task: None, .. } = address else { return None };
    Some(*project)
}

fn tasks_detail_mode(address: &Address) -> Option<(u32, u64, bool)> {
    let Address::Tasks { project, task: Some(task), raw, .. } = address else { return None };
    Some((*project, *task, *raw))
}

/// Pick the palette once at load from the shell's wall time and zone (temper/docs/design/client/web/look.md, 16).
fn night_at(wall: Wall, zone_minutes: i32) -> bool {
    const DAY: i64 = 24 * 60;
    let utc_minutes = i64::try_from(wall.as_secs().div_euclid(60)).expect("wall minutes fit i64");
    let local_minutes =
        utc_minutes.checked_add(i64::from(zone_minutes)).expect("local minutes fit i64").rem_euclid(DAY);
    !(7 * 60..19 * 60).contains(&local_minutes)
}

impl Host {
    /// Configure the view before rendering the self-contained site playground.
    pub fn standalone_playground(&mut self, mount: &'static str) {
        self.playground_mount = mount;
        self.view.standalone_playground();
    }

    #[must_use]
    pub fn new(
        client: root::Limits,
        seed: u64,
        now: Time,
        wall: Wall,
        zone_minutes: i32,
        ways: view::sign_in::Ways,
    ) -> Self {
        let (bounds, words) = limits::checked(&client).expect("web capacities are checked");
        let mut root = root::new(&client, seed);
        root.set_zone_minutes(zone_minutes);
        let view = view::View::with_sign_in(&bounds, &client, words, temper_client_protocol_wire::FORGE, ways);
        Self::session(root, view, bounds, Env { now, wall, limits: client })
    }

    fn session(root: root::Domain, view: view::View, bounds: view::Limits, env: Env<root::Limits>) -> Self {
        Self {
            root,
            view,
            bounds,
            env,
            out: Queue::uncapped(),
            patches: Queue::with_capacity(bounds.tree.patches),
            address: Address::AllHome,
            waiting_path: false,
            playground_entry: PlaygroundEntry::Welcome,
            playground_mount: "",
            restart_frame: RestartFrame::Ordinary,
            path: None,
            hidden: false,
            mapping: jig_client_protocol_http::Mapping::new(b"/jig").expect("mapping prefix"),
            stream: jig_client_protocol_http::Stream::new(&limits::stream().expect("stream bounds")),
            tickets: jig_client_shell_web::adapter::Exchanges::default(),
            next: 0,
            show: None,
            copy: None,
            keep_look: None,
            screen: None,
            push: Vec::new(),
            navigate: None,
            replace: None,
            reload: false,
        }
    }
    /// Whether a start sent by this page still awaits its first answer.
    #[doc(hidden)]
    #[must_use]
    pub fn playground_start_pending(&self) -> bool {
        self.root.forge().playground_request().is_some()
    }

    /// Whether the hosted entry can reveal the playground or needs to show a startup error.
    #[must_use]
    pub fn playground_start_state(&self) -> Option<bool> {
        if self.root.forge().playground_running() && !self.root.playground_restart_held() {
            Some(true)
        } else if self.root.forge().playground_failure().is_some() || self.root.playground_replacement_failed() {
            Some(false)
        } else {
            None
        }
    }

    /// The effective night palette on every page (temper/docs/design/client/web/look.md, 16).
    #[must_use]
    pub fn night(&self) -> bool {
        self.root.pages().look().night.on()
    }
    pub fn forge_sign_in(&mut self, forges: view::forge_sign_in::Forges) {
        self.view.forge_sign_in(forges);
    }
    /// Keep the renderer's last frame, not the ended worker's domain, tickets or effects.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn replace_playground(self, seed: u64, now: Time, wall: Wall, zone_minutes: i32) -> Self {
        let limits = self.env.limits;
        let mut root = root::new(&limits, seed);
        root.set_zone_minutes(zone_minutes);
        root.hold_playground_replacement(root::shown(&self.root));
        let mut next = Self::session(root, self.view, self.bounds, Env { now, wall, limits });
        next.path = self.path;
        next.playground_mount = self.playground_mount;
        next.restart_frame = RestartFrame::Held;
        next
    }

    /// The normal browser's and the worker page's shared presentation gate.
    #[cfg(any(target_arch = "wasm32", test))]
    #[must_use]
    pub(crate) fn playground_restart_held(&self) -> bool {
        self.root.playground_restart_held()
    }

    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn fail_playground_replacement(&mut self) {
        self.root.fail_playground_replacement();
    }

    /// Arm one ordinary playground choice for the replacement world's printed sign-in.
    pub fn start_playground_replay(
        &mut self,
        path: &[u8],
        records: Vec<skein_ui_web::store::Record>,
        secret: Box<[u8]>,
    ) {
        self.playground_entry = PlaygroundEntry::Replay;
        let held_path = self.path.clone();
        if !self.root.playground_restart_held() {
            self.root.hold_playground_replacement(root::shown(&self.root));
        }
        self.start(path, records, Some(secret));
        self.path = held_path;
        self.show = None;
    }
    pub fn start(&mut self, path: &[u8], records: Vec<skein_ui_web::store::Record>, secret: Option<Box<[u8]>>) {
        let mut kept = List::with_capacity(u32::try_from(records.len()).expect("bounded store"));
        let mut sign_in = None;
        let default_night = night_at(self.env.wall, self.root.zone_minutes());
        let mut look = None;
        for record in records {
            if record.key.as_ref() == records::LOOK_KEY {
                look = records::decode_look(&record.value, default_night);
            }
            if record.key.as_ref() == records::SIGN_IN_KEY {
                sign_in = records::decode_sign_in(&record.value);
            }
            if let Some(record) = records::decode(record) {
                kept.push(record).expect("counted store");
            }
        }
        let look = look.unwrap_or(PageLook { night: Night::Automatic(default_night), ..PageLook::default() });
        self.event(Event::LookKept { look });
        let place = parse(path);
        if place == Place::AuthorizeMalformed {
            self.event(Event::Went { place: Place::AuthorizeMalformed });
            return;
        }
        self.opened(path, &place);
        let with = match secret {
            Some(bytes) => jig_client::With::Link { secret: Secret::new(bytes), held: None },
            None => jig_client::With::Transport,
        };
        self.event(Event::Start { address: self.address.clone(), kept, with: Some(with) });
        if let Some(records::SignIn { source, address, refused }) = sign_in {
            self.event(Event::SignInKept { source, address, refused });
        }
        if !matches!(place, Place::Address(_)) {
            self.event(Event::Went { place });
        }
    }
    // Keep the entry's spelling until a named place can be resolved and printed with `me`.
    fn opened(&mut self, path: &[u8], place: &Place) {
        self.waiting_path = false;
        self.path = None;
        match place {
            Place::Root | Place::Missing | Place::Named { .. } => {
                self.waiting_path = true;
                self.path = Some(path.into());
                self.address = Address::AllHome;
            }
            Place::Approve { code } => {
                let printed = root::address::print_approve(*code);
                if printed.as_ref() != path {
                    self.show = Some((printed, true));
                }
            }
            Place::Authorize { .. } | Place::AuthorizeMalformed => {}
            Place::Address(address) => self.opened_fixed(path, address.clone()),
            Place::Public(_) => self.opened_fixed(path, Address::Inbox { filter: Filter::ALL }),
        }
    }
    fn opened_fixed(&mut self, path: &[u8], address: Address) {
        self.path = Some(path.into());
        if let Some(printed) = self.path(&address) {
            self.show_path(printed, true);
        }
        self.address = address;
    }
    fn restore_held_path(&mut self) {
        if let Some(path) = &self.path {
            self.show = Some((path.clone(), true));
        }
    }

    fn went(&mut self, path: &[u8]) {
        if self.root.playground_restart_held() {
            self.restore_held_path();
            return;
        }
        let place = parse(path);
        self.opened(path, &place);
        self.event(Event::Went { place });
    }
    fn href(&mut self, node: NodeId) -> Option<Box<[u8]>> {
        if self.root.playground_restart_held() {
            return None;
        }
        let path = view::href(&mut self.view, node, self.root.pages().me(self.root.client()))?;
        if self.playground_mount.is_empty() || !skein_ui_web::platform::worker::shown(&path) {
            return Some(path);
        }
        let mut mounted = self.playground_mount.as_bytes().to_vec();
        mounted.extend_from_slice(&path);
        Some(mounted.into_boxed_slice())
    }
    /// A page's path from the same project names the host draws.
    #[must_use]
    pub fn path(&self, address: &Address) -> Option<Box<[u8]>> {
        print(address, self.root.pages().me(self.root.client()))
    }
    fn show_path(&mut self, path: Box<[u8]>, replace: bool) {
        if self.path.as_deref() != Some(&path) {
            self.path = Some(path.clone());
            self.show = Some((path, replace));
        }
    }
    pub fn clocks(&mut self, now: Time, wall: Wall) {
        self.env.now = now;
        self.env.wall = wall;
    }
    pub fn report(&mut self, report: Report) -> Duties {
        let before = tasks_list_project(&self.address);
        let detail = tasks_detail_mode(&self.address);
        let traversed = matches!(report, Report::Place { .. });
        let returned = matches!(report, Report::Returned { .. });
        match report {
            Report::Push(report) => self.event(Event::Push(report)),
            Report::Screen(report) => match report {
                skein_ui_web::screen::Report::Left => self.event(Event::ScreenLeft),
                skein_ui_web::screen::Report::Entered | skein_ui_web::screen::Report::Refused => {}
            },
            Report::Copied { token, written } => self.event(Event::Copied { token, written }),
            Report::File(report) => {
                if let Some(event) = report.event() {
                    self.event(event);
                }
            }
            Report::Start => {}
            Report::Due => self.due(),
            Report::TabRefused => self.event(Event::TabRefused),
            Report::Act { node, act } => self.act(node, act),
            Report::Place { path } => self.went(&path),
            Report::Returned { .. } if self.root.playground_restart_held() => self.restore_held_path(),
            Report::Returned { path } => {
                let place = parse(&path);
                self.opened(&path, &place);
                self.event(Event::Returned { place });
            }
            Report::Heard(heard) => self.heard(heard),
            Report::Visibility(report) => match report {
                skein_ui_web::hidden::Report::Hidden => {
                    self.hidden = true;
                    self.event(Event::Visibility { shown: false });
                }
                skein_ui_web::hidden::Report::Shown => {
                    self.hidden = false;
                    self.client(jig_client::Event::StreamResume);
                    self.event(Event::Visibility { shown: true });
                }
            },
            Report::Carried { reports, writes } => self.carried(reports, writes),
        }
        self.choose_playground();
        let mut duties = self.duties();
        duties.push = std::mem::take(&mut self.push);
        duties.screen = self.screen.take();
        duties.keep_look = self.keep_look.take();
        duties.copy = self.copy.take();
        duties.navigate = self.navigate.take();
        duties.replace = self.replace.take();
        duties.reload = std::mem::take(&mut self.reload);
        duties.show = self.show.take();
        let pushed = duties.show.as_ref().is_some_and(|(_, replace)| !replace);
        let list_picks = pushed && before.is_some() && before == tasks_list_project(&self.address);
        let toggled = duties.show.as_ref().is_some_and(|(_, replace)| *replace)
            && detail
                .is_some_and(|(project, task, raw)| tasks_detail_mode(&self.address) == Some((project, task, !raw)));
        duties.viewport = (traversed || duties.show.is_some()).then_some({
            if !traversed && !returned && list_picks {
                Viewport::Keep
            } else if !traversed && !returned && toggled {
                Viewport::InPlace
            } else if pushed {
                Viewport::Top
            } else {
                Viewport::Restore
            }
        });
        duties
    }
    /// A refused page reloads once; only a live, served link clears its marker (protocol/wires.md, 8).
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn reload(&self, marked: Option<bool>) -> crate::reload::Action {
        use crate::reload::Action;
        if self.root.playground_restart_held() {
            return Action::None;
        }
        let Some(marked) = marked else { return Action::None };
        let link = self.root.client().link().state;
        let forge = self.root.forge().served();
        if link == jig_client::Link::OutOfDate || forge == root::forge::Served::OutOfDate {
            if marked { Action::None } else { Action::Reload }
        } else if link == jig_client::Link::Live && marked {
            Action::Clear
        } else {
            Action::None
        }
    }
    pub fn draw(&mut self, page: &mut Page<'_>, ops: &mut Vec<skein_ui_web::page::Op>) {
        page.apply(&self.patches(), ops);
        if let Some(revision) = self.view.revision() {
            page.resolve_links(revision, |node| self.href(node), ops);
        }
    }
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn task_frame(&self) -> Option<crate::viewport::TaskFrame> {
        use crate::viewport::{Content, TaskFrame};
        use root::pages::task_detail::State;
        let pages = self.root.pages();
        let Address::Tasks { project, task: Some(task), .. } = pages.address() else { return None };
        if self.root.authorization().is_some() || self.root.approval().is_some() {
            return None;
        }
        let client = self.root.client();
        let content = if matches!(client.link().state, jig_client::Link::SignedOut | jig_client::Link::OutOfDate)
            || root::pages::welcome::no_project(&self.root)
        {
            Content::NoTurns
        } else if pages.me(client).is_none() {
            Content::Pending
        } else if let Some(detail) = pages.task_detail() {
            match detail.thread() {
                Some(thread) => Content::transcript(thread),
                None if matches!(detail.state(), State::Pending | State::ReadingEnd) => Content::Pending,
                None => Content::NoTurns,
            }
        } else {
            Content::Pending
        };
        Some(TaskFrame { selection: (*project, *task), content })
    }

    #[must_use]
    pub fn tree(&self) -> &skein_ui::Tree {
        self.view.tree()
    }
    fn event(&mut self, event: Event) {
        let had_approval_code = match self.root.approval() {
            Some(page) => page.code().is_some(),
            None => false,
        };
        root::step(&mut self.root, &self.env, event, &mut self.out);
        if self.root.playground_restart_held() {
            self.restart_frame = RestartFrame::Held;
        }
        if had_approval_code
            && let Some(page) = self.root.approval()
            && page.code().is_none()
        {
            self.show = Some((root::address::print_approve(None), true));
        }
    }
    fn client(&mut self, event: jig_client::Event) {
        self.event(Event::Client { event });
    }
    fn due(&mut self) {
        root::fire(&mut self.root, &self.env, &mut self.out);
    }
    /// The event the view makes of `act` on `node`, if any, without giving it (client/web/journeys-recordings.md, 1.3).
    #[must_use]
    pub fn event_of(&self, node: NodeId, act: Act) -> Option<temper_client_domain::Event> {
        view::event(&self.view, node, act)
    }
    /// Only the embedded page intercepts this bound press; hosted pages give it to the domain.
    #[must_use]
    pub fn playground_start_over(&self, node: NodeId) -> bool {
        (self.root.playground_replacement_failed()
            || (self.restart_frame == RestartFrame::Ordinary
                && !self.root.playground_restart_held()
                && self.root.client().link().state == jig_client::Link::Live
                && self.root.playground_project().is_some()))
            && self.start_over_bound(node)
    }

    fn start_over_bound(&self, node: NodeId) -> bool {
        matches!(
            self.event_of(node, Act::Press),
            Some(Event::Act { action: root::Action::Playground(root::PlaygroundAct::StartOver) })
        )
    }
    fn choose_playground(&mut self) {
        if self.playground_entry == PlaygroundEntry::Replay
            && self.root.client().link().state == jig_client::Link::Live
            && self.root.pages().address() == &(Address::Welcome { step: root::Step::Welcome })
            && self.root.pages().welcome().is_some_and(|page| page.decided)
            && root::pages::welcome::playground_offered(&self.root) == Some(true)
            && self.root.forge().playground().is_none()
        {
            self.playground_entry = PlaygroundEntry::Welcome;
            self.root.start_playground_replacement(&self.env, &mut self.out);
        }
    }
    pub(crate) fn playground_fold(&mut self, folded: bool) {
        self.view.playground_fold(folded);
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) const fn playground_folded(&self) -> bool {
        self.view.playground_folded()
    }

    fn act(&mut self, node: NodeId, act: Act) {
        if self.restart_frame == RestartFrame::Held || self.root.playground_restart_held() {
            if self.root.playground_restart_failed() && matches!(act, Act::Press) && self.start_over_bound(node) {
                self.event(Event::Act { action: root::Action::Playground(root::PlaygroundAct::StartOver) });
            }
            return;
        }
        if let Some(event) = view::shell_event(&self.view, node, &act) {
            match event {
                view::ShellEvent::Reload => self.reload = true,
                view::ShellEvent::PlaygroundSheet { open } => self.view.playground_sheet(open),
                view::ShellEvent::PlaygroundFold { folded } => self.playground_fold(folded),
            }
        } else if let Some(event) = view::act_event(&mut self.view, node, act) {
            self.event(event);
        }
    }
    fn heard(&mut self, heard: Heard) {
        let mut above = Queue::uncapped();
        match heard {
            report @ (Heard::Answered { exchange, .. }
            | Heard::Begun { exchange, .. }
            | Heard::Part { exchange, .. }
            | Heard::Done { exchange }
            | Heard::Failed { exchange }) => self.tickets.heard(exchange, report, &mut above),
            Heard::StreamOpened => self.stream.opened(200, &mut above),
            Heard::StreamRefused { status } => self.stream.opened(status, &mut above),
            Heard::Piece { bytes } => self.stream.body(&bytes, &mut above),
            Heard::StreamEnded => self.stream.ended(&mut above),
            Heard::StreamLetGo => self.stream.let_go(&mut above),
            Heard::Stored { .. } => self.client(jig_client::Event::Stored),
            Heard::NotStored { .. } => self.client(jig_client::Event::NotStored),
        }
        while let Some(heard) = above.pop() {
            self.client(match heard {
                Above::Reply { exchange, message } => jig_client::Event::Reply { exchange, message },
                Above::Part { exchange, message } => jig_client::Event::Part { exchange, message },
                Above::Done { exchange } => jig_client::Event::Done { exchange },
                Above::Lost { exchange } => jig_client::Event::Lost { exchange },
                Above::Streamed { message } => jig_client::Event::Streamed { message },
                Above::StreamGone => jig_client::Event::StreamGone,
                Above::StreamLetGo => jig_client::Event::StreamLetGo,
            });
        }
    }
    // The root can step the client several times in one turn. Each Save or
    // Erase needs its own answer, after the whole turn's storage has finished.
    fn carried(&mut self, reports: Vec<skein_ui_web::transport::Carried>, writes: u32) {
        let mut refused = false;
        for report in reports {
            match jig_client_shell_web::adapter::carried(report) {
                Heard::NotStored { .. } => refused = true,
                Heard::Stored { .. } => {}
                report @ (Heard::Answered { .. }
                | Heard::Begun { .. }
                | Heard::Part { .. }
                | Heard::Done { .. }
                | Heard::Failed { .. }
                | Heard::StreamOpened
                | Heard::StreamRefused { .. }
                | Heard::Piece { .. }
                | Heard::StreamEnded
                | Heard::StreamLetGo) => self.heard(report),
            }
        }
        for _ in 0..writes {
            self.client(if refused { jig_client::Event::NotStored } else { jig_client::Event::Stored });
        }
    }
    #[cfg(test)]
    pub fn requests(&mut self) -> Vec<Asked> {
        self.duties().asked
    }
    fn duties(&mut self) -> Duties {
        let mut duties = Duties::default();
        while let Some(request) = self.out.pop() {
            match request {
                Request::Push(duty) => self.push.push(duty),
                Request::Screen { on } => self.screen = Some(on),
                Request::KeepLook { look } => self.keep_look = Some(records::encode_look(look)),
                Request::Tab { tab: request } => duties.tab.push(match request {
                    root::Tab::Open { opening } => {
                        TabAct::Open { words: view::opening_tab(&self.view, &self.root, opening) }
                    }
                    root::Tab::Point { to } => TabAct::Point { to },
                    root::Tab::PointOnOrigin { to } => match root::forge::github::origin_path(&to) {
                        Some(path) => TabAct::Point { to: path.into() },
                        None => TabAct::Close,
                    },
                    root::Tab::Close => TabAct::Close,
                }),
                Request::KeepSignIn { source, address, refused } => {
                    duties.asked.push(Asked::Save {
                        key: records::SIGN_IN_KEY.into(),
                        value: records::encode_sign_in(&records::SignIn { source, address, refused }),
                    });
                }
                Request::Copy { token, words } => self.copy = Some((token, words)),
                Request::Client { request } => {
                    if matches!(request, jig_client::Request::Save { .. } | jig_client::Request::Erase { .. }) {
                        duties.writes = duties.writes.checked_add(1).expect("bounded client write batches");
                    }
                    self.carry(request, &mut duties.asked);
                }
                Request::Show { address, replace } => {
                    if self.root.playground_restart_held() {
                        continue;
                    }
                    let authorizing = self.root.authorization().is_some();
                    if address != self.address || self.waiting_path || authorizing {
                        self.waiting_path = false;
                        if self.root.pages().address() != &address || authorizing {
                            self.event(Event::Went { place: Place::Address(address.clone()) });
                        }
                        if self.root.pages().address() == &address {
                            if let Some(path) = self.path(&address) {
                                self.show_path(path, replace);
                            }
                            self.address = address;
                        }
                    }
                }
                Request::Leave { to, replace } => {
                    if replace {
                        self.replace = Some(to);
                    } else {
                        self.navigate = Some(to);
                    }
                }
                Request::SignOut => self.client(jig_client::Event::SignOut),
                Request::Pick { files, bytes } => {
                    duties.files.push(FileAct::Pick(skein_ui_web::files::Bound { files, bytes }));
                }
                Request::Save { task, number, name, bytes } => {
                    duties.files.push(FileAct::Save { task, number, name, bytes });
                }
                Request::Unlinked { .. } | Request::Dropped { .. } | Request::Fact { .. } => {}
            }
        }
        root::settle(&mut self.root, &self.env, &mut self.out);
        while let Some(request) = self.out.pop() {
            let Request::Client { request } = request else {
                unreachable!("settling only hands out client transport");
            };
            self.carry(request, &mut duties.asked);
        }
        root::take(&mut self.root, &self.env, &mut self.out);
        self.renamed();
        duties
    }
    // A learned or renamed project name changes the path without reopening the page.
    fn renamed(&mut self) {
        if self.waiting_path || self.root.playground_restart_held() {
            return;
        }
        let Some(path) = self.path.as_deref() else { return };
        let project = self.address.inbox_filter().and_then(|filter| filter.project).or_else(|| self.address.project());
        let Some(project) = project else { return };
        let Some(me) = self.root.pages().me(self.root.client()) else { return };
        let Some(name) = project_name(me, project) else { return };
        let segment = path.strip_prefix(b"/").and_then(|path| path.split(|&byte| byte == b'/').next());
        if segment != Some(name)
            && let Some(path) = self.path(&self.address)
        {
            self.show_path(path, true);
        }
    }
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "the root consumes notifications and keeps unlinked requests out of the linked browser transport"
    )]
    fn carry(&mut self, request: jig_client::Request, asked: &mut Vec<Asked>) {
        match request {
            jig_client::Request::Save { records } => {
                for record in records.into_boxed().into_vec() {
                    let (key, value) = records::encode(record);
                    asked.push(Asked::Save { key, value });
                }
            }
            jig_client::Request::Erase { records } => {
                for key in records.into_boxed().into_vec() {
                    asked.push(Asked::Erase { key });
                }
            }
            jig_client::Request::Exchange { exchange, credential, message } => {
                self.next = self.next.checked_add(1).expect("fetch tickets fit");
                let batch = matches!(message, jig_client::Message::Batch(_));
                let frame_limits = limits::stream().expect("batch bounds");
                self.tickets.insert(self.next, exchange, batch.then_some(&frame_limits));
                asked.push(Asked::Exchange {
                    id: self.next,
                    call: jig_client_protocol_http::exchange(&self.mapping, credential.as_ref(), message),
                    bound: limits::BODY_BYTES,
                    pieces: batch.then_some(frame_limits.chunk),
                    cache: skein_ui_web::fetch::Cache::Browser,
                    keep: &[],
                });
            }
            jig_client::Request::OpenStream { credential, version, replaces } => {
                self.stream = jig_client_protocol_http::Stream::new(&limits::stream().expect("stream bounds"));
                asked.push(Asked::OpenStream {
                    call: jig_client_protocol_http::stream(&self.mapping, credential.as_ref(), version, replaces),
                    piece: limits::PIECE,
                });
            }
            jig_client::Request::CloseStream => asked.push(Asked::CloseStream),
            _ => {}
        }
    }
    /// Whether this browser turn draws (temper/docs/design/client/web/shell.md, 1).
    #[must_use]
    pub fn draws_turn(&self) -> bool {
        !self.hidden
    }
    #[must_use]
    pub fn needs_draw(&self) -> bool {
        self.view.needs_build(&self.root, self.env.wall)
    }
    pub fn build(&mut self) {
        view::build(&mut self.view, &self.root, self.env.wall, &mut self.patches);
        // The delivered facts may be ready earlier in the turn than the bindings for Home.
        self.restart_frame =
            if self.root.playground_restart_held() { RestartFrame::Held } else { RestartFrame::Ordinary };
    }
    pub fn patches(&mut self) -> Vec<Patch> {
        self.build();
        let mut patches = Vec::with_capacity(usize::try_from(self.patches.len()).expect("patch count fits usize"));
        while let Some(patch) = self.patches.pop() {
            patches.push(patch);
        }
        patches
    }
    #[must_use]
    pub fn deadline(&self) -> Option<Time> {
        // The last drawing cannot advance its time words until the tab is shown.
        let next_change = if self.hidden { None } else { self.view.next_change() };
        deadline(root::next_deadline(&self.root), next_change, self.env.now, self.env.wall)
    }
}

/// The page with temper's look, for the shell's start and the replay.
#[must_use]
pub fn page(bounds: &skein_ui::Limits, primary: Primary) -> Page<'static> {
    Page::new(
        Look {
            names: &[view::look::NAMES, skein_ui::flow::NAMES],
            pictures: &[],
            draw: view::paths::draw_any,
            components: &[],
            elements: view::look::ELEMENTS,
            decorative_text: view::look::DECORATIVE_TEXT,
            button_labels: temper_client_view::look::BUTTON_LABELS,
            wrapped_disclosure_names: &[view::look::TASKS_RUN],
        },
        bounds,
        b"temper",
        primary,
    )
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;

fn deadline(domain: Option<Time>, next: Option<Wall>, now: Time, wall: Wall) -> Option<Time> {
    let view = next.map(|next| {
        now.saturating_add(skein_lib::Duration::from_nanos(next.as_nanos().saturating_sub(wall.as_nanos())))
    });
    [domain, view].into_iter().flatten().min()
}

#[cfg(test)]
mod zone_tests {
    use super::*;

    #[test]
    fn the_host_keeps_the_shells_zone_before_start() {
        for zone in [0_i32, 120_i32, -300_i32] {
            let host = Host::new(crate::limits::client(), 11, Time::ZERO, Wall::EPOCH, zone, view::sign_in::Ways::NONE);
            assert_eq!(host.root.zone_minutes(), zone);
        }
    }
}

#[cfg(test)]
mod tab_tests {
    use super::*;

    #[test]
    fn tab_requests_keep_their_order_and_do_not_depart() {
        let mut host = Host::new(crate::limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, view::sign_in::Ways::NONE);
        let to = b"https://issuer.example/sign-in".as_slice();
        for tab in [
            root::Tab::Open { opening: root::Opening::SignIn { provider: 17 } },
            root::Tab::Point { to: to.into() },
            root::Tab::Close,
        ] {
            host.out.push(Request::Tab { tab });
        }
        let duties = host.report(Report::Start);
        assert_eq!(
            duties.tab,
            vec![
                TabAct::Open { words: "Opening ’s sign-in…".as_bytes().into() },
                TabAct::Point { to: to.into() },
                TabAct::Close,
            ]
        );
        assert!(duties.asked.is_empty());
        assert!(!duties.departs());
    }

    #[test]
    fn a_tab_refusal_has_no_duty_yet() {
        let mut host = Host::new(crate::limits::client(), 11, Time::ZERO, Wall::EPOCH, 0, view::sign_in::Ways::NONE);
        let duties = host.report(Report::TabRefused);
        assert_eq!(duties.tab.len(), 0);
        assert!(duties.asked.is_empty());
        assert_eq!(duties.writes, 0);
        assert!(duties.navigate.is_none());
        assert!(duties.replace.is_none());
        assert!(duties.show.is_none());
    }
}
