//! Ordered diagnostics from way files (temper/docs/design/protocol/way-file.md, 9).
use crate::FAULTS;
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Overflow, Set, Writer, bytes};

/// One fault, on a line from one or at zero for a whole path.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Fault {
    pub path: Box<[u8]>,
    pub line: u32,
    pub why: Box<[u8]>,
}

impl Fault {
    /// Write `PATH:LINE: WHY` (or `PATH: WHY` at line zero), without a newline.
    /// # Errors
    /// The writer has insufficient room.
    pub fn write(&self, writer: &mut Writer) -> Result<(), Overflow> {
        writer.put(&self.path)?;
        if self.line != 0 {
            writer.put(b":")?;
            writer.put(Decimal::of(u64::from(self.line)).as_bytes())?;
        }
        writer.put(b": ")?;
        writer.put(&self.why)
    }
}

/// Bounded faults across a repository's files, in judgement order.
#[derive(Debug)]
pub struct Report {
    faults: List<Fault>,
    pub(crate) more: u32,
    omitted: Option<Set<Box<[u8]>>>,
}

impl Report {
    /// Start a report with room for the first sixteen faults.
    #[must_use]
    pub fn bounded() -> Self {
        Self { faults: List::with_capacity(FAULTS), more: 0, omitted: None }
    }

    /// Also remember paths whose faults did not fit in the report.
    #[must_use]
    pub fn tracking_omissions() -> Self {
        Self { omitted: Some(Set::with_capacity(u32::MAX)), ..Self::bounded() }
    }

    /// Which paths had faults after the cap, where the caller tracks them.
    #[must_use]
    pub fn take_omissions(&mut self) -> Option<Set<Box<[u8]>>> {
        self.omitted.take()
    }

    /// Retained faults and the count of additional faults.
    #[must_use]
    pub fn into_parts(self) -> (Box<[Fault]>, u32) {
        (self.faults.into_boxed(), self.more)
    }

    /// Append a fault, counting it without retaining it if the report is full.
    pub fn add(&mut self, path: &[u8], line: u32, why: Box<[u8]>) {
        if self.faults.room() == 0 {
            self.more = self.more.saturating_add(1);
            if let Some(omitted) = &mut self.omitted
                && !omitted.contains(path)
            {
                let _new = omitted.insert(bytes::copy_of(path)).expect("one entry per omitted fault path");
            }
        } else {
            self.faults.push(Fault { path: bytes::copy_of(path), line, why }).expect("checked fault room");
        }
    }
}
