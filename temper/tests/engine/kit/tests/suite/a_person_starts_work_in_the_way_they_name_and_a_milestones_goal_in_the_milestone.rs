//! A person starts work in a way the home offers by naming it, and each way makes its own first task: a change,
//! an agent's goal under the project's charter, a gathering milestone. A goal started into the milestone takes the
//! way the milestone gathers and is the milestone's delegate.
//! The carrier of the world's `work_starts_take_the_named_recipe_the_default_or_the_first_non_landing_way` as to
//! the person; the choice of the way (named, default, first non-landing) is the ways crate's
//! (`a_start_takes_the_named_way_the_default_or_the_first_non_landing_one`), and the refusal of a move by a
//! person who did not ask for the work is the engine route's (`only_a_works_requester_moves_its_root_task_and_only_while_it_has_a_way`).
use temper_engine_kit::{Ask, Way, deploy};

const OFFER: &[u8] = b"offer = ['talk', 'give', 'grind', 'deliver', 'gather']\ndefault = 'deliver'\n";
const CHARTER: &[u8] = b"+++\nsettings = 'implementer'\n+++\nRead the brief, then name the risk.\n";
const TALK: &[u8] = b"headline = 'Talk it through'
line = 'Ask about the code.'
start = 'talk'
[tasks.talk]
executor = { agent = 'careful' }
conversation = true
";
const GIVE: &[u8] = b"headline = 'Give it'
start = 'change'
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
[tasks.build]
executor = { agent = 'careful' }
contract = 'change'
";
const GOAL: &[u8] = b"headline = 'Get it done'
start = 'goal'
[tasks.goal]
executor = { agent = 'careful' }
tracked = true
";
const GATHER: &[u8] = b"headline = 'Bring the pieces together'
start = 'milestone'
[tasks.milestone]
executor = 'gathering'
gathers = 'goal'
[tasks.goal]
executor = { agent = 'careful' }
tracked = true
";

#[test]
fn a_person_starts_work_in_the_way_they_name_and_a_milestones_goal_in_the_milestone() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", OFFER),
        (b".temper/charters/careful.md", CHARTER),
        (b".temper/ways/talk.toml", TALK),
        (b".temper/ways/give.toml", GIVE),
        (b".temper/ways/grind.toml", GOAL),
        (b".temper/ways/deliver.toml", GOAL),
        (b".temper/ways/gather.toml", GATHER),
    ]);
    let offered: Vec<Box<[u8]>> = d.ways().offered.into_iter().map(|way| way.name).collect();
    let expected: [&[u8]; 5] = [b"talk", b"give", b"grind", b"deliver", b"gather"];
    assert_eq!(offered, expected.map(Box::<[u8]>::from));

    let mut milestone = 0;
    for (way, recipe, agent) in
        [("give", "change", None), ("grind", "goal", Some("careful")), ("gather", "milestone", None)]
    {
        let ask = Ask::words("Start it");
        let task = d.work(&Way::project(way), if way == "gather" { ask.budget(400) } else { ask });
        let view = d.task(task);
        assert_eq!(view.recipe.as_deref(), Some(recipe.as_bytes()), "{way} makes its {recipe}");
        assert_eq!(view.agent.as_deref(), agent.map(str::as_bytes), "{way}'s agent");
        if way == "gather" {
            milestone = task;
        }
    }
    let goal = d.work(&Way::project("gather"), Ask::words("One piece").into(milestone));
    assert_eq!(d.task(goal).recipe.as_deref(), Some(b"goal".as_slice()), "the milestone gathers goals");
    assert!(d.children(milestone).contains(&goal), "the goal is the milestone's delegate");
}
