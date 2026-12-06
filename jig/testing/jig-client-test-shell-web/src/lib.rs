//! Copy this shell with its host: platform facts enter, host duties leave.
#![forbid(unsafe_code)]
pub mod mapping;

#[cfg(target_arch = "wasm32")]
use jig_client_shell_web::{adapter, look, sign_in};
#[cfg(target_arch = "wasm32")]
use skein_lib::Queue;
#[cfg(target_arch = "wasm32")]
use skein_ui::{Act, NodeId, Owner, look::Names};
#[cfg(target_arch = "wasm32")]
use skein_ui_web::{
    Look, fetch, hidden, history,
    inbox::Inbox,
    page::{Page, web::Dom},
    platform,
    store::Store,
    timer, title, transport, wasm_bindgen,
};
#[cfg(target_arch = "wasm32")]
use std::{cell::RefCell, rc::Rc};
#[cfg(target_arch = "wasm32")]
mod host;
#[cfg(target_arch = "wasm32")]
mod limits;
#[cfg(target_arch = "wasm32")]
mod records;
#[cfg(target_arch = "wasm32")]
const OWNER: Owner = jig_client_view::Owner::Application { number: jig_client_test_domain::FIRST }.opaque();
#[cfg(target_arch = "wasm32")]
const NAMES: &[Names<'_>] = &[look::NAMES, Names { owner: OWNER, prefix: b"jig-test", styles: &[], regions: &[] }];
#[cfg(target_arch = "wasm32")]
enum Report {
    Start,
    Due,
    Visibility(hidden::Report),
    Act(NodeId, Act),
    Fetch(fetch::Report),
    Carried(Vec<transport::Carried>, bool),
    Place(Box<[u8]>),
    Returned(Box<[u8]>),
}
#[cfg(target_arch = "wasm32")]
struct Shell {
    host: host::Host,
    page: Rc<RefCell<Page<'static>>>,
    dom: Dom,
    platform: platform::Browser<Report>,
    store: Store,
    history: history::web::History,
    timer: timer::web::Timer,
    title: title::web::Title,
    new_page: bool,
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    if !look::restart().install("app") {
        return;
    }
    // Replace the printed secret's address before starting anything that can send.
    let secret =
        sign_in::web::take_from_page(&sign_in::Route { path: b"/jig/v1/sign-in/link", page: None, home: b"/" });
    let window = web_sys::window().expect("window");
    let mount = window.document().expect("document").get_element_by_id("app").expect("bundle mount");
    let facts = platform::facts();
    let path = window.location().pathname().expect("path") + &window.location().search().expect("query");
    #[cfg(debug_assertions)]
    assert_ne!(path.split('?').next(), Some("/test/panic"), "the test address panics at start");
    let inbox = Inbox::new();
    let platform = platform::Browser::new(fetch::web::Fetch::new(9, Rc::clone(&inbox), Report::Fetch))
        .with_visibility(Report::Visibility);
    let store = Store::new(b"jig.", None);
    let mut host = host::Host::new(facts.seed, facts.now, facts.wall);
    #[cfg(debug_assertions)]
    if path
        .as_bytes()
        .strip_prefix(b"/test/prefixed")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/") || rest.starts_with(b"?"))
    {
        host.codec =
            jig_client_view::address::Codec { prefix: b"/test/prefixed", ..jig_client_view::address::REFERENCE };
    }
    host.start(path.as_bytes(), store.read_all(&platform), facts.offset, secret);
    let page = Rc::new(RefCell::new(Page::new(
        Look {
            names: NAMES,
            pictures: &[look::PICTURES, (OWNER, &[b"test.svg"])],
            draw: |_, _, _, _, _| false,
            components: &[],
            elements: &[],
            decorative_text: &[],
            button_labels: &[],
            wrapped_disclosure_names: &[],
        },
        &host.bounds.tree,
        b"jig",
        facts.primary,
    )));
    let dom = Dom::new(mount, &page, &inbox, Report::Act, &[]);
    let mut shell = Shell {
        host,
        page,
        dom,
        platform,
        store,
        history: history::web::History::new(Rc::clone(&inbox), Report::Place, Report::Returned),
        timer: timer::web::Timer::new(Rc::clone(&inbox), || Report::Due),
        title: title::web::Title::default(),
        new_page: false,
    };
    inbox.start(Box::new(move |inbox| shell.turn(inbox)));
    inbox.raise(Report::Start);
}
#[cfg(target_arch = "wasm32")]
impl Shell {
    fn turn(&mut self, inbox: &Inbox<Report>) {
        let (now, wall) = platform::clocks();
        self.host.clocks(now, wall);
        while let Some(report) = inbox.next() {
            let read_exchange = match &report {
                Report::Fetch(report) => adapter::read_on_exchange(report),
                Report::Start
                | Report::Due
                | Report::Visibility(_)
                | Report::Act(..)
                | Report::Carried(..)
                | Report::Place(_)
                | Report::Returned(_) => None,
            };
            let read_on =
                matches!(&report, Report::Fetch(fetch::Report::StreamOpened | fetch::Report::StreamPiece { .. }));
            match report {
                Report::Start => {}
                Report::Due => {
                    self.timer.fired();
                    self.host.due();
                }
                Report::Visibility(report) => self.host.visibility(report),
                Report::Act(node, act) => self.host.act(node, act),
                Report::Place(path) => self.host.went(&path),
                // A kept page resumes without a presentation step (jig/docs/design/protocol/browser/README.md, 9).
                Report::Returned(_path) => {}
                Report::Fetch(report) => self.host.heard(adapter::fetched(report)),
                Report::Carried(reports, stored) => self.host.carried(reports, stored),
            }
            let (asked, credentials) = self.host.requests();
            let requests = adapter::requests(asked);
            let stored = !requests.writes.is_empty() || !requests.removes.is_empty();
            let mut carried = Vec::new();
            transport::carry(requests, &mut self.store, &mut self.platform, &mut carried);
            if stored || !carried.is_empty() {
                inbox.raise(Report::Carried(carried, stored));
            }
            if let Some(exchange) = read_exchange {
                self.platform.fetch.read_on_exchange(exchange);
            }
            if read_on {
                self.platform.fetch.read_on();
            }
            if let Some((path, replace)) = self.host.show.take() {
                self.history.show(&path, replace);
                self.new_page = !replace;
            }
            for credential in credentials {
                sign_in::web::show_once(look::phrases(), credential.expose());
            }
        }
        if self.host.draws_turn() {
            let ops = self.draw();
            self.finish(Some(&ops), now);
        } else {
            self.finish(None, now);
        }
    }
    fn draw(&mut self) -> Vec<skein_ui_web::page::Op> {
        let mut patches = Queue::with_capacity(self.host.bounds.tree.patches);
        self.host.build(&mut patches);
        let patches: Vec<_> = std::iter::from_fn(|| patches.pop()).collect();
        let mut ops = Vec::new();
        self.page.borrow_mut().apply(&patches, &mut ops);
        let links = self.page.borrow().links().to_vec();
        for node in links {
            if let Some(path) = self.host.href(node) {
                self.page.borrow_mut().set_href(node, &path, &mut ops);
            }
        }
        self.dom.apply(&ops);
        ops
    }
    fn finish(&mut self, drawn: Option<&[skein_ui_web::page::Op]>, now: skein_lib::Time) {
        let window = web_sys::window().expect("window");
        let document = window.document().expect("document");
        let heading = document.query_selector("main h1").expect("heading selector");
        let words = heading.as_ref().and_then(|element| element.text_content()).unwrap_or_default();
        // Session storage survives reload, but closing the tab loses its requests.
        let closing_loses = self.store.read_all(&self.platform).iter().any(|record| record.key.len() == 16);
        self.title.set(words.as_bytes(), b"jig test", b"en", closing_loses);
        if let Some(ops) = drawn {
            if std::mem::take(&mut self.new_page) {
                window.scroll_to_with_x_and_y(0.0, 0.0);
                if !ops.iter().any(|op| matches!(op, skein_ui_web::page::Op::Focus { .. })) {
                    use wasm_bindgen::JsCast;
                    if let Some(target) = heading.or_else(|| document.query_selector("main").expect("main selector")) {
                        target.set_attribute("tabindex", "-1").expect("focus target");
                        target.unchecked_ref::<web_sys::HtmlElement>().focus().expect("focus mounted target");
                    }
                }
            }
            self.history.restore();
        }
        self.timer.set(self.host.deadline(), now);
    }
}
