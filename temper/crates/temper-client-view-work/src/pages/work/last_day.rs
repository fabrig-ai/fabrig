//! The recent landing rows on Dashboard (temper/docs/design/client/pages/work.md, 1).
use super::{
    Address, Bindings, Builder, Hole, Role, Run, Shell, TimeForm, Times, Word, Words, link, look, section, text, work,
};
use skein_lib::Wall;
use temper_client_protocol_wire::v1::ChangesLanded;
use work::recent::{Landings, subject};

const VISIBLE: usize = 8;

pub(super) fn draw(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    times: &mut Times,
    landed: &Landings<'_>,
) {
    let name = words.say(Word::WorkDaySection, &[Hole::Number(u64::from(landed.rows.len()))]);
    section(b, words, &name, None, None);
    link(b, words, bindings, &words.say(Word::Changes, &[]), Address::Changes { project });
    b.close();
    b.close();
    let rows = landed.rows.as_slice();
    let (first, rest) = rows.split_at_checked(rows.len().min(VISIBLE)).expect("the cut is within the window");
    let mut list = Rows { words, bindings, times };
    list.draw(b, first);
    if !rest.is_empty() {
        let title = words.say(Word::WorkDayMore, &[Hole::Number(skein_lib::len_u64(rest.len()))]);
        match words.shell {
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
        list.draw(b, rest);
        b.close();
    }
    b.close();
}

struct Rows<'a> {
    words: &'a Words,
    bindings: &'a mut Bindings,
    times: &'a mut Times,
}

impl Rows<'_> {
    fn draw(&mut self, b: &mut Builder, rows: &[&ChangesLanded]) {
        b.open(Role::List);
        b.style(look::WORK_ROWS);
        for row in rows {
            self.row(b, row);
        }
        b.close();
    }

    fn row(&mut self, b: &mut Builder, row: &ChangesLanded) {
        let (task, title) = subject(row);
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
        link(b, self.words, self.bindings, &crate::common::chat::row_title(title), address);
        b.close();
        if let Some(work) = &row.work
            && let Some(inside) = &work.inside
        {
            let line = self.words.say(Word::WorkInsidePiece, &[Hole::Name(inside.title.clone())]);
            text(b, Role::Text, look::WORK_DAY_INSIDE, &skein_lib::bytes::concat(&[b" ", &line]));
        }
        b.close();
        text(b, Role::Paragraph, look::WORK_DAY_COMMIT, &crate::public::short(&row.commit));
        b.close();
    }
}
