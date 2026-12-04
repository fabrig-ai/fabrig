//! The gallery's rules by path (temper/docs/design/protocol/way-gallery.md, 5).
use super::{PROJECT, SETTINGS, WAYS, assert_taken, gallery_world, project_setting};
use crate::forge_routes::{
    Token, World, approval_identity, engine, forge_top, goal_closes, goal_landing, light_rules::change_row, people,
    raw, reviews::producer_for, translate, ways,
};
use engine::ways::Step;
use forge_top::settings::{Kind, Value};
use jig_domain_core::test_access;
use temper_client_protocol_wire::v1 as wire;
use temper_engine_domain_forge_change::{State, Status};
use temper_protocol_reaches::{Classes, PathSet};
use temper_protocol_ways::{Into, gallery, read_way, stock_ways};

const DOCS_FAST_LANE: &[u8] = b"docs-fast-lane";
const SENSITIVE_PATHS: &[u8] = b"sensitive-paths";
const HAND_IT_OVER: &[u8] = b"change";
const DOCS: &[u8] = b"docs/guide.md";
const AUTH: &[u8] = b"auth/login.rs";
const SOURCE: &[u8] = b"src/lib.rs";
const WORKER: Token = Token::new(7);
const FORGE: u16 = 1;
const AUTHOR: u64 = 7;
const OTHER_OWNER: u64 = 8;
const REVIEW_RULE: u32 = 1;
const AUTH_RULE: u32 = 2;
const CLASSES: u32 = 1;
const AUTH_SET: u8 = 2;
const OWNERS_REQUIRED: u32 = 2; // sensitive-paths asks two owners for auth changes.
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
    assert!(matches!(project_setting(&world, Kind::ProjectRules, REVIEW_RULE), Value::Rule(rule) if !rule.ci));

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
fn the_legacy_sensitive_paths_rule_asks_owners_for_all_changes() {
    let mut world = working_world(SENSITIVE_PATHS);
    let home = world.root.project_temper_revision(PROJECT).expect("gallery home read");
    assert!(!home.files.iter().any(|file| file.path.as_ref() == WAYS));
    assert!(matches!(project_setting(&world, Kind::ProjectRules, AUTH_RULE), Value::Rule(rule)
        if rule.sets.as_ref() == [AUTH_SET]
        && matches!(rule.approvals.as_ref(), [approval] if approval.role == people::Role::Owner.number()
            && approval.people == OWNERS_REQUIRED)));
    assert!(matches!(project_setting(&world, Kind::ProjectClasses, CLASSES), Value::Classes(classes)
        if classes.sets.iter().any(|set| set.number == AUTH_SET && set.name.as_ref() == b"auth")));
    let mut owners = [AUTHOR, OTHER_OWNER].map(|user| {
        let (person, role) = test_access::core(world.root.test_engine())
            .people
            .role_for_identity(forge_top::user_key(FORGE, user), PROJECT)
            .expect("the project's owner roster");
        assert_eq!(role, people::Role::Owner);
        person
    });

    let (auth, party) = start(&mut world, FIRST_START, b"stock at temper-engine ");
    let merges = world.merges;
    let (_, next) = produce(&mut world, auth, AUTH, raw::Check::Passed);
    let floor = ways::floor_words(&world);
    review(&mut world, auth, next, &floor);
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
    assert_landing_path(&world, auth, party, &Step::Approve, b"");

    let (source, party) = start(&mut world, SECOND_START, b"stock at temper-engine ");
    let (_, next) = produce(&mut world, source, SOURCE, raw::Check::Passed);
    review(&mut world, source, next, &floor);
    approval_identity::settle(&mut world);
    assert!(matches!(change_row(&world, source).change.state, State::Queued { .. }));
    approval_identity::post_approval_read(&mut world, source, AUTHOR);
    approval_identity::post_approval_read(&mut world, source, OTHER_OWNER);
    ways::landed(&mut world, source);
    assert_eq!(change_row(&world, source).signed.len(), usize::try_from(OWNERS_REQUIRED).unwrap());
    assert_landing_path(&world, source, party, &Step::Approve, b"");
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

fn decoded_setting(entry: &[u8], kind: Kind, number: u32) -> Value {
    use jig_client::contract::{Setting, SettingEdit, SettingValue};
    use temper_engine_smith::kinds::{Bounds, decode};
    // The ctl decoder delegates to temper-settings-form, then exposes the
    // application record. Decode that record to compare engine types.
    let limits = temper_client_tools::limits::tools();
    let items = temper_client_tools::jig::settings_file::decode(gallery_file(entry, SETTINGS), &limits)
        .expect("gallery settings file");
    let kind = kind.number();
    let setting = Setting::Application { kind, scope: PROJECT, number };
    let item = items.iter().find(|item| item.setting == setting).expect("gallery project setting");
    let SettingEdit::Set(set) = &item.edit else { panic!("gallery sets {setting:?}") };
    let SettingValue::Application(record) = &set.value else { panic!("application setting {setting:?}") };
    let caps = wire::CEILINGS;
    let bounds = Bounds {
        segments: caps.landing_pattern_segments,
        segment_bytes: caps.landing_pattern_segments_item,
        gates: caps.landing_rule_gates,
        approvals: caps.landing_rule_approvals,
    };
    decode(kind, record, &bounds).expect("typed project setting").value
}

#[test]
fn path_gallery_copies_differ_from_stock_only_as_documented() {
    for name in [HAND_IT_OVER, b"milestone"] {
        let stock = stock_ways().iter().find(|way| way.name == name).expect("stock way");
        let path = [b".temper/ways/", name, b".toml"].concat();
        let copy = read_way(name, gallery_file(DOCS_FAST_LANE, &path)).expect("gallery way");
        let mut expected = read_way(name, stock.text).expect("stock way");
        let mut base_landings = expected.tasks.iter_mut().filter(|recipe| recipe.into == Some(Into::Base)).peekable();
        assert!(base_landings.peek().is_some(), "the stock way has a landing into base");
        for recipe in base_landings {
            assert_eq!(recipe.landing.ci.take(), Some(true), "stock's landing into base sets CI");
        }
        assert_eq!(copy, expected, "{:?} omits only CI into base", stock.name);
    }

    let stock = temper_engine_service_stock::stock::forge(&temper_engine_domain_world::forge_routes::box_limits());
    let row = stock
        .iter()
        .find(|row| row.kind == Kind::ProjectRules.number() && row.number == REVIEW_RULE)
        .expect("stock project review rule");
    let Value::Rule(mut rule) = row.value.value.clone() else { panic!("stock project review rule") };
    assert!(rule.ci);
    rule.ci = false;
    assert_eq!(decoded_setting(DOCS_FAST_LANE, Kind::ProjectRules, REVIEW_RULE), Value::Rule(rule));

    let mut classes = Classes::stock();
    let mut sets = classes.sets.into_vec();
    sets.push(PathSet {
        number: AUTH_SET,
        name: b"auth".as_slice().into(),
        patterns: Box::new([b"auth/**".as_slice().into(), b".temper/hooks/**".as_slice().into()]),
    });
    classes.sets = sets.into_boxed_slice();
    assert_eq!(decoded_setting(SENSITIVE_PATHS, Kind::ProjectClasses, CLASSES), Value::Classes(classes));
}
