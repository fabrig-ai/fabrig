//! The read-only examples (temper/docs/design/client/pages/settings-workflow.md, 1).
use super::text;
use crate::{
    bindings::Bindings,
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_ui::{Builder, Role, Run, Shortcut, State, phrases::Hole};
use temper_client_domain::pages::{Act, project_ways};
use temper_client_protocol_wire::v1 as w;

pub(super) fn draw(
    b: &mut Builder,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    open: bool,
    gallery: &[w::GalleryRow],
) {
    let mut examples = skein_lib::List::with_capacity(u32::try_from(gallery.len()).expect("gallery is bounded"));
    for row in gallery {
        // These four are the stock catalogue, not part of the examples deck.
        if ![b"land".as_slice(), b"change", b"goal", b"milestone"].contains(&row.name.as_ref()) {
            examples.push(row).expect("one example per gallery row at most");
        }
    }
    b.open(Role::Slot);
    b.style(look::CATALOGUE_NOTE);
    b.style(look::HOW_OWN);
    b.open(Role::Slot);
    b.style(look::HOW_OWN_WORDS);
    crate::cards::text(b, Role::Heading { level: 3 }, &words.say(Word::CatalogueYourOwn, &[]));
    own_line(b, words);
    b.open(Role::Paragraph);
    b.style(look::CATALOGUE_MUTED);
    b.style(look::HOW_OWN_MORE);
    let more = words.say(Word::HowOwnMore, &[]);
    b.name(&more);
    b.text(Run::Plain, &more);
    b.close();
    b.close();
    if !examples.is_empty() {
        card(b, words, bindings, project);
    }
    b.close();
    if open && !examples.is_empty() {
        dialog(b, words, bindings, project, examples.as_slice());
    }
}

fn own_line(b: &mut Builder, words: &Words) {
    let directory = b".temper/";
    let line = words.say(Word::HowOwnAsk, &[Hole::Name(directory.as_slice().into())]);
    b.open(Role::Paragraph);
    b.style(look::CATALOGUE_MUTED);
    b.name(&line);
    if let Some(i) = skein_lib::bytes::find(&line, directory)
        && let Some(after) = i.checked_add(directory.len())
        && let (Some(prefix), Some(suffix)) = (line.get(..i), line.get(after..))
    {
        b.text(Run::Plain, prefix);
        b.text(Run::Code, directory);
        b.text(Run::Plain, suffix);
    } else {
        b.text(Run::Plain, &line);
    }
    b.close();
}

fn card(b: &mut Builder, words: &Words, bindings: &mut Bindings, project: u32) {
    let title = words.say(Word::HowExamples, &[]);
    b.open(Role::Slot);
    b.style(look::HOW_GALLERY_DECK);
    b.open(Role::Button);
    b.style(look::HOW_GALLERY_CARD);
    b.name(&title);
    b.bind(bindings.insert(Act::WaysEdit { project, act: project_ways::Act::Examples { open: true } }));
    b.open(Role::Text);
    b.style(look::HOW_GALLERY_SKETCH);
    b.open(Role::Text);
    b.close();
    b.close();
    b.open(Role::Text);
    b.style(look::HOW_GALLERY_CARD_WORDS);
    text(b, Role::Text, &title, look::HOW_GALLERY_CARD_TITLE);
    text(b, Role::Text, &words.say(Word::HowExamplesDetail, &[]), look::HOW_GALLERY_CARD_DETAIL);
    b.close();
    b.open(Role::Text);
    b.style(look::HOW_GALLERY_CARD_GO);
    b.close();
    b.close();
    b.close();
}

fn dialog(b: &mut Builder, words: &Words, bindings: &mut Bindings, project: u32, rows: &[&w::GalleryRow]) {
    let title = words.say(Word::HowExamples, &[]);
    let total = u64::try_from(rows.len()).expect("gallery is bounded");
    b.open(Role::Dialog);
    b.name(&title);
    b.style(look::GALLERY);
    b.state(State::FoldsAway);
    b.open(Role::Slot);
    b.style(look::GALLERY_HEAD);
    b.open(Role::Slot);
    text(b, Role::Paragraph, &title, look::GALLERY_KICKER);
    crate::cards::text(b, Role::Heading { level: 2 }, &words.say(Word::HowExamplesTitle, &[]));
    b.close();
    b.open(Role::Slot);
    b.style(look::GALLERY_HEAD_END);
    text(b, Role::Text, &count(words, 1, total), look::GALLERY_COUNT);
    b.open(Role::Button);
    b.style(look::GALLERY_CLOSE);
    b.name(&words.say(Word::Close, &[]));
    b.bind(bindings.insert(Act::WaysEdit { project, act: project_ways::Act::Examples { open: false } }));
    b.shortcut(Shortcut::ESCAPE);
    b.text(Run::Plain, "×".as_bytes());
    b.close();
    b.close();
    b.close();
    b.open(Role::Slot);
    b.style(look::GALLERY_TRACK);
    for row in rows {
        slide(b, words, row);
    }
    b.close();
    foot(b, words, total);
    b.close();
}

fn slide(b: &mut Builder, words: &Words, row: &w::GalleryRow) {
    b.open(Role::Group);
    b.style(look::GALLERY_SLIDE);
    b.name(&row.name);
    b.open(Role::Slot);
    b.style(look::GALLERY_SLIDE_HEAD);
    text(b, Role::Heading { level: 3 }, &row.name, look::GALLERY_NAME);
    let pill = match row.kind {
        w::GalleryKind::Defaults | w::GalleryKind::Floor => Some(Word::HowExamplesAll),
        w::GalleryKind::Grant => Some(Word::HowExamplesStanding),
        w::GalleryKind::Way => None,
    };
    if let Some(pill) = pill {
        text(b, Role::Text, &words.say(pill, &[]), look::CATALOGUE_PILL);
    }
    b.close();
    text(b, Role::Paragraph, &row.line, look::GALLERY_LINE);
    if let Some(path) = &row.path {
        crate::common::ways::rail(b, path, words);
    } else {
        b.open(Role::Slot);
        b.style(look::GALLERY_NONE);
        let line = match &row.needs {
            Some(line) => line.clone(),
            None if row.kind == w::GalleryKind::Way => words.say(Word::HowExamplesUnavailable, &[]),
            None => words.say(Word::HowExamplesNoPath, &[]),
        };
        crate::cards::text(b, Role::Paragraph, &line);
        b.close();
    }
    b.close();
}

fn foot(b: &mut Builder, words: &Words, total: u64) {
    b.open(Role::Slot);
    b.style(look::GALLERY_FOOT);
    text(b, Role::Paragraph, &words.say(Word::HowExamplesFoot, &[]), look::GALLERY_HINT);
    b.open(Role::Slot);
    b.style(look::GALLERY_NAV);
    local_button(b, &words.say(Word::HowExamplesPrevious, &[]), look::GALLERY_PREV);
    b.open(Role::Slot);
    b.style(look::GALLERY_DOTS);
    for index in 1..=total {
        local_button(b, &count(words, index, total), look::GALLERY_DOT);
    }
    b.close();
    local_button(b, &words.say(Word::HowExamplesNext, &[]), look::GALLERY_NEXT);
    b.close();
    b.close();
}

fn count(words: &Words, index: u64, total: u64) -> Box<[u8]> {
    words.say(Word::HowExamplesCount, &[Hole::Number(index), Hole::Number(total)])
}

// The shell drives the scroll track. These buttons never send an engine request.
fn local_button(b: &mut Builder, label: &[u8], style: skein_ui::Style) {
    b.open(Role::Button);
    b.name(label);
    b.style(style);
    b.close();
}
