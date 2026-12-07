//! Findings in a question's card (temper/docs/design/client/pages/needs-you.md, 1).
use super::ask;
use crate::{
    look,
    words::{Shell, TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use skein_lib::bytes;
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::{Domain, pages::findings::Group};
use temper_client_protocol_wire::v1 as w;

/// Three bars say the severity in the browser (temper/docs/design/client/pages/home.md, 1, Findings, drawn).
pub fn severity(b: &mut Builder, words: &Words, severity: w::Severity) {
    if words.shell == Shell::Terminal {
        return;
    }
    let (style, word) = match severity {
        w::Severity::Low => (look::SEVERITY_LOW, Word::FindingLowSeverity),
        w::Severity::Medium => (look::SEVERITY_MEDIUM, Word::FindingMediumSeverity),
        w::Severity::High => (look::SEVERITY_HIGH, Word::FindingHighSeverity),
    };
    let label = words.say(word, &[]);
    b.open(Role::Text);
    b.style(look::SEVERITY);
    b.style(style);
    b.name(&label);
    b.hint(&label);
    for _ in 0..3_u32 {
        b.open(Role::Text);
        b.close();
    }
    b.close();
}

/// A chip takes its highest severity's ground (temper/docs/design/client/pages/home.md, 1, Findings, drawn).
pub fn chip(b: &mut Builder, words: &Words, severity: w::Severity, label: &[u8]) {
    if words.shell == Shell::Terminal {
        b.text(Run::Plain, label);
        return;
    }
    b.open(Role::Text);
    b.style(look::CHIP);
    b.style(match severity {
        w::Severity::Low => look::CHIP_LOW,
        w::Severity::Medium => look::CHIP_MEDIUM,
        w::Severity::High => look::CHIP_HIGH,
    });
    self::severity(b, words, severity);
    b.text(Run::Plain, label);
    b.close();
}

pub(super) fn kind_word(row: &w::FindingRow) -> Word {
    match &row.kind {
        w::FindingKind::Qa => Word::FindingQa,
        w::FindingKind::Flake => Word::FindingFlake,
        w::FindingKind::Red => Word::FindingRed,
        w::FindingKind::Review => Word::FindingReview,
        w::FindingKind::Feedback => Word::FindingFeedback,
    }
}
pub(super) fn severity_word(severity: &w::Severity) -> Word {
    match severity {
        w::Severity::Low => Word::FindingLow,
        w::Severity::Medium => Word::FindingMedium,
        w::Severity::High => Word::FindingHigh,
    }
}
fn short_row(row: &w::FindingRow, words: &Words, times: &mut Times, kind: bool) -> Box<[u8]> {
    let separator = words.say(Word::ToolSeparator, &[]);
    let mut text: Box<[u8]> = row.title.clone();
    if words.shell == Shell::Terminal {
        text = bytes::concat(&[&text, &separator, &words.say(severity_word(&row.severity), &[])]);
    }
    bytes::concat(&[&text, &separator, &when(row, words, times, kind)])
}
fn when(row: &w::FindingRow, words: &Words, times: &mut Times, kind: bool) -> Box<[u8]> {
    let age = times.say(words, TimeForm::Span, skein_lib::Wall::from_nanos(row.at));
    if kind {
        bytes::concat(&[&words.say(kind_word(row), &[]), &words.say(Word::ToolSeparator, &[]), &age])
    } else {
        age
    }
}
fn finding_row(b: &mut Builder, row: &w::FindingRow, words: &Words, times: &mut Times, kind: bool) {
    b.open(Role::Item);
    if words.shell == Shell::Terminal {
        b.text(Run::Plain, &short_row(row, words, times, kind));
    } else {
        severity(b, words, row.severity.clone());
        b.open(Role::Text);
        b.style(look::FINDING_TITLE);
        b.name(&row.title);
        b.text(Run::Plain, &row.title);
        b.close();
        ask::text(b, Role::Text, &when(row, words, times, kind), look::FINDING_WHEN);
    }
    b.close();
}
/// The group's from line on Home.
pub(crate) fn group_from(
    b: &mut Builder,
    root: &Domain,
    group: &Group<'_>,
    words: &Words,
    times: &mut Times,
    across: bool,
) {
    if across && let Some(name) = super::project_name(root.pages().me(root.client()), group.project) {
        ask::text(b, Role::Text, &name, look::CHIP);
        b.text(Run::Plain, b" ");
    }
    chip(b, words, group.severity(), &group_label(group, words));
    let separator = words.say(Word::ToolSeparator, &[]);
    b.text(Run::Plain, if words.shell == Shell::Terminal { &separator } else { b" " });
    b.text(Run::Plain, &group_when(group, words, times));
}
fn group_label(group: &Group<'_>, words: &Words) -> Box<[u8]> {
    let count = u64::try_from(group.rows.len()).expect("group rows bounded");
    if !group.noun.is_empty() {
        words.say(Word::FindingGroupCount, &[Hole::Number(count), Hole::Name(group.noun.clone())])
    } else if count == 1 {
        words.say(Word::FindingGroupOne, &[])
    } else {
        words.say(Word::FindingGroupMany, &[Hole::Number(count)])
    }
}
fn group_when(group: &Group<'_>, words: &Words, times: &mut Times) -> Box<[u8]> {
    let age = times.say(words, TimeForm::Span, group.oldest());
    let age = if group.rows.len() == 1 { age } else { words.say(Word::FindingGroupOldest, &[Hole::Name(age)]) };
    if group.phrase.is_empty() {
        age
    } else {
        bytes::concat(&[&group.phrase, &words.say(Word::ToolSeparator, &[]), &age])
    }
}
pub(crate) fn group_refused(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    need: temper_client_domain::pages::findings::Need<'_>,
) {
    if let Some(refused) = root.pages().needs().findings().group_too_large(need) {
        crate::common::too_large::part(b, words, &words.say(Word::Finding, &[]), refused);
    }
}

pub(crate) fn group_rows(b: &mut Builder, group: &Group<'_>, words: &Words, times: &mut Times) {
    let mut kind = false;
    if let Some(first) = group.rows.first() {
        for row in &group.rows {
            if row.kind != first.kind {
                kind = true;
                break;
            }
        }
    }
    b.open(Role::List);
    b.style(look::FINDING_ROWS);
    for row in &group.rows {
        finding_row(b, row, words, times, kind);
    }
    b.close();
}
pub(crate) fn group_context(b: &mut Builder, asked: &ask::Asked<'_>) {
    if let Some(parsed) = &asked.parsed
        && !parsed.context.is_empty()
    {
        b.open(Role::Paragraph);
        b.style(look::ASK_CONTEXT);
        b.style(look::GROUP_CONTEXT);
        b.name(&parsed.context);
        b.text(Run::Plain, &parsed.context);
        b.close();
    }
}
pub(crate) fn group_short(b: &mut Builder, group: &Group<'_>, words: &Words, times: &mut Times) {
    severity(b, words, group.severity());
    b.text(Run::Plain, &group_label(group, words));
    if words.shell == Shell::Terminal {
        b.text(Run::Plain, &words.say(Word::ToolSeparator, &[]));
        let severity = severity_word(&group.severity());
        b.text(Run::Plain, &words.say(severity, &[]));
    }
    let separator = words.say(Word::ToolSeparator, &[]);
    b.text(Run::Plain, if words.shell == Shell::Terminal { &separator } else { b" " });
    b.text(Run::Plain, &group_when(group, words, times));
}
