//! Reds of no goal's reach the triager without holding verification (after-landing.md, 7).
mod escalations;
mod filtered;
mod follows;
mod holdings;
mod judging;
mod outlook;
mod owed;
mod repairs;
mod returns;
use super::*;
pub(super) use repairs::save_in as save_setting;
pub(super) use repairs::save_in as save_finding_settings;
use temper_engine_domain_world::{
    kinds,
    tier_runs::{self, LANDING_TICKS, RUN_TICKS, task, tier, until},
};

pub(super) fn project_two_triager() -> (World, engine::Assignment) {
    repairs::project_two(b"Triage project two's findings", Vec::new(), None)
}

pub(super) fn project_two_triager_with_goal(
    goal_files: &'static [(&'static [u8], &'static [u8])],
) -> (World, engine::Assignment) {
    repairs::project_two_with_goal(b"Triage project two's findings", Vec::new(), None, goal_files)
}

pub(super) fn triager_after_finding(number: u32) -> (World, engine::Assignment) {
    let before = forge_top::Finding { state: forge_top::FindingState::Dropped, ..repairs::finding(number) };
    repairs::project_two(b"Triage project two's findings", vec![before], None)
}

fn settle_slow(world: &mut World, sequence: u64) {
    let key = Key::Forge(forge_top::Key::Tier { repository: forge_world::REPO, tier: b"slow".as_slice().into() });
    until(world, RUN_TICKS, "slow tier judged, posted and ended", |world| {
        matches!(world.store.rows.get(&key), Some(Record::Forge { row })
            if matches!(row.as_ref(), forge_top::Stored::Tier(tier)
                if tier.record.sequence == sequence && tier.posting.is_none() && tier.task.is_none()))
    });
    tiers::sign_in(world);
}

/// The first park with an owed finding can wake the holder with its reminder.
pub(super) fn reminded_run(world: &mut World, previous: &engine::Assignment) -> Option<engine::Assignment> {
    if !task(world, previous.task).connector_holdings().iter().any(|kept| kept.state.reminder.is_some()) {
        return None;
    }
    until(world, LANDING_TICKS, "holding reminder wakes its holder", |world| {
        world.assigned.iter().any(|run| run.task == previous.task && run.attempt > previous.attempt)
    });
    let run = world.assigned.iter().rev().find(|run| run.task == previous.task).expect("woken holder");
    assert!(run.messages.iter().any(|word| word.kind == tasks::MessageKind::HoldingReminder));
    Some(run.clone())
}

fn world() -> (World, u64) {
    world_with_wait(temper_engine_domain_forge_change::Wait::Cleared)
}

fn world_with_wait(wait: temper_engine_domain_forge_change::Wait) -> (World, u64) {
    world_with_findings(wait, 1)
}

fn world_with_findings(wait: temper_engine_domain_forge_change::Wait, bound: u32) -> (World, u64) {
    world_with_sessions(wait, bound, Duration::from_secs(60))
}

fn world_with_sessions(wait: temper_engine_domain_forge_change::Wait, bound: u32, lifetime: Duration) -> (World, u64) {
    triager_world(wait, bound, lifetime, TriagerRun::Chat)
}

pub(crate) fn incident_world(brief: Option<u32>) -> (World, u64) {
    triager_world(
        temper_engine_domain_forge_change::Wait::Landed,
        2,
        Duration::from_secs(3600),
        TriagerRun::Incident { brief },
    )
}

#[derive(Clone, Copy)]
enum TriagerRun {
    Chat,
    Incident { brief: Option<u32> },
}

fn triager_world(
    wait: temper_engine_domain_forge_change::Wait,
    bound: u32,
    lifetime: Duration,
    run: TriagerRun,
) -> (World, u64) {
    let options = tier_runs::Tier { wait, ..tier_runs::Tier::default() };
    let mut world = match run {
        TriagerRun::Chat => tier_runs::findings_world_for_milestones(options),
        TriagerRun::Incident { .. } => tier_runs::findings_world_with(options),
    }
    .with_sign_in_lifetime(lifetime);
    // The triager's findings can add Holdings to Task, Now and Ways.
    world.env.limits.brief.sections = 4;
    if let TriagerRun::Incident { brief: Some(brief) } = run {
        world.env.limits.tasks.run_inbox = 1;
        world.env.limits.brief.budgets.holdings = brief;
    }
    world.env.limits.forge.findings_per_project = bound;
    world.env.limits.tasks.project_goals = world.env.limits.tasks.project_goals.max(bound);
    let client = world.env.limits.forge.client;
    let mut world = world.with_forge_client(client);
    world.adopt();
    let mut hello = protocol::hello_slots(Token::new(7), 3, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello")
    };
    worker.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    world.send(hello);
    let intent = world.chat(1, b"Triage the project's findings");
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("triager")
    };
    batch[0].budget = people::Budget::AsAllowed { cap: Some(100) };
    if matches!(run, TriagerRun::Incident { .. }) {
        batch[0].flags.conversation = false;
        batch[0].flags.ended_by = people::EndedBy::Standing;
    }
    let triager = assigned_chat(
        &mut world,
        92,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
    tiers::baseline(&mut world);
    let items: Box<[_]> = Box::new([kinds::item(
        15,
        1,
        1,
        &forge_top::settings::Value::ProjectTriager(forge_top::settings::ProjectTriager {
            owner: forge_top::settings::AreaOwner::Task(triager.task),
        }),
    )]);
    let against = kinds::revision(&world.store.rows);
    world.send(engine::Event::Party({
        let kinds = kinds::decoded(&items);
        let change = Box::new(jig_domain_core::settings::Change {
            against,
            items,
            running: jig_domain_core::settings::Running::Stays,
        });
        engine::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(300)),
                    sign_in: world.signed_in.expect("project owner"),
                    key: [30; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [30; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds,
        }
    }));
    world.until(Until::Ready);
    assert_eq!(kinds::revision(&world.store.rows), against + 1, "triager setting kept");
    (world, triager.task)
}

pub(crate) fn findings(world: &World) -> Vec<&forge_top::Finding> {
    world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::Finding(finding) => Some(finding),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .collect()
}

pub(super) fn news(world: &World, triager: u64) -> Vec<&tasks::Word> {
    task(world, triager)
        .inbox
        .iter()
        .filter(|word| matches!(word.kind, tasks::MessageKind::News { .. }) && word.words.starts_with(b"Finding "))
        .collect()
}

fn external_red(world: &mut World) -> skein_forge::api::Commit {
    let commit =
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"failures", b"suite.alpha\n", 1)
            .expect("outside landing");
    let commit = translate::commit(commit);
    until(world, RUN_TICKS * 2, "outside landing judged red", |world| {
        tier(world).record.sequence == 2 && tier(world).posting.is_none()
    });
    assert_eq!(
        tier(world).record.failing,
        temper_engine_domain_forge_tiers::Failures::Tests(Box::new([b"suite.alpha".as_slice().into()]))
    );
    assert!(
        !world
            .store
            .rows
            .contains_key(&Key::Forge(forge_top::Key::Verification { repository: forge_world::REPO, commit })),
        "not a landing temper made"
    );
    commit
}

fn failed_status_link(world: &World, commit: skein_forge::api::Commit) -> &[u8] {
    world
        .writes
        .iter()
        .find_map(|write| match write {
            skein_forge::api::Write::Status { commit: tip, check: skein_forge::api::Check::Failed, link, .. }
                if *tip == commit =>
            {
                Some(link.as_ref())
            }
            _ => None,
        })
        .expect("judged status link")
}

#[test]
fn the_goal_closers_landing_and_a_late_red_name_the_same_draft() {
    use super::{goal_branch::branch_tip, goal_closer, goal_landing};
    use temper_engine_domain_forge_change::Wait;

    let cases: &[(&str, Option<&str>)] = &[
        ("NAME\n\nREQUEST", None),
        ("NAME\nDraft: PATH\n\nBuild PATH.", Some("PATH")),
        ("NAME\nDraft: PATH \t\r\n\nBuild PATH.\n\nREQUEST\nDraft: other.md", Some("PATH")),
        ("NAME\nDraft: PATH\nChat: T4\n\nImplement this draft.\nDraft: other.md\nChat: T9", Some("PATH")),
        ("NAME\n\nBuild PATH.\nDraft: PATH\nChat: T4", Some("PATH")),
    ];
    for (words, draft) in cases {
        let options = tier_runs::Tier { wait: Wait::Landed, ..tier_runs::Tier::default() };
        let (mut world, goal, branch) = goal_closer::goal_world_for_words(words.as_bytes(), options);
        tiers::baseline(&mut world);
        goal_closer::add_change(&mut world, &goal, &branch, 93, b"failures", b"done");
        let head = branch_tip(&mut world, &branch);
        goal_landing::status(&mut world, head, raw::Check::Passed);
        goal_landing::finish_run(
            &mut world,
            &goal,
            tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() },
        );
        until(&mut world, LANDING_TICKS, "goal made its closer", |world| task(world, goal.task).closer.is_some());
        let closer = task(&world, goal.task).closer.expect("goal made its closer");
        let landing = goal_closer::wait_landing(&mut world, closer);
        until(&mut world, LANDING_TICKS, "goal ended at landing", |world| {
            goal_landing::ended(world, goal.task).is_some()
        });
        let row = goal_landing::row(&world, landing);
        let expected = draft.map_or_else(|| "NAME".to_owned(), |path| format!("NAME\n\nDraft: {path}"));
        assert_eq!(row.body.as_ref(), expected.as_bytes(), "{words:?}");
        assert_eq!(row.draft.as_deref(), draft.map(str::as_bytes), "{words:?}");
        assert_eq!(tier(&world).record.sequence, 1, "no range verdict before ending: {words:?}");
        until(&mut world, RUN_TICKS * 3, "late red verdict posted", |world| {
            tier(world).record.sequence == 2 && tier(world).posting.is_none()
        });
        let findings = findings(&world);
        let [finding] = findings.as_slice() else { panic!("one late red: {findings:?}") };
        let body = std::str::from_utf8(&finding.body).expect("finding text");
        let named = body.lines().find(|line| line.starts_with("Draft: "));
        let expected = draft.map(|path| format!("Draft: {path}."));
        assert_eq!(named, expected.as_deref(), "{words:?}: {body}");
        world.close();
    }
}

fn subscribe_to_main(world: &mut World, goal: &engine::Assignment) {
    let answer = world.scripted_call(
        goal,
        93,
        engine::Tool::SubscribeForge {
            topic: forge_top::Topic::Landings { repository: forge_world::REPO, branch: b"main".as_slice().into() },
            own_change: None,
            paths: Box::new([]),
        },
    );
    assert!(matches!(answer, engine::CallAnswer::Subscribed { .. }), "{answer:?}");
}

#[test]
fn a_landing_ended_before_verification_posts_red_from_the_log_and_files_once_without_goal_news() {
    let (mut world, triager) = world_with_wait(temper_engine_domain_forge_change::Wait::Landed);
    tiers::sign_in(&mut world);
    let milestone = milestones::milestone(&mut world, b"Red findings");
    let tasks::Party::Person(person) = task(&world, milestone).requester else { panic!("milestone maker") };
    let goal = milestones::goal_with_words(
        &mut world,
        milestone,
        false,
        b"R2 Reds blamed\n\nDraft: temper/docs/design/draft/after-landing-repairs.md",
    );
    subscribe_to_main(&mut world, &goal);
    let number = tiers::produce(&mut world, &goal, 94, b"failures", b"a::one\na::two\n");
    until(&mut world, LANDING_TICKS, "change ended at landing", |world| {
        matches!(task(world, number).phase, tasks::Phase::Ended(_))
    });
    let commit = tier_runs::merge(&world, number);
    assert!(matches!(
        tier_runs::change(&world, number).change.state,
        temper_engine_domain_forge_change::State::Landed { .. }
    ));
    assert_eq!(tier(&world).record.sequence, 1, "no range verdict before the result");
    assert!(
        !world
            .store
            .rows
            .contains_key(&Key::Forge(forge_top::Key::Verification { repository: forge_world::REPO, commit }))
    );
    assert!(world.store.rows.values().any(|row| matches!(row, Record::Forge { row } if matches!(row.as_ref(), forge_top::Stored::Subscription(sub) if sub.task == goal.task && matches!(&sub.topic, forge_top::Topic::Landings { branch, .. } if branch.as_ref() == b"main")))));
    until(&mut world, RUN_TICKS * 3, "red verdict posted", |world| {
        tier(world).record.sequence == 2 && tier(world).posting.is_none()
    });
    assert!(tier_runs::red_news(&world, goal.task).is_empty(), "live subscribed goal hears no red");
    let rows = findings(&world);
    let [finding] = rows.as_slice() else { panic!("one project red: {rows:?}") };
    assert_eq!((finding.project, finding.kind, finding.area.as_deref()), (1, forge_top::FindingKind::Red, None));
    assert_eq!(finding.severity, forge_top::Severity::High);
    assert_eq!(finding.title.as_ref(), b"2 tests fail in slow since R2 landed");
    assert_eq!(
        finding.blame,
        Some(forge_top::FindingBlame {
            moved: None,
            strength: forge_top::BlameStrength::Owned,
            landings: Box::new([forge_top::BlamedLanding {
                members: Box::new([forge_top::BlamedMember { change: number, piece: Some(milestone) }]),
                commit,
                goals: Box::new([forge_top::BlamedGoal {
                    goal: goal.task,
                    milestone: Some(milestone),
                    person: Some(person)
                }]),
            }]),
        })
    );
    let runs = tier_runs::runs(&world);
    let logs = tier_runs::job_logs(&world, runs.last().expect("rerun"));
    let first = std::str::from_utf8(logs[0].end.as_ref().unwrap())
        .unwrap()
        .lines()
        .rfind(|line| !line.trim().is_empty())
        .unwrap();
    assert_eq!(
        finding.signature,
        Some(forge_top::FindingSignature {
            repository: forge_world::REPO,
            source: b"slow".as_slice().into(),
            ids: Box::new([b"a::one".as_slice().into(), b"a::two".as_slice().into()]),
            first: first.as_bytes().into(),
            many: false,
        })
    );
    let link = failed_status_link(&world, commit);
    let short = &forge_top::commit_text(&commit)[..12];
    let short = std::str::from_utf8(short).unwrap();
    let pull = tier_runs::change(&world, number).pull.unwrap();
    let mut expected = format!(
        "slow run 2 on main: landing {short}.\nRun: {}\nArtifact: report\nOwned by landing {short}.\nLanding {short}:\nGoal {}: R2 Reds blamed.\nPull request #{pull}.\nDraft: temper/docs/design/draft/after-landing-repairs.md.\nPerson {person}.\nFailing:\na::one\na::two",
        String::from_utf8_lossy(link),
        goal.task,
    );
    for log in logs {
        expected.push_str("\nEnd of job ");
        expected.push_str(&String::from_utf8_lossy(&log.name));
        expected.push_str("'s log:\n");
        expected.push_str(&String::from_utf8_lossy(log.end.as_ref().unwrap()));
    }
    assert_eq!(String::from_utf8_lossy(&finding.body), expected);
    assert_eq!(news(&world, triager).len(), 1);
    assert!(world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Status { commit: tip, check: skein_forge::api::Check::Failed, .. } if *tip == commit)));
    let pull = tier_runs::change(&world, number).pull.unwrap();
    assert!(world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Post { number, body, .. } if *number == pull && body.starts_with(b"Red: slow run 2 blames this landing for a::one, a::two."))));
    // The next tip inherits this red; the project's finding is kept just once.
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"file", b"unrelated", 1).unwrap();
    until(&mut world, RUN_TICKS * 3, "inherited red posted", |world| {
        tier(world).record.sequence == 3 && tier(world).posting.is_none()
    });
    assert_eq!(findings(&world).len(), 1);
    assert_eq!(news(&world, triager).len(), 1);
    assert_eq!(tier_runs::red_news(&world, goal.task).len(), 0);
}

#[test]
fn an_outside_landings_red_is_the_project_triagers_finding() {
    let (mut world, triager) = world();
    let commit = external_red(&mut world);
    let rows = findings(&world);
    let [finding] = rows.as_slice() else { panic!("one red finding: {rows:?}") };
    assert_eq!(finding.project, 1);
    assert_eq!(finding.kind, forge_top::FindingKind::Red);
    assert_eq!(finding.severity, forge_top::Severity::High);
    assert_eq!(finding.area, None);
    assert_eq!(finding.state, forge_top::FindingState::New);
    assert_eq!(finding.title.as_ref(), b"Red after landing on main: tier slow");
    let signature = finding.signature.as_ref().expect("landing signature");
    assert_eq!(
        (signature.repository, signature.source.as_ref(), signature.many),
        (forge_world::REPO, b"slow".as_slice(), false)
    );
    assert_eq!(signature.ids.as_ref(), [Box::from(b"suite.alpha".as_slice())]);
    assert_eq!(
        finding.blame,
        Some(forge_top::FindingBlame {
            moved: None,
            strength: forge_top::BlameStrength::Owned,
            landings: Box::new([forge_top::BlamedLanding { members: Box::new([]), commit, goals: Box::new([]) }]),
        })
    );
    let body = std::str::from_utf8(&finding.body).expect("red words");
    assert!(
        body.starts_with(&format!(
            "Red after landing: tier slow run 2 blames landing {} on main: 1 failing.\nsuite.alpha\nRun: ",
            std::str::from_utf8(&forge_top::commit_text(&commit)).unwrap()
        )),
        "{body}"
    );
    assert!(body.contains("End of job test's log:"), "{body}");
    let words = news(&world, triager);
    assert_eq!(words.len(), 1);
    assert!(
        words[0].words.starts_with(b"Finding 1/1 is yours: Red after landing on main: tier slow\nred, high, no area\n")
    );
    assert!(matches!(words[0].kind, tasks::MessageKind::News { class: tasks::NewsClass::Wakes, .. }));
    for _ in 0..LANDING_TICKS {
        tier_runs::tick(&mut world);
    }
    assert_eq!(findings(&world).len(), 1);
    assert_eq!(news(&world, triager).len(), 1);
}

fn cleared_mode_red() -> (World, u64, engine::Assignment) {
    cleared_mode_red_with(b"suite.alpha\n")
}

fn cleared_mode_red_with(failures: &[u8]) -> (World, u64, engine::Assignment) {
    let (mut world, triager) = world();
    tiers::sign_in(&mut world);
    let milestone = milestones::milestone(&mut world, b"Repair after landing");
    let goal = milestones::goal_with_words(&mut world, milestone, false, b"R3 Repair my landing");
    tiers::produce(&mut world, &goal, 94, b"failures", failures);
    filtered::judged(&mut world, 2);
    (world, triager, goal)
}

fn finish_goal_with_landings(world: &mut World, goal: &engine::Assignment) {
    // Under `cleared` the change tasks wait on verification. End the goal
    // without waiting for those delegates, keeping their landings in the log.
    let answer = world.protocol.answer(
        Token::new(7),
        goal.task,
        goal.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Landed on main".as_slice().into() },
            cancel_delegates: true,
        },
        engine::Parts::none(),
    );
    world.send(answer);
    until(world, LANDING_TICKS, "goal ended having landed", |world| {
        matches!(task(world, goal.task).phase, tasks::Phase::Ended(tasks::Ending::Done(_)))
    });
}

#[test]
fn a_landed_goal_returns_its_red_after_the_next_judgment() {
    let (mut world, triager, goal) = cleared_mode_red();
    let rows = findings(&world);
    let [red] = rows.as_slice() else { panic!("one red finding: {rows:?}") };
    let number = red.number;
    assert_eq!((red.state, red.goal), (forge_top::FindingState::Routed, Some(goal.task)));
    assert_eq!(tier_runs::red_news(&world, goal.task).len(), 1);
    assert!(news(&world, goal.task).is_empty(), "the red news is the only wake from filing");
    assert!(news(&world, triager).is_empty(), "the red is routed to the goal");

    let landing = tiers::produce(&mut world, &goal, 95, b"file", b"attempted repair");
    let commit = tier_runs::merge(&world, landing);
    finish_goal_with_landings(&mut world, &goal);
    let waiting = findings(&world)[0];
    assert_eq!(waiting.goal, Some(goal.task));
    assert_eq!(waiting.repair.as_ref().unwrap().judging, Some(forge_top::RepairJudging::Landing(commit)));
    assert!(news(&world, triager).is_empty(), "the goal's repair has not been judged yet");

    filtered::judged(&mut world, 3);
    let rows = findings(&world);
    let [back] = rows.as_slice() else { panic!("the same red came back: {rows:?}") };
    assert_eq!((back.number, back.state, back.goal), (number, forge_top::FindingState::New, None));
    let why = format!("task {} ended and slow run 3 still fails 1 of its tests", goal.task);
    assert_eq!(back.why.as_deref(), Some(why.as_bytes()));
    let words = news(&world, triager);
    let [hand] = words.as_slice() else { panic!("one hand-off: {words:?}") };
    assert_eq!(std::str::from_utf8(&hand.words).unwrap().lines().nth(2), Some(format!("Back: {why}").as_str()));
    world.close();
}

fn unsuccessful_claim(end_goal: bool) {
    let (mut world, triager, goal) = cleared_mode_red_with(tier_runs::FAILURES);
    let number = findings(&world)[0].number;
    let words = format!("Attempt repair\n\nFixes-finding: {number}");
    let answer = change_tool::change(&mut world, &goal, 95, None, words.as_bytes());
    let change = tier_runs::produce_delegated(&mut world, answer, b"main", b"repair", b"attempted repair");
    let integrated = tier_runs::merge(&world, change);
    let row = findings(&world)[0];
    assert_eq!((row.state, row.goal, row.claims), (forge_top::FindingState::Claimed, Some(goal.task), 1));
    assert_eq!(row.claim.as_ref().and_then(|claim| claim.integrated).expect("integrated claim").commit, integrated);
    let why = if end_goal {
        finish_goal_with_landings(&mut world, &goal);
        assert_eq!(
            findings(&world)[0].repair.as_ref().expect("goal end judgement").judging,
            Some(forge_top::RepairJudging::Landing(integrated))
        );
        format!("task {} ended and slow run 3 still fails 2 of its tests", goal.task)
    } else {
        "slow run 3 still fails 2 of its tests after its claim #1".to_owned()
    };
    assert_eq!(news(&world, triager), [] as [&tasks::Word; 0]);
    filtered::judged(&mut world, 3);
    let rows = findings(&world);
    let [back] = rows.as_slice() else { panic!("the same red came back: {rows:?}") };
    assert_eq!((back.number, back.state, back.goal, back.cleared), (number, forge_top::FindingState::New, None, None));
    assert_eq!((back.claim.as_ref(), back.why.as_deref()), (None, Some(why.as_bytes())));
    let words = news(&world, triager);
    let [hand] = words.as_slice() else { panic!("one hand-off: {words:?}") };
    assert_eq!(
        std::str::from_utf8(&hand.words).expect("UTF-8 news").lines().nth(2),
        Some(format!("Back: {why}").as_str())
    );
    if !end_goal {
        finish_goal_with_landings(&mut world, &goal);
        until(&mut world, LANDING_TICKS, "the ended projection closes", |world| {
            !world.store.rows.contains_key(&Key::Forge(forge_top::Key::Issue(goal.task)))
        });
    }
    world.close();
}

#[test]
fn a_claimed_red_that_still_fails_goes_back_to_its_owner() {
    unsuccessful_claim(false);
}

#[test]
fn a_goals_end_takes_precedence_over_the_same_runs_claim_judgement() {
    unsuccessful_claim(true);
}

#[test]
fn a_goals_passing_repair_clears_its_finding_without_a_return() {
    let (mut world, triager, goal) = cleared_mode_red();
    let number = findings(&world)[0].number;
    tiers::produce(&mut world, &goal, 95, b"failures", b"");
    finish_goal_with_landings(&mut world, &goal);

    filtered::judged(&mut world, 3);
    let rows = findings(&world);
    let [cleared] = rows.as_slice() else { panic!("the same red cleared: {rows:?}") };
    assert_eq!(
        (cleared.number, cleared.state, cleared.goal),
        (number, forge_top::FindingState::Routed, Some(goal.task))
    );
    assert_eq!(cleared.cleared.unwrap().run, 3);
    let none: [&tasks::Word; 0] = [];
    assert_eq!(news(&world, triager), none);
    world.close();
}

#[test]
fn full_new_findings_do_not_hold_an_outside_landings_red() {
    let (mut world, triager) = world();
    tiers::sign_in(&mut world);
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(301)),
        sign_in: world.signed_in.expect("project owner"),
        key: [31; 16],
        digest: [31; 32],
        carried: None,
        request: engine::Application::FileFinding(forge_top::FileFinding {
            project: 1,
            kind: forge_top::FindingKind::Qa,
            severity: forge_top::Severity::Low,
            area: None,
            title: b"Existing new finding".as_slice().into(),
            body: b"Already awaiting triage".as_slice().into(),
            proof: None,
            proof_why: None,
        }),
    }));
    world.until(Until::Ready);
    assert_eq!(findings(&world).len(), 1);
    assert_eq!(findings(&world)[0].state, forge_top::FindingState::New);
    let before = findings(&world)[0].clone();
    external_red(&mut world);
    assert_eq!(findings(&world), [&before]);
    assert_eq!(news(&world, triager).len(), 1, "only the existing finding's news");
    assert!(tier(&world).record.run.is_none(), "red judgement completed despite the full table");
    assert!(tier(&world).waiting.is_empty(), "a refused cleared-mode filing does not wait");
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"failures", b"", 1).expect("outside repair");
    until(&mut world, RUN_TICKS, "tier judges the next landing", |world| {
        tier(world).record.sequence == 3 && tier(world).posting.is_none()
    });
    assert_eq!(tier(&world).record.failing, temper_engine_domain_forge_tiers::Failures::Tests(Box::new([])));
}

#[test]
fn an_unlanded_routed_goal_ends_and_returns_its_red_to_the_triager_with_the_judged_run() {
    let (mut world, triager) = world_with_wait(temper_engine_domain_forge_change::Wait::Landed);
    external_red(&mut world);
    let finding = findings(&world)[0].clone();
    tiers::sign_in(&mut world);
    let milestone = milestones::milestone(&mut world, b"Route the red");
    let goal = milestones::goal_with_words(&mut world, milestone, false, b"Investigate without landing");
    let triager_run = world.assigned.iter().find(|run| run.task == triager).unwrap().clone();
    let answer = world.scripted_call(
        &triager_run,
        410,
        engine::Tool::Finding(engine::FindingCall::Triage {
            number: finding.number,
            act: forge_top::Triage::Route(goal.task),
        }),
    );
    assert!(
        matches!(answer, engine::CallAnswer::Finding(answer) if matches!(answer.as_ref(), engine::FindingToolAnswer::Write(forge_top::FindingReply { result: Ok(forge_top::FindingDone::Routed(_)), .. })))
    );
    assert_eq!(findings(&world)[0].goal, Some(goal.task));
    let routed = findings(&world)[0].holding.as_ref().expect("the route keeps the generation");
    assert_eq!((routed.holder, routed.generation, &routed.state), (None, 1, &forge_top::HoldingState::Settled));
    assert_eq!(task(&world, triager).connector_holdings(), []);
    goal_landing::finish_goal(&mut world, &goal);
    let back = findings(&world)[0];
    assert_eq!(back.state, forge_top::FindingState::New);
    assert_eq!(back.goal, None);
    assert_eq!(back.hander, None);
    let restarted = back.holding.as_ref().expect("triager holds the returned red");
    assert_eq!(restarted.holder, Some(triager));
    assert_eq!(restarted.generation, 2);
    assert_eq!(restarted.state, forge_top::HoldingState::Delivered);
    assert_eq!(task(&world, goal.task).connector_holdings(), []);
    let repair = back.repair.as_ref().unwrap();
    assert_eq!(
        (repair.goal, repair.made, repair.attempts, repair.until, repair.judging),
        (goal.task, false, 0, None, None)
    );
    assert_eq!(repair.failing.as_ref(), [Box::from(b"suite.alpha".as_slice())]);
    let why = format!("task {} ended and slow run 2 still fails 1 of its tests", goal.task);
    assert_eq!(back.why.as_deref(), Some(why.as_bytes()));
    let words = news(&world, triager);
    assert!(
        words
            .iter()
            .any(|word| core::str::from_utf8(&word.words).unwrap().lines().nth(2) == Some(&format!("Back: {why}")))
    );
    assert_eq!(tier(&world).record.last_run, Some(2));
}

#[test]
fn a_dropped_owned_red_holds_until_a_run_passes_then_leaves_mine_and_is_erasable() {
    let (mut world, triager) = world_with_wait(temper_engine_domain_forge_change::Wait::Landed);
    tiers::sign_in(&mut world);
    let milestone = milestones::milestone(&mut world, b"Observed repairs");
    let goal = milestones::goal_with_words(&mut world, milestone, false, b"R3 Observe a dropped red");
    let change = tiers::produce(&mut world, &goal, 94, b"failures", b"suite.alpha\n");
    until(&mut world, RUN_TICKS * 3, "owned red filed after landing", |world| {
        matches!(task(world, change).phase, tasks::Phase::Ended(_))
            && tier(world).record.sequence == 2
            && tier(world).posting.is_none()
    });
    let finding = findings(&world)[0].clone();
    assert_eq!(finding.blame.as_ref().unwrap().strength, forge_top::BlameStrength::Owned);
    assert!(!finding.erasable());
    let triager = world.assigned.iter().find(|run| run.task == triager).unwrap().clone();
    let answer = world.scripted_call(
        &triager,
        401,
        engine::Tool::Finding(engine::FindingCall::Triage {
            number: finding.number,
            act: forge_top::Triage::Drop(b"Not pursuing".as_slice().into()),
        }),
    );
    assert!(
        matches!(answer, engine::CallAnswer::Finding(answer) if matches!(answer.as_ref(), engine::FindingToolAnswer::Write(forge_top::FindingReply { result: Ok(forge_top::FindingDone::Dropped), .. })))
    );
    assert_eq!(findings(&world)[0].state, forge_top::FindingState::Dropped);
    assert!(!findings(&world)[0].erasable());
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"file", b"unchanged failures", 1).unwrap();
    until(&mut world, RUN_TICKS * 3, "dropped red still holds", |world| {
        tier(world).record.sequence == 3 && tier(world).posting.is_none()
    });
    assert_eq!(findings(&world).len(), 1);
    assert_eq!(findings(&world)[0].number, finding.number);
    assert!(findings(&world)[0].uncleared_red());
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"failures", b"", 1).unwrap();
    until(&mut world, RUN_TICKS * 2, "run passes and clears dropped red", |world| {
        tier(world).record.sequence == 4 && tier(world).posting.is_none()
    });
    let cleared = findings(&world)[0];
    assert_eq!(cleared.state, forge_top::FindingState::Dropped);
    assert_eq!(cleared.cleared.unwrap().run, 4);
    assert!(cleared.erasable());
    let answer = world.scripted_call(
        &triager,
        402,
        engine::Tool::Finding(engine::FindingCall::List { state: None, mine: true }),
    );
    let engine::CallAnswer::Finding(answer) = answer else { panic!("mine list") };
    let engine::FindingToolAnswer::List(list) = answer.as_ref() else { panic!("mine document") };
    assert!(list.rows.iter().all(|row| row.number != finding.number));
}
