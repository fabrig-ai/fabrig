//! A change's row keeps the facts of its goal: the goal, its milestone, its person, its title and its draft.
use super::super::{self as route, forge, tasks};
use jig_domain_contract::ops::{AncestorContext, GoalContext};
use jig_domain_contract::parts::ExecutorKind;

const GOAL: u64 = 40;
const MILESTONE: u64 = 41;
const PERSON: u64 = 7;
const DRAFT: &[u8] = b"temper/docs/design/draft/after-landing-repairs.md";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    if goal != Goal::Untracked {
        let (requester, above): (tasks::Party, Box<[AncestorContext]>) = match goal {
            Goal::OfMilestone => (tasks::Party::Task(MILESTONE), Box::new([milestone.clone()])),
            Goal::Direct | Goal::Untracked => (tasks::Party::Person(PERSON), Box::new([])),
        };
        let mut row = (*context).clone();
        row.task = GOAL;
        row.requester = requester;
        row.lineage = above;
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
    use skein_lib::bytes::concat;
    type Ids = (Option<u64>, Option<u64>, Option<u64>);
    type Row<'a> = (Goal, &'a [u8], Ids, Option<&'a [u8]>, Option<&'a [u8]>);
    // Leave room for a three-byte ellipsis within the 256-byte title and draft bounds.
    const FITTED_TITLE_CHARS: usize = 126; // Two bytes each.
    const FITTED_DRAFT_CHARS: usize = 84; // Three bytes each.
    const LONG_TITLE_CHARS: usize = 130;
    const LONG_DRAFT_CHARS: usize = 87;
    let title_prefix = concat(&["é".as_bytes(); FITTED_TITLE_CHARS]);
    let draft_prefix = concat(&["€".as_bytes(); FITTED_DRAFT_CHARS]);
    let fitted_title = concat(&[&title_prefix, "…".as_bytes()]);
    let fitted_draft = concat(&[&draft_prefix, "…".as_bytes()]);
    let long_title = concat(&["é".as_bytes(); LONG_TITLE_CHARS]);
    let long_draft = concat(&["€".as_bytes(); LONG_DRAFT_CHARS]);
    let tidy = concat(&[b"R2 Reds blamed\n\nDraft: ", DRAFT, b" \t\r\nDraft: ignored\nmore"]);
    let long = concat(&[&long_title, b"\nnot Draft: ignored\nDraft: ", &long_draft, b" \t\r\nDraft: ignored"]);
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
        (Goal::OfMilestone, &long, of_milestone, Some(&fitted_title), Some(&fitted_draft)),
    ];
    for (goal, words, ids, title, draft) in rows {
        let row = registered(goal, words);
        assert_eq!((row.goal, row.milestone, row.person), ids, "{goal:?}");
        assert_eq!(row.goal_title.as_deref(), title, "{goal:?}");
        assert_eq!(row.draft.as_deref(), draft, "{goal:?}");
    }
}
