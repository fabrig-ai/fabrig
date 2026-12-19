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
            assert_eq!(matches!(parse(subject.as_bytes()), Some(Subject::WorkLine)), work_line, "{subject:?}");
        }
    }
}
