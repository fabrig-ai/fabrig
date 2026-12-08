//! Browser handed files (temper/docs/design/client/pages/chat/files.md, 4.2).
use super::{Bindings, Word, Words, look, text};
use alloc::boxed::Box;
use jig_client::{Handle, contract as c, thread::Line};
use skein_lib::{Map, Queue};
use skein_ui::{Builder, Key, Role, phrases::Hole};
use temper_client_domain::{
    address::print_handed_preview,
    forge::words::lossy,
    pages::{
        Act,
        chat::{Chat, Copy},
    },
};
use temper_client_protocol_wire::v1::{CEILINGS, HandedFileLine};

/// One browser visit retains the last kept list and at most one list's worth of drops.
#[derive(Debug)]
pub struct HandedFiles {
    document: Handle,
    kept: Box<[HandedFileLine]>,
    dropped: Queue<HandedFileLine>,
}

impl HandedFiles {
    pub fn sync(visit: &mut Option<Self>, chat: &Chat) {
        if let Some(known) = visit.as_ref()
            && known.document != chat.document
        {
            *visit = None;
        }
        // A pending or lost read does not prove that any file has been dropped.
        let Copy::Held(copy) = chat.copy() else { return };
        let files = copy.handed_files.as_slice();
        if files.is_empty() && visit.is_none() {
            return;
        }
        if visit.is_none() {
            *visit = Some(Self {
                document: chat.document,
                kept: Box::default(),
                dropped: Queue::with_capacity(CEILINGS.copy_answer_handed_files),
            });
        }
        let known = visit.as_mut().expect("visit began above");
        if known.kept.as_ref() == files {
            return;
        }
        let prior = core::mem::replace(&mut known.kept, files.into());
        // The copy lists newest first; on a full queue keep newer drops.
        for file in prior.into_iter().rev() {
            if !listed(files, file.number) {
                if known.dropped.room() == 0 {
                    known.dropped.pop();
                }
                known.dropped.push(file);
            }
        }
    }
}

fn listed(files: &[HandedFileLine], number: u64) -> bool {
    for file in files {
        if file.number == number {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Reply { turn: c::TurnName, block: Block },
    End { position: u64 },
    Outside,
}

type Block = (usize, usize);

pub(super) struct Anchors<'a> {
    task: u64,
    kept: &'a [HandedFileLine],
    dropped: &'a Queue<HandedFileLine>,
    runs: Map<u64, Place>,
}

impl<'a> Anchors<'a> {
    pub(super) fn read(chat: &'a Chat, visit: &'a HandedFiles, lines: &[Line<'_>], rows: u32) -> Self {
        let kept = match chat.copy() {
            Copy::Held(copy) => copy.handed_files.as_slice(),
            Copy::None | Copy::Unknown => &[],
        };
        let dropped = &visit.dropped;
        let mut runs = Map::with_capacity(CEILINGS.copy_answer_handed_files.saturating_mul(2));
        for file in kept {
            runs.insert(file.run, Place::Outside).expect("handed attempts fit");
        }
        for file in dropped {
            runs.insert(file.run, Place::Outside).expect("handed attempts fit");
        }
        if !runs.is_empty() {
            // Keep the last drawn reply in each attempt. A later empty or
            // tool-only turn does not take this anchor away from its reply.
            for line in lines {
                match line {
                    Line::Turn { name, turn, .. }
                        if let Some(place) = runs.get_mut(&name.attempt)
                            && let Some(block) = last_reply(turn, rows) =>
                    {
                        *place = Place::Reply { turn: *name, block };
                    }
                    Line::Activity { line }
                        if let c::Activity::RunEnded { attempt, .. } = line.source.line
                            && let Some(place @ (Place::Outside | Place::End { .. })) = runs.get_mut(&attempt) =>
                    {
                        *place = Place::End { position: line.source.position };
                    }
                    Line::Activity { .. }
                    | Line::Turn { .. }
                    | Line::Words { .. }
                    | Line::Undecoded { .. }
                    | Line::Provisional { .. } => {}
                }
            }
        }
        Self { task: chat.task, kept, dropped, runs }
    }

    pub(super) fn at_end(&self, attempt: u64, position: u64) -> bool {
        self.runs.get(&attempt) == Some(&Place::End { position })
    }

    pub(super) fn reply(&self, turn: c::TurnName) -> Option<Block> {
        match self.runs.get(&turn.attempt)? {
            Place::Reply { turn: last, block } if *last == turn => Some(*block),
            Place::Reply { .. } | Place::End { .. } | Place::Outside => None,
        }
    }

    pub(super) fn draw(&self, b: &mut Builder, attempt: u64, words: &Words, bindings: &mut Bindings) {
        for file in self.dropped {
            if file.run == attempt && !listed(self.kept, file.number) {
                row(b, self.task, file, false, words, bindings);
            }
        }
        for file in self.kept.iter().rev() {
            if file.run == attempt {
                row(b, self.task, file, true, words, bindings);
            }
        }
    }
}

fn last_reply(turn: &c::Turn, rows: u32) -> Option<Block> {
    let bound = usize::try_from(rows).expect("row bound fits");
    for (message_at, message) in turn.messages.iter().take(bound).enumerate().rev() {
        if message.speaker != c::Speaker::Assistant {
            continue;
        }
        for (block_at, block) in message.blocks.iter().take(bound).enumerate().rev() {
            if let c::Block::Text(value) = block
                && !value.bytes().is_empty()
            {
                return Some((message_at, block_at));
            }
        }
    }
    None
}

fn row(b: &mut Builder, task: u64, file: &HandedFileLine, kept: bool, words: &Words, bindings: &mut Bindings) {
    b.open(Role::Slot);
    b.key(Key { a: file.number, ..super::fixed_key(59) });
    b.style(look::HANDED_FILE);
    let name = Hole::Name(lossy(&file.name));
    let label = if file.size == 1 {
        words.say(Word::HandedFileByte, &[name])
    } else {
        words.say(Word::HandedFileBytes, &[name, Hole::Number(u64::from(file.size))])
    };
    text(b, Role::Paragraph, &label);
    if kept {
        super::control(
            b,
            bindings,
            Role::Button,
            &words.say(Word::HandedFileDownload, &[]),
            Act::Download { number: file.number },
        );
        if let Some(suffix) = file.name.get(file.name.len().saturating_sub(5)..)
            && suffix.eq_ignore_ascii_case(b".html")
        {
            let address = print_handed_preview(task, file.number);
            b.open(Role::Link);
            let label = words.say(Word::HandedFilePreview, &[]);
            b.name(&label);
            b.text(skein_ui::Run::Plain, &label);
            b.new_tab_path(&address);
            b.close();
        }
    } else {
        text(b, Role::Paragraph, &words.say(Word::HandedFileDropped, &[]));
    }
    b.close();
}
