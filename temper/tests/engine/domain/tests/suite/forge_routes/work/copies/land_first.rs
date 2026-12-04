//! The checked offer pins the landing exit as well as the work that follows it.
use super::{delegate::chat, multiple::deliver_exit, *};
use temper_protocol_temper_dir::{read_change, write_change};

const GOAL_WAY: &[u8] = b"goal";
const GOAL_PATH: &[u8] = b".temper/ways/goal.toml";
const LAND: &[u8] = b"land";
const WORK_PROMPT: &[u8] = b"It lands nothing by itself.";
const FIRST_PROMPT: &[u8] = b"First this lands at once; then the work starts. It lands nothing by itself.";

fn land_first_world() -> World {
    let goal = [b"takes = ['diff', 'words']\n".as_slice(), GOAL].concat();
    method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['land', 'goal']\n"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (EXIT_FILE, LAND_AT_ONCE),
            (GOAL_PATH, &goal),
        ],
    )
}

#[test]
fn a_goal_offer_pins_the_projects_landing_exit_past_the_base() {
    let mut world = land_first_world();
    let (task, first) = chat(&mut world);
    let head = deliver_exit(&mut world, &first, GOAL_WAY, b"Checked edit");
    let goal = copy(&world, task).offer(1).unwrap().clone();
    assert_ne!(goal.commit, goal.base);
    assert!(goal.recipe_digest.is_some());
    assert_eq!(goal.prompt.as_ref(), FIRST_PROMPT);

    let next = say(&mut world, task, 182);
    deliver_as(&mut world, &next, head, offer_facts(wire::FinishHook::Same, Some(LAND), None));
    let land = copy(&world, task).offer(2).unwrap();
    let landing = goal.landing.as_ref().expect("landing pinned when the offer settled");
    assert_eq!(landing.way.as_ref(), LAND);
    assert_eq!(land.landing, None, "a landing exit never has a preliminary landing");
    assert_eq!(landing.recipe, land.recipe);
    assert_eq!(landing.spend, Some(105));
    assert_eq!(landing.spend, land.spend);
    world.close();
}

#[test]
fn a_goal_offer_at_the_copy_base_has_no_preliminary_landing() {
    let mut world = land_first_world();
    let (task, run) = chat(&mut world);
    let base = raw_commit(copy(&world, task).base);
    deliver_as(&mut world, &run, base, offer_facts(wire::FinishHook::Same, Some(GOAL_WAY), None));
    let offer = copy(&world, task).offer(1).unwrap();
    assert_eq!(offer.commit, offer.base);
    assert_eq!(offer.landing, None);
    assert_eq!(offer.prompt.as_ref(), WORK_PROMPT);
    world.close();
}

#[test]
fn a_changed_preliminary_landing_reoffers_the_same_goal_commit() {
    let mut world = land_first_world();
    let (task, run) = chat(&mut world);
    let head = deliver_exit(&mut world, &run, GOAL_WAY, b"Checked edit");
    let old = copy(&world, task).offer(1).unwrap().clone();
    let revised = std::str::from_utf8(LAND_AT_ONCE).unwrap().replace("ci = false", "ci = true");
    let revision = observe_revision(&mut world, &[(EXIT_FILE, revised.as_bytes())]);
    assert!(revision > old.revision);
    assert_eq!(
        application(&mut world, 182, 182, Application::AcceptOffer(accept_request(task, 1))),
        ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused {
            task,
            offer: 1,
            reason: forge_top::LandRefusal::RecipeChanged {
                way: LAND.into(),
                offered_revision: old.revision,
                current_revision: revision,
                again: Some(2),
            },
        }),
    );
    let again = copy(&world, task).offer(2).unwrap();
    assert_eq!(again.way.as_deref(), Some(GOAL_WAY));
    assert_eq!((again.commit, again.base, again.recipe_digest), (old.commit, old.base, old.recipe_digest));
    assert_eq!(again.revision, revision);
    assert_eq!(again.prompt.as_ref(), b"First this lands after CI; then the work starts. It lands nothing by itself.");
    let old_landing = old.landing.unwrap();
    let mut changed = read_change(&old_landing.recipe).unwrap();
    changed.landing.ci = true;
    assert_eq!(again.landing, Some(forge_top::OfferLanding { recipe: write_change(&changed), ..old_landing }));
    assert_eq!(world.fake.branch(REPO_PATH, &run.workspace.repositories[0].copy.as_ref().unwrap().offer), Some(head));
    assert!(copy(&world, task).change.is_none());
    world.close();
}
