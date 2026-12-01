//! One decision for a page of unheard findings (temper/docs/design/domain/finding-holdings.md, 8 and 10).
use super::{Decision, Domain, Env, Limits, forge_route, holdings, news, roster, subscribe};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Map, Queue, Wall, bytes, len_u64, usize_of};
use temper_engine_domain_forge::{
    HoldingState,
    findings::{holding_line, holding_subject},
};

const PACE: u64 = 30 * 60 * 1_000_000_000;
const RAISE_AFTER: u64 = 6 * 60 * 60 * 1_000_000_000;

pub(super) fn next_due(now: Wall) -> Wall {
    Wall::from_nanos(now.as_nanos().saturating_add(PACE))
}

pub(crate) fn pass(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, page: &[(u32, u32)]) {
    let mut signals = Map::uncapped();
    let mut out = Queue::uncapped();
    for &(project, number) in page {
        let Some(row) = domain.forge.finding(project, number) else { continue };
        let Some(mut holding) = row.holding.clone() else {
            // Legacy rows are due once, except those left for their routed goal.
            let facts = roster(domain, env, project);
            let row = domain.forge.finding(project, number).expect("legacy finding is kept");
            let recipient =
                if row.escalation.is_none() { holdings::new_recipient(domain, row, facts.as_ref()) } else { None };
            holdings::reassign(domain, env, (project, number), recipient, &mut out);
            continue;
        };
        let Some(task) = holding.holder else { continue };
        let Some(due) = holding.due else { continue };
        if due > env.wall {
            continue;
        }
        if env.wall.as_nanos().saturating_sub(holding.since.as_nanos()) >= RAISE_AFTER {
            holding.due = None;
            holding.raised = true;
        } else {
            match holding.state {
                HoldingState::Blocked => {
                    holding.state = HoldingState::Delivered;
                    let line = holding_line(row);
                    holdings::offer(domain, task, (project, number), holding.generation, line);
                }
                HoldingState::Delivered => group(&mut signals, task, project, number),
                HoldingState::Heard { .. } | HoldingState::Deferred { .. } | HoldingState::Settled => continue,
            }
            holding.due = Some(next_due(env.wall));
        }
        domain.forge.keep_finding_holding(&env.limits.forge, project, number, holding, &mut out);
    }
    forge_route::outputs(domain, env, decision, &mut out);
    // A task holds findings in its own project, which is also the topic's scope.
    for (&(task, project), numbers) in &signals {
        if let Some(subscription) = subscribe(domain, env, decision, task, project) {
            news(
                domain,
                task,
                subscription,
                false,
                signal_words(project, numbers.as_slice(), env.limits.tasks.message_bytes),
            );
        }
    }
}

fn group(groups: &mut Map<(u64, u32), List<u32>>, task: u64, project: u32, number: u32) {
    let key = (task, project);
    if !groups.contains_key(&key) {
        groups.insert(key, List::uncapped()).expect("one group per holder");
    }
    groups.get_mut(&key).expect("group kept").push(number).expect("one subject per due finding");
}

fn signal_words(project: u32, numbers: &[u32], limit: u32) -> Box<[u8]> {
    let mut text = List::uncapped();
    super::append(&mut text, b"You hold ");
    super::append(&mut text, Decimal::of(len_u64(numbers.len())).as_bytes());
    super::append(
        &mut text,
        if numbers.len() == 1 { b" finding not heard yet: " } else { b" findings not heard yet: " },
    );
    let header = text.as_slice().len();
    let limit = usize_of(limit);
    let mut kept = 0;
    let mut prefix = header;
    for (index, &number) in numbers.iter().enumerate() {
        if index != 0 {
            super::append(&mut text, b", ");
        }
        super::append(&mut text, &holding_subject(project, number));
        let end = text.as_slice().len();
        let named = index.saturating_add(1);
        let left = numbers.len().saturating_sub(named);
        if left == 0 && end < limit {
            super::append(&mut text, b".");
            return text.into_boxed();
        }
        let digits = Decimal::of(len_u64(left));
        if end.saturating_add(b", and  more.".len()).saturating_add(digits.as_bytes().len()) <= limit {
            kept = named;
            prefix = end;
        }
    }
    let more = Decimal::of(len_u64(numbers.len().saturating_sub(kept)));
    if kept == 0 {
        // If a bound cannot fit the header and count together, keep as much of the count as it can take.
        let suffix = bytes::concat(&[b"and ", more.as_bytes(), b" more."]);
        if header.saturating_add(suffix.len()) <= limit {
            return bytes::concat(&[text.as_slice().get(..header).expect("signal header"), &suffix]);
        }
        return suffix.get(..suffix.len().min(limit)).expect("bounded count").into();
    }
    bytes::concat(&[text.as_slice().get(..prefix).expect("kept subject prefix"), b", and ", more.as_bytes(), b" more."])
}
