//! A job's output region (temper/docs/design/client/pages/task-output.md, 2–5, 7).
use crate::{
    bindings::Bindings,
    look,
    words::{Shell, Word, Words, grouped},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::bytes::copy_of;
use skein_ui::{Builder, Key, Role, Run, State, phrases::Hole};
use temper_client_domain::pages::{
    Act, chats,
    task_output::{Output, ReadState, Shown},
};
use temper_client_view_parts::output::{self, Line, LocatedLine};

pub(super) fn main(b: &mut Builder, task: &c::Task, output: &Output, words: &Words, bindings: &mut Bindings) {
    b.open(Role::Region);
    b.style(look::OUTPUT);
    let label = words.say(Word::Output, &[]);
    b.name(&label);
    text(b, Role::Heading { level: 2 }, &label);
    let mut attempt = None;
    for place in output.processes() {
        if attempt != Some(place.attempt) {
            attempt = Some(place.attempt);
            let heading = words.say(Word::OutputAttempt, &[Hole::Number(place.attempt)]);
            text(b, Role::Heading { level: 3 }, &heading);
        }
        row(b, place, output.shown(), task.output, words, bindings);
    }
    let status = match output.processes_state() {
        ReadState::Unanswered => Some(Word::OutputReading),
        ReadState::Ready if output.processes().is_empty() => {
            if task.result.is_some() || chats::ended(&task.chip) {
                Some(Word::OutputNotKept)
            } else {
                Some(Word::OutputEmpty)
            }
        }
        ReadState::Ready => None,
        ReadState::Gone => Some(Word::OutputGone),
        ReadState::Failed => Some(Word::OutputFailed),
    };
    if let Some(word) = status {
        text(b, Role::Status, &words.say(word, &[]));
    }
    if output.processes_cut() {
        text(b, Role::Paragraph, &words.say(Word::OutputCut, &[]));
    }
    if let Some(shown) = output.shown() {
        let log_status = match shown.state() {
            ReadState::Unanswered => Some(Word::OutputReading),
            ReadState::Ready => None,
            ReadState::Gone => Some(Word::OutputGone),
            ReadState::Failed => Some(Word::OutputFailed),
        };
        if let Some(word) = log_status
            && Some(word) != status
        {
            text(b, Role::Status, &words.say(word, &[]));
        }
        log(b, shown, output.reading(), words, bindings);
    }
    b.close();
}

fn row(
    b: &mut Builder,
    place: &c::OutputProcess,
    shown: Option<&Shown>,
    frontier: Option<c::OutputFrontier>,
    words: &Words,
    bindings: &mut Bindings,
) {
    let detail = if let Some(end) = place.end {
        pair(words, ending(words, end.ending), duration(words, place, end))
    } else if let Some(frontier) = frontier
        && !frontier.ended
        && frontier.attempt == place.attempt
        && frontier.process == place.process
    {
        words.say(Word::OutputRunningSince, &[Hole::Name(words.turn_clock(place.started))])
    } else {
        words.say(Word::OutputNoEnd, &[])
    };
    let line = pair(words, copy_of(place.label.bytes()), detail);
    b.open(Role::Slot);
    b.key(process_key(155, place));
    b.open(Role::Button);
    b.style(look::OUTPUT_PROCESS);
    b.name(&line);
    if let Some(shown) = shown
        && shown.place().attempt == place.attempt
        && shown.place().process == place.process
    {
        b.state(State::Pressed);
    }
    b.bind(bindings.insert(Act::ShowProcess { attempt: place.attempt, process: place.process }));
    b.text(Run::Plain, &line);
    b.close();
    b.close();
}

fn log(b: &mut Builder, shown: &Shown, reading: bool, words: &Words, bindings: &mut Bindings) {
    let place = shown.place();
    let records = shown.records();
    let head = shown.holds_head();
    let end = shown.holds_end();
    let loaded = head || end || !records.is_empty();
    b.open(Role::Slot);
    // The first page replaces the empty placeholder and opens at its own end.
    // Later reads keep this log and its scroll position.
    b.key(process_key(if loaded { 156 } else { 157 }, place));
    b.open(Role::Log);
    b.style(look::OUTPUT_LOG);
    b.name(&words.say(Word::OutputOf, &[Hole::Name(copy_of(place.label.bytes()))]));
    if !head || !end {
        b.bind(bindings.reading_edges(!head, !end));
    }
    if !end {
        b.state(State::Continues);
    }
    if reading || shown.state() != ReadState::Ready {
        b.state(State::Busy);
    }
    for line in output::located_lines(&records).as_ref() {
        draw_line(b, line, place, words);
    }
    b.close();
    if words.shell == Shell::Browser {
        b.open(Role::Button);
        b.style(look::LATEST);
        b.name(&words.say(Word::Latest, &[]));
        b.state(State::ToLogEnd);
        if loaded && !end {
            b.bind(bindings.insert(Act::Latest));
        }
        b.close();
    }
    b.close();
}

fn draw_line(b: &mut Builder, located: &LocatedLine, place: &c::OutputProcess, words: &Words) {
    let kind = match &located.line {
        Line::Text { .. } => 158,
        Line::Gap { .. } => 159,
        Line::End(_) => 160,
    };
    b.open(Role::Slot);
    b.key(Key { owner: look::owner(), kind, a: located.at, b: 0 });
    b.open(Role::Paragraph);
    match &located.line {
        Line::Text { runs, .. } => {
            // A blank line occupies a row even in the shell that prints the tree.
            if runs.is_empty() {
                b.text(Run::Plain, b" ");
            }
            for run in runs.as_ref() {
                draw_run(b, run);
            }
        }
        Line::Gap { bytes } => {
            b.style(look::OUTPUT_GAP);
            b.text(Run::Plain, &words.say(Word::OutputGap, &[Hole::Name(grouped(*bytes))]));
        }
        Line::End(end) => {
            b.style(look::OUTPUT_END);
            let line = words.say(
                Word::OutputEnd,
                &[Hole::Name(ending(words, end.ending)), Hole::Name(duration(words, place, *end))],
            );
            b.text(Run::Plain, &line);
        }
    }
    b.close();
    b.close();
}

fn draw_run(b: &mut Builder, run: &output::Run) {
    // Long lines use more inline nodes, not a cut or a forced line break.
    // A non-final part uses at least 509 bytes after aligning to a scalar.
    let mut remaining = run.text.as_ref();
    for _ in 0..remaining.len().div_ceil(509) {
        if remaining.is_empty() {
            break;
        }
        let prefix = skein_lib::bytes::utf8_prefix(remaining, 512);
        b.open(Role::Text);
        match run.pipe {
            c::OutputPipe::Stdout => (),
            c::OutputPipe::Stderr => b.style(look::OUTPUT_STDERR),
        }
        b.run(Run::Plain, prefix);
        b.close();
        remaining = remaining.get(prefix.len()..).expect("the prefix is part of the run");
    }
}

fn ending(words: &Words, ending: c::OutputEnding) -> Box<[u8]> {
    match ending {
        c::OutputEnding::Exited { code } => words.say(Word::OutputExit, &[Hole::Number(u64::from(code))]),
        c::OutputEnding::Signalled { signal } => words.say(Word::OutputSignal, &[Hole::Number(u64::from(signal))]),
        c::OutputEnding::Deadline => words.say(Word::OutputDeadline, &[]),
        c::OutputEnding::Cancelled => words.say(Word::OutputCancelled, &[]),
    }
}

fn duration(words: &Words, place: &c::OutputProcess, end: c::OutputEnd) -> Box<[u8]> {
    let seconds = end.ended.as_nanos().saturating_sub(place.started.as_nanos()).div_euclid(1_000_000_000);
    let minutes = seconds.div_euclid(60);
    if seconds < 60 {
        words.say(Word::OutputSeconds, &[Hole::Number(seconds)])
    } else if minutes < 60 {
        words.say(Word::OutputMinutesSeconds, &[Hole::Number(minutes), Hole::Number(seconds.rem_euclid(60))])
    } else {
        words.say(Word::TimeHoursMinutes, &[Hole::Number(minutes.div_euclid(60)), Hole::Number(minutes.rem_euclid(60))])
    }
}

fn pair(words: &Words, first: Box<[u8]>, second: Box<[u8]>) -> Box<[u8]> {
    words.say(Word::OutputRow, &[Hole::Name(first), Hole::Name(second)])
}

fn process_key(kind: u16, place: &c::OutputProcess) -> Key {
    Key { owner: look::owner(), kind, a: place.attempt, b: u64::from(place.process) }
}

fn text(b: &mut Builder, role: Role, text: &[u8]) {
    b.open(role);
    b.text(Run::Plain, text);
    b.close();
}
