//! The copy admission refusal text (temper/docs/design/domain/copies/README.md, 5).
use alloc::boxed::Box;
use skein_lib::{Decimal, List};
use temper_engine_domain_forge_vocabulary::routing::append;

#[must_use]
pub fn cap_words(project: u32, cap: u16, holders: &List<u64>, bound: u32) -> Box<[u8]> {
    let mut reason = List::with_capacity(bound);
    append(&mut reason, b"you have ");
    append(&mut reason, Decimal::of(u64::from(holders.len())).as_bytes());
    append(&mut reason, b" live copies in project ");
    append(&mut reason, Decimal::of(u64::from(project)).as_bytes());
    append(&mut reason, b", at most ");
    append(&mut reason, Decimal::of(u64::from(cap)).as_bytes());
    append(&mut reason, b" (forge.live_copies_per_person): tasks ");
    let mut remaining = holders.len();
    let mut all = 0_u64;
    for &task in holders {
        let digits = Decimal::of(task);
        all = all.saturating_add(skein_lib::len_u64(digits.as_bytes().len()).saturating_add(2));
    }
    let cut = all.saturating_sub(2) > u64::from(reason.room());
    for &task in holders {
        let number = Decimal::of(task);
        let separator = if remaining == holders.len() { b"".as_slice() } else { b", ".as_slice() };
        let next = remaining.checked_sub(1).expect("one entry per holder");
        let next_count = Decimal::of(u64::from(next));
        let tail = if cut { skein_lib::len_u64(next_count.as_bytes().len()).saturating_add(10) } else { 0 };
        let bytes = skein_lib::len_u64(number.as_bytes().len().saturating_add(separator.len()));
        if bytes.saturating_add(tail) > u64::from(reason.room()) {
            break;
        }
        append(&mut reason, separator);
        append(&mut reason, number.as_bytes());
        remaining = next;
    }
    if remaining != 0 {
        append(&mut reason, b" and ");
        append(&mut reason, Decimal::of(u64::from(remaining)).as_bytes());
        append(&mut reason, b" more");
    }
    reason.into_boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_cap_refusal_names_whole_numbers_and_counts_the_rest() {
        const CAP: u16 = 1_024;
        const BOUND: u32 = 4_608;
        // With 20 digits apiece, 204 numbers and the omitted count fit; 205 do not.
        const LISTED: u32 = 204;
        let first =
            u64::MAX.checked_sub(u64::from(CAP).checked_sub(1).expect("positive cap")).expect("fixture task numbers");
        let mut holders = List::with_capacity(u32::from(CAP));
        for task in first..=u64::MAX {
            holders.push(task).expect("one entry per holder");
        }
        let report = cap_words(3, CAP, &holders, BOUND);
        assert!(report.len() <= skein_lib::usize_of(BOUND));
        let mut remaining = report
            .strip_prefix(
                b"you have 1024 live copies in project 3, at most 1024 (forge.live_copies_per_person): tasks ",
            )
            .expect("copy cap context");
        for i in 0..LISTED {
            if i != 0 {
                remaining = remaining.strip_prefix(b", ").expect("separator");
            }
            let number = Decimal::of(*holders.get(i).expect("fixture holder"));
            remaining = remaining.strip_prefix(number.as_bytes()).expect("whole task number in order");
        }
        assert_eq!(remaining, b" and 820 more");
    }
}
