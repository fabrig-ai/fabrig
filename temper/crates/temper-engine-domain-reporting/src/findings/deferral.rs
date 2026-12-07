//! Words for a finding's named deferral refusal (temper/docs/design/domain/finding-holdings.md, 6).
use alloc::boxed::Box;
use jig_domain_contract::ops::DeferralRefusal;
use skein_lib::{Decimal, bytes};

#[must_use]
pub fn refusal_words(subject: &[u8], why: DeferralRefusal) -> Box<[u8]> {
    const REFUSED: &[u8] = b"Refused: ";
    match why {
        DeferralRefusal::NotOpen { .. } => bytes::concat(&[REFUSED, subject, b" is not open"]),
        DeferralRefusal::NotHeld { .. } | DeferralRefusal::HoldingNotHeld => {
            bytes::concat(&[REFUSED, subject, b" is not held by this task; only its current holder defers it"])
        }
        DeferralRefusal::Words => bytes::concat(&[REFUSED, b"a deferral's words are 1 to 200 bytes on one line"]),
        DeferralRefusal::Answer { question } => {
            let q = Decimal::of(question);
            bytes::concat(&[
                REFUSED,
                b"until answer ",
                q.as_bytes(),
                b": ",
                q.as_bytes(),
                b" is no open question of this task's",
            ])
        }
        DeferralRefusal::Task { task } => bytes::concat(&[
            REFUSED,
            b"until task ",
            Decimal::of(task).as_bytes(),
            b": its end cannot be watched from here",
        ]),
        DeferralRefusal::TaskNotWork { task } => {
            let t = Decimal::of(task);
            bytes::concat(&[
                REFUSED,
                b"until task ",
                t.as_bytes(),
                b": ",
                t.as_bytes(),
                b" is not part of this task's work",
            ])
        }
        DeferralRefusal::AtNotAllowed => {
            bytes::concat(&[REFUSED, b"until at: a deferral waits for an answer or a task's end, never a time"])
        }
        DeferralRefusal::AtPast => bytes::concat(&[REFUSED, b"until at: the time is not after now"]),
        DeferralRefusal::AtHorizon { horizon } => bytes::concat(&[
            REFUSED,
            b"until at: the time is more than six hours ahead, past ",
            Decimal::of(horizon).as_bytes(),
        ]),
        DeferralRefusal::Circle { .. } => {
            bytes::concat(&[REFUSED, b"deferring ", subject, b" so would close a circle of deferrals"])
        }
        DeferralRefusal::ConditionRoom => bytes::concat(&[REFUSED, b"no room for the deferral's watch or timer"]),
        DeferralRefusal::NoBound { .. } | DeferralRefusal::AtBound { .. } | DeferralRefusal::AtStall { .. } => {
            unreachable!("connector holdings have no bound")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DeferralRefusal, refusal_words};

    #[test]
    fn condition_refusals_do_not_claim_missing_watch_details() {
        let subject = b"finding 2/1";
        assert_eq!(
            refusal_words(subject, DeferralRefusal::Task { task: 3 }).as_ref(),
            b"Refused: until task 3: its end cannot be watched from here"
        );
        assert_eq!(
            refusal_words(subject, DeferralRefusal::ConditionRoom).as_ref(),
            b"Refused: no room for the deferral's watch or timer"
        );
    }
}
