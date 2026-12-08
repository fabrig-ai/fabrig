//! Handed files in the terminal (temper/docs/design/client/tui/pages/copy.md, 10.1).
use super::{TranscriptEntry, Word, Words, look, text};
use crate::{Arrow, Event, limits};
use alloc::boxed::Box;
use jig_client::Handle;
use skein_lib::{List, Map};
use skein_ui::{Builder, Role, phrases::Hole};
use temper_client_domain::{
    forge::words::lossy,
    pages::{
        Act,
        chat::{
            Chat, Copy,
            files::{DownloadFailure, DownloadNotice, Saved},
        },
    },
};
use temper_client_protocol_wire::v1 as w;

// A fresh page does not infer a history from gaps in the numbers. Keep only facts
// this visit saw, without any contents; a still-unread answer is not an eviction.
#[derive(Debug)]
pub(in crate::view) struct Watch {
    document: Handle,
    kept: List<w::HandedFileLine>,
    dropped: List<w::HandedFileLine>,
}

impl Watch {
    pub(in crate::view) fn sync(visit: &mut Option<Self>, chat: Option<&Chat>) {
        let Some(chat) = chat else {
            *visit = None;
            return;
        };
        if let Some(prior) = visit.as_ref()
            && prior.document != chat.document
        {
            *visit = None;
        }
        let Copy::Held(copy) = chat.copy() else { return };
        if copy.handed_files.is_empty() && visit.is_none() {
            return;
        }
        let visit = visit.get_or_insert(Self {
            document: chat.document,
            kept: List::with_capacity(0),
            dropped: List::uncapped(),
        });
        if visit.kept == copy.handed_files {
            return;
        }
        for former in core::mem::replace(&mut visit.kept, copy.handed_files.clone()).into_boxed() {
            if !listed(&copy.handed_files, former.number) {
                visit.dropped.push(former).expect("watched file metadata fits memory");
            }
        }
    }

    pub(in crate::view) fn dropped(visit: Option<&Self>) -> &[w::HandedFileLine] {
        match visit {
            Some(visit) => visit.dropped.as_slice(),
            None => &[],
        }
    }
}

fn listed(files: &List<w::HandedFileLine>, number: u64) -> bool {
    for file in files {
        if file.number == number {
            return true;
        }
    }
    false
}

pub(super) fn draw_hints(b: &mut Builder, files: &[Marked]) {
    for file in files {
        b.open(Role::Slot);
        b.key(super::read::handed_key(file.number));
        text(b, Role::Paragraph, &file.line, Some(look::HINT));
        b.close();
    }
}

fn label(name: &[u8], size: u32, words: &Words) -> Box<[u8]> {
    let name = super::super::one_line(&lossy(name));
    if size == 1 {
        words.say(Word::FileSizeOne, &[Hole::Name(name)])
    } else {
        words.say(Word::FileSize, &[Hole::Name(name), Hole::Number(u64::from(size))])
    }
}

#[derive(Debug)]
pub(super) struct Runs {
    by_run: Map<u64, Run>,
}

#[derive(Debug)]
struct Run {
    sent: List<Marked>,
    handed: List<Marked>,
    reply: Option<u32>,
    end: Option<u32>,
}

#[derive(Clone, Debug)]
pub(crate) struct Marked {
    pub number: u64,
    pub line: Box<[u8]>,
}

impl Runs {
    pub(super) fn read(chat: &Chat, dropped: &[w::HandedFileLine], words: &Words) -> Self {
        let mut runs = Self { by_run: Map::uncapped() };
        if let Copy::Held(copy) = chat.copy() {
            for file in &copy.sent_files {
                if let w::SentFileState::Sent(sent) = &file.state {
                    let line = words.say(Word::SentFile, &[Hole::Name(label(&file.name, file.size, words))]);
                    runs.run(sent.run).sent.push(Marked { number: file.number, line }).expect("sent files fit");
                }
            }
            for file in &copy.handed_files {
                runs.handed(file, Word::HandedFile, words);
            }
            for file in dropped {
                runs.handed(file, Word::HandedFileDropped, words);
            }
        }
        runs
    }

    fn run(&mut self, run: u64) -> &mut Run {
        if !self.by_run.contains_key(&run) {
            let files = Run { sent: List::uncapped(), handed: List::uncapped(), reply: None, end: None };
            assert!(self.by_run.insert(run, files).is_ok(), "watched runs fit memory");
        }
        self.by_run.get_mut(&run).expect("files of this run")
    }

    fn handed(&mut self, file: &w::HandedFileLine, word: Word, words: &Words) {
        let line = words.say(word, &[Hole::Name(label(&file.name, file.size, words))]);
        self.run(file.run).handed.push(Marked { number: file.number, line }).expect("handed files fit");
    }

    pub(super) fn take_sent(&mut self, run: u64) -> Option<List<Marked>> {
        let files = self.by_run.get_mut(&run)?;
        Some(core::mem::replace(&mut files.sent, List::with_capacity(0)))
    }

    pub(super) fn reply(&mut self, run: u64, slot: u32) {
        if let Some(files) = self.by_run.get_mut(&run) {
            files.reply = Some(slot);
        }
    }

    pub(super) fn ended(&mut self, run: u64, slot: u32) -> bool {
        let Some(files) = self.by_run.get_mut(&run) else { return false };
        if files.reply.is_none() && !files.handed.is_empty() {
            files.end = Some(slot);
            return true;
        }
        false
    }

    pub(super) fn attach(&self, entries: &mut List<TranscriptEntry>) {
        for (_, run) in &self.by_run {
            if let Some(slot) = run.reply.or(run.end)
                && let Some(entry) = entries.get_mut(slot)
            {
                entry.handed = run.handed.as_slice().into();
            }
        }
    }
}

#[derive(Debug)]
pub(in crate::view) struct Selection {
    chosen: Option<u64>,
    kept: bool,
    older: Option<u64>,
    newer: Option<u64>,
}

impl Selection {
    pub(in crate::view) fn read(files: &[w::HandedFileLine], chosen: Option<u64>) -> Self {
        let mut selection = Self { chosen, kept: false, older: None, newer: None };
        if let Some(number) = chosen {
            for file in files {
                // The watch is ordered newest first, so take the closest neighbor on each side.
                match file.number.cmp(&number) {
                    core::cmp::Ordering::Less if selection.older.is_none() => selection.older = Some(file.number),
                    core::cmp::Ordering::Less => {}
                    core::cmp::Ordering::Equal => selection.kept = true,
                    core::cmp::Ordering::Greater => selection.newer = Some(file.number),
                }
            }
        }
        selection
    }

    pub(in crate::view) fn event(&self, arrow: Arrow) -> Option<Event> {
        match arrow {
            Arrow::Up | Arrow::Down => {
                let (next, other) =
                    if arrow == Arrow::Up { (self.newer, self.older) } else { (self.older, self.newer) };
                let number = if self.kept { next } else { next.or(other) }?;
                Some(Event::SelectDownload { number })
            }
            Arrow::Open if self.kept => Some(Event::Act { act: Act::Download { number: self.chosen? } }),
            Arrow::Escape => Some(Event::DismissFiles),
            Arrow::Open
            | Arrow::Home
            | Arrow::End
            | Arrow::PageUp
            | Arrow::PageDown
            | Arrow::Tab
            | Arrow::BackTab
            | Arrow::SelectTab(_)
            | Arrow::ClosedChats
            | Arrow::EnterList
            | Arrow::Web => None,
        }
    }
}

pub(in crate::view) fn kept(chat: &Chat) -> &[w::HandedFileLine] {
    match chat.copy() {
        Copy::Held(copy) => copy.handed_files.as_slice(),
        Copy::Unknown | Copy::None => &[],
    }
}

pub(in crate::view) fn pane(
    b: &mut Builder,
    files: &[w::HandedFileLine],
    selection: &Selection,
    chat: &Chat,
    words: &Words,
    binds: &mut super::super::Binds,
) {
    b.open(Role::Main);
    b.region(look::TOP);
    text(b, Role::Heading { level: 1 }, &words.say(Word::FilesFromChat, &[]), Some(look::TITLE));
    b.close();
    b.open(Role::Main);
    if selection.chosen.is_some() && !selection.kept {
        text(b, Role::Paragraph, &words.say(Word::DownloadDropped, &[]), Some(look::REFUSED));
    }
    if files.is_empty() {
        text(b, Role::Paragraph, &words.say(Word::DownloadsEmpty, &[]), Some(look::HINT));
    }
    // The copy watch lists files newest first.
    for file in files {
        let line = words
            .say(Word::NumberedFile, &[Hole::Number(file.number), Hole::Name(label(&file.name, file.size, words))]);
        if selection.chosen == Some(file.number)
            && let Some(save) = selection.event(Arrow::Open)
        {
            // Focus only the actionable row, so a long list follows the selection.
            b.open(Role::Button);
            b.style(look::NOTE);
            b.bind(binds.bind(save));
            b.focus(1);
            b.name(&line);
            b.close();
        } else {
            text(b, Role::Paragraph, &skein_lib::bytes::concat(&[b"  ", &line]), Some(look::HINT));
        }
    }
    b.close();
    b.open(Role::Region);
    b.region(look::BOX);
    if let Some((line, style)) = status(chat, words) {
        text(b, Role::Paragraph, &line, Some(style));
    }
    text(b, Role::Paragraph, &words.say(Word::DownloadsHint, &[]), Some(look::HINT));
    b.close();
}

pub(in crate::view) fn status(chat: &Chat, words: &Words) -> Option<(Box<[u8]>, skein_ui::Style)> {
    use super::super::{foot::files::display, one_line};
    if let Some(name) = chat.download_name() {
        return Some((words.say(Word::Downloading, &[Hole::Name(one_line(&lossy(name)))]), look::NOTE));
    }
    let (name, why) = match chat.download_notice()? {
        DownloadNotice::NotRead { name, why } => (name, words.say(failure(*why), &[])),
        DownloadNotice::Saved { name, saved } => match saved {
            Saved::Handed => return None, // Only the browser hands bytes off without a written path.
            Saved::Written { path } => {
                return Some((
                    words.say(Word::DownloadWritten, &[Hole::Name(one_line(&display(path, limits::FILE_PATH_BYTES)))]),
                    look::NOTE,
                ));
            }
            Saved::Failed { why } => (name, one_line(&display(why, w::CEILINGS.file_refused_words))),
        },
    };
    Some((words.say(Word::DownloadFailed, &[Hole::Name(one_line(&lossy(name))), Hole::Name(why)]), look::REFUSED))
}

fn failure(why: DownloadFailure) -> Word {
    match why {
        DownloadFailure::Past => Word::DownloadPast,
        DownloadFailure::Dropped => Word::DownloadDropped,
        DownloadFailure::Unknown => Word::DownloadUnknown,
        DownloadFailure::Malformed => Word::DownloadMalformed,
        DownloadFailure::Disagrees => Word::DownloadDisagrees,
        DownloadFailure::Sha256 => Word::DownloadDigest,
        DownloadFailure::Lost => Word::DownloadLost,
        DownloadFailure::Unavailable => Word::DownloadUnavailable,
    }
}
