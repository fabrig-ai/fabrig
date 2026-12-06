//! The Tasks scrollport, sampled on either side of keyed DOM replay.
use super::{Anchor, Band, Motion, Placement, Scrollport, surviving_turn_delta};
use crate::host::Viewport;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Document, Element, Event, HtmlElement, Window};

pub(crate) const PORT: &str = "main.temper-tasks-detail .temper-tasks-transcript-scroll";
const LATEST: &str = ".temper-tasks-transcript-box[data-latest] > .temper-tasks-transcript-latest";
const TAIL: &str = ".temper-tasks-transcript-tail";
const SIZE: &str = "--temper-tasks-scroll-top";
// Raw turns and compact text and run slots are all keyed scroll anchors.
const ENTRY: &str = ".temper-tasks-turn, .temper-turn";

pub(crate) struct Patched {
    pub viewport: Viewport,
    pub ready: bool,
    pub reset: bool,
    pub correction: Correction,
}

pub(crate) enum Correction {
    None,
    Tail,
    Hold { port: Element, top: i32, anchors: Box<[(Element, Anchor)]>, unseen: bool },
}

impl Correction {
    pub fn sample(document: &Document, motion: Motion, in_place: bool) -> Self {
        if motion == Motion::None && !in_place {
            return Self::None;
        }
        let port = region(document);
        // A mode change keeps the entry's offset, even when it was at the tail.
        let check_tail = motion == Motion::FollowTail || (motion == Motion::MaintainTail && !in_place);
        let before = if check_tail { port.as_ref().map(position) } else { None };
        match motion.placement(before) {
            Placement::Tail => Self::Tail,
            Placement::Keep if in_place => {
                let Some(port) = port else { return Self::None };
                Self::Hold { top: port.scroll_top(), port, anchors: Box::default(), unseen: false }
            }
            Placement::Keep => Self::None,
            Placement::Anchor { unseen } => {
                let Some(port) = port else { return Self::None };
                let origin = port.get_bounding_client_rect().top();
                let band = Band { top: 0.0, bottom: f64::from(port.client_height()) };
                let turns = port.query_selector_all(ENTRY).expect("Tasks transcript entry selector");
                // The transcript window bounds these candidates. A keyed node that survives
                // replay is still the same element, even if its neighbors were dropped.
                let anchors = (0..turns.length()).filter_map(|at| {
                    let turn: Element = turns.item(at)?.dyn_into().ok()?;
                    let anchor = band.turn_anchor(span(&turn, origin))?;
                    Some((turn, anchor))
                });
                Self::Hold { top: port.scroll_top(), port, anchors: anchors.collect(), unseen }
            }
        }
    }

    pub fn apply(self, port: &Element) -> bool {
        match self {
            Self::None => false,
            Self::Tail => {
                end(port);
                false
            }
            Self::Hold { port: before, top, anchors, unseen } => {
                if *port != before {
                    return false;
                }
                let origin = port.get_bounding_client_rect().top();
                let delta = surviving_turn_delta(
                    anchors
                        .iter()
                        .map(|(turn, anchor)| (*anchor, port.contains(Some(turn)).then(|| span(turn, origin)))),
                );
                let top = delta.map_or(f64::from(top), |delta| f64::from(port.scroll_top()) + delta);
                port.scroll_to_with_x_and_y(0.0, top);
                unseen
            }
        }
    }
}

pub(crate) fn region(document: &Document) -> Option<Element> {
    document.query_selector(PORT).expect("Tasks scrollport selector")
}

pub(crate) fn prepare(window: &Window, port: &Element, ready: bool, reset: bool) {
    if !port.has_attribute("tabindex") {
        port.set_attribute("tabindex", "0").expect("focusable transcript");
    }
    let style = port.unchecked_ref::<HtmlElement>().style();
    if ready && (reset || style.get_property_value(SIZE).expect("transcript sizing property").is_empty()) {
        size(window, port);
    }
}

fn size(window: &Window, port: &Element) {
    // Measure against the first screen at document top, even during a traversal.
    // Assign the numeric CSSOM property, not an inline style string under CSP.
    let top = port.get_bounding_client_rect().top() + window.scroll_y().expect("document scroll y");
    port.unchecked_ref::<HtmlElement>().style().set_property(SIZE, &format!("{top}px")).expect("Tasks scrollport size");
}

fn span(element: &Element, origin: f64) -> Band {
    let rect = element.get_bounding_client_rect();
    Band { top: rect.top() - origin, bottom: rect.bottom() - origin }
}

fn position(port: &Element) -> Scrollport {
    Scrollport {
        top: port.scroll_top(),
        height: port.scroll_height(),
        viewport: port.client_height(),
        live_tail: port.query_selector(TAIL).expect("Tasks tail selector").is_some(),
    }
}

fn end(port: &Element) {
    port.set_scroll_top(position(port).end());
}

pub(crate) fn sync(port: &Element, reset: bool, unseen: bool) {
    let position = position(port);
    let box_node = port.parent_element().expect("Tasks scrollport box");
    let latest = position.latest(unseen || (!reset && box_node.has_attribute("data-latest")));
    box_node.toggle_attribute_with_force("data-latest", latest).expect("Latest visibility");
    port.toggle_attribute_with_force("data-scrolled", position.top > 0).expect("Tasks top fade");
}

type Listener = Closure<dyn FnMut(Event)>;

/// The two controls local to this scrollport: its native scrolling and the Latest press.
pub(crate) struct Chrome {
    window: Window,
    scroll: Listener,
    click: Listener,
    resize: Listener,
}

impl Chrome {
    pub fn new(window: Window) -> Self {
        let document = window.document().expect("document");
        let scroll = Closure::new(move |event: Event| {
            if let Some(port) = target(&event)
                && port.matches(PORT).expect("Tasks scrollport selector")
            {
                sync(&port, false, false);
            }
        });
        let page = document.clone();
        let click = Closure::new(move |event: Event| {
            let Some(chip) = target(&event).and_then(|element| element.closest(LATEST).expect("Latest chip selector"))
            else {
                return;
            };
            let Some(port) = region(&page) else { return };
            if port.parent_element() != chip.parent_element() {
                return;
            }
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            port.unchecked_ref::<HtmlElement>().focus_with_options(&options).expect("focus Tasks scrollport");
            end(&port);
            sync(&port, false, false);
        });
        let view = window.clone();
        let resize = Closure::new(move |_: Event| {
            if let Some(port) = region(&document) {
                size(&view, &port);
                sync(&port, false, false);
            }
        });
        let chrome = Self { window, scroll, click, resize };
        for (kind, listener) in chrome.listeners() {
            chrome
                .window
                .add_event_listener_with_callback_and_bool(kind, listener.as_ref().unchecked_ref(), true)
                .expect("Tasks scrollport listener");
        }
        chrome
    }

    fn listeners(&self) -> [(&'static str, &Listener); 3] {
        [("scroll", &self.scroll), ("click", &self.click), ("resize", &self.resize)]
    }
}

impl Drop for Chrome {
    fn drop(&mut self) {
        for (kind, listener) in self.listeners() {
            self.window
                .remove_event_listener_with_callback_and_bool(kind, listener.as_ref().unchecked_ref(), true)
                .expect("remove Tasks scrollport listener");
        }
    }
}

fn target(event: &Event) -> Option<Element> {
    event.target()?.dyn_into().ok()
}
