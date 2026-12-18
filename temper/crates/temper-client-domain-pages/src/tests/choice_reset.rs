//! A chat's model pick against the task's own choice: a redelivered task keeps a pick under way, and the delivery
//! of the amended choice settles it, whatever the chat's run is doing meanwhile.
use super::fixtures;
use crate::pages::choice::{Context, Draft};
use jig_client::{contract as c, shapes::CHAT};
use skein_lib::List;

fn chosen(model: &[u8]) -> c::LlmChoice {
    c::LlmChoice {
        later: None,
        account: Some(7),
        main: Some(c::ModelEffort { model: fixtures::acts::text(model), effort: None, speed: None }),
        subagents: Some(List::with_capacity(0)),
    }
}

#[test]
fn the_amended_choice_settles_a_pick_under_way() {
    let task = fixtures::chat::task();
    let context = Some(Context::Task {
        project: task.project,
        task: task.chip.task,
        template: CHAT,
        revision: task.spec_revision,
        model_index: None,
    });
    let (first, second) = (chosen(b"first"), chosen(b"second"));
    let mut draft = Draft::default();
    draft.reset(context, Some(&first));
    assert_eq!(draft.requested, Some(first.clone()));
    draft.requested = Some(second.clone());
    draft.reset(context, Some(&first));
    assert_eq!(draft.requested, Some(second.clone()), "the same task delivered again keeps the pick under way");
    draft.reset(context, Some(&second));
    assert_eq!((&draft.requested, &draft.original), (&Some(second.clone()), &Some(second)));
    assert_eq!(draft.context, context);
}
