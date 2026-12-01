//! Whole connector holding lines and their offers (jig/docs/design/domain/engine/briefs.md, 1.5).
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Writer, len_u64};

const HEADING: &[u8] = b"What you hold, oldest first:\n";
const CUT_PREFIX: &[u8] = b"and ";
const CUT_SUFFIX: &[u8] = b" more.\n";

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HoldingLine {
    /// A whole line, including its newline.
    pub text: Box<[u8]>,
    /// The current entry of an unheard holding, if this line offers it.
    pub offer: Option<u64>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Holdings {
    pub lines: Box<[HoldingLine]>,
    /// The whole deferred count line, or empty when no holding is deferred.
    pub deferred: Box<[u8]>,
    pub limit: u32,
}

impl Holdings {
    #[must_use]
    pub fn size(&self) -> u32 {
        let mut size = self.base_size();
        for line in &self.lines {
            size = size.saturating_add(line.text.len());
        }
        u32::try_from(size).unwrap_or(u32::MAX)
    }

    fn base_size(&self) -> usize {
        HEADING.len().saturating_add(self.deferred.len())
    }

    fn fitting(&self, size: u32) -> Option<(usize, usize)> {
        let room = skein_lib::length::usize_of(size.min(self.limit));
        let mut bytes = self.base_size();
        let mut prefix = 0_usize;
        let mut fit = None;
        for line in &self.lines {
            let more = self.lines.len().saturating_sub(prefix);
            let with_marker = bytes.saturating_add(cut_size(more));
            if with_marker <= room {
                fit = Some((prefix, with_marker));
            }
            bytes = bytes.saturating_add(line.text.len());
            if bytes > room {
                return fit;
            }
            prefix = prefix.checked_add(1).expect("bounded holding lines");
        }
        if bytes <= room { Some((prefix, bytes)) } else { fit }
    }

    #[must_use]
    pub(crate) fn can_fit(&self, size: u32) -> bool {
        self.fitting(size).is_some()
    }

    #[must_use]
    pub fn render(&self, size: u32) -> Option<RenderedHoldings> {
        let (prefix, bytes) = self.fitting(size)?;
        let mut text = Writer::new(bytes);
        let mut offered = List::with_capacity(u32::try_from(prefix).expect("bounded holding lines"));
        text.put(HEADING).expect("measured heading");
        for line in self.lines.iter().take(prefix) {
            text.put(&line.text).expect("measured holding line");
            if let Some(number) = line.offer {
                offered.push(number).expect("at most one offer per line");
            }
        }
        text.put(&self.deferred).expect("measured deferral count");
        let more = self.lines.len().saturating_sub(prefix);
        if more != 0 {
            text.put(CUT_PREFIX).expect("measured cut marker");
            text.put(Decimal::of(len_u64(more)).as_bytes()).expect("measured cut count");
            text.put(CUT_SUFFIX).expect("measured cut marker");
        }
        Some(RenderedHoldings { text: text.finish(), offered: offered.into_boxed() })
    }
}

#[derive(Debug)]
pub struct RenderedHoldings {
    pub text: Box<[u8]>,
    pub offered: Box<[u64]>,
}

fn cut_size(more: usize) -> usize {
    CUT_PREFIX.len().saturating_add(Decimal::of(len_u64(more)).as_bytes().len()).saturating_add(CUT_SUFFIX.len())
}
