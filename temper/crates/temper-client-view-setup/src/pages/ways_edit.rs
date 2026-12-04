//! The offered order and its Save on How work runs (temper/docs/design/client/pages/settings-workflow.md, 1).
use crate::{
    bindings::Bindings,
    look,
    words::{Word, Words},
};
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::{
    Address, Domain,
    pages::{
        Act,
        project_ways::{self, Edit, Preview},
    },
};

pub(super) fn draw(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings, project: u32) {
    let Some(ways) = root.pages().project_ways() else { return };
    let edit = ways.edit();
    let offered = ways.offered();
    if offered.is_empty()
        && let Edit::Clean = edit
    {
        return;
    }
    super::settings::section_head(b, &w.say(Word::WaysOffered, &[]));
    b.close();
    if let Edit::Draft(draft) = edit {
        for (index, name) in draft.offer().iter().enumerate() {
            row(b, w, bindings, project, name, index != 0);
        }
    } else {
        let movable = ways.can_edit_order() && edit.sending().is_none();
        for (index, row_value) in offered.iter().enumerate() {
            row(b, w, bindings, project, &row_value.name, index != 0 && movable);
        }
    }
    status(b, root, w, bindings, project, edit);
    b.close();
}

fn row(b: &mut Builder, w: &Words, bindings: &mut Bindings, project: u32, name: &[u8], movable: bool) {
    b.open(Role::Slot);
    b.style(look::SETTINGS_SETTING);
    crate::cards::text(b, Role::Text, name);
    if movable {
        button(
            b,
            &w.say(Word::WaysMoveEarlier, &[Hole::Name(name.into())]),
            bindings,
            Act::WaysEdit { project, act: project_ways::Act::MoveEarlier { name: name.into() } },
        );
    }
    b.close();
}

fn button(b: &mut Builder, name: &[u8], bindings: &mut Bindings, act: Act) {
    b.open(Role::Button);
    b.style(look::SETTINGS_BTN);
    b.name(name);
    b.bind(bindings.insert(act));
    b.text(Run::Plain, name);
    b.close();
}

fn status(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings, project: u32, edit: &Edit) {
    match edit {
        Edit::Clean => {}
        Edit::Draft(draft) => match draft.preview() {
            Preview::Reading(_) => line(b, &w.say(Word::WaysPreviewing, &[])),
            Preview::Unavailable => line(b, &w.say(Word::WaysPreviewUnavailable, &[])),
            Preview::Ready(preview) => {
                button(
                    b,
                    &w.say(Word::Save, &[]),
                    bindings,
                    Act::WaysEdit { project, act: project_ways::Act::Save { preview: *preview } },
                );
            }
            Preview::Faulted(answer) => {
                for way in &answer.ways {
                    for fault in &way.faults {
                        line(b, fault);
                    }
                }
                for fault in &answer.faults {
                    line(b, fault);
                }
                more(b, w, answer.past);
            }
        },
        Edit::Pending(_) => line(b, &w.say(Word::WaysSaving, &[])),
        Edit::Opened(task) => super::settings::button_to(
            b,
            &w.say(Word::WaysReviewChange, &[]),
            bindings.insert(Act::Go { address: Address::Task { task: *task } }),
            false,
        ),
        Edit::Pushed(result) => {
            let branch = skein_lib::bytes::utf8_replaced(&result.branch);
            line(
                b,
                &w.say(
                    Word::WaysPushed,
                    &[
                        Hole::Name(branch.clone()),
                        Hole::Name(super::settings::project_name(root, w, project)),
                        Hole::Name(branch),
                    ],
                ),
            );
        }
        Edit::Refused(refused) => {
            line(b, &w.say(Word::WaysSaveRefused, &[]));
            for fault in &refused.faults {
                line(b, fault);
            }
            more(b, w, refused.past);
        }
        Edit::CoreRefused(refusal) => {
            line(b, &w.say(Word::WaysSaveRefused, &[]));
            line(b, refusal);
        }
        Edit::Unconfirmed => line(b, &w.say(Word::WaysSaveUnconfirmed, &[])),
    }
}

fn more(b: &mut Builder, w: &Words, past: u32) {
    if past != 0 {
        line(b, &w.say(Word::WaysMoreFaults, &[Hole::Number(u64::from(past))]));
    }
}

fn line(b: &mut Builder, words: &[u8]) {
    crate::cards::text(b, Role::Paragraph, words);
}
