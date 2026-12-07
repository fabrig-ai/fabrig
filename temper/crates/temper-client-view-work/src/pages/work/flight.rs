//! Compact Work lines and their opened detail (temper/docs/design/client/pages/work.md, 1).
use super::{
    Address, Bindings, Box, Builder, Domain, Hole, Role, Run, Shell, Style, TimeForm, Times, Word, Words, link, look,
};
use crate::pages::home::tiles::work_words;
use skein_ui::{Fraction, State};
use temper_client_domain::{
    forge::TourFocus,
    pages::{
        Act,
        work::{
            DirectTask, DirectTaskState, Doing, EndedPiece, Outcome, Piece, Progress, RowState, WorkState,
            piece::Ending,
        },
    },
};

pub(in crate::pages) struct Rows<'a> {
    pub root: &'a Domain,
    pub words: &'a Words,
    pub bindings: &'a mut Bindings,
    pub times: &'a mut Times,
    pub project: u32,
}

impl Rows<'_> {
    pub(super) fn draw(&mut self, b: &mut Builder, pieces: &[Piece]) {
        b.open(Role::Slot);
        b.style(look::FLIGHT_ROWS);
        for piece in pieces {
            self.live_line(b, piece, true);
        }
        b.close();
    }

    pub(in crate::pages) fn live_line(&mut self, b: &mut Builder, piece: &Piece, openable: bool) {
        let state = piece.state;
        let (word, hint) = work_words(state, crate::shared::budgets(self.root));
        let word = match piece.doing {
            Some(doing) => doing_word(doing),
            None => word,
        };
        let owed = reds(self.words, piece.reds_owed);
        let progress = piece.progress;
        let count = match progress {
            Some(counts) => Some(count_words(self.words, counts.done, counts.total)),
            None => None,
        };
        let state_word = self.words.say(word, &[]);
        match self.words.shell {
            Shell::Terminal => self.terminal(b, piece, owed.as_deref(), count.as_deref(), &state_word),
            Shell::Browser => {
                let open = openable && self.root.pages().work_row_open(piece.task);
                b.open(Role::Slot);
                b.style(look::FLIGHT_LINE);
                if openable {
                    if let Some(TourFocus::Work { tasks }) = super::super::tour_focus::shown(self.root, self.words)
                        && tasks.contains(&piece.task)
                    {
                        b.style(look::PLAYGROUND_RING);
                    }
                    self.tag(b, piece, open);
                } else {
                    way_tag(b, &piece.way, piece.place);
                }
                b.open(Role::Slot);
                b.style(look::FLIGHT_NAME);
                self.piece_name(b, piece);
                if let Some(owed) = owed {
                    reds_cell(b, &owed, Some(&self.words.say(Word::HomeWorkRedOnMainTitle, &[])));
                }
                b.close();
                if let (Some(count), Some(progress)) = (&count, progress) {
                    bar(b, self.words, progress, count);
                } else if !piece.is_change {
                    track(b, self.words, state == WorkState::Moving);
                }
                if openable || count.is_some() {
                    count_cell(b, count.as_deref().unwrap_or(b""));
                }
                state_cell(b, state, &state_word, &self.words.say(hint, &[]));
                b.close();
                if open && let Some(tasks) = self.root.pages().work_direct_tasks(piece.task) {
                    for row in &tasks.rows(self.root) {
                        self.task_detail(b, row);
                    }
                }
            }
        }
    }

    pub(super) fn ended(&mut self, b: &mut Builder, pieces: &[EndedPiece]) {
        b.open(Role::Slot);
        b.style(look::FLIGHT_ROWS);
        b.style(look::WORK_ENDED_ROWS);
        for piece in pieces {
            let age = self.times.say(self.words, TimeForm::ShortSpan, piece.ended_at);
            self.ended_line(b, piece, Some(&age));
        }
        b.close();
    }

    pub(in crate::pages) fn ended_line(&mut self, b: &mut Builder, piece: &EndedPiece, age: Option<&[u8]>) {
        b.open(Role::Slot);
        b.style(look::FLIGHT_LINE);
        if let Some(way) = &piece.way {
            way_tag(b, way, piece.place);
        }
        b.open(Role::Slot);
        b.style(look::FLIGHT_NAME);
        if piece.linkable {
            link(b, self.words, self.bindings, &piece.title, piece_address(self.words.shell, piece.task));
        } else {
            b.open(Role::Text);
            b.run(Run::Plain, &piece.title);
        }
        b.style(look::FLIGHT_LINK);
        b.hint(&piece.title);
        b.close();
        b.close();
        if let Some(age) = age {
            count_cell(b, age);
        }
        if age.is_none() && piece.outcome == Outcome::Landed {
            landed_state(b, self.words, None);
        } else {
            b.open(Role::Text);
            b.style(look::FLIGHT_STATE);
            b.style(look::FLIGHT_MUTED);
            let label = outcome_label(piece.outcome);
            label.mark(b);
            b.text(Run::Plain, b" ");
            self.words.text(b, label.word, &[]);
            b.close();
        }
        b.close();
    }

    fn tag(&mut self, b: &mut Builder, piece: &Piece, open: bool) {
        if piece.has_direct_tasks || open {
            b.open(Role::Button);
            b.name(&piece.way);
            b.bind(self.bindings.insert(Act::ToggleWorkRow { project: self.project, task: piece.task }));
            b.state(if open { State::Expanded } else { State::Collapsed });
        } else {
            b.open(Role::Text);
            b.run(Run::Plain, &piece.way);
        }
        b.style(look::FLIGHT_TAG);
        b.style(palette(piece.place));
        b.close();
    }

    fn terminal(&mut self, b: &mut Builder, piece: &Piece, reds: Option<&[u8]>, count: Option<&[u8]>, state: &[u8]) {
        b.open(Role::Paragraph);
        b.style(look::FLIGHT_LINE);
        b.state(State::InlineActs);
        b.text(Run::Plain, &piece.way);
        b.text(Run::Plain, b" ");
        self.piece_name(b, piece);
        for part in [reds, count, Some(state)].into_iter().flatten() {
            self.words.text(b, Word::ToolSeparator, &[]);
            b.text(Run::Plain, part);
        }
        b.close();
    }

    fn piece_name(&mut self, b: &mut Builder, piece: &Piece) {
        let from_chat = match (self.words.shell, piece.source_chat.as_deref()) {
            (Shell::Browser, Some(chat)) => {
                let opening = crate::shared::heading(chat);
                let suffix = self.words.say(Word::WorkFromChat, &[Hole::Name(opening)]);
                Some(skein_lib::bytes::concat(&[&piece.title, &suffix]))
            }
            (Shell::Browser, None) | (Shell::Terminal, Some(_) | None) => None,
        };
        let hint =
            if self.words.shell == Shell::Browser { Some(from_chat.as_deref().unwrap_or(&piece.title)) } else { None };
        name_link(b, self.words, self.bindings, &piece.title, piece_address(self.words.shell, piece.task), hint);
    }

    fn task_detail(&mut self, b: &mut Builder, row: &DirectTask) {
        let label = match row.state {
            DirectTaskState::Landed => end_label(Ending::Landed),
            DirectTaskState::Done => end_label(Ending::Done),
            DirectTaskState::Live(state) => {
                let word = match state {
                    RowState::WaitingOnYou => Word::PieceNeeds,
                    RowState::Paused => Word::HomeWorkPaused,
                    RowState::Waiting => Word::HomeWorkWaiting,
                    RowState::Live(doing) => doing_word(doing),
                };
                StateLabel { mark: if state.waits() { "·" } else { "▸" }, colour: look::FLIGHT_MUTED, word }
            }
            DirectTaskState::Closed => end_label(Ending::Closed),
        };
        let clock = match row.landed_at {
            Some(at) => Some(self.times.say(self.words, TimeForm::Clock, at)),
            None => None,
        };
        self.detail(
            b,
            Detail {
                task: row.task,
                title: &row.title,
                recipe: row.recipe.as_deref(),
                mark: label.mark,
                good: label.colour == look::FLIGHT_GOOD,
                count: clock.as_deref(),
                state: &self.words.say(label.word, &[]),
            },
        );
    }

    fn detail(&mut self, b: &mut Builder, row: Detail<'_>) {
        b.open(Role::Slot);
        b.style(look::FLIGHT_DETAIL);
        if let Some(TourFocus::Work { tasks }) = super::super::tour_focus::shown(self.root, self.words)
            && tasks.contains(&row.task)
        {
            b.style(look::PLAYGROUND_RING);
        }
        b.open(Role::Slot);
        b.style(look::FLIGHT_NAME);
        b.open(Role::Text);
        b.style(look::FLIGHT_MARK);
        if row.good {
            b.style(look::FLIGHT_GOOD);
        }
        b.run(Run::Plain, row.mark.as_bytes());
        b.close();
        b.open(Role::Text);
        b.style(look::FLIGHT_RECIPE);
        if let Some(recipe) = row.recipe {
            b.hint(recipe);
            b.run(Run::Plain, recipe);
        }
        b.close();
        let hint = if self.words.shell == Shell::Browser { Some(row.title) } else { None };
        name_link(b, self.words, self.bindings, row.title, Address::Task { task: row.task }, hint);
        b.close();
        if let Some(count) = row.count {
            count_cell(b, count);
        }
        b.open(Role::Text);
        b.style(look::FLIGHT_STATE);
        b.style(look::FLIGHT_MUTED);
        b.hint(row.state);
        b.run(Run::Plain, row.state);
        b.close();
        b.close();
    }
}

struct Detail<'a> {
    task: u64,
    title: &'a [u8],
    recipe: Option<&'a [u8]>,
    mark: &'static str,
    good: bool,
    count: Option<&'a [u8]>,
    state: &'a [u8],
}

pub(in crate::pages) fn way_tag(b: &mut Builder, way: &[u8], place: u32) {
    b.open(Role::Text);
    b.style(look::FLIGHT_TAG);
    b.style(palette(place));
    b.hint(way);
    b.run(Run::Plain, way);
    b.close();
}

pub(in crate::pages) const fn palette(place: u32) -> Style {
    match place {
        1 => look::FLIGHT_WAY_1,
        2 => look::FLIGHT_WAY_2,
        3 => look::FLIGHT_WAY_3,
        4 => look::FLIGHT_WAY_4,
        5 => look::FLIGHT_WAY_5,
        6 => look::FLIGHT_WAY_6,
        0 | 7..=u32::MAX => look::FLIGHT_WAY_OTHER,
    }
}

pub(in crate::pages) const fn piece_address(shell: Shell, task: u64) -> Address {
    match shell {
        Shell::Browser => Address::Work { task },
        Shell::Terminal => Address::Task { task },
    }
}

pub(super) fn name_link(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    title: &[u8],
    address: Address,
    hint: Option<&[u8]>,
) {
    link(b, words, bindings, &crate::common::chat::row_title(title), address);
    b.style(look::FLIGHT_LINK);
    if let Some(hint) = hint {
        b.hint(hint);
    }
    b.close();
}

pub(super) struct StateLabel {
    pub(super) mark: &'static str,
    pub(super) colour: Style,
    pub(super) word: Word,
}

impl StateLabel {
    pub(super) fn mark(&self, b: &mut Builder) {
        b.open(Role::Text);
        b.style(self.colour);
        b.run(Run::Plain, self.mark.as_bytes());
        b.close();
    }
}

pub(super) const fn end_label(end: Ending) -> StateLabel {
    let (mark, colour, word) = match end {
        Ending::Landed => ("✓", look::FLIGHT_GOOD, Word::GoalLandedAlone),
        Ending::Done => ("✓", look::FLIGHT_GOOD, Word::MsDone),
        Ending::SetAside => ("–", look::FLIGHT_MUTED, Word::PieceAside),
        Ending::Failed => ("✕", look::FLIGHT_SIGNAL, Word::GoalFailed),
        Ending::Closed => ("–", look::FLIGHT_MUTED, Word::GoalClosed),
        Ending::Ended => ("–", look::FLIGHT_MUTED, Word::MsEnded),
    };
    StateLabel { mark, colour, word }
}

pub(super) fn reds_cell(b: &mut Builder, owed: &[u8], hint: Option<&[u8]>) {
    b.open(Role::Text);
    b.style(look::FLIGHT_REDS);
    if let Some(hint) = hint {
        b.hint(hint);
    }
    b.run(Run::Plain, owed);
    b.close();
}

pub(super) fn reds(words: &Words, owed: u32) -> Option<Box<[u8]>> {
    let word = match owed {
        0 => return None,
        1 => Word::WorkRedOne,
        n => return Some(words.say(Word::WorkRedMany, &[Hole::Number(u64::from(n))])),
    };
    Some(words.say(word, &[]))
}

pub(super) fn count_words(words: &Words, done: u32, total: u32) -> Box<[u8]> {
    words.say(Word::GoalCount, &[Hole::Number(u64::from(done)), Hole::Number(u64::from(total))])
}

pub(in crate::pages) fn count_cell(b: &mut Builder, count: &[u8]) {
    b.open(Role::Text);
    b.style(look::FLIGHT_COUNT);
    if !count.is_empty() {
        b.hint(count);
        b.run(Run::Plain, count);
    }
    b.close();
}

const fn doing_word(doing: Doing) -> Word {
    match doing {
        Doing::Running => Word::Running,
        Doing::Building => Word::WorkBuilding,
        Doing::Repairing => Word::HomeWorkRepairing,
        Doing::Resolving => Word::WorkResolving,
        Doing::InReview => Word::WorkInReview,
    }
}

const fn outcome_label(outcome: Outcome) -> StateLabel {
    end_label(match outcome {
        Outcome::Landed => Ending::Landed,
        Outcome::Done => Ending::Done,
        Outcome::Failed => Ending::Failed,
        Outcome::Closed => Ending::Closed,
    })
}

pub(in crate::pages) const fn outcome_word(outcome: Outcome) -> Word {
    outcome_label(outcome).word
}

pub(in crate::pages) fn landed_state(b: &mut Builder, words: &Words, hint: Option<&[u8]>) {
    let label = outcome_label(Outcome::Landed);
    b.open(Role::Text);
    b.style(look::FLIGHT_STATE);
    b.style(label.colour);
    if let Some(hint) = hint {
        b.hint(hint);
    }
    b.open(Role::Text);
    b.style(look::FLIGHT_CHECK);
    b.run(Run::Plain, label.mark.as_bytes());
    b.close();
    words.text(b, label.word, &[]);
    b.close();
}

pub(in crate::pages) fn state_cell(b: &mut Builder, state: WorkState, word: &[u8], hint: &[u8]) {
    b.open(Role::Text);
    b.style(look::FLIGHT_STATE);
    if let Some(style) = state_colour(state) {
        b.style(style);
    }
    b.hint(hint);
    b.run(Run::Plain, word);
    b.close();
}

const fn state_colour(state: WorkState) -> Option<Style> {
    match state {
        WorkState::NeedsYou | WorkState::Stuck | WorkState::Failed => Some(look::FLIGHT_SIGNAL),
        WorkState::Landing => Some(look::FLIGHT_GOOD),
        WorkState::Waiting | WorkState::Paused => Some(look::FLIGHT_MUTED),
        WorkState::Moving | WorkState::Repairing => None,
    }
}

pub(in crate::pages) fn track(b: &mut Builder, words: &Words, light: bool) {
    let label = words.say(Word::WorkNoPartsYet, &[]);
    b.open(Role::Progress);
    b.style(look::FLIGHT_BAR);
    b.style(look::FLIGHT_EMPTY);
    if light {
        b.style(look::FLIGHT_SWEEP);
    }
    b.name(&label);
    b.run(Run::ValueText, &label);
    b.close();
}

pub(super) fn bar(b: &mut Builder, words: &Words, progress: Progress, count: &[u8]) {
    let Progress { total, done, live, waiting } = progress;
    let rest = total
        .checked_sub(done)
        .expect("done fits")
        .checked_sub(live)
        .expect("live fits")
        .checked_sub(waiting)
        .expect("the domain gives disjoint shares");
    bar_shares(b, words, [u64::from(done), u64::from(live), u64::from(waiting), u64::from(rest)], count);
}

pub(in crate::pages) fn bar_shares(b: &mut Builder, words: &Words, shares: [u64; 4], count: &[u8]) {
    let [done, live, waiting, rest] = shares;
    let total = done.saturating_add(live).saturating_add(waiting).saturating_add(rest);
    let shares = [
        (done, look::FLIGHT_DONE),
        (live, look::FLIGHT_LIVE),
        (waiting, look::FLIGHT_WAITING),
        (rest, look::FLIGHT_REST),
    ];
    b.open(Role::Progress);
    b.style(look::FLIGHT_BAR);
    b.name(count);
    b.run(Run::Plain, count);
    b.fraction(Fraction { done, total });
    if total <= 8 {
        b.style(look::FLIGHT_SEGMENTS);
    }
    b.open(Role::Slot);
    if total <= 8 {
        for (share, style) in shares {
            for _ in 0..share {
                b.open(Role::Slot);
                b.style(look::FLIGHT_SHARE);
                b.style(style);
                b.close();
            }
        }
    } else {
        // Descendants of the progress bar are presentational. Each carries its share for the stylesheet.
        for (share, style) in shares {
            if share > 0 {
                b.open(Role::Progress);
                b.style(look::FLIGHT_SHARE);
                b.style(style);
                b.fraction(Fraction { done: share, total });
                b.run(Run::Plain, &words.say(Word::GoalCount, &[Hole::Number(share), Hole::Number(total)]));
                b.close();
            }
        }
    }
    b.close();
    b.close();
}
