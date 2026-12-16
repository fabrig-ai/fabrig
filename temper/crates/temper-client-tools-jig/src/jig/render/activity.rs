//! Supplied activity and run text; the host is the sole source of provisional words.
use super::{Parts, ShellCall, Text, lists, task_source, turn};
use crate::jig::{
    Limits,
    call::{Call, Value, Values},
    runner::specification::Specification,
};
use alloc::boxed::Box;
use jig_client::{
    contract as c,
    thread::{Line, Thread},
};
pub(super) fn page(page: &c::ActivityPage, call: &Call, limits: &Limits, parts: &dyn Parts, out: &mut Text) {
    let task = crate::jig::call::number(call, 0).expect("activity task");
    if call.tool == crate::jig::rows::ACTIVITY_AT {
        out.put(b"brief: ");
        out.put(&task_source::read_on(task, c::TaskTextField::Specification, 0, Some(parts)));
        out.put(b"\ninstructions: ");
        out.put(&task_source::read_on(task, c::TaskTextField::Instructions, 0, Some(parts)));
        out.put(b"\n");
    }
    let rows = lists::activity_limit(call, limits.rows);
    let first = page.rows.len().saturating_sub(rows);
    for row in page.rows.as_slice().iter().skip(usize::try_from(first).expect("rows fit")) {
        line(row, task, call, limits, parts, out);
    }
    match read_on(page, call, limits.rows, parts) {
        Some(next) => {
            if call.tool == 3 {
                out.put(b"read with: ");
            } else {
                lists::read_on_prefix(page.rows.is_empty(), out);
            }
            out.put(&next);
            out.put(b"\n");
        }
        None if call.tool == 5 => out.put(b"no more\n"),
        None => {}
    }
}
pub(super) fn read_on(page: &c::ActivityPage, call: &Call, rows: u32, parts: &dyn Parts) -> Option<Box<[u8]>> {
    if page.rows.len() > lists::activity_limit(call, rows) {
        return Some(replay(call, parts));
    }
    if call.tool == 5
        && let Some(cursor) = &page.before
    {
        return Some(lists::read_on(parts, call, 1, cursor));
    }
    None
}
fn replay(call: &Call, parts: &dyn Parts) -> Box<[u8]> {
    let call = if call.tool == crate::jig::rows::TASK_AT {
        let task = crate::jig::call::number(call, 0).expect("task number");
        Call {
            tool: crate::jig::rows::ACTIVITY_AT,
            form: 0,
            values: Box::new([Some(Values::One(Value::Number(task))), None, None]),
            key: None,
        }
    } else {
        let mut call = call.clone();
        *call.values.get_mut(2).expect("activity limit") = None;
        call
    };
    parts.print_call(&call, b"", ShellCall::Text)
}

fn line(row: &c::DecodedActivityLine, task: u64, call: &Call, limits: &Limits, parts: &dyn Parts, out: &mut Text) {
    match &row.decoded {
        Some(value) => turn::text(task, value.name, &value.turn, call, limits, parts, out),
        None => owner(&row.source, out),
    }
}
fn owner(row: &c::ActivityLine, out: &mut Text) {
    out.number(row.position);
    out.put(b" \xc2\xb7 ");
    match &row.line {
        c::Activity::Words { words, .. } => out.words(words.bytes()),
        c::Activity::Heard(c::Word { kind: c::MessageKind::QuestionAnswered { question }, .. }) => {
            out.put(b"You answered question ");
            out.number(*question);
            out.put(b" in your inbox");
        }
        c::Activity::Heard(word) | c::Activity::Notified { word, .. } => message_words(&word.kind, &word.words, out),
        c::Activity::RunBegan { attempt, fresh, .. } => {
            out.put(b"run ");
            out.number(*attempt);
            out.put(b" began");
            if let Some(cause) = fresh {
                out.put(b" fresh: ");
                out.put(match cause {
                    c::RunFresh::Moved => b"its conversation ran on another endpoint",
                    c::RunFresh::Closed => b"its conversation was closed",
                    c::RunFresh::Cut => b"a turn was too large to load",
                    c::RunFresh::Limit => b"its conversation passed the resume limit",
                    c::RunFresh::Session => b"its session had ended",
                });
            }
        }
        c::Activity::RunEnded { attempt, end, .. } => run_ended(*attempt, end, out),
        c::Activity::Turn { attempt, turn: number, .. } => {
            out.put(b"turn ");
            turn::name(c::TurnName { attempt: *attempt, number: *number }, out);
            out.put(b" unreadable");
        }
        c::Activity::Decided { revision, llm, .. } => {
            out.put(b"decision ");
            out.number(*revision);
            if let Some(choice) = llm {
                decision_choice(choice, out);
            }
        }
        c::Activity::NowWritten { line, .. } => {
            out.put(b"Updated its status: ");
            out.put(line.bytes());
        }
        c::Activity::Stood { .. } | c::Activity::Kept { .. } => out.put(b"parked"),
        c::Activity::TalkOpened { party } => {
            out.put(b"Talk opened by party ");
            out.number(*party);
        }
        c::Activity::TalkEnded { lapsed, .. } => out.put(if *lapsed { b"Talk lapsed" } else { b"Talk ended" }),
        c::Activity::SessionEnded { end, .. } => {
            out.put(b"session ended");
            match end {
                c::SessionEnd::Talk => out.put(b" by a talk"),
                c::SessionEnd::Left => out.put(b" as its person left"),
                c::SessionEnd::Quiet
                | c::SessionEnd::Bound
                | c::SessionEnd::Unoffered
                | c::SessionEnd::Fresh
                | c::SessionEnd::Closed
                | c::SessionEnd::Rules => {}
            }
        }
        c::Activity::Milestone { .. } => out.put(b"phase changed"),
    }
    out.put(b"\n");
}
fn run_ended(attempt: u64, end: &c::RunEnd, out: &mut Text) {
    out.put(b"run ");
    out.number(attempt);
    if let c::RunEnd::Suspended { worker, why } = end {
        out.put(b" suspended: worker ");
        out.number(u64::from(*worker));
        out.put(match why {
            c::SuspendWhy::Stopped => b" stopped",
            c::SuspendWhy::Restarted => b" restarted without it",
        });
        return;
    }
    out.put(b" ended");
    match end {
        c::RunEnd::Failed { invalid_reason: Some(reason), unreadable, .. } => match reason {
            c::InvalidReason::Form => out.put(b": its result broke its contract (form)"),
            c::InvalidReason::Verdict => out.put(b": its result broke its contract (verdict)"),
            c::InvalidReason::Words => out.put(b": its result broke its contract (words)"),
            c::InvalidReason::Change => out.put(b": its result broke its contract (change)"),
            c::InvalidReason::Followups => out.put(b": its result broke its contract (followups)"),
            c::InvalidReason::UnreadableResult => {
                out.put(b": its result couldn't be read");
                unreadable_suffix(unreadable.as_deref(), out);
            }
        },
        c::RunEnd::Parked
        | c::RunEnd::Finished
        | c::RunEnd::Cancelled
        | c::RunEnd::Refused
        | c::RunEnd::Suspended { .. }
        | c::RunEnd::Failed { invalid_reason: None, .. } => {}
    }
}
pub(super) fn unreadable_suffix(why: Option<&str>, out: &mut Text) {
    if let Some(why) = why {
        out.put(b": ");
        out.put(why.as_bytes());
    }
}
fn decision_choice(choice: &c::LlmChoice, out: &mut Text) {
    if let Some(main) = &choice.main {
        out.put(b" \xc2\xb7 model ");
        decision_model(main, out);
    }
    for subagent in choice.subagents.iter().flatten() {
        out.put(b" \xc2\xb7 sub-agent model ");
        decision_model(subagent, out);
    }
    if let Some(later) = &choice.later {
        if let Some(main) = &later.main {
            out.put(b" \xc2\xb7 later model ");
            decision_model(main, out);
        }
        for subagent in later.subagents.iter().flatten() {
            out.put(b" \xc2\xb7 later sub-agent model ");
            decision_model(subagent, out);
        }
    }
    if let Some(account) = choice.account {
        out.put(b" \xc2\xb7 account ");
        out.number(u64::from(account));
    }
}

fn decision_model(model: &c::ModelEffort, out: &mut Text) {
    out.words(model.model.bytes());
    if let Some(effort) = &model.effort {
        out.put(b" ");
        out.words(effort.bytes());
    }
    if let Some(speed) = &model.speed {
        out.put(b" at ");
        out.words(speed.bytes());
    }
}

fn message_words(kind: &c::MessageKind, words: &c::Text, out: &mut Text) {
    if let c::MessageKind::Result(c::WordResult::Verdict { code, .. }) = kind {
        out.put(b"verdict ");
        out.number(u64::from(*code));
        out.put(b" \xc2\xb7 ");
    }
    out.words(words.bytes());
}

pub(super) fn chat(
    thread: &Thread,
    asked: Option<&Specification>,
    call: &Call,
    limits: &Limits,
    parts: &dyn Parts,
    out: &mut Text,
) {
    if let Some(asked) = asked {
        // Keep room for the page's lines before spending any on the request.
        let mut room = Text::with_room(out.room());
        if room.room() > 0 {
            chat_lines(thread, call, limits, parts, &mut room);
        }
        out.put(b"asked: ");
        task_source::asked_text(thread.task, asked, room.room(), parts, out);
        out.put(b"\n");
    }
    chat_lines(thread, call, limits, parts, out);
}

fn chat_lines(thread: &Thread, call: &Call, limits: &Limits, parts: &dyn Parts, out: &mut Text) {
    let start = out.written();
    for entry in thread.lines().into_boxed() {
        match entry {
            Line::Turn { name, turn: value, .. } => {
                turn::text(thread.task, name, &c::TurnRead::Decoded(value.clone()), call, limits, parts, out);
            }
            Line::Undecoded { name, why, .. } => {
                turn::text(thread.task, name, &c::TurnRead::Undecodable { why }, call, limits, parts, out);
            }
            Line::Words { by, words, .. } => {
                if let Some(by) = by {
                    out.words(by.name.bytes());
                    out.put(b": ");
                }
                out.words(words);
                out.put(b"\n");
            }
            Line::Provisional { name, text, .. } => {
                out.put(b"provisional ");
                turn::name(name.turn(), out);
                out.put(b": ");
                out.words(text);
                out.put(b"\n");
            }

            Line::Activity { line: row } => line(row, thread.task, call, limits, parts, out),
        }
    }
    for part in thread.parts(limits.rows, thread.live.as_slice()).into_boxed() {
        turn::reference_text(&part, out);
    }
    let after = match &thread.lines.edges.after {
        jig_client::thread::window::Edge::More(cursor) => Some(cursor),
        jig_client::thread::window::Edge::End | jig_client::thread::window::Edge::Dropped => None,
    };
    lists::next(parts, call, 1, after, out.written() == start, out);
}
pub(super) fn run(delivery: &c::Delivery, text: Option<&c::RunText>, out: &mut Text) {
    out.put(b"run: ");
    match delivery {
        c::Delivery::Run(run) => {
            out.number(run.attempt);
            out.put(b"\n");
        }
        c::Delivery::RunState(run) => {
            match run.attempt {
                Some(attempt) => out.number(attempt),
                None => out.put(b"none"),
            }
            out.put(b"\n");
            if let Some(call) = &run.call {
                out.put(b"call: ");
                out.put(call.tool.bytes());
                out.put(b"\n");
                out.words(call.input.bytes());
                out.put(b"\n");
            }
        }

        c::Delivery::Project(_)
        | c::Delivery::Me(_)
        | c::Delivery::Task(_)
        | c::Delivery::Proposal(_)
        | c::Delivery::Tree(_)
        | c::Delivery::Chips(_)
        | c::Delivery::Inbox(_)
        | c::Delivery::Tasks(_)
        | c::Delivery::Settings(_)
        | c::Delivery::Deployment(_)
        | c::Delivery::Terminal(_)
        | c::Delivery::Summary(_)
        | c::Delivery::Accounts(_) => unreachable!("run watch delivers a run"),
    }
    if let Some(text) = text {
        out.put(b"provisional: ");
        out.words(text.text.bytes());
        out.put(b"\n");
    }
}

#[cfg(test)]
mod tests {
    use super::{Text, c, owner};
    #[test]
    fn run_beginnings_print_each_fresh_cause() {
        for (fresh, expected) in [
            (None, b"1 \xc2\xb7 run 3 began\n".as_slice()),
            (Some(c::RunFresh::Moved), b"1 \xc2\xb7 run 3 began fresh: its conversation ran on another endpoint\n"),
            (Some(c::RunFresh::Closed), b"1 \xc2\xb7 run 3 began fresh: its conversation was closed\n"),
            (Some(c::RunFresh::Cut), b"1 \xc2\xb7 run 3 began fresh: a turn was too large to load\n"),
            (Some(c::RunFresh::Limit), b"1 \xc2\xb7 run 3 began fresh: its conversation passed the resume limit\n"),
            (Some(c::RunFresh::Session), b"1 \xc2\xb7 run 3 began fresh: its session had ended\n"),
        ] {
            let row = c::ActivityLine {
                task: 7,
                position: 1,
                at: skein_lib::Wall::EPOCH,
                line: c::Activity::RunBegan { attempt: 3, why: c::RunWhy::Ready, resumed: false, fresh },
            };
            let mut measured = Text::measure();
            owner(&row, &mut measured);
            let mut out = Text::writing_exact(measured);
            owner(&row, &mut out);
            assert_eq!(out.finish().as_ref(), expected);
        }
    }
    #[test]
    fn suspended_runs_print_the_worker_and_cause() {
        for (why, expected) in [
            (c::SuspendWhy::Stopped, b"run 4 suspended: worker 2 stopped".as_slice()),
            (c::SuspendWhy::Restarted, b"run 4 suspended: worker 2 restarted without it"),
        ] {
            let end = c::RunEnd::Suspended { worker: 2, why };
            let mut measured = Text::measure();
            super::run_ended(4, &end, &mut measured);
            let mut out = Text::writing_exact(measured);
            super::run_ended(4, &end, &mut out);
            assert_eq!(out.finish().as_ref(), expected);
        }
    }
}

#[cfg(test)]
pub(super) fn model_decision() -> c::ActivityLine {
    let name = |name: &[u8]| c::Text::new(name.into(), 32).unwrap();
    c::ActivityLine {
        task: 1,
        position: 11,
        at: skein_lib::Wall::EPOCH,
        line: c::Activity::Decided {
            revision: 2,
            proposal: None,
            llm: Some(c::LlmChoice {
                account: None,
                main: Some(c::ModelEffort { model: name(b"gpt-6.2-sol"), effort: Some(name(b"high")), speed: None }),
                subagents: Some(skein_lib::List::with_capacity(0)),
                later: None,
            }),
        },
    }
}

#[cfg(test)]
#[test]
fn plain_activity_names_the_new_model_after_the_decision() {
    const TEXT_BYTES: u32 = 512;
    let row = model_decision();
    let mut structural = Text::measure();
    owner(&row, &mut structural);
    let structural = structural.structural();
    let mut measure = Text::bounded(TEXT_BYTES, structural);
    owner(&row, &mut measure);
    let mut out = measure.writing(TEXT_BYTES, structural);
    owner(&row, &mut out);
    assert_eq!(out.finish().as_ref(), "11 · decision 2 · model gpt-6.2-sol high\n".as_bytes());
}
