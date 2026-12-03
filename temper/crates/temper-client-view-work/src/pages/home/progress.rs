//! Brief's Progress list (temper/docs/design/client/pages/home.md, 1.1, Progress).
use super::{Shell, Status, TimeForm, Times, Word, Words, join_names, look, open_section_head, text};
use alloc::boxed::Box;
use skein_lib::{List, Wall};
use skein_ui::{Builder, Fraction, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::home::{Progress, progress, progress_too_large},
};

const ROWS: u32 = 4;

pub(super) fn draw(b: &mut Builder, w: &Words, root: &Domain, status: &Status, times: &mut Times) {
    let heading = w.say(Word::HomeProgress, &[]);
    b.open(Role::Region);
    b.style(look::HOME_PROGRESS);
    b.name(&heading);
    open_section_head(b, &heading);
    let too_large = match status {
        Status::TooLarge(refused) => Some(*refused),
        Status::Shown(status) if status.brief.is_some() => progress_too_large(root, status.project),
        Status::Shown(_) | Status::Unknown => None,
    };
    if let Some(refused) = too_large {
        b.close();
        crate::common::too_large::part(b, w, &heading, refused);
        b.close();
        return;
    }
    let mut filled = 0;
    if let Status::Shown(status) = status
        && let Some(brief) = &status.brief
    {
        let at = times.say(w, TimeForm::Clock, Wall::from_nanos(brief.at));
        text(b, Role::Text, &w.say(Word::HomeGrouped, &[Hole::Name(at)]), None);
        b.close();
        let rows = progress(root, status.project, times.now, brief);
        for row in &rows {
            draw_row(b, w, row);
        }
        filled = rows.len();
    } else {
        b.close();
    }
    if w.shell == Shell::Browser {
        for _row in filled..ROWS {
            b.open(Role::Slot);
            b.style(look::HOME_EMPTY_ROW);
            b.close();
        }
    }
    b.close();
}

fn figure(w: &Words, row: &Progress) -> Box<[u8]> {
    if row.total == 0 {
        return Box::default();
    }
    if row.done == row.total {
        return w.say(Word::HomeProgressDone, &[]);
    }
    let word = if row.goals_only { Word::HomeProgressGoals } else { Word::HomeProgressCount };
    w.say(word, &[Hole::Number(row.done), Hole::Number(row.total)])
}

fn draw_row(b: &mut Builder, w: &Words, row: &Progress) {
    let figure = figure(w, row);
    let mut names = List::with_capacity(row.pieces.len());
    for piece in &row.pieces {
        names.push(crate::common::chat::row_title(piece)).expect("one title per piece");
    }
    let names = join_names(names.as_slice());
    if w.shell == Shell::Terminal {
        b.open(Role::Paragraph);
        b.style(look::HOME_PROGRESS_ROW);
        b.text(Run::Plain, &row.name);
        for part in [figure.as_ref(), names.as_ref()] {
            if !part.is_empty() {
                w.text(b, Word::ToolSeparator, &[]);
                b.text(Run::Plain, part);
            }
        }
        b.close();
        return;
    }
    b.open(Role::Disclosure);
    b.style(look::HOME_PROGRESS_ROW);
    b.open(Role::Text);
    b.style(look::HOME_PROGRESS_NAME);
    b.state(State::ShownFolded);
    b.run(Run::Plain, &row.name);
    b.close();
    bar(b, row, &figure);
    if !figure.is_empty() {
        b.open(Role::Text);
        b.style(look::HOME_PROGRESS_FIGURE);
        b.state(State::ShownFolded);
        b.run(Run::Plain, &figure);
        b.close();
    }
    if !names.is_empty() {
        text(b, Role::Paragraph, &names, Some(look::HOME_PROGRESS_PIECES));
    }
    b.close();
}

fn bar(b: &mut Builder, row: &Progress, figure: &[u8]) {
    b.open(if row.total == 0 { Role::Slot } else { Role::Progress });
    b.style(look::HOME_PROGRESS_BAR);
    b.state(State::ShownFolded);
    if row.total != 0 {
        b.name(figure);
        b.run(Run::Plain, figure);
        b.fraction(Fraction { done: row.done, total: row.total });
        if row.underway != 0 {
            // Paint the cumulative share first, then the done share over its start.
            b.open(Role::Progress);
            b.style(look::HOME_PROGRESS_UNDERWAY);
            b.run(Run::Plain, figure);
            let done = row.done.checked_add(row.underway).expect("the two shares fit within the total");
            b.fraction(Fraction { done, total: row.total });
            b.close();
        }
    }
    b.close();
}
