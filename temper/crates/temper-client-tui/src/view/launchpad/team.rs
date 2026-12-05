//! Team's launchpad rows (temper/docs/design/client/tui/pages/launchpad.md, 7).
use super::{Entry, Launchpad, columns, cut, ink, item, padded, push, span};
use crate::{
    Row, Tab, look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{
    List, Wall,
    bytes::{concat, copy_of},
};
use skein_ui::{Builder, Role, phrases::Hole};
use temper_client_domain::{Domain, pages::team};
use temper_client_view_parts::shared;

#[derive(Debug)]
pub(crate) struct TeamRow {
    pub role: Option<(u32, u64)>,
    pub name: Box<[u8]>,
    pub areas: Box<[u8]>,
    pub line: Box<[u8]>,
}

pub(super) fn read(part: &mut Launchpad, root: &Domain, me: &c::Me, project: u32, words: &Words) {
    let rows = team_rows(root, project, me, words, part.wall);
    part.team_count = rows.len();
    if part.tab != Some(Tab::Team) {
        return;
    }
    if rows.is_empty() && team::standing_roles(root, project).is_some() {
        let name = copy_of(part.project.as_deref().unwrap_or_default());
        push(&mut part.before, Role::Paragraph, &words.say(Word::NoRoleWorks, &[Hole::Name(name)]), None);
    }
    for row in rows.into_boxed() {
        part.entries.push(Entry::Team(row)).expect("launchpad team rows");
    }
}

pub(super) fn draw(b: &mut Builder, row: &TeamRow, widths: (usize, usize), part: &Launchpad, words: &Words) {
    let picked = match row.role {
        Some((project, task)) => part.picks(Row::Role { project, task }),
        None => false,
    };
    item(b, picked);
    let (names, areas) = widths;
    let name = padded(&row.name, names.saturating_add(3));
    let areas = if areas == 0 { Box::default() } else { padded(&row.areas, areas.saturating_add(3)) };
    let (line, end) = cut(&concat(&[&name, &areas, &row.line]), part.room(), words);
    let split = name.len().min(end);
    span(b, line.get(..split).expect("name boundary"), ink(picked, look::NAME));
    span(b, line.get(split..).expect("line boundary"), ink(picked, look::HINT));
    b.close();
}

pub(super) fn widths(entries: &List<Entry>) -> (usize, usize) {
    let mut names = 0;
    let mut areas = 0;
    for entry in entries {
        if let Entry::Team(row) = entry {
            names = names.max(columns(&row.name));
            areas = areas.max(columns(&row.areas));
        }
    }
    (names, areas)
}

fn held_areas(areas: Option<&team::HeldAreas>, holder: &team::Holder, words: &Words) -> Box<[u8]> {
    let Some(areas) = areas else { return Box::default() };
    let mut held: Box<[u8]> = Box::default();
    for area in &areas.rows {
        if area.holder.as_ref() == Some(holder) {
            held = if held.is_empty() { copy_of(&area.name) } else { concat(&[&held, b", ", &area.name]) };
        }
    }
    if areas.triager.as_ref() == Some(holder) {
        let triage = words.say(Word::Triage, &[]);
        held = if held.is_empty() { triage } else { concat(&[&held, b", ", &triage]) };
    }
    held
}
fn team_rows(root: &Domain, project: u32, me: &c::Me, words: &Words, wall: Wall) -> List<TeamRow> {
    let mut rows = List::uncapped();
    if team::standing_roles(root, project).is_none() {
        return rows;
    }
    let shown = team::shown_at(root, project, wall);
    let Some(facts) = shown.facts() else { return rows };
    let areas = team::areas(root, project);
    let yours = held_areas(areas.as_ref(), &team::Holder::Party(me.party.number), words);
    for role in &facts.roles {
        rows.push(TeamRow {
            role: Some((project, role.task)),
            name: copy_of(&role.name),
            areas: held_areas(areas.as_ref(), &team::Holder::Task(role.task), words),
            line: role.now.as_deref().unwrap_or_default().into(),
        })
        .expect("live standing roles");
    }
    if !yours.is_empty() {
        let mut line = Box::default();
        for person in &facts.people {
            if person.you {
                line = shared::person_line(words.view(), person).unwrap_or_default();
            }
        }
        rows.push(TeamRow { role: None, name: words.say(Word::You, &[]), areas: yours, line })
            .expect("the person comes last");
    }
    rows
}
