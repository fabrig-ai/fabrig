//! Root stories for temper/docs/design/domain/after-landing-runs.md, 2–3, and temper/docs/design/domain/after-landing.md, 5–6 and 12.
use super::*;
use temper_engine_domain_forge_change::State;
use temper_engine_domain_forge_tiers as policy;
use temper_engine_domain_world::tier_runs::{
    self, LANDING_TICKS, RUN_TICKS, SEED, Tier, change, change_state, merge, produce_delegated, restart_cut, task,
    tier, until,
};
pub(super) use temper_engine_domain_world::tier_task_show as task_show;
#[path = "tiers/attempts.rs"]
mod attempts;
#[path = "tiers/named_tests.rs"]
mod named_tests;
#[path = "tiers/post.rs"]
mod post;
#[path = "tiers/proofs.rs"]
mod proofs;

fn chat_world(turn: bool, options: Tier) -> (World, engine::Assignment) {
    start_chat(tier_runs::world(turn, options))
}

fn start_chat(world: World) -> (World, engine::Assignment) {
    start_chat_on(world, protocol::hello_slots(Token::new(7), 2, Box::new([])))
}

fn start_chat_on(world: World, hello: engine::Event) -> (World, engine::Assignment) {
    start_chat_with_files(world, hello, &[])
}

fn start_chat_with_files(world: World, hello: engine::Event, files: &[(&[u8], &[u8])]) -> (World, engine::Assignment) {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method_with, start_change_owner};
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method_with(world, ChangeOwner::Untracked, false, bound, files);
    world.send(hello);
    // The coordinator funds four producers while their landed changes remain live.
    let owner = start_change_owner(&mut world, 92, &[b'x'; 128], tasks::TemplateBudget::AsAllowed { cap: Some(400) });
    (world, owner)
}

pub(super) fn baseline(world: &mut World) {
    until(world, RUN_TICKS, "baseline judged", |world| {
        tier(world).record.sequence == 1 && tier(world).posting.is_none()
    });
    // The 90-second baseline outlives the fixture's 60-second sign-in.
    sign_in(world);
}

#[test]
fn a_tier_task_names_the_execution_it_dispatched() {
    let (mut world, _) = chat_world(false, Tier::default());
    until(&mut world, LANDING_TICKS, "baseline dispatched", |world| {
        world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Dispatch { .. }))
    });
    let row = tier(&world);
    let run = row.record.run.as_ref().expect("baseline running");
    let words = std::str::from_utf8(&task(&world, row.task.expect("tier task")).spec.words).expect("task words");
    assert!(words.contains("org/repo"), "repository missing from task words: {words}");
    assert!(words.contains("temper/tier/slow.1"), "owned branch missing from task words: {words}");
    let commit = String::from_utf8(forge_top::commit_text(&run.tip).into_vec()).expect("full forge commit");
    assert!(words.contains(&commit), "tested commit missing from task words: {words}");
}

/// Refresh the fixture owner only after its current sign-in expires.
pub(super) fn sign_in(world: &mut World) {
    let valid = world.store.rows.values().any(|row| {
        matches!(row,
        Record::Core(jig_domain_core::Record::People(people::Stored::SignIn { number, expires, .. }))
            if Some(*number) == world.signed_in && *expires > world.env.wall)
    });
    if !valid {
        world.signed_in = None;
        world.sign_in();
    }
}

pub(super) fn produce(world: &mut World, chat: &engine::Assignment, call: u64, path: &[u8], content: &[u8]) -> u64 {
    let answer = change_tool::change(world, chat, call, None, b"Small fix");
    produce_delegated(world, answer, b"main", path, content)
}

fn panel(world: &mut World, number: u64) -> forge_top::PanelStep {
    sign_in(world);
    let watch = Token::new(world.env.now.as_nanos());
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher: watch,
        sign_in: world.signed_in.expect("owner signed in"),
        subject: jig_domain_core::documents::Watched::Application {
            scope: people::ApplicationScope::Project(1),
            connector: 0,
            subject: Token::new(number),
        },
        window: jig_domain_core::documents::Window { rows: 0, after: None },
    }));
    until(world, LANDING_TICKS, "panel read", |world| world.panels.iter().any(|(watcher, _)| *watcher == watch));
    let step = world.panels.iter().rev().find(|(watcher, _)| *watcher == watch).expect("panel").1.step.clone();
    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: watch }));
    step
}

fn verifying(world: &mut World, number: u64) {
    assert!(!matches!(task(world, number).phase, tasks::Phase::Ended(_)), "no result before verification");
    assert!(matches!(panel(world, number), forge_top::PanelStep::Verifying { .. }));
}

pub(super) fn result(world: &World, number: u64) -> &str {
    let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Change { words, .. })) = &task(world, number).phase
    else {
        panic!("change {number} done: {:?}", task(world, number).phase)
    };
    std::str::from_utf8(words).expect("result words")
}

pub(super) fn cleared(world: &mut World, number: u64) {
    until(world, RUN_TICKS * 3, "change cleared", |world| matches!(task(world, number).phase, tasks::Phase::Ended(_)));
    assert!(matches!(change_state(world, number), State::Cleared { .. }));
    assert!(matches!(panel(world, number), forge_top::PanelStep::Cleared { uncleared: false, .. }));
    assert!(result(world, number).contains("Landed:"), "result is given at cleared");
}

fn cleared_result(world: &World, number: u64, run: u64, repaired: bool) {
    let words = result(world, number);
    let cleared = if repaired {
        format!("Cleared by slow run {run}, which passed the failures blamed on it.")
    } else {
        format!("Cleared by slow run {run}.")
    };
    assert!(
        words.find("Landed:").zip(words.find(&cleared)).is_some_and(|(landed, cleared)| cleared < landed),
        "seed={SEED}, simulated={:?}: expected {cleared:?} before Landed:, got {words:?}",
        world.env.now
    );
}

fn tier_done(world: &World, number: u64, expected: &str) {
    let words: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))
                if matches!(row.executor(), tasks::Executor::Procedure { connector: 0, code: 4 }) =>
            {
                let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words, .. })) = &row.phase
                else {
                    return None;
                };
                Some(std::str::from_utf8(words).expect("tier words"))
            }
            _ => None,
        })
        .collect();
    assert!(words.contains(&expected), "tier run {number}: {words:?}");
}

fn green(turn: bool) -> (World, u64) {
    let (mut world, chat) = chat_world(turn, Tier::default());
    baseline(&mut world);
    let number = produce(&mut world, &chat, 93, b"file", b"small fix");
    verifying(&mut world, number);
    until(&mut world, RUN_TICKS, "tier judged", |world| {
        tier(world).record.sequence == 2 && tier(world).posting.is_none()
    });
    tier_done(&world, 2, "Tier slow run 2: green, cleared 1 landing");
    cleared(&mut world, number);
    eprintln!("seed={SEED}, simulated={:?}", world.env.now);
    (world, number)
}

#[test]
fn a_chats_change_waits_for_main_to_clear_it() {
    let _ = green(false);
}

#[test]
fn two_landings_during_one_run_clear_in_the_next() {
    let _ = two_landings();
}

fn two_landings() -> (World, [u64; 2]) {
    let (mut world, chat) = chat_world(false, Tier::default());
    let a = produce(&mut world, &chat, 93, b"file", b"first fix");
    verifying(&mut world, a);
    let b = produce(&mut world, &chat, 94, b"file", b"second fix");
    verifying(&mut world, b);
    assert_eq!(tier(&world).record.run.as_ref().expect("baseline running").number, 1);
    until(&mut world, RUN_TICKS, "next run covers both", |world| {
        tier(world).record.run.as_ref().is_some_and(|run| run.number == 2)
    });
    let run = tier(&world).record.run.as_ref().expect("range run");
    assert_eq!(
        run.landings.iter().map(|landing| landing.commit).collect::<Vec<_>>(),
        [merge(&world, a), merge(&world, b)]
    );
    until(&mut world, RUN_TICKS, "range judged", |world| {
        tier(world).record.sequence == 2 && tier(world).posting.is_none()
    });
    tier_done(&world, 2, "Tier slow run 2: green, cleared 2 landings");
    cleared(&mut world, a);
    cleared(&mut world, b);
    eprintln!("seed={SEED}, simulated={:?}", world.env.now);
    (world, [a, b])
}

fn red_range() -> (World, engine::Assignment, [u64; 3]) {
    let (world, chat) = chat_world(false, Tier::default());
    let (world, numbers, _) = red_range_in(world, &chat, None);
    (world, chat, numbers)
}

fn red_range_in(
    mut world: World,
    chat: &engine::Assignment,
    jobs: Option<&mut Vec<attempts::CompletedJob>>,
) -> (World, [u64; 3], u64) {
    // The first key equals the baseline; the second introduces both failures.
    let a = produce(&mut world, chat, 93, b"docs", b"only documentation");
    verifying(&mut world, a);
    let b = produce(&mut world, chat, 94, b"failures", tier_runs::FAILURES);
    verifying(&mut world, b);
    let c = produce(&mut world, chat, 95, b"file", b"unrelated edit");
    verifying(&mut world, c);
    assert_eq!(tier(&world).record.run.as_ref().expect("baseline running").number, 1);
    until(&mut world, RUN_TICKS, "next run covers three landings", |world| {
        tier(world).record.run.as_ref().is_some_and(|run| run.number == 2)
    });
    assert_eq!(
        tier(&world)
            .record
            .run
            .as_ref()
            .expect("red range")
            .landings
            .iter()
            .map(|landing| landing.commit)
            .collect::<Vec<_>>(),
        [merge(&world, a), merge(&world, b), merge(&world, c)]
    );
    let run_task = tier(&world).task.expect("range task");
    let runs = observe_range(&mut world, run_task, jobs);
    until(&mut world, LANDING_TICKS, "blamed change red", |world| matches!(change_state(world, b), State::Red { .. }));
    assert!(!matches!(task(&world, b).phase, tasks::Phase::Ended(_)));
    let forge_top::PanelStep::Red { tiers, .. } = panel(&mut world, b) else { panic!("red panel") };
    assert_eq!(tiers.as_ref(), [Box::<[u8]>::from("slow run 2 · owns 2 tests: suite.alpha, suite.beta".as_bytes())]);
    assert_eq!(
        tier(&world).record.failing,
        policy::Failures::Tests(Box::new([b"suite.alpha".as_slice().into(), b"suite.beta".as_slice().into(),]))
    );
    red_dispatches(&world, merge(&world, b));
    red_task_words(&world, run_task, merge(&world, c), merge(&world, b), runs);
    cleared(&mut world, a);
    cleared(&mut world, c);
    eprintln!("seed={SEED}, simulated={:?}", world.env.now);
    (world, [a, b, c], run_task)
}

#[test]
fn a_red_range_reruns_and_skips_the_unchanged_landing() {
    let _ = red_range();
}

#[test]
fn a_later_run_passing_the_blamed_tests_repairs_red() {
    let _ = repaired();
}

fn repaired() -> (World, [u64; 2]) {
    let (mut world, chat, [_, red, _]) = red_range();
    let repair = produce(&mut world, &chat, 96, b"failures", b"");
    verifying(&mut world, repair);
    assert!(
        matches!(panel(&mut world, red), forge_top::PanelStep::Red { .. }),
        "red survives until the repair run judges"
    );
    until(&mut world, RUN_TICKS, "repair judged", |world| {
        tier(world).record.sequence == 3 && tier(world).posting.is_none()
    });
    tier_done(&world, 3, "Tier slow run 3: green, cleared 1 landing");
    cleared(&mut world, red);
    cleared(&mut world, repair);
    eprintln!("seed={SEED}, simulated={:?}", world.env.now);
    (world, [red, repair])
}

#[test]
fn a_silent_runner_past_the_bound_ends_landed_uncleared() {
    const BOUND_MS: u64 = 60_000; // This story exercises the project's verification timeout itself.
    let (mut world, chat) = chat_world(false, Tier { silent: true, bound_ms: BOUND_MS, ..Tier::default() });
    let number = produce(&mut world, &chat, 93, b"file", b"small fix");
    verifying(&mut world, number);
    let State::Landed { since, .. } = change(&world, number).change.state else { panic!("verifying") };
    until(&mut world, RUN_TICKS, "verification bound", |world| {
        matches!(task(world, number).phase, tasks::Phase::Ended(_))
    });
    assert!(world.env.wall.as_nanos() >= since.as_nanos() + Duration::from_millis(BOUND_MS).as_nanos());
    assert!(matches!(change_state(&world, number), State::Uncleared { .. }));
    assert!(matches!(panel(&mut world, number), forge_top::PanelStep::Cleared { uncleared: true, .. }));
    assert!(
        result(&world, number).contains("Not cleared: no verdict within the verification bound."),
        "{:?}",
        result(&world, number)
    );
    assert_eq!(tier(&world).record.sequence, 0, "silent workflow gives no verdict");
    assert!(tier(&world).record.run.is_some());
    let run = task(&world, tier(&world).task.expect("live tier task"));
    assert!(matches!(run.phase, tasks::Phase::Active(_)));
    assert!(run.spec.words.starts_with(b"Tier slow run 1\n"));
    eprintln!("seed={SEED}, simulated={:?}", world.env.now);
}

fn ended_at_landing(turn: bool) {
    let options = Tier { wait: temper_engine_domain_forge_change::Wait::Landed, ..Tier::default() };
    let (mut world, chat) = chat_world(turn, options);
    let number = produce(&mut world, &chat, 93, b"file", b"small fix");
    until(&mut world, LANDING_TICKS, "change ended at landing", |world| {
        matches!(task(world, number).phase, tasks::Phase::Ended(_))
    });
    let commit = merge(&world, number);
    assert!(matches!(change(&world, number).change.state, State::Landed { .. }));
    assert!(
        !world
            .store
            .rows
            .contains_key(&Key::Forge(forge_top::Key::Verification { repository: forge_world::REPO, commit }))
    );
    let words = result(&world, number);
    assert!(words.starts_with(std::str::from_utf8(&forge_top::commit_text(&commit)).expect("commit text")), "{words}");
    assert!(words.contains("Ended at landing; after landing judges it later."), "{words}");
    assert_eq!(tier(&world).record.sequence, 0, "baseline has not judged yet");
    let branch = change(&world, number).branch.clone();
    assert!(
        world.writes.iter().any(
            |write| matches!(write, skein_forge::api::Write::DeleteBranch { branch: deleted } if *deleted == branch)
        ),
        "branch deleted as the change closes"
    );
}

#[test]
fn a_queued_change_ends_at_landing_before_the_tier_runs() {
    ended_at_landing(false);
}

#[test]
fn a_change_by_turn_ends_at_landing_before_the_tier_runs() {
    ended_at_landing(true);
}

#[test]
fn switching_to_landed_ends_verifying_and_red_changes_and_later_posts_from_the_log() {
    let mut world = tier_runs::news_world();
    world.adopt();
    let mut event = protocol::hello_slots(Token::new(7), 2, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("worker hello")
    };
    hello.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    world.send(event);
    let goal = tier_runs::goal(&mut world, 92);
    baseline(&mut world);
    let red = produce(&mut world, &goal, 93, b"failures", b"suite.alpha\n");
    until(&mut world, RUN_TICKS * 3, "first change red", |world| {
        matches!(change(world, red).change.state, State::Red { .. }) && tier(world).posting.is_none()
    });
    let before = tier_runs::red_news(&world, goal.task).len();
    assert_eq!(before, 1);
    let verifying = produce(&mut world, &goal, 94, b"failures", b"suite.alpha\nsuite.beta\n");
    assert!(matches!(change(&world, verifying).change.state, State::Landed { .. }));
    until(&mut world, LANDING_TICKS, "restart cut", restart_cut);
    world.restart_with_change_wait(temper_engine_domain_forge_change::Wait::Landed, &[red, verifying]);
    until(&mut world, LANDING_TICKS, "switched changes end", |world| {
        [red, verifying].iter().all(|number| matches!(task(world, *number).phase, tasks::Phase::Ended(_)))
    });
    for number in [red, verifying] {
        let commit = merge(&world, number);
        assert_eq!(change(&world, number).change.state, State::Uncleared { merge: commit });
        assert!(
            result(&world, number)
                .contains("Not cleared: its project now ends a change at its landing; after landing judges it later."),
            "{}",
            result(&world, number)
        );
        assert!(
            !world
                .store
                .rows
                .contains_key(&Key::Forge(forge_top::Key::Verification { repository: forge_world::REPO, commit }))
        );
    }
    until(&mut world, RUN_TICKS * 3, "later red posts from log", |world| {
        tier(world).record.sequence == 3 && tier(world).posting.is_none()
    });
    let pull = change(&world, verifying).pull.expect("member pull");
    assert!(world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Post { number, body, .. } if *number == pull && body.starts_with(b"Red: slow run 3 blames this landing for suite.beta."))));
    assert!(
        tier_runs::red_news(&world, goal.task)
            .iter()
            .all(|word| !String::from_utf8_lossy(&word.words).contains("tier slow run 3")),
        "switched project sends no further red"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one switch checks the same verdict through restore, release and the next run"
)]
fn switching_a_red_landing_files_its_verdict_once_and_holds_the_next_runs_ids() {
    let mut world = tier_runs::findings_world();
    world.adopt();
    let mut event = protocol::hello_slots(Token::new(7), 3, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("worker hello")
    };
    hello.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    world.send(event);
    let milestone = milestones::milestone(&mut world, b"Switched reds");
    let tasks::Party::Person(person) = task(&world, milestone).requester else { panic!("milestone maker") };
    let goal = milestones::goal_with_words(
        &mut world,
        milestone,
        false,
        b"R2 Reds blamed\n\nDraft: temper/docs/design/draft/after-landing-repairs.md",
    );
    baseline(&mut world);
    // Three green observations put the blamed landing in run 5, not the baseline.
    for sequence in 2..=4 {
        fake::advance(
            &mut world.fake,
            &world.fake_env,
            b"org/repo",
            b"main",
            b"file",
            format!("green {sequence}").as_bytes(),
            1,
        )
        .unwrap();
        until(&mut world, RUN_TICKS, "green range judged", |world| {
            tier(world).record.sequence == sequence && tier(world).posting.is_none()
        });
    }
    sign_in(&mut world);
    let number = produce(&mut world, &goal, 94, b"failures", b"x\ny\n");
    until(&mut world, RUN_TICKS * 3, "landing red in run 5", |world| {
        matches!(change(world, number).change.state, State::Red { .. }) && tier(world).posting.is_none()
    });
    assert_eq!(tier(&world).record.sequence, 5);
    let commit = merge(&world, number);
    let rows = red_findings::findings(&world);
    let [finding] = rows.as_slice() else { panic!("one finding under cleared: {rows:?}") };
    assert_eq!(finding.title.as_ref(), b"Red after landing on main: tier slow");
    assert_eq!((finding.state, finding.goal), (forge_top::FindingState::Routed, Some(goal.task)));
    let red_news = tier_runs::red_news(&world, goal.task);
    let [notice] = red_news.as_slice() else { panic!("one red notice: {red_news:?}") };
    let body = String::from_utf8_lossy(&finding.body);
    let commit_text = forge_top::commit_text(&commit);
    let commit_text = std::str::from_utf8(&commit_text).unwrap();
    let first = format!("Red after landing: tier slow run 5 blames landing {commit_text} on main: 2 failing.");
    assert_eq!(body.lines().next(), Some(first.as_str()));
    assert_eq!(&finding.body, &notice.words);
    assert!(body.contains("\nx\ny\n"), "{body}");
    assert!(body.contains("Run: "), "{body}");
    assert!(body.contains("End of job "), "{body}");
    let finding = (*finding).clone();
    until(&mut world, LANDING_TICKS, "restart cut", restart_cut);
    world.restart_with_change_wait(temper_engine_domain_forge_change::Wait::Landed, &[number]);
    until(&mut world, LANDING_TICKS, "switched change ended", |world| {
        matches!(task(world, number).phase, tasks::Phase::Ended(_))
    });
    assert_eq!(change(&world, number).change.state, State::Uncleared { merge: commit });
    assert!(result(&world, number).contains("Not cleared: its project now ends a change at its landing"));
    assert!(
        !world
            .store
            .rows
            .contains_key(&Key::Forge(forge_top::Key::Verification { repository: forge_world::REPO, commit }))
    );
    assert_eq!(red_findings::findings(&world), [&finding], "the switch keeps the original finding and body");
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
                }])
            }])
        })
    );
    let signature = finding.signature.as_ref().expect("tier signature");
    assert_eq!(signature.repository, forge_world::REPO);
    assert_eq!(signature.source.as_ref(), b"slow");
    assert_eq!(signature.ids.as_ref(), [Box::from(b"x".as_slice()), Box::from(b"y".as_slice())]);
    assert!(!signature.many);
    assert!(!signature.first.is_empty(), "the original failing job's log is available");
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"file", b"unrelated", 1).unwrap();
    until(&mut world, RUN_TICKS * 3, "inherited red judged", |world| {
        tier(world).record.sequence == 6 && tier(world).posting.is_none()
    });
    assert_eq!(
        tier(&world).record.failing,
        policy::Failures::Tests(Box::new([b"x".as_slice().into(), b"y".as_slice().into()]))
    );
    assert_eq!(red_findings::findings(&world), [&finding]);
}

#[test]
fn a_change_landed_by_turn_waits_for_main_to_clear_it() {
    let _ = green(true);
}

#[test]
fn a_cleared_chat_result_names_its_tier_run() {
    let (world, number) = green(false);
    cleared_result(&world, number, 2, false);
}

#[test]
fn a_cleared_result_reaches_its_requester_and_the_ctl_document_after_restart() {
    use jig_domain_core::{documents, reads};
    let (mut world, number) = green(false);
    let tasks::Party::Task(requester) = task(&world, number).requester else { panic!("chat requester") };
    until(&mut world, LANDING_TICKS, "result delivered", |world| {
        task(world, requester).inbox.iter().any(|word| word.from == tasks::Party::Task(number))
    });
    let delivered = task(&world, requester)
        .inbox
        .iter()
        .find(|word| word.from == tasks::Party::Task(number))
        .expect("delivered result");
    assert!(std::str::from_utf8(&delivered.words).expect("result text").contains("Cleared by slow run 2."));
    until(&mut world, LANDING_TICKS, "restart cut", restart_cut);
    world.restart_same();
    until(&mut world, LANDING_TICKS, "restarted", |world| world.root.ready());
    sign_in(&mut world);
    let Some(reads::Answer::Document(document)) = super::paths::read(&mut world, reads::Read::Result { task: number })
    else {
        panic!("ctl result read")
    };
    let documents::Document::Result(result) = *document else { panic!("result document") };
    let documents::Ending::Done(documents::ResultValue::Change { words, .. }) = result.ending else {
        panic!("landed result")
    };
    assert!(!words.cut);
    assert!(std::str::from_utf8(&words.bytes).expect("document text").contains("Cleared by slow run 2."));
}

#[test]
fn both_landing_results_name_the_run_that_cleared_them() {
    let (world, numbers) = two_landings();
    for number in numbers {
        cleared_result(&world, number, 2, false);
    }
}

#[test]
fn unblamed_results_name_the_red_run_that_cleared_them() {
    let (world, _, [a, _, c]) = red_range();
    for number in [a, c] {
        cleared_result(&world, number, 2, false);
    }
}

#[test]
fn a_repaired_result_names_the_run_that_passed_its_failures() {
    let (world, [red, repair]) = repaired();
    cleared_result(&world, red, 3, true);
    cleared_result(&world, repair, 3, false);
}

#[test]
fn a_cleared_by_turn_result_names_its_tier_run() {
    let (world, number) = green(true);
    cleared_result(&world, number, 2, false);
}

#[test]
fn a_change_into_a_goals_unfollowed_branch_ends_at_landed() {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method, start_change_owner};
    let world = tier_runs::world(false, Tier::default());
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method(world, ChangeOwner::BranchChanges, false, bound);
    world.send(protocol::hello_slots(Token::new(7), 2, Box::new([])));
    let main = world.main_tip();
    let goal = start_change_owner(&mut world, 92, b"Make a small fix on my branch", tasks::TemplateBudget::Amount(400));
    let branch = goal_branch::goal_branch(goal.task);
    assert!(goal_branch::forge_hold(&world, &branch).is_some());
    baseline(&mut world);
    let answer = change_tool::change(&mut world, &goal, 93, None, b"Small fix");
    let number = produce_delegated(&mut world, answer, &branch, b"file", b"goal edit");
    until(&mut world, LANDING_TICKS, "unfollowed change done", |world| {
        matches!(task(world, number).phase, tasks::Phase::Ended(_))
    });
    assert_eq!(panel(&mut world, number), forge_top::PanelStep::Landed { merge: merge(&world, number) });
    let words = result(&world, number);
    let destination = format!("merged into {} as", std::str::from_utf8(&branch).expect("goal branch name"));
    assert!(words.contains(&destination), "{words}");
    assert!(!words.contains("Cleared by"), "unfollowed branch keeps its landed result");
    assert_eq!(world.fake.branch(b"org/repo", b"main"), Some(main));
    let goal = world.fake.branch(b"org/repo", &branch).expect("goal tip");
    assert_eq!(translate::commit(goal), merge(&world, number));
    assert_eq!(tier(&world).record.sequence, 1);
    assert!(tier(&world).record.run.is_none());
    let workflows: Vec<_> = world
        .writes
        .iter()
        .filter_map(|write| match write {
            skein_forge::api::Write::Dispatch { workflow, .. } => Some(workflow.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(workflows, [b"slow.yml".as_slice()], "the goal branch starts no tier run");
    tier_done(&world, 1, "Tier slow run 1: green, cleared 0 landings");
    eprintln!("seed={SEED}, simulated={:?}", world.env.now);
}

fn dispatched_runs(world: &World) -> Vec<skein_fake_forge_domain::api::Run> {
    let raw::Answer::Runs(runs) = world
        .fake
        .inspect(
            &world.fake_env.limits,
            b"org/repo",
            &raw::Read::Runs {
                workflow: Some(b"slow.yml".as_slice().into()),
                commit: None,
                number: None,
                page: 1,
                limit: 100,
            },
        )
        .expect("forge runs")
    else {
        panic!("forge runs")
    };
    runs.into_vec().into_iter().filter(|run| run.event == raw::RunEvent::Dispatch).collect()
}

fn execution_words(world: &World, number: u64) -> &str {
    std::str::from_utf8(&task(world, number).spec.words).expect("execution words")
}

fn task_show_world() -> World {
    let mut world = task_show::world();
    let key = Key::Forge(forge_top::Key::Tier { repository: forge_world::REPO, tier: b"slow".as_slice().into() });
    until(&mut world, LANDING_TICKS, "tier scheduling opened", |world| world.store.rows.contains_key(&key));
    world
}

#[test]
fn a_running_tier_task_keeps_the_forge_link_through_completion_and_restart() {
    let mut world = task_show_world();
    until(&mut world, LANDING_TICKS, "forge link projected while running", |world| {
        tier(world).task.is_some_and(|number| execution_words(world, number).contains("forge run "))
            && restart_cut(world)
    });
    let number = tier(&world).task.expect("running tier task");
    let run = dispatched_runs(&world).into_iter().next().expect("baseline dispatch");
    assert_eq!(run.state, raw::RunState::Running);
    let before = execution_words(&world, number).to_owned();
    task_show::assert_words(&mut world, number, &before);
    assert!(before.contains(&format!("forge run {} http://forge/org/repo/actions/runs/{}", run.number, run.number)));
    world.restart_same();
    until(&mut world, RUN_TICKS, "baseline completed after restart", |world| {
        tier(world).record.sequence == 1
            && tier(world).posting.is_none()
            && restart_cut(world)
            && matches!(task(world, number).phase, tasks::Phase::Ended(_))
    });
    assert!(execution_words(&world, number).contains(&before));
    assert!(world.writes.iter().any(|write| matches!(write,
        skein_forge::api::Write::DeleteBranch { branch } if branch.as_ref() == b"temper/tier/slow.1")));
    let completed = task(&world, number).clone();
    world.restart_same();
    for _ in 0..LANDING_TICKS {
        tier_runs::tick(&mut world);
    }
    assert_eq!(task(&world, number).spec, completed.spec);
    task_show::assert_words(&mut world, number, &before);
}

#[test]
fn a_cancelled_tier_task_restarts_with_its_next_number_and_branch() {
    let mut world = task_show_world();
    until(&mut world, LANDING_TICKS, "baseline running", |world| {
        tier(world).task.is_some_and(|number| execution_words(world, number).contains("forge run "))
            && restart_cut(world)
    });
    let number = tier(&world).task.expect("running baseline task");
    assert_eq!(tier(&world).record.run.as_ref().unwrap().number, 1);
    assert_eq!(dispatched_runs(&world)[0].state, raw::RunState::Running);
    cancel_task(&mut world, number);
    assert!(matches!(task(&world, number).phase, tasks::Phase::Ended(tasks::Ending::Cancelled { .. })));
    assert_ne!(tier(&world).task, Some(number), "the close decision drops its tier task");
    assert_eq!(tier(&world).record.sequence, 1);
    until(&mut world, LANDING_TICKS, "cancelled run restart cut", restart_cut);
    world.restart_same();
    until(&mut world, LANDING_TICKS, "next tier run dispatched", |world| {
        world.writes.iter().any(|write| {
            matches!(write,
            skein_forge::api::Write::Dispatch { branch, .. } if branch.as_ref() == b"temper/tier/slow.2")
        })
    });
    assert_eq!(tier(&world).record.sequence, 1);
    assert_eq!(tier(&world).record.run.as_ref().unwrap().number, 2);
    assert_ne!(tier(&world).task, Some(number));
    assert!(!world.writes.iter().any(|write| matches!(write,
        skein_forge::api::Write::DeleteBranch { branch } if branch.as_ref() == b"temper/tier/slow.1")));
}

fn assert_part_words(
    world: &World,
    number: u64,
    label: &str,
    branch: &[u8],
    commit: skein_forge::api::Commit,
    forge_run: u64,
) {
    let words = execution_words(world, number);
    let commit = String::from_utf8(forge_top::commit_text(&commit).into_vec()).expect("full forge commit");
    let branch = std::str::from_utf8(branch).expect("branch");
    let expected = format!(
        "{label}: commit {commit}, branch {branch}, forge run {forge_run} http://forge/org/repo/actions/runs/{forge_run}"
    );
    assert!(words.contains(&expected), "missing {expected}: {words}");
}

fn observe_range(world: &mut World, task: u64, mut jobs: Option<&mut Vec<attempts::CompletedJob>>) -> Vec<raw::Run> {
    let mut written = 0;
    let mut runs = Vec::<raw::Run>::new();
    for _ in 0..RUN_TICKS * 5 {
        assert_dispatch_words(world, task, &world.writes[written..]);
        written = world.writes.len();
        for run in dispatched_runs(world) {
            if let Some(jobs) = jobs.as_mut()
                && run.state == raw::RunState::Completed
                && !jobs.iter().any(|entry| entry.run.id == run.id)
            {
                jobs.push(attempts::completed_job(world, &run));
            }
            if !runs.iter().any(|seen| seen.id == run.id) {
                runs.push(run);
            }
        }
        if tier(world).record.sequence == 2 && tier(world).posting.is_none() {
            let words = execution_words(world, task).to_owned();
            task_show::assert_words(world, task, &words);
            return runs;
        }
        tier_runs::tick(world);
    }
    panic!("red range did not finish");
}

fn red_dispatches(world: &World, commit: skein_forge::api::Commit) {
    let dispatches: Vec<_> = world
        .writes
        .iter()
        .filter_map(|write| match write {
            skein_forge::api::Write::Dispatch { workflow, branch, inputs } if workflow.as_ref() == b"slow.yml" => {
                Some((
                    branch.as_ref(),
                    inputs
                        .iter()
                        .find(|input| input.name.as_ref() == b"temper_tests")
                        .map(|input| input.value.as_ref()),
                ))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        dispatches,
        [
            (b"temper/tier/slow.1".as_slice(), None),
            (b"temper/tier/slow.2".as_slice(), None),
            (b"temper/tier/slow.2".as_slice(), Some(tier_runs::FAILURES)),
            (b"temper/tier/slow.2.1".as_slice(), Some(tier_runs::FAILURES)),
        ],
        "whole, confirming rerun, then oldest changed landing; documentation skipped"
    );
    let probes: Vec<_> = world
        .writes
        .iter()
        .filter_map(|write| match write {
            skein_forge::api::Write::CreateBranch { branch, commit } if branch.as_ref() == b"temper/tier/slow.2.1" => {
                Some(*commit)
            }
            _ => None,
        })
        .collect();
    assert_eq!(probes, [commit], "the second landing owns both tests");
}

fn red_task_words(
    world: &World,
    run_task: u64,
    tip: skein_forge::api::Commit,
    probe: skein_forge::api::Commit,
    mut runs: Vec<raw::Run>,
) {
    runs.sort_by_key(|run| run.number);
    assert!(runs.len() >= 3);
    let runs = &runs[runs.len() - 3..];
    for (run, label, branch, commit) in [
        (&runs[0], "Judged run", b"temper/tier/slow.2".as_slice(), tip),
        (&runs[1], "Failed-test rerun", b"temper/tier/slow.2".as_slice(), tip),
        (&runs[2], "Bisection probe", b"temper/tier/slow.2.1".as_slice(), probe),
    ] {
        assert_part_words(world, run_task, label, branch, commit, run.number);
    }
    let expected = format!(
        "Tier slow run 2: red, 2 tests failing, blamed on 1 landing\n{} owns: \"suite.alpha\"; change show {}\n{} owns: \"suite.beta\"; change show {}",
        String::from_utf8(forge_top::commit_text(&probe).into_vec()).expect("commit text is UTF-8"),
        change_for_merge(world, probe),
        String::from_utf8(forge_top::commit_text(&probe).into_vec()).expect("commit text is UTF-8"),
        change_for_merge(world, probe)
    );
    tier_done(world, 2, &expected);
}

fn assert_dispatch_words(world: &World, task: u64, writes: &[skein_forge::api::Write]) {
    for write in writes {
        let skein_forge::api::Write::Dispatch { workflow, branch, inputs } = write else { continue };
        if workflow.as_ref() != b"slow.yml" || !branch.starts_with(b"temper/tier/slow.2") {
            continue;
        }
        let label = if branch.as_ref() != b"temper/tier/slow.2" {
            "Bisection probe"
        } else if inputs.iter().any(|input| input.name.as_ref() == b"temper_tests") {
            "Failed-test rerun"
        } else {
            "Judged run"
        };
        let commit =
            &inputs.iter().find(|input| input.name.as_ref() == b"temper_commit").expect("dispatch commit").value;
        let commit = std::str::from_utf8(commit).expect("commit text");
        let branch = std::str::from_utf8(branch).expect("branch text");
        let expected = format!("{label}: commit {commit}, branch {branch}");
        assert!(execution_words(world, task).contains(&expected), "dispatch left before its task named {expected}");
    }
}

#[test]
fn closing_a_chat_with_a_red_landing_leaves_the_merged_pull_untouched() {
    let (mut world, chat) = chat_world(false, Tier::default());
    baseline(&mut world);
    let number = produce(&mut world, &chat, 93, b"failures", tier_runs::FAILURES);
    verifying(&mut world, number);
    until(&mut world, RUN_TICKS * 3, "landed change red", |world| {
        matches!(change_state(world, number), State::Red { .. })
    });
    let row = change(&world, number);
    let pull = row.pull.expect("landed pull");
    let commit = merge(&world, number);
    let branch = row.branch.clone();
    let before = world
        .fake
        .inspect(&world.fake_env.limits, b"org/repo", &raw::Read::Pull { number: pull })
        .expect("merged pull");
    let raw::Answer::Pull(snapshot) = &before else { panic!("pull snapshot") };
    assert_eq!(snapshot.state, raw::State::Closed);
    assert_eq!(snapshot.merged.map(translate::commit), Some(commit));
    assert!(world.fake.branch(b"org/repo", &branch).is_some());
    let writes = world.writes.len();
    close_red_chat(&mut world, chat.task, number);
    let event =
        world.protocol.answer(Token::new(7), chat.task, chat.attempt, 1, tasks::End::Parked, engine::Parts::none());
    world.send(event);
    until(&mut world, LANDING_TICKS, "chat closed after landed cancellation", |world| {
        matches!(task(world, chat.task).phase, tasks::Phase::Ended(_))
    });
    assert!(matches!(task(&world, number).phase, tasks::Phase::Ended(_)));
    assert_eq!(change(&world, number).change.state, State::Uncleared { merge: commit });
    assert!(
        matches!(panel(&mut world, number), forge_top::PanelStep::Cleared { merge, uncleared: true, .. } if merge == commit)
    );
    assert_eq!(world.fake.branch(b"org/repo", &branch), None);
    assert_eq!(world.fake.inspect(&world.fake_env.limits, b"org/repo", &raw::Read::Pull { number: pull }), Ok(before));
    for write in &world.writes[writes..] {
        assert!(
            !matches!(write, skein_forge::api::Write::Post { number, .. }
            | skein_forge::api::Write::Close { number } if *number == pull),
            "{write:?}"
        );
    }
    assert!(matches!(&task(&world, chat.task).phase,
        tasks::Phase::Ended(tasks::Ending::Cancelled { reason, .. }) if reason.as_ref() == b"walk done"));
}

fn close_red_chat(world: &mut World, chat: u64, change: u64) {
    sign_in(world);
    let mut operations = skein_lib::List::uncapped();
    for task in [change, chat] {
        operations
            .push(jig_domain_contract::ops::Op::Cancel { task, reason: b"walk done".as_slice().into(), grace: None })
            .expect("chat close operations");
    }
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent {
                scope: jig_domain_contract::requests::ApplicationScope::Project(1),
                ops: operations,
                compound: true,
            };
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(99)),
                    sign_in: world.signed_in.expect("owner session"),
                    key: [99; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
}

fn change_for_merge(world: &World, commit: skein_forge::api::Commit) -> u64 {
    for row in world.store.rows.values() {
        if let Record::Forge { row } = row
            && let forge_top::Stored::Verification(row) = row.as_ref()
            && row.commit == commit
        {
            return row.changes[0];
        }
    }
    panic!("retained landing");
}

#[test]
fn a_single_failed_landing_names_its_test_run_and_commit_after_restart() {
    let (mut world, red) = failed_landing(b"no-break\n", false);
    let merge = merge(&world, red);
    let forge_top::PanelStep::Red { merge: shown, tiers } = panel(&mut world, red) else { panic!("red panel") };
    assert_eq!(shown, merge);
    assert_eq!(tiers.as_ref(), [Box::<[u8]>::from("slow run 2 · owns 1 test: no-break".as_bytes())]);
    let expected = format!(
        "Tier slow run 2: red, 1 test failing, blamed on 1 landing\n{} owns: \"no-break\"; change show {red}",
        String::from_utf8(forge_top::commit_text(&merge).into_vec()).expect("commit text is UTF-8")
    );
    tier_done(&world, 2, &expected);
    until(&mut world, LANDING_TICKS, "restart cut", restart_cut);
    world.restart_same();
    tier_done(&world, 2, &expected);
}

fn failed_landing(failures: &[u8], many: bool) -> (World, u64) {
    let world = tier_runs::world(false, Tier::default());
    let mut client = world.env.limits.forge.client;
    // The selected full-length ID travels beside the commit and dispatch key.
    client.op_bytes = 1024;
    let (mut world, chat) = start_chat(world.with_forge_client(client));
    baseline(&mut world);
    // Admit the 257-byte selection input and a JUnit artifact with over sixteen cases.
    world.fake_env.limits.limits.body_bytes = 512;
    world.fake_env.limits.limits.content_bytes = 4096;
    let red = produce(&mut world, &chat, 93, b"failures", failures);
    verifying(&mut world, red);
    if !many {
        until(&mut world, RUN_TICKS, "whole run failed", |world| {
            tier(world).record.run.as_ref().is_some_and(|run| matches!(run.part, policy::Part::Rerun { .. }))
        });
    }
    until(&mut world, RUN_TICKS, "failed landing judged", |world| {
        tier(world).record.sequence == 2 && tier(world).posting.is_none()
    });
    until(&mut world, LANDING_TICKS, "red panel", |world| matches!(change_state(world, red), State::Red { .. }));
    (world, red)
}

#[test]
fn a_full_length_id_stays_in_the_panel_and_has_an_explicit_report_remainder() {
    let mut failures = vec![b'x'; 256];
    failures.push(b'\n');
    let (mut world, red) = failed_landing(&failures, false);
    let forge_top::PanelStep::Red { tiers, .. } = panel(&mut world, red) else { panic!("red panel") };
    assert!(tiers[0].ends_with(&[b'x'; 256]));
    let expected = format!(
        "Tier slow run 2: red, 1 test failing, blamed on 1 landing\nand 1 more failing test; change show {red}"
    );
    tier_done(&world, 2, &expected);
    until(&mut world, LANDING_TICKS, "restart cut", restart_cut);
    world.restart_same();
    tier_done(&world, 2, &expected);
}

#[test]
fn a_many_verdict_keeps_its_explicit_word_and_blamed_commit() {
    let mut failures = Vec::new();
    for at in (0..17).rev() {
        failures.extend_from_slice(format!("t{at:02}\n").as_bytes());
    }
    let (mut world, red) = failed_landing(&failures, true);
    let forge_top::PanelStep::Red { tiers, .. } = panel(&mut world, red) else { panic!("red panel") };
    assert_eq!(tiers.as_ref(), [Box::<[u8]>::from("slow run 2 · owns many tests".as_bytes())]);
    // The lowest sixteen, despite the report's descending order.
    let ids: Vec<_> = (0..16).map(|at| format!("t{at:02}")).collect();
    let quoted = ids.iter().map(|id| format!("\"{id}\"")).collect::<Vec<_>>().join(", ");
    let expected = format!(
        "Tier slow run 2: red, many tests failing, blamed on 1 landing\n{} owns: many tests; change show {red}\nIts report names: {quoted} and 1 more.",
        String::from_utf8(forge_top::commit_text(&merge(&world, red)).into_vec()).expect("commit text is UTF-8")
    );
    tier_done(&world, 2, &expected);
    let pull = change(&world, red).pull.expect("member pull");
    let names = ids.join(", ");
    let prefix =
        format!("Red: slow run 2 blames this landing for many tests; its report names {names}, and 1 more.\n\nRun: ");
    assert!(world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::Post { number, body, .. } if *number == pull && body.starts_with(prefix.as_bytes()))));
}

#[test]
fn any_task_reads_a_logged_landings_red_tests_and_many_report_names() {
    for many in [false, true] {
        let mut failures = Vec::new();
        for at in 0..if many { 17 } else { 2 } {
            failures.extend_from_slice(format!("suite::t{at:02}\n").as_bytes());
        }
        let (mut world, red) = failed_landing(&failures, many);
        let landing = merge(&world, red);
        let unlogged = change(&world, red).change.last_head.unwrap();
        assert_ne!(landing, unlogged);
        let tasks::Party::Task(caller) = task(&world, red).requester else { panic!("requester") };
        let caller = world.assigned.iter().rev().find(|run| run.task == caller).expect("unrelated chat run").clone();
        for (at, commit) in [landing, unlogged].into_iter().enumerate() {
            let raw_head = u64::from_be_bytes(commit[8..16].try_into().unwrap());
            world.external(
                1,
                raw::Op::Write(raw::Write::Status {
                    commit: raw_head,
                    context: b"own-check".as_slice().into(),
                    state: raw::Check::Passed,
                    description: b"forge description".as_slice().into(),
                    link: Box::new([]),
                }),
            );
            let input =
                format!(r#"{{"commit":"{}"}}"#, String::from_utf8(forge_top::commit_text(&commit).into_vec()).unwrap());
            let answer = change_tool::named_read(
                &mut world,
                &caller,
                500 + u32::try_from(at).unwrap(),
                b"read_checks",
                input.as_bytes(),
            );
            let engine::CallAnswer::ForgeRead(result) = &answer else { panic!("forge read") };
            let Ok(skein_forge::api::Answer::Checks(statuses)) = result.as_ref() else { panic!("checks") };
            assert!(statuses.iter().any(|row| row.context.as_ref() == b"own-check" && row.description.as_ref() == b"forge description"));
            if commit == unlogged {
                assert!(!statuses.iter().any(|row| {
                    row.description
                        .windows(b"found this landing red".len())
                        .any(|part| part == b"found this landing red")
                }));
                continue;
            }
            let local =
                statuses.iter().rfind(|row| row.context.as_ref() == b"temper/verdict/slow").expect("local red row");
            assert_eq!(local.check, skein_forge::api::Check::Failed);
            assert_eq!(local.job, None);
            let expected = if many {
                let names = (0..16).map(|at| format!("suite::t{at:02}")).collect::<Vec<_>>().join(", ");
                format!("slow run 2 found this landing red: many tests; its report names {names}, and 1 more.")
            } else {
                "slow run 2 found this landing red: suite::t00, suite::t01.".to_owned()
            };
            assert_eq!(local.description.as_ref(), expected.as_bytes());
            let rendered = temper_engine_smith::answer(&answer);
            assert!(!rendered.error());
            assert!(std::str::from_utf8(rendered.text()).unwrap().contains(&expected));
        }
    }
}

fn read_landing_checks(world: &mut World, caller: &engine::Assignment, commit: skein_forge::api::Commit) -> String {
    let digits = forge_top::commit_text(&commit);
    let digits = std::str::from_utf8(&digits).expect("hex commit");
    let input = format!(r#"{{"what":"checks","commit":"{digits}"}}"#);
    let (text, error) =
        temper_engine_domain_world::host_tool::forge_host_tool(world, caller, 500, b"read_ci", input.as_bytes());
    let text = String::from_utf8(text.into_vec()).expect("checks text");
    assert!(!error, "{text}");
    text
}

fn follow_job_line(world: &mut World, caller: &engine::Assignment, line: &str) -> (String, bool) {
    let fields = line.split_ascii_whitespace().collect::<Vec<_>>();
    let ["read_ci", "what=job", "commit", commit, "run", run, "job", job, "attempt", attempt] = fields.as_slice()
    else {
        panic!("a printed job pin: {line}");
    };
    let input = format!(r#"{{"what":"job","commit":"{commit}","run":{run},"job":{job},"attempt":{attempt}}}"#);
    let (text, error) =
        temper_engine_domain_world::host_tool::forge_host_tool(world, caller, 501, b"read_ci", input.as_bytes());
    (String::from_utf8(text.into_vec()).expect("job text"), error)
}

#[test]
fn a_red_landing_names_each_part_and_reads_the_rerun_log() {
    let (mut world, caller, [_, red, tip], _, [_, whole, rerun, probe]) = attempts::red_with_jobs();
    let red = merge(&world, red);
    let tip = merge(&world, tip);
    let words = read_landing_checks(&mut world, &caller, red);
    let whole_url = tier_runs::run_url(&whole.run);
    let local = words.lines().skip_while(|line| !line.starts_with("temper/verdict/slow:")).collect::<Vec<_>>();
    let [verdict, no_job, whole_row, whole_pin, rerun_row, rerun_pin, probe_row, probe_pin] = local.as_slice() else {
        panic!("red row then three pinned attempt rows: {words}");
    };
    assert_eq!(
        *verdict,
        format!("temper/verdict/slow: failed slow run 2 found this landing red: suite.alpha, suite.beta. {whole_url}")
    );
    assert_eq!(*no_job, "No job attempt resolved from this check's link.");
    for (entry, part, commit, row, pin) in [
        (&whole, "judged run", tip, whole_row, whole_pin),
        (&rerun, "failed-test rerun", tip, rerun_row, rerun_pin),
        (&probe, "bisection probe", red, probe_row, probe_pin),
    ] {
        let attempts::CompletedJob { run, job } = entry;
        let url = tier_runs::run_url(run);
        let digits = String::from_utf8(forge_top::commit_text(&commit).into_vec()).expect("hex commit");
        assert_ne!(run.number, run.id);
        assert_ne!(u64::from(job.index), job.id);
        assert_eq!(
            *row,
            format!(
                "temper/tier/slow/test: failed slow run 2 {part}, forge run {}, attempt 1: failed. {url}",
                run.number
            )
        );
        assert_eq!(*pin, format!("read_ci what=job commit {digits} run {} job {} attempt 1", run.id, job.id));
    }
    let failing =
        rerun.job.steps.iter().find(|step| step.status == raw::StepStatus::Failure).expect("rerun's failing step");
    let diagnostic = "diagnostic from the failed-test rerun";
    fake::set_job_log(&mut world.fake, b"org/repo", rerun.job.id, failing.number, diagnostic.as_bytes())
        .expect("rerun log kept by the forge");
    let (log, error) = follow_job_line(&mut world, &caller, rerun_pin);
    assert!(!error && log.ends_with(diagnostic), "{log}");
}

#[test]
fn a_runner_fault_leaves_two_pins_but_the_old_log_is_missing() {
    let (mut world, caller) = chat_world(false, Tier::default());
    baseline(&mut world);
    let change = produce(&mut world, &caller, 93, b"file", b"edit checked by slow.yml");
    verifying(&mut world, change);
    let landed = merge(&world, change);
    // Fault the first completion of the second run, not the baseline or retry.
    world.fake_env.limits.setup_faults = 1000;
    let raw_head = u64::from_be_bytes(landed[8..16].try_into().expect("fake commit id"));
    until(&mut world, RUN_TICKS, "the second run's first attempt ended", |world| {
        tier_runs::runs(world).last().is_some_and(|run| run.commit == raw_head && run.state == raw::RunState::Completed)
    });
    world.fake_env.limits.setup_faults = 0;
    cleared(&mut world, change);
    let runs = tier_runs::runs(&world);
    let [_, run] = runs.as_slice() else { panic!("baseline and one judged forge run") };
    let attempts::CompletedJob { job, .. } = attempts::completed_job(&world, run);
    let url = tier_runs::run_url(run);
    let digits = String::from_utf8(forge_top::commit_text(&landed).into_vec()).expect("hex commit");
    let words = read_landing_checks(&mut world, &caller, landed);
    let local = words.lines().skip_while(|line| !line.starts_with("temper/tier/slow/")).collect::<Vec<_>>();
    let [first, first_pin, second, second_pin] = local.as_slice() else {
        panic!("two attempts on a cleared landing: {words}")
    };
    assert_eq!(
        *first,
        format!(
            "temper/tier/slow/test: failed slow run 2 judged run, forge run {}, attempt 1: failed. {url}",
            run.number
        )
    );
    assert_eq!(
        *second,
        format!(
            "temper/tier/slow/test: passed slow run 2 judged run, forge run {}, attempt 2: passed. {url}",
            run.number
        )
    );
    let run = run.id;
    let job = job.id;
    assert_eq!(*first_pin, format!("read_ci what=job commit {digits} run {run} job {job} attempt 1"));
    assert_eq!(*second_pin, format!("read_ci what=job commit {digits} run {run} job {job} attempt 2"));
    let (refusal, error) = follow_job_line(&mut world, &caller, first_pin);
    assert!(error, "{refusal}");
    assert_eq!(
        refusal,
        format!(
            "Forge read failed: job missing. No job attempt at head {digits}, run {run}, job {job}, attempt 1, as asked: the forge no longer has it, or never had it. read_ci what=checks names each Actions job's run, job and attempt as read_ci what=job takes them, at the job's head or, for a tier's job, at a landing its run judged; a link's run number and its index of the job are not those ids."
        )
    );
}

#[test]
fn task_show_keeps_the_clearing_run() {
    let mut world = task_show::world();
    let (_, admitted) = task_show::start_change(&mut world, b"Small fix");
    let number = produce_delegated(&mut world, admitted, b"main", b"file", b"small fix");
    cleared(&mut world, number);
    assert_eq!(number, 3);
    let kept = result(&world, number).to_owned();
    assert!(kept.contains("Cleared by slow run 2."), "{kept}");
    let json = task_show::show_json(&mut world, number);
    assert!(std::str::from_utf8(&json.stdout).expect("JSON").contains("Cleared by slow run 2."));
    let printed = task_show::show(&mut world, number);
    assert_eq!(printed.status, 0, "{printed:?}");
    let text = std::str::from_utf8(&printed.stdout).expect("ctl UTF-8");
    assert!(text.contains("Cleared by slow run 2."), "stored: {kept}\nstdout: {text}");
}

fn tier_act(world: &mut World, release: bool) {
    sign_in(world);
    let serial = if release { 202 } else { 201 };
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(u64::from(serial))),
        sign_in: world.signed_in.expect("owner signed in"),
        key: [serial; 16],
        digest: [serial; 32],
        carried: None,
        request: engine::Application::Tier(forge_top::TierActRequest {
            project: 1,
            repository: None,
            tier: b"slow".as_slice().into(),
            act: if release {
                forge_top::TierAct::Release
            } else {
                forge_top::TierAct::Hold { reason: b"runner maintenance".as_slice().into() }
            },
        }),
    }));
    until(world, LANDING_TICKS, "tier act committed", |world| tier(world).hold.is_none() == release);
}
#[test]
fn a_persons_hold_survives_flight_bound_and_restart_then_releases_the_newest_range() {
    for (in_flight, past_bound, restart) in [(true, false, false), (false, true, false), (false, false, true)] {
        let options = Tier { bound_ms: if past_bound { 60_000 } else { Tier::default().bound_ms }, ..Tier::default() };
        let (mut world, chat) = chat_world(false, options);
        baseline(&mut world);
        let first = if in_flight {
            let first = produce(&mut world, &chat, 93, b"file", b"first fix");
            verifying(&mut world, first);
            until(&mut world, LANDING_TICKS, "run in flight before hold", |world| {
                tier(world).record.run.as_ref().is_some_and(|run| run.number == 2)
            });
            Some(first)
        } else {
            None
        };
        tier_act(&mut world, false);
        let a = produce(&mut world, &chat, 94, b"file", b"second fix");
        let b = produce(&mut world, &chat, 95, b"file", b"third fix");
        for number in [a, b] {
            let forge_top::PanelStep::Verifying { tiers, .. } = panel(&mut world, number) else {
                panic!("verifying held tier")
            };
            assert_eq!(tiers.as_ref(), [Box::<[u8]>::from(b"slow held by party 1: runner maintenance".as_slice())]);
        }
        if let Some(first) = first {
            until(&mut world, RUN_TICKS, "in-flight run judged while held", |world| tier(world).record.sequence == 2);
            cleared(&mut world, first);
            cleared_result(&world, first, 2, false);
        }
        let judged = tier(&world).record.sequence;
        if past_bound {
            until(&mut world, RUN_TICKS, "held changes past verification bound", |world| {
                [a, b].iter().all(|number| matches!(task(world, *number).phase, tasks::Phase::Ended(_)))
            });
            for number in [a, b] {
                assert!(matches!(change_state(&world, number), State::Uncleared { .. }));
                assert!(result(&world, number).contains("Not cleared: no verdict within the verification bound."));
            }
        }
        if restart {
            until(&mut world, LANDING_TICKS, "held restart cut", restart_cut);
            world.restart_same();
        }
        for _ in 0..LANDING_TICKS {
            tier_runs::tick(&mut world);
        }
        assert!(tier(&world).record.run.is_none(), "held tier starts nothing");
        assert_eq!(tier(&world).record.sequence, judged);
        assert_eq!(tier(&world).hold.as_ref().expect("restored hold").reason.as_ref(), b"runner maintenance");
        assert_eq!(tier(&world).hold.as_ref().unwrap().party, 1);
        tier_act(&mut world, true);
        until(&mut world, LANDING_TICKS, "release starts next run", |world| {
            tier(world).record.run.is_some() && tier(world).task.is_some()
        });
        let run_task = tier(&world).task.expect("released run task");
        let run = tier(&world).record.run.as_ref().unwrap();
        assert_eq!((run.number, run.tip), (judged + 1, merge(&world, b)));
        assert_eq!(
            run.landings.iter().map(|landing| landing.commit).collect::<Vec<_>>(),
            [merge(&world, a), merge(&world, b)]
        );
        until(&mut world, RUN_TICKS, "released range judged", |world| {
            tier(world).record.sequence == judged + 1 && matches!(task(world, run_task).phase, tasks::Phase::Ended(_))
        });
        tier_done(&world, judged + 1, &format!("Tier slow run {}: green, cleared 2 landings", judged + 1));
        if !past_bound {
            for number in [a, b] {
                cleared(&mut world, number);
                cleared_result(&world, number, judged + 1, false);
            }
        }
    }
}
