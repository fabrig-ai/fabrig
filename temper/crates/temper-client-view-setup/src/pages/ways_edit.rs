//! The offered catalogue and gallery (temper/docs/design/client/pages/settings-workflow.md, 1).
use crate::{
    bindings::Bindings,
    look,
    words::{Shell, Word, Words},
};
use alloc::boxed::Box;
use core::hash::Hasher;
use skein_lib::{List, StateHasher};
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Domain,
    pages::{
        Act, home,
        project_ways::{self as ways, ProjectWays, Removal},
    },
};
use temper_client_protocol_wire::v1 as w;

mod examples;
mod foot;

struct Row<'a> {
    name: &'a [u8],
    headline: &'a [u8],
    line: Option<&'a [u8]>,
    path: Option<&'a w::BranchPath>,
    faults: &'a [Box<[u8]>],
    removed: bool,
}

pub(super) fn draw(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, project: u32) {
    let Some(ways) = root.pages().project_ways() else { return };
    let project_name = super::settings::project_name(root, words, project);
    let title = words.say(Word::CatalogueIn, &[Hole::Name(project_name)]);
    super::settings::section_head(b, &title);
    let panel = match ways.state() {
        ways::State::Shown(panel) if ways.too_large(root.client()).is_none() => Some(panel.as_ref()),
        ways::State::Shown(_) | ways::State::Loading | ways::State::Ended => None,
    };
    let catalogue = if let Some(panel) = panel
        && (panel.written_default.is_some() || !panel.offered.is_empty())
    {
        let source = if panel.own_ways { Word::CatalogueOwn } else { Word::CatalogueStock };
        let count = u64::from(panel.offered.len());
        text(b, Role::Text, &words.say(source, &[Hole::Number(count)]), look::CATALOGUE_MUTED);
        Some(panel)
    } else {
        None
    };
    b.close();
    if let Some(panel) = panel
        && let Some(stock) = &panel.stock
    {
        let name = crate::common::stock_need::name(root, words, project);
        let line = crate::common::stock_need::line(words, &name, stock.commit.as_deref(), &stock.words);
        text(b, Role::Paragraph, &line, look::CATALOGUE_MUTED);
    }
    if let Some(catalogue) = catalogue {
        if words.shell == Shell::Browser {
            read_catalogue(b, words, bindings, project, ways, catalogue, &title);
        } else {
            draw_catalogue(b, root, words, bindings, project, ways, catalogue, &title);
        }
    } else if let Some(refused) = ways.too_large(root.client()) {
        crate::common::too_large::part(b, words, &title, refused);
    } else if let ways::State::Ended | ways::State::Shown(_) = ways.state() {
        foot::line(b, &words.say(Word::WaysEnded, &[]));
    }
    if words.shell == Shell::Terminal {
        foot::draw(b, root, words, bindings, project, ways, panel, catalogue.is_some());
    }
    b.close();
}

fn read_catalogue(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    ways: &ProjectWays,
    panel: &w::WaysPanel,
    title: &[u8],
) {
    if !panel.offered.is_empty() {
        let selected = ways.selected();
        b.open(Role::Slot);
        b.style(look::CATALOGUE_LAYOUT);
        b.open(Role::Tabs);
        b.name(title);
        b.style(look::CATALOGUE_TABS);
        for row in &panel.offered {
            tab(b, words, bindings, project, &from_row(row, false, true), selected == Some(row.name.as_ref()));
        }
        b.close();
        if let Some(name) = selected
            && let Some(row) = find_row(panel.offered.as_slice(), name)
        {
            pane(b, words, bindings, project, ways, &from_row(row, false, true), false, false, false);
        }
        b.close();
    }
    examples::draw(b, words, bindings, project, ways.examples(), panel.gallery.as_slice());
}

#[expect(clippy::too_many_arguments, reason = "the catalogue shares the frame's bindings and project")]
fn draw_catalogue(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    ways: &ProjectWays,
    panel: &w::WaysPanel,
    title: &[u8],
) {
    let editable = ways.can_edit(root.client());
    let repository = home::chat_repository(root, project);
    let shown = rows(ways, panel);
    if !shown.is_empty() {
        let selected = ways.selected();
        b.open(Role::Slot);
        b.style(look::CATALOGUE_LAYOUT);
        b.open(Role::Tabs);
        b.name(title);
        b.style(look::CATALOGUE_TABS);
        for row in &shown {
            tab(b, words, bindings, project, row, selected == Some(row.name));
        }
        b.close();
        let mut earlier = false;
        for row in &shown {
            if selected == Some(row.name) {
                pane(b, words, bindings, project, ways, row, editable, repository.is_some(), earlier);
                break;
            }
            earlier |= !row.removed;
        }
        b.close();
    }
    if let Some((owner, name)) = repository {
        b.open(Role::Slot);
        b.style(look::CATALOGUE_NOTE);
        crate::cards::text(b, Role::Heading { level: 3 }, &words.say(Word::CatalogueYourOwn, &[]));
        text(
            b,
            Role::Paragraph,
            &words.say(Word::CatalogueDescribeLine, &[Hole::Name(owner), Hole::Name(name)]),
            look::CATALOGUE_MUTED,
        );
        b.open(Role::Button);
        b.style(look::SETTINGS_BTN);
        b.style(look::SETTINGS_SMALL);
        b.name(&words.say(Word::CatalogueDescribe, &[]));
        let prompt = words.say(Word::CatalogueDescribePrompt, &[]);
        b.bind(bindings.insert(Act::WaysEdit { project, act: ways::Act::Describe { words: prompt } }));
        b.close();
        b.close();
    }
    gallery(b, words, bindings, project, ways, panel, editable);
}

#[expect(clippy::manual_find, reason = "step code uses a loop to find the row by name")]
fn find_row<'a>(rows: &'a [w::WayRow], name: &[u8]) -> Option<&'a w::WayRow> {
    for row in rows {
        if row.name.as_ref() == name {
            return Some(row);
        }
    }
    None
}

fn from_row(row: &w::WayRow, removed: bool, path: bool) -> Row<'_> {
    Row {
        name: &row.name,
        headline: if row.headline.is_empty() { &row.name } else { &row.headline },
        line: row.line.as_deref(),
        path: if path { row.path.as_ref() } else { None },
        faults: row.faults.as_slice(),
        removed,
    }
}

fn rows<'a>(ways: &'a ProjectWays, panel: &'a w::WaysPanel) -> List<Row<'a>> {
    let Some(draft) = ways.edit().draft() else {
        let mut shown = List::with_capacity(panel.offered.len());
        for row in &panel.offered {
            shown.push(from_row(row, false, true)).ok().expect("one row per offer");
        }
        return shown;
    };
    let answered = if let Some(answer) = draft.answer() { answer.ways.as_slice() } else { &[] };
    let mut shown = List::with_capacity(u32::try_from(draft.picks().len()).expect("bounded picks"));
    for pick in draft.picks() {
        let name = &pick.name;
        let row = if let Some(row) = find_row(answered, name) {
            from_row(row, false, true)
        } else if let Some(row) = find_row(panel.offered.as_slice(), name) {
            from_row(row, pick.removed, pick.removed)
        } else {
            let mut line = None;
            let mut path = None;
            for entry in &panel.gallery {
                if entry.name == *name {
                    line = Some(entry.line.as_ref());
                    if pick.removed {
                        path = entry.path.as_ref();
                    }
                    break;
                }
            }
            Row { name, headline: name, line, path, faults: &[], removed: pick.removed }
        };
        shown.push(row).ok().expect("one row per pick");
    }
    shown
}

fn row_key(project: u32, name: &[u8], kind: u16) -> skein_ui::Key {
    let mut named = StateHasher::new();
    named.write(name);
    skein_ui::Key { owner: look::owner(), kind, a: u64::from(project), b: named.finish() }
}

fn tab(b: &mut Builder, words: &Words, bindings: &mut Bindings, project: u32, row: &Row<'_>, selected: bool) {
    b.open(Role::Slot);
    b.key(row_key(project, row.name, 106));
    b.open(Role::Tab);
    b.style(look::CATALOGUE_TAB);
    if selected {
        b.state(State::Selected);
        b.style(look::CATALOGUE_SELECTED);
    }
    b.name(row.headline);
    if words.shell == Shell::Browser {
        b.hint(row.headline);
    }
    b.bind(bindings.insert(Act::WaysEdit { project, act: ways::Act::Select { name: row.name.into() } }));
    if row.removed {
        text(b, Role::Text, &words.say(Word::CatalogueRemoved, &[]), look::CATALOGUE_PILL);
    }
    b.close();
    if words.shell == Shell::Terminal
        && let Some(line) = row.line
    {
        way_line(b, words, row, line);
    }
    for fault in row.faults {
        foot::line(b, fault);
    }
    b.close();
}

#[expect(clippy::too_many_arguments, reason = "one pane projects the selected way and its available acts")]
fn pane(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    ways: &ProjectWays,
    row: &Row<'_>,
    editable: bool,
    has_repository: bool,
    earlier: bool,
) {
    b.open(Role::Group);
    b.name(row.headline);
    b.style(look::CATALOGUE_PANE);
    b.open(Role::Slot);
    b.style(look::CATALOGUE_PANE_HEAD);
    if words.shell == Shell::Browser
        && let Some(line) = row.line
    {
        way_line(b, words, row, line);
    }
    if editable {
        b.open(Role::Slot);
        b.style(look::CATALOGUE_ACTS);
        row_acts(b, words, bindings, project, ways, row, has_repository, earlier);
        b.close();
    }
    b.close();
    if let Some(path) = row.path {
        b.open(Role::Slot);
        b.key(row_key(project, row.name, 107));
        if row.removed {
            b.style(look::CATALOGUE_REMOVED);
        }
        crate::common::ways::rail(b, path, words);
        b.close();
    }
    b.close();
}

/// The way's line; the browser cuts it at two lines, so it is whole on hover.
fn way_line(b: &mut Builder, words: &Words, row: &Row<'_>, line: &[u8]) {
    b.open(Role::Paragraph);
    b.style(if row.removed { look::CATALOGUE_REMOVED } else { look::CATALOGUE_LINE });
    b.name(line);
    if words.shell == Shell::Browser {
        b.hint(line);
    }
    b.text(Run::Plain, line);
    b.close();
}

#[expect(clippy::too_many_arguments, reason = "the offered acts share the panel permissions and selection")]
fn row_acts(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    ways: &ProjectWays,
    row: &Row<'_>,
    has_repository: bool,
    earlier: bool,
) {
    let name = row.name;
    if row.removed {
        let act = if ways.room() { Some(ways::Act::Restore { name: name.into() }) } else { None };
        quiet(b, &words.say(Word::CatalogueRestore, &[]), act, None, bindings, project);
        return;
    }
    if earlier {
        let label = words.say(Word::WaysMoveEarlier, &[Hole::Name(name.into())]);
        open_quiet(b, &label, Some(ways::Act::MoveEarlier { name: name.into() }), bindings, project);
        if words.shell == Shell::Browser {
            b.style(look::CATALOGUE_MOVE);
            b.hint(&label);
        }
        b.close();
    }
    if has_repository {
        let prompt = words.say(Word::CatalogueChangePrompt, &[Hole::Name(name.into())]);
        quiet(
            b,
            &words.say(Word::CatalogueChange, &[]),
            Some(ways::Act::Change { name: name.into(), words: prompt }),
            None,
            bindings,
            project,
        );
    }
    let (act, reason) = match ways.removal(name) {
        Removal::Allowed => (Some(ways::Act::Remove { name: name.into() }), None),
        Removal::LastExit => (None, Some(words.say(Word::CatalogueLastExit, &[]))),
        Removal::Unknown => (None, None),
    };
    quiet(b, &words.say(Word::CatalogueRemove, &[]), act, reason.as_deref(), bindings, project);
}

fn open_quiet(b: &mut Builder, name: &[u8], act: Option<ways::Act>, bindings: &mut Bindings, project: u32) {
    b.open(Role::Button);
    b.style(look::CATALOGUE_QUIET);
    b.name(name);
    if let Some(act) = act {
        b.bind(bindings.insert(Act::WaysEdit { project, act }));
    } else {
        b.state(State::Disabled);
    }
}

fn quiet(
    b: &mut Builder,
    name: &[u8],
    act: Option<ways::Act>,
    reason: Option<&[u8]>,
    bindings: &mut Bindings,
    project: u32,
) {
    open_quiet(b, name, act, bindings, project);
    if let Some(reason) = reason {
        b.style(look::CATALOGUE_GUARD);
        b.description(reason);
    }
    b.close();
}

fn gallery(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    ways: &ProjectWays,
    panel: &w::WaysPanel,
    editable: bool,
) {
    if panel.gallery.is_empty() {
        return;
    }
    b.open(Role::Slot);
    b.style(look::CATALOGUE_NOTE);
    crate::cards::text(b, Role::Heading { level: 3 }, &words.say(Word::CatalogueGallery, &[]));
    text(b, Role::Paragraph, &words.say(Word::CatalogueGalleryLine, &[]), look::CATALOGUE_MUTED);
    b.open(Role::List);
    b.style(look::CATALOGUE_GALLERY);
    for entry in &panel.gallery {
        if find_row(panel.offered.as_slice(), &entry.name).is_some() {
            continue;
        }
        b.open(Role::Item);
        b.style(look::CATALOGUE_GALLERY_ROW);
        text(b, Role::Text, &entry.name, look::CATALOGUE_NAME);
        text(b, Role::Paragraph, &entry.line, look::CATALOGUE_MUTED);
        if let Some(needs) = &entry.needs {
            text(b, Role::Text, needs, look::CATALOGUE_MUTED);
        } else {
            gallery_act(b, words, bindings, project, ways, entry, editable);
        }
        b.close();
    }
    b.close();
    b.close();
}

fn gallery_act(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    ways: &ProjectWays,
    entry: &w::GalleryRow,
    editable: bool,
) {
    let tag = match entry.kind {
        w::GalleryKind::Defaults => Word::CatalogueDefaults,
        w::GalleryKind::Floor => Word::CatalogueFloor,
        w::GalleryKind::Grant => Word::CatalogueGrant,
        w::GalleryKind::Way => {
            if let Some(draft) = ways.edit().draft()
                && draft.offer().contains(&entry.name)
            {
                text(b, Role::Text, &words.say(Word::CatalogueAdded, &[]), look::CATALOGUE_PILL);
            } else if editable && ways::gallery_addable(entry) {
                let act = if ways.room() { Some(ways::Act::Add { name: entry.name.clone() }) } else { None };
                quiet(b, &words.say(Word::CatalogueAdd, &[]), act, None, bindings, project);
            }
            return;
        }
    };
    text(b, Role::Text, &words.say(tag, &[]), look::CATALOGUE_MUTED);
}

use super::settings::text;
