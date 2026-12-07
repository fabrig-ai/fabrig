//! Finding notifications and their bounded text (temper/docs/design/domain/areas.md, 5).

use super::{self as forge, Filer};
use alloc::boxed::Box;
use skein_lib::{Decimal, List};

const FINDING_LINE_BYTES: usize = 256;

pub fn ownership_words(project: u32, numbers: &[u32], limit: u32) -> Box<[u8]> {
    let mut out = List::uncapped();
    append(&mut out, b"Findings on project ");
    append(&mut out, Decimal::of(u64::from(project)).as_bytes());
    append(&mut out, b" are yours now:");
    let header = out.as_slice().len();
    for (index, &number) in numbers.iter().enumerate() {
        if index == 0 {
            append(&mut out, b" ");
        } else {
            append(&mut out, b", ");
        }
        append(&mut out, Decimal::of(u64::from(number)).as_bytes());
    }
    let limit = skein_lib::usize_of(limit);
    if out.as_slice().len() <= limit {
        return out.into_boxed();
    }
    let mut end = header;
    let mut kept = header;
    let mut count = 0_usize;
    for (index, &number) in numbers.iter().enumerate() {
        end = end.saturating_add(if index == 0 { 1 } else { 2 });
        end = end.saturating_add(Decimal::of(u64::from(number)).as_bytes().len());
        let remaining = numbers.len().saturating_sub(index).saturating_sub(1);
        let suffix = Decimal::of(skein_lib::len_u64(remaining));
        if end.saturating_add(11).saturating_add(suffix.as_bytes().len()) <= limit {
            kept = end;
            count = index.saturating_add(1);
        }
    }
    let more = Decimal::of(skein_lib::len_u64(numbers.len().saturating_sub(count)));
    let mut words = List::uncapped();
    if count == 0 {
        // A tiny message bound may not fit even the header and the omitted count.
        let prefix = cut_words(
            out.as_slice().get(..header).expect("header prefix"),
            u32::try_from(limit.saturating_sub(10).saturating_sub(more.as_bytes().len())).expect("message bound"),
        );
        append(&mut words, &prefix);
    } else {
        append(&mut words, out.as_slice().get(..kept).expect("fitting number prefix"));
    }
    if count != 0 {
        append(&mut words, b", ");
    } else {
        append(&mut words, b" ");
    }
    append(&mut words, b"and ");
    append(&mut words, more.as_bytes());
    append(&mut words, b" more");
    words.into_boxed()
}

fn append(out: &mut List<u8>, words: &[u8]) {
    for &byte in words {
        out.push(byte).expect("bounded finding words");
    }
}
pub fn news_words(row: &forge::Finding, hand: bool, limit: u32) -> Box<[u8]> {
    let mut out = List::uncapped();
    for words in [
        b"Finding ".as_slice(),
        Decimal::of(u64::from(row.project)).as_bytes(),
        b"/",
        Decimal::of(u64::from(row.number)).as_bytes(),
        if row.state == forge::FindingState::Routed { b" for you: ".as_slice() } else { b" is yours: " },
        &row.title,
        b"\n",
    ] {
        append(&mut out, words);
    }
    append_description(&mut out, row);
    append(&mut out, b"\n");
    if hand
        && row.hander.is_none()
        && let Some(why) = &row.why
    {
        append(&mut out, b"Back: ");
        append(&mut out, why);
        append(&mut out, b"\n");
    }
    if hand && let (Some(by), Some(why)) = (row.hander, &row.why) {
        append(&mut out, b"Handed on by ");
        match by {
            Filer::Task(number) => {
                append(&mut out, b"task ");
                append(&mut out, Decimal::of(number).as_bytes());
            }
            Filer::Party(number) => {
                append(&mut out, b"party ");
                append(&mut out, Decimal::of(number).as_bytes());
            }
        }
        append(&mut out, b": ");
        append(&mut out, why);
        append(&mut out, b"\n");
    }
    if hand
        && let Some(trials) = &row.trials
        && let Some(log) = &trials.log
    {
        append(&mut out, b"Trial log:\n");
        append(&mut out, &skein_lib::bytes::utf8_replaced(log));
        append(&mut out, b"\n");
    }
    append(&mut out, &row.body);
    cut_words(out.as_slice(), limit)
}
/// The connector subject (temper/docs/design/domain/finding-holdings.md, 2).
pub fn holding_subject(project: u32, number: u32) -> Box<[u8]> {
    let mut out = List::uncapped();
    append(&mut out, b"finding ");
    append(&mut out, Decimal::of(u64::from(project)).as_bytes());
    append(&mut out, b"/");
    append(&mut out, Decimal::of(u64::from(number)).as_bytes());
    out.into_boxed()
}

/// The connector's one-line offer (temper/docs/design/domain/finding-holdings.md, 2).
pub fn holding_line(finding: &forge::Finding) -> Box<[u8]> {
    let mut out = List::uncapped();
    append_description(&mut out, finding);
    append(&mut out, b": ");
    append(&mut out, &finding.title);
    let words = out.as_slice();
    skein_lib::bytes::utf8_prefix(words, FINDING_LINE_BYTES).into()
}

/// One finding in the goal's acceptance brief (temper/docs/design/domain/finding-acceptance.md, 3).
pub fn routed_brief_line(finding: &forge::Finding) -> Box<[u8]> {
    let mut out = List::uncapped();
    append(&mut out, &holding_subject(finding.project, finding.number));
    append(&mut out, b": ");
    append_kind_severity(&mut out, finding);
    append(&mut out, b", proof ");
    append(&mut out, finding.proof().word());
    append(&mut out, b": ");
    append(&mut out, &finding.title);
    skein_lib::bytes::utf8_prefix(out.as_slice(), FINDING_LINE_BYTES).into()
}

fn append_kind_severity(out: &mut List<u8>, row: &forge::Finding) {
    let kind: &[u8] = match row.kind {
        forge::FindingKind::Qa => b"qa",
        forge::FindingKind::Flake => b"flake",
        forge::FindingKind::Red => b"red",
        forge::FindingKind::Review => b"review",
        forge::FindingKind::Feedback => b"feedback",
    };
    let severity: &[u8] = match row.severity {
        forge::Severity::Low => b"low",
        forge::Severity::Medium => b"medium",
        forge::Severity::High => b"high",
    };
    append(out, kind);
    append(out, b", ");
    append(out, severity);
}

fn append_description(out: &mut List<u8>, row: &forge::Finding) {
    append_kind_severity(out, row);
    append(out, b", ");
    match &row.area {
        Some(area) => {
            append(out, b"area ");
            append(out, area);
        }
        None => append(out, b"no area"),
    }
}

pub fn cut_words(words: &[u8], limit: u32) -> Box<[u8]> {
    let limit = skein_lib::usize_of(limit);
    if words.len() <= limit {
        return words.into();
    }
    let marker = b"[cut]";
    let mut out = List::uncapped();
    append(&mut out, skein_lib::bytes::utf8_prefix(words, limit.saturating_sub(marker.len())));
    append(&mut out, marker.get(..marker.len().min(limit)).expect("cut marker prefix"));
    out.into_boxed()
}
