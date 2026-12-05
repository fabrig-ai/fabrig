//! Split and join marks projected from the engine's stop kinds and band.
use super::{GATHER, JOIN_BUILDS, JOIN_BUILDS_GATHERED, JOIN_GOALS, MANY, MANY_GATHERED, NEEDED};
use skein_lib::usize_of;
use temper_client_protocol_wire::v1 as wire;

pub(super) struct Band<'a> {
    pub first: usize,
    pub end: usize,
    pub recipe: &'a [u8],
}

pub(super) struct Topology<'a> {
    pub band: Option<Band<'a>>,
    pub goals_land: Option<usize>,
}

impl<'a> Topology<'a> {
    pub fn of(path: &'a wire::BranchPath) -> Self {
        let band = if let Some(g) = &path.gathered {
            let first = usize_of(g.first);
            let end = usize_of(g.end);
            (first < end && end <= path.stops.as_slice().len() && g.recipe.len() <= 32).then_some(Band {
                first,
                end,
                recipe: &g.recipe,
            })
        } else {
            None
        };
        let goals_land = if let Some(band) = &band { gathering_landing(path, band) } else { None };
        Self { band, goals_land }
    }

    pub fn flags(&self, index: usize, stop: &wire::Stop) -> u8 {
        let mut flags = if stop.needed { NEEDED } else { 0 };
        let many = stop.step == wire::PathStep::ProduceMany;
        let into_goal = landing(stop, b"into goal");
        if let Some(band) = &self.band {
            if index == band.first {
                flags |= GATHER;
            }
            if index >= band.first && index < band.end {
                if many {
                    flags |= MANY_GATHERED;
                }
                if into_goal {
                    flags |= JOIN_BUILDS_GATHERED;
                }
            }
        }
        if many {
            flags |= MANY;
        }
        if into_goal {
            flags |= JOIN_BUILDS;
        }
        if self.goals_land == Some(index) {
            flags |= JOIN_GOALS;
        }
        flags
    }
}

fn landing(stop: &wire::Stop, over: &[u8]) -> bool {
    stop.step == wire::PathStep::Merge && stop.over.as_ref() == over
}

fn gathering_landing(path: &wire::BranchPath, band: &Band<'_>) -> Option<usize> {
    let mut base_landing = None;
    for (index, stop) in path.stops.iter().enumerate() {
        if index <= band.first || index >= band.end {
            continue;
        }
        if landing(stop, b"into milestone") {
            return Some(index);
        }
        // A branchless gathering's goal lands on the base in its band. An
        // earlier merge into the goal is the builds' landing, not the goal's.
        if landing(stop, b"into goal") {
            base_landing = None;
        }
        if base_landing.is_none() && landing(stop, b"") {
            base_landing = Some(index);
        }
    }
    base_landing
}
