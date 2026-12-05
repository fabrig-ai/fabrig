//! The shared landing window on Work (temper/docs/design/client/pages/work.md, 1).
use super::{
    Address, Bindings, Builder, Domain, Hole, Role, Run, Shell, TimeForm, Times, Word, Words, link, look, section,
    text, work,
};
use skein_lib::{Decimal, Wall};
use skein_ui::Fraction;
use temper_client_protocol_wire::v1::ChangesLanded;
use work::recent::{Clock, Landings};

const VISIBLE: usize = 8;

#[expect(clippy::too_many_arguments, reason = "the landing subtree shares the view inputs and selected window")]
pub(super) fn draw(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    times: &mut Times,
    clock: &Clock,
    landed: &Landings<'_>,
) {
    section(b, words, Word::WorkDaySection, landed.rows.len(), None);
    link(b, words, bindings, &words.say(Word::Changes, &[]), Address::Changes { project });
    b.close();
    b.close();
    if words.shell == Shell::Browser {
        chart(b, words, clock, &landed.hours);
    }
    let rows = landed.rows.as_slice();
    let (first, rest) = rows.split_at_checked(rows.len().min(VISIBLE)).expect("the cut is within the window");
    let mut list = Rows { root, words, bindings, times, clock };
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

fn chart(b: &mut Builder, words: &Words, clock: &Clock, hours: &[u32; 24]) {
    let peak = hours.iter().copied().max().unwrap_or(1).max(1);
    b.open(Role::Slot);
    b.style(look::WORK_DAY_CHART);
    b.open(Role::Slot);
    b.style(look::WORK_DAY_HOURS);
    for (index, &count) in hours.iter().enumerate() {
        let hour = clock.label(u8::try_from(index).expect("clock hour index fits"));
        b.open(Role::Meter);
        b.style(look::WORK_DAY_HOUR);
        b.name(&words.say(Word::HomeTileHour, &[Hole::Number(u64::from(hour))]));
        b.fraction(Fraction { done: u64::from(count), total: u64::from(peak) });
        b.run(Run::Plain, Decimal::of(u64::from(count)).as_bytes());
        b.close();
    }
    b.close();
    b.open(Role::Slot);
    b.style(look::WORK_DAY_LABELS);
    for index in [0, 6, 12, 18] {
        let hour = clock.label(index);
        let digits = Decimal::of(u64::from(hour));
        if hour < 10 {
            text(b, Role::Text, look::WORK_DAY_LABEL, &skein_lib::bytes::concat(&[b"0", digits.as_bytes()]));
        } else {
            text(b, Role::Text, look::WORK_DAY_LABEL, digits.as_bytes());
        }
    }
    text(b, Role::Text, look::WORK_DAY_LABEL, &words.say(Word::WorkDayNow, &[]));
    b.close();
    b.close();
}

struct Rows<'a> {
    root: &'a Domain,
    words: &'a Words,
    bindings: &'a mut Bindings,
    times: &'a mut Times,
    clock: &'a Clock,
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
        let (task, title) = match &row.goal {
            Some(goal) => (goal.task, &goal.title),
            None => (row.task, &row.title),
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
        link(b, self.words, self.bindings, &crate::common::chat::row_title(title), Address::Task { task });
        b.close();
        if let Some(milestone) = work::window_milestone(self.root, row, self.clock) {
            let form = if milestone.completed.is_some() { Word::WorkMilestoneComplete } else { Word::WorkInMilestone };
            let line = self.words.say(form, &[Hole::Name(milestone.name)]);
            text(b, Role::Text, look::WORK_DAY_MILESTONE, &skein_lib::bytes::concat(&[b" ", &line]));
        }
        b.close();
        text(b, Role::Paragraph, look::WORK_DAY_COMMIT, &crate::public::short(&row.commit));
        b.close();
    }
}
