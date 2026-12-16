//! The client host on every target and the browser's shell on wasm32.
//! The gallery uses this shell's bundle assets (temper/docs/design/client/web/gallery.md, 1).
#![forbid(unsafe_code)]
#[cfg(target_arch = "wasm32")]
use jig_client_shell_web::{adapter, sign_in};
#[cfg(target_arch = "wasm32")]
use skein_ui::{Act, NodeId};
#[cfg(target_arch = "wasm32")]
use skein_ui_web::{
    clipboard, fetch, files, hidden, history,
    inbox::Inbox,
    page::{Page, web::Dom},
    platform, screen,
    store::Store,
    timer, title, transport,
};
#[cfg(target_arch = "wasm32")]
use std::{cell::RefCell, rc::Rc};
#[cfg(any(test, target_arch = "wasm32"))]
mod catalogue;
mod examples;
#[cfg(target_arch = "wasm32")]
mod focus;
#[cfg(any(test, target_arch = "wasm32"))]
mod handed_document;
#[cfg(any(test, target_arch = "wasm32"))]
mod handed_preview;
pub mod host;
#[cfg(any(target_arch = "wasm32", test))]
mod internal;
pub mod journey;
pub mod limits;
pub mod public;
#[cfg(target_arch = "wasm32")]
mod push;
pub mod records;
#[cfg(any(target_arch = "wasm32", test))]
mod reload;
#[cfg(any(target_arch = "wasm32", test))]
mod viewport;
#[cfg(any(target_arch = "wasm32", test))]
mod ways_rail;

/// The browser bundle's stylesheets in order, relative to the repository root.
pub const STYLESHEETS: [&str; 2] =
    ["temper/crates/temper-client-shell-web/temper.css", "temper/crates/temper-client-shell-web/task-pages.css"];
/// The browser bundle's files directory, relative to the repository root.
pub const FILES: &str = "temper/crates/temper-client-shell-web/files";
/// The browser bundle's first stylesheet, as text.
pub const MAIN_CSS_TEXT: &str = include_str!("../temper.css");

/// The frame's reports (temper/docs/design/playground.md, 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Pause,
    Speed(skein_ui_web::bridge::Speed),
    Reset,
    Replay,
    Story(&'static str),
    Log,
}

/// How the embedded page enters a replacement world (temper/docs/design/playground.md, 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaygroundEntry {
    Welcome,
    Replay,
}

#[cfg(target_arch = "wasm32")]
pub enum Report {
    Push(temper_client_domain::pages::told::Report),
    Start,
    Mark,
    Save,
    Due,
    Visibility(hidden::Report),
    TabRefused,
    Act(NodeId, Act),
    Fetch(fetch::Report),
    Carried(Vec<transport::Carried>, u32),
    Copied(clipboard::Report),
    File(host::FileReport),
    Screen(screen::Report),
    Place(Box<[u8]>),
    Returned(Box<[u8]>),
    Frame(Control),
    World(platform::worker::Heard),
}
#[cfg(target_arch = "wasm32")]
/// The shared host loop (temper/docs/design/playground.md, 6).
pub struct Shell<P: ShellPlatform> {
    host: host::Host,
    push_inbox: Rc<Inbox<Report>>,
    recorder: Option<journey::Recorder>,
    page: Rc<RefCell<Page<'static>>>,
    dom: Dom,
    platform: P,
    store: Store,
    kept: Store,
    screen: screen::web::Screen<Report>,
    clipboard: clipboard::web::Clipboard<Report>,
    files: Option<files::web::Files<Report>>,
    history: Rc<history::web::History>,
    timer: P::Timer,
    title: title::web::Title,
    heading_focus: focus::HeadingFocus,
    viewport: Option<host::Viewport>,
    tasks_viewport: viewport::Tasks,
    _tasks_chrome: viewport::web::Chrome,
    ways_rail: ways_rail::Rail,
    playground_folded: bool,
}
#[cfg(target_arch = "wasm32")]
const PLAYGROUND_FOLD: &str = "temper.playground.folded";

#[cfg(target_arch = "wasm32")]
fn folded_playground() -> bool {
    let Some(window) = web_sys::window() else { return false };
    let Ok(Some(storage)) = window.session_storage() else { return false };
    storage.get_item(PLAYGROUND_FOLD).ok().flatten().as_deref() == Some("1")
}

#[cfg(target_arch = "wasm32")]
fn keep_playground_fold(folded: bool) {
    let Some(window) = web_sys::window() else { return };
    let Ok(Some(storage)) = window.session_storage() else { return };
    let _kept = if folded { storage.set_item(PLAYGROUND_FOLD, "1") } else { storage.remove_item(PLAYGROUND_FOLD) };
}

#[cfg(target_arch = "wasm32")]
pub trait ShellPlatform: platform::Platform {
    type Timer;
    fn clocks(&self) -> (skein_lib::Time, skein_lib::Wall);
    fn read_on_exchange(&mut self, exchange: u32);
    fn fired(timer: &mut Self::Timer);
    fn end(&self, timer: &mut Self::Timer);
    fn timer(&self, timer: &mut Self::Timer, deadline: Option<skein_lib::Time>, now: skein_lib::Time);
}
#[cfg(target_arch = "wasm32")]
impl ShellPlatform for platform::Browser<Report> {
    type Timer = timer::web::Timer;
    fn read_on_exchange(&mut self, exchange: u32) {
        self.fetch.read_on_exchange(exchange);
    }
    fn clocks(&self) -> (skein_lib::Time, skein_lib::Wall) {
        platform::clocks()
    }
    fn fired(timer: &mut Self::Timer) {
        timer.fired();
    }
    fn end(&self, timer: &mut Self::Timer) {
        timer.set(None, platform::clocks().0);
    }
    fn timer(&self, timer: &mut Self::Timer, deadline: Option<skein_lib::Time>, now: skein_lib::Time) {
        timer.set(deadline, now);
    }
}
#[cfg(target_arch = "wasm32")]
pub fn start() {
    let window = web_sys::window().expect("window");
    let host = window.location().hostname().expect("host");
    let address = window.location().pathname().expect("path")
        + &window.location().search().expect("query")
        + &window.location().hash().expect("fragment");
    let (settings, cleaned) = internal::internal(&host, &address);
    if cleaned != address {
        window
            .history()
            .expect("history")
            .replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&cleaned))
            .expect("remove internal settings");
    }
    let path = cleaned.split('#').next().expect("address before fragment");
    let document = window.document().expect("document");
    let meta = document
        .query_selector("meta[name=\"temper-record\"]")
        .expect("record selector")
        .and_then(|meta| meta.get_attribute("content"));
    match internal::start(path.as_bytes(), settings, meta.as_deref()) {
        internal::Start::Handed { task, number } => handed_preview::web::start(task, number),
        internal::Start::Public => {
            push::manifest();
            public::web::start(path.as_bytes());
        }
        internal::Start::Application { settings, record } => {
            push::manifest();
            start_signed_in(settings, record);
        }
    }
}
#[cfg(target_arch = "wasm32")]
fn start_signed_in(settings: internal::Internal, record: bool) {
    if !skein_ui_web::restart::Restart::new(
        3,
        skein_lib::Duration::from_secs(60),
        "temper-restarts",
        "The application failed.",
    )
    .install("app")
    {
        return;
    }
    // Replace the printed secret's address before starting anything that can send.
    let secret = sign_in::web::take_from_page(&sign_in::Route {
        path: b"/jig/v1/sign-in/link",
        page: Some(temper_client_domain::sign_in::LINK_PAGE),
        home: b"/welcome",
    });
    let window = web_sys::window().expect("window");
    let document = window.document().expect("document");
    let ways = document
        .query_selector("meta[name=\"temper-sign-in\"]")
        .expect("sign-in selector")
        .and_then(|meta| meta.get_attribute("content"))
        .unwrap_or_default();
    let origin = window.location().origin().expect("origin");
    let parsed_ways = temper_client_view::sign_in::Ways::parse(&ways, origin.as_bytes());
    let mount = document.get_element_by_id("app").expect("bundle mount");
    catalogue::install(&document);
    examples::install(&document);
    let facts = platform::facts();
    let path = window.location().pathname().expect("path") + &window.location().search().expect("query");
    #[cfg(debug_assertions)]
    assert_ne!(path.split('?').next(), Some("/test/panic"), "the test address panics at start");
    let inbox = Inbox::new();
    if record {
        record_keys(&document, &inbox);
    }
    let platform =
        platform::Browser::new(fetch::web::Fetch::new(limits::EXCHANGES + 1, Rc::clone(&inbox), Report::Fetch))
            .with_loopback_navigation(settings.loopback_navigation)
            .with_visibility(Report::Visibility);
    let store = Store::new(b"temper.", None);
    let mut host = host::Host::new(
        limits::client_for(settings.small_window),
        facts.seed,
        facts.now,
        facts.wall,
        facts.offset,
        parsed_ways,
    );
    let mut forges = Vec::new();
    host.forge_sign_in(forge_sign_in(&document, &mut forges));
    let kept = Store::kept(b"temper.", None);
    let mut stored = store.read_all(&platform);
    stored.extend(kept.read_all(&platform).into_iter().filter(|record| record.key.as_ref() == records::LOOK_KEY));
    let recorder = record.then(|| {
        journey::Recorder::new(&journey::Facts {
            seed: facts.seed,
            now: facts.now,
            wall: facts.wall,
            primary: facts.primary,
            zone_minutes: facts.offset,
            ways: Some((ways.into_bytes().into(), origin.into_bytes().into())),
            forges,
            path: path.as_bytes().into(),
            secret: secret.clone(),
            stored: stored.clone(),
        })
    });
    host.start(path.as_bytes(), stored, secret);
    night(&document, host.night());
    let page = Rc::new(RefCell::new(host::page(&host.bounds.tree, facts.primary)));
    let dom = Dom::new(mount, &page, &inbox, Report::Act, &[]);
    let history = Rc::new(browser_history(Rc::clone(&inbox)));
    let timer = timer::web::Timer::new(Rc::clone(&inbox), || Report::Due);
    let mut shell = Shell::new(host, page, dom, platform, store, history, timer, &inbox);
    shell.recorder = recorder;
    // The part's document listeners live for the page, not for a replaceable playground world.
    shell.files = Some(files::web::Files::new(
        Rc::clone(&inbox),
        |report| Report::File(host::FileReport::Given(report)),
        limits::CHAT_FILES,
    ));
    push::state(Rc::clone(&inbox));
    inbox.start(Box::new(move |inbox| shell.turn(inbox)));
    inbox.raise(Report::Start);
}
/// Use the same entry positions on the signed-in page and in the Playground frame.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn browser_history(inbox: Rc<Inbox<Report>>) -> history::web::History {
    history::web::History::with_scrollport(inbox, Report::Place, Report::Returned, viewport::web::PORT)
}

/// The playground's logical addresses may be hosted under a site prefix.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn playground_history(inbox: Rc<Inbox<Report>>, mount: &'static str) -> history::web::History {
    history::web::History::with_scrollport_at_mount(inbox, Report::Place, Report::Returned, viewport::web::PORT, mount)
}

/// The page follows the domain's look even when keeping it is refused (client/pages/README.md).
#[cfg(target_arch = "wasm32")]
fn night(document: &web_sys::Document, on: bool) {
    let html = document.document_element().expect("document html");
    if html.has_attribute("data-night") == on {
        return;
    }
    if on {
        html.set_attribute("data-night", "").expect("set night look");
    } else {
        html.remove_attribute("data-night").expect("remove night look");
    }
}
#[cfg(target_arch = "wasm32")]
impl<P: ShellPlatform> Shell<P> {
    /// Builds the shared loop from the page's started host and browser parts
    /// (temper/docs/design/client/web/shell.md, 1).
    #[expect(
        clippy::too_many_arguments,
        reason = "the page supplies the host, DOM and platform parts of the shared loop"
    )]
    pub fn new(
        mut host: host::Host,
        page: Rc<RefCell<Page<'static>>>,
        dom: Dom,
        platform: P,
        store: Store,
        history: Rc<history::web::History>,
        timer: P::Timer,
        inbox: &Rc<Inbox<Report>>,
    ) -> Self {
        let playground_folded = !host.playground_restart_held() && folded_playground();
        host.playground_fold(playground_folded);
        Self {
            host,
            push_inbox: Rc::clone(inbox),
            recorder: None,
            page,
            dom,
            platform,
            store,
            kept: Store::kept(b"temper.", None),
            screen: screen::web::Screen::new(Rc::clone(inbox), Report::Screen),
            clipboard: clipboard::web::Clipboard::new(Rc::clone(inbox), Report::Copied),
            files: None,
            history,
            timer,
            title: title::web::Title::default(),
            heading_focus: focus::HeadingFocus::new(),
            viewport: None,
            tasks_viewport: viewport::Tasks::default(),
            _tasks_chrome: viewport::web::Chrome::new(web_sys::window().expect("window")),
            ways_rail: ways_rail::Rail::default(),
            playground_folded,
        }
    }
    /// The page's platform, for its frame's controls and figures.
    pub fn platform(&self) -> &P {
        &self.platform
    }
    /// Read the shared host's playground start state.
    #[must_use]
    pub fn playground_start_state(&self) -> Option<bool> {
        self.host.playground_start_state()
    }
    /// Recognize the bound guide press without sending it to the old world.
    #[must_use]
    pub fn playground_start_over(&self, node: NodeId, act: &Act) -> bool {
        matches!(act, Act::Press) && self.host.playground_start_over(node)
    }
    /// Start from the replacement world's ordinary one-use link, without showing its Welcome.
    pub fn start_playground(&mut self, entry: PlaygroundEntry, path: &[u8], secret: Box<[u8]>) {
        let records = self.store.read_all(&self.platform);
        match entry {
            PlaygroundEntry::Welcome => self.host.start(path, records, Some(secret)),
            PlaygroundEntry::Replay => self.host.start_playground_replay(path, records, secret),
        }
    }

    /// Hand off the mounted frame to a fresh session; no ended-worker domain or
    /// effects cross the seam. The renderer redraws the held controls in place.
    #[must_use]
    pub fn replace_playground(
        self,
        platform: P,
        seed: u64,
        zone: i32,
        timer: P::Timer,
        inbox: &Rc<Inbox<Report>>,
    ) -> Self {
        let (now, wall) = platform.clocks();
        keep_playground_fold(false);
        let host = self.host.replace_playground(seed, now, wall, zone);
        Self::new(host, self.page, self.dom, platform, self.store, self.history, timer, inbox)
    }

    #[must_use]
    pub fn playground_restart_held(&self) -> bool {
        self.host.playground_restart_held()
    }

    pub fn fail_playground_replacement(&mut self) {
        self.host.fail_playground_replacement();
    }

    /// Ends this page's platform and its timer before a fresh life starts.
    pub fn end(&mut self) {
        self.ways_rail.clear();
        self.platform.end(&mut self.timer);
    }
    /// One inbox turn: carry every report's duties, then draw if shown (client/web/shell.md, 1).
    fn turn(&mut self, inbox: &Inbox<Report>) {
        let now = self.begin();
        while let Some(report) = inbox.next() {
            self.report(inbox, report);
        }
        if self.host.draws_turn() {
            self.draw(now);
        } else if self.viewport.is_some() && self.host.task_frame().is_some() {
            self.finish_unchanged(now);
        } else if !reload::page(&self.host) {
            self.finish(None, now);
        }
    }
    pub fn begin(&mut self) -> skein_lib::Time {
        let (now, wall) = self.platform.clocks();
        if let Some(recorder) = &mut self.recorder {
            recorder.turn(now, wall);
        }
        self.host.clocks(now, wall);
        now
    }
    /// Carries one host report in order and holds its viewport policy for the draw.
    pub fn report(&mut self, inbox: &Inbox<Report>, report: Report) {
        let read_exchange = match &report {
            Report::Fetch(report) => adapter::read_on_exchange(report),
            Report::Push(_)
            | Report::Start
            | Report::Mark
            | Report::Save
            | Report::Due
            | Report::Visibility(_)
            | Report::TabRefused
            | Report::Act(..)
            | Report::Carried(..)
            | Report::Copied(_)
            | Report::File(_)
            | Report::Screen(_)
            | Report::Place(_)
            | Report::Returned(_)
            | Report::Frame(_)
            | Report::World(_) => None,
        };
        let read_on = matches!(
            &report,
            Report::Fetch(
                fetch::Report::StreamOpened | fetch::Report::StreamRefused { .. } | fetch::Report::StreamPiece { .. }
            )
        );
        let Some(report) = self.host_report(report) else { return };
        let returning = report.returning();
        let before = self.host.task_frame();
        let duties = if let Some(recorder) = &mut self.recorder {
            recorder.report(&mut self.host, &self.page.borrow(), report)
        } else {
            self.host.report(report)
        };
        if self.host.draws_turn() {
            let document = web_sys::window().expect("window").document().expect("document");
            night(&document, self.host.night());
        }
        self.tasks_viewport.reported(before, self.host.task_frame(), returning, duties.viewport);
        self.carry(inbox, duties, read_on, read_exchange);
    }
    /// The worker page draws only when this view or its time words need a build.
    pub fn needs_draw(&self) -> bool {
        self.host.needs_draw()
    }
    /// Keep the non-drawing duties of a turn that carried reports for an unchanged view.
    pub fn finish_unchanged(&mut self, now: skein_lib::Time) {
        if !reload::page(&self.host) {
            // A navigation can fold disclosures even when it needs no patches.
            let viewport = self.patch(&[]);
            self.finish(Some((&[], viewport)), now);
        }
    }
    /// Keep the deadline on frame-only turns, which carry no shell reports.
    pub fn retime(&mut self, now: skein_lib::Time) {
        self.platform.timer(&mut self.timer, self.host.deadline(), now);
    }
    pub fn draw(&mut self, now: skein_lib::Time) {
        if reload::page(&self.host) {
            return;
        }
        let mut ops = Vec::new();
        self.host.draw(&mut self.page.borrow_mut(), &mut ops);
        let folded = self.host.playground_folded();
        if folded != self.playground_folded {
            self.playground_folded = folded;
            keep_playground_fold(folded);
        }
        let viewport = self.patch(&ops);
        let document = web_sys::window().expect("window").document().expect("document");
        forge_links(&document);
        self.ways_rail.sync(&document);
        self.finish(Some((&ops, viewport)), now);
    }

    fn patch(&mut self, ops: &[skein_ui_web::page::Op]) -> viewport::web::Patched {
        let viewport = self.viewport.take().unwrap_or(host::Viewport::Restore);
        let plan = self.tasks_viewport.paint(self.host.task_frame());
        let document = web_sys::window().expect("window").document().expect("document");
        let correction = viewport::web::Correction::sample(&document, plan.motion, viewport == host::Viewport::InPlace);
        let had_tab_focus = catalogue::has_tab_focus(&document);
        if matches!(viewport, host::Viewport::Keep | host::Viewport::InPlace) {
            self.dom.apply_keeping_scroll(ops);
        } else {
            self.dom.apply(ops);
        }
        catalogue::patched(&document, had_tab_focus);
        examples::patched(&document);
        viewport::web::Patched { viewport, ready: plan.ready, reset: plan.reset, correction }
    }
    /// The host's report, or none for the shell's recording marks and saves; the timer told it fired.
    fn host_report(&mut self, report: Report) -> Option<host::Report> {
        match report {
            Report::Push(report) => host::Report::Push(report),
            Report::Start => host::Report::Start,
            Report::Frame(_) | Report::World(_) => return None,
            Report::Mark => {
                if let Some(recorder) = &mut self.recorder {
                    recorder.mark(&self.page.borrow());
                }
                return None;
            }
            Report::Save => {
                self.save_recording(false);
                return None;
            }
            Report::Due => {
                P::fired(&mut self.timer);
                host::Report::Due
            }
            Report::Visibility(report) => host::Report::Visibility(report),
            Report::TabRefused => host::Report::TabRefused,
            Report::Screen(report) => host::Report::Screen(report),
            Report::Act(node, act) => host::Report::Act { node, act },
            Report::Place(path) => host::Report::Place { path },
            Report::Returned(path) => host::Report::Returned { path },
            Report::Fetch(report) => host::Report::Heard(adapter::fetched(report)),
            Report::Copied(report) => host::Report::Copied {
                token: report.token,
                written: match report.outcome {
                    clipboard::Outcome::Done => temper_client_domain::copy::Written::Done,
                    clipboard::Outcome::Refused => temper_client_domain::copy::Written::Refused,
                    clipboard::Outcome::Failed => temper_client_domain::copy::Written::Failed,
                },
            },
            Report::File(report) => host::Report::File(report),
            Report::Carried(reports, writes) => host::Report::Carried { reports, writes },
        }
        .into()
    }
    /// Carries one report's requests, navigation, store writes and stream read.
    fn carry(&mut self, inbox: &Inbox<Report>, duties: host::Duties, read_on: bool, read_exchange: Option<u32>) {
        // Push permission is asked inside the press event, before any asynchronous work.
        for duty in &duties.push {
            push::carry(Rc::clone(&self.push_inbox), *duty);
        }
        // Keep the person's gesture: tabs precede transport in this turn
        // (skein/docs/design/ui/web/effects.md, section 2).
        for tab in &duties.tab {
            match tab {
                host::TabAct::Open { words } => {
                    if !platform::Platform::open_tab(&mut self.platform, words) {
                        inbox.raise(Report::TabRefused);
                    }
                }
                host::TabAct::Point { to } => platform::Platform::point_tab(&mut self.platform, to),
                host::TabAct::Close => platform::Platform::close_tab(&mut self.platform),
            }
        }
        if let Some(on) = duties.screen {
            if on {
                self.screen.enter();
            } else {
                self.screen.leave();
            }
        }
        // Keep the person's gesture (skein/docs/design/ui/web/effects.md, section 2).
        if let Some((token, words)) = &duties.copy {
            self.clipboard.write(*token, words);
        }
        // Pick must run within the press's browser event, just as a tab's opening does.
        let duties = duties.carry_files(
            |bound| {
                // The root takes picks as files given to the page; it has no pick token.
                const PICK: u32 = 0;
                if let Some(part) = &self.files {
                    part.pick(PICK, bound);
                } else {
                    inbox.raise(Report::File(host::FileReport::Given(files::Report::Refused { token: PICK })));
                }
            },
            |name, bytes| download(&String::from_utf8_lossy(name), bytes),
            |report| inbox.raise(Report::File(report)),
        );
        if duties.departs() {
            self.save_recording(true);
        }
        if let Some(look) = duties.keep_look {
            self.kept.write(records::LOOK_KEY, &look, &mut self.platform).ok();
        }
        let mut requests = adapter::requests(duties.asked);
        requests.navigate = duties.navigate;
        if requests.navigate.is_some() {
            // This acknowledged departure erases its finished request before
            // navigating. The previous turn's close warning is already stale.
            web_sys::window().expect("window").set_onbeforeunload(None);
        }
        if duties.reload {
            let window = web_sys::window().expect("window");
            window.set_onbeforeunload(None);
            window.location().reload().expect("reload the engine's page");
        }
        if let Some(to) = duties.replace {
            let window = web_sys::window().expect("window");
            window.set_onbeforeunload(None);
            window
                .location()
                .replace(std::str::from_utf8(&to).expect("jig address is UTF-8"))
                .expect("replace authorization address");
        }
        let mut carried = Vec::new();
        transport::carry(requests, &mut self.store, &mut self.platform, &mut carried);
        if duties.writes != 0 || !carried.is_empty() {
            inbox.raise(Report::Carried(carried, duties.writes));
        }
        if let Some(exchange) = read_exchange {
            self.platform.read_on_exchange(exchange);
        }
        if read_on {
            platform::Platform::read_on(&mut self.platform);
        }
        match viewport::entry(duties.show, duties.viewport) {
            Some(viewport::Entry::Show { path, replace, keep: true }) => self.history.show_kept(&path, replace),
            Some(viewport::Entry::Show { path, replace, keep: false }) => self.history.show(&path, replace),
            Some(viewport::Entry::Checkpoint) => self.history.keep(),
            None => {}
        }
        if let Some(viewport) = duties.viewport {
            self.viewport = Some(viewport);
        }
    }
    fn finish(&mut self, drawn: Option<(&[skein_ui_web::page::Op], viewport::web::Patched)>, now: skein_lib::Time) {
        let window = web_sys::window().expect("window");
        let document = window.document().expect("document");
        let mut heading = document.query_selector("main h1").expect("heading selector");
        let words = if document.query_selector("main.temper-home").expect("Home selector").is_some() {
            "Home".to_owned()
        } else if document.query_selector("main.temper-chats-page").expect("Chats selector").is_some() {
            "Chats".to_owned()
        } else if document.query_selector("main.temper-welcome").expect("Welcome selector").is_some() {
            "Welcome · first run".to_owned()
        } else if document.query_selector("main.temper-tasks-question").expect("question selector").is_some() {
            "question".to_owned()
        } else {
            heading.as_ref().and_then(|element| element.text_content()).unwrap_or_default()
        };
        // Session storage survives reload, but closing the tab loses its requests.
        let closing_loses = records::closing_loses(&self.store.read_all(&self.platform));
        self.title.set(words.as_bytes(), b"temper", b"en", closing_loses);
        if let Some((ops, patched)) = drawn {
            let region = viewport::web::region(&document);
            if let Some(port) = &region {
                viewport::web::prepare(&window, port, patched.ready, patched.reset);
            }
            let focus = viewport::requested_focus(self.host.tree(), ops);
            let mut restored = false;
            for effect in patched.viewport.after_patches(focus, ops) {
                match *effect {
                    viewport::Effect::Top => window.scroll_to_with_x_and_y(0.0, 0.0),
                    viewport::Effect::Heading { new_page } => {
                        self.heading_focus.finish(&document, heading.take(), new_page, focus.is_some());
                    }
                    viewport::Effect::CancelHeading => self.heading_focus.cancel(),
                    viewport::Effect::Restore => restored = self.history.restore_when(patched.ready),
                }
            }
            if let Some(port) = region {
                let unseen = !restored && patched.correction.apply(&port);
                viewport::web::sync(&port, patched.reset, unseen);
            }
        }
        let deadline = self.host.deadline();
        if let Some(recorder) = &mut self.recorder {
            recorder.deadline(deadline);
        }
        self.platform.timer(&mut self.timer, deadline, now);
    }
    fn save_recording(&mut self, departing: bool) {
        if departing {
            if let Some(recorder) = self.recorder.take() {
                download("journey.recording", &journey::saved(&recorder.end(&self.page.borrow())));
            }
        } else if let Some(recorder) = &self.recorder {
            download("journey.recording", &journey::saved(&recorder.save(&self.page.borrow())));
        }
    }
}

#[cfg(target_arch = "wasm32")]
/// Re-applies the tab policy to the page's forge sign-in links.
fn forge_links(document: &web_sys::Document) {
    // Nodes can be reused by a later page: remove this shell's previous
    // tab policy before applying it to the current forge links.
    for _ in 0..temper_client_view::forge_sign_in::FORGES {
        let Some(link) = document.query_selector("a[data-temper-forge-sign-in]").expect("previous forge link selector")
        else {
            break;
        };
        for name in ["target", "rel", "data-temper-forge-sign-in"] {
            link.remove_attribute(name).expect("previous forge link policy");
        }
    }
    // These are the page-owned Forgejo sign-in links. The semantic link
    // supplies its checked href; the browser owns opening a new tab.
    for _ in 0..temper_client_view::forge_sign_in::FORGES {
        let Some(link) =
            document.query_selector("a[href$='/user/oauth2/temper']:not([target])").expect("forge link selector")
        else {
            break;
        };
        link.set_attribute("data-temper-forge-sign-in", "").expect("forge link policy marker");
        link.set_attribute("target", "_blank").expect("link target");
        link.set_attribute("rel", "noopener noreferrer").expect("link relation");
    }
}

#[cfg(target_arch = "wasm32")]
fn forge_sign_in(document: &web_sys::Document, raw: &mut Vec<Box<[u8]>>) -> temper_client_view::forge_sign_in::Forges {
    let mut facts = temper_client_view::forge_sign_in::Forges::new();
    let mut selector = String::from("meta[name='temper-forge-sign-in']");
    for _ in 0..temper_client_view::forge_sign_in::FORGES {
        let Some(meta) = document.query_selector(&selector).expect("forge meta selector") else { break };
        if let Some(content) = meta.get_attribute("content") {
            facts.read(&content);
            raw.push(content.into_bytes().into());
        }
        selector.push_str(" ~ meta[name='temper-forge-sign-in']");
    }
    let mut selector = String::from("meta[name='temper-forge-sign-in-off']");
    for _ in 0..temper_client_view::forge_sign_in::FORGES {
        let Some(meta) = document.query_selector(&selector).expect("forge off meta selector") else { break };
        if let Some(content) = meta.get_attribute("content") {
            facts.read_off(&content);
            raw.push([b"off ".as_slice(), content.as_bytes()].concat().into());
        }
        selector.push_str(" ~ meta[name='temper-forge-sign-in-off']");
    }
    facts
}

#[cfg(target_arch = "wasm32")]
fn record_keys(document: &web_sys::Document, inbox: &Rc<Inbox<Report>>) {
    use wasm_bindgen::{JsCast, closure::Closure};
    let inbox = Rc::clone(inbox);
    let listener = Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(move |event: web_sys::KeyboardEvent| {
        if !event.alt_key() || !event.shift_key() {
            return;
        }
        let report = match event.code().as_str() {
            "KeyM" => Report::Mark,
            "KeyS" => Report::Save,
            _ => return,
        };
        event.prevent_default();
        event.stop_immediate_propagation();
        if !event.repeat() {
            inbox.raise(report);
        }
    });
    let options = web_sys::AddEventListenerOptions::new();
    options.set_capture(true);
    document
        .add_event_listener_with_callback_and_add_event_listener_options(
            "keydown",
            listener.as_ref().unchecked_ref(),
            &options,
        )
        .expect("recording keys listener");
    listener.forget();
}

#[cfg(target_arch = "wasm32")]
fn download(name: &str, bytes: &[u8]) {
    use wasm_bindgen::{JsCast, closure::Closure};
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(bytes));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("application/octet-stream");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).expect("download blob");
    let url = web_sys::Url::create_object_url_with_blob(&blob).expect("download URL");
    let window = web_sys::window().expect("window");
    let document = window.document().expect("document");
    let anchor = document.create_element("a").expect("download anchor").unchecked_into::<web_sys::HtmlAnchorElement>();
    anchor.set_href(&url);
    anchor.set_download(name);
    anchor.click();
    // Give the browser a later task to start the download before releasing its URL.
    let revoke = Closure::once_into_js(move || web_sys::Url::revoke_object_url(&url).expect("revoke download URL"));
    window
        .set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 1_000)
        .expect("download URL cleanup timer");
}
