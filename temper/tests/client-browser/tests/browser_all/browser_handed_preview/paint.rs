//! Observe solid-pixel witnesses in the composited tab, including its opaque child.
use super::WIDE;
use skein_fake_person::Next;
use skein_fake_person_browser::{
    BrowserFace, Script, Step,
    harness::{Asked, Play},
};
use skein_lib::Time;
use std::collections::VecDeque;
use temper_client_browser_world::{WITHIN, handed_previews as cards};

mod png;

pub(super) fn frame(version: usize, width: u32, height: u32) -> Paint {
    let band = if width == WIDE { cards::WIDE_BANDS[version] } else { cards::NARROW_BANDS[version] };
    Paint::new(
        width,
        height,
        vec![
            Pixel::is(band - 12, 30, cards::BANDS[version]), // stylesheet and media width
            Pixel::is(band + 12, 30, cards::BODY),
            Pixel::is(20, 60, cards::INLINE), // inline style, unchanged by the inert script
            Pixel::is(20, 100, cards::RASTER), // decoded data PNG, not merely an img element
            Pixel::is(width - 12, height - 12, cards::BODY), // child fills the tab
        ],
    )
}

pub(super) fn without_card(width: u32, height: u32) -> Paint {
    Paint::new(
        width,
        height,
        vec![
            Pixel { x: 20, y: 60, rgb: cards::INLINE, equal: false },
            Pixel { x: 20, y: 100, rgb: cards::RASTER, equal: false },
            Pixel { x: width - 12, y: height - 12, rgb: cards::BODY, equal: false },
        ],
    )
}

struct Pixel {
    x: u32,
    y: u32,
    rgb: u32,
    equal: bool,
}
impl Pixel {
    const fn is(x: u32, y: u32, rgb: u32) -> Self {
        Self { x, y, rgb, equal: true }
    }
}

pub(super) struct Paint {
    width: u32,
    height: u32,
    pixels: Vec<Pixel>,
    until: Option<Time>,
    again: Time,
    mismatch: String,
}
impl Paint {
    fn new(width: u32, height: u32, pixels: Vec<Pixel>) -> Self {
        Self { width, height, pixels, until: None, again: Time::ZERO, mismatch: "no screenshot".into() }
    }

    fn next(&mut self, face: &mut BrowserFace<'_>, now: Time) -> bool {
        self.until.get_or_insert(now.saturating_add(WITHIN));
        if let Some(image) = face.take_screenshot() {
            match png::Pixels::read(&image, self.width, self.height) {
                Some(seen) => {
                    let mismatch = self.pixels.iter().find(|p| (seen.rgb(p.x, p.y) == p.rgb) != p.equal);
                    if let Some(p) = mismatch {
                        self.mismatch = format!(
                            "pixel ({}, {}): saw #{:06x}, expected {}#{:06x}",
                            p.x,
                            p.y,
                            seen.rgb(p.x, p.y),
                            if p.equal { "" } else { "not " },
                            p.rgb,
                        );
                    } else {
                        return true;
                    }
                }
                None => self.mismatch = format!("not a {}x{} RGB or RGBA screenshot", self.width, self.height),
            }
            self.again = now.saturating_add(skein_browser::Limits::default().poll);
        }
        if now >= self.again && !face.pending() {
            face.screenshot_at(self.width);
        }
        false
    }
}

// Keep the ordinary script (semantic controls, history, commands and HTTP)
// around paint waits. The face's screenshot needs no script inside either page.
enum Scene {
    Script(Box<Script>),
    Paint(Paint),
}
#[derive(Default)]
pub(super) struct Walk {
    scenes: VecDeque<Scene>,
    at: u32,
}
impl Walk {
    pub(super) fn steps(&mut self, steps: impl IntoIterator<Item = Step>) {
        self.scenes.push_back(Scene::Script(Box::new(Script::new(steps.into_iter().collect()))));
    }
    pub(super) fn paint(&mut self, paint: Paint) {
        self.scenes.push_back(Scene::Paint(paint));
    }
    fn script(&mut self) -> Option<&mut Script> {
        match self.scenes.front_mut() {
            Some(Scene::Script(script)) => Some(script),
            Some(Scene::Paint(_)) | None => None,
        }
    }
}
impl Play for Walk {
    fn next(&mut self, face: &mut BrowserFace<'_>, now: Time) -> Next<Box<[u8]>> {
        self.at += match self.scenes.front_mut() {
            Some(Scene::Script(script)) => match script.next(face, now) {
                Next::Done => script.at() + 1,
                Next::Failed { step, why } => return Next::Failed { step: self.at + step, why },
                next => return next,
            },
            Some(Scene::Paint(paint)) => {
                if !paint.next(face, now) {
                    return Next::Wait { until: None };
                }
                1
            }
            None => return Next::Done,
        };
        self.scenes.pop_front();
        Next::Wait { until: None }
    }
    fn at(&self) -> u32 {
        self.at
            + match self.scenes.front() {
                Some(Scene::Script(script)) => script.at(),
                Some(Scene::Paint(_)) | None => 0,
            }
    }
    fn request(&mut self) -> Option<Asked> {
        self.script().and_then(Play::request)
    }
    fn answered(&mut self, status: u16) {
        self.script().expect("HTTP belongs to a script").answered(status);
    }
    fn check_deadline(&mut self, face: &mut BrowserFace<'_>, now: Time) {
        match self.scenes.front_mut() {
            Some(Scene::Script(script)) => script.check_deadline(face, now),
            Some(Scene::Paint(paint)) if paint.until.is_some_and(|until| now >= until) => {
                face.expire(WITHIN, format!("waiting for the preview paint: {}", paint.mismatch));
            }
            Some(Scene::Paint(_)) | None => {}
        }
    }
    fn next_wake(&self, face: &BrowserFace<'_>, now: Time, runnable: bool) -> Option<Time> {
        match self.scenes.front() {
            Some(Scene::Script(script)) => script.next_wake(face, now, runnable),
            Some(Scene::Paint(paint)) if runnable && !face.pending() => {
                Some(paint.again.min(paint.until.unwrap_or(now)))
            }
            Some(Scene::Paint(paint)) => paint.until,
            None => runnable.then_some(now),
        }
    }
}
