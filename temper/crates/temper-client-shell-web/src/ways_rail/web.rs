//! The scoped browser lifecycle. Nothing in the rail reports a client act.
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{
    Document, Element, Event, EventTarget, IntersectionObserver, IntersectionObserverEntry, MediaQueryList,
    MutationObserver, MutationObserverInit, Window,
};

use super::replay::Clock;
mod card;
mod paint;

const RAIL: &str = ".temper-way-rail";
const FIGURE: &str = ".temper-way-rail-figure";
const STOP: &str = ".temper-way-rail-stop";
const HIT: &str = ".temper-way-rail-hit";

#[derive(Default)]
pub(crate) struct Rail {
    live: Vec<Live>,
}

impl Rail {
    pub(crate) fn sync(&mut self, document: &Document) {
        let rails = document.query_selector_all(RAIL).expect("rail selector");
        let mut previous = std::mem::take(&mut self.live);
        for at in 0..rails.length() {
            let rail: Element = rails.item(at).expect("selected rail").unchecked_into();
            if let Some(at) = previous.iter().position(|live| live.rail.is_same_node(Some(&rail))) {
                let live = previous.swap_remove(at);
                live.state.borrow_mut().refresh();
                self.live.push(live);
            } else if let Some(live) = Live::new(rail) {
                self.live.push(live);
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        self.live.clear();
    }
}

struct Live {
    rail: Element,
    state: Rc<RefCell<State>>,
    children: MutationObserver,
    _children_cb: Closure<dyn FnMut()>,
    _intersection_cb: Closure<dyn FnMut(js_sys::Array)>,
    listeners: Vec<Listener>,
}

struct State {
    window: Window,
    document: Document,
    rail: Element,
    figure: Option<Element>,
    svg: Option<Element>,
    paint: Option<paint::Paint>,
    cards: Option<card::Cards>,
    motion: Option<Motion>,
}

struct Motion {
    visible: bool,
    intersection: IntersectionObserver,
    preference: MediaQueryList,
    request: Option<i32>,
    frame: Closure<dyn FnMut(f64)>,
    clock: Clock,
}

impl Live {
    fn new(rail: Element) -> Option<Self> {
        let document = rail.owner_document()?;
        let window = document.default_view()?;
        let state = Rc::new(RefCell::new(State {
            window,
            document: document.clone(),
            rail: rail.clone(),
            figure: None,
            svg: None,
            cards: None,
            paint: None,
            motion: None,
        }));
        let weak = Rc::downgrade(&state);
        let children_cb = Closure::<dyn FnMut()>::new(move || {
            if let Some(state) = weak.upgrade() {
                state.borrow_mut().refresh();
            }
        });
        let children = MutationObserver::new(children_cb.as_ref().unchecked_ref()).ok()?;
        let options = MutationObserverInit::new();
        options.set_child_list(true);
        options.set_subtree(true);
        children.observe_with_options(&rail, &options).ok()?;

        let weak = Rc::downgrade(&state);
        let intersection_cb = Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
            if let Some(state) = weak.upgrade() {
                state.borrow_mut().intersection(&entries);
            }
        });
        let motion = Motion::new(&state, &intersection_cb);
        state.borrow_mut().motion = motion;
        let listeners = Self::listen(&state, &document);
        state.borrow_mut().refresh();
        Some(Self { rail, state, children, _children_cb: children_cb, _intersection_cb: intersection_cb, listeners })
    }

    fn listen(state: &Rc<RefCell<State>>, document: &Document) -> Vec<Listener> {
        let mut listeners = Vec::new();
        let weak = Rc::downgrade(state);
        for (target, events) in [
            (
                document.clone().into(),
                &[
                    "pointerover",
                    "pointerout",
                    "pointerdown",
                    "click",
                    "focusin",
                    "focusout",
                    "scroll",
                    "keydown",
                    "visibilitychange",
                ][..],
            ),
            (state.borrow().window.clone().into(), &["resize"][..]),
        ] {
            for &kind in events {
                listeners.push(Listener::new(&target, kind, &weak));
            }
        }
        if let Some(motion) = &state.borrow().motion {
            listeners.push(Listener::new(motion.preference.as_ref(), "change", &weak));
        }
        listeners
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.children.disconnect();
        self.listeners.clear();
        self.state.borrow_mut().unmount();
    }
}

impl State {
    fn refresh(&mut self) {
        let figure = select(&self.rail, FIGURE);
        let svg = figure.as_ref().and_then(Element::first_element_child).filter(|child| child.local_name() == "svg");
        if same(self.svg.as_ref(), svg.as_ref()) && same(self.figure.as_ref(), figure.as_ref()) {
            if let Some(cards) = &mut self.cards {
                cards.refresh(&self.document);
            }
            return;
        }
        self.unmount();
        self.figure = figure;
        self.svg = svg;
        if let (Some(figure), Some(svg)) = (&self.figure, &self.svg) {
            self.cards = card::Cards::new(&self.document, figure, svg);
            if let Some(motion) = &self.motion {
                // A phone can show the stop list while hiding the SVG.
                motion.intersection.observe(svg);
            }
        }
    }

    fn unmount(&mut self) {
        if let Some(motion) = &mut self.motion {
            motion.pause(&self.window);
            motion.intersection.disconnect();
            motion.visible = false;
            motion.clock = Clock::default();
        }
        self.cards = None;
        self.paint = None;
    }

    fn intersection(&mut self, entries: &js_sys::Array) {
        let Some(motion) = &mut self.motion else { return };
        for entry in entries.iter() {
            let entry = entry.unchecked_into::<IntersectionObserverEntry>();
            if same(self.svg.as_ref(), Some(&entry.target())) {
                motion.visible = entry.is_intersecting() && entry.intersection_ratio() > 0.0;
            }
        }
        self.schedule();
    }

    fn event(&mut self, event: &Event) {
        if let Some(cards) = &mut self.cards {
            cards.event(&self.document, event);
        }
        if matches!(event.type_().as_str(), "resize" | "visibilitychange" | "change") {
            self.schedule();
        }
    }

    fn schedule(&mut self) {
        let Some(motion) = &mut self.motion else { return };
        if !motion.visible || self.document.hidden() || motion.preference.matches() {
            motion.pause(&self.window);
            if let Some(paint) = &mut self.paint {
                paint.reset();
            }
            return;
        }
        if self.paint.is_none() {
            self.paint = self.svg.as_ref().and_then(|svg| paint::Paint::new(&self.document, svg));
        }
        if self.paint.is_some() && motion.request.is_none() {
            motion.request = self.window.request_animation_frame(motion.frame.as_ref().unchecked_ref()).ok();
        }
    }

    fn frame(&mut self, now: f64) {
        let Some(motion) = &mut self.motion else { return };
        motion.request = None;
        if motion.visible
            && !self.document.hidden()
            && !motion.preference.matches()
            && let Some(paint) = &mut self.paint
        {
            paint.frame(motion.clock.tick(now));
        }
        self.schedule();
    }
}

impl Motion {
    fn new(state: &Rc<RefCell<State>>, intersection_cb: &Closure<dyn FnMut(js_sys::Array)>) -> Option<Self> {
        let window = &state.borrow().window;
        let preference = window.match_media("(prefers-reduced-motion: reduce)").ok()??;
        let intersection = IntersectionObserver::new(intersection_cb.as_ref().unchecked_ref()).ok()?;
        let weak = Rc::downgrade(state);
        let frame = Closure::<dyn FnMut(f64)>::new(move |now| {
            if let Some(state) = weak.upgrade() {
                state.borrow_mut().frame(now);
            }
        });
        Some(Self { visible: false, intersection, preference, request: None, frame, clock: Clock::default() })
    }

    fn pause(&mut self, window: &Window) {
        if let Some(request) = self.request.take() {
            window.cancel_animation_frame(request).expect("cancel rail frame");
        }
        self.clock.pause();
    }
}

struct Listener {
    target: EventTarget,
    kind: &'static str,
    callback: Closure<dyn FnMut(Event)>,
}

impl Listener {
    fn new(target: &EventTarget, kind: &'static str, state: &Weak<RefCell<State>>) -> Self {
        let weak = state.clone();
        let callback = Closure::<dyn FnMut(Event)>::new(move |event| {
            // Showing or hiding a native popover can synchronously move
            // focus; the triggering event still owns the card update.
            if let Some(state) = weak.upgrade()
                && let Ok(mut state) = state.try_borrow_mut()
            {
                state.event(&event);
            }
        });
        target
            .add_event_listener_with_callback_and_bool(kind, callback.as_ref().unchecked_ref(), true)
            .expect("listen to rail");
        Self { target: target.clone(), kind, callback }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.target
            .remove_event_listener_with_callback_and_bool(self.kind, self.callback.as_ref().unchecked_ref(), true)
            .expect("remove rail listener");
    }
}

fn select(parent: &Element, selector: &str) -> Option<Element> {
    parent.query_selector(selector).expect("rail selector")
}

fn all(parent: &Element, selector: &str) -> impl Iterator<Item = Element> + use<> {
    let list = parent.query_selector_all(selector).expect("rail selector");
    (0..list.length()).map(move |index| list.item(index).expect("selected rail node").unchecked_into())
}

fn same(left: Option<&Element>, right: Option<&Element>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => left.is_same_node(Some(right)),
        (None, None) => true,
        (None, Some(_)) | (Some(_), None) => false,
    }
}

fn flag(element: &Element, attr: &str, on: bool) {
    if on != element.has_attribute(attr) {
        if on {
            element.set_attribute(attr, "").expect("set rail flag");
        } else {
            element.remove_attribute(attr).expect("clear rail flag");
        }
    }
}
