//! A stop's native disclosure supplies the readable fallback and the floating
//! card. The SVG hit areas are local only; they never report a drawing act.
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, Event, FocusEvent, HtmlElement, KeyboardEvent, PointerEvent};

use super::{HIT, STOP, all, flag, same, select};

const DETAILS: &str = "details.temper-way-rail-disclosure";
const CARD: &str = ".temper-way-rail-card";
const LOCAL: &str = "data-rail-local";
const FOCUS: &str = "data-rail-focus";
const OPEN: &str = "data-rail-open";
const MARGIN: f64 = 8.0;

pub(super) struct Cards {
    figure: Element,
    stops: Vec<Stop>,
    focus: Option<usize>,
    open: Option<Open>,
}

struct Stop {
    painted: Element,
    hit: Element,
    details: Element,
    summary: Element,
    card: HtmlElement,
}

#[derive(Clone, Copy)]
struct Open {
    stop: usize,
    hover: bool,
}

impl Cards {
    pub(super) fn new(document: &Document, figure: &Element, svg: &Element) -> Option<Self> {
        // The native details are still available if the browser cannot float
        // a popover above the visually clipped fallback list.
        if figure.matches(":popover-open").is_err() {
            return None;
        }
        let details: Vec<_> = all(figure, DETAILS).collect();
        let painted: Vec<_> = all(svg, STOP).filter_map(|stop| Some((select(&stop, HIT)?, stop))).collect();
        if details.len() != painted.len() {
            return None;
        }
        let mut stops = Vec::with_capacity(details.len());
        for (details, (hit, painted)) in details.into_iter().zip(painted) {
            let summary = details.first_element_child().filter(|e| e.local_name() == "summary")?;
            let card = select(&details, CARD)?.dyn_into().ok()?;
            stops.push(Stop { painted, hit, details, summary, card });
        }
        let mut cards = Self { figure: figure.clone(), stops, focus: None, open: None };
        cards.refresh(document);
        Some(cards)
    }

    pub(super) fn refresh(&mut self, document: &Document) {
        flag(&self.figure, LOCAL, true);
        self.focus(document.active_element().as_ref());
        if let Some(open) = self.open
            && !self.stops[open.stop].card.matches(":popover-open").unwrap_or(false)
        {
            self.hide();
        }
    }

    pub(super) fn event(&mut self, document: &Document, event: &Event) {
        let target = event.target().and_then(|target| target.dyn_into::<Element>().ok());
        let target = target.as_ref();
        match event.type_().as_str() {
            "focusin" | "focusout" => self.focus_event(document, event, target),
            "pointerover" | "pointerout" => self.hover_event(document, event, target),
            "click" => self.click(document, event, target),
            "pointerdown" if self.open.is_some_and(|open| !self.stops[open.stop].contains(target)) => self.hide(),
            "keydown" if self.open.is_some() && escape(event) => {
                self.hide();
                event.prevent_default();
            }
            "scroll"
                if self.open.is_some_and(|open| !self.stops[open.stop].card.contains(target.map(Element::as_ref))) =>
            {
                self.hide();
            }
            "resize" => self.hide(),
            "visibilitychange" if document.hidden() => self.hide(),
            _ => {}
        }
    }

    fn focus(&mut self, target: Option<&Element>) {
        let next = self.summary(target);
        if next == self.focus {
            return;
        }
        if let Some(old) = self.focus.take() {
            flag(&self.stops[old].painted, FOCUS, false);
        }
        if let Some(next) = next {
            flag(&self.stops[next].painted, FOCUS, true);
        }
        self.focus = next;
    }

    fn focus_event(&mut self, document: &Document, event: &Event, target: Option<&Element>) {
        if event.type_() == "focusin" {
            self.focus(target);
            if let Some(stop) = self.focus {
                self.show(document, stop, false);
            }
        } else if let Some(stop) = self.summary(target) {
            let related = event
                .dyn_ref::<FocusEvent>()
                .and_then(FocusEvent::related_target)
                .and_then(|target| target.dyn_into::<Element>().ok());
            self.focus(related.as_ref());
            if self
                .open
                .is_some_and(|open| open.stop == stop && !open.hover && !self.stops[stop].contains(related.as_ref()))
            {
                self.hide();
            }
        }
    }

    fn hover_event(&mut self, document: &Document, event: &Event, target: Option<&Element>) {
        let Some(pointer) = event.dyn_ref::<PointerEvent>() else { return };
        if pointer.pointer_type() == "touch" {
            return;
        }
        if event.type_() == "pointerover" {
            if let Some(stop) = self.painted(target) {
                self.show(document, stop, self.focus != Some(stop));
            }
        } else if let Some(open) = self.open
            && open.hover
            && self.stops[open.stop].contains(target)
        {
            let next = pointer.related_target().and_then(|target| target.dyn_into::<Element>().ok());
            if !self.stops[open.stop].contains(next.as_ref()) {
                self.hide();
                if let Some(focus) = self.focus {
                    self.show(document, focus, false);
                }
            }
        }
    }

    fn click(&mut self, document: &Document, event: &Event, target: Option<&Element>) {
        if let Some(stop) = self.summary(target) {
            // Native summary generates click for Enter/Space too. Do not
            // consume catalogue navigation keys or install project acts.
            if self.show(document, stop, false) {
                event.prevent_default();
            }
        } else if let Some(stop) = self.painted(target) {
            let hover = event.dyn_ref::<PointerEvent>().is_some_and(|p| p.pointer_type() == "mouse");
            self.show(document, stop, hover && self.focus != Some(stop));
        }
    }

    fn summary(&self, target: Option<&Element>) -> Option<usize> {
        let target = target?;
        self.stops.iter().position(|stop| stop.summary.contains(Some(target)))
    }

    fn painted(&self, target: Option<&Element>) -> Option<usize> {
        let target = target?.closest(STOP).expect("rail stop selector")?;
        self.stops.iter().position(|stop| same(Some(&stop.painted), Some(&target)))
    }

    fn hide(&mut self) {
        if let Some(open) = self.open.take() {
            self.stops[open.stop].hide();
        }
    }

    fn show(&mut self, document: &Document, index: usize, hover: bool) -> bool {
        if let Some(open) = &mut self.open
            && open.stop == index
        {
            open.hover = hover;
            return true;
        }
        self.hide();
        if self.stops[index].show(document) {
            self.open = Some(Open { stop: index, hover });
            true
        } else {
            false
        }
    }
}

impl Drop for Cards {
    fn drop(&mut self) {
        self.hide();
        self.focus(None);
        flag(&self.figure, LOCAL, false);
    }
}

impl Stop {
    fn contains(&self, target: Option<&Element>) -> bool {
        self.painted.contains(target.map(Element::as_ref)) || self.details.contains(target.map(Element::as_ref))
    }

    fn show(&self, document: &Document) -> bool {
        let anchor = self.hit.get_bounding_client_rect();
        let Some(viewport) = document.document_element() else { return false };
        if anchor.width() == 0.0 || anchor.height() == 0.0 {
            return false;
        }
        let id = self.card.get_attribute("data-node").map(|id| format!("temper-rail-card-{id}"));
        flag(&self.details, "open", true);
        self.card.set_attribute("popover", "manual").expect("rail popover");
        if self.card.show_popover().is_err() {
            self.hide();
            return false;
        }
        let (width, height) = (f64::from(viewport.client_width()), f64::from(viewport.client_height()));
        let card = self.card.get_bounding_client_rect();
        let above = anchor.top();
        let below = height - anchor.bottom();
        let left = anchor.x() + (anchor.width() - card.width()) / 2.0;
        let top = if card.height() > below && above > below { above - card.height() } else { anchor.bottom() };
        let style = self.card.style();
        for (name, value) in [("left", inside(left, width, card.width())), ("top", inside(top, height, card.height()))]
        {
            style.set_property(name, &format!("{value}px")).expect("position rail popover");
        }
        if let Some(id) = id {
            self.card.set_id(&id);
            self.summary.set_attribute("aria-describedby", &id).expect("reference the readable stop card");
        }
        flag(&self.painted, OPEN, true);
        true
    }

    fn hide(&self) {
        if self.card.matches(":popover-open").unwrap_or(false) {
            self.card.hide_popover().expect("hide rail popover");
        }
        for name in ["popover", "style", "id"] {
            self.card.remove_attribute(name).expect("clear rail popover attribute");
        }
        self.summary.remove_attribute("aria-describedby").expect("unreference the stop card");
        flag(&self.painted, OPEN, false);
        flag(&self.details, "open", false);
    }
}

fn inside(position: f64, available: f64, size: f64) -> f64 {
    position.clamp(MARGIN, (available - size - MARGIN).max(MARGIN))
}

fn escape(event: &Event) -> bool {
    event.dyn_ref::<KeyboardEvent>().is_some_and(|key| {
        key.key() == "Escape" && !(key.shift_key() || key.ctrl_key() || key.alt_key() || key.meta_key())
    })
}
