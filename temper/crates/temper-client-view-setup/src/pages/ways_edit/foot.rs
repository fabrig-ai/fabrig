//! The catalogue's batch note, navigation and keyed outcomes (temper/docs/design/client/pages/settings-workflow.md, 1).
use crate::{
    bindings::Bindings,
    look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{List, bytes::utf8_replaced};
use skein_ui::{Builder, Role, Run, State, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    pages::{
        Act, home,
        project_ways::{self as ways, Draft, Edit, Keep, Preview, ProjectWays},
    },
};
use temper_client_protocol_wire::v1 as w;

#[expect(clippy::too_many_arguments, reason = "the foot shares the project's read and Settings-owned replies")]
pub(super) fn draw(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    project: u32,
    ways: &ProjectWays,
    panel: Option<&w::WaysPanel>,
    readable: bool,
) {
    let left = home::project_ways_step(root, project) == Some(false);
    let writing = if let Some(panel) = panel { panel.writing.as_ref() } else { None };
    if !readable
        && !left
        && writing.is_none()
        && let (Edit::Clean, Keep::Idle) = (ways.edit(), ways.keeping())
    {
        return;
    }
    b.open(Role::Slot);
    b.style(look::CATALOGUE_FOOT);
    if readable && let Some(panel) = panel {
        if let Some(draft) = ways.edit().draft() {
            note(b, words, panel, Some(draft));
        } else if let Edit::Clean = ways.edit() {
            note(b, words, panel, None);
        }
    }
    status(b, root, words, bindings, project, ways.edit());
    if let Some(writing) = writing {
        line(b, &writing.title);
        let same = if let Edit::Opened(task) = ways.edit() { *task == writing.task } else { false };
        if !same {
            review(b, words, bindings, writing.task);
        }
    }
    match ways.keeping() {
        Keep::Idle | Keep::Kept => {}
        Keep::Sending(_) => line(b, &words.say(Word::CatalogueKeeping, &[])),
        Keep::Refused => line(b, &words.say(Word::CatalogueKeepRefused, &[])),
    }
    b.open(Role::Slot);
    b.style(look::CATALOGUE_FOOT_ACTS);
    if left {
        button(b, &words.say(Word::CatalogueLater, &[]), Some(ways::Act::Later), bindings, project, false);
        if ways.can_keep(root.client()) {
            button(b, &words.say(Word::CatalogueKeep, &[]), Some(ways::Act::Keep), bindings, project, true);
        }
    }
    if let Edit::Draft(draft) = ways.edit() {
        let act = if ways.can_edit(root.client())
            && let Some(preview) = draft.ready()
        {
            Some(ways::Act::Save { preview })
        } else {
            None
        };
        button(b, &words.say(Word::WaysReviewChange, &[]), act, bindings, project, true);
    }
    b.close();
    b.close();
}

fn note(b: &mut Builder, words: &Words, panel: &w::WaysPanel, draft: Option<&Draft>) {
    let repository = match &panel.own.repository {
        Some(name) => utf8_replaced(name),
        None => words.say(Word::CatalogueRepository, &[]),
    };
    b.open(Role::Paragraph);
    b.style(look::CATALOGUE_MUTED);
    if let Some(draft) = draft {
        changes(b, words, panel, draft);
        words.text(b, Word::CatalogueEditedNote, &[Hole::Name(repository)]);
    } else {
        words.text(b, Word::CatalogueCleanNote, &[Hole::Name(repository)]);
    }
    b.close();
}

fn changes(b: &mut Builder, words: &Words, panel: &w::WaysPanel, draft: &Draft) {
    let mut has_note = false;
    let mut remaining = List::with_capacity(panel.offered.len());
    for row in &panel.offered {
        if draft.offer().contains(&row.name) {
            remaining.push(row.name.as_ref()).expect("at most one remaining name per offer");
        } else {
            change(b, &mut has_note, &words.say(Word::CatalogueRemovedNote, &[Hole::Name(row.name.clone())]));
        }
    }
    let mut remaining = remaining.iter();
    let mut reordered = false;
    for name in draft.offer() {
        if super::find_row(panel.offered.as_slice(), name).is_some() {
            reordered |= remaining.next() != Some(&name.as_ref());
        } else {
            change(b, &mut has_note, &words.say(Word::CatalogueAddedNote, &[Hole::Name(name.clone())]));
        }
    }
    if reordered {
        change(b, &mut has_note, &words.say(Word::CatalogueOrderNote, &[]));
    }
    if has_note {
        b.text(Run::Plain, b". ");
    }
}

fn change(b: &mut Builder, has_note: &mut bool, words: &[u8]) {
    if *has_note {
        b.text(Run::Plain, b"; ");
    }
    b.text(Run::Plain, words);
    *has_note = true;
}

fn status(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, project: u32, edit: &Edit) {
    match edit {
        Edit::Clean => {}
        Edit::Draft(draft) => match draft.preview() {
            Preview::Reading(_) => line(b, &words.say(Word::WaysPreviewing, &[])),
            Preview::Unavailable => line(b, &words.say(Word::WaysPreviewUnavailable, &[])),
            Preview::Answered { answer, .. } => faults(b, words, &answer.faults, answer.past),
        },
        Edit::Pending { .. } => line(b, &words.say(Word::WaysSaving, &[])),
        Edit::Opened(task) => review(b, words, bindings, *task),
        Edit::Pushed(result) => {
            let branch = utf8_replaced(&result.branch);
            line(
                b,
                &words.say(
                    Word::WaysPushed,
                    &[
                        Hole::Name(branch.clone()),
                        Hole::Name(super::super::settings::project_name(root, words, project)),
                        Hole::Name(branch),
                    ],
                ),
            );
        }
        Edit::Refused(refused) => {
            line(b, &words.say(Word::WaysSaveRefused, &[]));
            faults(b, words, &refused.faults, refused.past);
        }
        Edit::CoreRefused(refusal) => {
            line(b, &words.say(Word::WaysSaveRefused, &[]));
            if let Some(reason) = crate::shared::core_refusal_words(refusal, root.client().domain_limits(), words) {
                line(b, &reason);
            }
        }
        Edit::Unconfirmed => line(b, &words.say(Word::WaysSaveUnconfirmed, &[])),
    }
}

fn faults(b: &mut Builder, words: &Words, faults: &List<Box<[u8]>>, past: u32) {
    for fault in faults {
        line(b, fault);
    }
    if past != 0 {
        line(b, &words.say(Word::WaysMoreFaults, &[Hole::Number(u64::from(past))]));
    }
}

fn review(b: &mut Builder, words: &Words, bindings: &mut Bindings, task: u64) {
    super::super::settings::button_to(
        b,
        &words.say(Word::WaysReviewChange, &[]),
        bindings.insert(Act::Go { address: Address::Task { task } }),
        false,
    );
}

fn button(b: &mut Builder, name: &[u8], act: Option<ways::Act>, bindings: &mut Bindings, project: u32, primary: bool) {
    b.open(Role::Button);
    b.style(if primary { look::SETTINGS_PRIMARY } else { look::SETTINGS_BTN });
    b.name(name);
    if let Some(act) = act {
        b.bind(bindings.insert(Act::WaysEdit { project, act }));
    } else {
        b.state(State::Disabled);
    }
    b.text(Run::Plain, name);
    b.close();
}

pub(super) fn line(b: &mut Builder, words: &[u8]) {
    super::text(b, Role::Paragraph, words, look::CATALOGUE_STATUS);
}
