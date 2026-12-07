//! Stock starts across a reopen (temper/docs/design/protocol/configuration/stock.md, 2).
use super::*;
use jig_domain_core::{settings, test_access};
use temper_client_protocol_wire::v1 as wire;
use temper_engine_domain::{ApplicationAnswer, ways::work::WorkFrom};
use temper_engine_domain_world::kinds;

const PROJECT: u32 = 1;
const STOCK_POLICY: u32 = 1;
const CONNECTOR: u16 = 1;
const REPO: &[u8] = b"org/repo";
const MAIN: &[u8] = b"main";
const LANDING: &[u8] = b"release";
const SOURCE: &[u8] = b"docs/pushed";
const BRANCH_ROOM: u32 = 16; // Same room as the written-change world.
const CREATE_BRANCH: u16 = 9;
const OWNER: u64 = 7; // The written-change world's settings owner.
const REFUSED: u8 = 110;
const START: u8 = 111;
const IMPLEMENTER: u32 = 2;
const CHAT: u32 = 17;
const CHANGE: u32 = 2;
const MEMBER: u64 = 2; // The fake forge's Write collaborator, seeded as Member at adoption.
const NARROW: u8 = 109;
const MEMBER_SIGN_IN: Token = Token::new(108);

#[derive(Clone, Copy, Debug)]
enum Store {
    Fresh,
    Reopened,
    Upgraded,
}

const STORES: [Store; 3] = [Store::Fresh, Store::Reopened, Store::Upgraded];

fn stock_home(store: Store, landing: &[u8]) -> World {
    let mut world = written::unadopted_write_world(Some(BRANCH_ROOM));
    if let Store::Upgraded = store {
        world = world
            .with_settings_owner_configured(&forge_top::user_key(forge_world::REPO.forge, OWNER), before_copy_and_save);
    }
    world.declare_settings_kinds();
    world.adopt_landing(landing);
    ways::until(&mut world, "the adopted home is read", |world| {
        world.root.project_temper_revision(PROJECT).filter(|row| row.number > 0).map(|_| ())
    });
    world.work_answers = Some(Vec::new());
    world
}

/// Write the older stock delegation lists through bootstrap, not edits to a live store.
fn before_copy_and_save(config: &mut engine::Config) {
    const ADDED: &[authority::Executor] = &[
        authority::Executor::Charter(CHAT),
        authority::Executor::Job(forge_top::FINISH_KIND),
        authority::Executor::Job(forge_top::HEAD_KIND),
        authority::Executor::Job(forge_top::WRITE_KIND),
        authority::Executor::Procedure(forge_top::PUBLISH_WAYS_CODE),
        authority::Executor::Job(forge_top::PUBLISH_WAYS_KIND),
    ];
    fn remove_added(kinds: &mut Box<[authority::Executor]>) {
        *kinds = kinds.iter().copied().filter(|kind| !ADDED.contains(kind)).collect();
    }
    let defaults = &mut config.core.defaults;
    remove_added(&mut defaults.rules.ceiling.delegation.kinds);
    remove_added(&mut defaults.brought);
    let policy = defaults.policies.get_mut(&STOCK_POLICY).expect("stock policy");
    remove_added(&mut policy.policy.ceiling.delegation.kinds);
    for role in &mut policy.policy.roles {
        remove_added(&mut role.authority.delegation.kinds);
    }
    let [project] = config.core.seed_projects.as_mut() else { panic!("one seeded project") };
    project.policy = policy.clone();
}

fn open(world: &mut World, store: Store) {
    match store {
        Store::Fresh => return,
        Store::Reopened => {
            world.drain_cut();
            world.restart_same();
        }
        Store::Upgraded => {
            world.drain_cut();
            world.restart_with_delegation_defaults(&goal_branch::stock_defaults());
        }
    }
    world.renew_sign_in();
}

fn narrow_member(world: &mut World, restrict: impl FnOnce(&mut authority::Authority)) {
    let core = test_access::core(world.root.test_engine());
    let mut policy = core.settings.current().policy(STOCK_POLICY).expect("stock policy").clone();
    policy.policy = core.authority.policy(PROJECT).expect("adopted project's policy").clone();
    let role =
        policy.policy.roles.iter_mut().find(|role| role.number == people::Role::Member.number()).expect("member");
    restrict(&mut role.authority);
    let revision = world.root.settings_revision();
    world.send(kinds::change(
        world.signed_in.expect("owner session"),
        revision,
        NARROW,
        Box::new([settings::Item {
            setting: settings::Setting::ProjectPolicy { project: PROJECT },
            edit: settings::Edit::Set(settings::Value::Policy(Box::new(policy))),
        }]),
    ));
    world.until(Until::Ready);
    assert_eq!(world.root.settings_revision(), revision + 1, "member's narrower policy: {:?}", world.web_replies);
}

fn no_delegation_for_member(world: &mut World) {
    // The member can request creation, but has no executor to delegate. Stock brings no executors to an empty list.
    narrow_member(world, |held| held.delegation.kinds = Box::new([]));
}

fn sign_in_member(world: &mut World) {
    world.signed_in = None;
    world.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(MEMBER_SIGN_IN),
        identity: people::Identity {
            key: forge_top::user_key(forge_world::REPO.forge, MEMBER),
            login: b"collaborator".as_slice().into(),
            name: b"Collaborator".as_slice().into(),
        },
    }));
    world.until(Until::SignedIn);
}

#[test]
fn a_member_cannot_change_the_status_agent_switch() {
    let mut world = stock_home(Store::Fresh, MAIN);
    assert_member_cannot_enable_status_agent(&mut world);
}

pub(super) fn assert_member_cannot_enable_status_agent(world: &mut World) {
    const KEY: u8 = 107;
    let owner = world.signed_in;
    sign_in_member(world);
    let revision = world.root.settings_revision();
    let item = kinds::status_agent_on(PROJECT);
    world.send(kinds::change(world.signed_in.expect("member session"), revision, KEY, Box::new([item])));
    world.until(Until::Ready);
    assert_eq!(
        world.web_replies.last(),
        Some(&people::Reply::Outcome(people::Outcome::refused(people::Refusal::Role {
            held: Some(people::Role::Member),
        })))
    );
    assert_eq!(world.root.settings_revision(), revision);
    world.signed_in = owner;
}

#[track_caller]
fn denied(world: &mut World, lacking: people::Lack, start: impl FnOnce(&mut World) -> ApplicationAnswer) {
    sign_in_member(world);
    let before = (world.root.deployment().tasks, world.writes.len());
    let answer = start(world);
    let ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::CoreRefused(people::Refusal::Authority {
        lacking: reason,
        ..
    })) = answer
    else {
        panic!("expected a typed authority refusal: {answer:?}")
    };
    assert_eq!(reason, lacking);
    world.until(Until::Ready);
    assert_eq!((world.root.deployment().tasks, world.writes.len()), before, "no task or forge write on refusal");
}

fn hand_in(store: Store, narrow: bool) -> (World, u64, engine::StartWork) {
    let mut world = stock_home(store, LANDING);
    if narrow {
        no_delegation_for_member(&mut world);
    }
    let base = world.fake.branch(REPO, LANDING).expect("landing branch");
    let head = work::push_source(&mut world, SOURCE, base);
    open(&mut world, store);
    let request = engine::StartWork { from: Some(WorkFrom { branch: SOURCE.into(), at: None }), ..work::call(None) };
    (world, head, request)
}

#[test]
fn stock_branch_hand_in_opens_the_pushed_head_after_restore() {
    for store in STORES {
        let (mut world, head, request) = hand_in(store, false);
        let (task, source, ignored) = work::started(work::start(&mut world, START, request), b"land");
        assert!(source.starts_with(b"stock at temper-engine ") && ignored.is_empty(), "{store:?}");
        let root = live_task(&world, task);
        assert_eq!((root.root, root.recipe.as_deref()), (task, Some(b"land".as_slice())), "{store:?}");
        let change = ways::until(&mut world, "the branch hand-in opens a pull", |world| {
            let row = world.store.change(task)?;
            row.pull.map(|_| row)
        });
        assert_eq!(change.repository, forge_world::REPO);
        assert_eq!(change.base.as_ref(), LANDING);
        assert_eq!(change.opened_source.expect("the handed source").branch.as_ref(), SOURCE);
        assert_eq!(world.fake.branch(REPO, &change.branch), Some(head));
        assert_eq!(world.fake.branch(REPO, SOURCE), Some(head), "hand-in does not write the person's branch");
        assert!(world.assigned.is_empty(), "no producing agent");
        world.close();
    }
}

#[test]
fn stock_hand_in_still_refuses_a_member_without_change_delegation() {
    let (mut world, _, request) = hand_in(Store::Reopened, true);
    denied(
        &mut world,
        people::Lack::TaskKind {
            executor: Some(people::TaskExecutor::Procedure { connector: CONNECTOR, code: CHANGE }),
        },
        |world| work::start(world, REFUSED, request),
    );
    world.close();
}

fn grant_shell(world: &mut World) {
    let mut overlay = settings::Overlay::empty();
    overlay.shell = Some(true);
    per_wake::apply(
        world,
        Box::new([settings::Item {
            setting: settings::Setting::Charter(IMPLEMENTER),
            edit: settings::Edit::Set(settings::Value::Overlay(Box::new(overlay))),
        }]),
    );
}

#[test]
fn stock_copy_chat_gets_the_kept_shell_grant_after_restore() {
    for store in STORES {
        let mut world = stock_home(store, MAIN);
        grant_shell(&mut world);
        open(&mut world, store);
        work::copies::host_stock(&mut world);
        let (task, _, _) = work::started(work::begin_chat(&mut world, START, work::copies::chat_request()), b"chat");
        let run = work::copies::first_turn(&mut world, task);
        assert_eq!(run.charter, CHAT, "{store:?}");
        let [home] = run.workspace.repositories.as_ref() else { panic!("one home checkout: {store:?}") };
        let copy = home.copy.as_ref().expect("the chat's copy, not a goal workspace");
        let kept = world.root.forge().copy(task).expect("its own copy record");
        assert_eq!(home.provider, forge_world::REPO);
        assert_eq!(copy.offer.as_ref(), format!("temper/{task}/o{task}").as_bytes());
        let offer_head = world.fake.branch(REPO, &copy.offer).expect("the chat's offer branch");
        assert_eq!(translate::commit(offer_head), kept.offer_head);
        assert!(home.delivers && home.landing.is_none());
        // Smith offers both shell and job from this same grant.
        assert!(temper_engine_smith::charter(&run).grants.tools.shell, "{store:?}");
        world.close();
    }
}

#[test]
fn stock_copy_chat_still_refuses_a_member_without_chat_delegation() {
    let store = Store::Reopened;
    let mut world = stock_home(store, MAIN);
    grant_shell(&mut world);
    no_delegation_for_member(&mut world);
    open(&mut world, store);
    denied(
        &mut world,
        people::Lack::TaskKind { executor: Some(people::TaskExecutor::Agent { charter: CHAT }) },
        |world| work::begin_chat(world, REFUSED, work::copies::chat_request()),
    );
    world.close();
}

#[test]
fn stock_save_starts_its_written_change_after_restore() {
    const WAYS: &[u8] = b".temper/ways.toml";
    for store in STORES {
        let mut world = stock_home(store, MAIN);
        open(&mut world, store);
        let tip = world.fake.branch(REPO, MAIN).expect("landing tip");
        let task = written::open(&written::apply(&mut world, START, &written::first()));
        let job = written::written_job(&mut world, task, tip, false);
        let request = written::assigned_request(&world, task, &job);
        assert_eq!(request.message.as_ref(), b"Add .temper/ with your ways", "{store:?}");
        let ways = request.files.iter().find(|file| file.path.as_ref() == WAYS).expect("ways file is written");
        assert_eq!(ways.text.as_ref(), b"offer = [\"change\"]\ndefault = \"change\"\n");
        let row = world.store.change(task).expect("the written change");
        assert_eq!(row.base.as_ref(), MAIN);
        assert!(row.opened_source.is_none());
        world.close();
    }
}

#[test]
fn stock_save_still_refuses_a_member_without_a_branch_grant() {
    let store = Store::Reopened;
    let mut world = stock_home(store, MAIN);
    narrow_member(&mut world, |held| {
        held.grants = held.grants.iter().filter(|grant| grant.kind != CREATE_BRANCH).cloned().collect();
    });
    open(&mut world, store);
    let save: wire::Requesting = written::first();
    denied(&mut world, people::Lack::Grant { kind: CREATE_BRANCH }, |world| written::apply(world, REFUSED, &save));
    world.close();
}
