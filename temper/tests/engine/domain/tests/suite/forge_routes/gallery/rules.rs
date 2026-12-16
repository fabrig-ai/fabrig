//! The gallery's rules by path (temper/docs/design/protocol/way-gallery.md, 5).
use super::{
    DOCS_FAST_LANE, PROJECT, REVIEW_RULE, approve_stock_named_review, assert_taken, gallery_world, project_file_rule,
};
use crate::forge_routes::{
    Token, World, approval_identity, engine, forge_top, goal_closes, goal_landing, light_rules::change_row, people,
    raw, reviews::producer_for, temper_dir, translate, ways, work,
};
use engine::ways::Step;
use jig_domain_core::test_access;
use temper_client_protocol_wire::v1 as wire;
use temper_engine_domain_forge_change::{State, Status};
use temper_protocol_ways::{Into, gallery, read_way, stock_ways};

const SENSITIVE_PATHS: &[u8] = b"sensitive-paths";
const HAND_IT_OVER: &[u8] = b"change";
const DOCS: &[u8] = b"docs/guide.md";
const AUTH: &[u8] = b"auth/login.rs";
const SOURCE: &[u8] = b"src/lib.rs";
const WORKER: Token = Token::new(7);
const FORGE: u16 = 1;
const AUTHOR: u64 = 7;
const OTHER_OWNER: u64 = 8;
const FIRST_START: u8 = 102;
const SECOND_START: u8 = 103;

fn working_world(entry: &[u8]) -> World {
    let mut world = gallery_world(entry);
    let spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker(&mut world, WORKER, 0, spend, Box::new([]));
    world
}

fn start(world: &mut World, key: u8, source_prefix: &[u8]) -> (u64, u64) {
    const BUDGET: u64 = 95_000; // Room for Change's producer and reviewer, as in hand_it_over.rs.
    world.sign_in();
    let party = test_access::core(world.root.test_engine())
        .people
        .sign_in_person(world.signed_in.expect("owner session"))
        .expect("owner");
    let request = ways::start_request(BUDGET, b"Improve the example");
    assert!(request.way.is_none());
    let outcome = ways::application(world, key, wire::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task, way, source, ignored } = outcome else { panic!("start: {outcome:?}") };
    assert_eq!(way.as_ref(), HAND_IT_OVER);
    assert!(source.starts_with(source_prefix) && ignored.is_empty(), "{source:?}, {ignored:?}");
    (task, party)
}

fn produce(world: &mut World, task: u64, path: &[u8], ci: raw::Check) -> (u64, usize) {
    let producer = producer_for(world, task);
    let next = world.assigned.len();
    let head = ways::produce(world, task, &producer, &[(path, b"An improved example.\n")], ci);
    (head, next)
}

fn review(world: &mut World, task: u64, next: usize, words: &[u8]) {
    let reviewer = ways::reviewer(world, task, next, words);
    ways::approve(world, &reviewer);
}

fn assert_landing_path(world: &World, task: u64, party: u64, step: &Step, over: &[u8]) {
    let path = world.work_path(task, party, None).expect("gallery work path");
    let drawn = path.stops.iter().find(|stop| &stop.step == step).expect("the path draws its conditional stop");
    assert_eq!(drawn.over.as_ref(), over);
    assert_taken(world, task, party, &[task]);
}

#[test]
fn docs_fast_lane_checks_only_the_source_change() {
    let mut world = working_world(DOCS_FAST_LANE);
    assert!(!project_file_rule(&world).ci);

    let (docs, party) = start(&mut world, FIRST_START, b"org/repo at ");
    let (_, next) = produce(&mut world, docs, DOCS, raw::Check::Pending);
    let floor = ways::floor_words(&world);
    review(&mut world, docs, next, &floor);
    ways::landed(&mut world, docs);
    assert_eq!(world.assigned.len(), next + 1, "the docs change shares the floor review");
    // A landed row may retain an observed status even where CI did not gate it.
    let row = change_row(&world, docs);
    assert!(row.ci.is_none_or(|ci| ci.status == Status::Pending), "docs lands without a CI pass");
    let way = row.way_policy.expect("the docs-fast-lane change's own policy");
    assert!(matches!(way.rules.as_ref(), [rule] if rule.unless_only && rule.landing.ci));
    assert_landing_path(&world, docs, party, &Step::Check, b"by path");

    let (source, party) = start(&mut world, SECOND_START, b"org/repo at ");
    let merges = world.merges;
    let (head, next) = produce(&mut world, source, SOURCE, raw::Check::Pending);
    approval_identity::settle(&mut world);
    let row = change_row(&world, source);
    let commit = translate::commit(head);
    assert_eq!(row.change.state, State::Checking { head: commit });
    assert_eq!(world.merges, merges, "pending CI holds the source change");
    goal_landing::status(&mut world, head, raw::Check::Passed);
    review(&mut world, source, next, &floor);
    ways::landed(&mut world, source);
    assert_eq!(world.assigned.len(), next + 1, "the source change shares the floor review");
    assert!(change_row(&world, source).ci.is_some_and(|ci| ci.head == commit && ci.status == Status::Passed));
    assert_landing_path(&world, source, party, &Step::Check, b"by path");
    world.close();
}

#[test]
fn sensitive_paths_only_asks_owners_for_the_named_paths() {
    let mut world = working_world(SENSITIVE_PATHS);
    let mut owners = [AUTHOR, OTHER_OWNER].map(|user| {
        let (person, role) = test_access::core(world.root.test_engine())
            .people
            .role_for_identity(forge_top::user_key(FORGE, user), PROJECT)
            .expect("the project's owner roster");
        assert_eq!(role, people::Role::Owner);
        person
    });

    let (auth, party) = start(&mut world, FIRST_START, b"org/repo at ");
    let merges = world.merges;
    let (_, next) = produce(&mut world, auth, AUTH, raw::Check::Passed);
    let floor = ways::floor_words(&world);
    review(&mut world, auth, next, &floor);
    approve_stock_named_review(&mut world, auth);
    approval_identity::settle(&mut world);
    assert_eq!(world.merges, merges, "review and CI are not owner approvals");
    approval_identity::post_approval(&mut world, auth, AUTHOR);
    assert!(matches!(change_row(&world, auth).change.state, State::Queued { .. }));
    assert_eq!(world.merges, merges, "the first owner's approval is not enough");
    approval_identity::post_approval_read(&mut world, auth, OTHER_OWNER);
    ways::landed(&mut world, auth);
    let mut signed: Vec<_> = change_row(&world, auth).signed.iter().map(|sign| sign.person).collect();
    signed.sort_unstable();
    owners.sort_unstable();
    assert_eq!(signed, owners, "the landing retained both owners' approvals");
    assert_landing_path(&world, auth, party, &Step::Approve, b"by path");

    let (source, party) = start(&mut world, SECOND_START, b"org/repo at ");
    let (_, next) = produce(&mut world, source, SOURCE, raw::Check::Passed);
    review(&mut world, source, next, &floor);
    approve_stock_named_review(&mut world, source);
    ways::landed(&mut world, source);
    assert!(change_row(&world, source).signed.is_empty());
    assert_taken(&world, source, party, &[source]);
    world.close();
}

fn gallery_file(entry: &[u8], path: &[u8]) -> &'static [u8] {
    gallery()
        .iter()
        .find(|row| row.name == entry)
        .expect("gallery entry")
        .files
        .iter()
        .find(|file| file.path == path)
        .expect("gallery file")
        .text
}

#[test]
fn path_gallery_copies_differ_from_stock_only_as_documented() {
    for name in [b"land".as_slice(), HAND_IT_OVER, b"milestone"] {
        let stock = stock_ways().iter().find(|way| way.name == name).expect("stock way");
        let path = [b".temper/ways/", name, b".toml"].concat();
        let copy = read_way(name, gallery_file(DOCS_FAST_LANE, &path)).expect("gallery way");
        let mut expected = read_way(name, stock.text).expect("stock way");
        let mut base_landings = expected.tasks.iter_mut().filter(|recipe| recipe.into == Some(Into::Base)).peekable();
        assert!(base_landings.peek().is_some(), "the stock way has a landing into base");
        for recipe in base_landings {
            assert_eq!(recipe.landing.ci.take(), Some(true), "stock's landing into base sets CI");
        }
        let name = std::str::from_utf8(name).expect("stock way name");
        let omissions = if name == "change" {
            let review =
                expected.tasks.iter_mut().find(|recipe| recipe.name.as_ref() == b"review").expect("stock review");
            assert_eq!(review.max_verdicts.take(), Some(1), "stock Change caps its review at one verdict");
            "CI into base and max_verdicts on Change's review"
        } else {
            "CI into base"
        };
        assert_eq!(copy, expected, "{name} omits only {omissions} (temper/docs/design/protocol/way-gallery.md, 2)");
    }

    let mut stock = work::method_world(
        temper_dir::before_adoption_as(
            &forge_top::user_key(FORGE, AUTHOR),
            forge_top::Mode::Connected,
            None,
            &[],
            temper_engine_domain_forge_change::Way::Queue,
            None,
        ),
        &[],
    );
    assert!(stock.root.forge().file_landing_rules(PROJECT).is_none());
    let rule = stock
        .root
        .forge()
        .landing_rules(PROJECT)
        .into_iter()
        .find(|held| (held.scope, held.number) == (PROJECT, REVIEW_RULE))
        .expect("stock project rule")
        .rule;
    assert!(rule.ci && rule.gates.is_empty());
    stock.close();

    let mut fast_lane = gallery_world(DOCS_FAST_LANE);
    let mut gallery_rule = rule;
    gallery_rule.pattern.last = forge_top::GateLast::Open(Box::default());
    gallery_rule.ci = false;
    gallery_rule.gates = Box::new([forge_top::settings::RuleGate {
        number: 1,
        blocking: true,
        freshness: forge_top::JudgeFreshness::Clean,
    }]);
    assert_eq!(project_file_rule(&fast_lane), &gallery_rule);
    fast_lane.close();
}
