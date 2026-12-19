//! A goal in a project's own way starts a goal of the recipe its way names, which holds its branch below the
//! goal's own; its way lets it start that recipe once, and an advisor it asks for is a plain task of the work.
//! A port of `use_tools.rs`'s `a_way_goal_uses_its_edge_and_an_advisor_is_a_leaf`.
//!
//! The port drops the task rows the world compares (the executor, contract, flags and label the recipe
//! gives, which the ways crate's `a_task_made_from_a_recipe_takes_its_template_and_the_callers_words` keeps),
//! the words the recipe's leaf refuses a change in (`a_tool_starts_the_recipe_its_task_names_or_its_only_one_and_otherwise_lists_what_it_may`)
//! and the advisor's authority (`an_advisor_keeps_the_forge_reads_of_its_requester_and_cannot_delegate_write_or_note`).
//! It keeps what a person or a run sees: the made task's recipe and charter on its page, its branch in the forge,
//! the refusal naming the edge that is spent, and the advisor with no recipe.
use temper_engine_kit::{Act, Ask, CallAnswer, D, Way, Who, deploy};

const NEST: &str = r#"
headline = "Nested goals"
start = "outer"
[tasks.outer]
executor = { agent = "goal" }
tracked = true
holds = ["branch"]
delegates = { inner = { at_most = 1 } }
[tasks.inner]
executor = { agent = "careful" }
tracked = true
holds = ["branch"]
into = "parent"
"#;

#[test]
fn a_goal_in_a_way_starts_the_recipes_its_way_names() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", b"offer = ['nest']\ndefault = 'nest'\n"),
        (b".temper/ways/nest.toml", NEST.as_bytes()),
        (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nPlan and delegate.\n"),
        (b".temper/charters/careful.md", b"+++\nsettings = 'goal'\n+++\nRead the brief, then name the risk.\n"),
    ]);
    let outer = d.work(&Way::project("nest"), Ask::words("Improve the examples"));
    d.next(Who::Task(outer), Act::Wait);
    d.next(Who::Charter("careful"), Act::Wait);
    d.run_until_quiet();
    let child = started(&mut d.call_from(outer, D::starts_goal("Read the first example", Some("inner"), false)));
    let page = d.task(child);
    assert_eq!(page.recipe.as_deref(), Some(b"inner".as_slice()), "it is the recipe the call named");
    assert_eq!(page.agent.as_deref(), Some(b"careful".as_slice()), "it acts as the recipe's charter");
    let branch = d.branch_of(child).expect("the recipe holds a branch");
    assert_eq!(branch.as_ref(), format!("temper/{outer}/g{child}").as_bytes(), "below the goal that asked");
    assert!(d.file(&branch, b".temper/ways.toml").is_some(), "the branch is in the forge");

    let spent = d.call_from(outer, D::starts_goal("Read the second example", None, false));
    let CallAnswer::DelegationRefused(problem) = spent else { panic!("the recipe's one start is spent: {spent:?}") };
    let words = String::from_utf8_lossy(problem.recipe.as_deref().expect("the edge that is spent is named"));
    assert!(words.contains("inner") && words.contains("at_most"), "{words}");
    assert_eq!(d.children(outer), [child], "the refused call made no task");

    let advisor = started(&mut d.call_from(outer, D::starts_goal("Check the risk", None, true)));
    assert_eq!(d.task(advisor).recipe, None, "an advisor is no recipe's task");
    d.close();
}

fn started(answer: &mut CallAnswer) -> u64 {
    let CallAnswer::Delegated(made) = answer else { panic!("a task was made: {answer:?}") };
    let [member] = made.as_ref() else { panic!("one task: {made:?}") };
    member.task
}
