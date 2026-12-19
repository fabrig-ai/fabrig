//! A goal started agreed asks its requester its plan before it changes anything: it waits for the answer, lands
//! its change in main on a go-ahead, and on a refusal reports and changes nothing.
//!
//! A port of `b2_tree`'s `a_goals_early_finish_parks_until_the_answer_then_lands`, `an_agreed_goal_changes_once_answered`
//! and `a_declined_agreed_goal_reports_and_changes_nothing`. The port reads the goal's page and main; the early
//! finish that is parked and the question the finish leaves open are the step tests of `jig-tasks`
//! (`a_task_owing_a_question_parks_on_finish_and_wakes_with_a_notice`, `once_asked_the_owing_task_is_kept_by_its_question`).
use temper_engine_kit::{Act, Ask, COORDINATE, Who, deploy};

#[test]
fn an_agreed_goal_asks_its_plan_and_changes_only_on_a_go_ahead() {
    for (answer, lands) in [("Go ahead", true), ("No; leave it alone", false)] {
        let mut d = deploy();
        d.add_coordinate_way();
        let chat = d.work(&COORDINATE, Ask::words("Add a file to widget, and tell me the plan first"));
        let start = d.agreed_goal_call("Add csv.md to widget. Tell me the plan and wait for my go-ahead.");
        d.next(Who::Task(chat), Act::Call(vec![start]));
        d.next(Who::Charter("goal"), Act::Ask("Plan: add csv.md. Should I go ahead?"));
        d.run_until("the goal asks its plan", |d| !d.asked().is_empty());
        let asked = d.asked()[0];
        let goal = asked.asker;
        assert_eq!(d.children(chat), [goal], "the chat started the goal");
        assert_eq!(asked.to, chat, "the goal asks the chat that started it");
        assert!(!d.task(goal).done, "the goal waits for its answer");
        assert_eq!(d.file(b"main", b"csv.md"), None, "nothing is changed before the answer");
        if lands {
            d.goals_make(goal, &[("csv.md", "a,b")]);
        }
        let reply = d.answer_call(goal, asked.question, answer);
        d.next(Who::Task(chat), Act::Call(vec![reply]));
        d.run_until_quiet();
        let told = d.told(Who::Task(goal));
        assert!(told.iter().any(|words| words.as_ref() == answer.as_bytes()), "the goal was not told {answer:?}");
        let page = d.task(goal);
        assert!(page.done, "the goal ended done: {:?}", page.result);
        let landed = d.file(b"main", b"csv.md");
        if lands {
            assert_eq!(landed.as_deref(), Some(b"a,b".as_slice()), "its change is in main");
        } else {
            assert_eq!(landed, None, "a refused plan changes nothing");
        }
        d.close();
    }
}
