//! Owner sign-off through the root, jig and the fake forge (temper/docs/design/domain/forge/temper-dir.md, 7).
use super::approval_identity::{adopt_with_identity, box_owner, post_approval, settle};
use super::goal_landing::ended;
use super::light_rules::{change_row, pushed_path_change_after_adoption, pushed_path_change_before_result};
use super::temper_dir::{before_adoption_sized, request_changes, restore_adoption};
use super::*;
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_core::{documents, reads};
use skein_forge::api::{self, Commit};
use temper_engine_domain_forge::change_way::way_gate_number;
use temper_engine_domain_forge_change::{Delegate, Repair, State, Way};

const CI: &[u8] = b".temper/ci.toml";
const CI_BEFORE: &[u8] = b"format = 1\n";
const CI_AFTER: &[u8] = b"format = 1\n# Keep the landing gates.\n";
const CI_WHAT: &str = ".temper/ci.toml, which decides the project's gates and tiers";
const PROJECT: u32 = 1;
const FORGE_OWNER: u64 = 7;

fn owner_key() -> people::IdentityKey {
    forge_top::user_key(1, FORGE_OWNER)
}

fn adopted(owner: &people::IdentityKey, files: &[(&[u8], &[u8])], limits: StoryLimits) -> World {
    // ci.toml must ask even with the general .temper/ guard switched off.
    let limits = StoryLimits { person_executor: true, ..limits };
    let mut world = before_adoption_sized(owner, forge_top::Mode::Connected, Some(false), files, limits)
        .with_sign_in_lifetime(Duration::from_secs(3600));
    adopt_with_identity(&mut world, owner.clone());
    restore_adoption(world)
}

fn ci_change(world: World, content: &[u8]) -> (World, u64, Commit) {
    let (mut world, change, head, _) = pushed_path_change_after_adoption(world, b"main", &[(CI, content)], None);
    settle(&mut world);
    (world, change, translate::commit(head))
}

fn waiting_change() -> (World, u64, Commit) {
    ci_change(adopted(&owner_key(), &[(CI, CI_BEFORE)], StoryLimits::default()), CI_AFTER)
}

fn linked_waiting_change() -> (World, u64, Commit) {
    let mut world = adopted(&owner_key(), &[(CI, CI_BEFORE)], StoryLimits::default());
    approval_identity::seed_person_link(&mut world, &owner_key(), FORGE_OWNER);
    world.restart_same();
    settle(&mut world);
    ci_change(world, CI_AFTER)
}

fn sign_in(world: &World) -> u64 {
    world.signed_in.expect("signed-in person")
}

pub(super) fn person(world: &World, session: u64) -> u64 {
    let key = Key::Core(jig_domain_core::Key::People(people::Key::SignIn(session)));
    let Some(Record::Core(jig_domain_core::Record::People(people::Stored::SignIn { person, .. }))) =
        world.store.rows.get(&key)
    else {
        panic!("durable session")
    };
    *person
}

pub(super) fn act(world: &mut World, sign_in: u64, key: u8, op: Op) -> people::Outcome {
    let replies = world.web_replies.len();
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in, key: [key; 16] },
            people::ApplicationScope::Project(PROJECT),
            op,
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    for _ in 0..200 {
        if let Some(reply) = world.web_replies.get(replies) {
            return match reply {
                people::Reply::Outcome(outcome) => outcome.clone(),
                people::Reply::Refused(why) => people::Outcome::refused(why.clone()),
                _ => panic!("keyed act: {reply:?}"),
            };
        }
        world.tick();
    }
    panic!("keyed act {key} did not answer")
}

pub(super) fn approval(form: &documents::PersonTask) -> Op {
    let documents::ContractLine::Approval { state, .. } = &form.contract else { panic!("approval contract") };
    Op::AnswerPerson {
        task: form.task.number,
        revision: form.revision,
        result: people::PersonResult::Approved { state: state.clone(), words: None },
    }
}

fn take(world: &mut World, task: u64, key: u8) -> Box<documents::PersonTask> {
    assert_eq!(act(world, sign_in(world), key, Op::TakePerson { task }), people::Outcome::PersonTaken { task });
    let form = person_form(world, task);
    assert_eq!(form.taken_by, Some(person(world, sign_in(world))));
    form
}

pub(super) fn approve(world: &mut World, task: u64) {
    let form = take(world, task, 100);
    assert_eq!(act(world, sign_in(world), 101, approval(&form)), people::Outcome::PersonAnswered { task });
    settle(world);
}

// Include ended delegates: counting only live Needs you entries would miss an extra, cancelled ask.
fn asks(world: &World, change: u64) -> Vec<u64> {
    world
        .store
        .rows
        .values()
        .filter_map(|record| {
            let Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row))) =
                record
            else {
                return None;
            };
            (row.requester == tasks::Party::Task(change) && matches!(row.contract, tasks::Contract::Approval { .. }))
                .then_some(row.number)
        })
        .collect()
}

fn needs(world: &mut World, change: u64, head: Commit) -> Box<documents::PersonTask> {
    let row = change_row(world, change);
    let ask = row.owner_ask.unwrap_or_else(|| panic!("one ask at {head:?}: {row:?}"));
    let pull = row.pull.expect("ask's pull request");
    assert_eq!(ask.head, head);
    let read = world.party_read(reads::Read::Inbox {
        group: reads::Group::PersonTasks,
        filter: reads::Filter { project: Some(PROJECT), goal: None },
        from: None,
    });
    let reads::Answer::Page(page) = read else { panic!("owner's Needs you: {read:?}") };
    assert_eq!(
        page.rows
            .iter()
            .filter(|row| matches!(row, reads::PageRow::Inbox(entry)
        if entry.object == documents::InboxObject::PersonTask
            && matches!(&entry.task, documents::TaskLink::Live(chip) if chip.number == ask.task)))
            .count(),
        1
    );
    let form = person_form(world, ask.task);
    assert_eq!(form.requester, tasks::Party::Task(change));
    assert_eq!(form.address, tasks::PersonAddress::Role(0));
    assert!(matches!(&form.contract, documents::ContractLine::Approval { .. }));
    let hex = engine::commit_text(&head);
    let short = core::str::from_utf8(&hex[..12]).expect("short head");
    assert_eq!(form.spec.words.bytes.as_ref(), format!(
        "Approve this change's landing as an owner?\n\n\"Small fix\" touches {CI_WHAT}. Its head is {short}, pull request #{pull}."
    ).as_bytes());
    form
}

pub(super) fn person_form(world: &mut World, task: u64) -> Box<documents::PersonTask> {
    let read = world.party_read(reads::Read::PersonTask { task });
    let reads::Answer::Document(document) = read else { panic!("the ask's form: {read:?}") };
    let documents::Document::PersonTask(form) = *document else { panic!("person task: {document:?}") };
    form
}

pub(super) fn sign_off_wait(world: &mut World, change: u64, ask: u64) -> jig_domain_core::Wait {
    use jig_domain_contract::ops::{Thing, WaitKind, WaitObject};
    use temper_client_protocol_wire::waits::{THING_OWNER_SIGN_OFF, THING_TASK};
    let query = reads::WaitQuery { project: PROJECT, kind: Some(WaitKind::SignOff), party: None, due: None };
    let mut after = None;
    let mut found = Vec::new();
    loop {
        let read = world.party_read(reads::Read::Waits { query, after: after.clone() });
        let reads::Answer::Waits(page) = read else { panic!("project waits: {read:?}") };
        found.extend(page.rows.iter().filter(|row| row.wait.task == change).map(|row| row.wait.clone()));
        let Some(next) = page.after else { break };
        assert_ne!(after.as_ref(), Some(&next), "waits cursor advances");
        after = Some(next);
    }
    let [wait] = found.as_slice() else { panic!("one sign-off wait: {found:?}") };
    assert_eq!(wait.kind, WaitKind::SignOff);
    let WaitObject::Procedure { things, .. } = &wait.object else { panic!("ask wait: {wait:?}") };
    assert_eq!(
        things.as_slice(),
        &[
            Thing { what: THING_OWNER_SIGN_OFF, number: u64::from(PROJECT), owner: None },
            Thing { what: THING_TASK, number: ask, owner: None },
        ]
    );
    wait.clone()
}

fn assert_sign_off_before_ask(world: &mut World, change: u64, ask: u64) {
    use jig_domain_contract::ops::WaitKind;
    let query = reads::WaitQuery { project: PROJECT, kind: None, party: None, due: None };
    let read = world.party_read(reads::Read::Waits { query, after: None });
    let reads::Answer::Waits(page) = read else { panic!("project waits: {read:?}") };
    let sign_off = (change, WaitKind::SignOff);
    let party = (ask, WaitKind::Party);
    let pair: Vec<_> = page
        .rows
        .iter()
        .map(|row| (row.wait.task, row.wait.kind))
        .filter(|key| *key == sign_off || *key == party)
        .collect();
    assert_eq!(pair, [sign_off, party]);
}

fn assert_landed_by(world: &World, change: u64, owner: u64, head: Commit) {
    let row = change_row(world, change);
    assert!(matches!(row.change.state, State::Landed { .. }), "{row:?}");
    assert_eq!(world.merges, 1);
    assert_eq!(row.signed.iter().map(|signed| (signed.person, signed.head)).collect::<Vec<_>>(), [(owner, head)]);
}

pub(super) fn assert_withdrawn(world: &mut World, change: u64, form: &documents::PersonTask, why: &str) {
    let task = form.task.number;
    let ended = goal_landing::ended(world, task).expect("ask ended");
    let tasks::Phase::Ended(tasks::Ending::Cancelled { reason, .. }) = &ended.phase else {
        panic!("ask was not cancelled: {:?}", ended.phase)
    };
    let reason = String::from_utf8_lossy(reason);
    assert!(reason.contains(why), "withdrawal reason: {reason}");
    let outcome = act(world, sign_in(world), 102, approval(form));
    assert!(
        matches!(outcome, people::Outcome::Refused(people::Refused {
        why: people::Why::Refusal(people::Refusal::Ended { how: people::Ending::Cancelled { by: people::Party::Task(by), .. } }),
        ..
    }) if by == change),
        "late answer: {outcome:?}"
    );
}

fn watched_panel(world: &World, watcher: Token) -> &forge_top::Panel {
    &world.panels.iter().rev().find(|(token, _)| *token == watcher).expect("watched change panel").1
}

#[test]
fn a_queued_ci_edit_lands_with_the_owner_who_approved_its_ask() {
    let identity = owner_key();
    let mut world = before_adoption_sized(
        &identity,
        forge_top::Mode::Connected,
        Some(false),
        &[(CI, CI_BEFORE)],
        StoryLimits { person_executor: true, ..StoryLimits::default() },
    )
    .with_sign_in_lifetime(Duration::from_secs(3600))
    .with_settings_owner_configured(&identity, |config| {
        // The project can ask its owner even if the change cannot make a person's task.
        let owner = &mut config.core.seed_projects[0].policy.policy.roles[0].authority;
        owner.delegation.kinds =
            owner.delegation.kinds.iter().copied().filter(|kind| *kind != authority::Executor::Role(0)).collect();
    });
    adopt_with_identity(&mut world, identity);
    let (mut world, change, head) = ci_change(restore_adoption(world), CI_AFTER);
    let row = change_row(&world, change);
    assert!(matches!(row.change.state, State::Queued { .. }) && !row.change.owns_turn, "{row:?}");
    assert_eq!(world.merges, 0);
    assert!(!live_task(&world, change).authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Role(0)));
    let owner = person(&world, sign_in(&world));
    let form = needs(&mut world, change, head);
    assert_eq!(asks(&world, change), [form.task.number]);
    sign_off_wait(&mut world, change, form.task.number);
    assert_sign_off_before_ask(&mut world, change, form.task.number);
    let watcher = Token::new(394);
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in: sign_in(&world),
        subject: documents::Watched::Application {
            scope: people::ApplicationScope::Project(PROJECT),
            connector: 0,
            subject: Token::new(change),
        },
        window: documents::Window { rows: 0, after: None },
    }));
    world.advance_ticks(20);
    assert!(watched_panel(&world, watcher).signed.is_empty());
    world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher }));

    world.held_merge_calls = Some(Vec::new());
    approve(&mut world, form.task.number);
    assert_eq!(world.held_merge_calls.as_ref().unwrap().len(), 1);
    assert_eq!(world.merges, 0);
    let at = change_row(&world, change).owner_signed.expect("recorded answer").at;
    let signed = [forge_top::ChangesSigned { person: owner, head, at, name: None }];
    assert_eq!(watched_panel(&world, watcher).signed.as_ref(), signed);
    let mut delivered = world.panels.len();
    world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher }));

    world.release_merge_calls();
    // A watch sends no further panel until the current delivery is acknowledged.
    for _ in 0..200 {
        world.tick();
        if world.panels.len() != delivered {
            delivered = world.panels.len();
            if matches!(watched_panel(&world, watcher).step, forge_top::PanelStep::Landed { .. }) {
                break;
            }
            world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher }));
        }
    }
    settle(&mut world);
    assert_landed_by(&world, change, owner, head);
    let panel = watched_panel(&world, watcher);
    assert!(matches!(panel.step, forge_top::PanelStep::Landed { .. }), "{panel:?}");
    assert_eq!(panel.signed.as_ref(), signed);
    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher }));
    world.close();
}

#[test]
fn an_open_ask_keeps_its_identity_and_wait_since_through_restart() {
    let (mut world, change, head) = waiting_change();
    let form = needs(&mut world, change, head);
    let before = sign_off_wait(&mut world, change, form.task.number);
    assert_eq!(before.since, change_row(&world, change).owner_ask.expect("linked ask").since);
    world.drain_cut();
    world.restart_same();
    settle(&mut world);
    let restored = needs(&mut world, change, head);
    assert_eq!(restored.task.number, form.task.number);
    assert_eq!(restored.revision, form.revision);
    let after = sign_off_wait(&mut world, change, form.task.number);
    assert_eq!(after.since, before.since);
    assert_eq!(asks(&world, change), [form.task.number]);
    assert_eq!(world.merges, 0);
    approve(&mut world, restored.task.number);
    world.close();
}

#[test]
fn a_forge_approval_withdraws_the_unanswered_owner_ask() {
    let (mut world, change, head) = linked_waiting_change();
    let form = needs(&mut world, change, head);
    let owner = person(&world, sign_in(&world));
    post_approval(&mut world, change, FORGE_OWNER);
    assert_landed_by(&world, change, owner, head);
    assert_withdrawn(&mut world, change, &form, "forge");
    assert_eq!(asks(&world, change), [form.task.number]);
    world.close();
}

fn finish_repair(world: &mut World, change: u64, run: &engine::Assignment) -> Commit {
    let branch = change_row(world, change).branch.clone();
    let head = world.run_push_edit(run, &branch, CI, b"format = 1\n# Revised after review.\n", 2);
    reviews::finish_review(
        world,
        run,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
            connector: 0,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: b"Addressed the review.".as_slice().into(),
        },
    );
    settle(world);
    let head = translate::commit(head);
    let row = change_row(world, change);
    assert!(
        row.change.review_finished(way_gate_number(0), row.spec_revision, head),
        "the named review stays finished at the repaired head"
    );
    head
}

#[test]
fn a_repaired_head_replaces_the_unanswered_ask() {
    let (mut world, change, head) = linked_waiting_change();
    let original = needs(&mut world, change, head);
    let assigned = world.assigned.len();
    request_changes(&mut world, change);
    let repair = reviews::next_assignment(&mut world, assigned);
    assert_eq!(change_row(&world, change).delegate, Some((repair.task, Delegate::Repair(Repair::Review { head }))));
    let new_head = finish_repair(&mut world, change, &repair);
    assert_ne!(new_head, head);
    let renewed = needs(&mut world, change, new_head);
    assert_ne!(renewed.task.number, original.task.number);
    assert_ne!(renewed.contract, original.contract);
    assert_withdrawn(&mut world, change, &original, "head");
    assert_eq!(world.merges, 0);
    assert_eq!(asks(&world, change).len(), 2);
    approve(&mut world, renewed.task.number);
    world.close();
}

const ALPHA: &[u8] = b"[[gates]]\nname = 'alpha'\nworkflow = 'alpha.yml'\nblocking = true\n";
const BETA: &[u8] = b"[[gates]]\nname = 'beta'\nworkflow = 'beta.yml'\nblocking = true\n";

fn assert_gates(world: &World, name: &[u8]) {
    let gates = world.root.inspection_repository_gates(PROJECT, forge_world::REPO).expect("file's gates in force");
    assert_eq!(gates.gates.iter().map(|gate| gate.name.as_ref()).collect::<Vec<_>>(), [name]);
}

#[test]
fn an_owner_without_a_forge_account_lands_a_ci_edit_and_its_gates() {
    let world = adopted(
        &box_owner(),
        &[
            (CI, ALPHA),
            (b".forgejo/workflows/alpha.yml", b"on: workflow_dispatch\n"),
            (b".forgejo/workflows/beta.yml", b"on: workflow_dispatch\n"),
        ],
        StoryLimits::default(),
    );
    let owner = person(&world, sign_in(&world));
    assert!(!world.store.rows.values().any(|record| matches!(record,
        Record::Forge { row } if matches!(row.as_ref(), forge_top::Stored::PersonLink(link) if link.person == owner))));
    assert_gates(&world, b"alpha");
    let (mut world, change, head) = ci_change(world, BETA);
    let form = needs(&mut world, change, head);
    approve(&mut world, form.task.number);
    assert_landed_by(&world, change, owner, head);
    assert_gates(&world, b"beta");
    let revision = world.root.forge().repository_revision(forge_world::REPO).expect("landed CI revision");
    assert_eq!(revision.ci(), Some(BETA));
    assert_eq!(revision.number, 2);
    world.close();
}

fn dispatches(world: &World) -> Vec<&[u8]> {
    world
        .writes
        .iter()
        .filter_map(|write| match write {
            api::Write::Dispatch { workflow, .. } => Some(workflow.as_ref()),
            _ => None,
        })
        .collect()
}

fn turn_change(world: World, key: u8, path: &[u8]) -> (World, u64) {
    let (mut world, change, _, _, result) =
        super::light_rules::pushed_path_change_with_key(world, key, b"main", &[(path, b"change")], None, None);
    world.send(result);
    super::light_rules::approve_way_review(&mut world, change);
    (world, change)
}

fn alpha_and_beta(world: &mut World) {
    world.fake_env.limits.limits.workflows = 2;
    world.fake_env.limits.limits.files = 8;
    world.fake_env.limits.limits.commits = 32;
    world.fake_env.limits.limits.branches = 8;
    let workflows = [b"alpha.yml".as_slice(), b"beta.yml"].map(|name| raw::Workflow {
        fails: Box::new([]),
        flaky: Box::new([]),
        report: None,
        select: None,
        file: name.into(),
        jobs: Box::new([b"proof".as_slice().into()]),
        requirements: Box::new([]),
        latency_min: Duration::from_secs(30),
        latency_max: Duration::from_secs(30),
        silent: 0,
        passes: 1_000,
        cue: None,
    });
    super::approval_identity::forge_with_workflows(world, Box::new(workflows));
    fake::grant(&mut world.fake, b"org/repo", 2, raw::Permission::Write);
    for (path, body) in [
        (CI, ALPHA),
        (temper_protocol_temper_dir::LANDING_TOML, b"[landing]\nby = 'turn'\nsign_off = false\n"),
        (b".forgejo/workflows/alpha.yml", b"on: workflow_dispatch\n"),
        (b".forgejo/workflows/beta.yml", b"on: workflow_dispatch\n"),
    ] {
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", path, body, 1)
            .expect("seed the checks before adopting");
    }
}

#[test]
fn a_live_landing_keeps_alpha_while_the_next_takes_beta() {
    let owner = box_owner();
    let mut world = before_adoption_sized(
        &owner,
        forge_top::Mode::Connected,
        Some(false),
        &[],
        StoryLimits { turn: true, person_executor: true, ..StoryLimits::default() },
    )
    .with_sign_in_lifetime(Duration::from_secs(3600));
    alpha_and_beta(&mut world);
    adopt_with_identity(&mut world, owner);
    settle(&mut world);
    assert_gates(&world, b"alpha");
    let (mut world, first) = turn_change(world, 92, b"first");
    for _ in 0..2_400 {
        world.tick();
        if dispatches(&world).contains(&b"alpha.yml".as_slice()) {
            break;
        }
    }
    assert_eq!(dispatches(&world), [b"alpha.yml".as_slice()]);
    let rows = super::landing::landing_rows(&world);
    let [live] = rows.as_slice() else { panic!("one live landing") };
    assert_eq!(live.landing.phase, forge_top::LandingPhase::Proving);
    let landing = live.landing.task;

    let tip = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", CI, BETA, 7)
        .expect("an outside push to main");
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: api::Hint {
            repository: forge_world::REPO,
            change: api::Change::Branch(b"main".as_slice().into()),
            key: None,
        },
    })));
    for _ in 0..2_400 {
        world.tick();
        if world
            .root
            .forge()
            .checks_revision(forge_world::REPO)
            .is_some_and(|revision| revision.commit == translate::commit(tip))
        {
            break;
        }
    }
    assert_gates(&world, b"beta");
    assert!(ended(&world, landing).is_none(), "the new checks took effect in flight");
    for _ in 0..2_400 {
        if ended(&world, landing).is_some() && ended(&world, first).is_some() {
            break;
        }
        world.tick();
    }
    let rows = super::landing::landing_rows(&world);
    let [live] = rows.as_slice() else { panic!("the first landing stayed in its train: {rows:?}") };
    assert_eq!(live.landing.phase, forge_top::LandingPhase::Landed, "{live:?}");
    assert_eq!(live.landing.task, landing);
    assert!(ended(&world, first).is_some());
    let old = dispatches(&world).len();
    assert!(dispatches(&world).iter().all(|workflow| *workflow == b"alpha.yml"));

    let (mut world, second) = turn_change(world, 93, b"second");
    for _ in 0..2_400 {
        if ended(&world, second).is_some() {
            break;
        }
        world.tick();
    }
    assert!(ended(&world, second).is_some());
    assert_eq!(&dispatches(&world)[old..], [b"beta.yml".as_slice()]);
    world.close();
}

fn sam_sign_in(world: &mut World) -> u64 {
    let owner = world.signed_in.take().expect("owner session");
    world.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(103)),
        identity: people::Identity {
            key: forge_top::user_key(1, 3),
            login: b"sam".as_slice().into(),
            name: b"Sam".as_slice().into(),
        },
    }));
    world.until(Until::SignedIn);
    world.signed_in.replace(owner).expect("Sam's session")
}

pub(super) fn set_roles(world: &mut World, session: u64, key: u8, holdings: Box<[people::Holding]>) {
    assert_eq!(act(world, session, key, Op::SetRoles { holdings }), people::Outcome::RolesSet { project: PROJECT });
}

fn seed_roles(world: &mut World, holdings: Box<[people::Holding]>) {
    world.drain_cut();
    world.store.seed(
        Box::new([Record::Core(jig_domain_core::Record::People(people::Stored::Roles { project: PROJECT, holdings }))]),
        Box::new([]),
    );
    world.restart_same();
    settle(world);
}

#[test]
fn a_maintainer_cannot_take_the_ask_and_the_owners_refusal_repairs() {
    const WORDS: &[u8] = b"Retain the gate for releases, please.";
    let mut world =
        adopted(&owner_key(), &[(CI, CI_BEFORE)], StoryLimits { collaborator_roles: true, ..StoryLimits::default() });
    let maintainer = sam_sign_in(&mut world);
    let session = sign_in(&world);
    let owner = person(&world, session);
    let sam = person(&world, maintainer);
    seed_roles(
        &mut world,
        Box::new([
            people::Holding { person: owner, role: people::Role::Owner },
            people::Holding { person: sam, role: people::Role::Maintainer },
        ]),
    );
    assert_eq!(
        jig_domain_core::test_access::core(world.root.test_engine()).people.role(sam, PROJECT),
        Some(people::Role::Maintainer)
    );
    let (mut world, change, head) = ci_change(world, CI_AFTER);
    let form = needs(&mut world, change, head);
    let task = form.task.number;
    let taken = act(&mut world, maintainer, 104, Op::TakePerson { task });
    assert!(
        matches!(
            taken,
            people::Outcome::Refused(people::Refused { why: people::Why::Refusal(people::Refusal::Unknown), .. })
        ),
        "maintainer's take: {taken:?}"
    );
    assert_eq!(person_form(&mut world, task).taken_by, None);
    let form = take(&mut world, task, 108);
    let before = world.assigned.len();
    let sign_in = sign_in(&world);
    let outcome = act(
        &mut world,
        sign_in,
        105,
        Op::AnswerPerson {
            task,
            revision: form.revision,
            result: people::PersonResult::Failure { reason: WORDS.into() },
        },
    );
    assert_eq!(outcome, people::Outcome::PersonAnswered { task });
    let repair = reviews::next_assignment(&mut world, before);
    assert_eq!(change_row(&world, change).delegate, Some((repair.task, Delegate::Repair(Repair::Owner { head }))));
    let brief = repair
        .sections
        .iter()
        .find(|section| section.kind == engine::BriefKind::Core(jig_domain_brief::Core::Task))
        .expect("repair's task brief");
    let engine::BriefBody::Text(brief) = &brief.body else { panic!("repair brief: {brief:?}") };
    let brief = core::str::from_utf8(brief).expect("repair brief text");
    let hex = engine::commit_text(&head);
    let short = core::str::from_utf8(&hex[..12]).expect("short head");
    let words = core::str::from_utf8(WORDS).expect("owner words");
    assert!(
        brief.contains(&format!(
            "An owner of the project asked for changes to this landing in temper, at {short}:\n{words}\n"
        )),
        "{brief}"
    );
    let new_head = finish_repair(&mut world, change, &repair);
    assert_ne!(new_head, head);
    let renewed = needs(&mut world, change, new_head);
    assert_ne!(renewed.task.number, task);
    assert_eq!(asks(&world, change).len(), 2);
    assert_eq!(world.merges, 0);
    approve(&mut world, renewed.task.number);
    world.close();
}

#[test]
fn a_turn_member_does_not_join_until_its_owner_approves() {
    let world = adopted(&owner_key(), &[(CI, CI_BEFORE)], StoryLimits { turn: true, ..StoryLimits::default() });
    let (mut world, change, head) = ci_change(world, CI_AFTER);
    assert_eq!(change_row(&world, change).change.way, Way::Turn);
    let row = change_row(&world, change);
    goal_landing::pass_landing_ci(&mut world, &row, head);
    settle(&mut world);
    let form = needs(&mut world, change, head);
    sign_off_wait(&mut world, change, form.task.number);
    assert!(landing::landing_rows(&world).is_empty(), "the member holds no turn slot");
    assert_eq!(world.merges, 0);
    approve(&mut world, form.task.number);
    prepared_landing::landed(&mut world, change);
    assert!(
        landing::landing_rows(&world).iter().any(|row| row
            .landing
            .members
            .iter()
            .any(|member| member.change == change))
    );
    assert_eq!(world.merges, 1);
    world.close();
}

#[test]
fn a_project_without_an_owner_holds_until_a_person_owns_it_and_releases() {
    let world =
        adopted(&owner_key(), &[(CI, CI_BEFORE)], StoryLimits { collaborator_roles: true, ..StoryLimits::default() });
    let (mut world, change, head, _, result) =
        pushed_path_change_before_result(world, b"main", &[(CI, CI_AFTER)], None, None);
    let head = translate::commit(head);
    let owner = person(&world, sign_in(&world));
    let session = sign_in(&world);
    set_roles(&mut world, session, 107, Box::new([people::Holding { person: owner, role: people::Role::Maintainer }]));
    world.send(result);
    light_rules::approve_way_review(&mut world, change);
    settle(&mut world);
    let row = change_row(&world, change);
    let State::Held { hold, .. } = row.change.state else { panic!("hold instead of an ask: {row:?}") };
    let name =
        jig_domain_core::test_access::core(world.root.test_engine()).project_name(PROJECT).expect("project name");
    assert_eq!(hold.words.as_ref(), format!(
        "no person owns project {name}, so no one can sign this change's landing, which touches {CI_WHAT}; make a person its owner, then release"
    ).as_bytes());
    assert_eq!(asks(&world, change), [] as [u64; 0]);
    assert_eq!(world.merges, 0);
    // Install the new roster at a committed cut, then release through the owner's real entrance.
    seed_roles(&mut world, Box::new([people::Holding { person: owner, role: people::Role::Owner }]));
    assert!(asks(&world, change).is_empty(), "making an owner alone does not release the hold");
    let revision = live_task(&world, change).revisions.hold;
    let sign_in = sign_in(&world);
    assert_eq!(
        act(&mut world, sign_in, 106, Op::Release { task: change, revision, again: None }),
        people::Outcome::Released { task: change }
    );
    settle(&mut world);
    let form = needs(&mut world, change, head);
    assert_eq!(asks(&world, change), [form.task.number]);
    approve(&mut world, form.task.number);
    world.close();
}

#[test]
fn a_truncated_comparison_outside_temper_lands_without_an_ask() {
    const FILES: u32 = 18;
    let mut world = before_adoption_sized(
        &owner_key(),
        forge_top::Mode::Connected,
        Some(true),
        &[(CI, CI_BEFORE)],
        StoryLimits {
            forge_files: Some(FILES + 4),
            forge_commits: Some(32),
            forge_rows: Some(8),
            ..StoryLimits::default()
        },
    );
    adopt_with_identity(&mut world, owner_key());
    let world = restore_adoption(world);
    let paths: Vec<_> = (0..FILES).map(|file| format!("src/file{file:02}").into_bytes()).collect();
    let edits: Vec<_> = paths.iter().map(|path| (path.as_slice(), b"new\n".as_slice())).collect();
    let (mut world, change, head, base) = pushed_path_change_after_adoption(world, b"main", &edits, None);
    let comparison = world.external(1, raw::Op::Read(raw::Read::Compare { base, head, page: 1, limit: 8 }));
    let asked = skein_forge::api::Op::Read(skein_forge::api::Read::Compare {
        before: translate::commit(base),
        after: translate::commit(head),
    });
    let Ok(skein_forge::api::Answer::Compare { changed, files, .. }) =
        translate::answer(&asked, comparison, &world.env.limits.forge.client)
    else {
        panic!("a bounded comparison")
    };
    assert_eq!(changed, u64::from(FILES));
    assert!(files.len() < edits.len());
    settle(&mut world);
    let row = change_row(&world, change);
    assert!(matches!(row.change.state, State::Landed { .. }), "state: {:?}", row.change.state);
    assert_eq!(world.merges, 1);
    assert_eq!(row.signed.as_ref(), [] as [forge_top::SignOff; 0]);
    assert_eq!(asks(&world, change), [] as [u64; 0]);
    world.close();
}
