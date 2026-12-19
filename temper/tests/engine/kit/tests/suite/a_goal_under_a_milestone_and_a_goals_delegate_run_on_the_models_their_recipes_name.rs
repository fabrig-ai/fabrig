//! The goal a milestone gathers and the delegate a goal makes later take the model their recipes name, not the
//! charter's default: the document of the next run names it.
//! The carrier of the world's `later_goals_take_models_from_their_delegates_and_gathers_records` as to the engine;
//! the choice of effort and speed, and what a start drops, are the ways crate's (`recipe_choice.rs`).
use temper_engine_kit::{Act, Ask, D, Way, Who, deploy};

const OFFER: &[u8] = b"offer = ['delegate', 'gather']\n";
const CHARTER: &[u8] = b"+++\nsettings = 'implementer'\n+++\nRead the brief, then name the risk.\n";
const DELEGATE: &[u8] = b"headline = 'Start with a delegate'
start = 'goal'
[tasks.goal]
executor = { agent = 'careful' }
tracked = true
delegates = { child = {} }
[tasks.child]
executor = { agent = 'careful', model = 'second-sol', effort = 'low' }
";
const GATHER: &[u8] = b"headline = 'Bring the pieces together'
start = 'milestone'
[tasks.milestone]
executor = 'gathering'
gathers = 'goal'
[tasks.goal]
executor = { agent = 'careful', model = 'second-sol', effort = 'medium' }
tracked = true
";

#[test]
fn a_goal_under_a_milestone_and_a_goals_delegate_run_on_the_models_their_recipes_name() {
    let mut d = deploy();
    d.add_model("second-sol");
    d.add_way(&[
        (b".temper/ways.toml", OFFER),
        (b".temper/charters/careful.md", CHARTER),
        (b".temper/ways/delegate.toml", DELEGATE),
        (b".temper/ways/gather.toml", GATHER),
    ]);
    let milestone = d.work(&Way::project("gather"), Ask::words("Bring it together").budget(200));
    let goal = d.work(&Way::project("gather"), Ask::words("One piece").into(milestone));
    d.next(Who::Task(goal), Act::Wait);
    d.run_until_quiet();
    assert_eq!(d.next_run_model(goal).as_ref(), b"second-sol", "the gathered goal takes its recipe's model");

    let parent = d.work(&Way::project("delegate"), Ask::words("Delegate it").budget(600));
    d.next(Who::Task(parent), Act::Call(vec![D::starts_goal("Inspect before work", Some("child"), false)]));
    d.next(Who::Charter("careful"), Act::Wait);
    d.run_until_quiet();
    let [child] = d.children(parent)[..] else { panic!("one delegate: {:?}", d.called()) };
    assert_eq!(d.task(child).recipe.as_deref(), Some(b"child".as_slice()));
    assert_eq!(d.next_run_model(child).as_ref(), b"second-sol", "the delegate takes its recipe's model");
    assert_ne!(d.next_run_model(parent).as_ref(), b"second-sol", "the goal itself keeps the charter's default");
}
