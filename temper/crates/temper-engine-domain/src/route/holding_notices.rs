//! Dispatch jig's holding notices to the owner named by their subject.
use super::{Decision, Domain, Env, Limits, copy_hearing, findings, forge_route};
use alloc::boxed::Box;
use jig_domain_contract::topics::HoldingNews;
use skein_lib::{Decimal, Queue, bytes};
use temper_engine_domain_forge::{CopyHoldingKind, REPAIR_HOLDING_PREFIX, SENT_FILE_HOLDING_PREFIX, UNSAVED_DOCUMENTS};

// The temper-owned subjects; anything else belongs to no handler here.
enum Subject {
    Finding { project: u32, number: u32 },
    Copy(CopyHoldingKind),
    WorkLine,
}

pub(super) fn notice(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    (holder, subject, generation): (u64, Box<[u8]>, u64),
    news: HoldingNews,
) {
    match parse(&subject) {
        Some(Subject::Finding { project, number }) => {
            findings::holdings::notice(domain, env, decision, (holder, generation), (project, number), news);
        }
        Some(Subject::Copy(kind)) => {
            let mut out = Queue::uncapped();
            domain.forge.copy_holding_notice(holder, kind, generation, news, &mut out);
            forge_route::outputs(domain, env, decision, &mut out);
        }
        Some(Subject::WorkLine) => copy_hearing::holding_notice(domain, (holder, subject, generation), news),
        None => {}
    }
}

fn parse(subject: &[u8]) -> Option<Subject> {
    if let Some(tail) = subject.strip_prefix(b"finding ") {
        let split = bytes::find(tail, b"/")?;
        let project = u32::try_from(number(tail.get(..split)?)?).ok()?;
        let number = u32::try_from(number(tail.get(split.saturating_add(1)..)?)?).ok()?;
        return Some(Subject::Finding { project, number });
    }
    if subject == UNSAVED_DOCUMENTS {
        return Some(Subject::Copy(CopyHoldingKind::Documents));
    }
    if let Some(tail) = subject.strip_prefix(REPAIR_HOLDING_PREFIX) {
        let change = number(tail)?;
        return if change == 0 { None } else { Some(Subject::Copy(CopyHoldingKind::Repair(change))) };
    }
    if let Some(tail) = subject.strip_prefix(SENT_FILE_HOLDING_PREFIX) {
        let file = number(tail)?;
        return if file == 0 { None } else { Some(Subject::Copy(CopyHoldingKind::SentFile(file))) };
    }
    let line = number(subject.strip_prefix(copy_hearing::WORK_LINE)?)?;
    if line == 0 { None } else { Some(Subject::WorkLine) }
}

fn number(digits: &[u8]) -> Option<u64> {
    let value = bytes::decimal(digits)?;
    if Decimal::of(value).as_bytes() == digits { Some(value) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_work_line_of_a_plain_number_is_a_work_line() {
        for (subject, work_line) in [
            ("work line 1", true),
            ("work line 42", true),
            ("work line 18446744073709551615", true),
            ("work line 0", false),
            ("work line 01", false),
            ("work line +1", false),
            ("work line 1 ", false),
            ("work line ", false),
            ("work line", false),
            ("work line 18446744073709551616", false),
            ("work lines 1", false),
            ("Work line 1", false),
        ] {
            let found = match parse(subject.as_bytes()) {
                Some(Subject::WorkLine) => true,
                Some(Subject::Finding { .. } | Subject::Copy(_)) | None => false,
            };
            assert_eq!(found, work_line, "{subject:?}");
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Owner {
        Finding(u32, u32),
        Copy(CopyHoldingKind),
        WorkLine,
        None,
    }

    fn owner(subject: &[u8]) -> Owner {
        match parse(subject) {
            Some(Subject::Finding { project, number }) => Owner::Finding(project, number),
            Some(Subject::Copy(kind)) => Owner::Copy(kind),
            Some(Subject::WorkLine) => Owner::WorkLine,
            None => Owner::None,
        }
    }

    #[test]
    fn a_holding_subject_names_its_owner_and_a_spelling_that_is_not_the_numbers_names_none() {
        let line = |number: &[u8]| bytes::concat(&[copy_hearing::WORK_LINE, number]);
        let rows: [(&str, Box<[u8]>, Owner); 15] = [
            ("a repair of a change", CopyHoldingKind::Repair(12).subject(), Owner::Copy(CopyHoldingKind::Repair(12))),
            ("a repair of change zero", b"repair of change 0".as_slice().into(), Owner::None),
            ("a repair with a padded number", b"repair of change 012".as_slice().into(), Owner::None),
            ("a repair with no number", b"repair of change ".as_slice().into(), Owner::None),
            ("a repair of a word", b"repair of change x".as_slice().into(), Owner::None),
            ("unsaved documents", CopyHoldingKind::Documents.subject(), Owner::Copy(CopyHoldingKind::Documents)),
            ("a sent file", CopyHoldingKind::SentFile(3).subject(), Owner::Copy(CopyHoldingKind::SentFile(3))),
            ("a sent file zero", bytes::concat(&[SENT_FILE_HOLDING_PREFIX, b"0"]), Owner::None),
            ("a finding", b"finding 2/174".as_slice().into(), Owner::Finding(2, 174)),
            ("a finding with no number", b"finding 2".as_slice().into(), Owner::None),
            ("a finding with a padded number", b"finding 2/07".as_slice().into(), Owner::None),
            ("a work line", line(b"4"), Owner::WorkLine),
            ("a work line zero", line(b"0"), Owner::None),
            ("a subject no handler here owns", b"review".as_slice().into(), Owner::None),
            ("no subject", Box::default(), Owner::None),
        ];
        for (what, subject, expected) in rows {
            assert_eq!(owner(&subject), expected, "{what}");
        }
    }
}
