//! Offered goal templates in membership fixtures (temper/docs/design/client/ctl/areas.md).
use crate::tests::fixtures as f;
use jig_client::contract as c;
use skein_lib::List;

/// Offered goal templates and their creating bounds used by document tests.
pub(super) fn goal_me() -> c::Me {
    let mut me = f::choice_me(f::CHAT_BUDGET);
    let project = me.projects.get_mut(0).expect("project");
    let mut goal = project.templates.get(1).expect("stock chat").clone();
    goal.number = 2;
    goal.name = None;
    goal.executor = c::TemplateExecutor::Chosen;
    goal.budget = c::TemplateBudget::Given;
    goal.deadline = c::TemplateDeadline::Given;
    goal.tracked = Some(0);
    goal.label = 2;
    goal.flags.conversation = false;
    goal.flags.listed = true;
    let mut draft = goal.clone();
    draft.number = 4;
    draft.name = Some(b"draft-goal".as_slice().into());
    draft.executor = c::TemplateExecutor::Charter(5);
    let mut subagents = List::with_capacity(1);
    subagents.push(f::model_effort(b"gpt-6.1-sol", Some(b"medium"))).unwrap();
    draft.llm = Some(c::LlmChoice {
        later: Some(c::LlmLater {
            main: Some(f::model_effort(b"later-model", Some(b"high"))),
            subagents: Some(subagents.clone()),
        }),
        account: None,
        main: Some(f::model_effort(b"gpt-6.1-sol", Some(b"high"))),
        subagents: Some(subagents),
    });
    draft.resources = List::with_capacity(1);
    draft.resources.push(c::Symbol { connector: 1, symbol: 1 }).unwrap();
    let mut templates = List::with_capacity(2);
    templates.push(goal).unwrap();
    templates.push(draft).unwrap();
    project.templates = templates;
    project.creating.as_mut().unwrap().within.charters = List::from_boxed(Box::new([1, 2, 5]));
    me.charters = List::from_boxed(Box::new([c::MeCharter { number: 2, name: b"implementer".as_slice().into() }]));
    me
}
