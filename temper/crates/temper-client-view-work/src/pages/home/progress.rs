//! Brief's Progress list (temper/docs/design/client/pages/home.md, 1.1, Progress).
use super::{
    Act, Bindings, Facts, Shell, TimeForm, Times, Word, Words, empty_shape, join_names, look, open_section_head, text,
    tiles::work_words,
};
use crate::pages::work::flight::{self, Rows};
use skein_lib::{List, bytes::concat};
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{
        home::{
            PROGRESS_ROWS, Progress, ProgressPiece, ProgressPurpose, ProgressShares, PurposeState, PurposeTally,
            progress,
        },
        work::recent,
    },
};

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
    match &progress {
        Progress::Pieces { .. } => b.style(look::FLIGHT_ROWS),
        Progress::Unknown
        | Progress::TooLarge(_)
        | Progress::Nothing
        | Progress::BeingGrouped
        | Progress::Purposes { .. } => b.style(look::HOME_PROGRESS_ROWS),
    }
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
    let mut flight = Rows { root, words: w, bindings, times, project };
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
                flight.live_line(b, row, false);
            }
            if more == 0 {
                rows.len()
            } else {
                more_note(b, w, flight.bindings, project, more);
                PROGRESS_ROWS
            }
        }
        Progress::Purposes { rows, .. } => {
            let clock = recent::Clock::new(flight.times.now, w.zone_minutes);
            flight.times.next = [flight.times.next, clock.next_hour()].into_iter().flatten().min();
            for row in &rows {
                purpose(b, &mut flight, row);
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

/// A name, bar and count in each ruled row (temper/docs/design/client/pages/home-writing.md, 1).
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

fn purpose(b: &mut Builder, flight: &mut Rows<'_>, row: &ProgressPurpose) {
    let w = flight.words;
    let ProgressShares { done, underway, total } = row.shares;
    let budgets = crate::shared::budgets(flight.root);
    let count = w.say(Word::GoalCount, &[Hole::Number(done), Hole::Number(total)]);
    if w.shell == Shell::Terminal {
        b.open(Role::Paragraph);
        b.text(Run::Plain, &row.name);
        if total > 0 {
            w.text(b, Word::ToolSeparator, &[]);
            b.text(Run::Plain, &count);
        }
        if let Some(state) = row.state {
            w.text(b, Word::ToolSeparator, &[]);
            match state {
                PurposeState::InFlight(state) => w.text(b, work_words(state, budgets).0, &[]),
                PurposeState::Landed => {
                    b.text(Run::Plain, "✓ ".as_bytes());
                    w.text(b, Word::GoalLandedAlone, &[]);
                }
            }
        }
        if !row.pieces.is_empty() {
            let mut names = List::with_capacity(row.pieces.len());
            for piece in &row.pieces {
                let title = match piece {
                    ProgressPiece::InFlight(piece) => crate::common::chat::row_title(&piece.title),
                    ProgressPiece::Ended(piece) => piece.title.clone(),
                };
                names.push(title).expect("one title per piece");
            }
            w.text(b, Word::ToolSeparator, &[]);
            b.text(Run::Plain, &join_names(names.as_slice()));
        }
        b.close();
        return;
    }

    let mut counts = List::with_capacity(row.tally.len());
    for tally in &row.tally {
        let (word, count) = match *tally {
            PurposeTally::InFlight(state, count) => (work_words(state, budgets).0, count),
            PurposeTally::Ended(outcome, count) => (flight::outcome_word(outcome), count),
        };
        let number = skein_lib::Decimal::of(u64::from(count));
        counts.push(concat(&[number.as_bytes(), b" ", &w.say(word, &[])])).expect("one title part per tally");
    }
    let title = join_names(counts.as_slice());

    b.open(Role::Disclosure);
    b.style(look::HOME_PURPOSE);
    b.open(Role::Slot);
    b.style(look::HOME_PURPOSE_LINE);
    b.state(State::ShownFolded);
    if row.state.is_none() && !title.is_empty() {
        b.hint(&title);
    }
    empty_shape(b, look::HOME_PURPOSE_CARET);
    text(b, Role::Text, &row.name, Some(look::HOME_PURPOSE_NAME));
    if total > 0 {
        let waiting = total.saturating_sub(done).saturating_sub(underway);
        flight::bar_shares(b, w, [done, underway, waiting, 0], &count);
        flight::count_cell(b, &count);
    } else {
        flight::track(b, w, false);
    }
    match row.state {
        Some(PurposeState::InFlight(state)) => {
            flight::state_cell(b, state, &w.say(work_words(state, budgets).0, &[]), &title);
        }
        Some(PurposeState::Landed) => flight::landed_state(b, w, Some(&title)),
        None => {}
    }
    b.close();
    if !row.pieces.is_empty() {
        b.open(Role::Slot);
        b.style(look::FLIGHT_ROWS);
        b.style(look::HOME_PURPOSE_PIECES);
        for piece in &row.pieces {
            match piece {
                ProgressPiece::InFlight(piece) => flight.live_line(b, piece, false),
                ProgressPiece::Ended(piece) => flight.ended_line(b, piece, None),
            }
        }
        b.close();
    }
    b.close();
}
