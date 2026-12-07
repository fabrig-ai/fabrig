//! Guards from the home's revision, without a restart (temper/docs/design/domain/forge/guards.md, 7).
use super::approval_identity::{post_approval_read, settle};
use super::light_rules::{approve_way_review, change_row};
use super::ways::{landed, produce, produce_head, until};
use super::*;
use temper_engine_domain_forge_change::{State, Way};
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
    with_base_for_turn(files, false)
}

fn with_base_for_turn(files: &[(&[u8], &[u8])], turn: bool) -> World {
    let mut world = temper_dir::before_adoption_with(
        &forge_top::user_key(1, OWNER),
        forge_top::Mode::Connected,
        None,
        files,
        StoryLimits { person_executor: true, prepare_job: turn, party_requests: Some(12), ..StoryLimits::default() },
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

fn edit(world: &mut World, key: u8, words: &[u8], path: &[u8], contents: &[u8]) -> u64 {
    let (change, producer) = start(world, key, words);
    produce(world, change, &producer, &[(path, contents)], raw::Check::Passed);
    approve_way_review(world, change);
    change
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
    let ordinary = edit(&mut world, 100, b"Ordinary change", EXAMPLE, b"green");
    landed(&mut world, ordinary);

    let (live, producer) = start(&mut world, 101, b"Live change");
    let install = edit(&mut world, 102, b"Install the home rule", LANDING_TOML, HOME_FILE);
    ask_in_force(&mut world, install);
    world.approve_temper_dir(install);
    landed(&mut world, install);
    wait_for_file(&mut world, Some(HOME_FILE));

    produce(&mut world, live, &producer, &[(b"live", b"edit")], raw::Check::Passed);
    approve_way_review(&mut world, live);
    waits_for_owner(&mut world, live);
    post_approval_read(&mut world, live, OWNER);
    landed(&mut world, live);

    let new = edit(&mut world, 103, b"New change", b"new", b"edit");
    waits_for_owner(&mut world, new);
    post_approval_read(&mut world, new, OWNER);
    landed(&mut world, new);

    let released = edit(&mut world, 104, b"Back to stock", EXAMPLE, b"edit");
    waits_for_owner(&mut world, released);
    let remove = remove_file(&mut world);
    approve_way_review(&mut world, remove);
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
    let disable = edit(&mut world, 100, b"Turn sign-off off", LANDING_TOML, &off);
    ask_in_force(&mut world, disable);
    world.approve_temper_dir(disable);
    landed(&mut world, disable);
    wait_for_file(&mut world, Some(&off));

    let (path, contents) = temper_dir::METHOD[0];
    let ways = edit(&mut world, 101, b"Offer a way", path, contents);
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
    let enable = edit(&mut world, 101, b"Turn sign-off on", LANDING_TOML, &on);
    landed(&mut world, enable);
    assert!(change_row(&world, enable).signed.is_empty());
    wait_for_file(&mut world, Some(&on));

    produce(&mut world, live, &producer, &temper_dir::METHOD[..1], raw::Check::Passed);
    approve_way_review(&mut world, live);
    ask_in_force(&mut world, live);
    world.close();
}

#[test]
fn retired_landing_rows_leave_stock_in_force_until_the_home_lands_a_file() {
    use forge_top::settings::{self as s, Value};

    let mut world = with_base_for_turn(&temper_dir::METHOD[1..], true);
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
        (
            4,
            Value::Landing(s::ProjectLanding {
                by: Way::Turn,
                batch: 4,
                temper_dir_sign_off: false,
                ..s::ProjectLanding::default()
            }),
        ),
        (
            5,
            Value::Gates(s::ProjectGates {
                repositories: Box::new([forge_top::RepositoryGates {
                    repository: forge_world::REPO,
                    gates: Box::new([temper_engine_domain_forge_landing::Gate {
                        name: b"legacy".as_slice().into(),
                        workflow: b"legacy.yml".as_slice().into(),
                        blocking: true,
                        base: false,
                        ignored: Box::default(),
                        report: None,
                    }]),
                    tiers: Box::default(),
                }]),
            }),
        ),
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

    let ways = edit(&mut world, 100, b"Offer a way", temper_dir::METHOD[0].0, temper_dir::METHOD[0].1);
    ask_in_force(&mut world, ways);
    world.approve_temper_dir(ways);
    landed(&mut world, ways);
    assert_eq!(change_row(&world, ways).change.way, Way::Queue);

    let turn = b"[landing]\nby = 'turn'\n";
    let install = edit(&mut world, 101, b"Land by turn", LANDING_TOML, turn);
    ask_in_force(&mut world, install);
    world.approve_temper_dir(install);
    landed(&mut world, install);
    wait_for_file(&mut world, Some(turn));
    assert_eq!(world.root.forge().landing_way(PROJECT), Way::Turn, "{:?}", world.root.forge().temper_in_force(PROJECT));
    world.close();
}
