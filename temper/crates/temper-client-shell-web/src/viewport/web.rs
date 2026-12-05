//! The Tasks document viewport, sampled on either side of keyed DOM replay.
use super::{Anchor, Band, Motion, surviving_turn_delta};
use crate::host::Viewport;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, Window};

const TRANSCRIPT: &str = "main.temper-tasks-detail .temper-tasks-transcript";
const HEAD: &str = ".temper-tasks-transcript-head";
const TAIL: &str = ".temper-tasks-transcript-tail";
// Raw turns and compact text and run slots are all keyed scroll anchors.
const ENTRY: &str = ".temper-tasks-turn, .temper-turn";

pub(crate) struct Patched {
    pub viewport: Viewport,
    pub ready: bool,
    pub correction: Correction,
}

pub(crate) enum Correction {
    None,
    Tail,
    Earlier(Box<[(Element, Anchor)]>),
}

impl Correction {
    pub fn sample(motion: Motion) -> Self {
        match motion {
            Motion::None => Self::None,
            Motion::OpenTail => Self::Tail,
            Motion::FollowTail => {
                let document = web_sys::window().expect("window").document().expect("document");
                let Some(transcript) = scroll_region(&document) else { return Self::None };
                let visible =
                    query(&transcript, TAIL).is_some_and(|tail| band(&document, &transcript).sees(span(&tail)));
                if visible && query(&transcript, ENTRY).is_some() { Self::Tail } else { Self::None }
            }
            Motion::HoldTurn => {
                let document = web_sys::window().expect("window").document().expect("document");
                let Some(transcript) = scroll_region(&document) else { return Self::None };
                let band = band(&document, &transcript);
                let turns = transcript.query_selector_all(ENTRY).expect("Tasks transcript entry selector");
                // The transcript window bounds these candidates. A keyed node that survives
                // replay is still the same element, even if its neighbors were dropped.
                let anchors = (0..turns.length()).filter_map(|at| {
                    let turn: Element = turns.item(at)?.dyn_into().ok()?;
                    let anchor = band.turn_anchor(span(&turn))?;
                    Some((turn, anchor))
                });
                Self::Earlier(anchors.collect())
            }
        }
    }

    pub fn apply(self, window: &Window, document: &Document) {
        let delta = match self {
            Self::None => return,
            Self::Tail => {
                let Some(transcript) = scroll_region(document) else { return };
                let Some(tail) = query(&transcript, TAIL) else { return };
                if query(&transcript, ENTRY).is_none() {
                    return;
                }
                band(document, &transcript).show_tail(span(&tail))
            }
            Self::Earlier(turns) => {
                let Some(delta) = surviving_turn_delta(
                    turns.iter().map(|(turn, anchor)| (*anchor, turn.is_connected().then(|| span(turn)))),
                ) else {
                    return;
                };
                delta
            }
        };
        if delta != 0.0 {
            window.scroll_by_with_x_and_y(0.0, delta);
        }
    }
}

fn scroll_region(document: &Document) -> Option<Element> {
    document.query_selector(TRANSCRIPT).expect("Tasks transcript selector")
}

fn query(element: &Element, selector: &str) -> Option<Element> {
    element.query_selector(selector).expect("Tasks marker selector")
}

fn span(element: &Element) -> Band {
    let rect = element.get_bounding_client_rect();
    Band { top: rect.top(), bottom: rect.bottom() }
}

fn band(document: &Document, transcript: &Element) -> Band {
    let height = document.document_element().expect("document html").client_height();
    let mut band = Band { top: 0.0, bottom: f64::from(height) };
    if let Some(head) = query(transcript, HEAD) {
        band.top = band.top.max(span(&head).bottom);
    }
    let column = transcript.get_bounding_client_rect();
    for (selector, above) in [("#app > .temper-rail", true), ("#app > .temper-tabbar", false)] {
        if let Some(bar) = document.query_selector(selector).expect("frame bar selector") {
            let rect = bar.get_bounding_client_rect();
            // The desktop rail is beside the column; the phone bars cover its width.
            if rect.height() > 0.0 && rect.left() < column.right() && rect.right() > column.left() {
                if above {
                    band.top = band.top.max(rect.bottom());
                } else {
                    band.bottom = band.bottom.min(rect.top());
                }
            }
        }
    }
    band
}
