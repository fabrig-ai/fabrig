//! Whiteboard arrival and tours, and the explicit Widget walk (temper/docs/design/playground.md, 9).

use skein_fake_forge_domain::api;
use skein_fake_person::{Person, Step};
use skein_lib::{Duration, Wall};
use skein_ui_web::log;
use temper_client_walk_world::web::{Page, Walked};
use temper_playground::{
    documents, programs,
    stories::{A, WHITEBOARD, WHITEBOARD_RECORDING},
    story,
};
use temper_playground_world::stories;

const SEED: u64 = 7;
const BOUND: Duration = Duration::from_secs(120);
const REPOSITORY: &[u8] = b"playground/widget";

fn doubled_byte_bounds(mut deployment: documents::Configuration) -> documents::Configuration {
    // The journal also supplies the core resume bound; doubled, it refuses
    // engine.limits at startup. Doubling core.run_bytes refuses the startup store codec.
    deployment.jig_over("tasks.batch_bytes", 2 * deployment.jig_value("tasks.batch_bytes"));
    deployment.jig.hub.transcript_bytes *= 2;
    for name in ["root.loads.bytes", "root.loads.read_bytes", "root.loads.reply_bytes"] {
        deployment.temper_over(name, 2 * deployment.temper_value(name));
    }
    deployment
}

#[test]
fn story_a_walks_from_the_welcome_to_the_csv_change_landed() {
    let mut page = Page::start(A.start(SEED, Wall::EPOCH), b"a").expect("story A starts");
    let mut arrival = Person::new(stories::a_arrival());
    assert_eq!(page.walk(&mut arrival, BOUND), Walked::Done);
    super::wait_for_home_ways(&mut page, BOUND);
    let mut script = stories::a();
    // Landing follows green CI at the change's head. The fake also runs CI on
    // main's new head, at the story's 4-second pace (playground.md, 5.2).
    script.push(Step::Pause { span: Duration::from_secs(4) });
    let steps = u32::try_from(script.len()).expect("a finite story");
    let mut person = Person::new(script.into_boxed_slice());
    let walked = page.walk(&mut person, BOUND);
    let bytes = page.log();
    let read = log::read(&bytes).expect("the page's session log");
    eprintln!(
        "story A: world {} ns, {} world steps, {} person steps, log {} bytes, {} inputs, pace 1x",
        page.world().now().as_nanos(),
        page.world().steps(),
        arrival.at() + person.at(),
        bytes.len(),
        read.entries.len()
    );
    assert_eq!(walked, Walked::Done);
    assert_eq!(person.at(), steps, "every reply line and the landed status were seen");
    assert_main(page.world());
    assert_eq!(read.seed, SEED);
    assert_eq!(read.start, Wall::EPOCH);
    assert_eq!(read.build, None, "the native build is -");
    assert!(matches!(read.end, log::End::At { .. }), "the whole walk fits the log bound");
}

#[test]
#[ignore = "the kept arrival is recorded and replayed by hand, not per landing"]
fn whiteboard_kept_log_replays_natively() {
    let read = log::read(WHITEBOARD_RECORDING).expect("the kept session log");
    assert!(matches!(read.end, log::End::At { .. }));
    for (row, deployment) in
        [("doubled", doubled_byte_bounds(WHITEBOARD.configuration())), ("kept", WHITEBOARD.configuration())]
    {
        let mut start = WHITEBOARD.start(read.seed, read.start);
        start.deployment = deployment;
        let world = temper_playground::world(start);
        let parameters = story::parameters(&world);
        let replayed = programs::with(parameters, || {
            skein_playground::replay::replay(world, story::reach(), &read, &mut ())
                .unwrap_or_else(|differs| panic!("{row}: replay differs at record {}", differs.line))
        });
        whiteboard::assert_arrival(&replayed);
    }
}

#[test]
fn the_visitors_exchanges_are_the_pages_fetch_bound() {
    assert_eq!(documents::VISITOR_EXCHANGES, temper_client_shell_web::limits::EXCHANGES + 1);
}

fn assert_main<H: programs::Harness>(
    world: &skein_sim_world::World<programs::Process<H>, temper_playground::machine::Machine>,
) {
    let transport = story::parameters(world).forge;
    let forge = transport.forge.borrow();
    let api::Answer::Commit(main) = forge
        .domain
        .inspect(&forge.config, REPOSITORY, &api::Read::Branch { branch: b"main".as_slice().into() })
        .expect("widget's main")
    else {
        panic!("branch commit")
    };
    let object = forge.domain.object(main).expect("main's object");
    let scripts: serde_json::Value = serde_json::from_slice(A.llm).expect("story A's scripts");
    let edited = scripts["cued"][0]["turns"][1]["lines"][0]["arguments"]["edits"][0]["new"].as_str().expect("CSV edit");
    assert!(
        object.tree.get(b"src/main.rs".as_slice()).is_some_and(|content| skein_lib::bytes::find(
            content,
            edited.as_bytes()
        )
        .is_some()),
        "main holds the scripted CSV edit"
    );
    let api::Answer::Checks(checks) =
        forge.domain.inspect(&forge.config, REPOSITORY, &api::Read::Checks { commit: main }).expect("main's CI")
    else {
        panic!("checks")
    };
    assert!(
        !checks.is_empty() && checks.iter().all(|check| check.status.state == api::Check::Passed),
        "every check passed at main's head: {checks:?}"
    );
}

#[path = "whiteboard.rs"]
mod whiteboard;

fn arrive_and_record(page: &mut Page<()>) -> (whiteboard::Arrived, Box<[u8]>) {
    whiteboard::arrive(page);
    let arrival = whiteboard::assert_arrival(page.world());
    (arrival, whiteboard::finish_arrival_recording(page))
}

fn read_arrival_and_reopen_guide(page: &mut Page<()>, arrival: &whiteboard::Arrived) {
    whiteboard::tours::dismiss_arrival(page);
    whiteboard::read_arrival(page, arrival);
    whiteboard::tours::reopen_arrival(page);
}

#[test]
fn whiteboard_walks_from_the_welcome_to_arrival() {
    let mut page = whiteboard::worker();
    let seed = whiteboard::seed(&mut page);
    let (arrival, bytes) = arrive_and_record(&mut page);
    if temper_test_env::rewrite() {
        let path = skein_scratch::paths::tree().join("crates/temper-playground/stories/whiteboard/arrival.log");
        std::fs::write(path, bytes).expect("write Whiteboard's complete arrival log");
    }
    // The recording stops at arrival, before any tour or manual navigation.
    read_arrival_and_reopen_guide(&mut page, &arrival);
    whiteboard::choose(&mut page, &arrival);
    drop(page);

    let mut page = whiteboard::worker();
    assert_eq!(whiteboard::seed(&mut page), seed, "a fresh worker has the same unedited seed and no work");
}

fn arrive_for_tours() -> (Page<()>, whiteboard::Arrived) {
    let mut page = whiteboard::worker();
    whiteboard::seed(&mut page);
    let (arrival, _) = arrive_and_record(&mut page);
    (page, arrival)
}

#[test]
fn whiteboard_walks_the_pair_tour_then_the_milestone() {
    let (mut page, arrival) = arrive_for_tours();
    read_arrival_and_reopen_guide(&mut page, &arrival);
    whiteboard::tours::pair(&mut page);
    whiteboard::tours::milestone(&mut page);
    whiteboard::tours::read_complete(&mut page);
}

#[test]
fn whiteboard_walks_the_milestone_then_the_pair_tour() {
    let (mut page, _) = arrive_for_tours();
    whiteboard::tours::milestone(&mut page);
    whiteboard::tours::pair(&mut page);
    whiteboard::tours::read_complete(&mut page);
}
