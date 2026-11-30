//! A hidden tab releases an unshared stream after its delay (skein/docs/design/ui/web/effects.md, 1).
use crate::transport::StreamDuty;
use skein_lib::{Duration, Time};
#[cfg(target_arch = "wasm32")]
pub mod web;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    Hidden,
    Shown,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LetGo;

pub(crate) fn keeps_stream(protocol: Option<&str>) -> bool {
    match protocol {
        Some("h2" | "h2c" | "h3") => true,
        Some(name) => name
            .strip_prefix("h3-")
            .is_some_and(|draft| !draft.is_empty() && draft.bytes().all(|byte| byte.is_ascii_digit())),
        None => false,
    }
}

pub struct Hidden {
    delay: Duration,
    background: bool,
    deadline: Option<Time>,
    opening: Option<StreamDuty>,
}
impl Hidden {
    #[must_use]
    pub fn new(delay: Duration) -> Self {
        Self { delay, background: false, deadline: None, opening: None }
    }
    pub fn visibility(
        &mut self,
        hidden: bool,
        now: Time,
        protocol: Option<&str>,
    ) -> Option<(Report, Option<StreamDuty>)> {
        if hidden == self.background {
            return None;
        }
        self.background = hidden;
        self.deadline = (hidden && !keeps_stream(protocol)).then(|| now.saturating_add(self.delay));
        Some(if hidden { (Report::Hidden, None) } else { (Report::Shown, self.opening.take()) })
    }
    pub fn carry(&mut self, duty: StreamDuty) -> Option<StreamDuty> {
        match duty {
            open @ StreamDuty::Open { .. } if self.background => {
                self.opening = Some(open);
                None
            }
            open @ StreamDuty::Open { .. } => Some(open),
            StreamDuty::Close => {
                self.opening = None;
                Some(StreamDuty::Close)
            }
        }
    }
    pub fn fire(&mut self, now: Time) -> Option<LetGo> {
        if self.deadline.is_some_and(|at| now >= at) {
            self.deadline = None;
            Some(LetGo)
        } else {
            None
        }
    }
    #[must_use]
    pub fn deadline(&self) -> Option<Time> {
        self.deadline
    }
}
