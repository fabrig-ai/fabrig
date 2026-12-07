//! The examples carousel's local scroll and focus (temper/docs/design/client/pages/settings-workflow.md, 1).

#[cfg(any(test, target_arch = "wasm32"))]
fn current(left: i32, width: i32, count: u32) -> Option<u32> {
    let last = count.checked_sub(1)?;
    if width <= 0 {
        return Some(0);
    }
    let (left, width) = (i64::from(left.max(0)), i64::from(width));
    let nearest = left.checked_add(width.checked_div(2)?)?.checked_div(width)?;
    Some(u32::try_from(nearest).ok()?.min(last))
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{Document, Element, Event, HtmlElement, KeyboardEvent, NodeList};

    const GALLERY: &str = "dialog.temper-gallery[open]";
    const TRACK: &str = ".temper-gallery-track";
    const DOT: &str = ".temper-gallery-dot";
    const PREV: &str = ".temper-gallery-prev";
    const NEXT: &str = ".temper-gallery-next";
    const COUNT: &str = ".temper-gallery-count";

    struct Carousel {
        track: HtmlElement,
        dots: NodeList,
        at: u32,
    }

    impl Carousel {
        fn read(dialog: &Element) -> Option<Self> {
            let track = select(dialog, TRACK)?.dyn_into::<HtmlElement>().ok()?;
            let dots = dialog.query_selector_all(DOT).expect("examples dot selector");
            let at = super::current(track.scroll_left(), track.client_width(), dots.length())?;
            Some(Self { track, dots, at })
        }

        fn move_to(&self, dialog: &Element, at: u32) {
            if at >= self.dots.length() {
                return;
            }
            let Ok(at) = i32::try_from(at) else { return };
            self.track.set_scroll_left(self.track.client_width().saturating_mul(at));
            sync(dialog);
        }
    }

    fn select(element: &Element, selector: &str) -> Option<Element> {
        element.query_selector(selector).expect("examples selector")
    }

    fn event_target(event: &Event) -> Option<(Element, Element)> {
        let target = event.target()?.dyn_into::<Element>().ok()?;
        let dialog = target.closest(GALLERY).expect("examples dialog selector")?;
        Some((target, dialog))
    }

    pub(super) fn click(event: &Event) {
        let Some((target, dialog)) = event_target(event) else { return };
        let Some(carousel) = Carousel::read(&dialog) else { return };
        let at = if target.closest(PREV).expect("examples previous selector").is_some() {
            carousel.at.checked_sub(1)
        } else if target.closest(NEXT).expect("examples next selector").is_some() {
            carousel.at.checked_add(1)
        } else if let Some(dot) = target.closest(DOT).expect("examples dot selector") {
            (0..carousel.dots.length()).find(|&at| dot.is_same_node(carousel.dots.item(at).as_ref()))
        } else {
            None
        };
        if let Some(at) = at {
            event.prevent_default();
            carousel.move_to(&dialog, at);
        }
    }

    pub(super) fn key(event: &KeyboardEvent) {
        if event.default_prevented()
            || event.is_composing()
            || event.alt_key()
            || event.ctrl_key()
            || event.meta_key()
            || event.shift_key()
        {
            return;
        }
        let Some((_, dialog)) = event_target(event) else { return };
        let Some(carousel) = Carousel::read(&dialog) else { return };
        let at = match event.key().as_str() {
            "ArrowLeft" => carousel.at.saturating_sub(1),
            "ArrowRight" => carousel.at.saturating_add(1),
            _ => return,
        };
        event.prevent_default();
        event.stop_propagation();
        carousel.move_to(&dialog, at);
    }

    pub(super) fn scrolled(event: &Event) {
        if let Some((target, dialog)) = event_target(event)
            && target.matches(TRACK).expect("examples scroll track selector")
        {
            sync(&dialog);
        }
    }

    fn set_flag(element: &Element, name: &str, on: bool) {
        if on {
            element.set_attribute(name, "true").expect("set examples attribute");
        } else {
            element.remove_attribute(name).expect("clear examples attribute");
        }
    }

    fn sync(dialog: &Element) {
        let Some(carousel) = Carousel::read(dialog) else { return };
        let track = &carousel.track;
        track.set_tab_index(0);
        let active = dialog.owner_document().and_then(|document| document.active_element());
        let slides = track.children();
        for at in 0..slides.length() {
            if let Some(slide) = slides.item(at) {
                let other = at != carousel.at;
                if other && slide.contains(active.as_deref()) {
                    track.focus().expect("examples scroll track takes focus");
                }
                set_flag(&slide, "inert", other);
            }
        }
        for at in 0..carousel.dots.length() {
            if let Some(dot) = carousel.dots.item(at).and_then(|node| node.dyn_into::<Element>().ok()) {
                set_flag(&dot, "aria-current", at == carousel.at);
                if at == carousel.at
                    && let Some(count) = select(dialog, COUNT)
                    && let Some(label) = dot.get_attribute("aria-label")
                    && count.get_attribute("aria-label").as_deref() != Some(label.as_str())
                {
                    // The view supplies the localized label for each dot; the track owns the current index.
                    count.set_attribute("aria-label", &label).expect("current examples position");
                    if let Some(text) = count.first_element_child() {
                        text.set_text_content(Some(&label));
                    }
                }
            }
        }
        for (selector, disabled) in
            [(PREV, carousel.at == 0), (NEXT, carousel.at.saturating_add(1) >= carousel.dots.length())]
        {
            if let Some(button) = select(dialog, selector) {
                if disabled && button.is_same_node(active.as_deref()) {
                    track.focus().expect("examples scroll track takes focus");
                }
                set_flag(&button, "disabled", disabled);
            }
        }
    }

    pub(super) fn install(document: &Document) {
        let key = Closure::<dyn Fn(KeyboardEvent)>::new(|event| key(&event));
        document
            .add_event_listener_with_callback_and_bool("keydown", key.as_ref().unchecked_ref(), true)
            .expect("examples key listener");
        key.forget();
        for (name, handler) in [("click", click as fn(&Event)), ("scroll", scrolled)] {
            let listener = Closure::<dyn Fn(Event)>::new(move |event| handler(&event));
            document
                .add_event_listener_with_callback_and_bool(name, listener.as_ref().unchecked_ref(), true)
                .expect("examples scroll listener");
            listener.forget();
        }
    }

    pub(super) fn patched(document: &Document) {
        if let Some(dialog) = document.query_selector(GALLERY).expect("examples dialog selector") {
            sync(&dialog);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn install(document: &web_sys::Document) {
    web::install(document);
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn patched(document: &web_sys::Document) {
    web::patched(document);
}

#[cfg(test)]
mod tests {
    #[test]
    fn current_example_tracks_the_nearest_slide_and_clamps_at_the_edges() {
        for (left, width, count, expected) in [
            (449, 900, 9, Some(0)),
            (450, 900, 9, Some(1)),
            (8100, 900, 9, Some(8)),
            (-40, 900, 9, Some(0)),
            (900, 0, 9, Some(0)),
            (0, 900, 0, None),
        ] {
            assert_eq!(super::current(left, width, count), expected);
        }
    }
}
