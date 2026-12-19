//! A change's row keeps the facts of its goal: the goal, its milestone, its person, its title and its draft.
use super::super::{self as route, forge, tasks};
use jig_domain_contract::ops::{AncestorContext, GoalContext};
use jig_domain_contract::parts::ExecutorKind;

const GOAL: u64 = 40;
const MILESTONE: u64 = 41;
const PERSON: u64 = 7;
const DRAFT: &[u8] = b"temper/docs/design/draft/after-landing-repairs.md";

#[derive(Clone, Copy, Debug)]
enum Goal {
    /// A goal its person asks of a milestone.
    OfMilestone,
    /// A goal its person asks directly.
    Direct,
    /// A change whose recipe tracks no goal.
    Untracked,
}

fn registered(goal: Goal, words: &[u8]) -> forge::ChangeRow {
    let (mut domain, env, mut context) = super::change_start_fixture();
    let ancestor = |task, requester, executor| AncestorContext {
        task,
        requester,
        executor,
        contract: context.contract.clone(),
        work: None,
        flags: context.flags,
    };
    let gathering =
        tasks::Executor::Procedure { connector: jig_domain_core::RECURRING, code: jig_domain_core::GATHERING };
    let milestone = ancestor(MILESTONE, tasks::Party::Person(PERSON), gathering);
    if !matches!(goal, Goal::Untracked) {
        let (requester, above) = match goal {
            Goal::OfMilestone => (tasks::Party::Task(MILESTONE), vec![milestone.clone()]),
            Goal::Direct | Goal::Untracked => (tasks::Party::Person(PERSON), Vec::new()),
        };
        let mut row = (*context).clone();
        row.task = GOAL;
        row.requester = requester;
        row.lineage = above.into();
        row.spec.words = words.into();
        row.goal = None;
        let agent = ancestor(GOAL, requester, tasks::Executor::Agent { charter: 1 });
        domain.forge.keep_procedure_context(Box::new(row.clone()));
        context.requester = tasks::Party::Task(GOAL);
        context.lineage = match goal {
            Goal::OfMilestone => [agent, milestone].into(),
            Goal::Direct | Goal::Untracked => [agent].into(),
        };
        context.goal = Some(GoalContext {
            task: GOAL,
            words: words.into(),
            executor: ExecutorKind::Agent,
            ended_by: tasks::EndedBy::Requester,
            phase: tasks::Phase::Waiting,
            parked_result: None,
            closer: None,
            tasks_left: 5,
            ended_delegates: tasks::Endings { done: 0, failed: 0, cancelled: 0 },
        });
    }
    assert!(route::start_change(&mut domain, &env, &context), "{goal:?} registers");
    domain.forge.change(context.task).expect("registered change").clone()
}

#[test]
fn a_changes_row_keeps_its_goals_person_title_and_draft() {
    let long_title = "é".repeat(130);
    let long_draft = "€".repeat(87);
    let fitted_title = format!("{}…", "é".repeat(126));
    let fitted_draft = format!("{}…", "€".repeat(84));
    let tidy = [b"R2 Reds blamed\n\nDraft: ".as_slice(), DRAFT, b" \t\r\nDraft: ignored\nmore"].concat();
    let long = format!("{long_title}\nnot Draft: ignored\nDraft: {long_draft} \t\r\nDraft: ignored");
    type Ids = (Option<u64>, Option<u64>, Option<u64>);
    type Row<'a> = (Goal, &'a [u8], Ids, Option<&'a [u8]>, Option<&'a [u8]>);
    let of_milestone: Ids = (Some(GOAL), Some(MILESTONE), Some(PERSON));
    let rows: [Row<'_>; 4] = [
        // The first line titles the goal and the first draft line names its draft, trimmed.
        (Goal::OfMilestone, &tidy, of_milestone, Some(b"R2 Reds blamed"), Some(DRAFT)),
        // A goal its person asks directly has no milestone and no draft.
        (
            Goal::Direct,
            b"Make a small fix on my branch",
            (Some(GOAL), None, Some(PERSON)),
            Some(b"Make a small fix on my branch"),
            None,
        ),
        // A recipe that tracks no goal leaves its change none of the facts.
        (Goal::Untracked, b"unused", (None, None, None), None, None),
        // Title and draft fit at a character boundary, ending in an ellipsis.
        (
            Goal::OfMilestone,
            long.as_bytes(),
            of_milestone,
            Some(fitted_title.as_bytes()),
            Some(fitted_draft.as_bytes()),
        ),
    ];
    for (goal, words, ids, title, draft) in rows {
        let row = registered(goal, words);
        assert_eq!((row.goal, row.milestone, row.person), ids, "{goal:?}");
        assert_eq!(row.goal_title.as_deref(), title, "{goal:?}");
        assert_eq!(row.draft.as_deref(), draft, "{goal:?}");
    }
}
