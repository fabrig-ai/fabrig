//! Draw one of the copy's judged ways (temper/docs/design/domain/copies/ways.md, 4).
use super::CopyWays;
use crate::way_pages::{forge, way_now};
use alloc::boxed::Box;
use jig_domain_core::reads::ProjectFacts;
use jig_domain_core_vocabulary::people::Kind;
use skein_lib::{Decimal, bytes};
use temper_engine_domain_translate::project_ways::not_drawn;
use temper_engine_domain_ways::{View, WayView};
use temper_protocol_ways::judgement::way_path;

const WORDS: usize = 512;
const WAY_LINE: usize = 256;

/// Draw one judged way for the same reader as the project's current way.
#[must_use]
pub fn view(
    forge: &forge::Domain,
    ask: &super::Ask,
    kind: Kind,
    name: &[u8],
    ways: &CopyWays,
    facts: &ProjectFacts,
) -> View {
    if !ways.read {
        return faults(&ways.faults, ways.past);
    }
    let mut found = None;
    for row in &ways.ways {
        if row.name.as_ref() == name {
            found = Some(row);
            break;
        }
    }
    let Some(row) = found else {
        return not_offered(ask.task, name, ways);
    };
    if !row.faults.is_empty() {
        return faults(&row.faults, 0);
    }
    for omitted in &ways.omitted {
        if omitted.as_ref() == name {
            return not_drawn(&[&way_path(name), b": faults past the 16 the judgement names"]);
        }
    }
    let Some(path) = &row.path else {
        return not_drawn(&[b"way ", name, b" lands nothing; it has no path"]);
    };
    let now = way_now(forge, ask.project, facts, kind, name);
    let current = match now {
        View::Way(now) => &now.path == path,
        View::Path(_)
        | View::Proposal { .. }
        | View::Charter { .. }
        | View::Rule { .. }
        | View::Roles(_)
        | View::NotDrawn(_) => false,
    };
    let line = row.line.as_deref().unwrap_or_default();
    let line = if line.len() > WAY_LINE { bytes::utf8_prefix(line, WAY_LINE) } else { line };
    View::Way(WayView { name: row.name.clone(), line: line.into(), path: path.clone(), current })
}

fn not_offered(task: u64, name: &[u8], copy: &CopyWays) -> View {
    let task = Decimal::of(task);
    let mut words = bytes::concat(&[b"chat ", task.as_bytes(), b"'s copy offers no way ", name, b"; its ways:"]);
    let mut separator = b" ".as_slice();
    for row in &copy.ways {
        if words.len().saturating_add(separator.len()).saturating_add(row.name.len()) > WORDS {
            break;
        }
        words = bytes::concat(&[&words, separator, &row.name]);
        separator = b", ";
    }
    not_drawn(&[&words])
}

fn faults(named: &[Box<[u8]>], past: u32) -> View {
    let mut words: Box<[u8]> = Box::default();
    let mut left = u64::try_from(named.len()).expect("bounded judgement").saturating_add(u64::from(past));
    for fault in named {
        let after = left.saturating_sub(1);
        let suffix = if after == 0 { 0 } else { suffix_len(after) };
        let join = if words.is_empty() { b"".as_slice() } else { b"; " };
        if words.len().saturating_add(join.len()).saturating_add(fault.len()).saturating_add(suffix) > WORDS {
            break;
        }
        words = bytes::concat(&[&words, join, fault]);
        left = after;
    }
    if left == 0 {
        not_drawn(&[&words])
    } else {
        let join = if words.is_empty() { b"".as_slice() } else { b"; " };
        not_drawn(&[&words, join, b"and ", Decimal::of(left).as_bytes(), b" more"])
    }
}

fn suffix_len(count: u64) -> usize {
    b"; and  more".len().saturating_add(Decimal::of(count).as_bytes().len())
}
