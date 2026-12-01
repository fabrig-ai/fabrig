use super::StoreCensus;
use alloc::boxed::Box;

/// The latest store figures (jig/docs/design/domain/engine/state.md, 2).
#[derive(Hash, Debug)]
pub struct StoreFigures {
    fill: u64,
    census: Option<Box<StoreCensus>>,
}

impl StoreFigures {
    pub(crate) const fn new() -> Self {
        Self { fill: 0, census: None }
    }

    /// Last reported store map bytes.
    #[must_use]
    pub const fn fill(&self) -> u64 {
        self.fill
    }

    pub(crate) fn census(&self) -> Option<&StoreCensus> {
        self.census.as_deref()
    }

    pub(crate) fn report_fill(&mut self, bytes: u64) {
        self.fill = bytes;
    }

    pub(crate) fn report_census(&mut self, census: Box<StoreCensus>) {
        self.census = Some(census);
    }
}
