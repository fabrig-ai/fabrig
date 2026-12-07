//! Brief's Progress list (temper/docs/design/client/pages/home.md, 1.1, Progress).
use super::{
    Act, Bindings, Facts, Shell, TimeForm, Times, Word, Words, empty_shape, join_names, look, open_section_head, text,
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::List;
use skein_ui::{Builder, Fraction, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{
        attention::Attention,
        goals,
        home::{PROGRESS_ROWS, Progress, ProgressPiece, ProgressPurpose, ProgressShares, progress},
        milestones,
        work::Item,
    },
};

use temper_client_protocol_wire::v1::{self as wire, GoalClosing};

const PALE_ROWS: u32 = PROGRESS_ROWS - 1;

pub(super) fn draw(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    root: &Domain,
    project: u32,
    home: &Facts,
    times: &mut Times,
) {
    let progress = progress(root, project, times.now, home);
    let heading = w.say(Word::HomeProgress, &[]);
    b.open(Role::Region);
    b.style(look::HOME_PROGRESS);
    b.name(&heading);
    open_section_head(b, &heading);
    match &progress {
        Progress::Pieces { .. } => dashboard_link(b, w, bindings, project),
        Progress::Purposes { at, .. } => {
            let at = times.say(w, TimeForm::Clock, *at);
            text(b, Role::Text, &w.say(Word::HomeGrouped, &[Hole::Name(at)]), None);
        }
        Progress::BeingGrouped => text(b, Role::Text, &w.say(Word::HomeBeingGrouped, &[]), None),
        Progress::Unknown | Progress::Nothing | Progress::TooLarge(_) => {}
    }
    b.close();
    let filled = match progress {
        Progress::Unknown => 0,
        Progress::TooLarge(refused) => {
            crate::common::too_large::part(b, w, &heading, refused);
            PROGRESS_ROWS
        }
        Progress::Nothing => {
            text(b, Role::Paragraph, &w.say(Word::HomeProgressNothing, &[]), Some(look::HOME_PROGRESS_NOTE));
            1
        }
        Progress::BeingGrouped => {
            if w.shell == Shell::Browser {
                pale_rows(b);
            }
            PALE_ROWS
        }
        Progress::Pieces { rows, more } => {
            for row in &rows {
                piece(b, w, root, row);
            }
            if more == 0 {
                rows.len()
            } else {
                more_note(b, w, bindings, project, more);
                PROGRESS_ROWS
            }
        }
        Progress::Purposes { rows, .. } => {
            for row in &rows {
                purpose(b, w, row);
            }
            rows.len()
        }
    };
    if w.shell == Shell::Browser {
        for _row in filled..PROGRESS_ROWS {
            b.open(Role::Slot);
            b.style(look::HOME_EMPTY_ROW);
            b.close();
        }
    }
    b.close();
}

/// A name, share and figure in each ruled row (temper/docs/design/client/pages/home-writing.md, 1).
fn pale_rows(b: &mut Builder) {
    for _row in 0..PALE_ROWS {
        b.open(Role::Slot);
        b.style(look::HOME_PALE_ROW);
        for _column in 0_u32..3 {
            empty_shape(b, look::HOME_PALE);
        }
        b.close();
    }
}

fn more_note(b: &mut Builder, w: &Words, bindings: &mut Bindings, project: u32, more: u32) {
    b.open(Role::Paragraph);
    b.style(look::HOME_PROGRESS_NOTE);
    if w.shell == Shell::Terminal {
        b.state(State::InlineActs);
    }
    w.text(b, Word::HomeProgressMore, &[Hole::Number(u64::from(more))]);
    dashboard_link(b, w, bindings, project);
    b.close();
}

fn dashboard_link(b: &mut Builder, w: &Words, bindings: &mut Bindings, project: u32) {
    let label = w.say(Word::RailWork, &[]);
    crate::bindings::link(b, &label, bindings.insert(Act::OpenDashboard { project }));
    b.text(Run::Plain, &label);
    b.close();
}

fn piece_figure(w: &Words, row: &ProgressPiece) -> Box<[u8]> {
    if let Some(attention) = &row.attention {
        return w.say(crate::shared::attention::word(attention), &[]);
    }
    match row.closing {
        GoalClosing::Closing => return w.say(Word::HomeProgressClosing, &[]),
        GoalClosing::Landing => return w.say(Word::ChangesLanding, &[]),
        GoalClosing::Resolving => return w.say(Word::HomeWorkRepairing, &[]),
        GoalClosing::None => {}
    }
    if row.shares.total == 0 {
        return Box::default();
    }
    let word = match row.item {
        Item::Goal(_) => Word::HomeProgressChanges,
        Item::Milestone(_) => Word::HomeProgressGoals,
        Item::Change(_) | Item::Chat(_) => return Box::default(),
    };
    w.say(word, &[Hole::Number(row.shares.done), Hole::Number(row.shares.total)])
}

fn piece_headline(w: &Words, root: &Domain, row: &ProgressPiece) -> Option<Box<[u8]>> {
    match row.item {
        Item::Goal(task) => {
            let page = root.pages().goals()?;
            let held = page.live(root.client())?;
            let line = goals::goal(held.as_slice(), &[], task)?;
            Some(goal_headline(root, w, line))
        }
        Item::Milestone(task) => {
            let reads = root.pages().milestones()?;
            let milestone = reads.milestone(task)?;
            let line = goals::goal(reads.lines(), &[], task)?;
            let names = crate::pages::goals::Names::of(root);
            Some(milestone_headline(root, w, line, milestone, row.attention.as_ref(), &names))
        }
        Item::Change(_) | Item::Chat(_) => None,
    }
}

fn goal_headline(root: &Domain, words: &Words, line: &c::TaskLine) -> Box<[u8]> {
    let Some(page) = root.pages().goals() else { return Box::default() };
    let task = line.chip.task;
    let report = page.report(task);
    let state = goals::state(&line.chip, page.needs_person(task), report.is_some(), line.delegates_total);
    let names = crate::pages::goals::Names::of(root);
    crate::pages::goals::headline(words, line, state, report, &names)
}

pub(crate) fn milestone_headline(
    root: &Domain,
    words: &Words,
    line: &c::TaskLine,
    milestone: &milestones::Milestone,
    attention: Option<&Attention>,
    names: &crate::pages::goals::Names<'_>,
) -> Box<[u8]> {
    let Some(totals) = &milestone.totals else { return Box::default() };
    let needs = match root.pages().goals() {
        Some(goals) => goals.needs_person(line.chip.task),
        None => false,
    };
    let mut headline = milestones::headline(line, milestone.goals.as_slice(), Some(totals), needs);
    if let Some(Attention::Part(wire::Attention::Reds(_))) = attention {
        headline.reds = 0;
    }
    let report = match headline.case {
        milestones::HeadlineCase::Running { goal, .. } => milestone.headline(goal),
        milestones::HeadlineCase::Count(_)
        | milestones::HeadlineCase::Complete(_)
        | milestones::HeadlineCase::Open(_)
        | milestones::HeadlineCase::Closed(_)
        | milestones::HeadlineCase::Ended { .. } => None,
    };
    crate::pages::milestones::work_headline(words, headline, milestone.goals.as_slice(), report, names)
}

fn piece(b: &mut Builder, w: &Words, root: &Domain, row: &ProgressPiece) {
    let name = crate::common::chat::row_title(&row.name);
    let figure = piece_figure(w, row);
    let opened = piece_headline(w, root, row);
    draw_row(b, w, &name, &figure, opened.as_deref().unwrap_or(&[]), row.shares);
}

fn purpose_figure(w: &Words, row: &ProgressPurpose) -> Box<[u8]> {
    let ProgressShares { done, total, .. } = row.shares;
    if total == 0 {
        return Box::default();
    }
    if done == total {
        return w.say(Word::HomeProgressDone, &[]);
    }
    let word = if row.goals_only { Word::HomeProgressGoals } else { Word::HomeProgressCount };
    w.say(word, &[Hole::Number(done), Hole::Number(total)])
}

fn purpose(b: &mut Builder, w: &Words, row: &ProgressPurpose) {
    let figure = purpose_figure(w, row);
    let mut names = List::with_capacity(row.pieces.len());
    for piece in &row.pieces {
        names.push(crate::common::chat::row_title(piece)).expect("one title per piece");
    }
    draw_row(b, w, &row.name, &figure, &join_names(names.as_slice()), row.shares);
}

fn draw_row(b: &mut Builder, w: &Words, name: &[u8], figure: &[u8], opened: &[u8], shares: ProgressShares) {
    if w.shell == Shell::Terminal {
        b.open(Role::Paragraph);
        b.style(look::HOME_PROGRESS_ROW);
        b.text(Run::Plain, name);
        for part in [figure, opened] {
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
    b.run(Run::Plain, name);
    b.close();
    bar(b, w, shares, figure);
    if !figure.is_empty() {
        b.open(Role::Text);
        b.style(look::HOME_PROGRESS_FIGURE);
        b.state(State::ShownFolded);
        b.run(Run::Plain, figure);
        b.close();
    }
    if !opened.is_empty() {
        text(b, Role::Paragraph, opened, Some(look::HOME_PROGRESS_PIECES));
    }
    b.close();
}

fn bar(b: &mut Builder, w: &Words, shares: ProgressShares, figure: &[u8]) {
    b.open(if shares.total == 0 { Role::Slot } else { Role::Progress });
    b.style(look::HOME_PROGRESS_BAR);
    b.state(State::ShownFolded);
    if shares.total != 0 {
        // A change or chat has no figure, but the fraction still needs value words.
        let count = if figure.is_empty() {
            Some(w.say(Word::GoalsBarCount, &[Hole::Number(shares.done), Hole::Number(shares.total)]))
        } else {
            b.name(figure);
            None
        };
        let value = count.as_deref().unwrap_or(figure);
        b.run(Run::Plain, value);
        b.fraction(Fraction { done: shares.done, total: shares.total });
        if shares.underway != 0 {
            // Paint the cumulative share first, then the done share over its start.
            b.open(Role::Progress);
            b.style(look::HOME_PROGRESS_UNDERWAY);
            b.run(Run::Plain, value);
            let done = shares.done.checked_add(shares.underway).expect("the two shares fit within the total");
            b.fraction(Fraction { done, total: shares.total });
            b.close();
        }
    }
    b.close();
}
