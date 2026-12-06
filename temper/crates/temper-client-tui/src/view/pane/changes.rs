//! A chat's copy changes (temper/docs/design/client/tui/pages/copy.md, 10).
use super::super::{copy, foot::width, working};
use crate::{
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{
    List, Wall,
    bytes::{concat, copy_of, decimal},
};
use skein_ui::{Builder, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::chat::{Chat, Copy, document::Mode},
};
use temper_client_protocol_wire::v1 as w;
use temper_client_view_words::words::Word as Shared;

mod diff;
mod row;
pub(in crate::view) mod summary;

use row::{CountLabel, Counts, Span, blank, fixed, heading, paragraph, plain, span};

pub(in crate::view) fn held(chat: &Chat) -> bool {
    let Copy::Held(_) = chat.copy() else { return false };
    true
}

fn changed(shown: Option<&w::CopyChangesShown>) -> Option<&w::CopyChanges> {
    let w::CopyChangesShown::Changes(changes) = shown? else { return None };
    Some(changes)
}

fn file_count(changes: &w::CopyChanges, words: &Words) -> Box<[u8]> {
    let n = u64::from(changes.files.len());
    if changes.cut.is_some() {
        words.say(Word::CopyFilesCut, &[Hole::Number(n)])
    } else if n == 1 {
        words.say(Word::CopyFileOne, &[])
    } else {
        words.say(Word::CopyFileMany, &[Hole::Number(n)])
    }
}

#[derive(Debug)]
pub(crate) struct Quiet {
    pub line: Box<[u8]>,
    pub key: Word,
    pub scroll: bool,
}

pub(in crate::view) fn quiet(root: &Domain, chat: &Chat, mode: Mode, words: &Words) -> Option<Quiet> {
    let Copy::Held(copy) = chat.copy() else { return None };
    match mode {
        Mode::Chat => {
            let changes = changed(chat.copy_changes(w::CopySince::Base))?;
            if changes.files.is_empty() {
                return None;
            }
            Some(Quiet { line: file_count(changes, words), key: Word::CopyPaneKey, scroll: false })
        }
        Mode::Split => None,
        Mode::Draft => {
            let base = copy::base_label(copy);
            let repository = copy::repository(root, chat);
            let branch = match repository {
                Some(repository) => repository.branch,
                None => None,
            };
            let since = branch.as_deref().unwrap_or(&base);
            Some(Quiet {
                line: words.say(Word::CopySince, &[Hole::Name(plain(since))]),
                key: Word::PaneEitherFolds,
                scroll: true,
            })
        }
    }
}

#[derive(Debug)]
pub(in crate::view) struct FirstSeen {
    task: u64,
    base: Option<Wall>,
    turn: Option<Wall>,
}

/// Start timing only the diff the pane can show; keep each span's time while it loads.
pub(super) fn loading(
    seen: &mut Option<FirstSeen>,
    chat: &Chat,
    since: w::CopySince,
    wall: Wall,
) -> (Option<u64>, Option<Wall>) {
    if let Some(first) = seen
        && first.task != chat.task
    {
        *seen = None;
    }
    let base = chat.copy_diff_loading(w::CopySince::Base);
    let turn = chat.copy_diff_loading(w::CopySince::Turn);
    if !base && !turn {
        *seen = None;
        return (None, None);
    }
    let first = seen.get_or_insert(FirstSeen { task: chat.task, base: None, turn: None });
    if !base {
        first.base = None;
    }
    if !turn {
        first.turn = None;
    }
    let at = match since {
        w::CopySince::Base if base => &mut first.base,
        w::CopySince::Turn if turn => &mut first.turn,
        w::CopySince::Base | w::CopySince::Turn => return (None, None),
    };
    match chat.copy_changes(since) {
        Some(w::CopyChangesShown::Changes(changes)) if changes.files.is_empty() => return (None, None),
        Some(w::CopyChangesShown::Refused(_)) => return (None, None),
        Some(w::CopyChangesShown::Changes(_)) | None => {}
    }
    let at = *at.get_or_insert(wall);
    (Some(working::seconds(at, wall)), working::next_second(at, wall))
}

#[derive(Clone, Copy)]
pub(super) struct Room {
    pub columns: u32,
    pub half: bool,
    pub active: bool,
    pub loading: Option<u64>,
}

pub(super) fn draw(b: &mut Builder, root: &Domain, chat: &Chat, answer: &w::CopyAnswer, layout: Room, words: &Words) {
    let repository = copy::repository(root, chat);
    let branch = match &repository {
        Some(repository) => repository.branch.as_deref(),
        None => None,
    };
    let base_label = copy::base_label(answer);
    let base = chat.copy_changes(w::CopySince::Base);
    let turn = chat.copy_changes(w::CopySince::Turn);
    let name = match &repository {
        Some(repository) => words.say(Word::CopyHead, &[Hole::Name(plain(&repository.name))]),
        None => words.say(Word::CopyHeadUnknown, &[]),
    };
    head(b, &name, branch, &base_label, changed(base), layout, words);
    status(b, answer, branch, &base_label, words);
    blank(b);
    let since = branch.unwrap_or(&base_label);
    let landed = answer.state == w::CopyState::Landed;
    match base {
        Some(w::CopyChangesShown::Changes(changes)) => {
            if changes.files.is_empty() && changes.cut.is_none() {
                paragraph(b, &[span(&words.say(Word::CopyNothing, &[Hole::Name(plain(since))]), look::HINT)]);
            } else {
                files(b, changes, changed(turn), layout.columns, landed, words);
            }
        }
        Some(w::CopyChangesShown::Refused(refused)) => paragraph(b, &[span(&refused.words, look::HINT)]),
        None => {}
    }
    if layout.half {
        blank(b);
        last_turn(b, turn, layout, words);
    } else if let Some(seconds) = layout.loading {
        if base.is_some() {
            blank(b);
        }
        loading_row(b, seconds, layout.columns, words);
    } else if let Some(base) = changed(base)
        && !base.files.is_empty()
    {
        blank(b);
        diff::draw(b, base, layout, words);
    }
}

fn head(
    b: &mut Builder,
    name: &[u8],
    branch: Option<&[u8]>,
    base: &[u8],
    changes: Option<&w::CopyChanges>,
    room: Room,
    words: &Words,
) {
    let from = if let Some(branch) = branch {
        words.say(Word::CopyFrom, &[Hole::Name(plain(branch)), Hole::Name(copy_of(base))])
    } else {
        words.say(Word::CopyAt, &[Hole::Name(copy_of(base))])
    };
    let separator = words.say(Word::Separator, &[]);
    let (context, counts) = match changes {
        Some(changes) => {
            let context =
                if changes.files.is_empty() { from } else { concat(&[&from, &separator, &file_count(changes, words)]) };
            (context, Counts::sum(changes))
        }
        None => (from, Counts::NONE),
    };
    if room.half {
        heading(b, span(name, look::NAME), span(b"", look::HINT), counts, room.columns);
        paragraph(b, &[span(&context, look::HINT)]);
    } else {
        let context = concat(&[&separator, &context]);
        heading(b, span(name, look::NAME), span(&context, look::HINT), counts, room.columns);
    }
}

fn status(b: &mut Builder, copy: &w::CopyAnswer, branch: Option<&[u8]>, base: &[u8], words: &Words) {
    let fallback = words.say(Word::CopyItsBranch, &[]);
    let branch = branch.unwrap_or(&fallback);
    if let Some(change) = &copy.change {
        let task = words.view().say(Shared::Chat, &[Hole::Number(change.task)]);
        if copy.state == w::CopyState::Landed {
            let landed = words.say(Word::CopyLanded, &[Hole::Name(plain(branch)), Hole::Name(task)]);
            let moves = words.say(Word::CopyMoves, &[Hole::Name(plain(branch))]);
            paragraph(b, &[span(&landed, look::LIVE), span(&moves, look::HINT)]);
        } else {
            let standing = words.say(Word::CopyInChange, &[Hole::Name(task), Hole::Name(plain(&change.state))]);
            paragraph(b, &[span(&standing, look::SIGNAL)]);
        }
    }
    if !copy.conflicts.is_empty() {
        let mut paths = List::with_capacity(copy.conflicts.len());
        for path in &copy.conflicts {
            paths.push(path.as_ref()).expect("one path per conflict");
        }
        let paths = joined(paths.as_slice(), words);
        let start = words.say(Word::CopyConflict, &[Hole::Name(plain(branch))]);
        let end = words.say(
            if copy.conflicts.len() == 1 { Word::CopyConflictsOne } else { Word::CopyConflictsMany },
            &[Hole::Name(copy_of(base))],
        );
        paragraph(b, &[span(&start, look::SIGNAL), span(&paths, look::SIGNAL), span(&end, look::SIGNAL)]);
    }
}

fn joined(paths: &[&[u8]], words: &Words) -> Box<[u8]> {
    let middle = words.say(Word::CopyJoinMiddle, &[]);
    let last = words.say(Word::CopyJoinEnd, &[]);
    let mut parts = List::uncapped();
    for (at, path) in paths.iter().enumerate() {
        if at > 0 {
            let join = if at.saturating_add(1) == paths.len() { &last } else { &middle };
            parts.push(join.as_ref()).expect("path separators fit memory");
        }
        parts.push(*path).expect("paths fit memory");
    }
    plain(&concat(parts.as_slice()))
}

const MARK_COLUMNS: u32 = 2;
const FILE_GAP: u32 = 3;

#[derive(Debug)]
struct FileRow {
    path: Box<[u8]>,
    label: FileLabel,
    marked: bool,
}

#[derive(Debug)]
enum FileLabel {
    Counts(CountLabel),
    Words(Box<[u8]>),
}

impl FileLabel {
    fn spans(&self, faint: bool) -> [Span<'_>; 2] {
        match self {
            Self::Counts(counts) => counts.spans(faint),
            Self::Words(words) => [span(words, if faint { look::FAINT } else { look::HINT }), span(b"", look::HINT)],
        }
    }
}

fn file_label(file: &w::CopyChangedFile, path: &[u8], columns: u32, words: &Words) -> FileLabel {
    if let w::CopyFileChange::Renamed(rename) = &file.change {
        let mut moved = words.say(Word::CopyMovedFrom, &[Hole::Name(plain(&rename.from))]);
        if width(path).saturating_add(width(&moved)).saturating_add(MARK_COLUMNS).saturating_add(FILE_GAP) > columns {
            let name = final_component(&rename.from);
            moved = words.say(Word::CopyMovedFrom, &[Hole::Name(plain(name))]);
        }
        return FileLabel::Words(moved);
    }
    match &file.lines {
        w::CopyLines::Counted(n) => FileLabel::Counts(Counts::from_counts(n).label()),
        w::CopyLines::Binary => FileLabel::Words(words.say(Word::CopyBinary, &[])),
        w::CopyLines::Cut => FileLabel::Words(words.say(Word::CopyCountCut, &[])),
    }
}

fn final_component(path: &[u8]) -> &[u8] {
    let mut name = path;
    for (at, byte) in path.iter().enumerate() {
        if *byte == b'/' {
            name = path.get(at.saturating_add(1)..).expect("the slash is in the path");
        }
    }
    name
}

fn in_turn(turn: Option<&w::CopyChanges>, path: &[u8]) -> bool {
    let Some(turn) = turn else { return false };
    for file in &turn.files {
        if file.path.as_ref() == path {
            return true;
        }
    }
    false
}

fn files(
    b: &mut Builder,
    changes: &w::CopyChanges,
    turn: Option<&w::CopyChanges>,
    columns: u32,
    landed: bool,
    words: &Words,
) {
    let mut rows = List::with_capacity(changes.files.len());
    let mut longest = 0_u32;
    let mut widest = 0_u32;
    for file in &changes.files {
        let path = plain(&file.path);
        let label = file_label(file, &path, columns, words);
        longest = longest.max(width(&path));
        widest = widest.max(row::line_width(&label.spans(landed)));
        rows.push(FileRow { path, label, marked: !landed && in_turn(turn, &file.path) })
            .expect("one row per changed file");
    }
    let gap = if widest == 0 { 0 } else { FILE_GAP };
    let fixed = MARK_COLUMNS.saturating_add(gap).saturating_add(widest);
    let over = longest.saturating_add(fixed) > columns;
    let paths = longest.min(columns.saturating_sub(fixed).saturating_sub(u32::from(over)));
    for file in &rows {
        let head = if file.marked { "● ".as_bytes() } else { b"  " };
        let fit = row::prefix(&file.path, paths);
        let padding = row::spaces(paths.saturating_sub(width(fit)).saturating_add(gap));
        let [first, second] = file.label.spans(landed);
        row::fixed(
            b,
            &[
                span(head, look::TURN_MARK),
                Span { bytes: fit, style: if landed { Some(look::FAINT) } else { None } },
                Span {
                    bytes: if first.bytes.is_empty() && second.bytes.is_empty() { b"" } else { &padding },
                    style: None,
                },
                first,
                second,
            ],
            columns,
            fit.len() < file.path.len(),
        );
    }
    if let Some(cut) = &changes.cut {
        let cut = words.say(Word::CopyListCut, &[Hole::Name(plain(cut)), Hole::Number(u64::from(changes.files.len()))]);
        paragraph(b, &[span(&cut, look::FAINT)]);
    }
}

fn loading_row(b: &mut Builder, seconds: u64, columns: u32, words: &Words) {
    let label = if seconds == 0 {
        words.say(Word::CopyDiffLoading, &[])
    } else {
        words.say(Word::CopyDiffLoadingTime, &[Hole::Name(working::time(seconds, words))])
    };
    fixed(b, &[span(&label, look::HINT)], columns, false);
}

fn last_turn(b: &mut Builder, turn: Option<&w::CopyChangesShown>, room: Room, words: &Words) {
    let title = words.say(if room.active { Word::CopyWorkingTurn } else { Word::CopyTurn }, &[]);
    let Some(turn) = turn else {
        paragraph(b, &[span(&title, look::HEAD)]);
        if let Some(seconds) = room.loading {
            loading_row(b, seconds, room.columns, words);
        }
        return;
    };
    match turn {
        w::CopyChangesShown::Changes(changes) => {
            heading(b, span(&title, look::HEAD), span(b"", look::HINT), Counts::sum(changes), room.columns);
            if changes.files.is_empty() && changes.cut.is_none() {
                let empty = words.say(if room.active { Word::CopyWorkingEmpty } else { Word::CopyTurnEmpty }, &[]);
                paragraph(b, &[span(&empty, look::HINT)]);
            } else if let Some(seconds) = room.loading {
                loading_row(b, seconds, room.columns, words);
            } else {
                diff::draw(b, changes, room, words);
            }
        }
        w::CopyChangesShown::Refused(refusal) => {
            if unknown_turn(&refusal.words) {
                paragraph(b, &[span(&words.say(Word::CopyTurnUnknown, &[]), look::HINT)]);
            } else {
                paragraph(b, &[span(&title, look::HEAD)]);
                paragraph(b, &[span(&refusal.words, look::HINT)]);
            }
        }
    }
}

fn unknown_turn(words: &[u8]) -> bool {
    let Some(task) = words.strip_prefix(b"task ") else { return false };
    let Some(task) = task.strip_suffix(b"'s last turn is not known yet") else { return false };
    decimal(task).is_some()
}
