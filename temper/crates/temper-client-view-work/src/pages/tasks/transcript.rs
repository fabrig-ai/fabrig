//! The compact task transcript (temper/docs/design/client/pages/tasks.md, 3).
use super::{Census, facts, key};
use crate::{
    accounts::words::join,
    look,
    words::{Shell, Word, Words},
};
use jig_client::{
    contract as c,
    thread::{Thread, window::End},
};
use skein_lib::Map;
use skein_ui::{Builder, Role, Run, phrases::Hole};

pub(super) fn draw(b: &mut Builder, view: &Census<'_>, task: &c::Task, thread: &Thread) {
    let brief = &task.spec.specification.words;
    let has_brief = thread.lines.edges.reaches(End::After)
        && !thread.page_cut
        && task.spec_revision.value == 0
        && !brief.cut
        && !brief.bytes().is_empty();
    let mut admitted = Map::with_capacity(thread.lines.rows.len());
    for row in thread.lines.rows.as_slice().iter().rev() {
        let source = &row.source;
        let (number, sender, words) = match &source.line {
            c::Activity::Words { message, by, words, .. } => (*message, *by, words.bytes()),
            c::Activity::Heard(word) => (word.number, word.from, word.words.bytes()),
            c::Activity::Turn { reply, read, .. } => {
                // The exact committed read names one admission, not every word
                // below its fence. Use it once, even if the turn bytes are missing.
                let incoming = match read {
                    Some(number) => admitted.remove(number),
                    None => None,
                };
                // Reply 1 is the task's first turn, even when attempts have changed.
                let brief = if has_brief && *reply == 1 { Some(brief.bytes()) } else { None };
                entry(b, view, task, row, brief, incoming);
                continue;
            }
            c::Activity::TalkOpened { .. }
            | c::Activity::TalkEnded { .. }
            | c::Activity::Notified { .. }
            | c::Activity::RunBegan { .. }
            | c::Activity::RunEnded { .. }
            | c::Activity::Decided { .. }
            | c::Activity::Milestone { .. }
            | c::Activity::NowWritten { .. }
            | c::Activity::Stood { .. }
            | c::Activity::SessionEnded { .. }
            | c::Activity::Kept { .. } => continue,
        };
        let _: Option<(c::Requester, &[u8])> =
            admitted.insert(number, (sender, words)).expect("one admission per activity row");
    }
}

fn entry(
    b: &mut Builder,
    view: &Census<'_>,
    task: &c::Task,
    row: &c::DecodedActivityLine,
    brief: Option<&[u8]>,
    incoming: Option<(c::Requester, &[u8])>,
) {
    let turn = match row.decoded_turn() {
        Some((_, turn)) => Some(turn),
        None => None,
    };
    if brief.is_none() && incoming.is_none() && !visible(turn) {
        return;
    }
    let w = view.words;
    b.open(Role::Slot);
    b.key(key(126, row.source.position, 0));
    b.style(look::TASKS_TURN);
    paragraph(b, look::TASKS_TURN_CLOCK, &w.call_clock(row.source.at));
    b.open(Role::Slot);
    b.style(look::TASKS_TURN_BODY);
    if let Some(words) = brief {
        let by = facts::requester(view, task, task.requester, None).unwrap_or(w.say(Word::TasksBrief, &[]));
        input(b, w, &by, words);
    }
    if let Some((sender, words)) = incoming {
        let by = match sender {
            c::Requester::Deployment { project } => {
                w.say(Word::TasksFromDeployment, &[Hole::Number(u64::from(project))])
            }
            c::Requester::Task(_) | c::Requester::Person(_) => {
                facts::requester(view, task, sender, None).expect("supplied task or person sender")
            }
        };
        input(b, w, &by, words);
    }
    if let Some(turn) = turn {
        for message in &turn.messages {
            if message.speaker == c::Speaker::Assistant {
                for block in &message.blocks {
                    if let c::Block::Text(words) = block
                        && !words.bytes().is_empty()
                    {
                        paragraph(b, look::TASKS_TURN_WORDS, words.bytes());
                    }
                }
            }
        }
        for message in &turn.messages {
            for block in &message.blocks {
                if let c::Block::Call(call) = block {
                    call_entry(b, w, call);
                }
            }
        }
    }
    b.close();
    b.close();
}

fn visible(turn: Option<&c::Turn>) -> bool {
    let Some(turn) = turn else { return false };
    for message in &turn.messages {
        for block in &message.blocks {
            match block {
                c::Block::Call(_) => return true,
                c::Block::Text(words) if message.speaker == c::Speaker::Assistant && !words.bytes().is_empty() => {
                    return true;
                }
                c::Block::Text(_) | c::Block::Opaque { .. } | c::Block::Result { .. } => {}
            }
        }
    }
    false
}

fn input(b: &mut Builder, w: &Words, by: &[u8], words: &[u8]) {
    if words.is_empty() {
        paragraph(b, look::TASKS_TURN_INPUT, by);
        return;
    }
    let separator = w.say(Word::ToolSeparator, &[]);
    if w.shell == Shell::Browser {
        b.open(Role::Disclosure);
        b.style(look::TASKS_TURN_INPUT);
        b.name(&join(&[by, &separator, &facts::one_line(words)]));
        paragraph(b, look::TASKS_TURN_INPUT_WHOLE, words);
        b.close();
    } else {
        b.open(Role::Paragraph);
        b.style(look::TASKS_TURN_INPUT);
        b.text(Run::Plain, by);
        b.text(Run::Plain, &separator);
        b.text(Run::Plain, words);
        b.close();
    }
}

fn paragraph(b: &mut Builder, style: skein_ui::Style, words: &[u8]) {
    b.open(Role::Paragraph);
    b.style(style);
    b.text(Run::Plain, words);
    b.close();
}

fn call_entry(b: &mut Builder, w: &Words, call: &c::Call) {
    let separator = w.say(Word::ToolSeparator, &[]);
    let tool = facts::one_line(call.tool.bytes());
    let input = facts::one_line(call.input.bytes());
    b.open(Role::Group);
    b.style(look::TASKS_CALL);
    b.open(Role::Paragraph);
    b.style(look::TASKS_CALL_INPUT);
    b.text(Run::Plain, &tool);
    if !input.is_empty() {
        b.text(Run::Plain, &separator);
        b.text(Run::Plain, &input);
    }
    b.close();
    if let Some(outcome) = &call.outcome {
        b.open(Role::Paragraph);
        b.style(look::TASKS_CALL_OUTCOME);
        if call.failed {
            b.style(look::TASKS_SIGNAL);
        }
        b.text(Run::Plain, &facts::one_line(outcome.bytes()));
        b.close();
    }
    b.close();
}
