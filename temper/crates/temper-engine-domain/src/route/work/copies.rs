//! Admit a copy-holding start before creating its task (temper/docs/design/domain/copies/README.md, 5).
use super::{Domain, Refusal, forge, tasks};
use alloc::boxed::Box;
use skein_lib::{Decimal, List};

pub(super) fn holds_copy(domain: &Domain, recipe: &tasks::Recipe) -> bool {
    for symbol in &recipe.template.resources {
        if symbol.connector == domain.config.forge_connector && symbol.symbol == forge::COPY_SYMBOL {
            return true;
        }
    }
    false
}

pub(super) fn admit(domain: &Domain, project: u32, person: u64) -> Result<(), Refusal> {
    let (_, cap) = domain.forge.copy_bounds(project);
    let mut holders = List::uncapped();
    for task in &domain.forge.copy_holders(project, domain.limits.forge.name_bytes) {
        if owned_by(task, person) {
            holders.push(task.task).expect("one entry per live copy holder");
        }
    }
    if holders.len() < u32::from(cap) { Ok(()) } else { Err(Refusal::Words(cap_words(project, cap, &holders))) }
}

fn cap_words(project: u32, cap: u16, holders: &List<u64>) -> Box<[u8]> {
    use forge::routing::append;
    let mut reason = List::with_capacity(temper_client_protocol_wire::v1::CEILINGS.work_refused_words);
    append(&mut reason, b"you have ");
    append(&mut reason, Decimal::of(u64::from(holders.len())).as_bytes());
    append(&mut reason, b" live copies in project ");
    append(&mut reason, Decimal::of(u64::from(project)).as_bytes());
    append(&mut reason, b", at most ");
    append(&mut reason, Decimal::of(u64::from(cap)).as_bytes());
    append(&mut reason, b": tasks ");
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

fn owned_by(task: &tasks::RunContext, person: u64) -> bool {
    match task.requester {
        tasks::Party::Person(owner) => owner == person,
        tasks::Party::Task(_) => {
            let Some(root) = task.lineage.last() else { return false };
            root.requester == tasks::Party::Person(person)
        }
        tasks::Party::Deployment { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_cap_refusal_names_whole_numbers_and_counts_the_rest() {
        const CAP: u16 = 1_024;
        // With 20 digits apiece, 206 numbers and the omitted count fit; 207 do not.
        const LISTED: u32 = 206;
        let first =
            u64::MAX.checked_sub(u64::from(CAP).checked_sub(1).expect("positive cap")).expect("fixture task numbers");
        let mut holders = List::with_capacity(u32::from(CAP));
        for task in first..=u64::MAX {
            holders.push(task).expect("one entry per holder");
        }
        let report = cap_words(3, CAP, &holders);
        assert!(report.len() <= 4_608);
        let mut remaining = report
            .strip_prefix(b"you have 1024 live copies in project 3, at most 1024: tasks ")
            .expect("copy cap context");
        for i in 0..LISTED {
            if i != 0 {
                remaining = remaining.strip_prefix(b", ").expect("separator");
            }
            let number = Decimal::of(*holders.get(i).expect("fixture holder"));
            remaining = remaining.strip_prefix(number.as_bytes()).expect("whole task number in order");
        }
        assert_eq!(remaining, b" and 818 more");
    }
}
