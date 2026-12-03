//! Dashboard's Latest list (temper/docs/design/client/pages/home.md, 1.1, Latest).
use super::{Address, Bindings, Shell, TimeForm, Times, Word, Words, WorkFilter, go, look, open_section_head, text};
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::pages::home::{LATEST_ROWS, LatestEvents, LatestKind, LatestRow};

pub(super) fn draw(
    b: &mut Builder,
    w: &Words,
    bindings: &mut Bindings,
    project: u32,
    latest: &LatestEvents,
    times: &mut Times,
) {
    let heading = w.say(Word::HomeLatest, &[]);
    b.open(Role::Region);
    b.style(look::HOME_LATEST);
    b.name(&heading);
    open_section_head(b, &heading);
    go(b, bindings, &w.say(Word::RailWork, &[]), Address::Work { project, filter: WorkFilter::All }, None);
    b.close();
    if let Some(expires) = latest.expires {
        times.next = Some(match times.next {
            Some(next) => next.min(expires),
            None => expires,
        });
    }
    for refused in latest.refused.into_iter().flatten() {
        crate::common::too_large::part(b, w, &heading, refused);
    }
    for row in &latest.rows {
        draw_row(b, w, row, times);
    }
    if w.shell == Shell::Browser {
        let drawn = u32::try_from(latest.rows.len()).expect("Latest keeps five rows");
        for _row in drawn..LATEST_ROWS {
            b.open(Role::Slot);
            b.style(look::HOME_EMPTY_ROW);
            b.close();
        }
    }
    b.close();
}

fn draw_row(b: &mut Builder, w: &Words, row: &LatestRow, times: &mut Times) {
    let (mark, mark_style, verb) = match row.kind {
        LatestKind::Landed => ("✓", Some(look::HOME_LATEST_LANDED), Word::GoalLanded),
        LatestKind::Started => ("▸", None, Word::HomeLatestStarted),
    };
    let clock = times.say(w, TimeForm::Clock, row.at);
    let when = w.say(verb, &[Hole::Name(clock)]);
    if w.shell == Shell::Browser {
        b.open(Role::Slot);
        b.style(look::HOME_LATEST_ROW);
        text(b, Role::Text, mark.as_bytes(), mark_style);
        text(b, Role::Text, &row.title, Some(look::HOME_LATEST_NAME));
        text(b, Role::Text, &when, Some(look::HOME_LATEST_TIME));
    } else {
        b.open(Role::Paragraph);
        b.text(Run::Plain, mark.as_bytes());
        b.text(Run::Plain, b" ");
        b.text(Run::Plain, &row.title);
        b.text(Run::Plain, b" ");
        b.text(Run::Plain, &when);
    }
    b.close();
}
