//! The goal's routed findings, snapped at plan time (temper/docs/design/domain/finding-acceptance.md, 3).

use alloc::boxed::Box;
use skein_lib::{Decimal, List, Writer, usize_of};

use crate::{BriefFate, BriefSource, BriefUnread, Domain, FindingState, findings::routed_brief_line};

pub(crate) const OPEN: &[u8] =
    b"Findings you fix: your goal lands only once each is claimed by a change it lands, or returned with why.\n";
pub(crate) const CLOSE: &[u8] = b"A change claims finding N with a line Fixes-finding: N in its commits' trailers or its pull request's body, and names its test with Finding-test: N TEST where its proof is test; the finding tool's return act, with its number and why, returns one to its owner.\n";
const MORE_START: &[u8] = b"and ";
const MORE_END: &[u8] = b" more.\n";
const FRAME: usize = OPEN.len().saturating_add(CLOSE.len());

impl Domain {
    /// Keep a prefix no larger than the read bound, but count even its omitted rows.
    #[must_use]
    pub fn findings_brief(&self, project: u32, goal: u64, budget: u32) -> Option<BriefSource> {
        let room = usize_of(budget).saturating_sub(FRAME);
        let mut lines = List::uncapped();
        let mut count = 0_u64;
        let mut full = false;
        for (_, finding) in self.findings(project) {
            if finding.goal != Some(goal) || finding.state != FindingState::Routed || finding.cleared.is_some() {
                continue;
            }
            count = count.saturating_add(1);
            if full {
                continue;
            }
            let line = routed_brief_line(finding);
            if lines.as_slice().len().saturating_add(line.len()).saturating_add(1) > room {
                full = true;
                continue;
            }
            for &byte in &line {
                lines.push(byte).expect("bounded finding lines");
            }
            lines.push(b'\n').expect("bounded finding lines");
        }
        if count == 0 { None } else { Some(BriefSource::Findings { lines: lines.into_boxed(), count }) }
    }
}

/// Rerender from the same prefix at gather and at cut; the count includes rows not retained at plan time.
pub(crate) fn render(lines: &[u8], count: u64, budget: u32) -> Result<Box<[u8]>, BriefUnread> {
    let room = usize_of(budget);
    let mut prefix = 0_usize;
    let mut remaining = count;
    let mut end = 0_usize;
    let mut lost = count;
    for &byte in lines {
        end = end.saturating_add(1);
        if byte == b'\n' {
            lost = lost.saturating_sub(1);
            if section_size(end, lost) <= room {
                prefix = end;
                remaining = lost;
            }
        }
    }
    let size = section_size(prefix, remaining);
    if size > room {
        return Err(BriefUnread {
            fate: BriefFate::Permanent,
            words: b"does not fit the brief's budget".as_slice().into(),
        });
    }
    let mut out = Writer::new(size);
    out.put(OPEN).expect("measured finding opening");
    out.put(lines.get(..prefix).expect("measured finding prefix")).expect("measured finding lines");
    if remaining != 0 {
        out.put(MORE_START).expect("measured finding marker");
        out.put(Decimal::of(remaining).as_bytes()).expect("measured finding count");
        out.put(MORE_END).expect("measured finding marker");
    }
    out.put(CLOSE).expect("measured finding closing");
    Ok(out.finish())
}

fn section_size(prefix: usize, lost: u64) -> usize {
    let body = FRAME.saturating_add(prefix);
    if lost == 0 {
        body
    } else {
        body.saturating_add(MORE_START.len())
            .saturating_add(Decimal::of(lost).as_bytes().len())
            .saturating_add(MORE_END.len())
    }
}
