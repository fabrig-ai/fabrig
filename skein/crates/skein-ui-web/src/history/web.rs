//! Browser history owns paths and entry scroll (ui/web/README.md, 7).
use super::Position;
use crate::inbox::Inbox;
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Element, Window};

pub struct History {
    model: Rc<RefCell<super::History>>,
    scrollport: Option<&'static str>,
    mount: &'static str,
    _pop: Closure<dyn FnMut(web_sys::PopStateEvent)>,
    _show: Closure<dyn FnMut(web_sys::PageTransitionEvent)>,
    _scroll: Closure<dyn FnMut(web_sys::Event)>,
}

fn scrollport(window: &Window, selector: Option<&str>) -> Option<Element> {
    window.document().expect("document").query_selector(selector?).expect("scrollport selector")
}

fn position(window: &Window, selector: Option<&str>) -> Position {
    Position {
        page: (window.scroll_x().expect("scroll x"), window.scroll_y().expect("scroll y")),
        scrollport: scrollport(window, selector).map(|port| f64::from(port.scroll_top())),
    }
}

fn state(scroll: Position) -> js_sys::Array {
    let (x, y) = scroll.page;
    let state = js_sys::Array::of2(&JsValue::from_f64(x), &JsValue::from_f64(y));
    if let Some(top) = scroll.scrollport {
        state.push(&JsValue::from_f64(top));
    }
    state
}

fn saved(value: &JsValue, selector: Option<&str>) -> Position {
    if !js_sys::Array::is_array(value) {
        return Position::default();
    }
    let state: &js_sys::Array = value.unchecked_ref();
    Position {
        page: (state.get(0).as_f64().unwrap_or(0.0), state.get(1).as_f64().unwrap_or(0.0)),
        scrollport: selector.and_then(|_| state.get(2).as_f64()),
    }
}

fn save(window: &Window, scroll: Position) {
    window.history().expect("history").replace_state_with_url(&state(scroll), "", None).expect("same origin entry");
}

fn address(window: &Window, mount: &str) -> String {
    let location = window.location();
    let path = location.pathname().expect("path");
    let logical = if !mount.is_empty() && path == mount {
        "/"
    } else {
        path.strip_prefix(mount).filter(|tail| tail.starts_with('/')).unwrap_or(&path)
    };
    logical.to_owned() + &location.search().expect("query")
}

impl History {
    #[must_use]
    pub fn new<R: 'static>(inbox: Rc<Inbox<R>>, wrap: fn(Box<[u8]>) -> R, returned: fn(Box<[u8]>) -> R) -> Self {
        Self::listen(inbox, wrap, returned, None, "")
    }

    /// Also checkpoint the first matching scrollport in the active entry, when present.
    #[must_use]
    pub fn with_scrollport<R: 'static>(
        inbox: Rc<Inbox<R>>,
        wrap: fn(Box<[u8]>) -> R,
        returned: fn(Box<[u8]>) -> R,
        selector: &'static str,
    ) -> Self {
        Self::listen(inbox, wrap, returned, Some(selector), "")
    }

    /// Display paths beneath a static host's mount while reporting logical paths.
    #[must_use]
    pub fn with_scrollport_at_mount<R: 'static>(
        inbox: Rc<Inbox<R>>,
        wrap: fn(Box<[u8]>) -> R,
        returned: fn(Box<[u8]>) -> R,
        selector: &'static str,
        mount: &'static str,
    ) -> Self {
        Self::listen(inbox, wrap, returned, Some(selector), mount)
    }

    fn listen<R: 'static>(
        inbox: Rc<Inbox<R>>,
        wrap: fn(Box<[u8]>) -> R,
        returned: fn(Box<[u8]>) -> R,
        selector: Option<&'static str>,
        mount: &'static str,
    ) -> Self {
        let window = web_sys::window().expect("window");
        window
            .history()
            .expect("history")
            .set_scroll_restoration(web_sys::ScrollRestoration::Manual)
            .expect("manual scroll");
        save(&window, position(&window, selector));
        let model = Rc::new(RefCell::new(super::History::default()));
        let target = Rc::clone(&model);
        let pop_inbox = Rc::clone(&inbox);
        let pop = Closure::new(move |event: web_sys::PopStateEvent| {
            let window = web_sys::window().expect("window");
            let scroll = saved(&event.state(), selector);
            let path = address(&window, mount);
            let path = target.borrow_mut().gone_to(path.as_bytes(), scroll);
            pop_inbox.raise(wrap(path));
        });
        window.add_event_listener_with_callback("popstate", pop.as_ref().unchecked_ref()).expect("popstate listener");
        let target = Rc::clone(&model);
        let show = Closure::new(move |event: web_sys::PageTransitionEvent| {
            if !event.persisted() {
                return;
            }
            let window = web_sys::window().expect("window");
            let path = address(&window, mount);
            let resume = selector.and_then(|_| {
                let state = window.history().expect("history").state().expect("entry state");
                let scroll = saved(&state, selector);
                scroll.scrollport.map(|_| scroll)
            });
            let path = target.borrow_mut().shown(path.as_bytes(), true, resume);
            if let Some(path) = path {
                inbox.raise(returned(path));
            }
        });
        window.add_event_listener_with_callback("pageshow", show.as_ref().unchecked_ref()).expect("pageshow listener");
        let target = Rc::clone(&model);
        let scroll = Closure::new(move |event: web_sys::Event| {
            let window = web_sys::window().expect("window");
            if let Some(element) = event.target().and_then(|target| target.dyn_into::<Element>().ok())
                && scrollport(&window, selector).as_ref() != Some(&element)
            {
                return;
            }
            if let Some(scroll) = target.borrow().checkpoint(position(&window, selector)) {
                save(&window, scroll);
            }
        });
        // Element scroll doesn't bubble; don't listen to other scrollports in the page.
        window
            .add_event_listener_with_callback_and_bool("scroll", scroll.as_ref().unchecked_ref(), selector.is_some())
            .expect("scroll listener");
        Self { model, scrollport: selector, mount, _pop: pop, _show: show, _scroll: scroll }
    }

    pub fn show(&self, path: &[u8], replace: bool) {
        self.write(path, replace, false);
    }

    /// Show an address in place, recording the visible scroll in the destination.
    pub fn show_kept(&self, path: &[u8], replace: bool) {
        self.write(path, replace, true);
    }

    fn write(&self, path: &[u8], replace: bool, keep: bool) {
        let window = web_sys::window().expect("window");
        let visible = position(&window, self.scrollport);
        let leaving = self.model.borrow_mut().writing(replace, visible);
        let history = window.history().expect("history");
        let path = String::from_utf8_lossy(path);
        let path = if self.mount.is_empty() { path } else { format!("{}{path}", self.mount).into() };
        let kept = if keep { Some(self.model.borrow_mut().keep(visible)) } else { None };
        if replace {
            let state = state(kept.unwrap_or(leaving));
            history.replace_state_with_url(&state, "", Some(&path)).expect("same origin path");
        } else {
            save(&window, leaving);
            let state = state(kept.unwrap_or_default());
            history.push_state_with_url(&state, "", Some(&path)).expect("same origin path");
        }
    }

    /// Keep a traversal's visible scroll instead of restoring the now active entry.
    pub fn keep(&self) {
        let window = web_sys::window().expect("window");
        let scroll = self.model.borrow_mut().keep(position(&window, self.scrollport));
        save(&window, scroll);
    }

    pub fn restore(&self) {
        let _restored = self.restore_when(true);
    }

    /// Restore the active entry once its page can lay out the saved coordinates.
    /// Returns whether history, rather than the application, placed the viewport.
    #[must_use]
    pub fn restore_when(&self, ready: bool) -> bool {
        let Some(scroll) = self.model.borrow_mut().take_scroll(ready) else { return false };
        let window = web_sys::window().expect("window");
        let (x, y) = scroll.page;
        window.scroll_to_with_x_and_y(x, y);
        if let Some(port) = scrollport(&window, self.scrollport) {
            port.scroll_to_with_x_and_y(0.0, scroll.scrollport.unwrap_or_default());
        }
        true
    }
}
