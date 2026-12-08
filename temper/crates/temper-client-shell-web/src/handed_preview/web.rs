//! The standalone reader owns only its document, exchange and retry timeout (handed-preview.md, 1–2).
use super::{Mount, Next, Preview, clear};
use skein_ui_web::{fetch, inbox::Inbox, platform, timer};
use std::rc::Rc;
use temper_client_view::sign_in::Ways;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Document, Element, PageTransitionEvent};

enum Input {
    Enter,
    Leave,
    Fetched(fetch::Report),
    Due,
}

struct Shell {
    reader: Preview,
    page: Page,
    ways: Ways,
    fetch: fetch::web::Fetch<Input>,
    timer: timer::web::Timer,
}

pub(crate) fn start(task: u64, number: u64) {
    let window = web_sys::window().expect("window");
    let document = window.document().expect("document");
    let origin = window.location().origin().expect("origin");
    let ways = document
        .query_selector("meta[name=\"temper-sign-in\"]")
        .expect("sign-in selector")
        .and_then(|meta| meta.get_attribute("content"))
        .map_or(Ways::NONE, |content| Ways::parse(&content, origin.as_bytes()));
    let mount = document.get_element_by_id("app").expect("bundle mount");
    let inbox = Inbox::new();
    let leaving = Rc::clone(&inbox);
    let hide = Closure::<dyn Fn()>::new(move || leaving.raise(Input::Leave));
    window.add_event_listener_with_callback("pagehide", hide.as_ref().unchecked_ref()).expect("departure listener");
    hide.forget();
    let returning = Rc::clone(&inbox);
    let show = Closure::<dyn Fn(PageTransitionEvent)>::new(move |event: PageTransitionEvent| {
        if event.persisted() {
            returning.raise(Input::Enter);
        }
    });
    window.add_event_listener_with_callback("pageshow", show.as_ref().unchecked_ref()).expect("restoration listener");
    show.forget();
    let mut shell = Shell {
        reader: Preview::new(task, number),
        page: Page { mount, document },
        ways,
        fetch: fetch::web::Fetch::new(1, Rc::clone(&inbox), Input::Fetched),
        timer: timer::web::Timer::new(Rc::clone(&inbox), || Input::Due),
    };
    inbox.start(Box::new(move |inbox| shell.turn(inbox)));
    inbox.raise(Input::Enter);
}

impl Shell {
    fn turn(&mut self, inbox: &Inbox<Input>) {
        let now = platform::clocks().0;
        while let Some(input) = inbox.next() {
            let next = match input {
                Input::Enter => {
                    self.page.notice("Opening preview…", None);
                    self.reader.enter()
                }
                Input::Leave => self.reader.leave(),
                Input::Fetched(report) => self.reader.heard(now, report),
                Input::Due => {
                    self.timer.fired();
                    self.reader.fire(now)
                }
            };
            match next {
                Next::None => {}
                Next::Fetch(exchange) => self.fetch.exchange(&exchange),
                Next::Clear { abandon } => {
                    clear(&mut self.page);
                    if let Some(id) = abandon {
                        self.fetch.abandon(id);
                    }
                }
                Next::SignedOut => self.page.signed_out(self.reader.google(&self.ways).as_deref()),
                Next::Refused(why) => {
                    self.page.notice("Preview unavailable", Some(why.words()));
                }
                Next::Show(frame) => frame.mount(&mut self.page),
            }
        }
        self.timer.set(self.reader.deadline(), now);
    }
}

struct Page {
    mount: Element,
    document: Document,
}

impl Page {
    fn notice(&mut self, heading: &str, body: Option<&str>) -> Element {
        clear(self);
        let main = self.document.create_element("main").expect("main");
        main.set_class_name("temper-handed-notice");
        self.text(&main, "h1", heading);
        if let Some(body) = body {
            self.text(&main, "p", body);
        }
        self.mount.append_child(&main).expect("append preview notice");
        main
    }

    fn signed_out(&mut self, google: Option<&str>) {
        if let Some(href) = google {
            let main = self.notice("Sign in", None);
            let link = self.text(&main, "a", "Continue with Google");
            link.set_attribute("href", href).expect("return to the preview after sign-in");
        } else {
            self.notice(
                "Signed out",
                Some("To sign in, open a sign-in link temper printed in another tab, then reload this preview."),
            );
        }
    }

    fn text(&self, parent: &Element, tag: &str, words: &str) -> Element {
        let element = self.document.create_element(tag).expect("notice element");
        element.set_text_content(Some(words));
        parent.append_child(&element).expect("append notice text");
        element
    }
}

impl Mount for Page {
    type Frame = Element;

    fn clear(&mut self) {
        self.mount.set_text_content(None);
    }

    fn detached_iframe(&mut self) -> Element {
        self.document.create_element("iframe").expect("preview iframe")
    }

    fn attribute(&mut self, frame: &mut Element, name: &str, value: &str) {
        frame.set_attribute(name, value).expect("preview frame attribute");
    }

    fn attach(&mut self, frame: Element) {
        self.mount.append_child(&frame).expect("append sandboxed preview");
    }

    fn title_text(&mut self, title: &str) {
        self.document.set_title(title);
    }
}
