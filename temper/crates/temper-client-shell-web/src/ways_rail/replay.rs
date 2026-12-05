//! A deterministic replay over the SVG's measured segment lengths and typed
//! stop events (temper/docs/design/client/web/look-settings.md, 1).
pub(super) const DOTS: usize = 6;
pub(super) const STOPS: usize = 32;
const PACE: f64 = 0.34;
const SCALE: [(f64, f64); DOTS] = [(1.27, 0.66), (0.74, 1.65), (0.87, 1.27), (1.13, 0.82), (1.06, 0.96), (0.94, 1.38)];

#[derive(Clone, Copy)]
pub(super) enum Hold {
    Judgement,
    Code,
    Bar,
    End,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fork {
    None,
    Builds,
    GatheredBuilds,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Landing {
    None,
    Builds { in_band: bool },
    Goals,
}

#[derive(Clone, Copy)]
pub(super) struct Beat {
    pub hold: Hold,
    pub gathering: bool,
    pub fork: Fork,
    pub landing: Landing,
}

#[derive(Clone, Copy)]
enum Mode {
    Solo,
    Builds,
    Goals,
    GatheredBuilds,
}

impl Mode {
    fn lanes(self) -> &'static [usize] {
        match self {
            Self::Solo => &[0],
            Self::Builds => &[0, 1, 2],
            Self::Goals => &[0, 2, 4],
            Self::GatheredBuilds => &[0, 1, 2, 3, 4, 5],
        }
    }

    fn offset(self, lane: usize) -> f64 {
        match self {
            Self::Solo => 0.0,
            Self::Builds => [-8.0, 0.0, 8.0][lane],
            Self::Goals => [-10.0, 0.0, 0.0, 0.0, 10.0, 0.0][lane],
            Self::GatheredBuilds => [-13.0, -8.0, -3.0, 3.0, 8.0, 13.0][lane],
        }
    }

    fn scale(self, lane: usize) -> (f64, f64) {
        match self {
            Self::Solo => (1.0, 1.0),
            Self::Builds | Self::Goals | Self::GatheredBuilds => SCALE[lane],
        }
    }
}

impl Hold {
    fn millis(self, scale: f64) -> f64 {
        match self {
            Self::Judgement => 1500.0 * scale,
            Self::Code => 900.0 * scale,
            Self::Bar => 0.0,
            Self::End => 1800.0,
        }
    }
}

#[derive(Clone, Copy)]
enum Show {
    Hold(usize),
    Travel { segment: usize, offset: f64 },
}

struct Span {
    start: f64,
    end: f64,
    show: Show,
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub(super) struct Progress {
    pub segment: usize,
    pub fraction: f64,
}

#[derive(Clone, Copy)]
pub(super) struct Dot {
    pub progress: Progress,
    pub offset: f64,
}

pub(super) struct Frame {
    pub lit: [bool; STOPS],
    pub dots: [Option<Dot>; DOTS],
    pub trail: Option<Progress>,
}

pub(super) struct Replay {
    lanes: [Vec<Span>; DOTS],
    duration: f64,
}

struct Plan {
    ends: [f64; DOTS],
    lanes: [Vec<Span>; DOTS],
    mode: Mode,
}

impl Replay {
    pub(super) fn new(beats: &[Beat], lengths: &[f64]) -> Option<Self> {
        if beats.len() > STOPS
            || beats.len() != lengths.len() + 1
            || lengths.iter().any(|length| !length.is_finite() || *length <= 0.0)
        {
            return None;
        }
        let mut plan = Plan { ends: [0.0; DOTS], lanes: std::array::from_fn(|_| Vec::new()), mode: Mode::Solo };
        for (index, beat) in beats.iter().enumerate() {
            plan.stop(index, *beat);
            if let Some(length) = lengths.get(index) {
                plan.travel(index, *length);
            }
        }
        let duration = plan.mode.lanes().iter().map(|lane| plan.ends[*lane]).fold(0.0, f64::max);
        (duration.is_finite() && duration > 0.0).then_some(Self { lanes: plan.lanes, duration })
    }

    pub(super) fn frame(&self, ms: f64) -> Frame {
        let time = ms % self.duration;
        let mut frame = Frame { lit: [false; STOPS], dots: [None; DOTS], trail: None };
        for (index, lane) in self.lanes.iter().enumerate() {
            let at = lane.partition_point(|span| span.end <= time);
            if let Some(span) = lane.get(at)
                && span.start <= time
            {
                let progress = match span.show {
                    Show::Hold(stop) => {
                        frame.lit[stop] = true;
                        stop.checked_sub(1).map(|segment| Progress { segment, fraction: 1.0 })
                    }
                    Show::Travel { segment, offset } => {
                        let t = (time - span.start) / (span.end - span.start);
                        let fraction = t * t * (3.0 - 2.0 * t);
                        let progress = Progress { segment, fraction };
                        frame.dots[index] = Some(Dot { progress, offset: offset * 4.0 * fraction * (1.0 - fraction) });
                        Some(progress)
                    }
                };
                frame.trail = if progress > frame.trail { progress } else { frame.trail };
            } else if at > 0 {
                // A faster lane already reached the final bar. The trail
                // stays at that bar until the last lane completes its hold.
                let previous = &lane[at - 1];
                if let Show::Hold(stop) = previous.show {
                    let progress = stop.checked_sub(1).map(|segment| Progress { segment, fraction: 1.0 });
                    if progress > frame.trail {
                        frame.trail = progress;
                    }
                }
            }
        }
        frame
    }
}

impl Plan {
    fn stop(&mut self, stop: usize, beat: Beat) {
        // Split the gathering on arrival at its first beat. Builds split
        // on departure from ProduceMany, separately for each goal.
        if let Mode::Solo = self.mode
            && beat.gathering
        {
            self.mode = Mode::Goals;
            self.ends[2] = self.ends[0];
            self.ends[4] = self.ends[0];
        }
        for &lane in self.mode.lanes() {
            self.span(lane, beat.hold.millis(self.mode.scale(lane).1), Show::Hold(stop));
        }
        match self.mode {
            Mode::Solo if beat.fork == Fork::Builds => {
                self.ends[1] = self.ends[0];
                self.ends[2] = self.ends[0];
                self.mode = Mode::Builds;
            }
            Mode::Builds if matches!(beat.landing, Landing::Builds { .. }) => {
                self.join(&[0, 1, 2], stop);
                self.mode = Mode::Solo;
            }
            Mode::GatheredBuilds if beat.landing == (Landing::Builds { in_band: true }) => {
                for pair in [[0, 1], [2, 3], [4, 5]] {
                    self.join(&pair, stop);
                }
                self.mode = Mode::Goals;
            }
            Mode::Goals | Mode::Solo | Mode::Builds | Mode::GatheredBuilds => {}
        }
        if let Mode::Goals = self.mode {
            if beat.landing == Landing::Goals {
                self.join(&[0, 2, 4], stop);
                self.mode = Mode::Solo;
            } else if beat.fork == Fork::GatheredBuilds {
                for i in [0, 2, 4] {
                    self.ends[i + 1] = self.ends[i];
                }
                self.mode = Mode::GatheredBuilds;
            }
        }
    }

    fn join(&mut self, lanes: &[usize], stop: usize) {
        let latest = lanes.iter().map(|lane| self.ends[*lane]).fold(0.0, f64::max);
        for &lane in lanes {
            self.span(lane, latest - self.ends[lane], Show::Hold(stop));
        }
    }

    fn travel(&mut self, segment: usize, length: f64) {
        for &lane in self.mode.lanes() {
            self.span(
                lane,
                length / (PACE * self.mode.scale(lane).0),
                Show::Travel { segment, offset: self.mode.offset(lane) },
            );
        }
    }

    fn span(&mut self, lane: usize, millis: f64, show: Show) {
        if millis > 0.0 {
            let start = self.ends[lane];
            let end = start + millis;
            self.lanes[lane].push(Span { start, end, show });
            self.ends[lane] = end;
        }
    }
}

#[derive(Default)]
pub(super) struct Clock {
    time: f64,
    last: Option<f64>,
}

impl Clock {
    pub(super) fn tick(&mut self, now: f64) -> f64 {
        if let Some(last) = self.last.replace(now) {
            self.time += (now - last).max(0.0);
        }
        self.time
    }

    pub(super) fn pause(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests;
