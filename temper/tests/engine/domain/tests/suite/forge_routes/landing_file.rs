//! Guards from the home's revision, without a restart (temper/docs/design/domain/forge/guards.md, 7).
use super::approval_identity::{post_approval_read, settle};
use super::light_rules::{approve_review_gate, change_row};
use super::ways::{landed, produce, produce_head, until};
use super::*;
use temper_engine_domain_forge::change_way::way_gate_number;
use temper_engine_domain_forge_change::{State, Status, Way};
use temper_engine_domain_world::starting;
use temper_protocol_temper_dir::LANDING_TOML;

const PROJECT: u32 = 1;
const OWNER: u64 = 7; // The connected world signs in as this forge user.
const CHANGE: &[u8] = b"change";
const EXAMPLE: &[u8] = b"ordinary";
// One owner signs in for the whole series of landings on the world's clock.
const SIGN_IN_WINDOW: Duration = Duration::from_secs(7_200);
const HOME_FILE: &[u8] = b"format = 1\n[[rules]]\n\
    pattern = { segments = ['branch'], last = 'open', value = '' }\n\
    enforce = true\nci = true\nup_to_date = true\n\
    gates = [{ number = 1, blocking = true, freshness = 'clean' }]\n\
    approvals = [{ role = 0, people = 1, freshness = 'clean' }]\n";

fn with_stock_rule() -> World {
    with_base(&[])
}

fn with_base(files: &[(&[u8], &[u8])]) -> World {
    landing_world(files, false, false)
}

fn landing_world(files: &[(&[u8], &[u8])], turn: bool, create_branches: bool) -> World {
    let mut world = temper_dir::before_adoption_with(
        &forge_top::user_key(1, OWNER),
        forge_top::Mode::Connected,
        None,
        files,
        StoryLimits {
            person_executor: true,
            create_branches,
            prepare_job: turn,
            party_requests: Some(12),
            ..StoryLimits::default()
        },
        Way::Queue,
        Some(SIGN_IN_WINDOW),
    );
    world.adopt();
    let mut world = temper_dir::restore_adoption(world);
    let bytes = u32::try_from(HOME_FILE.len()).expect("bounded landing file fixture");
    world.fake_env.limits.limits.content_bytes = world.fake_env.limits.limits.content_bytes.max(bytes);
    attach_worker(&mut world);
    world
}

fn attach_worker(world: &mut World) {
    let mut hello = landing::hello_prepare(2);
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("scripted worker hello")
    };
    worker.bounds.message_bytes = world.env.limits.tasks.message_bytes.max(world.env.limits.tasks.result_bytes);
    world.send(hello);
}

fn start(world: &mut World, key: u8, words: &[u8]) -> (u64, engine::Assignment) {
    let mut call = starting::call(Some(CHANGE));
    call.words = words.into();
    call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: None });
    let change = starting::task(world, key, call, CHANGE);
    let producer = questions::next_producer(world, change);
    (change, producer)
}

fn approve_stock_change(world: &mut World, change: u64, explicit_floor: bool) {
    if explicit_floor {
        approve_review_gate(world, change, 1);
    }
    let named = way_gate_number(0);
    approve_review_gate(world, change, named);
    let row = change_row(world, change);
    assert_eq!(row.verdicts.iter().any(|r| r.number == 1 && r.status == Status::Passed), explicit_floor);
}

fn edit(world: &mut World, key: u8, words: &[u8], path: &[u8], contents: &[u8], explicit_floor: bool) -> u64 {
    let (change, producer) = start(world, key, words);
    produce(world, change, &producer, &[(path, contents)], raw::Check::Passed);
    approve_stock_change(world, change, explicit_floor);
    change
}

pub(super) const EVERY_LANDING_REVIEW: &[u8] = br#"format = 1

[[rules]]
pattern = { segments = ["branch"], last = "open", value = "" }
enforce = true
ci = true
up_to_date = true
gates = [{ number = 1, blocking = true, freshness = "clean" }]
"#;

fn hand_land(world: &mut World) -> (u64, u64) {
    const SOURCE: &[u8] = b"docs/handed";
    let base = world.main_tip();
    let head = work::push_source(world, SOURCE, base);
    goal_landing::status(world, head, raw::Check::Passed);
    let request = work::source_request(Some(b"land"), SOURCE, None);
    let answer = work::start_source(world, 100, request);
    let forge_top::WorkOutcome::Started { task, way, .. } = answer else { panic!("start: {answer:?}") };
    assert_eq!(way.as_ref(), b"land");
    (task, head)
}

#[test]
fn stock_land_lands_after_ci_without_a_review() {
    for files in [&[][..], &[(LANDING_TOML, b"[landing]\nby = 'queue'\n".as_slice())][..]] {
        let mut world = landing_world(files, false, true);
        let (task, head) = hand_land(&mut world);
        assert!(change_row(&world, task).change.gates.is_empty());
        landed(&mut world, task);
        let row = change_row(&world, task);
        assert!(row.change.gates.is_empty() && row.verdicts.is_empty() && row.delegate.is_none());
        assert_eq!(row.ci.map(|ci| (ci.head, ci.status)), Some((translate::commit(head), Status::Passed)));
        assert!(world.assigned.is_empty(), "no producer or reviewer was assigned");
        assert_eq!(world.root.deployment().tasks, 1, "only the change task was made");
        world.close();
    }
}

#[test]
fn stock_change_asks_only_its_named_review() {
    use temper_engine_domain_forge_change::Delegate;
    let mut world = with_stock_rule();
    let (task, producer) = start(&mut world, 100, b"Ordinary change");
    let gate = way_gate_number(0);
    let row = change_row(&world, task);
    assert_eq!(row.change.gates.len(), 1);
    assert_eq!(row.change.gates[0].number, gate);
    assert!(row.change.gates[0].blocking);
    let head = produce(&mut world, task, &producer, &[(EXAMPLE, b"green")], raw::Check::Passed);
    until(&mut world, "the named review", |world| {
        change_row(world, task).delegate.and_then(|(child, kind)| match kind {
            Delegate::Gate { number, head: at } => {
                assert_eq!((number, at), (gate, translate::commit(head)));
                Some(child)
            }
            _ => None,
        })
    });
    assert_eq!(world.merges, 0);
    approve_review_gate(&mut world, task, gate);
    landed(&mut world, task);
    let row = change_row(&world, task);
    assert_eq!(row.verdicts.len(), 1);
    assert_eq!((row.verdicts[0].number, row.verdicts[0].head), (gate, translate::commit(head)));
    assert_eq!(world.root.deployment().tasks, 3, "change, producer and one reviewer");
    world.close();
}

#[test]
fn a_home_rule_asks_for_review_on_land() {
    use temper_engine_domain_forge_change::{Delegate, Freshness, Gate, GateKind};
    let mut world = landing_world(&[(LANDING_TOML, EVERY_LANDING_REVIEW)], false, true);
    let (task, head) = hand_land(&mut world);
    assert_eq!(
        change_row(&world, task).change.gates.as_ref(),
        &[Gate { number: 1, kind: GateKind::Agent, blocking: true, freshness: Freshness::Clean, eager: false }]
    );
    until(&mut world, "the home rule's review", |world| {
        let (_, kind) = change_row(world, task).delegate?;
        assert_eq!(kind, Delegate::Gate { number: 1, head: translate::commit(head) });
        Some(())
    });
    settle(&mut world);
    assert_eq!(world.merges, 0, "CI alone cannot land under this rule");
    approve_review_gate(&mut world, task, 1);
    landed(&mut world, task);
    assert_eq!(world.root.deployment().tasks, 2, "change and one reviewer");
    world.close();
}

fn wait_for_file(world: &mut World, body: Option<&[u8]>) {
    let commit = translate::commit(world.main_tip());
    until(world, "the landed home revision", |world| {
        let row = world.root.project_temper_revision(PROJECT)?;
        (row.commit == Some(commit) && row.landing_file() == body).then_some(())
    });
}

fn waits_for_owner(world: &mut World, change: u64) {
    settle(world);
    let panel = world
        .root
        .forge()
        .panel(change, people::ApplicationScope::Project(PROJECT), world.env.wall, &world.env.limits.forge)
        .expect("the awaiting change's panel");
    assert!(!matches!(change_row(world, change).change.state, State::Landed { .. }));
    let [approval] = panel.approvals.as_ref() else { panic!("one approval wait: {:?}", panel.approvals) };
    assert_eq!(approval.required, 1);
    assert_eq!(approval.role, people::Role::Owner.number());
}

fn remove_file(world: &mut World) -> u64 {
    let (change, producer) = start(world, 105, b"Remove the home rule");
    let parent = world.main_tip();
    let files = world.files_with(parent, &[]).into_vec().into_iter().filter(|file| file.path.as_ref() != LANDING_TOML);
    let head =
        fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(parent), None, files.collect(), b"remove")
            .expect("deletion commit");
    produce_head(world, change, &producer, head, Some(raw::Check::Passed));
    change
}

#[test]
fn a_landed_rule_holds_live_and_new_changes_until_approved() {
    let mut world = with_stock_rule();
    let ordinary = edit(&mut world, 100, b"Ordinary change", EXAMPLE, b"green", false);
    landed(&mut world, ordinary);

    let (live, producer) = start(&mut world, 101, b"Live change");
    let install = edit(&mut world, 102, b"Install the home rule", LANDING_TOML, HOME_FILE, false);
    ask_in_force(&mut world, install);
    world.approve_temper_dir(install);
    landed(&mut world, install);
    wait_for_file(&mut world, Some(HOME_FILE));

    produce(&mut world, live, &producer, &[(b"live", b"edit")], raw::Check::Passed);
    approve_stock_change(&mut world, live, true);
    waits_for_owner(&mut world, live);
    post_approval_read(&mut world, live, OWNER);
    landed(&mut world, live);

    let new = edit(&mut world, 103, b"New change", b"new", b"edit", true);
    waits_for_owner(&mut world, new);
    post_approval_read(&mut world, new, OWNER);
    landed(&mut world, new);

    let released = edit(&mut world, 104, b"Back to stock", EXAMPLE, b"edit", true);
    waits_for_owner(&mut world, released);
    let remove = remove_file(&mut world);
    approve_stock_change(&mut world, remove, true);
    waits_for_owner(&mut world, remove);
    post_approval_read(&mut world, remove, OWNER);
    landed(&mut world, remove);
    wait_for_file(&mut world, None);

    landed(&mut world, released);
    world.close();
}

fn home_sign_off(on: bool) -> Box<[u8]> {
    let at = skein_lib::bytes::find(HOME_FILE, b"approvals =").expect("the rule's last line");
    let landing = if on { b"[landing]\nsign_off = true\n".as_slice() } else { b"[landing]\nsign_off = false\n" };
    skein_lib::bytes::concat(&[&HOME_FILE[..at], landing])
}

fn sign_off_base(body: &[u8]) -> World {
    let mut world = with_base(&[(LANDING_TOML, body), temper_dir::METHOD[1], temper_dir::METHOD[2]]);
    wait_for_file(&mut world, Some(body));
    world
}

fn ask_in_force(world: &mut World, change: u64) {
    let ask = until(world, "the owner's ask", |w| {
        let row = change_row(w, change);
        assert!(!matches!(row.change.state, State::Landed { .. }), "landed without the base's required sign-off");
        row.owner_ask
    });
    owner_ask::sign_off_wait(world, change, ask.task);
}

#[test]
fn turning_sign_off_off_requires_an_owner_but_the_next_ways_edit_does_not() {
    let on = home_sign_off(true);
    let off = home_sign_off(false);
    let mut world = sign_off_base(&on);
    let disable = edit(&mut world, 100, b"Turn sign-off off", LANDING_TOML, &off, true);
    ask_in_force(&mut world, disable);
    world.approve_temper_dir(disable);
    landed(&mut world, disable);
    wait_for_file(&mut world, Some(&off));

    let (path, contents) = temper_dir::METHOD[0];
    let ways = edit(&mut world, 101, b"Offer a way", path, contents, true);
    landed(&mut world, ways);
    let row = change_row(&world, ways);
    assert!(row.owner_ask.is_none());
    assert!(row.signed.is_empty());
    world.close();
}

#[test]
fn turning_sign_off_on_holds_a_change_already_waiting_for_its_producer() {
    let on = home_sign_off(true);
    let off = home_sign_off(false);
    let mut world = sign_off_base(&off);
    let (live, producer) = start(&mut world, 100, b"Offer a way");
    let enable = edit(&mut world, 101, b"Turn sign-off on", LANDING_TOML, &on, true);
    landed(&mut world, enable);
    assert!(change_row(&world, enable).signed.is_empty());
    wait_for_file(&mut world, Some(&on));

    produce(&mut world, live, &producer, &temper_dir::METHOD[..1], raw::Check::Passed);
    approve_stock_change(&mut world, live, true);
    ask_in_force(&mut world, live);
    world.close();
}

#[test]
fn retired_landing_rows_leave_stock_in_force_until_the_home_lands_a_file() {
    use forge_top::settings::{self as s, Value};

    let mut world = landing_world(&temper_dir::METHOD[1..], true, false);
    let values = [
        (
            2,
            Value::Rule(s::LandingRule {
                ci: false,
                up_to_date: false,
                gates: Box::default(),
                ..s::stock_project_rule()
            }),
        ),
        (4, Value::Landing),
        (5, Value::Gates),
    ];
    settle(&mut world);
    let rows = values.map(|(kind, value)| Record::Forge {
        row: Box::new(forge_top::Stored::Setting(s::SettingRow {
            key: s::SettingKey { kind, scope: PROJECT, number: 1, slot: s::SettingSlot::Change },
            edit: s::Edit::Set(s::SizedValue { size: temper_engine_smith::kinds::size(&value), value }),
        })),
    });
    world.store.seed(Box::new(rows), Box::default());
    world.restart_same();
    world.until(Until::ForgeReplies);
    attach_worker(&mut world);
    assert_eq!(world.root.forge().landing_way(PROJECT), Way::Queue);
    assert_eq!(world.root.forge().train_batch(forge_world::REPO, b"main"), 1);
    assert!(world.root.forge().temper_dir_sign_off_in_force(PROJECT));
    assert_eq!(
        world.root.forge().landing_rules(PROJECT).iter().find(|r| r.scope == PROJECT).map(|r| &r.rule),
        Some(&s::stock_project_rule())
    );
    assert_eq!(world.root.forge().repository_gates(PROJECT, forge_world::REPO), None);

    let ways = edit(&mut world, 100, b"Offer a way", temper_dir::METHOD[0].0, temper_dir::METHOD[0].1, false);
    ask_in_force(&mut world, ways);
    world.approve_temper_dir(ways);
    landed(&mut world, ways);
    assert_eq!(change_row(&world, ways).change.way, Way::Queue);

    let turn = b"[landing]\nby = 'turn'\n";
    let install = edit(&mut world, 101, b"Land by turn", LANDING_TOML, turn, false);
    ask_in_force(&mut world, install);
    world.approve_temper_dir(install);
    landed(&mut world, install);
    wait_for_file(&mut world, Some(turn));
    assert_eq!(world.root.forge().landing_way(PROJECT), Way::Turn, "{:?}", world.root.forge().temper_in_force(PROJECT));
    world.close();
}
