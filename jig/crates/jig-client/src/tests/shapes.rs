use super::fixtures::*;
use crate::{contract::*, shapes::*};
use skein_lib::{List, Wall};
const CHAT_TASK: u64 = 41;
const CANCELLED: u64 = 43;
const MOVED: u64 = 47;
const DEADLINE: Wall = Wall::from_nanos(100);
fn words() -> Text {
    Text::new(b"Hello".as_slice().into(), 32).unwrap()
}
fn draft() -> GoalDraft {
    GoalDraft {
        cadence: None,
        words: words(),
        executor: Executor::Agent { charter: 1 },
        budget: 150,
        deadline: None,
        priority: Some(7),
        llm: None,
    }
}
#[test]
fn chat_fills_the_chat_template_into_one_as_allowed_task() {
    let me = me();
    let Ask::Create { project, tasks } = chat(&me, PROJECT, words()).unwrap() else { panic!("create") };
    assert_eq!(project, PROJECT);
    assert_eq!(tasks.len(), 1);
    let task = tasks.get(0).unwrap();
    assert_eq!(task.executor, Executor::Agent { charter: 1 });
    assert_eq!(
        task.spec,
        Specification {
            asks: false,
            words: words(),
            parameters: List::with_capacity(0),
            inputs: List::with_capacity(0)
        }
    );
    assert_eq!(task.contract, NewContract::Report { words: 32 });
    assert_eq!(task.budget, NewBudget::AsAllowed { cap: None });
    let mut expected = creating().within.authority.whole().unwrap();
    expected.spend = 0;
    expected.deadline = None;
    assert_eq!(task.authority, expected);
    assert_eq!(task.wake, None);
    assert_eq!(task.dependencies.len(), 0);
    assert_eq!(task.named.len(), 0);
    assert_eq!(task.tracked, None);
    assert_eq!(task.label, 1);
    assert_eq!(
        task.flags,
        TaskFlags { ended_by: EndedBy::Result, conversation: true, listed: false, retention: Retention::Kept }
    );
}
#[test]
fn chat_from_fills_a_named_conversation_template() {
    let mut me = me();
    let project = shape_project(&mut me);
    let base = project.templates.get(0).unwrap().clone();
    // The two offered templates plus the named conversation's.
    let mut templates = List::with_capacity(3);
    for template in &project.templates {
        templates.push(template.clone()).unwrap();
    }
    templates.push(Template { number: 3, executor: TemplateExecutor::Charter(3), ..base }).unwrap();
    project.templates = templates;
    // The fixture's charter and the named conversation's charter.
    let mut charters = List::with_capacity(2);
    for charter in &project.creating.as_ref().unwrap().within.charters {
        charters.push(*charter).unwrap();
    }
    charters.push(3).unwrap();
    project.creating.as_mut().unwrap().within.charters = charters;
    let ask = chat_from(&me, PROJECT, 3, words()).unwrap();
    let Ask::Create { project, .. } = &ask else { panic!("create") };
    assert_eq!(*project, PROJECT);
    let task = shape_task(ask);
    assert_eq!(task.executor, Executor::Agent { charter: 3 });
    assert!(task.flags.conversation);
    assert_eq!(task.spec.words, words());
}
#[test]
fn chat_from_template_1_is_chat() {
    let me = me();
    assert_eq!(chat_from(&me, PROJECT, CHAT, words()), chat(&me, PROJECT, words()));
}
#[test]
fn chat_from_refuses_a_template_that_is_no_conversation() {
    assert_eq!(chat_from(&me(), PROJECT, GOAL, words()), Err(NotOffered::Template));
}
#[test]
fn chat_from_refuses_a_template_not_offered() {
    assert_eq!(chat_from(&me(), PROJECT, 9, words()), Err(NotOffered::Template));
}
#[test]
fn close_chat_cancels_the_chat_last_with_its_template_s_grace() {
    let delegates = [Delegate { task: CANCELLED, fate: Fate::Cancel }, Delegate { task: MOVED, fate: Fate::Move }];
    let Ask::Compound { project, operations } = close_chat(&me(), PROJECT, CHAT_TASK, &delegates, words()).unwrap()
    else {
        panic!("compound")
    };
    assert_eq!(project, PROJECT);
    assert_eq!(
        operations.as_slice(),
        &[
            Operation::Cancel { project: PROJECT, task: CANCELLED, reason: words(), grace: None },
            Operation::Move { project: PROJECT, task: MOVED, reason: words() },
            Operation::Cancel { project: PROJECT, task: CHAT_TASK, reason: words(), grace: Some(SHAPE_GRACE) },
        ]
    );
}
#[test]
fn remove_project_gives_the_chat_template_s_grace() {
    assert_eq!(remove_project(&me(), PROJECT), Ok(Ask::RemoveProject { project: PROJECT, grace: Some(SHAPE_GRACE) }));
}
#[test]
fn remove_project_gives_no_grace_once_the_chat_template_is_gone() {
    let mut me = me();
    let templates = &mut shape_project(&mut me).templates;
    let goal = templates.get(1).unwrap().clone();
    templates.clear();
    templates.push(goal).unwrap();
    assert_eq!(remove_project(&me, PROJECT), Ok(Ask::RemoveProject { project: PROJECT, grace: None }));
}
#[test]
fn remove_project_of_a_project_not_in_me_is_not_offered() {
    let mut me = me();
    me.projects.clear();
    assert_eq!(remove_project(&me, PROJECT), Err(NotOffered::Project));
}
#[test]
fn fall_puts_a_draft_without_a_deadline_beyond_a_bound_that_has_one() {
    let mut creating = creating();
    creating.within.latest = Some(DEADLINE);
    let mut draft = draft();
    draft.budget = 10;
    assert_eq!(
        fall(&creating, &draft, NewDeadline::Named),
        Fall::Proposable(Recipient::Role { project: PROJECT, role: OWNER_ROLE })
    );
    creating.within.maximum_deadline = Some(DEADLINE);
    assert_eq!(fall(&creating, &draft, NewDeadline::Named), Fall::NotOffered(NotOffered::Ceiling));
}
#[test]
fn fall_gives_not_offered_for_an_executor_the_bounds_do_not_list() {
    let mut draft = draft();
    draft.executor = Executor::Agent { charter: 2 };
    assert_eq!(fall(&creating(), &draft, NewDeadline::Named), Fall::NotOffered(NotOffered::ChipExecutor));
}
#[test]
fn set_goal_proposes_to_the_holder_the_bounds_name() {
    let Judged::Propose { ask, to } = set_goal(&me(), PROJECT, draft(), words()) else { panic!("proposed") };
    assert_eq!(to, Recipient::Role { project: PROJECT, role: OWNER_ROLE });
    let Ask::Propose { project, action: ProposeAction::Batch { tasks }, reason } = ask else { panic!("batch") };
    assert_eq!((project, reason), (PROJECT, words()));
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks.get(0).unwrap().tracked, Some(7));
    assert_eq!(tasks.get(0).unwrap().authority.spend, 150);
}
#[test]
fn a_template_shapes_cannot_fill_is_not_offered() {
    let base = me().projects.get(0).unwrap().templates.get(0).unwrap().clone();
    let cases = [
        ("approval", Template { contract: facts_task().result_contract, ..base.clone() }),
        (
            "cut verdict",
            Template {
                contract: TaskContractDocument::Verdict { choices: List::with_capacity(0), cut: true },
                ..base.clone()
            },
        ),
        ("zero depth", Template { shallower: 0, ..base.clone() }),
        ("executor", Template { executor: TemplateExecutor::Chosen, ..base.clone() }),
        ("budget", Template { budget: TemplateBudget::Given, ..base.clone() }),
        ("deadline", Template { deadline: TemplateDeadline::Given, ..base }),
    ];
    for (name, template) in cases {
        let mut me = me();
        *shape_project(&mut me).templates.get_mut(0).unwrap() = template;
        assert_eq!(chat(&me, PROJECT, words()), Err(NotOffered::Template), "{name}");
    }
}
#[test]
fn a_template_span_is_kept_in_the_ask() {
    let mut me = me();
    shape_project(&mut me).templates.get_mut(0).unwrap().deadline = TemplateDeadline::Span(SHAPE_GRACE);
    let task = shape_task(chat(&me, PROJECT, words()).unwrap());
    assert_eq!(task.deadline, NewDeadline::Span(SHAPE_GRACE));
    assert_eq!(task.authority.deadline, None);
}
fn choice(model: &[u8], effort: Option<&[u8]>) -> LlmChoice {
    let mut subagents = List::with_capacity(1);
    subagents
        .push(ModelEffort { model: Text::new(b"quick".as_slice().into(), 32).unwrap(), effort: None, speed: None })
        .unwrap();
    LlmChoice {
        later: None,
        account: None,
        main: Some(ModelEffort {
            model: Text::new(model.into(), 32).unwrap(),
            effort: match effort {
                Some(effort) => Some(Text::new(effort.into(), 32).unwrap()),
                None => None,
            },
            speed: None,
        }),
        subagents: Some(subagents),
    }
}
#[test]
fn a_template_s_llm_choice_is_copied_into_the_create() {
    let mut me = me();
    shape_project(&mut me).defaults =
        List::from_boxed(Box::new([MeDefault { template: CHAT, choice: choice(b"preview", Some(b"low")) }]));
    shape_project(&mut me).templates.get_mut(0).unwrap().llm = Some(choice(b"careful", Some(b"high")));
    let task = shape_task(chat(&me, PROJECT, words()).unwrap());
    assert_eq!(task.llm, Some(choice(b"careful", Some(b"high"))));
    shape_project(&mut me).templates.get_mut(0).unwrap().llm = None;
    assert_eq!(shape_task(chat(&me, PROJECT, words()).unwrap()).llm, None);
}
#[test]
fn a_goal_draft_s_llm_choice_overrides_its_template_s() {
    let mut me = me();
    shape_project(&mut me).templates.get_mut(1).unwrap().llm = Some(choice(b"careful", Some(b"high")));
    let mut plain = draft();
    plain.budget = 10;
    let Judged::Create(ask) = set_goal(&me, PROJECT, plain, words()) else { panic!("created") };
    assert_eq!(shape_task(ask).llm, Some(choice(b"careful", Some(b"high"))));
    let mut naming = draft();
    naming.budget = 10;
    naming.llm = Some(choice(b"quick", None));
    let Judged::Create(ask) = set_goal(&me, PROJECT, naming, words()) else { panic!("created") };
    assert_eq!(shape_task(ask).llm, Some(choice(b"quick", None)));
}
#[test]
fn a_template_narrows_the_task_delegation() {
    let mut me = me();
    shape_project(&mut me).templates.get_mut(0).unwrap().shallower = SHAPE_NARROWING;
    let task = shape_task(chat(&me, PROJECT, words()).unwrap());
    assert_eq!(task.authority.delegation.depth, SHAPE_DEPTH - (SHAPE_NARROWING - 1));
}
#[test]
fn the_same_inputs_and_me_make_the_same_ask() {
    let mut me = me();
    shape_project(&mut me).templates.get_mut(0).unwrap().deadline = TemplateDeadline::Span(SHAPE_GRACE);
    assert_eq!(chat(&me, PROJECT, words()), chat(&me, PROJECT, words()));
}
#[test]
fn a_given_deadline_remains_a_wall() {
    let mut me = me();
    shape_project(&mut me).templates.get_mut(1).unwrap().deadline = TemplateDeadline::Given;
    let mut draft = draft();
    draft.budget = 10;
    draft.deadline = Some(DEADLINE);
    let Judged::Create(ask) = set_goal(&me, PROJECT, draft, words()) else { panic!("created") };
    let task = shape_task(ask);
    assert_eq!(task.deadline, NewDeadline::Named);
    assert_eq!(task.authority.deadline, Some(DEADLINE));
}
#[test]
fn a_goal_span_is_within_both_finite_deadline_bounds() {
    let me = span_goal_me();
    let mut draft = draft();
    draft.budget = 10;
    let Judged::Create(ask) = set_goal(&me, PROJECT, draft, words()) else { panic!("created") };
    let task = shape_task(ask);
    assert_eq!(task.deadline, NewDeadline::Span(SHAPE_GRACE));
    assert_eq!(task.authority.deadline, None);
}
#[test]
fn a_goal_span_keeps_the_other_creating_judgments() {
    let base = span_goal_me();
    let project = base.projects.get(0).unwrap();
    let creating = project.creating.as_ref().unwrap();
    let mut refused = creating.clone();
    refused.beyond = Beyond::Refused(Refusal::NotOffered);
    let mut cut = creating.clone();
    cut.within.authority.cut = true;
    let cases = [
        ("at budget", 100, 1, Some(creating.clone()), project.templates.clone(), Fall::Within),
        (
            "over budget",
            101,
            1,
            Some(creating.clone()),
            project.templates.clone(),
            Fall::Proposable(Recipient::Role { project: PROJECT, role: OWNER_ROLE }),
        ),
        (
            "at ceiling",
            500,
            1,
            Some(creating.clone()),
            project.templates.clone(),
            Fall::Proposable(Recipient::Role { project: PROJECT, role: OWNER_ROLE }),
        ),
        (
            "over ceiling",
            501,
            1,
            Some(creating.clone()),
            project.templates.clone(),
            Fall::NotOffered(NotOffered::Ceiling),
        ),
        (
            "executor",
            10,
            2,
            Some(creating.clone()),
            project.templates.clone(),
            Fall::NotOffered(NotOffered::ChipExecutor),
        ),
        ("refused", 101, 1, Some(refused), project.templates.clone(), Fall::Refused(Refusal::NotOffered)),
        ("cut authority", 10, 1, Some(cut), project.templates.clone(), Fall::NotOffered(NotOffered::Creating)),
        ("no creating", 10, 1, None, project.templates.clone(), Fall::NotOffered(NotOffered::Creating)),
        ("no template", 10, 1, Some(creating.clone()), List::with_capacity(0), Fall::NotOffered(NotOffered::Template)),
    ];
    for (name, budget, charter, creating, templates, expected) in cases {
        let mut me = base.clone();
        let project = shape_project(&mut me);
        project.creating = creating;
        project.templates = templates;
        let mut draft = draft();
        draft.budget = budget;
        draft.executor = Executor::Agent { charter };
        let judgment = match set_goal(&me, PROJECT, draft, words()) {
            Judged::Create(_) => Fall::Within,
            Judged::Propose { to, .. } => Fall::Proposable(to),
            Judged::Refused(why) => Fall::Refused(why),
            Judged::NotOffered(why) => Fall::NotOffered(why),
        };
        assert_eq!(judgment, expected, "{name}");
    }
}

#[test]
fn close_chat_without_an_offered_template_has_no_grace() {
    let mut me = me();
    shape_project(&mut me).templates = List::with_capacity(0);
    let Ask::Compound { operations, .. } = close_chat(&me, PROJECT, CHAT_TASK, &[], words()).unwrap() else {
        panic!("compound")
    };
    assert_eq!(
        operations.as_slice(),
        &[Operation::Cancel { project: PROJECT, task: CHAT_TASK, reason: words(), grace: None }]
    );
}
#[test]
fn close_chat_reads_the_edited_template_grace() {
    let mut me = me();
    let grace = skein_lib::Duration::from_nanos(1234);
    shape_project(&mut me).templates.get_mut(0).unwrap().grace = Some(grace);
    let Ask::Compound { operations, .. } = close_chat(&me, PROJECT, CHAT_TASK, &[], words()).unwrap() else {
        panic!("compound")
    };
    assert_eq!(
        operations.as_slice(),
        &[Operation::Cancel { project: PROJECT, task: CHAT_TASK, reason: words(), grace: Some(grace) }]
    );
}

#[test]
fn a_filled_template_carries_its_resources_as_symbols() {
    let resources =
        List::from_boxed(Box::new([Symbol { connector: 7, symbol: 3 }, Symbol { connector: 2, symbol: 11 }]));
    let mut me = me();
    let project = shape_project(&mut me);
    for index in 0..project.templates.len() {
        project.templates.get_mut(index).unwrap().resources = resources.clone();
    }
    let task = shape_task(chat(&me, PROJECT, words()).unwrap());
    assert_eq!(task.symbols, resources);
    let Judged::Propose { ask, .. } = set_goal(&me, PROJECT, draft(), words()) else { panic!("proposed") };
    let Ask::Propose { action: ProposeAction::Batch { tasks }, .. } = ask else { panic!("batch") };
    assert_eq!(tasks.get(0).unwrap().symbols, resources);
}

#[test]
fn set_goal_from_keeps_named_template_defaults_and_judges_its_executor() {
    let mut me = me();
    let project = shape_project(&mut me);
    let mut named = project.templates.get(1).unwrap().clone();
    named.number = 4;
    named.executor = TemplateExecutor::Charter(1);
    named.label = 9;
    named.resources = List::with_capacity(1);
    named.resources.push(Symbol { connector: 7, symbol: 1 }).unwrap();
    let mut templates = List::with_capacity(3);
    for template in &project.templates {
        templates.push(template.clone()).unwrap();
    }
    templates.push(named).unwrap();
    project.templates = templates;
    let Judged::Propose { ask: Ask::Propose { action: ProposeAction::Batch { tasks }, .. }, .. } =
        set_goal_from(&me, PROJECT, 4, draft(), words())
    else {
        panic!("proposed goal")
    };
    let task = tasks.get(0).unwrap();
    assert_eq!(task.label, 9);
    assert_eq!(task.symbols.as_slice(), &[Symbol { connector: 7, symbol: 1 }]);
    assert_eq!(task.executor, Executor::Agent { charter: 1 });
    let mut wrong = draft();
    wrong.executor = Executor::Agent { charter: 3 };
    let Judged::NotOffered(why) = set_goal_from(&me, PROJECT, 4, wrong, words()) else { panic!("executor refused") };
    assert_eq!(why, NotOffered::ChipExecutor);
    let Judged::NotOffered(why) = set_goal_from(&me, PROJECT, 9, draft(), words()) else { panic!("template refused") };
    assert_eq!(why, NotOffered::Template);
}

fn me_with_note_scopes() -> Me {
    let mut me = me();
    let authority = &mut shape_project(&mut me).creating.as_mut().unwrap().within.authority.authority;
    authority.notes = 15;
    authority.note_resources = List::from_boxed(Box::new([ResourceScope {
        connector: 7,
        pattern: Pattern { segments: List::with_capacity(0), last: PatternEnd::Open(b"docs".as_slice().into()) },
    }]));
    me
}

#[test]
fn a_goal_keeps_its_note_scopes() {
    let me = me_with_note_scopes();
    let Judged::Propose { ask: Ask::Propose { action: ProposeAction::Batch { tasks }, .. }, .. } =
        set_goal(&me, PROJECT, draft(), words())
    else {
        panic!("proposed goal")
    };
    let authority = &tasks.get(0).unwrap().authority;
    let offered = &me.projects.get(0).unwrap().creating.as_ref().unwrap().within.authority.authority;
    assert_eq!(authority.notes, offered.notes);
    assert_eq!(authority.note_resources, offered.note_resources);
}

#[test]
fn a_chat_keeps_its_note_scopes() {
    let me = me_with_note_scopes();
    let task = shape_task(chat(&me, PROJECT, words()).unwrap());
    let offered = &me.projects.get(0).unwrap().creating.as_ref().unwrap().within.authority.authority;
    assert_eq!(task.authority.notes, offered.notes);
    assert_eq!(task.authority.note_resources, offered.note_resources);
}

#[test]
fn set_agreed_goal_from_asks() {
    for budget in [creating().within.budget, draft().budget] {
        let draft = GoalDraft { budget, ..draft() };
        let judged = set_agreed_goal_from(&me(), PROJECT, GOAL, draft, words());
        let task = match judged {
            Judged::Create(Ask::Create { tasks, .. })
            | Judged::Propose { ask: Ask::Propose { action: ProposeAction::Batch { tasks }, .. }, .. } => {
                tasks.get(0).unwrap().clone()
            }
            other @ (Judged::Create(_) | Judged::Propose { .. } | Judged::Refused(_) | Judged::NotOffered(_)) => {
                panic!("offered agreed goal: {other:?}")
            }
        };
        assert!(task.spec.asks, "budget={budget}");
        assert_eq!(task.spec.words, words());
    }
}

#[test]
fn resolved_defaults_belong_to_the_project_and_template() {
    let mut me = me();
    assert_eq!(resolved_default(&me, PROJECT, CHAT), None);
    shape_project(&mut me).defaults = List::from_boxed(Box::new([
        MeDefault { template: GOAL, choice: choice(b"goal", None) },
        MeDefault { template: CHAT, choice: choice(b"chat", Some(b"high")) },
    ]));
    let mut other = shape_project(&mut me).clone();
    other.project = PROJECT + 1;
    other.defaults.get_mut(1).unwrap().choice = choice(b"other", None);
    let first = shape_project(&mut me).clone();
    me.projects = List::from_boxed(Box::new([other, first]));
    assert_eq!(resolved_default(&me, PROJECT, CHAT), Some(&choice(b"chat", Some(b"high"))));
    assert_eq!(resolved_default(&me, PROJECT, GOAL), Some(&choice(b"goal", None)));
    assert_eq!(resolved_default(&me, PROJECT + 1, CHAT), Some(&choice(b"other", None)));
    assert_eq!(resolved_default(&me, PROJECT + 2, CHAT), None);
    assert_eq!(resolved_default(&me, PROJECT, 99), None);
}

#[test]
fn a_filled_template_carries_its_closer() {
    for ended_by in [EndedBy::Closer(Closer { connector: 1, code: 6 }), EndedBy::Standing] {
        let mut me = me();
        let project = shape_project(&mut me);
        let mut template = project.templates.get(1).unwrap().clone();
        template.executor = TemplateExecutor::Charter(1);
        template.flags.conversation = false;
        template.tracked = None;
        template.flags.ended_by = ended_by;
        let expected = template.flags;
        let number = template.number;
        *project.templates.get_mut(1).unwrap() = template;
        let Judged::Propose { ask, .. } = set_goal_from(&me, PROJECT, number, draft(), words()) else {
            panic!("proposed")
        };
        let Ask::Propose { action: ProposeAction::Batch { tasks }, .. } = ask else { panic!("batch") };
        assert_eq!(tasks.get(0).unwrap().flags, expected);
        assert_eq!(tasks.get(0).unwrap().tracked, None);
    }
}

#[test]
fn a_goal_takes_its_cadence_from_draft_then_template() {
    const WEEKLY: Cadence = Cadence {
        anchor: Wall::from_nanos(1_796_623_200_000_000_000),
        period: skein_lib::Duration::from_secs(604_800),
    };
    const DAILY: Cadence =
        Cadence { anchor: Wall::from_nanos(1_796_634_000_000_000_000), period: skein_lib::Duration::from_secs(86_400) };
    let mut me = me();
    for (template, creator, expected) in
        [(Some(WEEKLY), None, Some(WEEKLY)), (Some(WEEKLY), Some(DAILY), Some(DAILY)), (None, None, None)]
    {
        let goal = shape_project(&mut me).templates.get_mut(1).unwrap();
        goal.flags.ended_by = EndedBy::Standing;
        goal.tracked = None;
        goal.cadence = template;
        let draft = GoalDraft { cadence: creator, ..draft() };
        assert_eq!(fill_goal_from(&me, PROJECT, GOAL, &draft).unwrap().cadence, expected);
    }
}
