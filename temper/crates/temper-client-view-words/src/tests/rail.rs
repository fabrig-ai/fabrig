//! The settings rail's scene uses the engine's supplied way, not the work path layout.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "scene assertions use ordinary Rust"
)]

use super::fixtures as f;
use crate::{look, paths, rail, words::Words};
use skein_lib::List;
use skein_ui::{
    Style,
    scene::{Anchor, Mark, Point, Scene},
};
use temper_client_protocol_wire::v1::{Actor, BranchPath, Card, Gathered, Opens, PathStep, Stop};

fn stop(actor: Actor, step: PathStep, words: &[u8]) -> Stop {
    Stop {
        actor,
        step,
        words: words.into(),
        needed: false,
        over: Box::default(),
        opens: Opens::Nothing,
        card: Card { name: Box::default(), who: Box::default(), line: None, facts: List::with_capacity(0) },
    }
}

fn path(stops: Vec<Stop>) -> BranchPath {
    BranchPath {
        branch: b"release/next".as_slice().into(),
        repository: None,
        stops: List::from_boxed(stops.into_boxed_slice()),
        gathered: None,
    }
}

fn styled(scene: &Scene, style: Style) -> Vec<u32> {
    (0..u32::try_from(scene.marks().len()).expect("scene size fits u32"))
        .filter(|i| scene.styles(*i).contains(&style))
        .collect()
}

fn marks(scene: &Scene, style: Style) -> Vec<Mark> {
    styled(scene, style).into_iter().map(|i| scene.marks()[usize::try_from(i).expect("index")]).collect()
}

fn paint(scene: &mut Scene, path: &BranchPath, all: &[&BranchPath], words: &Words) {
    let data = rail::data(path, all, words).expect("a bounded rail");
    scene.clear();
    assert!(paths::draw_any(rail::KIND, &data, 493, 7, scene));
    assert!(!scene.refused());
}

#[test]
fn settings_rail_places_roles_repairs_and_the_custom_landing_in_a_fixed_scene() {
    let mut repair = stop(Actor::Agent, PathStep::Repair, b"repair");
    repair.over = b"tests, review".as_slice().into();
    repair.needed = true;
    let path = path(vec![
        stop(Actor::Person, PathStep::Draft, b"draft"),
        stop(Actor::Agent, PathStep::ProduceMany, b"build"),
        stop(Actor::Code, PathStep::Check, b"CI"),
        repair,
        stop(Actor::Bar, PathStep::Branch, b"goal branch"),
        stop(Actor::Code, PathStep::Merge, b"merge"),
        stop(Actor::Bar, PathStep::Branch, b"release/next"),
    ]);
    let w = f::browser_words();
    let limits = crate::Limits::of(&f::domain_limits(), &w).expect("view limits").tree;
    let mut scene = Scene::new(&limits);
    paint(&mut scene, &path, &[], &w);
    assert_eq!((scene.width(), scene.height()), (Some(720), Some(186)));
    assert_eq!(
        marks(&scene, look::WAY_RAIL_AXIS),
        [Mark::Line { from: Point { x: 0, y: 102 }, to: Point { x: 641, y: 102 } }]
    );
    assert_eq!(marks(&scene, look::WAY_RAIL_PERSON), [Mark::Circle { centre: Point { x: 12, y: 54 }, radius: 8 }]);
    assert_eq!(
        marks(&scene, look::WAY_RAIL_CODE),
        [
            Mark::Rectangle { corner: Point { x: 245, y: 144 }, size: Point { x: 12, y: 12 }, radius: 2 },
            Mark::Rectangle { corner: Point { x: 604, y: 144 }, size: Point { x: 12, y: 12 }, radius: 2 },
        ]
    );
    let stars = styled(&scene, look::WAY_RAIL_MODEL);
    assert_eq!(stars.len(), 4, "three build stars and one repair star");
    assert_eq!(styled(&scene, look::WAY_RAIL_NEEDED), [stars[3]]);
    assert_eq!(&scene.data(stars[3])[..5], &[b'M', 114, 1, 43, 0], "the 22px star's upper tip is at (370, 43)");
    assert_eq!(
        marks(&scene, look::WAY_RAIL_FINAL),
        [Mark::Rectangle { corner: Point { x: 713, y: 126 }, size: Point { x: 3, y: 32 }, radius: 1 }]
    );
    assert!(has_label(&scene, b"release/next", Point { x: 714, y: 121 }, Anchor::End));
    assert!(has_label(&scene, b"goal branch", Point { x: 490, y: 174 }, Anchor::Middle));
    assert_eq!(styled(&scene, look::WAY_RAIL_HIT).len(), 5, "bars are not controls");
    assert!((0..u32::try_from(scene.marks().len()).expect("scene size")).all(|i| scene.mark_act(i).is_none()));
    let road = styled(&scene, look::WAY_RAIL_ROAD);
    assert_eq!(road.len(), 6);
    assert!(scene.mark_fade(road[0]).is_some(), "a rise has the authority fade");
    assert!(scene.mark_fade(road[5]).is_none(), "mechanics run level");
}

fn has_label(scene: &Scene, text: &[u8], at: Point, anchor: Anchor) -> bool {
    styled(scene, look::WAY_RAIL_WORDS).into_iter().any(|i| {
        scene.data(i) == text && scene.marks()[usize::try_from(i).expect("index")] == Mark::Text { at, anchor }
    })
}

fn margin(scene: &Scene, judgement: u16, mechanics: bool) {
    assert!(has_label(scene, b"judgement", Point { x: 714, y: judgement }, Anchor::End));
    assert!(has_label(scene, b"authority", Point { x: 714, y: 105 }, Anchor::End));
    if mechanics {
        assert!(has_label(scene, b"mechanics", Point { x: 714, y: 174 }, Anchor::End));
    } else {
        assert!(styled(scene, look::WAY_RAIL_WORDS).into_iter().all(|i| scene.data(i) != b"mechanics"));
    }
}

fn short_way() -> BranchPath {
    path(vec![stop(Actor::Person, PathStep::Ask, b"you ask"), stop(Actor::Bar, PathStep::Branch, b"main")])
}

// A held goal with build as the producer, a base using the turn with a
// configured gate, and a tier following the base's landings.
fn offered_goal() -> BranchPath {
    use {
        Actor::{Agent, Bar, Code, Person},
        PathStep::{Ask, Branch, CatchUp, Merge, Plan, Prepare, ProduceMany, Prove, Repair, Resolve, Turn, Verify},
    };
    let mut stops = vec![
        stop(Person, Ask, b"you talk"),
        stop(Agent, Plan, b"plan"),
        stop(Agent, ProduceMany, "build ×n".as_bytes()),
        stop(Code, Merge, b"merge"),
        stop(Code, CatchUp, b"catch up"),
        stop(Bar, Branch, b"goal branch"),
        stop(Code, Prepare, b"prepare"),
        stop(Agent, Resolve, b"resolve"),
        stop(Code, Prove, b"prove"),
        stop(Agent, Repair, b"repair"),
        stop(Code, Turn, b"turn"),
        stop(Code, Verify, b"verify"),
        stop(Bar, Branch, b"main"),
    ];
    stops[3].over = b"into goal".as_slice().into();
    stops[4].needed = true;
    stops[7].needed = true;
    stops[9].needed = true;
    stops[9].over = b"tests".as_slice().into();
    path(stops)
}

#[test]
fn settings_rail_places_crowded_goal_words_on_alternate_rows_with_a_shared_height() {
    let short = short_way();
    let goal = offered_goal();
    let w = f::browser_words();
    let limits = crate::Limits::of(&f::domain_limits(), &w).expect("view limits").tree;
    let mut scene = Scene::new(&limits);
    paint(&mut scene, &short, &[], &w);
    assert_eq!((scene.width(), scene.height()), (Some(720), Some(186)));
    paint(&mut scene, &short, &[&goal], &w);
    assert_eq!((scene.width(), scene.height()), (Some(720), Some(196)));
    margin(&scene, 35, true);

    paint(&mut scene, &goal, &[&short], &w);
    assert_eq!((scene.width(), scene.height()), (Some(720), Some(196)));
    margin(&scene, 35, true);
    assert_eq!(
        marks(&scene, look::WAY_RAIL_AXIS),
        [Mark::Line { from: Point { x: 0, y: 102 }, to: Point { x: 641, y: 102 } }]
    );
    for (text, x, y, anchor) in [
        (b"you talk".as_slice(), 12, 35, Anchor::Start),
        (b"plan", 66, 21, Anchor::Middle),
        ("build ×n".as_bytes(), 120, 35, Anchor::Middle),
        (b"into goal", 175, 134, Anchor::Middle),
        (b"catch up", 229, 174, Anchor::Middle),
        (b"goal branch", 283, 187, Anchor::Middle),
        (b"prepare", 338, 174, Anchor::Middle),
        (b"tests", 501, 22, Anchor::Middle),
        (b"main", 714, 121, Anchor::End),
    ] {
        assert!(has_label(&scene, text, Point { x, y }, anchor), "{text:?} at ({x}, {y})");
    }
}

#[test]
fn settings_rail_leaves_signoffs_that_need_more_than_two_rows_in_the_readable_list() {
    let mut crowded = path(vec![
        stop(Actor::Person, PathStep::Ask, b"you talk"),
        stop(Actor::Code, PathStep::Check, b"preflight checks"),
        stop(Actor::Code, PathStep::Check, b"expanded CI check"),
        stop(Actor::Person, PathStep::Approve, b"a release-maintainer approves"),
        stop(Actor::Person, PathStep::Approve, b"a security-maintainer approves"),
        stop(Actor::Person, PathStep::Approve, b"a repository-maintainer approves"),
        stop(Actor::Code, PathStep::Merge, b"merge"),
        stop(Actor::Code, PathStep::Verify, b"post-land checks"),
        stop(Actor::Bar, PathStep::Branch, b"main"),
    ]);
    let short = short_way();
    let w = f::browser_words();
    let limits = crate::Limits::of(&f::domain_limits(), &w).expect("view limits").tree;
    let mut scene = Scene::new(&limits);
    assert!(rail::data(&crowded, &[&short], &w).is_none());
    paint(&mut scene, &short, &[&crowded], &w);
    assert_eq!(scene.height(), Some(186));
    margin(&scene, 35, true);

    crowded.stops.get_mut(5).expect("third sign-off").words = b"you approve".as_slice().into();
    paint(&mut scene, &short, &[&crowded], &w);
    assert_eq!(scene.height(), Some(196), "a fitting way's lower labels reserve room");
    margin(&scene, 35, false);
}

#[test]
fn settings_rail_shares_clear_axis_rows_across_the_drawn_paths() {
    let short = short_way();
    let judgement = path(vec![
        stop(Actor::Person, PathStep::Ask, b"you ask"),
        stop(Actor::Agent, PathStep::Review, b"review decision"),
        stop(Actor::Bar, PathStep::Branch, b"main"),
    ]);
    let mechanics = path(vec![
        stop(Actor::Person, PathStep::Ask, b"you ask"),
        stop(Actor::Code, PathStep::Check, b"repository CI"),
        stop(Actor::Bar, PathStep::Branch, b"main"),
    ]);
    let w = f::browser_words();
    let limits = crate::Limits::of(&f::domain_limits(), &w).expect("view limits").tree;
    let mut scene = Scene::new(&limits);
    paint(&mut scene, &short, &[], &w);
    margin(&scene, 35, true);
    paint(&mut scene, &short, &[&mechanics], &w);
    margin(&scene, 35, false);
    paint(&mut scene, &short, &[&judgement], &w);
    margin(&scene, 58, true);
    let all = [&short, &judgement, &mechanics];
    for path in all {
        paint(&mut scene, path, &all, &w);
        margin(&scene, 58, false);
    }
}

#[test]
fn settings_rail_projects_fans_and_landings_from_wire_stops_not_labels() {
    let mut mistaken_landing = stop(Actor::Code, PathStep::Check, b"merge");
    mistaken_landing.over = b"into goal".as_slice().into();
    let mut goal_landing = stop(Actor::Code, PathStep::Merge, b"where builds land");
    goal_landing.over = b"into goal".as_slice().into();
    let mut milestone_landing = stop(Actor::Code, PathStep::Merge, b"where goals land");
    milestone_landing.over = b"into milestone".as_slice().into();
    let mut path = path(vec![
        stop(Actor::Person, PathStep::Ask, b"you talk"),
        stop(Actor::Agent, PathStep::Plan, b"produce many"),
        stop(Actor::Agent, PathStep::ProduceMany, b"something else"),
        mistaken_landing,
        goal_landing.clone(),
        milestone_landing,
        goal_landing,
        stop(Actor::Bar, PathStep::Branch, b"release/next"),
    ]);
    path.gathered = Some(Gathered { first: 1, end: 6, recipe: b"build-goal".as_slice().into() });
    let w = f::browser_words();
    let limits = crate::Limits::of(&f::domain_limits(), &w).expect("view limits").tree;
    let mut scene = Scene::new(&limits);
    paint(&mut scene, &path, &[], &w);
    let stops = styled(&scene, look::WAY_RAIL_STOP);
    assert_eq!(styled(&scene, look::WAY_RAIL_GATHER), [stops[1]]);
    assert_eq!(styled(&scene, look::WAY_RAIL_MANY_GATHERED), [stops[2]]);
    assert_eq!(styled(&scene, look::WAY_RAIL_JOIN_BUILDS), [stops[4], stops[6]]);
    assert_eq!(styled(&scene, look::WAY_RAIL_JOIN_BUILDS_GATHERED), [stops[4]]);
    assert_eq!(styled(&scene, look::WAY_RAIL_JOIN_GOALS), [stops[5]]);
    let band = styled(&scene, look::WAY_RAIL_BAND_WORDS);
    assert_eq!(scene.data(band[0]), "BUILD-GOAL ×n · at once".as_bytes());
    assert_eq!(
        marks(&scene, look::WAY_RAIL_BAND),
        [Mark::Rectangle { corner: Point { x: 97, y: 1 }, size: Point { x: 427, y: 194 }, radius: 8 }]
    );
}
