//! The web client's native page (temper/docs/design/playground.md, 6 and 9).

use crate::{
    Clients, Native, facts,
    tui::{self, Held, Terminal},
};
use jig_client_shell_web::{adapter, sign_in};
use skein_fake_person::{Doing, Face, Find, Found, Next, Person, TreeFace, Why};
use skein_lib::{Duration, Time};
use skein_playground::{
    memory::Memory,
    slices::{Slices, Wake},
};
use skein_ui::{Act, NodeId, Role, Tree};
use skein_ui_screen_terminal::Key;
use skein_ui_web::{
    bridge, fetch,
    inbox::Inbox,
    mapping::Primary,
    platform::{Platform, worker::Heard},
    store::Store,
    transport,
};
use std::rc::Rc;
use temper_client_domain::Address;
use temper_client_shell_tui::host::Report as TuiReport;
use temper_client_shell_web::host;
use temper_playground::{machine::Machine, programs, programs::Process, story};

// A whole story's HTTP inputs and stream read credits, with room for the end digest.
const LOG_BYTES: u32 = 1_048_576;
// Bound zero-time turns as well as world time when the host keeps asking at once.
const TURNS_AT_ONE_INSTANT: u32 = 128;
// Page loads are outside the host's exchange-id sequence, through the same cookie jar.
const PAGE_EXCHANGE: u32 = u32::MAX;
const PAGE_BYTES: u32 = 65_536;

/// What enters the page's inbox: the bridge's raises and the page's own.
pub enum Report {
    Fetch(fetch::Report),
    World(Heard),
    Carried { reports: Vec<transport::Carried>, writes: u32 },
    Due,
}

/// One page's life: the story's world behind the bridge, the shipped host in front.
pub struct Page<H: programs::Harness = Clients> {
    host: host::Host,
    memory: Memory<Process<H>, Machine, Report>,
    native: Option<NativeWorld<H>>,
    terminal: Option<Terminal>,
    tab: Option<usize>,
    held: Held,
    tui_starts: u64,
    inbox: Rc<Inbox<Report>>,
    store: Store,
    surface: skein_ui_web::page::Page<'static>,
    browser: Time,
    pending_input: bool,
    reload_seeds: skein_lib::Rng,
    ways: temper_client_view::sign_in::Ways,
    mount: Mount,
    signing_in: Option<u32>,
    before_wait: Option<Box<WaitObserver<H>>>,
    #[cfg(test)]
    served: Box<[u8]>,
}

// Only the hosted walk has native tabs and terminals. The worker world has no harness.
type NativeWorld<H> = fn(&mut Slices<Process<H>, Machine>) -> &mut crate::Playground;
type WaitObserver<H> = dyn FnMut(&skein_sim_world::World<Process<H>, Machine>);

enum Mount {
    Absent,
    Loading(Option<Result<Box<[u8]>, Failed>>),
    Ready,
}

/// A bounded driver operation could not finish (client/journey-walks.md, 3.2).
#[derive(Debug, PartialEq, Eq)]
pub enum Failed {
    Bound,
    World(Box<[u8]>),
    Stopped,
    Turns,
    LogCut,
    NoLink,
    Closed,
    NotBrowsed,
    Asked(&'static str),
    PageLoad { status: Option<u16> },
}

// A Clock is posted every slice; it is not a new report at the same instant.
// A real report or a new browser instant starts a fresh allowance of stalled turns.
struct Stall {
    instant: Time,
    turns: u32,
}
impl Stall {
    fn new(instant: Time) -> Self {
        Self { instant, turns: 0 }
    }

    fn before(&mut self, instant: Time) -> Result<(), Failed> {
        if self.instant != instant {
            *self = Self::new(instant);
        }
        if self.turns == TURNS_AT_ONE_INSTANT {
            return Err(Failed::Turns);
        }
        self.turns += 1;
        Ok(())
    }

    fn heard(&mut self, progress: bool) {
        if progress {
            self.turns = 0;
        }
    }
}

/// The person's terminal result.
#[derive(Debug, PartialEq, Eq)]
pub enum Walked {
    Done,
    Failed { step: u32, why: Why },
}

impl Page {
    /// Start the hosted world, await its printed link, and spend it through the web host.
    pub fn start(start: story::Start, name: &[u8]) -> Result<Page, Failed> {
        let input = bridge::Start { story: name.into(), seed: start.seed, start: start.wall };
        let served = start.deployment["world_settings"]["page"].is_string();
        let world = crate::world(start);
        let at = world.processes().iter().position(|process| matches!(process, Process::Visitor(_))).expect("visitor");
        let slices = Slices::new(
            world,
            skein_playground::slices::Reach { at, ..story::reach() },
            story::SLICE_STEPS,
            Time::ZERO,
        );
        Self::start_with(slices, input, served, Some(Slices::world_mut))
    }
}

impl Page<()> {
    /// Drive the same harness-free slices as the shipped worker, through the web host.
    pub fn worker(input: bridge::Start) -> Result<Self, Failed> {
        let slices = story::start_slices(&input, Time::ZERO).ok_or(Failed::Asked("known story"))?;
        Self::start_with(slices, input, false, None)
    }
}

impl<H: programs::Harness> Page<H> {
    fn start_with(
        slices: Slices<Process<H>, Machine>,
        input: bridge::Start,
        served: bool,
        native: Option<NativeWorld<H>>,
    ) -> Result<Self, Failed> {
        let seed = input.seed;
        let mount = if served { Mount::Loading(None) } else { Mount::Absent };
        let inbox = Inbox::new();
        let mut memory = Memory::new(slices, input, LOG_BYTES, Rc::clone(&inbox), Report::Fetch, Report::World);
        let mut browser = Time::ZERO;
        let link = loop {
            let parameters = story::parameters(memory.slices().world());
            let wake = programs::with(parameters, || memory.slice(browser));
            let mut link = None;
            while let Some(report) = inbox.next() {
                match report {
                    Report::World(Heard::Printed(printed)) => {
                        if printed.process.as_ref() == b"temper serve"
                            && printed.stream == bridge::Stream::Output
                            && (skein_lib::bytes::find(&printed.line, b"/sign-in?secret=").is_some()
                                || skein_lib::bytes::find(&printed.line, b"/jig/v1/sign-in/link?secret=").is_some())
                        {
                            link = Some(printed.line);
                        }
                    }
                    Report::World(Heard::Clock) => {}
                    Report::World(Heard::Failed { words }) => return Err(Failed::World(words)),
                    Report::World(Heard::Stopped) => return Err(Failed::Stopped),
                    Report::Fetch(_) | Report::Carried { .. } | Report::Due => {
                        return Err(Failed::World(Box::from(b"client report before the printed link".as_slice())));
                    }
                }
            }
            if let Some(link) = link {
                break link;
            }
            if memory.slices().world().steps() >= crate::STARTUP_STEPS {
                return Err(Failed::NoLink);
            }
            match wake {
                Wake::Now => {}
                Wake::At(at) => browser = at,
                Wake::Message => return Err(Failed::NoLink),
            }
        };
        let link = std::str::from_utf8(&link).map_err(|_| Failed::NoLink)?;
        let (_, path) = link.strip_prefix("http://").and_then(|link| link.split_once('/')).ok_or(Failed::NoLink)?;
        let path = format!("/{path}");
        let taken = sign_in::take(
            &sign_in::Route {
                path: b"/jig/v1/sign-in/link",
                page: Some(temper_client_domain::sign_in::LINK_PAGE),
                home: b"/welcome",
            },
            path.as_bytes(),
        )
        .ok_or(Failed::NoLink)?;
        let (now, wall) = memory.clocks(browser);
        let ways = temper_client_view::sign_in::Ways::NONE;
        let mut host = host::Host::new(temper_client_shell_web::limits::client(), seed, now, wall, 0, ways.clone());
        let surface = host::page(&host.bounds.tree, Primary::Control);
        let store = Store::new(b"temper.", None);
        host.start(&taken.address, store.read_all(&memory), Some(taken.secret));
        let mut page = Page {
            host,
            memory,
            native,
            inbox,
            store,
            surface,
            browser,
            pending_input: false,
            reload_seeds: skein_lib::Rng::new(seed),
            ways,
            terminal: None,
            tab: None,
            held: Held::default(),
            tui_starts: 0,
            mount,
            signing_in: None,
            before_wait: None,
            #[cfg(test)]
            served: Box::new([]),
        };
        page.give(host::Report::Start, false);
        if matches!(page.mount, Mount::Absent) {
            page.turn()?;
        } else {
            // Spend the printed link before fetching the mount with its session cookie.
            let within = Duration::from_secs(60);
            let end = page.now().saturating_add(within);
            page.until(end, |page| Ok(page.signing_in.is_none().then_some(())))?;
            page.load(&taken.address, within)?;
        }
        Ok(page)
    }

    /// The world's time at the last drawing.
    #[must_use]
    pub fn now(&self) -> Time {
        self.world().now()
    }

    /// The HTML of the last drawn page.
    #[must_use]
    pub fn html(&self) -> String {
        self.surface.html()
    }

    #[must_use]
    pub fn tree(&self) -> &Tree {
        self.host.tree()
    }

    /// Await a semantic target, optionally requiring its interactive semantics.
    pub fn wait(&mut self, find: &Find, act: Option<&Act>, within: Duration) -> Result<NodeId, Failed> {
        let (now, _) = self.memory.clocks(self.browser);
        let end = now.saturating_add(within);
        self.until(end, |page| {
            let mut face = TreeFace::new(page.tree());
            if let Found::Node(node) = face.find(find)
                && act.is_none_or(|act| face.allows(node, act))
            {
                Ok(Some(node))
            } else {
                Ok(None)
            }
        })
    }

    /// Inspect the settled world before a wait advances the virtual clock.
    pub fn observe_wait(&mut self, observer: impl FnMut(&skein_sim_world::World<Process<H>, Machine>) + 'static) {
        self.before_wait = Some(Box::new(observer));
    }

    pub fn clear_wait_observer(&mut self) {
        self.before_wait = None;
    }

    /// Await an observation between slices without advancing past the first one that satisfies it.
    pub fn until<T>(
        &mut self,
        end: Time,
        mut ready: impl FnMut(&mut Self) -> Result<Option<T>, Failed>,
    ) -> Result<T, Failed> {
        let mut stall = Stall::new(self.browser);
        loop {
            stall.before(self.browser)?;
            let parameters = story::parameters(self.world());
            let wake = programs::with(parameters, || self.memory.slice(self.browser));
            self.pending_input = false;
            stall.heard(self.turn()?);
            if let Some(value) = ready(self)? {
                return Ok(value);
            }
            let (now, _) = self.memory.clocks(self.browser);
            if now >= end {
                return Err(Failed::Bound);
            }
            if self.pending_input || wake == Wake::Now {
                continue;
            }
            let due = self.host.deadline().and_then(|at| self.memory.timer(at, self.browser));
            let tui_due = self
                .terminal
                .as_ref()
                .and_then(|tui| tui.host.deadline())
                .and_then(|at| self.memory.timer(at, self.browser));
            let world_due = match wake {
                Wake::At(at) => Some(at),
                Wake::Message => None,
                Wake::Now => unreachable!("busy slices continue at this browser instant"),
            };
            // The platform's timer refuses deadlines beyond the world's next due.
            // The driver's bound still competes with that earlier wake, at 1x.
            let bound = self.browser.saturating_add(end.saturating_since(now));
            let at = [world_due, due, tui_due, Some(bound)].into_iter().flatten().min().ok_or(Failed::Bound)?;
            if at > self.browser
                && let Some(mut observer) = self.before_wait.take()
            {
                observer(self.world());
                self.before_wait = Some(observer);
            }
            self.browser = at;
            if due.is_some_and(|due| due <= at) {
                self.inbox.raise(Report::Due);
            }
        }
    }

    /// Before sending playground work, let the reopened engine finish its
    /// ordinary read of `.temper`. Running itself only witnesses connection.
    pub fn wait_for_playground_ways(&mut self, within: Duration) -> Result<(), Failed> {
        let ready = |page: &Self| {
            let Process::Service(service) = &page.world().processes()[0] else { return false };
            let Some(engine) = service.service.engine_domain() else { return false };
            let Some(row) = engine.playground() else { return true };
            row.project
                .and_then(|project| engine.forge().temper_revision(project))
                .is_some_and(|revision| revision.commit.is_some())
        };
        if ready(self) {
            return Ok(());
        }
        let end = self.now().saturating_add(within);
        self.until(end, |page| Ok(ready(page).then_some(())))
    }

    /// The path and query shown by the browser.
    #[must_use]
    pub fn address(&self) -> Box<[u8]> {
        self.memory.shown().unwrap_or(b"/welcome").into()
    }
}

impl Page {
    pub(crate) fn stage_chat_files(&mut self) {
        self.held.stage_chat_files();
    }

    pub fn tui(&mut self) -> Option<&mut tui::Terminal> {
        self.terminal.as_mut()
    }

    /// Admit a native connection only when a terminal first starts.
    pub fn tui_start(&mut self) -> Result<(), Failed> {
        if let Some(terminal) = &self.terminal {
            return terminal.check();
        }
        let (now, wall) = self.memory.clocks(self.browser);
        let world = self.memory.slices_mut().world_mut();
        let at = world.spawn(|| Process::Other(Native::Terminal(Box::new(tui::Connection::new()))));
        let seed = facts::tui_seed(self.tui_starts);
        self.tui_starts = self.tui_starts.wrapping_add(1);
        let mut terminal = Terminal::new(at, std::mem::take(&mut self.held), seed, now, wall);
        let (_, _, processes) = world.parts();
        let Process::Other(Native::Terminal(connection)) = &mut processes[at] else {
            unreachable!("terminal connection")
        };
        self.pending_input |= terminal.start(connection)?;
        self.terminal = Some(terminal);
        self.turn().map(|_| ())
    }

    pub fn tui_key(&mut self, key: Key) -> Result<(), Failed> {
        self.tui_start()?;
        // Render before a key, as the shipped run does before reading one.
        self.terminal.as_mut().expect("started").frame();
        self.give_tui(TuiReport::Key(key))?;
        self.turn().map(|_| ())
    }

    pub fn tui_wait(&mut self, text: &[u8], within: Duration) -> Result<(), Failed> {
        self.tui_start()?;
        let (now, _) = self.memory.clocks(self.browser);
        // The frame changes only as the host hears a report: judge each of them once, not each slice.
        let mut judged = None;
        self.until(now.saturating_add(within), |page| {
            let terminal = page.terminal.as_mut().expect("started");
            terminal.check()?;
            if judged == Some(terminal.reports()) {
                return Ok(None);
            }
            judged = Some(terminal.reports());
            let frame = terminal.frame().text();
            Ok(skein_lib::bytes::find(&frame, text).map(|_| ()))
        })
    }

    /// Spend the terminal's approval in the browser, then restore its previous address.
    pub fn tui_approve(&mut self, within: Duration) -> Result<(), Failed> {
        self.tui_start()?;
        let address = self.address();
        let (now, _) = self.memory.clocks(self.browser);
        let end = now.saturating_add(within);
        let origin = format!("http://{}/", facts::SERVICE);
        let path = self
            .until(end, |page| {
                let terminal = page.terminal.as_ref().expect("started");
                terminal.check()?;
                Ok(terminal
                    .browsed()
                    .and_then(|address| address.strip_prefix(origin.as_bytes()))
                    .map(|path| [b"/".as_slice(), path].concat()))
            })
            .map_err(|why| if why == Failed::Bound { Failed::NotBrowsed } else { why })?;
        let remaining = self.remaining(end);
        self.reload(&path, remaining)?;
        let remaining = self.remaining(end);
        let approve = self.wait(&Find::exactly_named(Role::Button, b"Approve"), Some(&Act::Press), remaining)?;
        self.act(approve, Act::Press)?;
        let remaining = self.remaining(end);
        self.reload(&address, remaining)
    }

    pub fn tui_stop(&mut self) {
        if let Some(terminal) = self.terminal.take() {
            let (_, _, processes) = self.memory.slices_mut().world_mut().parts();
            let Process::Other(Native::Terminal(connection)) = &mut processes[terminal.at] else {
                unreachable!("terminal connection")
            };
            connection.close();
            self.held = terminal.held();
            self.pending_input = true;
        }
    }

    fn remaining(&mut self, end: Time) -> Duration {
        let (now, _) = self.memory.clocks(self.browser);
        end.saturating_since(now)
    }
}

impl<H: programs::Harness> Page<H> {
    fn give_tui(&mut self, report: TuiReport) -> Result<(), Failed> {
        let terminal = self.terminal.as_mut().expect("started terminal");
        let world = self.native.expect("terminal has a native world")(self.memory.slices_mut());
        let (_, _, processes) = world.parts();
        let Process::Other(Native::Terminal(connection)) = &mut processes[terminal.at] else {
            unreachable!("terminal connection")
        };
        self.pending_input |= terminal.report(report, connection)?;
        Ok(())
    }

    /// Give an act to the shipped host and draw its result.
    pub fn act(&mut self, node: NodeId, act: Act) -> Result<(), Failed> {
        self.give(host::Report::Act { node, act }, false);
        self.turn().map(|_| ())
    }

    /// Restart the host, retaining the world's cookies and the page's small store.
    pub fn reload(&mut self, path: &[u8], within: Duration) -> Result<(), Failed> {
        let (now, wall) = self.memory.clocks(self.browser);
        // A browser load supplies fresh entropy, including for request keys.
        self.host = host::Host::new(
            temper_client_shell_web::limits::client(),
            self.reload_seeds.next_u64(),
            now,
            wall,
            0,
            self.ways.clone(),
        );
        self.surface = host::page(&self.host.bounds.tree, Primary::Control);
        self.memory.navigate(path);
        self.host.start(path, self.store.read_all(&self.memory), None);
        self.give(host::Report::Start, false);
        if !matches!(self.mount, Mount::Absent) {
            self.load(path, within)?;
        }
        self.wait(&Find::named(Role::Main, b""), None, within).map(|_| ())
    }

    /// Fetch the engine's mount through the visitor, with its cookies, before drawing.
    /// Only the forge metas enter the native host; its sign-in ways are unchanged.
    fn load(&mut self, path: &[u8], within: Duration) -> Result<(), Failed> {
        self.mount = Mount::Loading(None);
        self.memory.send(&fetch::Exchange {
            id: PAGE_EXCHANGE,
            path: path.into(),
            method: "GET".into(),
            headers: Vec::new(),
            body: Box::new([]),
            bound: PAGE_BYTES,
            pieces: None,
            cache: fetch::Cache::NoStore,
            keep: &[],
        });
        let end = self.now().saturating_add(within);
        let loaded = self.until(end, |page| match &mut page.mount {
            Mount::Loading(answer) => answer.take().transpose(),
            Mount::Absent | Mount::Ready => unreachable!("waiting for the page load"),
        });
        if matches!(loaded, Err(Failed::Bound | Failed::Turns | Failed::LogCut)) {
            self.memory.abandon(PAGE_EXCHANGE);
        }
        let document = loaded?;
        let mut forges = temper_client_view::forge_sign_in::Forges::new();
        let text = String::from_utf8_lossy(&document);
        // The engine writes these attributes in this fixed form, escaping five characters.
        for meta in text.split("<meta name=\"temper-forge-sign-in\" content=\"").skip(1) {
            if let Some((content, _)) = meta.split_once('"') {
                let content = content
                    .replace("&quot;", "\"")
                    .replace("&#39;", "'")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&amp;", "&");
                forges.read(&content);
            }
        }
        self.host.forge_sign_in(forges);
        #[cfg(test)]
        {
            self.served = document;
        }
        self.mount = Mount::Ready;
        self.turn().map(|_| ())
    }

    /// Walk the script, moving browser time only to the world's, host's or person's next instant.
    pub fn walk(&mut self, person: &mut Person<Address>, bound: Duration) -> Walked {
        let end = self.world().now().saturating_add(bound);
        let mut stall = Stall::new(self.browser);
        loop {
            if stall.before(self.browser).is_err() {
                self.failed(person.at(), "turn bound at one browser instant passed");
                panic!("story exceeded {TURNS_AT_ONE_INSTANT} stalled turns at browser {:?}", self.browser);
            }
            let parameters = story::parameters(self.world());
            let wake = programs::with(parameters, || self.memory.slice(self.browser));
            self.pending_input = false;
            stall.heard(self.walk_turn());
            let (now, _) = self.memory.clocks(self.browser);
            if now > end {
                self.failed(person.at(), "world time bound passed");
                panic!("story exceeded its world time bound at {now:?}");
            }
            let before = person.at();
            let next = person.next(&mut TreeFace::new(self.host.tree()), now);
            let until = match next {
                Next::Do(Doing::Act { node, act }) => {
                    self.give(host::Report::Act { node, act }, false);
                    stall.heard(self.walk_turn());
                    continue;
                }
                Next::Do(Doing::Go { address }) => {
                    let path = self.host.path(&address).unwrap_or_else(|| b"/".as_slice().into());
                    self.give(host::Report::Place { path }, false);
                    stall.heard(self.walk_turn());
                    continue;
                }
                Next::Do(Doing::Reload) => panic!("the native walk has no reload"),
                Next::Done => return Walked::Done,
                Next::Failed { step, why } => {
                    self.failed(step, &format!("{why:?}"));
                    return Walked::Failed { step, why };
                }
                Next::Wait { until } => until,
            };
            if person.at() != before || self.pending_input || wake == Wake::Now {
                continue;
            }
            let due = self.host.deadline().and_then(|at| self.memory.timer(at, self.browser));
            let tui_due = self
                .terminal
                .as_ref()
                .and_then(|tui| tui.host.deadline())
                .and_then(|at| self.memory.timer(at, self.browser));
            let person_due = until.and_then(|at| self.memory.timer(at, self.browser));
            let world_due = match wake {
                Wake::At(at) => Some(at),
                Wake::Message => None,
                Wake::Now => unreachable!("busy slices continue at this browser instant"),
            };
            let Some(at) = [world_due, due, tui_due, person_due].into_iter().flatten().min() else {
                self.failed(person.at(), "no world, host or person wake");
                panic!("the person's walk has no wake");
            };
            self.browser = at;
            if due.is_some_and(|due| due <= at) {
                self.inbox.raise(Report::Due);
            }
        }
    }

    #[must_use]
    pub fn host(&self) -> &host::Host {
        &self.host
    }

    /// The session log so far, with native build `-`.
    #[must_use]
    pub fn log(&self) -> Box<[u8]> {
        self.memory.log()
    }

    /// Keep a prefix for replay, then walk on in the same simulated world.
    #[must_use]
    pub fn finish_recording(&mut self) -> Box<[u8]> {
        self.memory.finish_recording()
    }

    /// The world for end checks, including the shared forge.
    #[must_use]
    pub fn world(&self) -> &skein_sim_world::World<Process<H>, Machine> {
        self.memory.slices().world()
    }

    fn turn(&mut self) -> Result<bool, Failed> {
        if self.memory.log_cut() {
            return Err(Failed::LogCut);
        }
        let mut progress = false;
        let (now, wall) = self.memory.clocks(self.browser);
        self.host.clocks(now, wall);
        while let Some(report) = self.inbox.next() {
            progress |= matches!(&report, Report::Fetch(_) | Report::World(Heard::Printed(_)));
            match &report {
                Report::Fetch(fetch::Report::Answered { exchange, .. } | fetch::Report::Failed { exchange })
                    if Some(*exchange) == self.signing_in =>
                {
                    self.signing_in = None;
                }
                _ => {}
            }
            let report = match report {
                Report::Fetch(fetch::Report::Answered { exchange: PAGE_EXCHANGE, status, body, .. }) => {
                    if let Mount::Loading(answer) = &mut self.mount {
                        *answer =
                            Some(if status == 200 { Ok(body) } else { Err(Failed::PageLoad { status: Some(status) }) });
                    }
                    continue;
                }
                Report::Fetch(fetch::Report::Failed { exchange: PAGE_EXCHANGE }) => {
                    if let Mount::Loading(answer) = &mut self.mount {
                        *answer = Some(Err(Failed::PageLoad { status: None }));
                    }
                    continue;
                }
                other => other,
            };
            let read_on = matches!(
                &report,
                Report::Fetch(
                    fetch::Report::StreamOpened
                        | fetch::Report::StreamRefused { .. }
                        | fetch::Report::StreamPiece { .. }
                )
            );
            let report = match report {
                Report::Fetch(report) => host::Report::Heard(adapter::fetched(report)),
                Report::Carried { reports, writes } => host::Report::Carried { reports, writes },
                Report::Due => host::Report::Due,
                Report::World(Heard::Clock | Heard::Printed(_)) => continue,
                Report::World(Heard::Stopped) => return Err(Failed::Stopped),
                Report::World(Heard::Failed { words }) => return Err(Failed::World(words)),
            };
            self.give(report, read_on);
        }
        if let Some(terminal) = &mut self.terminal {
            terminal.host.clocks(now, wall);
            let world = self.native.expect("terminal has a native world")(self.memory.slices_mut());
            let (_, _, processes) = world.parts();
            let Process::Other(Native::Terminal(connection)) = &mut processes[terminal.at] else {
                unreachable!("terminal connection")
            };
            let events = connection.take();
            for event in events {
                self.give_tui(TuiReport::Heard(event))?;
            }
            if self.terminal.as_ref().is_some_and(|terminal| terminal.host.deadline().is_some_and(|at| at <= now)) {
                self.give_tui(TuiReport::Due)?;
            }
        }
        if !matches!(self.mount, Mount::Loading(_)) {
            self.host.draw(&mut self.surface, &mut Vec::new());
        }
        Ok(progress)
    }

    fn walk_turn(&mut self) -> bool {
        match self.turn() {
            Ok(progress) => progress,
            Err(Failed::LogCut) => panic!("the session log exceeded {LOG_BYTES} bytes"),
            Err(Failed::Stopped) => panic!("world stopped during the walk"),
            Err(Failed::World(words)) => panic!("world failed: {}", String::from_utf8_lossy(&words)),
            Err(why @ (Failed::Closed | Failed::NotBrowsed | Failed::Asked(_))) => panic!("terminal failed: {why:?}"),
            Err(Failed::Bound | Failed::Turns | Failed::NoLink | Failed::PageLoad { .. }) => {
                unreachable!("turn only reports world or terminal failures")
            }
        }
    }

    fn carry_tab(&mut self, act: host::TabAct) {
        let native = self.native.expect("tab requires the hosted walk");
        if self.tab.is_none() {
            match &act {
                host::TabAct::Open { .. } => {
                    let parameters = story::parameters(self.world());
                    let config = temper_playground::documents::visitor(&parameters.deployment);
                    self.tab = Some(native(self.memory.slices_mut()).spawn(|| {
                        Process::Other(Native::Tab(Box::new(skein_playground::tab::Tab::new(
                            &config.io,
                            &config.http,
                            config.http.head,
                        ))))
                    }));
                }
                host::TabAct::Point { .. } | host::TabAct::Close => return,
            }
        }
        let (_, _, processes) = native(self.memory.slices_mut()).parts();
        let Process::Other(Native::Tab(tab)) = &mut processes[self.tab.expect("opened tab")] else {
            unreachable!("tab process")
        };
        match act {
            host::TabAct::Open { .. } | host::TabAct::Close => tab.close(),
            host::TabAct::Point { to } => tab.point(&to),
        }
    }

    fn give(&mut self, report: host::Report, read_on: bool) {
        let duties = self.host.report(report);
        // As in the shipped carrier, tab acts precede the sign-in transport.
        // Opening a simulated tab is never refused, so no TabRefused is reported.
        for act in duties.tab {
            self.carry_tab(act);
        }
        if let Some(look) = duties.keep_look {
            // The native page keeps the look in its small store, alongside the session.
            self.store.write(temper_client_shell_web::records::LOOK_KEY, &look, &mut self.memory).ok();
        }
        let mut requests = adapter::requests(duties.asked);
        requests.navigate = duties.navigate;
        if let Some(to) = duties.replace {
            self.memory.navigate(&to);
        }
        self.pending_input |= !requests.exchanges.is_empty() || requests.stream.is_some() || read_on;
        for exchange in &requests.exchanges {
            if exchange.path.as_ref() == b"/jig/v1/sign-in/link" {
                self.signing_in = Some(exchange.id);
            }
        }
        let mut reports = Vec::new();
        transport::carry(requests, &mut self.store, &mut self.memory, &mut reports);
        if duties.writes != 0 || !reports.is_empty() {
            self.inbox.raise(Report::Carried { reports, writes: duties.writes });
        }
        if read_on {
            self.memory.read_on();
        }
    }

    fn failed(&self, step: u32, why: &str) {
        eprintln!("playground at {} ns: person step {step}: {why}", self.world().now().as_nanos());
        for node in self.host.tree().nodes() {
            if let Some(name) = &node.name {
                eprintln!("playground page {:?}: {}", node.role, String::from_utf8_lossy(name));
            }
        }
    }
}

impl Page {
    /// The separate tab's last answer; never part of the page's printed surface.
    #[must_use]
    pub fn tab(&self) -> Option<&skein_playground::tab::Shown> {
        let Process::Other(Native::Tab(tab)) = &self.world().processes()[self.tab?] else {
            unreachable!("tab process")
        };
        tab.shown()
    }
}

#[cfg(test)]
#[path = "web/tests.rs"]
mod tests;
