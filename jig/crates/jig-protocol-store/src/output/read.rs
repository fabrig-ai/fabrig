//! Map-only process lists and held, single-frame demands (jig/docs/design/protocol/store/output.md, 4).
use super::{place_key, places};
use crate::{
    Below, Event, OutputAnswer, OutputProcess, OutputRead, Store, codec::component::OutputPlace, keys, logs, pages,
    view,
};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::OutputRecord;
use skein_lib::{List, Queue, Token};

pub(crate) const OWNER: Token = Token::new(0x5458);

pub(crate) fn ask(store: &mut Store, owner: Token, read: OutputRead, rows: u32, bytes: u64, above: &mut Queue<Event>) {
    let rows = rows.min(store.limits.store.page.rows);
    let result = match read {
        OutputRead::Processes { task, after } => processes(store, task, after, rows),
        OutputRead::Page { task, attempt, process, backwards, after } => {
            match page(store, task, attempt, process, backwards, after) {
                Ok(page) => {
                    view::ask(store, view::Ask::Output { owner, page, rows, bytes }, above);
                    return;
                }
                Err(answer) => Ok(answer),
            }
        }
    };
    above.push(Event::Output { owner, answer: result.unwrap_or(OutputAnswer::Unread) });
}

fn extent(store: &mut Store, log: u64) -> Result<Option<u64>, ()> {
    let Some(value) = view::raw_get(store, logs::extent_key(log)).or(Err(()))? else { return Ok(None) };
    Ok(Some(logs::extent(&value).ok_or(())?))
}

fn processes(store: &mut Store, task: u64, after: Option<(u64, u32)>, rows: u32) -> Result<OutputAnswer, ()> {
    let mut processes = List::with_capacity(rows);
    let mut next = None;
    let mut gone = false;
    if let Some(log) = logs::output(task) {
        let prefix = places(task);
        let mut range = prefix.clone();
        if let Some((attempt, process)) = after {
            let key = place_key(store, task, attempt, process).ok_or(())?;
            range.start = pages::past(&key).ok_or(())?;
        }
        let page = pages::reader::load_stored_rows(store, range, rows.max(1)).or(Err(()))?;
        let found = !page.rows.is_empty();
        let more = skein_lib::len_u64(page.rows.len()) > u64::from(rows) || page.next.is_some();
        for row in page.rows.into_iter().take(skein_lib::length::usize_of(rows)) {
            let Some(keys::Own::OutputPlace { task: found, attempt, process }) = keys::decode_own(&row.key) else {
                return Err(());
            };
            if found != task {
                return Err(());
            }
            let place = OutputPlace::decode(&row.value).or(Err(()))?;
            let label = skein_codec::convert::text_to_domain(place.label).or(Err(()))?;
            processes
                .push(OutputProcess {
                    attempt,
                    process,
                    label,
                    started: place.started,
                    length: place.length,
                    gaps: place.gaps,
                    end: place.ended,
                })
                .or(Err(()))?;
        }
        if more && let Some(last) = processes.last() {
            next = Some((last.attempt, last.process));
        }
        if extent(store, log)?.is_none() {
            gone = found || (after.is_some() && !pages::load(store, prefix).or(Err(()))?.rows.is_empty());
        }
    }
    Ok(OutputAnswer::Processes { processes: processes.into_boxed(), next, gone })
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Page {
    log: u64,
    attempt: u64,
    process: u32,
    first: u64,
    end: u64,
    at: u64,
    backwards: bool,
}

fn page(
    store: &mut Store,
    task: u64,
    attempt: u64,
    process: u32,
    backwards: bool,
    after: Option<u64>,
) -> Result<Page, OutputAnswer> {
    let log = logs::output(task).ok_or(OutputAnswer::Gone)?;
    let extent = extent(store, log).or(Err(OutputAnswer::Unread))?.ok_or(OutputAnswer::Gone)?;
    let key = place_key(store, task, attempt, process).ok_or(OutputAnswer::Unread)?;
    let value = view::raw_get(store, key).or(Err(OutputAnswer::Unread))?.ok_or(OutputAnswer::Missing)?;
    let place = OutputPlace::decode(&value).or(Err(OutputAnswer::Unread))?;
    let at = after.unwrap_or(if backwards { place.end } else { place.first });
    if place.first >= place.end || place.end > extent || at < place.first || at > place.end {
        return Err(OutputAnswer::Unread);
    }
    Ok(Page { log, attempt, process, first: place.first, end: place.end, at, backwards })
}

#[derive(Debug)]
pub(crate) struct Read {
    owner: Token,
    page: Page,
    remaining: u64,
    waiting: bool,
    records: List<OutputRecord>,
}
impl Read {
    pub(crate) fn new(owner: Token, page: Page, rows: u32, bytes: u64) -> Self {
        Self { owner, page, remaining: bytes, waiting: false, records: List::with_capacity(rows) }
    }

    fn bound(&self) -> u64 {
        if self.page.backwards { self.page.first } else { self.page.end }
    }

    fn answer(self) -> Event {
        let next = if self.page.at == self.bound() || self.records.is_empty() { None } else { Some(self.page.at) };
        Event::Output { owner: self.owner, answer: OutputAnswer::Records { records: self.records.into_boxed(), next } }
    }

    fn accept(&mut self, store: &mut Store, records: Option<Box<[skein_kv::LogRecord]>>) -> Result<bool, ()> {
        let mut records = records.ok_or(())?.into_iter();
        let frame = records.next().ok_or(())?;
        if records.next().is_some() || frame.at >= frame.end || frame.at < self.page.first || frame.end > self.page.end
        {
            return Err(());
        }
        let (from, to) = if self.page.backwards { (frame.end, frame.at) } else { (frame.at, frame.end) };
        if from != self.page.at {
            return Err(());
        }
        // Bound both the bytes traversed and the uncompressed bodies retained.
        let charge = frame.end.checked_sub(frame.at).ok_or(())?.max(u64::from(frame.length));
        if !self.records.is_empty() && charge > self.remaining {
            return Ok(true);
        }
        let mut body = frame.record.ok_or(())?;
        let record = super::read(store, &mut body).ok_or(())?;
        if record.attempt == self.page.attempt && record.process == self.page.process {
            self.records.push(record).or(Err(()))?;
        }
        self.page.at = to;
        self.remaining = self.remaining.saturating_sub(charge);
        Ok(to == self.bound() || self.records.room() == 0 || (!self.records.is_empty() && self.remaining == 0))
    }
}

pub(crate) fn waiting(store: &Store) -> bool {
    if let Some(read) = &store.view.output {
        return read.waiting;
    }
    false
}

/// Returns false only when a file demand is still outstanding.
pub(crate) fn advance(store: &mut Store, above: &mut Queue<Event>, below: &mut Below) -> bool {
    let read = store.view.output.as_mut().expect("held output read");
    if read.waiting {
        return false;
    }
    if read.page.at == read.bound() || read.records.room() == 0 {
        let read = store.view.output.take().expect("held output read");
        above.push(read.answer());
        return true;
    }
    read.waiting = true;
    // Demand one whole body, including a first record larger than the caller's page.
    let mut limits = store.limits.store;
    limits.page.bytes = limits.page.bytes.max(limits.record);
    let request = skein_kv::Request::ReadLog {
        owner: OWNER,
        log: read.page.log,
        at: read.page.at,
        direction: if read.page.backwards { skein_kv::Direction::Backward } else { skein_kv::Direction::Forward },
        max: limits.record,
        rows: 1,
    };
    let mut events = Queue::uncapped();
    skein_kv::down(&mut store.stores.store, &crate::memory_env(limits), request, &mut events, &mut below.store);
    crate::directory::events_up(store, false, &mut events, above, below);
    !waiting(store)
}

pub(crate) fn arrived(store: &mut Store, records: Option<Box<[skein_kv::LogRecord]>>, above: &mut Queue<Event>) {
    let Some(mut read) = store.view.output.take() else { return };
    read.waiting = false;
    match read.accept(store, records) {
        Ok(false) => store.view.output = Some(read),
        Ok(true) => above.push(read.answer()),
        Err(()) => above.push(Event::Output { owner: read.owner, answer: OutputAnswer::Unread }),
    }
}
