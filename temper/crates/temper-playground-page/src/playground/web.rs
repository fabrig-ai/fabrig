//! The page's life, frame and fail-stop hook (temper/docs/design/playground.md, 6;
//! skein/docs/design/playground.md, 7).
use super::{
    Control, DEFAULT_STORY, Figures, PACES, STORIES, control, memory_words, printed_link, restart, slice_words,
    time_words,
};
use jig_client_shell_web::sign_in;
use skein_lib::{Time, Wall};
use skein_ui_web::{
    bridge::{self, Speed},
    history,
    inbox::Inbox,
    page::{Page, web::Dom},
    platform::{
        self,
        worker::{FailStop, Heard, Worker, shown, worker_address},
    },
    store::Store,
};
use std::{cell::RefCell, rc::Rc};
use temper_client_shell_web::{PlaygroundEntry, Report, Shell, ShellPlatform, host, limits, playground_history};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

// Four MiB bounds the page's kept log; past this the kit writes a replayable cut.
const LOG_BYTES: u32 = 4 * 1024 * 1024;
const MOUNT: &str = match option_env!("TEMPER_INTERNAL_PLAYGROUND_BASE_PATH") {
    Some(mount) => mount,
    None => "",
};

thread_local! {
    // Independent of the shell and the inbox: the panic may hold either one's borrow.
    static FAIL_STOP: RefCell<Option<FailStop<Report>>> = const { RefCell::new(None) };
}

/// The page owns the worker adapter; the shell knows only its platform seam.
struct World(Worker<Report>);

impl platform::Platform for World {
    fn read_all(&self) -> Vec<skein_ui_web::store::Record> {
        self.0.read_all()
    }
    fn write(&mut self, key: &[u8], value: &[u8]) -> bool {
        self.0.write(key, value)
    }
    fn remove(&mut self, key: &[u8]) {
        self.0.remove(key);
    }
    fn send(&mut self, exchange: &skein_ui_web::fetch::Exchange) {
        self.0.send(exchange);
    }
    fn navigate(&mut self, to: &[u8]) {
        if MOUNT.is_empty() {
            self.0.navigate(to);
        } else if shown(to) {
            let logical = std::str::from_utf8(to).expect("visible ASCII navigation");
            self.0.navigate(format!("{MOUNT}{logical}").as_bytes());
        }
    }
    fn stream(&mut self, duty: skein_ui_web::transport::StreamDuty) {
        self.0.stream(duty);
    }
    fn abandon(&mut self, exchange: u32) {
        self.0.abandon(exchange);
    }
    fn read_on(&mut self) {
        self.0.read_on();
    }
}

impl ShellPlatform for World {
    type Timer = ();
    fn read_on_exchange(&mut self, _exchange: u32) {
        // The worker bridge reports pieced exchanges as failed (skein/docs/design/ui/web/README.md, 15).
    }
    fn clocks(&self) -> (Time, Wall) {
        self.0.clocks()
    }
    fn fired((): &mut ()) {}
    fn end(&self, (): &mut ()) {
        self.0.end();
    }
    fn timer(&self, (): &mut (), deadline: Option<Time>, _now: Time) {
        self.0.timer(deadline);
    }
}

/// Starts the frame first; the client waits for the world's printed sign-in link.
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| {
        let log = FAIL_STOP.with(|slot| {
            let slot = slot.try_borrow().ok()?;
            let stop = slot.as_ref()?;
            stop.stop();
            stop.log()
        });
        failure(&info.to_string(), log.as_deref(), true);
    }));
    if MOUNT.is_empty() {
        let document = document();
        element(super::FRAME).remove_attribute("hidden").expect("show frame");
        element(super::VERSION).set_text_content(Some(concat!("temper ", env!("CARGO_PKG_VERSION"))));
        let select = element(super::STORY).unchecked_into::<web_sys::HtmlSelectElement>();
        for (name, _) in STORIES {
            let option = document.create_element("option").expect("story option");
            option.set_attribute("value", name).expect("story name");
            option.set_text_content(Some(&format!("Story {}", name.to_uppercase())));
            select.append_child(&option).expect("offered story");
        }
    }
    let inbox = Inbox::new();
    controls(&inbox);
    let history = Rc::new(playground_history(Rc::clone(&inbox), MOUNT));
    let mut life = Life {
        shell: None,
        history,
        inbox: Rc::downgrade(&inbox),
        effect_scope: None,
        facts: platform::facts(),
        story: DEFAULT_STORY,
        speed: Speed::ONE,
        figures: Figures::new(),
        failed: false,
        awaiting_link: true,
        entry: PlaygroundEntry::Welcome,
    };
    life.reset(&inbox, if MOUNT.is_empty() { PlaygroundEntry::Welcome } else { PlaygroundEntry::Replay });
    inbox.start(Box::new(move |inbox| life.turn(inbox)));
}

struct Life {
    shell: Option<Shell<World>>,
    // The history listeners and inbox live for the page. A replay hands its mount to the next shell.
    history: Rc<history::web::History>,
    inbox: std::rc::Weak<Inbox<Report>>,
    effect_scope: Option<Rc<()>>,
    facts: platform::Facts,
    story: &'static str,
    speed: Speed,
    figures: Figures,
    failed: bool,
    awaiting_link: bool,
    entry: PlaygroundEntry,
}

impl Life {
    fn inbox(&self) -> Rc<Inbox<Report>> {
        self.inbox.upgrade().expect("the page's inbox lives with its listeners")
    }

    fn worker(&self) -> Option<&Worker<Report>> {
        self.shell.as_ref().map(|shell| &shell.platform().0)
    }

    fn end(&mut self) {
        self.effect_scope = None;
        if let Some(shell) = &mut self.shell {
            shell.end();
        }
        web_sys::window().expect("window").set_onbeforeunload(None);
    }

    fn reset(&mut self, inbox: &Rc<Inbox<Report>>, entry: PlaygroundEntry) {
        self.end();
        let keep_frame = entry == PlaygroundEntry::Replay && self.shell.is_some();
        if !keep_frame {
            self.shell = None;
            let app = element(super::APP);
            app.set_text_content(None);
            app.remove_attribute("data-bundle-ready").expect("reset hosted entry");
        }
        // All queued reports belong to the ended life; its worker can raise no more.
        while inbox.next().is_some() {}
        FAIL_STOP.with(|slot| slot.replace(None));
        hidden(super::APP, !keep_frame);
        hidden(super::LOADING, keep_frame);
        hidden(super::FAILURE, true);
        clear_log_link();
        disabled(false);
        self.failed = false;
        self.awaiting_link = true;
        self.entry = entry;
        self.speed = Speed::ONE;
        self.facts = platform::facts();
        if MOUNT.is_empty() {
            element(super::STORY).unchecked_into::<web_sys::HtmlSelectElement>().set_value(self.story);
            let description = STORIES.iter().find(|(name, _)| *name == self.story).expect("offered story").1;
            element(super::DESCRIPTION).set_text_content(Some(description));
        }
        let Some(address) = worker_address() else {
            self.failed = true;
            failure("Could not find the playground worker beside boot.js.", None, false);
            return;
        };
        let directory = address.strip_suffix("/boot-worker.js").expect("worker starter address");
        let build = directory.rsplit('/').next().expect("bundle digest directory");
        let worker = Worker::start(
            &address,
            bridge::Start { story: self.story.as_bytes().into(), seed: self.facts.seed, start: self.facts.wall },
            Some(build.as_bytes()),
            LOG_BYTES,
            Rc::clone(inbox),
            Report::Fetch,
            Report::World,
            || Report::Due,
        );
        FAIL_STOP.with(|slot| slot.replace(Some(worker.fail_stop())));
        if !MOUNT.is_empty() {
            let window = web_sys::window().expect("window");
            let module = js_sys::Reflect::get(window.as_ref(), &JsValue::from_str("skeinBundleWorkerModule"))
                .expect("read hosted worker module");
            worker.load_module(&module);
        }
        worker.visibility(document().hidden());
        self.attach(World(worker), inbox);
        self.figures();
    }

    fn attach(&mut self, world: World, inbox: &Rc<Inbox<Report>>) {
        // Browser promises may settle after this shell is gone. Unlike the worker,
        // they can't be stopped, so their reports need a life of their own.
        let effects = Inbox::new();
        let alive = Rc::new(());
        let life = Rc::downgrade(&alive);
        let above = Rc::downgrade(inbox);
        effects.start(Box::new(move |effects| {
            while let Some(report) = effects.next() {
                if life.strong_count() != 0
                    && let Some(above) = above.upgrade()
                {
                    above.raise(report);
                }
            }
        }));
        self.effect_scope = Some(alive);
        self.shell = Some(if let Some(shell) = self.shell.take() {
            shell.replace_playground(world, self.facts.seed, self.facts.offset, (), &effects)
        } else {
            let (now, wall) = world.clocks();
            let mut host = host::Host::new(
                limits::client(),
                self.facts.seed,
                now,
                wall,
                self.facts.offset,
                temper_client_view::sign_in::Ways::NONE,
            );
            if !MOUNT.is_empty() {
                host.standalone_playground(MOUNT);
            }
            let page: Rc<RefCell<Page<'static>>> =
                Rc::new(RefCell::new(host::page(&host.bounds.tree, self.facts.primary)));
            let dom = Dom::new(element(super::APP), &page, inbox, Report::Act, &[]);
            let store = Store::new(b"temper.", None);
            Shell::new(host, page, dom, world, store, Rc::clone(&self.history), (), &effects)
        });
    }

    fn client(&mut self, path: &str, inbox: &Rc<Inbox<Report>>) {
        // Spend the normal printed link without putting its secret in history.
        let route = sign_in::Route {
            path: b"/jig/v1/sign-in/link",
            page: Some(temper_client_domain_forge::sign_in::LINK_PAGE),
            home: b"/welcome",
        };
        let Some(taken) = sign_in::take(&route, path.as_bytes()) else { return };
        self.awaiting_link = false;
        if self.entry == PlaygroundEntry::Welcome {
            let window = web_sys::window().expect("window");
            let logical = std::str::from_utf8(&taken.address).expect("welcome path UTF-8");
            window
                .history()
                .expect("history")
                .replace_state_with_url(&JsValue::NULL, "", Some(&format!("{MOUNT}{logical}")))
                .expect("welcome on this page");
        }
        let shell = self.shell.as_mut().expect("the waiting world's shell");
        shell.start_playground(self.entry, &taken.address, taken.secret);
        if MOUNT.is_empty() {
            hidden(super::LOADING, true);
            hidden(super::APP, false);
        }
        inbox.raise(Report::Start);
    }

    fn stopped(&mut self, words: &str) {
        self.end();
        self.failed = true;
        if let Some(shell) = &mut self.shell
            && shell.playground_restart_held()
            && (MOUNT.is_empty() || element(super::APP).has_attribute("data-bundle-ready"))
        {
            shell.fail_playground_replacement();
        } else {
            let log = self.worker().map(Worker::log);
            failure(words, log.as_deref(), false);
        }
    }

    fn turn(&mut self, inbox: &Inbox<Report>) {
        if let Some(worker) = self.worker() {
            worker.visibility(document().hidden());
        }
        let mut now = self.shell.as_mut().map(Shell::begin);
        let mut carried = false;
        while let Some(mut report) = inbox.next() {
            if let Report::Act(node, act) = &report
                && self.shell.as_ref().is_some_and(|shell| {
                    (!self.failed || shell.playground_restart_held()) && shell.playground_start_over(*node, act)
                })
            {
                report = Report::Frame(Control::Replay);
            }
            match report {
                Report::Frame(control) => {
                    if let Some((story, entry)) = restart(control, self.story) {
                        self.story = story;
                        let entry = if MOUNT.is_empty() { entry } else { PlaygroundEntry::Replay };
                        self.reset(&self.inbox(), entry);
                        carried = false;
                        now = self.shell.as_mut().map(Shell::begin);
                    } else {
                        self.control(control);
                        now = self.shell.as_mut().map(Shell::begin);
                    }
                }
                Report::World(Heard::Printed(printed)) => {
                    if !self.failed
                        && self.awaiting_link
                        && let Some(path) = printed_link(&printed)
                    {
                        self.client(path, &self.inbox());
                        now = self.shell.as_mut().map(Shell::begin);
                    }
                }
                Report::World(Heard::Failed { words }) => {
                    self.stopped(&String::from_utf8_lossy(&words));
                }
                Report::World(Heard::Stopped) => {
                    self.stopped("The playground world stopped.");
                }
                // The worker platform does not report tab visibility (skein/docs/design/ui/web/README.md, 15).
                Report::World(Heard::Clock) | Report::Visibility(_) => {}
                report @ (Report::Start
                | Report::Due
                | Report::Act(..)
                | Report::Fetch(_)
                | Report::TabRefused
                | Report::Copied(_)
                | Report::File(_)
                | Report::Push(_)
                | Report::Screen(_)
                | Report::Carried(..)
                | Report::Place(_)
                | Report::Returned(_)) => {
                    if !self.failed
                        && let Some(shell) = &mut self.shell
                        && (!self.awaiting_link || shell.playground_restart_held())
                    {
                        carried = true;
                        shell.report(inbox, report);
                    }
                }
                report @ (Report::Mark | Report::Save) => {
                    if !self.failed
                        && !self.awaiting_link
                        && let Some(shell) = &mut self.shell
                    {
                        shell.report(inbox, report);
                    }
                }
            }
        }
        if let Some(shell) = &mut self.shell
            && (!self.failed || shell.playground_restart_held())
            && (!self.awaiting_link || shell.playground_restart_held())
        {
            let now = now.unwrap_or_else(|| shell.begin());
            if shell.needs_draw() {
                shell.draw(now);
            } else if carried {
                shell.finish_unchanged(now);
            } else {
                shell.retime(now);
            }
        }
        if !MOUNT.is_empty() {
            self.reveal_when_ready();
        }
        self.figures();
    }

    fn reveal_when_ready(&mut self) {
        let app = element(super::APP);
        if app.has_attribute("data-bundle-ready") || self.failed {
            return;
        }
        match self.shell.as_ref().and_then(Shell::playground_start_state) {
            Some(true) => {
                hidden(super::LOADING, true);
                hidden(super::APP, false);
                app.set_attribute("data-bundle-ready", "").expect("reveal hosted playground");
            }
            Some(false) => self.stopped("Whiteboard could not start."),
            None => {}
        }
    }

    fn control(&mut self, control: Control) {
        match control {
            Control::Reset | Control::Replay | Control::Story(_) => unreachable!("restarts replace the life"),
            Control::Pause => self.pace(Speed::PAUSED),
            Control::Speed(speed) => self.pace(speed),
            Control::Log => {
                if let Some(worker) = self.worker() {
                    download(&worker.log());
                }
            }
        }
    }

    fn pace(&mut self, speed: Speed) {
        if !self.failed
            && let Some(worker) = self.worker()
        {
            worker.pace(speed);
            self.speed = speed;
        }
    }

    fn figures(&mut self) {
        if !MOUNT.is_empty() {
            return;
        }
        let reading = self.worker().map(|worker| {
            let (now, _) = worker.clocks();
            let (memory, slice) = worker.high_water();
            (now, memory, slice)
        });
        let writes = self.figures.update(reading, self.speed, document().hidden());
        if let Some(millis) = writes.millis {
            element(super::TIME).set_text_content(Some(&time_words(millis)));
        }
        if let Some(tenths) = writes.tenths {
            element(super::MEMORY).set_text_content(Some(&memory_words(tenths)));
        }
        if let Some(micros) = writes.micros {
            element(super::SLICE).set_text_content(Some(&slice_words(micros)));
        }
        if let Some(pace) = writes.pace {
            element(super::PACE).set_text_content(Some(pace));
        }
        for ((id, _), pressed) in PACES.into_iter().zip(writes.pressed) {
            if let Some(pressed) = pressed {
                element(id)
                    .set_attribute("aria-pressed", if pressed { "true" } else { "false" })
                    .expect("selected pace");
            }
        }
    }
}

fn document() -> web_sys::Document {
    web_sys::window().expect("window").document().expect("document")
}

fn element(id: &str) -> web_sys::Element {
    document().get_element_by_id(id).expect("playground page element")
}

fn hidden(id: &str, hide: bool) {
    if hide {
        element(id).set_attribute("hidden", "").expect("hide playground section");
    } else {
        element(id).remove_attribute("hidden").expect("show playground section");
    }
}

fn disabled(disable: bool) {
    if !MOUNT.is_empty() {
        return;
    }
    for id in [super::PAUSE, super::HALF, super::ONE, super::TEN, super::STORY] {
        if disable {
            element(id).set_attribute("disabled", "").expect("disable world control");
        } else {
            element(id).remove_attribute("disabled").expect("enable world control");
        }
    }
}

fn controls(inbox: &Rc<Inbox<Report>>) {
    for id in
        [super::PAUSE, super::HALF, super::ONE, super::TEN, super::RESET, super::LOG, super::START_OVER, super::STORY]
    {
        if !MOUNT.is_empty() && id != super::START_OVER {
            continue;
        }
        let reports = Rc::clone(inbox);
        let listener = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            event.prevent_default();
            let story = if MOUNT.is_empty() {
                element(super::STORY).unchecked_into::<web_sys::HtmlSelectElement>().value()
            } else {
                DEFAULT_STORY.to_owned()
            };
            if let Some(control) = control(id, &story) {
                reports.raise(Report::Frame(control));
            }
        });
        element(id)
            .add_event_listener_with_callback(
                if id == super::STORY { "change" } else { "click" },
                listener.as_ref().unchecked_ref(),
            )
            .expect("frame listener");
        listener.forget();
    }
    let reports = Rc::clone(inbox);
    let listener = Closure::<dyn FnMut()>::new(move || reports.raise(Report::World(Heard::Clock)));
    document()
        .add_event_listener_with_callback("visibilitychange", listener.as_ref().unchecked_ref())
        .expect("visibility listener");
    listener.forget();
}

fn log_url(bytes: &[u8]) -> String {
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(bytes));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("application/octet-stream");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).expect("session log blob");
    web_sys::Url::create_object_url_with_blob(&blob).expect("session log URL")
}

fn download(bytes: &[u8]) {
    let url = log_url(bytes);
    let anchor =
        document().create_element("a").expect("session log anchor").unchecked_into::<web_sys::HtmlAnchorElement>();
    anchor.set_href(&url);
    anchor.set_download("temper-playground.log");
    anchor.click();
    // Let the browser start the download before releasing the snapshot's URL.
    let revoke = Closure::once_into_js(move || web_sys::Url::revoke_object_url(&url).expect("revoke log URL"));
    web_sys::window()
        .expect("window")
        .set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 1000)
        .expect("log URL cleanup timer");
}

fn clear_log_link() {
    let target = element(super::FAILURE_LOG);
    if let Some(anchor) = target.first_element_child()
        && let Some(url) = anchor.get_attribute("href")
    {
        web_sys::Url::revoke_object_url(&url).expect("revoke failure log URL");
    }
    target.set_text_content(None);
}

/// Uses only the DOM and the snapshot: safe to display while the loop's cells are borrowed.
fn failure(words: &str, log: Option<&[u8]>, trapped: bool) {
    hidden(super::APP, true);
    hidden(super::LOADING, true);
    hidden(super::FAILURE, false);
    if !MOUNT.is_empty() {
        element(super::APP).set_attribute("data-bundle-ready", "").expect("reveal playground failure");
    }
    web_sys::window().expect("window").set_onbeforeunload(None);
    element(super::FAILURE_WORDS).set_text_content(Some(words));
    disabled(true);
    clear_log_link();
    if let Some(bytes) = log {
        let anchor = document().create_element("a").expect("failure log anchor");
        anchor.set_attribute("href", &log_url(bytes)).expect("failure log URL");
        anchor.set_attribute("download", "temper-playground.log").expect("failure log file name");
        anchor.set_text_content(Some("Download the session log"));
        element(super::FAILURE_LOG).append_child(&anchor).expect("failure log download");
    } else {
        element(super::FAILURE_LOG).set_text_content(Some("The session log could not be taken."));
    }
    if trapped {
        // No callback into a trapped module: a visitor's ordinary link reloads the page.
        let restart = element(super::START_OVER);
        let anchor = document().create_element("a").expect("start over link");
        // A fragment would make a same-document link; the bare path starts a new page.
        let path = web_sys::window().expect("window").location().pathname().expect("page path");
        anchor.set_attribute("href", &path).expect("start over address");
        anchor.set_text_content(Some("Start over"));
        restart
            .parent_node()
            .expect("start over parent")
            .replace_child(&anchor, &restart)
            .expect("plain start over link");
        if MOUNT.is_empty() {
            hidden(super::FRAME, true);
        }
    }
    element(super::FAILURE).unchecked_into::<web_sys::HtmlElement>().focus().expect("failure focus");
}
