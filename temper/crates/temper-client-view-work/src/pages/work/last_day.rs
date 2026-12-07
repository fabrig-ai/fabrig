//! The recent landing rows on Dashboard (temper/docs/design/client/pages/work.md, 1).
use super::{
    Address, Bindings, Builder, Hole, Role, Run, Shell, TimeForm, Times, Word, Words, link, look, section, text, work,
};
use skein_lib::Wall;
use temper_client_protocol_wire::v1::ChangesLanded;
use work::recent::{Landings, subject};

const VISIBLE: usize = 8;
const INSIDE_VISIBLE: usize = 6;

pub(in crate::pages) enum Head<'a> {
    Link(u32),
    Byline(&'a [u8]),
}

pub(in crate::pages) fn draw(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    head: Head<'_>,
    times: &mut Times,
    landed: &Landings<'_>,
) {
    let name = words.say(Word::WorkDaySection, &[Hole::Number(u64::from(landed.rows.len()))]);
    section(b, words, &name, None, None);
    match head {
        Head::Link(project) => {
            link(b, words, bindings, &words.say(Word::Changes, &[]), Address::Changes { project });
            b.close();
        }
        Head::Byline(byline) => text(b, Role::Paragraph, look::WORK_BYLINE, byline),
    }
    b.close();
    let mut list = Rows { words, bindings, times, kind: Kind::Landing };
    list.folded(b, landed.rows.as_slice(), VISIBLE, Word::WorkDayMore);
    b.close();
}

pub(in crate::pages) fn draw_inside(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    times: &mut Times,
    rows: &[&ChangesLanded],
) {
    if rows.is_empty() {
        return;
    }
    let name = words.say(Word::ChangesInsideGoals, &[]);
    section(b, words, &name, None, Some(Word::ChangesInsideOrder));
    let mut list = Rows { words, bindings, times, kind: Kind::Goal };
    list.folded(b, rows, INSIDE_VISIBLE, Word::ChangesInsideMore);
    b.close();
}

#[derive(Clone, Copy)]
enum Kind {
    Landing,
    Goal,
}

struct Rows<'a> {
    words: &'a Words,
    bindings: &'a mut Bindings,
    times: &'a mut Times,
    kind: Kind,
}

impl Rows<'_> {
    fn folded(&mut self, b: &mut Builder, rows: &[&ChangesLanded], visible: usize, more: Word) {
        let (first, rest) = rows.split_at_checked(rows.len().min(visible)).expect("the cut is within the window");
        self.draw(b, first);
        if rest.is_empty() {
            return;
        }
        let title = self.words.say(more, &[Hole::Number(skein_lib::len_u64(rest.len()))]);
        match self.words.shell {
            Shell::Browser => {
                b.open(Role::Disclosure);
                b.name(&title);
                b.style(look::WORK_DAY_FOLD);
            }
            Shell::Terminal => {
                b.open(Role::Slot);
                text(b, Role::Paragraph, look::WORK_DAY_FOLD, &title);
            }
        }
        self.draw(b, rest);
        b.close();
    }

    fn draw(&mut self, b: &mut Builder, rows: &[&ChangesLanded]) {
        b.open(Role::List);
        b.style(look::WORK_ROWS);
        for row in rows {
            self.row(b, row);
        }
        b.close();
    }

    fn row(&mut self, b: &mut Builder, row: &ChangesLanded) {
        let (task, title) = match self.kind {
            Kind::Landing => subject(row),
            Kind::Goal => (row.task, row.title.as_ref()),
        };
        let at = self.times.say(self.words, TimeForm::Clock, Wall::from_nanos(row.at));
        b.open(Role::Item);
        b.style(look::WORK_DAY_ROW);
        b.open(Role::Paragraph);
        b.style(look::WORK_DAY_TIME);
        text(b, Role::Text, look::WORK_DAY_CHECK, b"\xe2\x9c\x93");
        b.text(Run::Plain, &skein_lib::bytes::concat(&[b" ", &at]));
        b.close();
        b.open(Role::Paragraph);
        b.style(look::WORK_DAY_TITLE);
        let address = super::flight::piece_address(self.words.shell, task);
        let title_words = match self.kind {
            Kind::Landing => crate::common::chat::row_title(title),
            Kind::Goal => title.into(),
        };
        link(b, self.words, self.bindings, &title_words, address);
        if let Kind::Goal = self.kind {
            b.hint(title);
        }
        b.close();
        let provenance = match self.kind {
            Kind::Landing => match &row.work {
                Some(work) => work.inside.as_ref(),
                None => None,
            },
            Kind::Goal => row.goal.as_ref(),
        };
        if let Some(from) = provenance {
            inside(b, self.words, &from.title);
        }
        b.close();
        if let Kind::Landing = self.kind {
            text(b, Role::Paragraph, look::WORK_DAY_COMMIT, &crate::public::short(&row.commit));
        }
        b.close();
    }
}

pub(in crate::pages) fn inside(b: &mut Builder, words: &Words, title: &[u8]) {
    let line = words.say(Word::WorkInsidePiece, &[Hole::Name(title.into())]);
    text(b, Role::Text, look::WORK_DAY_INSIDE, &skein_lib::bytes::concat(&[b" ", &line]));
}
