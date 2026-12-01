//! Dispatch jig's holding notices to the owner named by their subject.
use super::{Decision, Domain, Env, Limits, copy_hearing, findings};
use alloc::boxed::Box;
use jig_domain_contract::topics::HoldingNews;
use skein_lib::{Decimal, bytes};

// The temper-owned subjects; anything else belongs to no handler here.
enum Subject {
    Finding { project: u32, number: u32 },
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
    let line = number(subject.strip_prefix(copy_hearing::WORK_LINE)?)?;
    if line == 0 { None } else { Some(Subject::WorkLine) }
}

fn number(digits: &[u8]) -> Option<u64> {
    let value = bytes::decimal(digits)?;
    if Decimal::of(value).as_bytes() == digits { Some(value) } else { None }
}
