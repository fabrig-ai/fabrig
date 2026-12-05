//! Compact and Raw task transcripts (temper/docs/design/client/pages/tasks.md, 3).
use super::{Census, facts, key};
use crate::{
    accounts::words::join,
    common::chat_line,
    look,
    words::{Shell, Word, Words},
};
use jig_client::{
    contract as c,
    thread::{Thread, window::End},
};
use skein_lib::{Map, Wall, Writer};
use skein_ui::{Builder, Key, Role, Run, State, phrases::Hole};

pub(super) fn draw(b: &mut Builder, view: &Census<'_>, task: &c::Task, thread: &Thread, raw: bool) {
    // The buffer grows only for calls in the already admitted activity window.
    let mut compact =
        if raw { None } else { Some(Compact { run: chat_line::Run::with_capacity(u32::MAX), end: None }) };
    let brief = &task.spec.specification.words;
    let has_brief = thread.lines.edges.reaches(End::After)
        && !thread.page_cut
        && task.spec_revision.value == 0
        && !brief.cut
        && !brief.bytes().is_empty();
    let mut admitted = Map::with_capacity(thread.lines.rows.len());
    let mut previous = None;
    for row in thread.lines.rows.as_slice().iter().rev() {
        let source = &row.source;
        let since = previous.replace(source.at);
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
                let inputs = Inputs { brief, incoming };
                match &mut compact {
                    Some(compact) => compact.entry(b, view, task, row, inputs, since),
                    None => raw_entry(b, view, task, row, inputs),
                }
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
    if let Some(compact) = &mut compact {
        compact.flush(b, view.words);
    }
}

struct Inputs<'a> {
    brief: Option<&'a [u8]>,
    incoming: Option<(c::Requester, &'a [u8])>,
}

impl Inputs<'_> {
    fn visible(&self) -> bool {
        self.brief.is_some() || self.incoming.is_some()
    }

    fn draw(&self, b: &mut Builder, view: &Census<'_>, task: &c::Task) {
        let w = view.words;
        if let Some(words) = self.brief {
            let by = facts::requester(view, task, task.requester, None).unwrap_or(w.say(Word::TasksBrief, &[]));
            input(b, w, &by, words);
        }
        if let Some((sender, words)) = self.incoming {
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
    }
}

struct Compact<'a> {
    run: chat_line::Run<'a>,
    end: Option<Key>,
}

impl<'a> Compact<'a> {
    fn flush(&mut self, b: &mut Builder, w: &Words) {
        if let Some(end) = self.end.take() {
            // Earlier can extend this run at its start without replacing the anchor.
            self.run.key(end);
            // Use the failure count on both shells; the outcome belongs on its row.
            self.run.flush(b, None, false, w, false);
        }
    }

    fn entry(
        &mut self,
        b: &mut Builder,
        view: &Census<'_>,
        task: &c::Task,
        row: &'a c::DecodedActivityLine,
        inputs: Inputs<'_>,
        mut since: Option<Wall>,
    ) {
        let w = view.words;
        let (position, at) = (row.source.position, row.source.at);
        if inputs.visible() {
            self.flush(b, w);
            open_entry(b, w, key(128, position, 0), at);
            inputs.draw(b, view, task);
            b.close();
            b.close();
        }
        let Some((_, turn)) = row.decoded_turn() else { return };
        if let Some(words) = thinking(turn) {
            self.flush(b, w);
            open_entry(b, w, key(129, position, 0), at);
            thinking_line(b, position, words);
            b.close();
            b.close();
        }
        // Input and thinking have their own slots; neither shifts the other anchors.
        let mut slot = 1_u64;
        for message in &turn.messages {
            for block in &message.blocks {
                match block {
                    c::Block::Thinking(_) => continue,
                    c::Block::Call(call) => {
                        self.end = Some(key(127, position, slot));
                        // Only the turn's first call can measure from the preceding activity.
                        self.run.call(call, at, since.take());
                    }
                    c::Block::Text(words) if message.speaker == c::Speaker::Assistant && !words.bytes().is_empty() => {
                        self.flush(b, w);
                        open_entry(b, w, key(128, position, slot), at);
                        paragraph(b, look::TASKS_TURN_WORDS, words.bytes());
                        b.close();
                        b.close();
                    }
                    // Call outcomes already belong to their call in this turn.
                    c::Block::Text(_) | c::Block::Result { .. } | c::Block::Opaque { .. } => {}
                }
                slot = slot.checked_add(1).expect("blocks fit the turn");
            }
        }
    }
}

fn raw_entry(b: &mut Builder, view: &Census<'_>, task: &c::Task, row: &c::DecodedActivityLine, inputs: Inputs<'_>) {
    let turn = match row.decoded_turn() {
        Some((_, turn)) => Some(turn),
        None => None,
    };
    let summary = match turn {
        Some(turn) => thinking(turn),
        None => None,
    };
    if !inputs.visible() && summary.is_none() && !visible(turn) {
        return;
    }
    let w = view.words;
    open_entry(b, w, key(126, row.source.position, 0), row.source.at);
    inputs.draw(b, view, task);
    if let Some(words) = summary {
        thinking_line(b, row.source.position, words);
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

fn open_entry(b: &mut Builder, w: &Words, key: Key, at: Wall) {
    b.open(Role::Slot);
    b.key(key);
    b.style(look::TASKS_TURN);
    paragraph(b, look::TASKS_TURN_CLOCK, &w.call_clock(at));
    b.open(Role::Slot);
    b.style(look::TASKS_TURN_BODY);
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
                c::Block::Text(_) | c::Block::Thinking(_) | c::Block::Opaque { .. } | c::Block::Result { .. } => {}
            }
        }
    }
    false
}

fn thinking(turn: &c::Turn) -> Option<&[u8]> {
    for message in &turn.messages {
        if message.speaker == c::Speaker::Assistant {
            for block in &message.blocks {
                if let c::Block::Thinking(words) = block
                    && !words.bytes().is_empty()
                {
                    return Some(words.bytes());
                }
            }
        }
    }
    None
}

fn thinking_line(b: &mut Builder, position: u64, words: &[u8]) {
    let mut size = Writer::measure(words.len());
    write_summary(&mut size, words);
    let mut plain = Writer::new(size.written());
    write_summary(&mut plain, words);
    // A Raw turn may acquire its incoming text when an earlier page arrives.
    b.open(Role::Slot);
    b.key(key(129, position, 1));
    b.open(Role::Disclosure);
    b.style(look::TASKS_TURN_THINKING);
    // One copy: the browser clips its summary when closed; the line shell prints the text.
    b.open(Role::Text);
    b.state(State::ShownFolded);
    b.run(Run::Plain, &plain.finish());
    b.close();
    b.close();
    b.close();
}

fn write_summary(plain: &mut Writer, words: &[u8]) {
    let mut start = 0;
    for (at, byte) in words.iter().enumerate() {
        if *byte == b'\n' {
            let end = at.checked_add(1).expect("line end fits");
            write_summary_line(plain, words.get(start..end).expect("one line"));
            start = end;
        }
    }
    write_summary_line(plain, words.get(start..).expect("remaining line"));
}

// Remove only standalone bold heading markers, not inline markup in the prose.
fn write_summary_line(plain: &mut Writer, line: &[u8]) {
    let heading = line.trim_ascii();
    if let Some(after_open) = heading.strip_prefix(b"**")
        && let Some(body) = after_open.strip_suffix(b"**")
        && !body.trim_ascii().is_empty()
        && skein_lib::bytes::find(body, b"**").is_none()
    {
        let start = line.len().checked_sub(line.trim_ascii_start().len()).expect("trim shortens the line");
        let (before, rest) = line.split_at_checked(start).expect("indent is within the line");
        let (_, after) = rest.split_at_checked(heading.len()).expect("heading is within the line");
        for part in [before, body, after] {
            plain.put(part).expect("display text only shrinks");
        }
    } else {
        plain.put(line).expect("display text fits the original bytes");
    }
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
