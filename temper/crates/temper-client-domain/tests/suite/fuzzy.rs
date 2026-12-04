#[path = "../../src/tests/pages/task_output/driver.rs"]
mod driver;

use driver::*;
use jig_client::contract as c;
use skein_lib::{Rng, Wall};
use temper_client_domain as domain;

const SEEDS: u64 = 16;
const CHUNKS: u64 = 12;
const GAP_AFTER: u64 = 5;
const MAX_RUN_BYTES: u64 = 11;
const MAX_RUNS: u64 = 4;
const MAX_GAP_BYTES: u64 = 13;
const MAX_ROWS: u64 = 4;
const MAX_ANNOUNCE: u64 = 6;

#[test]
fn late_pages_follow_each_record_once_in_stream_order() {
    let mut limits = super::task_pages::domain_limits();
    limits.client.domain.rows = u32::try_from(MAX_ROWS).expect("page rows fit");
    for seed in 0..SEEDS {
        let mut rng = Rng::new(seed);
        let records = tape(&mut rng);
        let mut committed = drawn(&mut rng, MAX_ROWS);
        let initial = seen(&records, committed);
        let mut page = Page::open(limits, document(&limits, JOB, Some(initial), false));
        let (list, read) = page.one_read();
        assert_eq!(read, list_read(None));
        page.answer(list, list_page(&[at(initial, &records)], None, false));
        let (log, read) = page.one_read();
        assert_eq!(read, output_read(PROCESS, c::OutputFrom::End));
        let mut held = committed;
        page.answer(log, records_page(at(initial, &records), span(&records, 0, held), None, position(held)));
        for _ in 0..records.len() {
            if held == records.len() {
                break;
            }
            if held == committed {
                committed = announce(&mut page, &records, committed, &mut rng);
            }
            let old = seen(&records, committed);
            let answer_through = committed.min(held.saturating_add(drawn(&mut rng, MAX_ROWS)));
            let from = c::OutputFrom::After(cursor(position(held)));
            assert_eq!(page.one_read(), (log, output_read(PROCESS, from)), "seed {seed}");
            if committed < records.len() && rng.below(2) == 0 {
                committed = announce(&mut page, &records, committed, &mut rng);
                assert!(page.reads().is_empty(), "a late page was still out, seed {seed}");
            }
            page.answer(
                log,
                records_page(
                    at(old, &records),
                    span(&records, held, answer_through),
                    Some(position(held)),
                    position(answer_through),
                ),
            );
            held = answer_through;
        }
        let shown = page.state().shown().expect("shown");
        assert_eq!(shown.records(), records, "seed {seed}");
        assert!(shown.holds_end(), "seed {seed}");
        assert!(page.reads().is_empty(), "seed {seed}");
    }
}

fn tape(rng: &mut Rng) -> Box<[c::OutputRecord]> {
    let place = place(ATTEMPT, PROCESS, 0, None);
    let mut records = skein_lib::List::with_capacity(u32::try_from(CHUNKS.saturating_add(3)).expect("tape count fits"));
    records
        .push(c::OutputRecord {
            at: 0,
            part: c::OutputPart::Begin(c::OutputBegin { label: place.label, started: place.started }),
        })
        .expect("begin fits");
    let mut at = 0_u64;
    for index in 0..CHUNKS {
        if index == GAP_AFTER {
            let bytes = rng.between(1, MAX_GAP_BYTES);
            records.push(gap(at, bytes)).expect("gap fits");
            at = at.saturating_add(bytes);
        }
        let count = u32::try_from(drawn(rng, MAX_RUNS)).expect("runs fit");
        let mut runs = skein_lib::List::with_capacity(count);
        let mut length = 0_u64;
        let mut pipe = if rng.below(2) == 0 { c::OutputPipe::Stdout } else { c::OutputPipe::Stderr };
        for _ in 0..count {
            let run = rng.between(1, MAX_RUN_BYTES);
            runs.push(c::OutputRun { pipe, length: u32::try_from(run).expect("run size fits") }).expect("run fits");
            length = length.saturating_add(run);
            pipe = match pipe {
                c::OutputPipe::Stdout => c::OutputPipe::Stderr,
                c::OutputPipe::Stderr => c::OutputPipe::Stdout,
            };
        }
        let mut bytes = skein_lib::bytes::zeroed(usize::try_from(length).expect("chunk size fits"));
        bytes.fill(b'a');
        records.push(chunk(at, bytes, runs.as_slice())).expect("chunk fits");
        at = at.saturating_add(length);
    }
    let end = c::OutputEnd { ending: c::OutputEnding::Exited { code: 0 }, ended: Wall::EPOCH, read: at, dropped: 0 };
    records.push(c::OutputRecord { at, part: c::OutputPart::End(end) }).expect("end fits");
    records.into_boxed()
}

fn drawn(rng: &mut Rng, maximum: u64) -> usize {
    usize::try_from(rng.between(1, maximum)).expect("draw fits")
}

fn position(index: usize) -> u64 {
    u64::try_from(index).expect("position fits")
}

fn span(records: &[c::OutputRecord], from: usize, to: usize) -> &[c::OutputRecord] {
    records.get(from..to).expect("span in tape")
}

fn seen(records: &[c::OutputRecord], committed: usize) -> c::OutputFrontier {
    let end = committed == records.len();
    let length =
        if end { records.last().expect("end record").at } else { records.get(committed).expect("next record").at };
    frontier(PROCESS, length, end)
}

fn at(frontier: c::OutputFrontier, records: &[c::OutputRecord]) -> c::OutputProcess {
    let end = if frontier.ended
        && let Some(c::OutputRecord { part: c::OutputPart::End(end), .. }) = records.last()
    {
        Some(*end)
    } else {
        None
    };
    place(ATTEMPT, PROCESS, frontier.length, end)
}

fn announce(page: &mut Page, records: &[c::OutputRecord], committed: usize, rng: &mut Rng) -> usize {
    let committed = records.len().min(committed.saturating_add(drawn(rng, MAX_ANNOUNCE)));
    page.changed(document(&page.env.limits, JOB, Some(seen(records, committed)), false));
    committed
}
