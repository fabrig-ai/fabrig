//! Bounded job output pages (client/ctl/tools-reads.md, 1).
use super::{Limits, Printed, Text, document};
use crate::jig::{FileEnd, call::Value};
use alloc::boxed::Box;
use jig_client::{
    contract as c,
    output::{DecodedLine, Line, LocatedLine, Run},
};
use skein_json::writer::{Encoder, Limits as JsonLimits};
use skein_lib::{List, Wall};

pub(crate) const FOOTER: u32 = 512;
const CUT_LINE: &[u8] = b"rest of the line not shown\n";
const MORE_PROCESSES: &[u8] = b"more processes are not shown\n";

#[derive(Debug)]
pub(crate) struct Page {
    task: u64,
    live: bool,
    presence: Presence,
    more: bool,
    read_on: Option<Box<[u8]>>,
    processes: List<c::OutputProcess>,
    running: Option<c::TurnName>,
    sections: List<Section>,
    room: usize,
    whole: usize,
    fill: Fill,
}

#[derive(Debug, PartialEq, Eq)]
enum Presence {
    Available,
    Empty,
    Dropped,
}

#[derive(Debug, PartialEq, Eq)]
enum Fill {
    Fresh,
    Used,
    Long,
}

#[derive(Debug)]
struct Section {
    name: c::TurnName,
    from: u64,
    started: Wall,
    lines: List<DecodedLine>,
}

impl Page {
    pub(crate) fn new(task: u64, live: bool, text: u32, beside: usize) -> Self {
        let whole = skein_lib::usize_of(text.saturating_sub(FOOTER));
        Self {
            task,
            live,
            presence: Presence::Available,
            more: false,
            read_on: None,
            processes: List::uncapped(),
            running: None,
            sections: List::uncapped(),
            room: whole.saturating_sub(beside),
            whole,
            fill: if beside == 0 { Fill::Fresh } else { Fill::Used },
        }
    }

    pub(crate) fn task(&self) -> u64 {
        self.task
    }

    pub(crate) fn live(&self) -> bool {
        self.live
    }

    pub(crate) fn empty(&mut self) {
        self.presence = Presence::Empty;
    }

    pub(crate) fn list(&mut self, processes: &[c::OutputProcess], running: Option<c::TurnName>, more: bool) {
        self.running = running;
        self.more = more;
        for place in processes {
            let mut measure = Text::measure();
            process_text(place, running, &mut measure);
            let Some(room) = self.room.checked_sub(measure.written()) else {
                self.more = true;
                break;
            };
            self.room = room;
            self.processes.push(place.clone()).expect("listed processes are bounded");
        }
    }

    pub(crate) fn dropped(&mut self) {
        self.presence = Presence::Dropped;
        self.sections.clear();
    }

    pub(crate) fn open(&mut self, name: c::TurnName, from: u64, started: Wall) -> bool {
        let section = Section { name, from, started, lines: List::uncapped() };
        let Some(room) = self.room.checked_sub(header_width(&section, from)) else { return false };
        self.room = room;
        self.sections.push(section).expect("one section per shown process");
        true
    }

    /// Keep all lines at an offset together: a pending character can close
    /// just before an End or Gap at the same offset.
    pub(crate) fn keep(&mut self, lines: &mut List<DecodedLine>, at: u64) -> bool {
        let index = self.sections.len().checked_sub(1).expect("open output section");
        let section = self.sections.get_mut(index).expect("open output section");
        let mut measure = Text::measure();
        let mut cut = false;
        for line in &*lines {
            line_text(line, section.started, &mut measure);
            cut |= line.cut;
        }
        if self.fill != Fill::Long
            && !cut
            && let Some(room) = self.room.checked_sub(measure.written())
        {
            self.room = room;
        } else if self.fill == Fill::Fresh
            && section.lines.is_empty()
            && index == 0
            && (cut || measure.written() > self.whole.saturating_sub(header_width(section, at)))
        {
            cut_lines(lines, &mut self.room, section.started);
            self.fill = Fill::Long;
        } else {
            return false;
        }
        for line in core::mem::replace(lines, List::uncapped()).into_boxed() {
            section.lines.push(line).expect("page line count fits a u32");
        }
        if self.fill == Fill::Fresh {
            self.fill = Fill::Used;
        }
        true
    }

    pub(crate) fn resume(&mut self, name: c::TurnName, cursor: Option<&c::Cursor>, at: u64) {
        let mut measure = Text::measure();
        read_on(self.task, name, cursor, at, &mut measure);
        let mut out = Text::writing_exact(measure);
        read_on(self.task, name, cursor, at, &mut out);
        self.read_on = Some(out.finish());
    }

    pub(crate) fn text(&self, out: &mut Text) {
        for place in &self.processes {
            process_text(place, self.running, out);
        }
        if self.more {
            out.put(MORE_PROCESSES);
        }
        match self.presence {
            Presence::Available => (),
            Presence::Dropped => out.put(b"its output was dropped with its turns\n"),
            Presence::Empty => out.put(if self.live { b"no output yet\n" } else { b"no output was kept\n" }),
        }
        for section in &self.sections {
            header(section, section.from, out);
            for line in &section.lines {
                line_text(line, section.started, out);
            }
        }
        if let Some(call) = &self.read_on {
            out.put(b"read on with: ");
            out.put(call);
            out.put(b"\n");
        } else {
            out.put(b"no more\n");
        }
    }

    pub(crate) fn encode(&self, out: &mut Encoder) {
        out.object_start();
        out.key(b"task");
        out.unsigned(self.task);
        out.key(b"processes");
        out.array_start();
        for place in &self.processes {
            process_json(place, out);
        }
        out.array_end();
        out.key(b"output");
        out.array_start();
        for section in &self.sections {
            section_json(section, out);
        }
        out.array_end();
        out.key(b"dropped");
        out.boolean(self.presence == Presence::Dropped);
        out.key(b"read_on");
        if let Some(call) = &self.read_on {
            out.string(call);
        } else {
            out.null();
        }
        out.object_end();
    }
}

pub(crate) fn print(page: &Page, base: Option<Printed>, json: bool, limits: &Limits) -> Printed {
    let stdout = if json {
        let bounds = JsonLimits { depth: 12, length: u32::try_from(limits.result_bytes).expect("result bound fits") };
        let mut measure = Encoder::measure(&bounds);
        page.encode(&mut measure);
        let Ok(size) = measure.measured() else { return super::failure(b"result limit", json, 1) };
        let mut out = Encoder::write(size, &bounds);
        page.encode(&mut out);
        out.finish()
    } else {
        let mut measure = Text::measure();
        if let Some(base) = &base {
            measure.put(&base.stdout);
        }
        page.text(&mut measure);
        if measure.written() > skein_lib::usize_of(limits.text) {
            return super::failure(b"result limit", json, 1);
        }
        let mut out = Text::writing_exact(measure);
        if let Some(base) = &base {
            out.put(&base.stdout);
        }
        page.text(&mut out);
        out.finish()
    };
    Printed { file: FileEnd::Keep, status: 0, stdout, stderr: Box::default() }
}

fn process_text(place: &c::OutputProcess, running: Option<c::TurnName>, out: &mut Text) {
    let name = c::TurnName { attempt: place.attempt, number: place.process };
    out.put(b"process ");
    process_name(name, out);
    out.put(b": ");
    for &byte in place.label.bytes() {
        out.put(&[if byte.is_ascii_control() { b' ' } else { byte }]);
    }
    out.put(b" \xc2\xb7 ");
    if let Some(end) = place.end {
        ending(end.ending, out);
        out.put(b" \xc2\xb7 ");
        duration(place.started, end.ended, out);
    } else if Some(name) == running {
        out.put(b"running since ");
        document::clock::minute(place.started, out);
    } else {
        out.put(b"no end kept");
    }
    out.put(b"\n");
}

fn process_name(name: c::TurnName, out: &mut Text) {
    out.number(name.attempt);
    out.put(b".");
    out.number(u64::from(name.number));
}

fn header(section: &Section, from: u64, out: &mut Text) {
    out.put(b"process ");
    process_name(section.name, out);
    out.put(b" output");
    if from != 0 {
        out.put(b" from byte ");
        out.number(from);
    }
    out.put(b":\n");
}

fn header_width(section: &Section, from: u64) -> usize {
    let mut measure = Text::measure();
    header(section, from, &mut measure);
    measure.written()
}

fn line_text(decoded: &DecodedLine, started: Wall, out: &mut Text) {
    match &decoded.located.line {
        Line::Text { runs, line_feed } => {
            let mut first = true;
            for run in runs.as_ref() {
                prefix(run.pipe, first, out);
                out.put(&run.text);
                out.put(b"\n");
                first = false;
            }
            if first {
                prefix(line_feed.unwrap_or(c::OutputPipe::Stdout), true, out);
                out.put(b"\n");
            }
        }
        Line::Gap { bytes } => {
            grouped(*bytes, out);
            out.put(b" bytes not kept here.\n");
        }
        Line::End(end) => {
            out.put(b"Ended: ");
            ending(end.ending, out);
            out.put(b" after ");
            duration(started, end.ended, out);
            out.put(b".\n");
        }
    }
    if decoded.cut {
        out.put(CUT_LINE);
    }
}

fn prefix(pipe: c::OutputPipe, first: bool, out: &mut Text) {
    out.put(match (pipe, first) {
        (c::OutputPipe::Stdout, true) => b"out| ",
        (c::OutputPipe::Stderr, true) => b"err| ",
        (c::OutputPipe::Stdout, false) => b"out+ ",
        (c::OutputPipe::Stderr, false) => b"err+ ",
    });
}

fn cut_lines(lines: &mut List<DecodedLine>, room: &mut usize, started: Wall) {
    // Reserve room for the marker and for any End or Gap at this offset.
    let mut reserve = Text::measure();
    for line in &*lines {
        if let Line::Text { .. } = line.located.line {
            reserve.put(CUT_LINE);
        } else {
            line_text(line, started, &mut reserve);
        }
    }
    let mut left = room.saturating_sub(reserve.written());
    for line in lines.iter_mut() {
        let Line::Text { runs, .. } = &mut line.located.line else { continue };
        let mut kept = List::uncapped();
        for run in core::mem::replace(runs, Box::new([])) {
            let Some(words) = left.checked_sub(6) else { break }; // Prefix and feed.
            let head = skein_lib::bytes::utf8_prefix(&run.text, words);
            if head.is_empty() {
                break;
            }
            left = words.saturating_sub(head.len());
            let cut = head.len() != run.text.len();
            kept.push(Run { pipe: run.pipe, text: if cut { head.into() } else { run.text } })
                .expect("one run for each kept run");
            if cut {
                break;
            }
        }
        *runs = kept.into_boxed();
        line.cut = true;
    }
    *room = 0;
}

fn grouped(bytes: u64, out: &mut Text) {
    let digits = skein_lib::Decimal::of(bytes);
    let bytes = digits.as_bytes();
    let count = bytes.len();
    for (index, &byte) in bytes.iter().enumerate() {
        if index != 0 && count.saturating_sub(index).rem_euclid(3) == 0 {
            out.put(b",");
        }
        out.put(&[byte]);
    }
}

fn ending(ending: c::OutputEnding, out: &mut Text) {
    match ending {
        c::OutputEnding::Exited { code } => {
            out.put(b"exit ");
            out.number(u64::from(code));
        }
        c::OutputEnding::Signalled { signal } => {
            out.put(b"signal ");
            out.number(u64::from(signal));
        }
        c::OutputEnding::Deadline => out.put(b"past its deadline"),
        c::OutputEnding::Cancelled => out.put(b"cancelled"),
    }
}

fn duration(started: Wall, ended: Wall, out: &mut Text) {
    let seconds = ended.as_nanos().saturating_sub(started.as_nanos()).div_euclid(1_000_000_000);
    let minutes = seconds.div_euclid(60);
    if minutes >= 60 {
        out.number(minutes.div_euclid(60));
        out.put(b" h ");
        out.number(minutes.rem_euclid(60));
        out.put(b" min");
    } else {
        if minutes > 0 {
            out.number(minutes);
            out.put(b" min ");
        }
        out.number(seconds.rem_euclid(60));
        out.put(b" s");
    }
}

fn read_on(task: u64, name: c::TurnName, cursor: Option<&c::Cursor>, at: u64, out: &mut Text) {
    out.put(b"task output ");
    out.number(task);
    out.put(b" --process ");
    process_name(name, out);
    if let Some(cursor) = cursor {
        out.put(b" --after ");
        let hex = crate::jig::argv::value::encode(
            &[],
            crate::jig::table::Kind::Cursor,
            &Value::Cursor(cursor.value.bytes().into()),
        )
        .expect("bounded cursor hexadecimal");
        out.put(&hex);
    }
    out.put(b" --from ");
    out.number(at);
}

fn process_json(place: &c::OutputProcess, out: &mut Encoder) {
    out.object_start();
    out.key(b"attempt");
    out.unsigned(place.attempt);
    out.key(b"process");
    out.unsigned(u64::from(place.process));
    out.key(b"label");
    out.string(place.label.bytes());
    out.key(b"started");
    out.unsigned(place.started.as_nanos());
    out.key(b"length");
    out.unsigned(place.length);
    out.key(b"gaps");
    out.unsigned(place.gaps);
    out.key(b"end");
    if let Some(end) = place.end {
        out.object_start();
        out.key(b"ending");
        end_json(end.ending, out);
        out.key(b"ended");
        out.unsigned(end.ended.as_nanos());
        out.key(b"read");
        out.unsigned(end.read);
        out.key(b"dropped");
        out.unsigned(end.dropped);
        out.object_end();
    } else {
        out.null();
    }
    out.object_end();
}

fn end_json(ending: c::OutputEnding, out: &mut Encoder) {
    match ending {
        c::OutputEnding::Exited { code } => {
            out.object_start();
            out.key(b"exited");
            out.object_start();
            out.key(b"code");
            out.unsigned(u64::from(code));
            out.object_end();
            out.object_end();
        }
        c::OutputEnding::Signalled { signal } => {
            out.object_start();
            out.key(b"signalled");
            out.object_start();
            out.key(b"signal");
            out.unsigned(u64::from(signal));
            out.object_end();
            out.object_end();
        }
        c::OutputEnding::Deadline => out.string(b"deadline"),
        c::OutputEnding::Cancelled => out.string(b"cancelled"),
    }
}

fn section_json(section: &Section, out: &mut Encoder) {
    out.object_start();
    out.key(b"attempt");
    out.unsigned(section.name.attempt);
    out.key(b"process");
    out.unsigned(u64::from(section.name.number));
    out.key(b"from");
    out.unsigned(section.from);
    out.key(b"lines");
    out.array_start();
    for DecodedLine { located: LocatedLine { at, line }, .. } in &section.lines {
        out.object_start();
        out.key(b"at");
        out.unsigned(*at);
        match line {
            Line::Text { runs, .. } => {
                out.key(b"runs");
                out.array_start();
                for run in runs.as_ref() {
                    out.object_start();
                    out.key(b"pipe");
                    out.string(match run.pipe {
                        c::OutputPipe::Stdout => b"stdout",
                        c::OutputPipe::Stderr => b"stderr",
                    });
                    out.key(b"text");
                    out.string(&run.text);
                    out.object_end();
                }
                out.array_end();
            }
            Line::Gap { bytes } => {
                out.key(b"gap");
                out.unsigned(*bytes);
            }
            Line::End(end) => {
                out.key(b"end");
                end_json(end.ending, out);
            }
        }
        out.object_end();
    }
    out.array_end();
    out.object_end();
}
