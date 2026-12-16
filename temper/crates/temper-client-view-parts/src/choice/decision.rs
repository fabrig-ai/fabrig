//! The closed picker's words for an immutable decision (client/pages/chat/conversation.md, 1).
use super::{account_row, choice, picker, shown};
use crate::{
    accounts::words::{join, who},
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_ui::phrases::Hole;
use temper_client_domain::Domain;

/// The recorded choice, not a draft or the task's current next-run choice.
#[must_use]
pub fn line(root: Option<&Domain>, project: Option<u32>, selected: &c::LlmChoice, w: &Words) -> Option<Box<[u8]>> {
    let main = selected.main.as_ref()?;
    let models = if let (Some(root), Some(project)) = (root, project)
        && let Some(me) = temper_client_domain::pages::accounts::current_me(root.client())
    {
        choice::offer(me, project)
    } else {
        None
    };
    let model = picker::offered_model(models, &main.model);
    let effort = main.effort.as_ref().or(match model {
        Some(model) => model.effort.as_ref(),
        None => None,
    });
    let mut name = picker::shown_choice(root, model, main.model.bytes(), effort, w);
    let speed = picker::current_speed(Some(selected), model);
    if speed != choice::STANDARD {
        name = join(&[&name, " · ".as_bytes(), &shown(speed, w)]);
    }
    if let (Some(account), Some(root), Some(model), Some(models)) = (selected.account, root, model, models)
        && picker::group_accounts(models, model.provider).len() > 1
        && let Some(row) = account_row(root, account)
    {
        name = join(&[&name, " · ".as_bytes(), &shown(who(row.email(), row.display.bytes()), w)]);
    }
    Some(w.say(Word::ModelChanged, &[Hole::Name(name)]))
}
