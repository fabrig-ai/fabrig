//! The gallery's reviews and careful decision routing (temper/docs/design/protocol/way-gallery.md, 5).
use super::{assert_taken, gallery_world};
use crate::forge_routes::{
    Record, Token, Until, decided, engine, forge_top, goal_closes,
    light_rules::change_row,
    live_task, raw,
    reviews::{next_assignment, producer_for},
    tasks, ways,
};
use engine::ways::{Opens, Step};
use jig_domain_core::test_access;
use temper_client_protocol_wire::v1 as wire;
use temper_engine_domain_forge_change::Status;
use temper_protocol_reaches::{Class, Kind};

const WAY: &[u8] = b"second-opinion";
const FLOOR: u32 = 1; // The deployment's review gate.
const SAFETY_RECIPE: &[u8] = b"safety";
const SAFETY_CHARTER: &[u8] = b"data-safety-reviewer";

#[test]
fn second_opinion_runs_safety_by_its_own_charter_and_lens() {
    let mut world = gallery_world(WAY);
    let spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker(&mut world, Token::new(7), 0, spend, Box::new([]));
    let request = ways::start_request(wire::Command::Change, 95_000, b"Improve the first example");
    assert!(request.way.is_none());
    let outcome = ways::application(&mut world, 102, wire::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task: change, way, .. } = outcome else { panic!("start: {outcome:?}") };
    assert_eq!(way.as_ref(), WAY);
    let person = test_access::core(world.root.test_engine())
        .people
        .sign_in_person(world.signed_in.expect("owner session"))
        .expect("owner");
    let path = world.work_path(change, person, None).expect("a second-opinion path");
    let reviews: Vec<_> = path.stops.iter().filter(|stop| stop.step == Step::Review).map(|stop| &stop.opens).collect();
    let [Opens::Gate { number: FLOOR, .. }, Opens::Recipe(safety)] = reviews.as_slice() else {
        panic!("two drawn reviews, floor then safety: {reviews:?}");
    };
    assert_eq!(safety.as_ref(), SAFETY_RECIPE);

    let producer = producer_for(&mut world, change);
    let first = world.assigned.len();
    let merges = world.merges;
    ways::produce(&mut world, change, &producer, &[(b"src/example.rs", b"An improved example.\n")], raw::Check::Passed);
    for (index, opens) in reviews.into_iter().enumerate() {
        let run = next_assignment(&mut world, first + index);
        let task = live_task(&world, run.task);
        assert_eq!(task.requester, tasks::Party::Task(change));
        assert!(matches!(task.contract, tasks::Contract::Verdict { .. }));
        match opens {
            Opens::Gate { number: FLOOR, .. } => {
                assert!(task.scope().is_none(), "the floor review runs the deployment's charter");
                assert_eq!(run.run.policy.instructions, ways::floor_words(&world));
                assert!(task.spec.words.split(|byte| *byte == b'\n').any(|line| {
                    line == b"This review also judges way gate `review`: its charter is the deployment's reviewer word for word."
                }), "the floor's words name the review it shares");
            }
            Opens::Recipe(name) if name.as_ref() == SAFETY_RECIPE => {
                assert_eq!(task.scope().cloned(), Some(tasks::CharterRef::Project(SAFETY_CHARTER.into())));
                assert!(
                    task.spec
                        .words
                        .split(|byte| *byte == b'\n')
                        .any(|line| line == b"Judge it by this lens: data safety"),
                    "the safety review gets its lens"
                );
            }
            opens => panic!("unexpected review stop: {opens:?}"),
        }
        ways::approve(&mut world, &run);
    }
    ways::landed(&mut world, change);
    assert_eq!(world.assigned.len() - first, 2, "exactly the floor and safety reviews ran");
    assert_eq!(world.merges, merges + 1);
    let row = change_row(&world, change);
    assert_eq!(row.ci.expect("CI asked").status, Status::Passed);
    let passed =
        |number| row.verdicts.iter().any(|verdict| verdict.number == number && verdict.status == Status::Passed);
    assert!(passed(u64::from(FLOOR)), "the floor review passed");
    assert!(row.change.gates.iter().all(|gate| passed(gate.number)), "all scheduled reviews passed");
    assert_taken(&world, change, person, &[change]);
    world.close();
}

#[test]
fn careful_newcomer_asks_its_person_even_away_and_lands() {
    let way_name = b"careful-newcomer";
    let mut world = gallery_world(way_name);
    let spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker(&mut world, Token::new(7), 0, spend, Box::new([]));
    let mut request = ways::start_request(wire::Command::Change, 95_000, b"Improve the first example");
    request.way = Some(way_name.as_slice().into());
    let outcome = ways::application(&mut world, 102, wire::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task: change, way, source, .. } = outcome else {
        panic!("start: {outcome:?}");
    };
    assert_eq!(way.as_ref(), way_name);
    assert!(source.starts_with(b"org/repo at "));
    let person = test_access::core(world.root.test_engine())
        .people
        .sign_in_person(world.signed_in.expect("owner session"))
        .expect("owner");
    decided::away(&mut world, true, None);

    let producer = producer_for(&mut world, change);
    let reach = decided::reach(Kind::Implementation, Class::AskAway, true);
    let tool = decided::tool(Kind::Implementation);
    let answer = world.scripted_call(&producer, 103, tool.clone());
    assert_eq!(answer, engine::CallAnswer::Decided { took: None, reach: Some(reach), feedback: None });
    let asked = decided::rows(&world);
    let [row] = asked.as_slice() else { panic!("one asked decision: {asked:?}") };
    assert_eq!((row.party, row.task, row.took, row.reach), (person, producer.task, None, reach));

    let first = world.assigned.len();
    let merges = world.merges;
    ways::produce(&mut world, change, &producer, &[(b"src/example.rs", b"An improved example.\n")], raw::Check::Passed);
    let reviewer = next_assignment(&mut world, first);
    world.drain_cut();
    let mut task = live_task(&world, reviewer.task).clone();
    assert_eq!(task.requester, tasks::Party::Task(change));
    assert!(matches!(task.contract, tasks::Contract::Verdict { .. }));
    // A gate normally has only Read. Give this fixture Control so decided reaches the route.
    task.authority.tools.0 |= jig_domain_core::ToolFamilies::JIG.control.0;
    world.store.seed(
        Box::new([Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(task))))]),
        Box::new([]),
    );
    world.restart_same();
    world.until(Until::Ready);
    let answer = world.scripted_call(&reviewer, 104, tool);
    assert_eq!(answer, engine::CallAnswer::Decided { took: None, reach: None, feedback: None });
    assert_eq!(decided::rows(&world), asked, "the gate's review writes no decision");
    assert_eq!(world.merges, merges, "the review holds the merge");
    ways::approve(&mut world, &reviewer);
    ways::landed(&mut world, change);

    let row = change_row(&world, change);
    assert_eq!(row.ci.expect("CI asked").status, Status::Passed);
    assert_eq!(row.verdicts.iter().map(|verdict| verdict.status).collect::<Vec<_>>(), [Status::Passed]);
    assert_eq!(world.merges, merges + 1);
    assert_taken(&world, change, person, &[change]);
    world.close();
}
