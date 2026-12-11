//! The gallery's default change, through review and CI to main (temper/docs/design/protocol/way-gallery.md, 5).
use super::{approve_stock_named_review, assert_taken, gallery_world};
use crate::forge_routes::{
    Token, decided, engine, forge_top, goal_closes, light_rules::change_row, raw, reviews::producer_for, ways,
};
use engine::ways::{Opens, Step};
use jig_domain_core::test_access;
use temper_client_protocol_wire::v1 as wire;
use temper_engine_domain_forge_change::Status;
use temper_protocol_reaches::Kind;

#[test]
fn hand_it_over_takes_its_drawn_stops() {
    let mut world = gallery_world(b"change");
    let spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker(&mut world, Token::new(7), 0, spend, Box::new([]));
    let request = ways::start_request(95_000, b"Improve the first example");
    assert!(request.way.is_none());
    let outcome = ways::application(&mut world, 102, wire::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task: change, way, source, ignored } = outcome else {
        panic!("start: {outcome:?}")
    };
    assert_eq!(way.as_ref(), b"change");
    assert!(source.starts_with(b"stock at temper-engine ") && ignored.is_empty());
    let owner = test_access::core(world.root.test_engine())
        .people
        .sign_in_person(world.signed_in.expect("owner sign-in"))
        .expect("owner");
    let path = world.work_path(change, owner, None).expect("the new work has its path");
    assert_eq!(world.work_path(change, owner, Some(b"org/repo")), Some(path.clone()));
    assert_eq!(
        path.stops.iter().map(|stop| (stop.words.as_ref(), stop.needed)).collect::<Vec<_>>(),
        [
            (b"you ask".as_slice(), false),
            (b"produce", false),
            (b"check", false),
            (b"review", false),
            (b"review", false),
            (b"repair", true),
            (b"check", false),
            (b"conflict", true),
            (b"resolve", true),
            (b"merge", false),
            (b"main", false),
        ]
    );
    assert_eq!(path.stops[1].opens, Opens::Recipe(b"change".as_slice().into()));
    assert_eq!(path.stops[3].opens, Opens::Gate { number: 1, charter: 4 });
    assert_eq!(path.stops[3].step, Step::Review);
    assert_eq!(path.stops[4].opens, Opens::Recipe(b"review".as_slice().into()));
    assert_eq!(path.stops[4].step, Step::Review);

    decided::set_dial(&mut world, forge_top::DialPosition::HandsOff);
    let producer = producer_for(&mut world, change);
    let answer = world.scripted_call(&producer, 103, decided::tool(Kind::Implementation));
    assert_eq!(answer, engine::CallAnswer::Decided { took: None, reach: None, feedback: None });
    assert!(decided::rows(&world).is_empty(), "stock work does not judge for its requester");
    let next = world.assigned.len();
    let before = world.merges;
    ways::produce(&mut world, change, &producer, &[(b"src/example.rs", b"An improved example.\n")], raw::Check::Passed);
    let floor = ways::floor_words(&world);
    let reviewer = ways::reviewer(&mut world, change, next, &floor);
    assert_eq!(world.merges, before, "the floor's review holds the merge");
    ways::approve(&mut world, &reviewer);
    approve_stock_named_review(&mut world, change);
    ways::landed(&mut world, change);

    let row = change_row(&world, change);
    assert_eq!(row.ci.expect("CI asked").status, Status::Passed);
    assert_eq!(world.assigned.len(), next + 2, "only the floor and named reviews ran");
    assert_eq!(world.merges, before + 1);
    assert_taken(&world, change, owner, &[change]);
    world.close();
}
