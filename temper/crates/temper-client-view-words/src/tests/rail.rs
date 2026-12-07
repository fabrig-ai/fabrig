//! The settings rail's scene uses the engine's supplied way, not the work path layout.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "scene assertions use ordinary Rust"
)]

use super::fixtures as f;
use crate::{look, paths, rail, words::Words};
use skein_lib::{List, Reader};
use skein_ui::{
    Style,
    scene::{Anchor, Command, Mark, Point, Scene},
};
use temper_client_protocol_wire::v1::{
    Actor::{Agent, Bar, Code, Person},
    BranchPath, Card, Gathered, Opens, PathStep,
    PathStep::{
        Approve, Ask, Branch, CatchUp, Check, Merge, Plan, Prepare, ProduceMany, Prove, Repair, Resolve, Turn, Verify,
    },
    Stop,
};

fn stop(actor: temper_client_protocol_wire::v1::Actor, step: PathStep, words: &[u8]) -> Stop {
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
    let branch = stops.last().expect("landing bar").words.clone();
    BranchPath { branch, repository: None, stops: List::from_boxed(stops.into_boxed_slice()), gathered: None }
}

fn styled(scene: &Scene, style: Style) -> Vec<u32> {
    (0..u32::try_from(scene.marks().len()).expect("scene size fits u32"))
        .filter(|i| scene.styles(*i).contains(&style))
        .collect()
}

fn marks(scene: &Scene, style: Style) -> Vec<Mark> {
    styled(scene, style).into_iter().map(|i| scene.marks()[usize::try_from(i).expect("index")]).collect()
}

fn setup() -> (Words, Scene) {
    let w = f::browser_words();
    let limits = crate::Limits::of(&f::domain_limits(), &w).expect("production view limits").tree;
    (w, Scene::new(&limits))
}

fn paint(scene: &mut Scene, path: &BranchPath, words: &Words) {
    let data = rail::data(path, words).expect("the way fits the rail");
    scene.clear();
    assert!(paths::draw_any(rail::KIND, &data, 493, 7, scene), "fits the production scene limits");
    assert!(!scene.refused());
}

fn label(scene: &Scene, words: &[u8]) -> (Point, Anchor) {
    let i = styled(scene, look::WAY_RAIL_WORDS).into_iter().find(|&i| scene.data(i) == words).expect("scene label");
    let Mark::Text { at, anchor } = scene.marks()[usize::try_from(i).unwrap()] else { panic!("expected a label") };
    (at, anchor)
}

fn stock_panel() -> temper_client_protocol_wire::v1::WaysPanel {
    use temper_client_protocol_wire::v1 as wire;
    use temper_engine_domain_forge_change::Way;
    use temper_engine_domain_translate::project_ways::{Preview, way_row};
    use temper_engine_domain_ways as ways;
    use temper_protocol_ways::{read_way, stock_ways, stock_ways_toml};

    const STOCK_PROJECT: u32 = 1;
    let inputs = ways::Inputs {
        branch: b"main".as_slice().into(),
        repository: None,
        rules: Box::default(),
        sets: Box::default(),
        start: ways::Start::Chat,
        producer: 1,
        reviewer: 2,
        by: Way::Turn,
        roles: Box::default(),
        agents: Box::default(),
        card_charters: ways::CardCharters::empty(),
    };
    let defaults = stock_ways_toml();
    let preview = Preview { delivery_hook: false, facts: None };
    let panel = ways::WaysDocument {
        project: STOCK_PROJECT,
        own: ways::derive(&inputs),
        rules: ways::rules_by_path(&inputs),
        may_change: false,
        files: Box::default(),
        offered: stock_ways()
            .iter()
            .map(|stock| {
                let way = read_way(stock.name, stock.text).expect("stock way");
                way_row(&way, &defaults, None, &[], &inputs, preview)
            })
            .collect(),
        gallery: Box::default(),
        writing: None,
        own_ways: false,
        written_default: None,
        classes: None,
        stock: None,
    };
    let bytes = temper_engine_service_vocabulary::family::ways_panel(panel, &wire::CEILINGS).expect("stock on wire");
    temper_client_protocol_wire::decode_ways_panel(&bytes, &wire::CEILINGS).expect("stock on wire")
}

#[test]
fn every_stock_offer_draws_on_the_settings_rail() {
    let (w, mut scene) = setup();
    let panel = stock_panel();
    let names = [b"land".as_slice(), b"change", b"goal", b"milestone"];
    assert_eq!(panel.offered.len(), u32::try_from(names.len()).unwrap());
    for (row, name) in panel.offered.iter().zip(names) {
        assert_eq!(row.name.as_ref(), name);
        let path = row.path.as_ref().expect("stock offered path");
        paint(&mut scene, path, &w);
        fixed_frame(&scene);
    }
}

fn point(x: u16, y: u16) -> Point {
    Point { x, y }
}

fn fixed_frame(scene: &Scene) {
    assert_eq!((scene.width(), scene.height()), (Some(972), Some(186)));
    for (words, y) in [(b"judgement".as_slice(), 35), (b"authority", 105), (b"mechanics", 174)] {
        assert_eq!(label(scene, words), (point(966, y), Anchor::End));
    }
    assert_eq!(marks(scene, look::WAY_RAIL_AXIS), [Mark::Line { from: point(0, 102), to: point(893, 102) }]);
}

// A held goal with build as the producer, a base using the turn with a
// configured gate, and a tier following the base's landings.
fn offered_goal() -> BranchPath {
    let mut build = stop(Agent, ProduceMany, "build ×n".as_bytes());
    build.needed = true;
    let mut join = stop(Code, Merge, b"merge");
    join.over = b"into goal".as_slice().into();
    let mut repair = stop(Agent, Repair, b"repair");
    repair.over = b"tests".as_slice().into();
    path(vec![
        stop(Person, Ask, b"you talk"),
        stop(Agent, Plan, b"plan"),
        build,
        join,
        stop(Code, CatchUp, b"catch up"),
        stop(Bar, Branch, b"goal branch"),
        stop(Code, Prepare, b"prepare"),
        stop(Agent, Resolve, b"resolve"),
        stop(Code, Prove, b"prove"),
        repair,
        stop(Code, Turn, b"turn"),
        stop(Code, Verify, b"verify"),
        stop(Bar, Branch, b"release/next"),
    ])
}

#[test]
fn a_goal_keeps_both_word_rows_and_its_typed_stops() {
    let (w, mut scene) = setup();
    let goal = offered_goal();
    paint(&mut scene, &goal, &w);
    fixed_frame(&scene);
    for (words, x, y, anchor) in [
        (b"you talk".as_slice(), 12, 35, Anchor::Start),
        (b"plan", 100, 35, Anchor::Middle),
        ("build ×n".as_bytes(), 174, 35, Anchor::Middle),
        (b"catch up", 322, 174, Anchor::Middle),
        (b"goal branch", 407, 174, Anchor::Middle),
        (b"verify", 858, 174, Anchor::Middle),
        (b"release/next", 966, 132, Anchor::End),
    ] {
        assert_eq!(label(&scene, words), (point(x, y), anchor));
    }
    // Half-pixels: 7 px a byte, the first label anchored at its start.
    let top_clearance = (2 * label(&scene, b"plan").0.x - 4 * 7) - (2 * label(&scene, b"you talk").0.x + 2 * 8 * 7);
    let base_clearance =
        (2 * label(&scene, b"goal branch").0.x - 11 * 7) - (2 * label(&scene, b"catch up").0.x + 8 * 7);
    assert_eq!([top_clearance, base_clearance], [36, 37]);
    assert!(
        styled(&scene, look::WAY_RAIL_WORDS)
            .into_iter()
            .all(|i| ![&b"tests"[..], &b"into goal"[..]].contains(&scene.data(i)))
    );
    let stops = styled(&scene, look::WAY_RAIL_STOP);
    assert_eq!(styled(&scene, look::WAY_RAIL_MANY), [stops[2]]);
    assert_eq!(styled(&scene, look::WAY_RAIL_JOIN_BUILDS), [stops[3]]);
    assert_eq!(marks(&scene, look::WAY_RAIL_PERSON), [Mark::Circle { centre: point(12, 54), radius: 8 }]);
    assert_eq!(
        marks(&scene, look::WAY_RAIL_CODE)[0],
        Mark::Rectangle { corner: point(242, 144), size: point(12, 12), radius: 2 }
    );
    assert_eq!(
        marks(&scene, look::WAY_RAIL_BAR),
        [
            Mark::Rectangle { corner: point(406, 139), size: point(2, 22), radius: 1 },
            Mark::Rectangle { corner: point(965, 140), size: point(3, 20), radius: 1 },
        ]
    );
    assert_eq!(
        marks(&scene, look::WAY_RAIL_FINAL),
        [Mark::Rectangle { corner: point(965, 140), size: point(3, 20), radius: 1 }]
    );
    let hit_groups: Vec<_> =
        stops.iter().copied().filter(|&i| scene.styles(i + 1).contains(&look::WAY_RAIL_HIT)).collect();
    assert_eq!(hit_groups, [&stops[..5], &stops[6..12]].concat(), "the non-bar groups own the hits in stop order");
    assert!(styled(&scene, look::WAY_RAIL_HIT).into_iter().all(|i| scene.mark_act(i).is_none()));
}

fn road_commands(scene: &Scene, i: u32) -> Vec<Command> {
    fn at(r: &mut Reader<'_>) -> Point {
        // Scene commands store coordinates little-endian; Reader reads big-endian.
        point(r.u16().unwrap().swap_bytes(), r.u16().unwrap().swap_bytes())
    }
    let mut r = Reader::new(scene.data(i));
    let mut commands = Vec::new();
    while let Some(byte) = r.u8() {
        commands.push(match byte {
            b'M' => Command::Move(at(&mut r)),
            b'L' => Command::Line(at(&mut r)),
            b'C' => Command::Cubic(at(&mut r), at(&mut r), at(&mut r)),
            b'Q' => Command::Quadratic(at(&mut r), at(&mut r)),
            b'Z' => Command::Close,
            _ => panic!("unknown scene command"),
        });
    }
    commands
}

#[test]
fn the_build_fan_paints_two_outer_stars_then_the_middle() {
    let (w, mut scene) = setup();
    paint(&mut scene, &offered_goal(), &w);
    let stars = styled(&scene, look::WAY_RAIL_NEEDED);
    let tips: Vec<_> = stars
        .into_iter()
        .map(|i| {
            let commands = road_commands(&scene, i);
            let [
                Command::Move(top),
                Command::Quadratic(_, right),
                Command::Quadratic(_, bottom),
                Command::Quadratic(_, left),
                ..,
            ] = commands.as_slice()
            else {
                panic!("star tips")
            };
            (*top, *right, *bottom, *left)
        })
        .collect();
    assert_eq!(
        tips,
        [
            (point(157, 46), point(165, 54), point(157, 62), point(149, 54)),
            (point(191, 46), point(199, 54), point(191, 62), point(183, 54)),
            (point(174, 46), point(182, 54), point(174, 62), point(166, 54)),
        ]
    );
}

#[test]
fn each_road_segment_follows_its_stops_with_fixed_slopes() {
    use Command::{Cubic, Line, Move};

    let (w, mut scene) = setup();
    let way = path(vec![
        stop(Person, Ask, b"you talk"),
        stop(Agent, Plan, b"plan"),
        stop(Code, Check, b"CI"),
        stop(Agent, Resolve, b"resolve"),
        stop(Bar, Branch, b"main"),
    ]);
    paint(&mut scene, &way, &w);
    let road = styled(&scene, look::WAY_RAIL_ROAD);
    assert_eq!(road.len(), 4, "one measurable path per gap");
    for (i, expected) in road.into_iter().zip([
        vec![
            Move(point(12, 54)),
            Cubic(point(35, 54), point(35, 150), point(58, 150)),
            Line(point(204, 150)),
            Cubic(point(227, 150), point(227, 54), point(250, 54)),
        ],
        vec![Move(point(250, 54)), Cubic(point(273, 54), point(273, 150), point(296, 150)), Line(point(488, 150))],
        vec![Move(point(488, 150)), Line(point(680, 150)), Cubic(point(703, 150), point(703, 54), point(726, 54))],
        vec![Move(point(726, 54)), Cubic(point(749, 54), point(749, 150), point(772, 150)), Line(point(966, 150))],
    ]) {
        assert_eq!(road_commands(&scene, i), expected);
        let fade = scene.mark_fade(i).expect("crosses authority");
        assert_eq!((fade.from, fade.to), (point(0, 54), point(0, 150)));
        let boundary: Vec<_> = fade.stops().map(|stop| stop.offset).collect();
        assert_eq!(boundary, [0, 500, 501, 1000]);
    }
}

#[test]
fn a_goal_splits_short_top_gaps_and_keeps_base_gaps_level() {
    use Command::{Cubic, Line, Move};

    let (w, mut scene) = setup();
    paint(&mut scene, &offered_goal(), &w);
    let road = styled(&scene, look::WAY_RAIL_ROAD);
    assert_eq!(road.len(), 12);
    assert_eq!(
        road_commands(&scene, road[1]),
        [
            Move(point(100, 54)),
            Cubic(point(119, 54), point(119, 150), point(137, 150)),
            Cubic(point(156, 150), point(156, 54), point(174, 54)),
        ]
    );
    assert_eq!(road_commands(&scene, road[4]), [Move(point(322, 150)), Line(point(407, 150))]);
    assert!(scene.mark_fade(road[4]).is_none());

    let drawn_stops = [
        point(12, 54),
        point(100, 54),
        point(174, 54),
        point(248, 150),
        point(322, 150),
        point(407, 150),
        point(488, 150),
        point(562, 54),
        point(636, 150),
        point(710, 54),
        point(784, 150),
        point(858, 150),
        point(966, 150),
    ];
    for (segment, pair) in road.into_iter().zip(drawn_stops.windows(2)) {
        let commands = road_commands(&scene, segment);
        let Some(Move(from)) = commands.first() else { panic!("road must start with Move") };
        let Some(Line(to) | Cubic(_, _, to)) = commands.last() else { panic!("road must end at the next stop") };
        assert_eq!([*from, *to], pair);
    }
}

const FIRST_WORDS: &[u8] = &[b'a'; 50];
const MECHANICS_WORDS: &[u8] = &[b'c'; 56];

fn near_margin() -> BranchPath {
    path(vec![
        stop(Person, Ask, FIRST_WORDS),
        stop(Agent, Plan, b"make plan"),
        stop(Code, Check, MECHANICS_WORDS),
        stop(Bar, Branch, b"main"),
    ])
}

#[test]
fn the_frame_is_fixed_even_at_the_margin_clearance_bound() {
    let (w, mut scene) = setup();
    paint(&mut scene, &near_margin(), &w);
    assert_eq!(
        label(&scene, MECHANICS_WORDS),
        (point(689, 174), Anchor::Middle),
        "right edge 885, 18 px before mechanics"
    );
    fixed_frame(&scene);
    let short = path(vec![stop(Person, Ask, b"you ask"), stop(Bar, Branch, b"main")]);
    paint(&mut scene, &short, &w);
    fixed_frame(&scene);
}

#[test]
fn dense_stops_keep_the_two_minimum_gaps() {
    const LAST_WORDS: &[u8] = &[b'x'; 34];
    let (w, mut scene) = setup();
    let way = path(vec![
        stop(Code, Check, b"a"),
        stop(Code, Check, b"b"),
        stop(Code, Check, b"c"),
        stop(Code, Check, b"d"),
        stop(Person, Ask, b"e"),
        stop(Agent, Plan, b"f"),
        stop(Agent, Plan, b"g"),
        stop(Agent, Plan, b"h"),
        stop(Agent, Plan, b"i"),
        stop(Agent, Plan, b"j"),
        stop(Agent, Plan, b"k"),
        stop(Agent, Plan, b"l"),
        stop(Agent, Plan, b"m"),
        stop(Code, Verify, LAST_WORDS),
        stop(Bar, Branch, b"main"),
    ]);
    // The last label's right edge is at 883 px. Any even share above 48
    // must widen all five non-top gaps and break the 885 px limit.
    paint(&mut scene, &way, &w);
    for (before, after, gap) in
        [(b"a".as_slice(), b"b".as_slice(), 48), (b"d", b"e", 48), (b"e", b"f", 64), (b"m", LAST_WORDS, 48)]
    {
        assert_eq!(label(&scene, after).0.x - label(&scene, before).0.x, gap);
    }
}

#[test]
fn signoffs_too_dense_at_the_minimum_gaps_cannot_draw() {
    let crowded = path(vec![
        stop(Person, Ask, b"you talk"),
        stop(Person, Approve, b"a release-maintainer approves"),
        stop(Person, Approve, b"a security-maintainer approves"),
        stop(Person, Approve, b"a repository-maintainer approves"),
        stop(Person, Approve, b"an infrastructure-maintainer approves"),
        stop(Code, Merge, b"merge"),
        stop(Bar, Branch, b"main"),
    ]);
    assert!(rail::data(&crowded, &f::browser_words()).is_none());
}

#[test]
fn the_gathering_reserves_margin_room_in_the_even_share() {
    let mut way = near_margin();
    way.gathered = Some(Gathered { first: 2, end: 3, recipe: b"build-goal".as_slice().into() });
    let (w, mut scene) = setup();
    paint(&mut scene, &way, &w);
    assert_eq!(label(&scene, MECHANICS_WORDS), (point(685, 174), Anchor::Middle));
    // The left edge uses the previous judgement label, even though the
    // band's first label is on mechanics: (443.5 + 489) / 2 rounds to 466.
    assert_eq!(
        marks(&scene, look::WAY_RAIL_BAND),
        [Mark::Rectangle { corner: point(466, 1), size: point(427, 184), radius: 8 }]
    );
}

#[test]
fn a_milestone_centres_the_band_and_keeps_its_nested_joins() {
    let mut build_landing = stop(Code, Merge, b"builds land");
    build_landing.over = b"into goal".as_slice().into();
    let mut goal_landing = stop(Code, Merge, b"goals land");
    goal_landing.over = b"into milestone".as_slice().into();
    let mut mistaken_landing = stop(Code, Check, b"merge");
    mistaken_landing.over = b"into goal".as_slice().into();
    let mut way = path(vec![
        stop(Person, Ask, b"you talk"),
        stop(Agent, Plan, b"plan"),
        stop(Agent, ProduceMany, "build ×n".as_bytes()),
        mistaken_landing,
        build_landing.clone(),
        goal_landing,
        build_landing,
        stop(Bar, Branch, b"main"),
    ]);
    way.gathered = Some(Gathered { first: 1, end: 6, recipe: b"build-goal".as_slice().into() });
    let (w, mut scene) = setup();
    paint(&mut scene, &way, &w);
    let stops = styled(&scene, look::WAY_RAIL_STOP);
    assert_eq!(styled(&scene, look::WAY_RAIL_GATHER), [stops[1]]);
    assert_eq!(styled(&scene, look::WAY_RAIL_MANY_GATHERED), [stops[2]]);
    assert_eq!(styled(&scene, look::WAY_RAIL_JOIN_BUILDS), [stops[4], stops[6]]);
    assert_eq!(styled(&scene, look::WAY_RAIL_JOIN_BUILDS_GATHERED), [stops[4]]);
    assert_eq!(styled(&scene, look::WAY_RAIL_JOIN_GOALS), [stops[5]]);
    let caption = styled(&scene, look::WAY_RAIL_BAND_WORDS);
    assert_eq!(scene.data(caption[0]), "BUILD-GOAL ×n · at once".as_bytes());
    assert_eq!(marks(&scene, look::WAY_RAIL_BAND_WORDS), [Mark::Text { at: point(420, 15), anchor: Anchor::Middle }]);
    assert_eq!(
        marks(&scene, look::WAY_RAIL_BAND),
        [Mark::Rectangle { corner: point(101, 1), size: point(638, 184), radius: 8 }]
    );
}
