//! The browser's Work timeline (temper/docs/design/client/pages/piece.md, 4).
mod sentence;

use super::{View, look};
use crate::words::{TimeForm, Word};
use skein_ui::{Builder, Key, Role, Run, Style};
use temper_client_domain::pages::{
    Act,
    work::piece::{Piece, timeline::Dot},
};

impl View<'_> {
    pub(super) fn timeline(&mut self, b: &mut Builder, piece: &Piece) {
        let history = piece.timeline();
        if history.lines().is_empty() && !history.more() {
            return;
        }
        let title = self.words.say(Word::PieceTimeline, &[]);
        b.open(Role::Region);
        b.style(look::WORK_SECTION);
        b.style(look::PIECE_TIMELINE);
        b.name(&title);
        b.open(Role::Slot);
        b.style(look::WORK_SECTION_HEAD);
        b.open(Role::Heading { level: 2 });
        b.style(look::GOALS_SECTION_TITLE);
        b.text(Run::Plain, &title);
        b.close();
        b.close();
        b.open(Role::List);
        b.style(look::PIECE_EVENTS);
        b.ordered(1);
        let mut day = None;
        for line in history.lines() {
            let date = self.words.calendar_day(line.wall);
            if day != Some(date) {
                day = Some(date);
                b.open(Role::Item);
                b.key(Key { owner: look::owner(), kind: 361, a: u64::from_le_bytes(date.to_le_bytes()), b: 0 });
                b.style(look::PIECE_DAY);
                b.text(Run::Plain, &self.times.say(self.words, TimeForm::DayDivider, line.wall));
                b.close();
            }
            b.open(Role::Item);
            b.style(look::PIECE_EVENT);
            b.open(Role::Time);
            b.text(Run::Plain, &self.words.turn_clock(line.wall));
            b.close();
            b.open(Role::Text);
            b.style(look::PIECE_DOT);
            b.style(dot(line.kind.dot()));
            b.close();
            b.open(Role::Paragraph);
            sentence::draw(b, self.words, self.bindings, &line.kind);
            if let Some(commit) = line.commit {
                b.text(Run::Plain, b" ");
                b.text(Run::Code, &commit);
            }
            b.close();
            b.close();
        }
        b.close();
        if history.more() {
            b.open(Role::Button);
            b.style(look::GOALS_MORE);
            b.style(look::WORK_DAY_FOLD);
            b.name(&self.words.say(Word::PieceEarlier, &[]));
            b.bind(self.bindings.insert(Act::ShowEarlierWork { task: piece.number() }));
            b.close();
        }
        b.close();
    }
}

const fn dot(kind: Dot) -> Style {
    match kind {
        Dot::Start => look::PIECE_DOT_START,
        Dot::Step => look::PIECE_DOT_STEP,
        Dot::Good => look::PIECE_DOT_GOOD,
        Dot::Ask => look::PIECE_DOT_ASK,
        Dot::You => look::PIECE_DOT_YOU,
        Dot::Red => look::PIECE_DOT_RED,
        Dot::Aside => look::PIECE_DOT_ASIDE,
    }
}
