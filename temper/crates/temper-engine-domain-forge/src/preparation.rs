//! The worker's per-member prepare outcomes (domain/landing-prepare.md, 1.2).
use alloc::boxed::Box;
use skein_json::{Kind, document::Document};
use skein_lib::List;
use temper_engine_domain_forge_landing::{Combine, Outcome};

const SAMPLE_PATHS: u32 = 8;
const PATH_BYTES: usize = 4096;
const REPORT_BYTES: u32 = 8192;

pub use temper_engine_domain_forge_vocabulary::preparation::{HooksLeft, Prepared, Settlement};

#[must_use]
pub fn outcomes(bytes: &[u8], members: u32) -> Option<Box<[Prepared]>> {
    let mut result = List::with_capacity(members);
    for reported in report(bytes, members)?.into_boxed() {
        result.push(reported.prepared).ok()?;
    }
    Some(result.into_boxed())
}

pub(crate) struct Reported {
    pub(crate) prepared: Prepared,
    pub(crate) by: Option<Combine>,
}

pub(crate) fn report(bytes: &[u8], members: u32) -> Option<List<Reported>> {
    let length = u32::try_from(bytes.len()).ok()?;
    let limits = skein_json::tokenizer::Limits { depth: 8, string: length, number: 20, chunk: 256, length };
    let document =
        skein_json::parse(bytes, &limits, &skein_json::document::Limits { tokens: length, text: length }).ok()?;
    let mut result: List<Reported> = List::with_capacity(members);
    for name in [b"combined".as_slice(), b"conflicts"] {
        let Some(array) = document.member(0, name) else { continue };
        if document.token(array)?.kind != Kind::ArrayStart {
            return None;
        }
        let end = document.value_end(array)?.checked_sub(1)?;
        let start = array.checked_add(1)?;
        let mut cursor = start;
        for at in start..end {
            if at != cursor {
                continue;
            }
            let token = document.token(document.member(at, b"member")?)?;
            if token.kind != Kind::Number {
                return None;
            }
            let member = skein_lib::bytes::decimal(document.text(token)?)?;
            let member = u16::try_from(member.checked_sub(1)?).ok()?;
            if u32::from(member) >= members {
                return None;
            }
            let mut files = List::with_capacity(length);
            let mut settled = None;
            let mut left = None;
            let mut by = None;
            let outcome = if name == b"combined" {
                if let Some(at) = document.member(at, b"settled") {
                    settled = Some(settlement(&document, at)?);
                }
                by = Some(match text(&document, at, b"by")?.as_ref() {
                    b"merge" => Combine::Merge,
                    b"squash" => Combine::Squash,
                    _ => return None,
                });
                Outcome::Combined
            } else {
                if document.member(at, b"left").is_some() {
                    left = Some(hooks_left(&text(&document, at, b"left")?)?);
                }
                let array = document.member(at, b"files")?;
                if document.token(array)?.kind != Kind::ArrayStart {
                    return None;
                }
                for at in array.checked_add(1)?..document.value_end(array)?.checked_sub(1)? {
                    let value = document.token(at)?;
                    if value.kind != Kind::String {
                        return None;
                    }
                    if !files.is_empty() {
                        append(&mut files, b", ")?;
                    }
                    append(&mut files, document.text(value)?)?;
                }
                match text(&document, at, b"with")?.as_ref() {
                    b"branch" => Outcome::Conflict,
                    b"member" => Outcome::EarlierConflict,
                    _ => return None,
                }
            };
            for prior in &result {
                if prior.prepared.member == member {
                    return None;
                }
            }
            let prepared = Prepared { member, outcome, files: files.into_boxed(), settled, left };
            result.push(Reported { prepared, by }).ok()?;
            cursor = document.value_end(at)?;
        }
    }
    if result.is_empty() {
        return None;
    }
    Some(result)
}

fn settlement(document: &Document, at: u32) -> Option<Settlement> {
    let earlier = match text(document, at, b"with")?.as_ref() {
        b"branch" => false,
        b"member" => true,
        _ => return None,
    };
    let count = document.token(document.member(at, b"count")?)?;
    if count.kind != Kind::Number {
        return None;
    }
    let count = u32::try_from(skein_lib::bytes::decimal(document.text(count)?)?).ok()?;
    let mut cut = match document.token(document.member(at, b"cut")?)?.kind {
        Kind::True => true,
        Kind::False => false,
        Kind::ObjectStart
        | Kind::ObjectEnd
        | Kind::ArrayStart
        | Kind::ArrayEnd
        | Kind::Key
        | Kind::String
        | Kind::Number
        | Kind::Null
        | Kind::Long => return None,
    };
    let array = document.member(at, b"files")?;
    if document.token(array)?.kind != Kind::ArrayStart {
        return None;
    }
    let mut files = List::with_capacity(SAMPLE_PATHS);
    for at in array.checked_add(1)?..document.value_end(array)?.checked_sub(1)? {
        let token = document.token(at)?;
        if token.kind != Kind::String {
            return None;
        }
        let path = document.text(token)?;
        if path.len() > PATH_BYTES {
            return None;
        }
        if files.len() == SAMPLE_PATHS {
            cut = true;
        } else {
            files.push(Box::from(path)).ok()?;
        }
    }
    Some(Settlement { earlier, count, files: files.into_boxed(), cut })
}

fn hooks_left(word: &[u8]) -> Option<HooksLeft> {
    match word {
        b"left" => Some(HooksLeft::Left),
        b"none" => Some(HooksLeft::None),
        b"failed" => Some(HooksLeft::Failed),
        b"time" => Some(HooksLeft::Time),
        b"deadline" => Some(HooksLeft::Deadline),
        _ => None,
    }
}

fn text(document: &Document, object: u32, name: &[u8]) -> Option<Box<[u8]>> {
    let token = document.token(document.member(object, name)?)?;
    if token.kind != Kind::String {
        return None;
    }
    Some(Box::from(document.text(token)?))
}

fn append(list: &mut List<u8>, bytes: &[u8]) -> Option<()> {
    for byte in bytes {
        list.push(*byte).ok()?;
    }
    Some(())
}

/// Keep each leaving member's words beside the current job or turn diagnostic.
pub(crate) fn remember(prior: &[u8], incoming: &[u8], members: u32) -> Box<[u8]> {
    remember_report(prior, incoming, members, true)
}

/// A changed round keeps departed members' conflict words, never the old delivery report.
pub(crate) fn next_round(prior: &[u8], members: u32) -> Box<[u8]> {
    remember_report(prior, b"", members, false)
}

fn remember_report(prior: &[u8], incoming: &[u8], members: u32, retain_combined: bool) -> Box<[u8]> {
    let old = report(prior, members).unwrap_or(List::with_capacity(0));
    let new = report(incoming, members);
    let mut kept = List::with_capacity(members);
    let mut combinations = List::with_capacity(members);
    for member in 0..members {
        let mut found = None;
        for entry in &old {
            if u32::from(entry.prepared.member) == member {
                found = Some(entry);
            }
        }
        if let Some(new) = &new {
            for entry in new {
                if u32::from(entry.prepared.member) == member {
                    found = Some(entry);
                }
            }
        }
        if let Some(found) = found {
            if let Some(by) = found.by {
                if retain_combined {
                    combinations.push((&found.prepared, by)).expect("one combination per member");
                }
            } else {
                kept.push(&found.prepared).expect("one outcome per member");
            }
        }
    }
    if kept.is_empty() && combinations.is_empty() {
        return Box::from(incoming);
    }
    let failure = if new.is_some() { Box::from([]) } else { failure(incoming) };
    let limits = skein_json::writer::Limits { depth: 6, length: REPORT_BYTES };
    for fit in [Fit::Full, Fit::Notes, Fit::All] {
        let mut measure = skein_json::writer::Encoder::measure(&limits);
        encode(&mut measure, kept.as_slice(), combinations.as_slice(), &failure, fit);
        if let Ok(length) = measure.measured() {
            let mut json = skein_json::writer::Encoder::write(length, &limits);
            encode(&mut json, kept.as_slice(), combinations.as_slice(), &failure, fit);
            return json.finish();
        }
    }
    unreachable!("compact diagnostics reserve six escaped bytes per input byte")
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fit {
    Full,
    Notes,
    All,
}

fn encode(
    json: &mut skein_json::writer::Encoder,
    kept: &[&Prepared],
    combined: &[(&Prepared, Combine)],
    failure: &[u8],
    fit: Fit,
) {
    // Reserve fixed syntax (at most 110 bytes per member) before sharing room among variable fields.
    let members = kept.len().saturating_add(combined.len());
    let fields = members.saturating_add(1);
    let room = 7680_usize.saturating_sub(members.saturating_mul(110)).checked_div(fields).expect("nonzero fields");
    let notes_room = room.checked_div(6).expect("escape width");
    json.object_start();
    if !combined.is_empty() {
        json.key(b"combined");
        json.array_start();
        for (report, by) in combined {
            json.object_start();
            json.key(b"member");
            json.unsigned(u64::from(report.member).checked_add(1).expect("member position"));
            json.key(b"by");
            json.string(match by {
                Combine::Merge => b"merge",
                Combine::Squash => b"squash",
            });
            if let Some(settled) = &report.settled {
                encode_settlement(json, settled, if fit == Fit::All { Some(room) } else { None });
            }
            json.object_end();
        }
        json.array_end();
    }
    json.key(b"conflicts");
    json.array_start();
    for outcome in kept {
        json.object_start();
        json.key(b"member");
        json.unsigned(u64::from(outcome.member).checked_add(1).expect("member position"));
        json.key(b"with");
        json.string(match outcome.outcome {
            Outcome::Conflict => b"branch",
            Outcome::EarlierConflict => b"member",
            Outcome::Combined => unreachable!("only conflicts retained"),
        });
        json.key(b"files");
        json.array_start();
        if fit == Fit::Full {
            json.string(&outcome.files);
        } else {
            json.string(&crate::text::fit(&outcome.files, notes_room, b"..."));
        }
        json.array_end();
        json.key(b"cut");
        json.boolean(fit != Fit::Full);
        if let Some(left) = outcome.left {
            json.key(b"left");
            json.string(match left {
                HooksLeft::Left => b"left",
                HooksLeft::None => b"none",
                HooksLeft::Failed => b"failed",
                HooksLeft::Time => b"time",
                HooksLeft::Deadline => b"deadline",
            });
        }
        json.object_end();
    }
    json.array_end();
    json.key(b"failure");
    if fit == Fit::Full {
        json.string(failure);
    } else {
        json.string(&crate::text::fit(failure, notes_room, b"..."));
    }
    json.object_end();
}
fn encode_settlement(json: &mut skein_json::writer::Encoder, settled: &Settlement, mut room: Option<usize>) {
    json.key(b"settled");
    json.object_start();
    json.key(b"with");
    json.string(if settled.earlier { b"member" } else { b"branch" });
    json.key(b"count");
    json.unsigned(u64::from(settled.count));
    json.key(b"files");
    json.array_start();
    let mut cut = settled.cut;
    for path in &settled.files {
        if let Some(bytes) = room {
            let cost = path.len().saturating_mul(6).saturating_add(3);
            let Some(left) = bytes.checked_sub(cost) else {
                cut = true;
                break;
            };
            room = Some(left);
        }
        json.string(path);
    }
    json.array_end();
    json.key(b"cut");
    json.boolean(cut);
    json.object_end();
}
pub(crate) fn failure(bytes: &[u8]) -> Box<[u8]> {
    let Ok(length) = u32::try_from(bytes.len()) else { return Box::from(bytes) };
    let limits = skein_json::tokenizer::Limits { depth: 8, string: length, number: 20, chunk: 256, length };
    let Ok(document) =
        skein_json::parse(bytes, &limits, &skein_json::document::Limits { tokens: length, text: length })
    else {
        return Box::from(bytes);
    };
    if let Some(words) = text(&document, 0, b"failure") {
        return words;
    }
    if document.member(0, b"conflicts").is_some() || document.member(0, b"combined").is_some() {
        return Box::new([]);
    }
    Box::from(bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_workers_settlement_and_left_survive_a_retained_report_read() {
        let result = br#"{"combined":[{"member":1,"by":"merge"},{"member":2,"by":"merge","settled":{"with":"branch","count":1,"files":["FILE"],"cut":false}}],"conflicts":[{"member":3,"with":"branch","files":["OTHER"],"cut":false,"left":"left"}]}"#;
        let read = outcomes(result, 3).expect("worker's report");
        assert_eq!(read.len(), 3);
        assert_eq!(
            read[0],
            Prepared { member: 0, outcome: Outcome::Combined, files: Box::new([]), settled: None, left: None }
        );
        assert_eq!(
            read[1],
            Prepared {
                member: 1,
                outcome: Outcome::Combined,
                files: Box::new([]),
                left: None,
                settled: Some(Settlement {
                    earlier: false,
                    count: 1,
                    files: Box::new([b"FILE".as_slice().into()]),
                    cut: false
                }),
            }
        );
        assert_eq!(
            read[2],
            Prepared {
                member: 2,
                outcome: Outcome::Conflict,
                files: b"OTHER".as_slice().into(),
                settled: None,
                left: Some(HooksLeft::Left),
            }
        );
        let retained = remember(b"", result, 3);
        let retained = remember(&retained, b"push refused", 3);
        assert_eq!(outcomes(&retained, 3), Some(read.clone()));
        assert_eq!(outcomes(&next_round(&retained, 3), 3).as_deref(), Some(&read[2..]));
    }

    #[test]
    fn prepare_conflicts_read_each_hooks_left_reason_or_no_reason() {
        let result = br#"{"conflicts":[{"member":1,"with":"branch","files":[],"cut":false,"left":"left"},{"member":2,"with":"branch","files":[],"cut":false,"left":"none"},{"member":3,"with":"branch","files":[],"cut":false,"left":"failed"},{"member":4,"with":"branch","files":[],"cut":false,"left":"time"},{"member":5,"with":"branch","files":[],"cut":false,"left":"deadline"},{"member":6,"with":"branch","files":[],"cut":false}]}"#;
        let read = outcomes(result, 6).expect("conflicts");
        assert_eq!(read.len(), 6);
        for (entry, expected) in read.iter().zip([
            Some(HooksLeft::Left),
            Some(HooksLeft::None),
            Some(HooksLeft::Failed),
            Some(HooksLeft::Time),
            Some(HooksLeft::Deadline),
            None,
        ]) {
            assert_eq!(entry.left, expected);
        }
        assert_eq!(outcomes(&remember(b"", result, 6), 6), Some(read));
    }

    #[test]
    fn malformed_hook_outcomes_refuse_the_report() {
        for result in [
            br#"{"combined":[{"member":1,"by":"merge","settled":null}]}"#.as_slice(),
            br#"{"combined":[{"member":1,"by":"merge","settled":{"with":"other","count":1,"files":[],"cut":true}}]}"#,
            br#"{"combined":[{"member":1,"by":"merge","settled":{"with":"branch","count":"1","files":[],"cut":true}}]}"#,
            br#"{"combined":[{"member":1,"by":"merge","settled":{"with":"branch","count":1,"files":[7],"cut":false}}]}"#,
            br#"{"combined":[{"member":1,"by":"merge","settled":{"with":"branch","count":1,"files":[],"cut":"true"}}]}"#,
            br#"{"conflicts":[{"member":1,"with":"branch","files":[],"cut":true,"left":false}]}"#,
            br#"{"conflicts":[{"member":1,"with":"branch","files":[],"cut":true,"left":"unknown"}]}"#,
        ] {
            assert_eq!(outcomes(result, 1), None, "{result:?}");
        }
    }

    #[test]
    fn a_settlement_keeps_only_the_first_eight_paths_and_marks_the_cut() {
        let result = br#"{"combined":[{"member":1,"by":"squash","settled":{"with":"member","count":8,"files":["a","b","c","d","e","f","g","h"],"cut":false}},{"member":2,"by":"merge","settled":{"with":"branch","count":9,"files":["a","b","c","d","e","f","g","h","i"],"cut":false}},{"member":3,"by":"merge","settled":{"with":"branch","count":9,"files":[],"cut":true}}]}"#;
        let read = outcomes(result, 3).expect("settlements");
        let at_bound = read[0].settled.as_ref().expect("eight paths");
        assert!(at_bound.earlier);
        assert_eq!(at_bound.count, 8);
        assert!(!at_bound.cut);
        assert_eq!(
            at_bound.files.as_ref(),
            [
                b"a".as_slice().into(),
                b"b".as_slice().into(),
                b"c".as_slice().into(),
                b"d".as_slice().into(),
                b"e".as_slice().into(),
                b"f".as_slice().into(),
                b"g".as_slice().into(),
                b"h".as_slice().into(),
            ]
        );
        let over = read[1].settled.as_ref().expect("nine paths");
        assert_eq!(over.count, 9);
        assert!(over.cut);
        assert_eq!(over.files, at_bound.files);
        assert!(read[2].settled.as_ref().expect("worker cut").cut);
    }

    #[test]
    fn compact_reports_keep_the_settlement_and_left_even_when_paths_do_not_fit() {
        const MEMBERS: u32 = 4;
        const LONG_PATH: &[u8] = &[b'x'; 3600];
        let mut retained = Box::from(
            br#"{"conflicts":[{"member":4,"with":"member","files":["OTHER"],"cut":false,"left":"deadline"}]}"#
                .as_slice(),
        );
        for (index, member) in [b"1", b"2", b"3"].into_iter().enumerate() {
            let mut result = List::with_capacity(4096);
            for part in [
                br#"{"combined":[{"member":"#.as_slice(),
                member,
                br#", "by":"merge","settled":{"with":"member","count":2,"files":["short",""#,
                LONG_PATH,
                br#""],"cut":false}}]}"#,
            ] {
                append(&mut result, part).expect("report fits the worker's bound");
            }
            let result = result.into_boxed();
            retained = remember(&retained, &result, MEMBERS);
            let read = outcomes(&retained, MEMBERS).expect("retained partial reports");
            assert_eq!(read.len(), index + 2, "retaining member {member:?}");
        }
        assert!(retained.len() <= usize::try_from(REPORT_BYTES).unwrap());
        let read = outcomes(&retained, MEMBERS).expect("retained partial reports");
        for member in &read[..3] {
            let settled = member.settled.as_ref().expect("retained settlement");
            assert_eq!((settled.earlier, settled.count, settled.cut, settled.files.len()), (true, 2, true, 1));
            assert_eq!(settled.files[0].as_ref(), b"short");
        }
        assert_eq!(read[3].files.as_ref(), b"OTHER");
        assert_eq!(read[3].left, Some(HooksLeft::Deadline));
    }

    #[test]
    fn a_later_prepare_or_turn_diagnostic_keeps_each_members_conflict_words() {
        let first = br#"{"combined":[{"member":1,"by":"merge"}],"conflicts":[{"member":2,"with":"member","files":["quoted\"path","comma,path"],"cut":false}]}"#;
        let second = br#"{"combined":[{"member":3,"by":"squash"}]}"#;
        let saved = remember(first, second, 3);
        let saved = remember(&saved, b"push refused", 3);
        assert_eq!(failure(&saved).as_ref(), b"push refused");
        let conflicts = outcomes(&saved, 3).expect("retained outcomes");
        assert_eq!(conflicts.len(), 3);
        let report = report(&saved, 3).expect("report");
        assert_eq!(report.get(0).unwrap().by, Some(Combine::Merge));
        assert_eq!(report.get(1).unwrap().by, Some(Combine::Squash));
        let conflict = conflicts.get(2).expect("retained conflict");
        assert_eq!(conflict.member, 1);
        assert_eq!(conflict.outcome, Outcome::EarlierConflict);
        assert_eq!(conflict.files.as_ref(), b"quoted\"path, comma,path");
        let cleared = remember(&saved, b"", 3);
        assert!(failure(&cleared).is_empty());
        assert_eq!(outcomes(&cleared, 3).expect("kept conflict")[2].files, conflict.files);
        assert!(outcomes(br#"{"conflicts":[]}"#, 3).is_none());
        assert!(outcomes(br#"{"combined":[{"member":4,"by":"merge"}]}"#, 3).is_none());
    }
}
