//! The task's retained connector holdings.
use alloc::boxed::Box;
use jig_domain_brief::{HoldingLine, Holdings};
use jig_domain_tasks as tasks;
use skein_lib::{Decimal, List, Map, Wall, bytes};

pub(crate) fn section(holdings: &[tasks::ConnectorHolding], limit: u32) -> Option<Holdings> {
    if holdings.is_empty() {
        return None;
    }
    let room = u32::try_from(holdings.len()).expect("bounded connector holdings");
    let mut ordered = Map::with_capacity(room);
    let mut deferred = 0_u64;
    let mut earliest = None;
    for holding in holdings {
        if let Some(deferral) = &holding.state.deferral
            && deferral.met.is_none()
        {
            let due = by_time(deferral);
            deferred = deferred.checked_add(1).expect("bounded deferral count");
            earliest = Some(earliest.unwrap_or(due).min(due));
        } else {
            ordered
                .insert((holding.started, holding.connector, holding.subject.as_ref()), holding)
                .expect("one line per holding");
        }
    }
    let deferred = match earliest {
        Some(at) => bytes::concat(&[
            Decimal::of(deferred).as_bytes(),
            b" deferred; the next is due by Unix-epoch ns ",
            Decimal::of(at.as_nanos()).as_bytes(),
            b".\n",
        ]),
        None => Box::new([]),
    };
    let mut lines = List::with_capacity(ordered.len());
    for (_, holding) in &ordered {
        lines.push(line(holding)).expect("measured connector holdings");
    }
    Some(Holdings { lines: lines.into_boxed(), deferred, limit })
}

fn by_time(deferral: &tasks::Deferral) -> Wall {
    match deferral.until {
        tasks::DeferUntil::At { at } => at,
        tasks::DeferUntil::Answer { .. } | tasks::DeferUntil::Task { .. } => {
            Wall::from_nanos(deferral.since.as_nanos().saturating_add(tasks::DEFERRAL_HORIZON.as_nanos()))
        }
    }
}

fn line(holding: &tasks::ConnectorHolding) -> HoldingLine {
    let (mark, offer) = if holding.state.deferral.is_some() {
        (b" (your deferral is met)".as_slice(), None)
    } else if holding.state.heard.is_some() {
        (b" (heard; settle it or defer it)".as_slice(), None)
    } else {
        (b"".as_slice(), holding.entry)
    };
    HoldingLine { text: bytes::concat(&[&holding.subject, mark, b": ", &holding.line, b"\n"]), offer }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUDGET: u32 = crate::CoreBriefBudgets::HOLDINGS_BYTES;
    const OWNER: u16 = 2;
    const ATTEMPT: u32 = 8;
    const OFFER: u64 = 10;
    const MET: u64 = 11;
    const TIMED_END: Wall = Wall::from_nanos(1_764_600_000_000_000_000);

    fn holding(subject: &[u8], line: &[u8], started: u64, state: tasks::HoldingState) -> tasks::ConnectorHolding {
        let entry = if state.heard.is_none() && state.deferral.is_none() { Some(OFFER) } else { None };
        tasks::ConnectorHolding {
            connector: OWNER,
            subject: subject.into(),
            generation: 1,
            started: Wall::from_nanos(started),
            line: line.into(),
            wakes: true,
            state,
            entry,
        }
    }

    fn deferred(until: tasks::DeferUntil, met: Option<u64>) -> tasks::HoldingState {
        tasks::HoldingState {
            deferral: Some(tasks::Deferral {
                until,
                words: b"waiting for the report".as_slice().into(),
                since: TIMED_END,
                attempt: ATTEMPT,
                condition: None,
                met,
            }),
            ..tasks::HoldingState::EMPTY
        }
    }

    #[test]
    fn holdings_print_oldest_first_with_status_and_earliest_due() {
        const WAITED_TASK: u64 = 42;
        let timed = tasks::DeferUntil::At { at: TIMED_END };
        let held = [
            holding(b"met", b"Act on the report", 2, deferred(timed, Some(MET))),
            holding(b"b", b"Read the report", 2, tasks::HoldingState::EMPTY),
            holding(
                b"unmet-task",
                b"Wait for the report",
                0,
                deferred(tasks::DeferUntil::Task { task: WAITED_TASK }, None),
            ),
            holding(
                b"owed",
                b"Discuss the report",
                0,
                tasks::HoldingState {
                    heard: Some(tasks::Heard { at: TIMED_END, attempt: ATTEMPT }),
                    ..tasks::HoldingState::EMPTY
                },
            ),
            holding(b"unmet-time", b"Wait for the meeting", 1, deferred(timed, None)),
        ];
        let shown = section(&held, BUDGET).expect("holdings section").render(BUDGET).expect("fits the brief");
        assert_eq!(
            shown.text.as_ref(),
            b"What you hold, oldest first:\n\
            owed (heard; settle it or defer it): Discuss the report\n\
            b: Read the report\n\
            met (your deferral is met): Act on the report\n\
            2 deferred; the next is due by Unix-epoch ns 1764600000000000000.\n"
        );
        assert_eq!(shown.offered.as_ref(), [OFFER]);
    }

    #[test]
    fn a_brief_offers_only_the_unheard_lines_it_prints_and_counts_the_rest() {
        let mut held = [
            holding(b"a", b"Fix the red", 0, tasks::HoldingState::EMPTY),
            holding(b"b", b"Look at the flake", 1, tasks::HoldingState::EMPTY),
        ];
        held[1].entry = Some(OFFER + 1);
        let whole = section(&held, BUDGET).expect("holdings section");
        let first = b"a: Fix the red\n".len();
        let heading = b"What you hold, oldest first:\n".len();
        let more = b"and 1 more.\n".len();
        // (the size given, what prints, what is offered)
        for (size, text, offered) in [
            (
                whole.size(),
                b"What you hold, oldest first:\na: Fix the red\nb: Look at the flake\n".as_slice(),
                &[OFFER, OFFER + 1][..],
            ),
            (
                u32::try_from(heading + first + more).expect("small"),
                b"What you hold, oldest first:\na: Fix the red\nand 1 more.\n".as_slice(),
                &[OFFER][..],
            ),
        ] {
            let shown = whole.render(size).expect("fits the brief");
            assert_eq!(shown.text.as_ref(), text, "{size}");
            assert_eq!(shown.offered.as_ref(), offered, "{size}");
        }
        assert!(whole.render(u32::try_from(heading).expect("small")).is_none(), "not even the cut marker fits");
    }

    #[test]
    fn no_connector_holdings_means_no_holdings_section() {
        assert!(section(&[], BUDGET).is_none());
    }
}
