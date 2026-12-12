pub(super) mod driver;

use super::task_pages;
use domain::pages::{Act, Request, task_output::ReadState};
use driver::*;
use jig_client::{Event, Handle, Readout, contract as c};
use skein_lib::{Duration, Queue, Wall};
use temper_client_domain as domain;

// A and B are successive tail cursors; HEAD is the first page's before.
const FIRST_ATTEMPT: u64 = 1;
const NEXT_PROCESS: u32 = 2;
const HEAD: u64 = 10;
const A: u64 = 20;
const B: u64 = 30;
const LAST: u64 = 40;
const CHUNK_BYTES: u32 = 40;
const FIRST_OFFSET: u64 = 60;
const HELD_REACH: u64 = 100;
const NEXT_REACH: u64 = 140;
const FRONTIER_REACH: u64 = 180;
const WINDOW_BYTES: u64 = 64;
const START: u64 = 0;
const FIRST_RETRY: Duration = Duration::from_secs(1);
const SECOND_RETRY: Duration = Duration::from_secs(2);
const LIST_CAP: u32 = 256; // task-output.md, 2
const PLACES_PER_PAGE: usize = 2; // The fixture's documents.rows.
const KIND: u32 = 3;
const CONNECTOR: u16 = 1;
const CHARTER: u32 = 1;
const PERSON: u64 = 2;

impl Page {
    fn job(bytes: Option<u64>, ended: bool) -> Self {
        let mut limits = task_pages::domain_limits();
        limits.window_bytes = bytes;
        Self::open(&limits, document(&limits, JOB, None, ended))
    }

    fn delivers(&mut self, frontier: Option<c::OutputFrontier>, ended: bool) {
        self.changed(document(&self.env.limits, JOB, frontier, ended));
    }

    fn act(&mut self, act: Act) {
        self.task.act(&self.env, &self.client, act, &mut 0, &mut self.out);
    }

    fn fire(&mut self, wait: Duration) {
        self.env.now = self.env.now.saturating_add(wait);
        self.task.fire(self.env.now, &mut self.out);
    }
}

fn at_tail(bytes: Option<u64>, ended: bool) -> (Page, Handle, Handle) {
    let (mut page, list, log) = opening_log(bytes, ended);
    page.answer(log, records_page(first_place(HELD_REACH, None), &[chunk_at(FIRST_OFFSET)], Some(HEAD), A));
    (page, list, log)
}

fn opening_log(bytes: Option<u64>, ended: bool) -> (Page, Handle, Handle) {
    let mut page = Page::job(bytes, ended);
    let (list, _) = page.one_read();
    page.answer(list, list_page(&[first_place(HELD_REACH, None)], None, false));
    let (log, _) = page.one_read();
    (page, list, log)
}

fn first_place(length: u64, end: Option<c::OutputEnd>) -> c::OutputProcess {
    place(ATTEMPT, PROCESS, length, end)
}

fn chunk_at(at: u64) -> c::OutputRecord {
    let run = c::OutputRun { pipe: c::OutputPipe::Stdout, length: CHUNK_BYTES };
    let mut bytes = skein_lib::bytes::zeroed(usize::try_from(CHUNK_BYTES).expect("chunk size fits"));
    bytes.fill(b'a');
    chunk(at, bytes, &[run])
}

fn end() -> c::OutputEnd {
    c::OutputEnd { ending: c::OutputEnding::Exited { code: 0 }, ended: Wall::EPOCH, read: HELD_REACH, dropped: 0 }
}

fn after(process: u32, at: u64) -> c::Read {
    output_read(process, c::OutputFrom::After(cursor(at)))
}

fn refusal(why: c::ReadNone) -> Readout {
    Readout::Jig(c::ReadResult::None(why))
}

#[test]
fn a_job_opens_by_listing_its_processes() {
    let mut page = Page::job(None, false);
    assert_eq!(page.one_read().1, list_read(None));
    assert_eq!(page.state().processes_state(), ReadState::Unanswered);
}

#[test]
fn a_process_list_continues_from_its_after() {
    let mut page = Page::job(None, false);
    let (handle, _) = page.one_read();
    page.answer(handle, list_page(&[place(FIRST_ATTEMPT, PROCESS, START, None)], Some(A), false));
    assert_eq!(page.one_read(), (handle, list_read(Some(A))));
}

#[test]
fn the_complete_list_opens_its_latest_attempts_process() {
    let mut page = Page::job(None, false);
    let (list, _) = page.one_read();
    let older = place(FIRST_ATTEMPT, NEXT_PROCESS, START, None);
    let latest = first_place(START, None);
    page.answer(list, list_page(core::slice::from_ref(&older), Some(A), false));
    let _continuation = page.reads();
    page.answer(list, list_page(core::slice::from_ref(&latest), None, false));
    assert_eq!(page.one_read().1, output_read(PROCESS, c::OutputFrom::End));
    assert_eq!(page.state().processes(), &[older, latest]);
    assert_eq!(page.state().processes_state(), ReadState::Ready);
}

#[test]
fn other_executors_read_no_output() {
    for executor in [
        c::ChipExecutor::Procedure { connector: CONNECTOR, kind: KIND },
        c::ChipExecutor::Agent { charter: CHARTER, scope: None, kind: None },
        c::ChipExecutor::Party { party: PERSON },
    ] {
        let limits = task_pages::domain_limits();
        let mut page =
            Page::open(&limits, document(&limits, executor.clone(), Some(frontier(PROCESS, HELD_REACH, false)), false));
        assert!(page.reads().is_empty(), "{executor:?}");
        assert!(page.task.output.is_none(), "{executor:?}");
    }
}

#[test]
fn the_process_list_stops_at_its_bound() {
    for (count, cut) in [(LIST_CAP, false), (LIST_CAP.checked_add(1).expect("one past the cap fits"), true)] {
        let mut places = skein_lib::List::with_capacity(count);
        for process in 1..=count {
            places.push(place(ATTEMPT, process, START, None)).expect("places fit");
        }
        let mut page = Page::job(None, false);
        let (handle, _) = page.one_read();
        let cap = usize::try_from(LIST_CAP).expect("bound fits");
        let pages = cap.checked_div(PLACES_PER_PAGE).expect("nonzero rows");
        let mut served = 0_u64;
        for places in places.as_slice().chunks(PLACES_PER_PAGE).take(pages) {
            served = served.saturating_add(u64::try_from(PLACES_PER_PAGE).expect("count fits"));
            page.answer(handle, list_page(places, (served < u64::from(count)).then_some(served), false));
            let _next = page.reads();
        }
        assert_eq!(page.state().processes().len(), usize::try_from(LIST_CAP).expect("bound fits"));
        assert_eq!(page.state().processes_cut(), cut);
    }
}

#[test]
fn a_frontier_already_held_reads_nothing() {
    let (mut page, _, _) = at_tail(None, false);
    page.delivers(Some(frontier(PROCESS, HELD_REACH, false)), false);
    assert!(page.reads().is_empty());
}

#[test]
fn a_frontier_past_the_records_reads_on() {
    for announced in [frontier(PROCESS, FRONTIER_REACH, false), frontier(PROCESS, HELD_REACH, true)] {
        let (mut page, _, log) = at_tail(None, false);
        page.delivers(Some(announced), false);
        assert_eq!(page.one_read(), (log, after(PROCESS, A)), "{announced:?}");
    }
}

#[test]
fn an_output_page_can_discover_more_committed_output() {
    let (mut page, _, log) = at_tail(None, false);
    page.delivers(Some(frontier(PROCESS, NEXT_REACH, false)), false);
    let _read = page.reads();
    let fresh = first_place(FRONTIER_REACH, None);
    page.answer(log, records_page(fresh.clone(), &[chunk_at(HELD_REACH)], Some(A), B));
    assert_eq!(page.one_read(), (log, after(PROCESS, B)));
    assert_eq!(page.state().processes(), core::slice::from_ref(&fresh));
    assert_eq!(page.state().shown().expect("shown").place(), &fresh);
}

#[test]
fn a_newer_frontier_waits_behind_the_current_read() {
    let (mut page, _, log) = at_tail(None, false);
    page.delivers(Some(frontier(PROCESS, NEXT_REACH, false)), false);
    let _read = page.reads();
    page.delivers(Some(frontier(PROCESS, FRONTIER_REACH, false)), false);
    assert!(page.reads().is_empty());
    assert!(page.state().reading());
    page.answer(log, records_page(first_place(NEXT_REACH, None), &[chunk_at(HELD_REACH)], Some(A), B));
    assert_eq!(page.one_read(), (log, after(PROCESS, B)));
}

#[test]
fn a_later_process_drains_the_old_and_relists() {
    let (mut page, list, log) = at_tail(None, false);
    page.delivers(Some(frontier(NEXT_PROCESS, START, false)), false);
    assert_eq!(&*page.reads(), &[(log, after(PROCESS, A)), (list, list_read(None))]);
}

fn later_listed(chosen: bool) -> (Page, Handle) {
    let (mut page, list, log) = at_tail(None, false);
    if chosen {
        page.act(Act::ShowProcess { attempt: ATTEMPT, process: PROCESS });
    }
    page.delivers(Some(frontier(NEXT_PROCESS, START, false)), false);
    let _reads = page.reads();
    page.answer(
        list,
        list_page(&[first_place(HELD_REACH, None), place(ATTEMPT, NEXT_PROCESS, START, None)], None, false),
    );
    (page, log)
}

#[test]
fn a_later_default_waits_for_the_old_process() {
    let (mut page, log) = later_listed(false);
    assert!(page.reads().is_empty(), "the old process is still being drained");
    page.answer(log, records_page(first_place(HELD_REACH, None), &[], Some(A), A));
    assert_eq!(page.one_read(), (log, output_read(NEXT_PROCESS, c::OutputFrom::End)));
    assert_eq!(page.state().shown().expect("shown").place().process, NEXT_PROCESS);
}

#[test]
fn a_choice_survives_a_later_process_being_listed() {
    let (mut page, log) = later_listed(true);
    let _reads = page.reads();
    page.answer(log, records_page(first_place(HELD_REACH, None), &[], Some(A), A));
    assert!(page.reads().is_empty());
    let shown = page.state().shown().expect("shown");
    assert_eq!(shown.place().process, PROCESS);
    assert!(shown.chosen());
}

#[test]
fn older_starts_at_the_windows_first_before() {
    let (mut page, _, log) = at_tail(None, false);
    page.act(Act::Older);
    assert_eq!(page.one_read(), (log, output_read(PROCESS, c::OutputFrom::Before(cursor(HEAD)))));
}

fn with_earlier_page(bytes: Option<u64>) -> (Page, Handle) {
    let (mut page, _, log) = at_tail(bytes, false);
    page.act(Act::Older);
    let _read = page.reads();
    let prior = first_records();
    page.answer(log, records_page(first_place(HELD_REACH, None), &prior, None, HEAD));
    (page, log)
}

fn first_records() -> [c::OutputRecord; 2] {
    let place = first_place(HELD_REACH, None);
    let begin = c::OutputRecord {
        at: START,
        part: c::OutputPart::Begin(c::OutputBegin { label: place.label, started: place.started }),
    };
    [begin, gap(START, FIRST_OFFSET)]
}

#[test]
fn older_at_the_head_reads_nothing() {
    let (mut page, _) = with_earlier_page(Some(WINDOW_BYTES));
    page.act(Act::Older);
    assert!(page.state().shown().expect("shown").holds_head());
    assert!(page.reads().is_empty());
}

#[test]
fn an_earlier_page_evicts_the_tail_and_stops_following() {
    let (mut page, _) = with_earlier_page(Some(WINDOW_BYTES));
    page.delivers(Some(frontier(PROCESS, FRONTIER_REACH, false)), false);
    assert!(page.reads().is_empty());
    let shown = page.state().shown().expect("shown");
    assert!(!shown.holds_end());
    assert_eq!(&*shown.records(), &first_records());
}

#[test]
fn newer_starts_at_the_windows_last_after() {
    let (mut page, log) = with_earlier_page(Some(WINDOW_BYTES));
    page.act(Act::Newer);
    assert_eq!(page.one_read(), (log, after(PROCESS, HEAD)));
}

#[test]
fn latest_replaces_the_window_with_the_end_page() {
    let (mut page, log) = with_earlier_page(None);
    page.act(Act::Latest);
    assert_eq!(page.one_read(), (log, output_read(PROCESS, c::OutputFrom::End)));
    let tail = chunk_at(FIRST_OFFSET);
    page.answer(log, records_page(first_place(HELD_REACH, None), core::slice::from_ref(&tail), Some(HEAD), A));
    let shown = page.state().shown().expect("shown");
    assert_eq!(&*shown.records(), &[tail]);
    assert!(shown.holds_end());
    assert!(!shown.holds_head());
}

#[test]
fn a_followed_page_evicts_the_head_and_keeps_following() {
    let (mut page, _, log) = at_tail(Some(WINDOW_BYTES), false);
    page.delivers(Some(frontier(PROCESS, FRONTIER_REACH, false)), false);
    let _read = page.reads();
    let middle = chunk_at(HELD_REACH);
    page.answer(log, records_page(first_place(FRONTIER_REACH, None), core::slice::from_ref(&middle), Some(A), B));
    assert_eq!(page.one_read(), (log, after(PROCESS, B)));
    let shown = page.state().shown().expect("shown");
    assert_eq!(&*shown.records(), &[middle]);
    assert!(!shown.holds_head());
    assert!(shown.holds_end());
}

#[test]
fn an_oversize_page_is_kept_whole() {
    let (mut page, _, log) = opening_log(Some(WINDOW_BYTES), false);
    let big = gap(START, FRONTIER_REACH);
    let [begin, _] = first_records();
    let records = [begin, big];
    page.answer(log, records_page(first_place(FRONTIER_REACH, None), &records, None, A));
    assert_eq!(&*page.state().shown().expect("shown").records(), &records);
}

#[test]
fn a_gone_list_page_keeps_its_processes() {
    let mut page = Page::job(None, false);
    let (list, _) = page.one_read();
    let process = first_place(HELD_REACH, None);
    page.answer(list, list_page(core::slice::from_ref(&process), None, true));
    assert_eq!(page.state().processes_state(), ReadState::Gone);
    assert_eq!(page.state().processes(), &[process]);
}

#[test]
fn a_gone_output_read_marks_only_the_log_gone() {
    let (mut page, _, log) = opening_log(None, false);
    page.answer(log, refusal(c::ReadNone::Gone));
    assert_eq!(page.state().shown().expect("shown").state(), ReadState::Gone);
    assert_eq!(page.state().processes_state(), ReadState::Ready);
}

#[test]
fn a_busy_read_waits_one_second_then_two() {
    let mut listing = Page::job(None, false);
    let (list, read) = listing.one_read();
    let (reading_log, _, log) = opening_log(None, false);
    for (mut page, handle, read) in
        [(Box::new(listing), list, read), (Box::new(reading_log), log, output_read(PROCESS, c::OutputFrom::End))]
    {
        for wait in [FIRST_RETRY, SECOND_RETRY] {
            page.answer(handle, refusal(c::ReadNone::Busy));
            assert_eq!(page.task.next_deadline(), Some(page.env.now.saturating_add(wait)));
            assert!(page.reads().is_empty());
            assert!(!page.state().reading());
            page.fire(wait);
            assert_eq!(page.one_read(), (handle, read.clone()));
        }
    }
}

#[test]
fn a_malformed_output_answer_is_final() {
    let (mut page, _, log) = opening_log(None, false);
    page.answer(log, refusal(c::ReadNone::Malformed));
    assert_eq!(page.state().shown().expect("shown").state(), ReadState::Failed);
    assert_eq!(page.task.next_deadline(), None);
    assert!(page.reads().is_empty());
}

#[test]
fn an_unknown_process_requests_a_fresh_list() {
    let (mut page, list, log) = opening_log(None, false);
    page.answer(log, refusal(c::ReadNone::Unknown));
    assert_eq!(page.one_read(), (list, list_read(None)));
}

#[test]
fn task_ending_drains_then_relists_once() {
    let end = end();
    for (records, ending) in [(ListEnd::Empty, None), (ListEnd::Record, Some(end))] {
        let (mut page, list, log) = at_tail(None, false);
        page.delivers(None, true);
        assert_eq!(page.one_read(), (log, after(PROCESS, A)));
        let middle = chunk_at(HELD_REACH);
        page.answer(log, records_page(first_place(NEXT_REACH, None), &[middle], Some(A), B));
        assert_eq!(page.one_read(), (log, after(PROCESS, B)));
        let finish = c::OutputRecord { at: NEXT_REACH, part: c::OutputPart::End(end) };
        let (tail, cursor) = match records {
            ListEnd::Empty => (&[][..], B),
            ListEnd::Record => (core::slice::from_ref(&finish), LAST),
        };
        let place = first_place(NEXT_REACH, ending);
        page.answer(log, records_page(place.clone(), tail, Some(B), cursor));
        assert_eq!(page.one_read(), (list, list_read(None)));
        page.answer(list, list_page(&[place], None, false));
        page.delivers(None, true);
        assert!(page.reads().is_empty());
    }
}

enum ListEnd {
    Empty,
    Record,
}

#[test]
fn a_late_empty_read_cannot_settle_task_ending() {
    let (mut page, _, log) = at_tail(None, false);
    page.delivers(Some(frontier(PROCESS, NEXT_REACH, false)), false);
    let _read = page.reads();
    page.delivers(None, true);
    page.answer(log, records_page(first_place(HELD_REACH, None), &[], Some(A), A));
    assert_eq!(page.one_read(), (log, after(PROCESS, A)));
}

#[test]
fn opening_an_ended_job_does_not_follow() {
    let (mut page, _, _) = at_tail(None, true);
    page.delivers(None, true);
    assert!(page.reads().is_empty());
}

#[test]
fn leaving_a_job_cancels_both_of_its_output_reads() {
    const OUTPUT_HANDLES: u32 = 2;
    let (page, list, log) = opening_log(None, false);
    let mut out = Queue::uncapped();
    let _next = page.task.leave(&mut out);
    let mut unwatched = 0_u32;
    for request in &out {
        if let Request::Client(Event::Unwatch { handle }) = request
            && (*handle == list || *handle == log)
        {
            unwatched = unwatched.saturating_add(1);
        }
    }
    assert_eq!(unwatched, OUTPUT_HANDLES);
}
