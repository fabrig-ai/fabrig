//! Maps a deterministic frame onto the already drawn scene.
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, SvgPathElement};

use super::{STOP, all, flag, select};
use crate::ways_rail::replay::{Beat, DOTS, Fork, Hold, Landing, Progress, Replay, STOPS};

const NS: &str = "http://www.w3.org/2000/svg";
const ROAD: &str = ".temper-way-rail-road";
const LIT: &str = "data-rail-lit";
const ABOVE: &str = "data-rail-above";

pub(super) struct Paint {
    replay: Replay,
    stops: Vec<Element>,
    segments: Vec<Segment>,
    dots: [Element; DOTS],
    trail: Option<Progress>,
    lit: [bool; STOPS],
}

struct Segment {
    road: SvgPathElement,
    trail: Element,
    length: f32,
}

impl Paint {
    pub(super) fn new(document: &Document, svg: &Element) -> Option<Self> {
        let stops: Vec<_> = all(svg, STOP).collect();
        let beats: Vec<_> = stops.iter().map(beat).collect();
        let segments: Vec<_> = all(svg, ROAD).map(Segment::read).collect::<Option<_>>()?;
        let lengths: Vec<_> = segments.iter().map(|segment| f64::from(segment.length)).collect();
        let replay = Replay::new(&beats, &lengths)?;
        let dots = std::array::from_fn(|_| {
            let dot = document.create_element_ns(Some(NS), "circle").expect("rail dot");
            attr(&dot, "class", "temper-way-rail-dot");
            attr(&dot, "r", "6");
            visible(&dot, false);
            dot
        });
        for segment in &segments {
            svg.insert_before(&segment.trail, Some(&segment.road)).expect("trail beneath the stop marks");
        }
        for dot in &dots {
            svg.append_child(dot).expect("dots above the road");
        }
        Some(Self { replay, stops, segments, dots, trail: None, lit: [false; STOPS] })
    }

    pub(super) fn frame(&mut self, elapsed: f64) {
        let frame = self.replay.frame(elapsed);
        for ((stop, old), new) in self.stops.iter().zip(&mut self.lit).zip(frame.lit) {
            if *old != new {
                flag(stop, LIT, new);
                *old = new;
            }
        }
        for (dot, pose) in self.dots.iter().zip(frame.dots) {
            let point = pose.and_then(|pose| {
                let segment = self.segments.get(pose.progress.segment)?;
                let point = segment.road.get_point_at_length(distance(segment.length, pose.progress.fraction)).ok()?;
                Some((point.x(), f64::from(point.y()) + pose.offset))
            });
            if let Some((x, y)) = point {
                attr(dot, "cx", &x.to_string());
                attr(dot, "cy", &y.to_string());
                flag(dot, ABOVE, y < 102.0);
            }
            visible(dot, point.is_some());
        }
        self.trail(frame.trail);
    }

    pub(super) fn reset(&mut self) {
        for (stop, old) in self.stops.iter().zip(&mut self.lit) {
            if *old {
                flag(stop, LIT, false);
                *old = false;
            }
        }
        for dot in &self.dots {
            visible(dot, false);
        }
        self.trail(None);
    }

    fn trail(&mut self, progress: Option<Progress>) {
        if progress == self.trail {
            return;
        }
        for (index, segment) in self.segments.iter().enumerate() {
            let old = fraction(self.trail, index);
            let next = fraction(progress, index);
            if old.to_bits() == next.to_bits() {
                continue;
            }
            if next >= 1.0 {
                segment.trail.remove_attribute("stroke-dasharray").expect("show the whole trail segment");
            } else if next > 0.0 {
                let part = f64::from(segment.length) * next;
                attr(&segment.trail, "stroke-dasharray", &format!("{part} {}", segment.length + 1.0));
            }
            visible(&segment.trail, next > 0.0);
        }
        self.trail = progress;
    }
}

impl Drop for Paint {
    fn drop(&mut self) {
        self.reset();
        for segment in &self.segments {
            segment.trail.remove();
        }
        for dot in &self.dots {
            dot.remove();
        }
    }
}

impl Segment {
    fn read(element: Element) -> Option<Self> {
        let trail: Element = element.clone_node_with_deep(false).ok()?.dyn_into().ok()?;
        attr(&trail, "class", "temper-way-rail-trail");
        visible(&trail, false);
        let road: SvgPathElement = element.dyn_into().ok()?;
        let length = road.get_total_length();
        Some(Self { road, trail, length })
    }
}

fn beat(stop: &Element) -> Beat {
    let hold = if select(stop, ".temper-way-rail-final").is_some() {
        Hold::End
    } else if select(stop, ".temper-way-rail-bar").is_some() {
        Hold::Bar
    } else if select(stop, ".temper-way-rail-code").is_some() {
        Hold::Code
    } else {
        Hold::Judgement
    };
    let has = |flag| stop.matches(flag).expect("rail beat selector");
    let fork = if has(".temper-way-rail-many-gathered") {
        Fork::GatheredBuilds
    } else if has(".temper-way-rail-many") {
        Fork::Builds
    } else {
        Fork::None
    };
    let landing = if has(".temper-way-rail-join-builds") {
        Landing::Builds { in_band: has(".temper-way-rail-join-builds-gathered") }
    } else if has(".temper-way-rail-join-goals") {
        Landing::Goals
    } else {
        Landing::None
    };
    Beat { hold, gathering: has(".temper-way-rail-gather"), fork, landing }
}

fn attr(element: &Element, name: &str, value: &str) {
    element.set_attribute(name, value).expect("set SVG rail attribute");
}

fn visible(element: &Element, show: bool) {
    flag(element, "data-rail-hidden", !show);
}

fn fraction(progress: Option<Progress>, segment: usize) -> f64 {
    match progress {
        Some(progress) if progress.segment == segment => progress.fraction,
        Some(progress) if progress.segment > segment => 1.0,
        Some(_) | None => 0.0,
    }
}

#[expect(clippy::cast_possible_truncation, reason = "the browser path API takes a fraction of a short f32 length")]
fn distance(length: f32, fraction: f64) -> f32 {
    length * fraction as f32
}
