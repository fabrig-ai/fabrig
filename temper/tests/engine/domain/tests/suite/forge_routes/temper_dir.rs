//! The root maps owners' reviews for `.temper/` independently of landing rules.
use super::approval_identity::{
    adopt_with_identity, box_owner, forge_with_only_temper, post_approval_read, seed_person_link, seed_repository,
    settle,
};
use super::light_rules::{change_row, pushed_path_change_after_adoption, pushed_path_change_before_result};
use super::*;
use jig_domain_core::{AtBound, Bound, WaitKind, WaitObject, reads};
use skein_forge::api::{Commit, Read};
use skein_lib::Wall;
use temper_engine_domain_forge_change::{Repair, State, Way};

const PROJECT: u32 = 1; // The settings owner's project in the forge world.

// Exercise sign-off on a method that passes the judgement (temper/docs/design/protocol/way-file.md, 2 and 9).
pub(super) const METHOD: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['pair']\n"),
    (
        b".temper/ways/pair.toml",
        b"headline = 'Plan a change'\nstart = 'plan'\n[tasks.plan]\nexecutor = { agent = 'planner' }\n",
    ),
    (b".temper/charters/planner.md", b"+++\nsettings = 'implementer'\n+++\nPlan the change.\n"),
];

fn world_with_sign_off(sign_off: bool) -> World {
    world(forge_top::Mode::Connected, Some(sign_off))
}

fn world(mode: forge_top::Mode, sign_off: Option<bool>) -> World {
    world_with_files(mode, sign_off, &[])
}

fn world_with_files(mode: forge_top::Mode, sign_off: Option<bool>, files: &[(&[u8], &[u8])]) -> World {
    let mut world = before_adoption(mode, sign_off, files);
    world.adopt();
    restore_adoption(world)
}

pub(super) fn restore_adoption(mut world: World) -> World {
    world.until(Until::ForgeReplies);
    world.restart_same();
    world.until(Until::ForgeReplies);
    world.forge_reads = Some(Vec::new());
    world
}

fn before_adoption(mode: forge_top::Mode, sign_off: Option<bool>, files: &[(&[u8], &[u8])]) -> World {
    before_adoption_as(&forge_top::user_key(1, 7), mode, sign_off, files, Way::Queue, None)
}

pub(super) fn before_adoption_as(
    owner: &people::IdentityKey,
    mode: forge_top::Mode,
    sign_off: Option<bool>,
    files: &[(&[u8], &[u8])],
    way: Way,
    figure: Option<Duration>,
) -> World {
    before_adoption_with(
        owner,
        mode,
        sign_off,
        files,
        StoryLimits { person_executor: true, turn: way == Way::Turn, ..StoryLimits::default() },
        way,
        figure,
    )
}

pub(super) fn before_adoption_sized(
    owner: &people::IdentityKey,
    mode: forge_top::Mode,
    sign_off: Option<bool>,
    files: &[(&[u8], &[u8])],
    limits: StoryLimits,
) -> World {
    let way = if limits.turn { Way::Turn } else { Way::Queue };
    before_adoption_with(owner, mode, sign_off, files, limits, way, None)
}

pub(super) fn before_adoption_with(
    owner: &people::IdentityKey,
    mode: forge_top::Mode,
    sign_off: Option<bool>,
    files: &[(&[u8], &[u8])],
    limits: StoryLimits,
    way: Way,
    figure: Option<Duration>,
) -> World {
    let mut world = World::configured_limits(
        true,
        true,
        true,
        1000,
        Gate::default(),
        None,
        StoryLimits { scripted_ways: true, ..limits },
    )
    .with_landing_deployment(Box::new([engine::LandingRule {
        sets: Box::new([]),
        connector: 0,
        kind: 4,
        enforce: true,
        pattern: authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: authority::Last::Open(Box::new([])),
        },
        ci: false,
        up_to_date: false,
        pull_request: true,
        gates: Box::new([]),
        approvals: Box::new([]),
    }]));
    if let Some(figure) = figure {
        world.env.limits.waits.sign_off = figure;
        let people = &mut world.env.limits.people;
        people.sign_in_lifetime = people.sign_in_lifetime.saturating_add(figure);
    }
    let mut world = world.with_settings_owner_configured(owner, |config| config.forges[0].mode = mode);
    forge_with_only_temper(&mut world);
    let landing_path = temper_protocol_temper_dir::LANDING_TOML;
    if !files.iter().any(|(path, _)| *path == landing_path) && (sign_off == Some(false) || way == Way::Turn) {
        let by = if way == Way::Turn { "turn" } else { "queue" };
        let sign_off = sign_off.unwrap_or(true);
        let body = format!("[landing]\nby = '{by}'\nsign_off = {sign_off}\n");
        world.fake_env.limits.limits.files += 1;
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", landing_path, body.as_bytes(), 1)
            .expect("seed the home's landing before adoption");
    }
    if files.iter().any(|(path, _)| *path == landing_path) {
        world.fake_env.limits.limits.files += 1;
    }
    for (path, body) in files {
        let bytes = u32::try_from(body.len()).expect("bounded fixture method file");
        world.fake_env.limits.limits.content_bytes = world.fake_env.limits.limits.content_bytes.max(bytes);
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", path, body, 1)
            .expect("seed landing tip before adoption");
    }
    fake::grant(&mut world.fake, b"org/repo", 2, raw::Permission::Write);
    super::rules_by_path::seed_signers(&mut world);
    world
}

fn connected() -> World {
    world(forge_top::Mode::Connected, None)
}

pub(super) fn request_changes(world: &mut World, task: u64) {
    fake::grant(&mut world.fake, b"org/repo", 7, raw::Permission::Write);
    let pull = change_row(world, task).pull.expect("pull opened at original head");
    assert!(matches!(
        world.external(
            7,
            raw::Op::Write(raw::Write::Review {
                number: pull,
                verdict: Some(raw::Verdict::RequestChanges),
                body: b"Please rename the way.".as_slice().into(),
            })
        ),
        raw::Answer::Reviewed(_)
    ));
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Item(pull),
            key: None,
        },
    })));
}

const LIGHT_RULE: &[u8] = b"[[rules]]\npattern = { segments = ['branch'], last = 'open', value = '' }\nenforce = true\nci = false\nup_to_date = false\n";

fn assert_probe_and_updated_method(
    world: &World,
    original: skein_forge::api::Commit,
    updated: skein_forge::api::Commit,
) {
    let reads = world.forge_reads.as_ref().expect("recorded forge reads");
    let probes: Vec<_> = reads
        .iter()
        .filter_map(|(_, read)| match read {
            skein_forge::api::Read::File { path, head, .. }
                if path.as_ref() == b".temper" && [original, updated].contains(head) =>
            {
                Some(*head)
            }
            _ => None,
        })
        .collect();
    // The stock up-to-date rule can supersede the original pair before its probe.
    assert!(probes == [original, updated] || probes == [updated], "probe each reached pair once: {probes:?}");
    let files: Vec<_> = reads
        .iter()
        .filter_map(|(_, read)| match read {
            skein_forge::api::Read::File { path, head, .. }
                if path.as_ref() == b".temper/ways.toml" && [original, updated].contains(head) =>
            {
                Some(*head)
            }
            _ => None,
        })
        .collect();
    assert_eq!(files, [updated], "read the method only at the updated head");
}

#[test]
fn temper_dir_sign_off_counts_only_mapped_owners_and_keeps_clean_predecessors() {
    for old_review in [None, Some(raw::Verdict::RequestChanges), Some(raw::Verdict::Approve)] {
        let (mut world, task, original, base) =
            pushed_path_change_after_adoption(connected(), b"main", METHOD, Some(b"other"));
        if let Some(verdict) = old_review {
            for _ in 0..200 {
                if change_row(&world, task).pull.is_some() {
                    break;
                }
                world.tick();
            }
            assert!(!world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Update { .. })));
            if verdict == raw::Verdict::RequestChanges {
                request_changes(&mut world, task);
            } else {
                post_approval_read(&mut world, task, 7);
            }
        }
        for _ in 0..400 {
            let row = change_row(&world, task);
            if row.change.last_head != Some(translate::commit(original))
                && match old_review {
                    None => matches!(row.change.state, State::Queued { .. }) && !row.change.owns_turn,
                    Some(raw::Verdict::Approve) => world.merges == 1,
                    Some(raw::Verdict::RequestChanges) => matches!(row.change.state, State::Repairing { .. }),
                    Some(raw::Verdict::Comment) => false,
                }
            {
                break;
            }
            world.tick();
        }
        let row = change_row(&world, task);
        let updated = row.change.last_head.expect("change head");
        assert_ne!(updated, translate::commit(original), "{old_review:?}: {:?}", row.change.state);
        assert!(world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Update { .. })));
        if old_review == Some(raw::Verdict::Approve) {
            assert_eq!(world.merges, 1, "the owner's approval survives the update");
            assert!(
                world
                    .writes
                    .iter()
                    .any(|write| matches!(write, skein_forge::api::Write::Merge { head, .. } if *head == updated))
            );
        } else {
            assert_eq!(world.merges, 0);
            let head = world.fake.branch(b"org/repo", &row.branch).expect("updated branch");
            assert!(matches!(
                world.external(1, raw::Op::Read(raw::Read::Compare { base, head, page: 1, limit: 10 })),
                raw::Answer::Comparison { contains_base: true, .. }
            ));
        }
        let original = translate::commit(original);
        assert_probe_and_updated_method(&world, original, updated);
        if old_review == Some(raw::Verdict::RequestChanges) {
            assert!(
                matches!(row.change.state, State::Repairing { why: Repair::Review { head }, .. } if head == original),
                "{:?}",
                row.change
            );
            assert_eq!(row.change.repairs, 1);
        } else if old_review.is_none() {
            assert!(matches!(row.change.state, State::Queued { .. }), "{:?}", row.change);
            assert!(!row.change.owns_turn);
            // Account 3 is a mapped member; account 6 has no person.
            post_approval_read(&mut world, task, 3);
            settle(&mut world);
            assert_eq!(world.merges, 0, "a mapped member is not an owner");
            post_approval_read(&mut world, task, 6);
            settle(&mut world);
            assert_eq!(world.merges, 0, "an unmapped account is not an owner");
            assert!(!change_row(&world, task).change.owns_turn);
            post_approval_read(&mut world, task, 7);
            settle(&mut world);
            assert_eq!(world.merges, 1, "{:?}", change_row(&world, task).change);
            assert!(
                world
                    .writes
                    .iter()
                    .any(|write| matches!(write, skein_forge::api::Write::Merge { head, .. } if *head == updated))
            );
        }
        world.close();
    }
    let no_update =
        world_with_files(forge_top::Mode::Connected, None, &[(temper_protocol_temper_dir::LANDING_TOML, LIGHT_RULE)]);
    let (mut world, _, _, _) =
        pushed_path_change_after_adoption(no_update, b"main", &[(b"src/main.rs", b"new")], Some(b"other"));
    settle(&mut world);
    assert_eq!(world.merges, 1, "uncovered changes don't need an owner");
    assert!(!world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Update { .. })));
    world.close();
}

const LIGHT_METHOD: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['change']\n"),
    (
        b".temper/ways/change.toml",
        br"headline = 'Change the method'
start = 'change'
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
gates = []
landing = { ci = false, up_to_date = false }
[tasks.build]
executor = { agent = 'planner' }
contract = 'change'
",
    ),
    METHOD[2],
];

fn change_with_linked_owner(way: Way, base_edit: Option<&[u8]>, figure: Option<Duration>) -> (World, u64) {
    let identity = people::IdentityKey { provider: 3, subject: b"owner".as_slice().into() };
    // A turn's bounded sign-off is not a review wait. Start that story in a
    // project way without the stock way's review, then change the method.
    let turn_file = skein_lib::bytes::concat(&[LIGHT_RULE, b"[landing]\nby = 'turn'\n"]);
    let mut files = Vec::new();
    if way == Way::Turn {
        files.extend_from_slice(LIGHT_METHOD);
        files.push((temper_protocol_temper_dir::LANDING_TOML, turn_file.as_ref()));
    }
    let mut fixture = before_adoption_as(&identity, forge_top::Mode::Connected, Some(true), &files, way, figure);
    seed_person_link(&mut fixture, &identity, 7);
    adopt_with_identity(&mut fixture, identity);
    let (mut world, task, head, _, result) =
        pushed_path_change_before_result(restore_adoption(fixture), b"main", METHOD, base_edit, None);
    world.send(result);
    if way == Way::Turn {
        let row = change_row(&world, task);
        goal_landing::pass_landing_ci(&mut world, &row, translate::commit(head));
    } else {
        light_rules::approve_way_review(&mut world, task);
    }
    if base_edit.is_some() {
        for _ in 0..400 {
            let row = change_row(&world, task);
            if row.change.updates > 0 && matches!(row.change.state, State::Queued { .. }) && !row.change.owns_turn {
                break;
            }
            world.tick();
        }
    } else {
        settle(&mut world);
    }
    (world, task)
}

#[test]
fn a_covered_change_waits_for_its_linked_owners_sign_off() {
    let (mut world, task) = change_with_linked_owner(Way::Queue, Some(b"other"), None);
    assert_eq!(world.merges, 0, "the covered change needs the owner's approval");
    let row = change_row(&world, task);
    assert!(matches!(row.change.state, State::Queued { .. }), "{:?}", row.change);
    post_approval_read(&mut world, task, 7);
    for _ in 0..400 {
        if world.merges == 1 {
            break;
        }
        world.tick();
    }
    assert_eq!(world.merges, 1, "the linked owner's sign-off permits landing");
    world.close();
}

const FORGE_MODES: [forge_top::Mode; 2] = [forge_top::Mode::Connected, forge_top::Mode::Fake];

fn no_forge_account(mode: forge_top::Mode, files: &[(&[u8], &[u8])]) -> World {
    let owner = box_owner();
    let limits = StoryLimits { person_executor: true, ..StoryLimits::default() };
    let mut world = before_adoption_sized(&owner, mode, None, files, limits);
    adopt_with_identity(&mut world, owner);
    restore_adoption(world)
}

pub(super) fn sign_off_wait(world: &mut World, task: u64) -> reads::WaitRow {
    let query = reads::WaitQuery { project: PROJECT, kind: Some(WaitKind::SignOff), party: None, due: None };
    let answer = world.party_read(reads::Read::Waits { query, after: None });
    let reads::Answer::Waits(page) = answer else {
        panic!("project waits filtered by sign-off: {answer:?}");
    };
    page.rows.iter().find(|row| row.wait.task == task).expect("change listed under sign-off").clone()
}

#[test]
fn a_turn_owner_sign_off_goes_overdue_in_project_waits() {
    use temper_client_protocol_wire::waits::{CHANGE_GATING, THING_OWNER_SIGN_OFF, THING_TASK};
    // Give the story time for its initial reads and repeat polls without skipping any forge reply.
    const SIGN_OFF_FIGURE: Duration = Duration::from_secs(90);
    let (mut world, task) = change_with_linked_owner(Way::Turn, None, Some(SIGN_OFF_FIGURE));
    let row = change_row(&world, task);
    let ask = row.owner_ask.unwrap_or_else(|| {
        let facts: Vec<_> = std::iter::from_fn(|| world.root.pop_fact()).collect();
        panic!(
            "owner sign-off has an admitted question: {row:?}; phase={:?}; facts={facts:?}",
            live_task(&world, task).phase
        )
    });
    let since = ask.since;
    let at = Wall::from_nanos(since.as_nanos() + SIGN_OFF_FIGURE.as_nanos());
    let bounded = sign_off_wait(&mut world, task);
    assert_eq!(bounded.wait.since, since);
    assert_eq!(bounded.wait.bound, Bound::At { at, then: AtBound::Overdue });
    assert_eq!(bounded.position.place, reads::WaitPlace::Bounded { at });
    let WaitObject::Procedure { step, things } = &bounded.wait.object else { panic!("owner sign-off procedure") };
    assert_eq!(*step, CHANGE_GATING);
    assert_eq!(
        things.iter().map(|thing| (thing.what, thing.number)).collect::<Vec<_>>(),
        [(THING_OWNER_SIGN_OFF, u64::from(PROJECT)), (THING_TASK, ask.task)]
    );
    let child = live_task(&world, ask.task);
    assert_eq!(child.project, PROJECT);
    assert_eq!(child.executor(), tasks::Executor::Person(tasks::PersonAddress::Role(people::Role::Owner.number())));

    let ticks_to_overdue = (at.as_nanos() - world.env.wall.as_nanos()) / world.tick_interval.as_nanos() + 1;
    world.advance_ticks(u32::try_from(ticks_to_overdue).expect("the sign-off figure fits the story's clock"));
    let overdue = sign_off_wait(&mut world, task);
    assert_eq!(overdue.position.place, reads::WaitPlace::Overdue { at });
    assert_eq!(overdue.wait, bounded.wait);
    assert_eq!(live_task(&world, task).revisions.hold, 0);
    world.close();
}

#[test]
fn default_sign_off_waits_on_every_forge() {
    for mode in FORGE_MODES {
        let world = no_forge_account(mode, &[]);
        assert!(!world.store.rows.values().any(|record| matches!(
            record,
            Record::Forge { row } if matches!(row.as_ref(), forge_top::Stored::Setting(row) if row.key.kind == 4)
        )));
        let (mut world, task, head, _) = pushed_path_change_after_adoption(world, b"main", METHOD, None);
        settle(&mut world);
        let row = change_row(&world, task);
        assert!(matches!(row.change.state, State::Queued { .. }), "{mode:?}: {:?}", row.change);
        assert!(!row.change.owns_turn);
        assert_eq!(world.merges, 0);
        let owner = jig_domain_core::test_access::core(world.root.test_engine())
            .people
            .sign_in_person(world.signed_in.expect("owner session"))
            .expect("signed-in owner");
        world.approve_temper_dir(task);
        settle(&mut world);
        assert_landed(&world, task);
        assert!(
            change_row(&world, task)
                .signed
                .iter()
                .any(|sign| sign.person == owner && sign.head == translate::commit(head))
        );
        world.close();
    }
}

#[test]
fn owners_can_turn_off_sign_off_on_every_forge() {
    for mode in FORGE_MODES {
        let world =
            no_forge_account(mode, &[(temper_protocol_temper_dir::LANDING_TOML, b"[landing]\nsign_off = false\n")]);
        let (mut world, task, _, _) = pushed_path_change_after_adoption(world, b"main", METHOD, None);
        settle(&mut world);
        assert_landed(&world, task);
        let row = change_row(&world, task);
        assert!(row.owner_ask.is_none());
        assert!(row.signed.is_empty());
        world.close();
    }
}

#[test]
fn a_first_faulty_method_is_repaired_before_landing() {
    let (mut world, task, _, _) = pushed_path_change_after_adoption(
        connected(),
        b"main",
        &[(b".temper/ways.toml", b"format = 99\noffer = [\"pair\"]\n")],
        Some(b"other"),
    );
    for _ in 0..400 {
        if matches!(change_row(&world, task).change.state, State::Repairing { .. }) {
            break;
        }
        world.tick();
    }
    let row = change_row(&world, task);
    assert!(matches!(row.change.state, State::Repairing { why: Repair::TemperDir { .. }, .. }), "{:?}", row.change);
    let fault = row.temper_dir_fault.as_deref().expect("the check keeps its words");
    let words = std::str::from_utf8(fault).expect("fault is text");
    assert!(words.contains(".temper/ways.toml:1: format 99"), "{words}");
    assert_eq!(world.merges, 0);
    world.close();
}

const DELIVER: &[u8] = b".temper/hooks/deliver";
const HOOK_EDIT: &[(&[u8], &[u8])] = &[(DELIVER, b"#!/bin/sh\nexit 0\n")];
const SOURCE_EDIT: &[(&[u8], &[u8])] = &[(b"src/main.rs", b"new source\n")];

fn hooks_world(mode: forge_top::Mode, sign_off: Option<bool>) -> World {
    if sign_off != Some(false) {
        return world_with_files(mode, sign_off, &[(DELIVER, b"#!/bin/sh\n")]);
    }
    // Keep the change repository methodless while the separate home sets sign-off.
    let mut world = before_adoption(mode, None, &[(DELIVER, b"#!/bin/sh\n")]);
    seed_repository(
        &mut world,
        4,
        b"org/home",
        Box::new([raw::File {
            path: temper_protocol_temper_dir::LANDING_TOML.into(),
            content: b"[landing]\nsign_off = false\n".as_slice().into(),
        }]),
        Box::new([]),
    );
    world.sign_in();
    for (name, home, key) in [(b"home".as_slice(), true, 94_u8), (b"repo".as_slice(), false, 95)] {
        world.adopted.clear();
        world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Project(PROJECT),
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            sign_in: world.signed_in.expect("owner session"),
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::Forge(forge_top::Ask::Adopt(forge_top::Adoption {
                home,
                name: name.into(),
                ..temper_engine_domain_world::fixtures::adoption(1)
            })),
        }));
        world.until(Until::Adopted);
        assert!(matches!(world.adopted.as_slice(), [forge_top::ApplicationOutcome::Adopted(_)]), "{:?}", world.adopted);
    }
    let world = restore_adoption(world);
    assert!(!world.root.forge().temper_dir_sign_off_in_force(PROJECT));
    world
}

fn change_on_main(world: World, edits: &[(&[u8], &[u8])]) -> (World, u64, Commit, Commit) {
    let (world, task, head, base) = pushed_path_change_after_adoption(world, b"main", edits, None);
    (world, task, translate::commit(head), translate::commit(base))
}

fn assert_methodless_reads(world: &World, head: Commit, base: Commit, expected_walks: usize) {
    let reads = world.forge_reads.as_ref().expect("recorded forge reads");
    let probes: Vec<_> = reads
        .iter()
        .filter_map(|(_, read)| match read {
            Read::File { path, head: tip, .. } if path.as_ref() == b".temper" && [head, base].contains(tip) => {
                Some(*tip)
            }
            _ => None,
        })
        .collect();
    // The post-landing home read can also list a tip, so check the landing probe's first two reads.
    assert!(probes.starts_with(&[head, base]), "probe both exact tips: {probes:?}");
    // The stock review compares the pull before the method check starts. The
    // check itself must use its two endpoint probes, not a second compare.
    let first_probe = reads.iter().position(|(_, read)| {
        matches!(read, Read::File { path, head: tip, .. } if path.as_ref() == b".temper" && *tip == head)
    }).expect("pinned head probe");
    assert!(!reads[first_probe..].iter().any(|(_, read)| *read == Read::Compare { before: base, after: head }));
    for object in [head, base] {
        let root_pages = reads.iter().filter(|(_, read)| *read == Read::Tree { object, page: 1 }).count();
        assert_eq!(root_pages, expected_walks, "walks of the landing pair");
    }
    let judged: Vec<_> = reads
        .iter()
        .filter(|(_, read)| {
            matches!(read, Read::File { path, head: tip, .. }
            if path.starts_with(b".temper/") && [head, base].contains(tip))
        })
        .collect();
    assert!(judged.is_empty(), "the landing check must not read below the listing: {judged:?}");
}

fn assert_landed(world: &World, task: u64) {
    assert_eq!(world.merges, 1);
    assert!(matches!(change_row(world, task).change.state, State::Landed { .. }));
}

#[test]
fn hooks_land_without_a_walk_where_sign_off_is_not_in_force() {
    for mode in FORGE_MODES {
        let (mut world, task, head, base) = change_on_main(hooks_world(mode, Some(false)), HOOK_EDIT);
        settle(&mut world);
        assert_landed(&world, task);
        assert_methodless_reads(&world, head, base, 0);
        world.close();
    }
}

#[test]
fn hooks_without_method_wait_for_an_owners_approval() {
    for mode in FORGE_MODES {
        let world = no_forge_account(mode, &[(DELIVER, b"#!/bin/sh\n")]);
        let (mut world, task, head, base) = change_on_main(world, HOOK_EDIT);
        settle(&mut world);
        let row = change_row(&world, task);
        assert!(matches!(row.change.state, State::Queued { .. }));
        assert!(!row.change.owns_turn);
        assert_eq!(world.merges, 0);
        world.approve_temper_dir(task);
        settle(&mut world);
        assert_landed(&world, task);
        assert_methodless_reads(&world, head, base, 1);
        world.close();
    }
}

#[test]
fn a_source_change_with_hooks_walks_without_waiting() {
    let (mut world, task, head, base) = change_on_main(hooks_world(forge_top::Mode::Connected, None), SOURCE_EDIT);
    settle(&mut world);
    assert_landed(&world, task);
    assert_methodless_reads(&world, head, base, 1);
    world.close();
}

#[test]
fn a_source_change_without_temper_does_not_walk() {
    let (mut world, task, head, base) = change_on_main(connected(), SOURCE_EDIT);
    settle(&mut world);
    assert_landed(&world, task);
    assert_methodless_reads(&world, head, base, 0);
    world.close();
}

#[test]
fn a_change_beyond_the_comparison_cap_waits_for_an_owner_only_if_it_edits_ci() {
    const CI: &[u8] = b".temper/ci.toml";
    const FILES: u32 = 18;
    for edits_ci in [false, true] {
        let mut world = before_adoption_sized(
            &forge_top::user_key(1, 7),
            forge_top::Mode::Connected,
            None,
            &[(DELIVER, b"#!/bin/sh\n"), (CI, b"format = 1\n")],
            StoryLimits {
                person_executor: true,
                forge_files: Some(FILES.saturating_add(4)),
                forge_commits: Some(32),
                forge_rows: Some(8),
                ..StoryLimits::default()
            },
        )
        .with_sign_in_lifetime(Duration::from_secs(3600));
        adopt_with_identity(&mut world, forge_top::user_key(1, 7));
        let world = restore_adoption(world);
        let paths: Vec<_> = (0..FILES).map(|file| format!("src/file{file:02}").into_bytes()).collect();
        let mut edits: Vec<(&[u8], &[u8])> = paths.iter().map(|p| (p.as_slice(), b"new\n".as_slice())).collect();
        if edits_ci {
            edits.push((CI, b"format = 1\n# a changed file\n"));
        }
        let (mut world, task, head, base) = pushed_path_change_after_adoption(world, b"main", &edits, None);
        let comparison = world.external(1, raw::Op::Read(raw::Read::Compare { base, head, page: 1, limit: 8 }));
        let asked = skein_forge::api::Op::Read(Read::Compare {
            before: translate::commit(base),
            after: translate::commit(head),
        });
        let Ok(skein_forge::api::Answer::Compare { changed, files, .. }) =
            translate::answer(&asked, comparison, &world.env.limits.forge.client)
        else {
            panic!("a bounded comparison")
        };
        assert!(usize::try_from(changed).unwrap() > files.len());
        settle(&mut world);
        if edits_ci {
            let row = change_row(&world, task);
            assert!(matches!(row.change.state, State::Queued { .. }) && !row.change.owns_turn, "{:?}", row.change);
            assert_eq!(world.merges, 0);
            world.approve_temper_dir(task);
            settle(&mut world);
        }
        assert_landed(&world, task);
        world.close();
    }
}

#[test]
fn ci_ignores_the_writer_and_member_but_an_owners_request_repairs() {
    let (mut world, task, head, _, result) = pushed_path_change_before_result(
        world_with_sign_off(false),
        b"main",
        &[(b".temper/ci.toml", b"format = 1\n")],
        None,
        Some(2),
    );
    world.send(result);
    light_rules::approve_way_review(&mut world, task);
    settle(&mut world);
    assert!(matches!(change_row(&world, task).change.state, State::Queued { .. }));
    assert_eq!(world.merges, 0);
    for user in [1, 3] {
        post_approval_read(&mut world, task, user);
        settle(&mut world);
        assert_eq!(world.merges, 0, "account {user} cannot sign");
        assert!(!change_row(&world, task).change.owns_turn);
    }
    request_changes(&mut world, task);
    settle(&mut world);
    assert!(matches!(change_row(&world, task).change.state,
        State::Repairing { why: Repair::Review { head: reviewed }, .. } if reviewed == translate::commit(head)));
    assert_eq!(world.merges, 0);
    world.close();
}

#[test]
fn a_repository_adopted_by_an_owner_without_a_forge_account_takes_the_files_gates() {
    const PATH: &[u8] = b".temper/ci.toml";
    const WORKFLOW: &[u8] = b".forgejo/workflows/alpha.yml";
    const CI: &[u8] = b"[[gates]]\nname = 'alpha'\nworkflow = 'alpha.yml'\nblocking = true\n";
    let files = [(WORKFLOW, b"on: workflow_dispatch\n".as_slice()), (PATH, CI)];
    let owner = box_owner();
    let mut world = before_adoption_as(&owner, forge_top::Mode::Connected, Some(false), &files, Way::Queue, None);
    adopt_with_identity(&mut world, owner);
    settle(&mut world);
    let repository = forge_world::REPO;
    let row = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Forge { row, .. } => match row.as_ref() {
                forge_top::Stored::RepositoryRevision(row) if row.repository == repository => Some(row),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("adoption's read saved its own revision");
    assert_eq!(row.ci(), Some(CI), "the read was saved before the restart: {row:?}");
    let checks = world.root.inspection_repository_gates(1, repository).expect("adoption took CI checks");
    assert_eq!(checks.gates.iter().map(|gate| gate.name.as_ref()).collect::<Vec<_>>(), [b"alpha".as_slice()]);
    world.close();
}
