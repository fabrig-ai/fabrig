//! Browser history owns paths and entry scroll (ui/web/README.md, 7).
use crate::inbox::Inbox;
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

pub struct History {
    model: Rc<RefCell<super::History>>,
    _pop: Closure<dyn FnMut(web_sys::PopStateEvent)>,
    _show: Closure<dyn FnMut(web_sys::PageTransitionEvent)>,
    _scroll: Closure<dyn FnMut(web_sys::Event)>,
}
fn position(window: &web_sys::Window) -> (f64, f64) {
    (window.scroll_x().expect("scroll x"), window.scroll_y().expect("scroll y"))
}
fn state((x, y): (f64, f64)) -> js_sys::Array {
    js_sys::Array::of2(&JsValue::from_f64(x), &JsValue::from_f64(y))
}
fn save(window: &web_sys::Window, scroll: (f64, f64)) {
    window.history().expect("history").replace_state_with_url(&state(scroll), "", None).expect("same origin entry");
}
impl History {
    #[must_use]
    pub fn new<R: 'static>(inbox: Rc<Inbox<R>>, wrap: fn(Box<[u8]>) -> R, returned: fn(Box<[u8]>) -> R) -> Self {
        let window = web_sys::window().expect("window");
        window
            .history()
            .expect("history")
            .set_scroll_restoration(web_sys::ScrollRestoration::Manual)
            .expect("manual scroll");
        save(&window, position(&window));
        let model = Rc::new(RefCell::new(super::History::default()));
        let target = Rc::clone(&model);
        let pop_inbox = Rc::clone(&inbox);
        let pop = Closure::new(move |event: web_sys::PopStateEvent| {
            let window = web_sys::window().expect("window");
            let state = js_sys::Array::from(&event.state());
            let scroll = (state.get(0).as_f64().unwrap_or(0.0), state.get(1).as_f64().unwrap_or(0.0));
            let location = window.location();
            let path = location.pathname().expect("path") + &location.search().expect("query");
            let path = target.borrow_mut().gone_to(path.as_bytes(), scroll);
            pop_inbox.raise(wrap(path));
        });
        window.add_event_listener_with_callback("popstate", pop.as_ref().unchecked_ref()).expect("popstate listener");
        let target = Rc::clone(&model);
        let show = Closure::new(move |event: web_sys::PageTransitionEvent| {
            let window = web_sys::window().expect("window");
            let location = window.location();
            let path = location.pathname().expect("path") + &location.search().expect("query");
            let path = target.borrow_mut().shown(path.as_bytes(), event.persisted());
            if let Some(path) = path {
                inbox.raise(returned(path));
            }
        });
        window.add_event_listener_with_callback("pageshow", show.as_ref().unchecked_ref()).expect("pageshow listener");
        let target = Rc::clone(&model);
        let scroll = Closure::new(move |_: web_sys::Event| {
            let window = web_sys::window().expect("window");
            if let Some(scroll) = target.borrow().checkpoint(position(&window)) {
                save(&window, scroll);
            }
        });
        window.add_event_listener_with_callback("scroll", scroll.as_ref().unchecked_ref()).expect("scroll listener");
        Self { model, _pop: pop, _show: show, _scroll: scroll }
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
        let visible = position(&window);
        let leaving = self.model.borrow_mut().writing(replace, visible);
        let history = window.history().expect("history");
        let path = String::from_utf8_lossy(path);
        let kept = if keep { Some(self.model.borrow_mut().keep(visible)) } else { None };
        if replace {
            let state = state(kept.unwrap_or(leaving));
            history.replace_state_with_url(&state, "", Some(&path)).expect("same origin path");
        } else {
            save(&window, leaving);
            let state = state(kept.unwrap_or((0.0, 0.0)));
            history.push_state_with_url(&state, "", Some(&path)).expect("same origin path");
        }
    }
    /// Keep a traversal's visible scroll instead of restoring the now active entry.
    pub fn keep(&self) {
        let window = web_sys::window().expect("window");
        let scroll = self.model.borrow_mut().keep(position(&window));
        save(&window, scroll);
    }

    pub fn restore(&self) {
        let _restored = self.restore_when(true);
    }

    /// Restore the active entry once its page can lay out the saved coordinates.
    /// Returns whether history, rather than the application, placed the viewport.
    #[must_use]
    pub fn restore_when(&self, ready: bool) -> bool {
        let scroll = self.model.borrow_mut().take_scroll(ready);
        let Some((x, y)) = scroll else { return false };
        web_sys::window().expect("window").scroll_to_with_x_and_y(x, y);
        true
    }
}
