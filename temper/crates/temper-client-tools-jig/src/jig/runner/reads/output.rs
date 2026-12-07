//! One forward read at a time for a ctl output page (client/ctl/tools-reads.md, 1).
use crate::jig::{
    Limits,
    call::{self, Call, Value},
    render, rows,
    runner::Printed,
};
use jig_client::{
    Readout, contract as c,
    output::{DecodedLine, Decoder, Line},
};
use skein_lib::List;

pub(super) const SLOT: u32 = 99;
const PROCESSES: u32 = 256;

#[derive(Debug)]
pub struct Output {
    page: render::output::Page,
    base: Option<Printed>,
    wanted: Option<c::TurnName>,
    from: Option<u64>,
    after: Option<c::Cursor>,
    processes: List<c::OutputProcess>,
    listing_after: Option<c::Cursor>,
    index: u32,
    running: Option<c::TurnName>,
    scan: Option<Scan>,
    line_bytes: u32,
}

#[derive(Debug)]
struct Scan {
    name: c::TurnName,
    from: Option<u64>,
    cursor: Option<c::Cursor>,
    decoder: Option<Decoder>,
    spans: List<Span>,
}

/// The byte interval read with an opaque cursor, including any End marker.
#[derive(Debug)]
struct Span {
    first: u64,
    through: u64,
    cursor: Option<c::Cursor>,
}

pub(super) enum Advance {
    Read(c::Read),
    Done,
    Refused(Readout),
    Unexpected,
}

pub(super) fn wanted(call: &Call) -> bool {
    call.tool == rows::TASK_OUTPUT_AT
        || (call.tool == rows::TASK_AT && call::argument(&rows::TASK, call, b"output").is_some())
}

impl Output {
    pub(super) fn start(call: &Call, live: bool, limits: &Limits, base: Option<Printed>) -> (Self, c::Read) {
        let task = call::number(call, 0).expect("task number argument");
        let (wanted, after, from) = if call.tool == rows::TASK_OUTPUT_AT {
            let name = if let Some(Value::Turn(name)) = call::value(call, 1) { Some(*name) } else { None };
            (name, call::cursor(call, 2), call::number(call, 3))
        } else {
            (None, None, None)
        };
        let beside = if let Some(base) = &base { base.stdout.len() } else { 0 };
        let output = Self {
            page: render::output::Page::new(task, live, limits.text, beside),
            base,
            wanted,
            from,
            after,
            processes: List::with_capacity(PROCESSES),
            listing_after: None,
            index: 0,
            running: None,
            scan: None,
            line_bytes: limits.text,
        };
        (output, c::Read::Processes { task, after: None })
    }

    pub(super) fn page(&self) -> &render::output::Page {
        &self.page
    }

    pub(super) fn print(self, json: bool, limits: &Limits, parts: &dyn render::Parts) -> Printed {
        render::output::print(&self.page, self.base, json, limits, parts)
    }

    pub(super) fn accept(&mut self, answer: Readout) -> Advance {
        match answer {
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Processes(page))) if self.scan.is_none() => {
                self.processes(*page)
            }
            Readout::Jig(c::ReadResult::Value(c::ReadValue::Output(page))) if self.scan.is_some() => self.output(*page),
            Readout::Jig(c::ReadResult::None(c::ReadNone::Gone)) => {
                self.page.dropped();
                Advance::Done
            }
            Readout::Jig(c::ReadResult::Value(_)) => Advance::Unexpected,
            Readout::Jig(_) | Readout::Limit | Readout::NotServed { .. } | Readout::Family { .. } => {
                Advance::Refused(answer)
            }
        }
    }

    fn processes(&mut self, page: c::ProcessPage) -> Advance {
        let mut more = false;
        for place in page.processes.into_boxed() {
            if let Some(wanted) = self.wanted
                && (place.attempt, place.process) < (wanted.attempt, wanted.number)
            {
                continue;
            }
            if self.processes.push(place).is_err() {
                more = true;
                break;
            }
        }
        if let Some(after) = page.after {
            if self.processes.room() == 0 {
                more = true;
            } else if Some(&after) == self.listing_after.as_ref() {
                return Advance::Unexpected;
            } else {
                self.listing_after = Some(after.clone());
                return Advance::Read(c::Read::Processes { task: self.page.task(), after: Some(after) });
            }
        }
        if self.page.live()
            && !more
            && let Some(place) = self.processes.last()
            && place.end.is_none()
        {
            self.running = Some(process_name(place));
        }
        if self.wanted.is_none() {
            self.page.list(self.processes.as_slice(), self.running, more);
        }
        if page.gone && self.wanted.is_none() {
            self.page.dropped();
            return Advance::Done;
        }
        if let Some(wanted) = self.wanted {
            // Let the engine answer for the requested process/cursor, even
            // if the listed places did not include it.
            if let Some(place) = self.processes.get(0)
                && process_name(place) == wanted
            {
                self.index = 1;
            }
            return self.start_scan(wanted);
        }
        if self.processes.is_empty() {
            self.page.empty();
        }
        self.next_process()
    }

    fn start_scan(&mut self, name: c::TurnName) -> Advance {
        let scan =
            Scan { name, from: self.from.take(), cursor: self.after.take(), decoder: None, spans: List::uncapped() };
        let read = scan.read(self.page.task());
        self.scan = Some(scan);
        Advance::Read(read)
    }

    fn next_process(&mut self) -> Advance {
        let Some(place) = self.processes.get(self.index) else { return Advance::Done };
        let name = process_name(place);
        self.index = self.index.checked_add(1).expect("process index fits");
        self.start_scan(name)
    }

    fn output(&mut self, page: c::OutputPage) -> Advance {
        let mut scan = self.scan.take().expect("output read has its scan");
        if scan.name != process_name(&page.process) {
            return Advance::Unexpected;
        }
        if scan.decoder.is_none() {
            let first = if let Some(record) = page.records.get(0) { record.at } else { scan.from.unwrap_or(0) };
            let from = scan.from.unwrap_or(if scan.cursor.is_some() { first } else { 0 });
            if !self.page.open(scan.name, from, page.process.started) {
                self.page.resume(scan.name, scan.cursor.as_ref(), from);
                return Advance::Done;
            }
            scan.from = Some(from);
            scan.decoder = Some(Decoder::new(first, self.line_bytes));
        }
        scan.span(page.records.as_slice());
        if page.records.is_empty() {
            let decoder = scan.decoder.as_mut().expect("decoder for open section");
            decoder.seal();
            let hold_tail = self.running == Some(scan.name) && page.process.end.is_none();
            let lines = decoder.take_lines();
            if scan.keep(lines, hold_tail, &mut self.page) {
                return Advance::Done;
            }
            return self.next_process();
        }
        for record in &page.records {
            let decoder = scan.decoder.as_mut().expect("decoder for open section");
            let end = decoder.record(record);
            let lines = decoder.take_lines();
            if scan.keep(lines, false, &mut self.page) {
                return Advance::Done;
            }
            if end {
                return self.next_process();
            }
        }
        if Some(&page.after) == scan.cursor.as_ref() {
            return Advance::Unexpected;
        }
        scan.cursor = Some(page.after);
        let next = scan.read(self.page.task());
        self.scan = Some(scan);
        Advance::Read(next)
    }
}

impl Scan {
    fn read(&self, task: u64) -> c::Read {
        let from =
            if let Some(cursor) = &self.cursor { c::OutputFrom::After(cursor.clone()) } else { c::OutputFrom::Start };
        c::Read::Output { task, attempt: self.name.attempt, process: self.name.number, from }
    }

    fn span(&mut self, records: &[c::OutputRecord]) {
        let mut first = None;
        let mut through = 0;
        for record in records {
            let last = match &record.part {
                c::OutputPart::Begin(_) => continue,
                c::OutputPart::Chunk(chunk) => {
                    record.at.saturating_add(skein_lib::len_u64(chunk.bytes.len()).saturating_sub(1))
                }
                c::OutputPart::Gap(gap) => record.at.saturating_add(gap.bytes.saturating_sub(1)),
                c::OutputPart::End(_) => record.at,
            };
            first = first.or(Some(record.at));
            through = last;
        }
        if let Some(first) = first {
            self.spans.push(Span { first, through, cursor: self.cursor.clone() }).expect("one span per kept wire page");
        }
    }

    fn keep(&self, lines: List<DecodedLine>, hold_tail: bool, page: &mut render::output::Page) -> bool {
        let mut group = List::uncapped();
        let mut at = 0;
        let mut restart = 0;
        for line in lines.into_boxed() {
            if line.located.at < self.from.expect("open section has a starting offset") {
                continue;
            }
            if !group.is_empty() && line.located.at != at && !page.keep(&mut group, at) {
                self.resume(page, at, restart);
                return true;
            }
            if hold_tail && let Line::Text { line_feed: None, .. } = line.located.line {
                self.resume(page, line.located.at, line.restart);
                return true;
            }
            at = line.located.at;
            restart = if group.is_empty() { line.restart } else { restart.min(line.restart) };
            group.push(line).expect("lines at one offset");
        }
        if !group.is_empty() && !page.keep(&mut group, at) {
            self.resume(page, at, restart);
            return true;
        }
        false
    }

    fn resume(&self, page: &mut render::output::Page, at: u64, restart: u64) {
        for span in &self.spans {
            if restart >= span.first && restart <= span.through {
                page.resume(self.name, span.cursor.as_ref(), at);
                return;
            }
        }
        page.resume(self.name, self.cursor.as_ref(), at);
    }
}

fn process_name(place: &c::OutputProcess) -> c::TurnName {
    c::TurnName { attempt: place.attempt, number: place.process }
}
