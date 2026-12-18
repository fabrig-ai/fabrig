//! One decision for a page of unheard holdings (temper/docs/design/domain/copies/holdings.md, 6).
use super::{Decision, Domain, Env, Limits, forge_route, holdings, news, roster, subscribe};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Map, Queue, Set, Wall, bytes, len_u64, usize_of};
use temper_engine_domain_forge::{
    CopyHoldingKind, HoldingOwner, HoldingState, Topic,
    findings::{HOLDING_RAISE_AFTER, holding_line, holding_next_due, holding_subject},
};

pub(crate) fn pass(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, page: &[HoldingOwner]) {
    let mut signals = Map::uncapped();
    let mut copies = Set::with_capacity(32);
    let mut out = Queue::uncapped();
    for &owner in page {
        let (project, number) = match owner {
            HoldingOwner::Finding { project, number } => (project, number),
            HoldingOwner::Copy { holder, kind } => {
                if let Some(since) = domain.forge.copy_holding_due(holder, kind, env.wall, &mut out) {
                    copies.insert((holder, since, kind)).expect("one key per due copy holding");
                }
                continue;
            }
        };
        let Some(row) = domain.forge.finding(project, number) else { continue };
        if row.pending_ask().is_some() {
            domain.forge.raise_finding_ask(&env.limits.forge, project, number, env.wall, &mut out);
            continue;
        }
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
        if env.wall.as_nanos().saturating_sub(holding.since.as_nanos()) >= HOLDING_RAISE_AFTER {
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
            holding.due = Some(holding_next_due(env.wall));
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
    copy_signals(domain, env, &copies);
}

fn copy_signals(domain: &mut Domain, env: &Env<Limits>, copies: &Set<(u64, Wall, CopyHoldingKind)>) {
    let mut holder = None;
    let mut kinds = List::with_capacity(32);
    for &(task, _, kind) in copies {
        if holder != Some(task) {
            if let Some(previous) = holder {
                signal_copy(domain, env, previous, kinds.as_slice());
            }
            kinds.clear();
            holder = Some(task);
        }
        kinds.push(kind).expect("bounded page of due holdings");
    }
    if let Some(task) = holder {
        signal_copy(domain, env, task, kinds.as_slice());
    }
}

fn signal_copy(domain: &mut Domain, env: &Env<Limits>, holder: u64, kinds: &[CopyHoldingKind]) {
    let topic = Topic::Copy { holder };
    let Some(subscription) = domain.forge.topic_subscriber(holder, &topic) else {
        forge_route::subscribe_copy(domain, env, holder);
        return;
    };
    let mut words = List::uncapped();
    super::append(&mut words, b"You hold ");
    super::append(&mut words, Decimal::of(len_u64(kinds.len())).as_bytes());
    super::append(&mut words, if kinds.len() == 1 { b" item not heard yet: " } else { b" items not heard yet: " });
    for (index, kind) in kinds.iter().enumerate() {
        if index != 0 {
            super::append(&mut words, b", ");
        }
        super::append(&mut words, &kind.subject());
    }
    super::append(&mut words, b".");
    let subscription = subscription.number;
    news(
        domain,
        holder,
        subscription,
        false,
        temper_engine_domain_forge::text::fit(words.as_slice(), usize_of(env.limits.tasks.message_bytes), b"..."),
    );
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

#[cfg(test)]
mod tests {
    use super::signal_words;

    /// `N` finding numbers from `first` on.
    fn numbers<const N: usize>(first: u32) -> [u32; N] {
        let mut page = [first; N];
        for (index, number) in page.iter_mut().enumerate() {
            *number = first.saturating_add(u32::try_from(index).unwrap_or(0));
        }
        page
    }

    #[test]
    fn a_signal_names_every_finding_it_fits_and_cuts_at_a_whole_subject_with_the_omitted_count() {
        assert_eq!(signal_words(1, &[1], 512).as_ref(), b"You hold 1 finding not heard yet: finding 1/1.");
        assert_eq!(
            signal_words(1, &[1, 2], 512).as_ref(),
            b"You hold 2 findings not heard yet: finding 1/1, finding 1/2."
        );
        let page = numbers::<32>(1);
        assert_eq!(
            signal_words(1, &page, 64).as_ref(),
            b"You hold 32 findings not heard yet: finding 1/1, and 31 more."
        );
        let page = numbers::<8>(33);
        assert_eq!(
            signal_words(1, &page, 64).as_ref(),
            b"You hold 8 findings not heard yet: finding 1/33, and 7 more."
        );
    }
}
