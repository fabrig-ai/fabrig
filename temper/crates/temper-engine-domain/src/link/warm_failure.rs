//! A warm job's task cause, distinct from its operator diagnostic (domain/forge/warm-jobs.md, 5 and 7).
use alloc::boxed::Box;
use jig_domain_link::{JobEnding, JobFailure, JobInvalid, JobRefusal};
use skein_lib::bytes;

const HOOK: &[u8] = b"hook `.temper/hooks/warm`: ";
const UPDATE: &[u8] = b"warm update: ";

pub(super) fn redact(ending: &mut JobEnding) {
    match ending {
        JobEnding::Failed { failure, detail, .. } => {
            *detail = match failure {
                JobFailure::Failed => hook(detail),
                JobFailure::Unprepared(_) => update(detail),
                JobFailure::Deadline
                | JobFailure::Result
                | JobFailure::Unstarted
                | JobFailure::Undelivered(_)
                | JobFailure::Cancelled(_) => Box::new([]),
            };
        }
        JobEnding::Refused(JobRefusal::Invalid(JobInvalid::Start { why })) => {
            *why = bytes::copy_of(b"the warm job could not start");
        }
        JobEnding::Refused(JobRefusal::Untranslated(why)) => {
            *why = bytes::copy_of(b"the warm assignment could not be translated");
        }
        JobEnding::Finished { .. }
        | JobEnding::Refused(
            JobRefusal::Busy
            | JobRefusal::Invalid(JobInvalid::Kind | JobInvalid::Spec | JobInvalid::Deadline | JobInvalid::Grants),
        ) => {}
    }
}

fn hook(detail: &[u8]) -> Box<[u8]> {
    let end = bytes::find(detail, b"\n").unwrap_or(detail.len());
    let line = detail.get(..end).expect("the first line is within the diagnostic");
    let why = line.strip_prefix(HOOK).unwrap_or_default();
    // Neither an arbitrary first line nor tracked file names belong to a task cause.
    let summary = if why.starts_with(b"left tracked files changed: ") {
        b"left tracked files changed"
    } else if matches_summary(why) || numbered(why) {
        why
    } else {
        b"failed"
    };
    bytes::concat(&[HOOK, summary])
}

fn matches_summary(why: &[u8]) -> bool {
    [
        b"missing".as_slice(),
        b"not executable",
        b"invalid command or directory",
        b"process went without an exit",
        b"could not start",
        b"job deadline passed",
        b"job deadline leaves less than the hook's time and 600 s to place the base",
        b"cancelled",
    ]
    .contains(&why)
}

fn numbered(why: &[u8]) -> bool {
    for (prefix, suffix, most) in
        [(b"exited ".as_slice(), b"".as_slice(), 10), (b"signal ", b"", 10), (b"ran past its ", b" s", 20)]
    {
        if let Some(digits) = why.strip_prefix(prefix)
            && let Some(digits) = digits.strip_suffix(suffix)
            && !digits.is_empty()
            && digits.len() <= most
        {
            for digit in digits {
                if !digit.is_ascii_digit() {
                    return false;
                }
            }
            return true;
        }
    }
    false
}

fn update(detail: &[u8]) -> Box<[u8]> {
    if let Some(why) = detail.strip_prefix(UPDATE) {
        for step in [
            b"admission refused".as_slice(),
            b"store",
            b"look",
            b"copy",
            b"make",
            b"check out",
            b"contents",
            b"check",
            b"pack",
            b"place",
            b"discard",
            b"retire",
        ] {
            if let Some(tail) = why.strip_prefix(step)
                && tail.starts_with(b": ")
            {
                return bytes::concat(&[UPDATE, step, b" failed"]);
            }
        }
    }
    bytes::concat(&[UPDATE, b"could not prepare the base"])
}
