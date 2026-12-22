//! Root stories for after-landing runs.
use super::*;
use temper_engine_domain_forge_change::State;
use temper_engine_domain_forge_tiers as policy;
use temper_engine_domain_world::observed_run::ObservedRun;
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

fn chat_world(turn: bool, options: Tier) -> (World, ObservedRun) {
    start_chat(tier_runs::world(turn, options))
}

fn start_chat(world: World) -> (World, ObservedRun) {
    start_chat_on(world, protocol::hello_slots(Token::new(7), 2, Box::new([])))
}

fn start_chat_on(world: World, hello: engine::Event) -> (World, ObservedRun) {
    start_chat_with_files(world, hello, &[])
}

fn start_chat_with_files(world: World, hello: engine::Event, files: &[(&[u8], &[u8])]) -> (World, ObservedRun) {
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

fn cleared_result(world: &World, number: u64, run: u64) {
    let words = result(world, number);
    assert!(words.lines().any(|line| line.starts_with(&format!("Cleared by slow run {run}."))), "{words}");
}

fn tier_report(world: &World, number: u64) -> &str {
    let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words, .. })) = &task(world, number).phase
    else {
        panic!("tier task {number} should end with a report")
    };
    std::str::from_utf8(words).expect("tier report")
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
    assert!(
        tiers.iter().any(|line| {
            std::str::from_utf8(line).is_ok_and(|line| {
                line.starts_with("slow run 2")
                    && line.contains("owns")
                    && line.contains("suite.alpha")
                    && line.contains("suite.beta")
            })
        }),
        "red panel should name both blamed tests: {tiers:?}"
    );
    assert_eq!(
        tier(&world).record.failing,
        policy::Failures::Tests(Box::new([b"suite.alpha".as_slice().into(), b"suite.beta".as_slice().into(),]))
    );
    red_dispatches(&world, merge(&world, b));
    red_task_words(&world, run_task, merge(&world, c), b, &runs);
    cleared(&mut world, a);
    cleared(&mut world, c);
    eprintln!("seed={SEED}, simulated={:?}", world.env.now);
    (world, [a, b, c], run_task)
}

#[test]
fn a_change_by_turn_ends_at_landing_before_the_tier_runs() {
    let options = Tier { wait: temper_engine_domain_forge_change::Wait::Landed, ..Tier::default() };
    let (mut world, chat) = chat_world(true, options);
    let number = produce(&mut world, &chat, 93, b"file", b"small fix");
    until(&mut world, LANDING_TICKS, "change ended at landing", |world| {
        matches!(task(world, number).phase, tasks::Phase::Ended(_))
    });
    let commit = merge(&world, number);
    assert_eq!(translate::commit(world.main_tip()), commit);
    assert_eq!(tier(&world).record.sequence, 0, "baseline has not judged yet");
    assert!(
        !world
            .store
            .rows
            .contains_key(&Key::Forge(forge_top::Key::Verification { repository: forge_world::REPO, commit }))
    );
    assert_eq!(panel(&mut world, number), forge_top::PanelStep::Landed { merge: commit });
    assert!(result(&world, number).contains("Ended at landing;"));
    let branch = &change(&world, number).branch;
    assert_eq!(world.fake.branch(b"org/repo", branch), None, "branch deleted as the change closes");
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
    let notices = tier_runs::red_news(&world, goal.task);
    let [notice] = notices.as_slice() else { panic!("one red notice before switching: {notices:?}") };
    let notice = notice.words.clone();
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
        assert!(result(&world, number).contains("ends a change at its landing"));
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
    assert!(world.writes.iter().any(|write| matches!(write,
        skein_forge::api::Write::Post { number, body, .. }
            if *number == pull && body.starts_with(b"Red:") && skein_lib::bytes::find(body, b"suite.beta").is_some()
    )));
    assert!(
        tier_runs::red_news(&world, goal.task).iter().all(|word| word.words == notice),
        "switched project sends no further red"
    );
}

#[test]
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
    assert_eq!((finding.state, finding.goal), (forge_top::FindingState::Routed, Some(goal.task)));
    let blame = finding.blame.as_ref().expect("the routed finding keeps its landing");
    assert!(
        blame.landings.iter().any(|landing| {
            landing.commit == commit && landing.members.iter().any(|member| member.change == number)
        })
    );
    let signature = finding.signature.as_ref().expect("the kept red signature");
    assert!(!signature.first.is_empty(), "the forge's failing job supplied a log for the finding");
    let red_news = tier_runs::red_news(&world, goal.task);
    let [notice] = red_news.as_slice() else { panic!("one red notice: {red_news:?}") };
    assert_eq!(&finding.body, &notice.words);
    let finding = (*finding).clone();
    until(&mut world, LANDING_TICKS, "restart cut", restart_cut);
    world.restart_with_change_wait(temper_engine_domain_forge_change::Wait::Landed, &[number]);
    until(&mut world, LANDING_TICKS, "switched change ended", |world| {
        matches!(task(world, number).phase, tasks::Phase::Ended(_))
    });
    assert_eq!(change(&world, number).change.state, State::Uncleared { merge: commit });
    assert_eq!(red_findings::findings(&world), [&finding], "the switch keeps the original finding and body");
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
    let (world, number) = green(true);
    assert_eq!(translate::commit(world.main_tip()), merge(&world, number));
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
    let clearance = std::str::from_utf8(&delivered.words)
        .expect("result text")
        .lines()
        .find(|line| line.starts_with("Cleared by "))
        .expect("the requester hears what cleared the change")
        .to_owned();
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
    assert!(std::str::from_utf8(&words.bytes).expect("document text").lines().any(|line| line == clearance));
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
    let before = world.writes.len();
    let answer = change_tool::change(&mut world, &goal, 93, None, b"Small fix");
    let number = produce_delegated(&mut world, answer, &branch, b"file", b"goal edit");
    until(&mut world, LANDING_TICKS, "unfollowed change done", |world| {
        matches!(task(world, number).phase, tasks::Phase::Ended(_))
    });
    assert_eq!(panel(&mut world, number), forge_top::PanelStep::Landed { merge: merge(&world, number) });
    let words = result(&world, number);
    let destination = format!("merged into {} as", std::str::from_utf8(&branch).expect("goal branch name"));
    assert!(words.contains(&destination), "{words}");
    assert_eq!(world.main_tip(), main);
    let goal = world.fake.branch(b"org/repo", &branch).expect("goal tip");
    assert_eq!(translate::commit(goal), merge(&world, number));
    assert!(
        world.writes[before..].iter().all(|write| !matches!(write, skein_forge::api::Write::Dispatch { .. })),
        "the goal branch starts no tier run"
    );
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
    let link = tier_runs::run_url(&run);
    let before = execution_words(&world, number).to_owned();
    assert!(before.contains(&link));
    task_show::assert_words(&mut world, number, &before);
    world.restart_same();
    until(&mut world, RUN_TICKS, "baseline completed after restart", |world| {
        tier(world).record.sequence == 1
            && tier(world).posting.is_none()
            && restart_cut(world)
            && matches!(task(world, number).phase, tasks::Phase::Ended(_))
    });
    assert!(execution_words(&world, number).contains(&link));
    assert_eq!(world.fake.branch(b"org/repo", b"temper/tier/slow.1"), None);
    world.restart_same();
    for _ in 0..LANDING_TICKS {
        tier_runs::tick(&mut world);
    }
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
    assert!(dispatched_runs(&world).iter().any(|run| run.state == raw::RunState::Running));
    let branch = world.fake.branch(b"org/repo", b"temper/tier/slow.1").expect("running baseline's branch");
    cancel_task(&mut world, number);
    assert!(matches!(task(&world, number).phase, tasks::Phase::Ended(tasks::Ending::Cancelled { .. })));
    until(&mut world, LANDING_TICKS, "cancelled run restart cut", restart_cut);
    world.restart_same();
    until(&mut world, LANDING_TICKS, "next tier run dispatched", |world| {
        world.writes.iter().any(|write| {
            matches!(write,
            skein_forge::api::Write::Dispatch { branch, .. } if branch.as_ref() == b"temper/tier/slow.2")
        })
    });
    let replacement = tier(&world).task.expect("replacement tier task");
    assert_ne!(replacement, number);
    assert_eq!(world.fake.branch(b"org/repo", b"temper/tier/slow.1"), Some(branch));
    assert_eq!(world.fake.branch(b"org/repo", b"temper/tier/slow.2"), Some(branch));
}

fn hex_commit(commit: skein_forge::api::Commit) -> String {
    String::from_utf8(forge_top::commit_text(&commit).into_vec()).expect("hex commit")
}

fn names_part(line: &str, label: &str, commit: &str, branch: &str) -> bool {
    line.starts_with(label) && line.contains(commit) && line.contains(branch)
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
    let dispatches = world.writes.iter().filter_map(|write| match write {
        skein_forge::api::Write::Dispatch { workflow, branch, inputs } if workflow.as_ref() == b"slow.yml" => {
            let selection = inputs.iter().find(|input| input.name.as_ref() == b"temper_tests");
            Some((branch.as_ref(), selection.map(|input| input.value.as_ref())))
        }
        _ => None,
    });
    assert!(
        dispatches.eq([
            (b"temper/tier/slow.1".as_slice(), None),
            (b"temper/tier/slow.2".as_slice(), None),
            (b"temper/tier/slow.2".as_slice(), Some(tier_runs::FAILURES)),
            (b"temper/tier/slow.2.1".as_slice(), Some(tier_runs::FAILURES)),
        ]),
        "baseline, whole, confirming rerun, then oldest changed landing; documentation skipped"
    );
    assert!(
        world.writes.iter().any(|write| matches!(write,
            skein_forge::api::Write::CreateBranch { branch, commit: target }
                if branch.as_ref() == b"temper/tier/slow.2.1" && *target == commit
        )),
        "the probe's branch must be created at the second landing"
    );
}

fn red_task_words(world: &World, run_task: u64, tip: skein_forge::api::Commit, blamed: u64, runs: &[raw::Run]) {
    let probe = merge(world, blamed);
    let words = execution_words(world, run_task);
    let mut previous = None;
    for (label, branch, commit, selected) in [
        ("Judged run", "temper/tier/slow.2", tip, false),
        ("Failed-test rerun", "temper/tier/slow.2", tip, true),
        ("Bisection probe", "temper/tier/slow.2.1", probe, true),
    ] {
        let run = runs
            .iter()
            .find(|run| {
                translate::commit(run.commit) == commit
                    && run.inputs.iter().any(|(name, _)| name.as_ref() == b"temper_tests") == selected
            })
            .expect(label);
        assert!(previous.is_none_or(|number| number < run.number), "{label} dispatched out of order");
        previous = Some(run.number);
        let url = tier_runs::run_url(run);
        let commit = hex_commit(commit);
        assert!(
            words.lines().any(|line| names_part(line, label, &commit, branch) && line.contains(&url)),
            "missing {label} at {url}: {words}"
        );
    }
    assert_tier_blame(world, run_task, blamed, &["suite.alpha", "suite.beta"]);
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
        assert!(
            execution_words(world, task).lines().any(|line| names_part(line, label, commit, branch)),
            "{label} dispatched at {commit} on {branch} before its task named it"
        );
    }
}

fn assert_tier_blame(world: &World, run_task: u64, blamed: u64, tests: &[&str]) {
    let words = tier_report(world, run_task);
    let commit = hex_commit(merge(world, blamed));
    let change = format!("change show {blamed}");
    for test in tests {
        assert!(
            words.lines().any(|line| {
                line.starts_with(&commit) && line.contains(" owns:") && line.contains(test) && line.ends_with(&change)
            }),
            "missing attribution of {test} to {change} at {commit}: {words}"
        );
    }
}

#[test]
fn a_single_failed_landing_names_its_test_run_and_commit_after_restart() {
    let (mut world, _, red, run_task) = failed_landing(b"no-break\n");
    let landed = merge(&world, red);
    assert_tier_blame(&world, run_task, red, &["no-break"]);
    until(&mut world, LANDING_TICKS, "restart cut", restart_cut);
    world.restart_same();
    until(&mut world, LANDING_TICKS, "restarted", |world| world.root.ready());
    assert_tier_blame(&world, run_task, red, &["no-break"]);
    let forge_top::PanelStep::Red { merge, tiers } = panel(&mut world, red) else { panic!("red panel after restart") };
    assert_eq!(merge, landed);
    assert!(
        tiers.iter().any(|line| {
            line.starts_with(b"slow run 2")
                && skein_lib::bytes::find(line, b"owns").is_some()
                && skein_lib::bytes::find(line, b"no-break").is_some()
        }),
        "the restored panel should name the run and its failed test: {tiers:?}"
    );
}

fn failed_landing(failures: &[u8]) -> (World, ObservedRun, u64, u64) {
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
    until(&mut world, LANDING_TICKS, "tier task for the landing", |world| tier(world).task.is_some());
    let run_task = tier(&world).task.expect("tier task for the landing");
    // A named failure may take both the whole run and a confirming rerun.
    until(&mut world, RUN_TICKS * 2, "failed landing judged", |world| {
        tier(world).record.sequence == 2 && tier(world).posting.is_none()
    });
    until(&mut world, LANDING_TICKS, "red panel", |world| matches!(change_state(world, red), State::Red { .. }));
    (world, chat, red, run_task)
}

#[test]
fn an_ordinary_task_reads_forge_checks_and_only_the_logged_landings_red() {
    // One beyond the fixture's failing-tests bound yields a many verdict.
    const KEPT_NAMES: u8 = 16;
    let mut failures = Vec::new();
    for at in 0..=KEPT_NAMES {
        failures.extend_from_slice(format!("suite::t{at:02}\n").as_bytes());
    }
    let (mut world, caller, red, _) = failed_landing(&failures);
    let landing = merge(&world, red);
    let unlogged = change(&world, red).change.last_head.expect("unlanded head");
    assert_ne!(landing, unlogged);
    for (call, commit, logged) in [(500, landing, true), (501, unlogged, false)] {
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
        let input = format!(r#"{{"commit":"{}"}}"#, hex_commit(commit));
        let answer = change_tool::named_read(&mut world, &caller, call, b"read_checks", input.as_bytes());
        let engine::CallAnswer::ForgeRead(result) = &answer else { panic!("forge read") };
        let Ok(skein_forge::api::Answer::Checks(statuses)) = result.as_ref() else { panic!("checks") };
        assert!(
            statuses
                .iter()
                .any(|row| row.context.as_ref() == b"own-check" && row.description.as_ref() == b"forge description")
        );
        // The forge can also have the tier's tip status under the same context.
        let local = statuses.iter().find(|row| {
            row.context.as_ref() == b"temper/verdict/slow"
                && skein_lib::bytes::find(&row.description, b"found this landing red").is_some()
        });
        assert_eq!(local.is_some(), logged, "red verdict at {}", hex_commit(commit));
        if let Some(local) = local {
            assert_eq!(local.check, skein_forge::api::Check::Failed);
            assert_eq!(local.job, None);
            let rendered = temper_engine_smith::answer(&answer);
            assert!(!rendered.error());
            let text = std::str::from_utf8(rendered.text()).expect("check text");
            let description = std::str::from_utf8(&local.description).expect("logged verdict words");
            assert!(text.contains(description), "the host answer must include the logged verdict: {text}");
            for at in 0..KEPT_NAMES {
                assert!(description.contains(&format!("suite::t{at:02}")), "missing reported test: {description}");
            }
            assert!(
                !description.contains(&format!("suite::t{KEPT_NAMES:02}")),
                "the omitted test is not named: {description}"
            );
        }
    }
}

fn read_landing_checks(world: &mut World, caller: &engine::Assignment, commit: skein_forge::api::Commit) -> String {
    let input = format!(r#"{{"what":"checks","commit":"{}"}}"#, hex_commit(commit));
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

// Select the line the agent can follow by its forge identity, not its position in the answer.
fn job_pin<'a>(checks: &'a str, run: &raw::Run, job: u64, attempt: u32, part: &str, check: &str) -> &'a str {
    let commit = hex_commit(translate::commit(run.commit));
    let expected = format!("read_ci what=job commit {commit} run {} job {job} attempt {attempt}", run.id);
    let (row, pin) = checks
        .lines()
        .zip(checks.lines().skip(1))
        .find(|&(_, pin)| pin == expected)
        .unwrap_or_else(|| panic!("missing {expected} in {checks}"));
    let context = format!("temper/tier/slow/test: {check}");
    let url = tier_runs::run_url(run);
    assert!(row.starts_with(&context) && row.contains(part) && row.contains(&url), "{row}\n{pin}");
    pin
}

#[test]
fn a_red_landing_names_each_part_and_reads_the_rerun_log() {
    let (mut world, caller, [_, red, tip], _, [_, whole, rerun, probe]) = attempts::red_with_jobs();
    let red = merge(&world, red);
    let tip = merge(&world, tip);
    let words = read_landing_checks(&mut world, &caller, red);
    let verdict = words.lines().find(|line| line.starts_with("temper/verdict/slow: failed")).expect("red verdict");
    assert!(verdict.contains(&tier_runs::run_url(&whole.run)));
    assert!(verdict.contains("suite.alpha") && verdict.contains("suite.beta"), "{verdict}");
    let mut previous = words.find(verdict).expect("verdict in the answer");
    let mut rerun_pin = None;
    for (entry, part, commit) in
        [(&whole, "judged run", tip), (&rerun, "failed-test rerun", tip), (&probe, "bisection probe", red)]
    {
        let attempts::CompletedJob { run, job } = entry;
        assert_eq!(translate::commit(run.commit), commit, "the forge tested the wrong commit for {part}");
        assert_ne!(run.number, run.id, "the fixture distinguishes the displayed number from the API id");
        assert_ne!(u64::from(job.index), job.id);
        let pin = job_pin(&words, run, job.id, job.attempt, part, "failed");
        let at = words.find(pin).expect("job pin in the answer");
        assert!(at > previous, "{part} out of order: {words}");
        previous = at;
        if run.id == rerun.run.id {
            rerun_pin = Some(pin);
        }
    }
    let failing =
        rerun.job.steps.iter().find(|step| step.status == raw::StepStatus::Failure).expect("rerun's failing step");
    let diagnostic = "diagnostic from the failed-test rerun";
    fake::set_job_log(&mut world.fake, b"org/repo", rerun.job.id, failing.number, diagnostic.as_bytes())
        .expect("rerun log kept by the forge");
    let (log, error) = follow_job_line(&mut world, &caller, rerun_pin.expect("rerun pin"));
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
    let at_landing = |run: &raw::Run| translate::commit(run.commit) == landed;
    until(&mut world, RUN_TICKS, "the second run's first attempt ended", |world| {
        tier_runs::runs(world).iter().any(|run| at_landing(run) && run.state == raw::RunState::Completed)
    });
    let run = tier_runs::runs(&world).into_iter().find(at_landing).expect("judged forge run");
    let attempt = attempts::completed_job(&world, &run).job;
    world.fake_env.limits.setup_faults = 0;
    cleared(&mut world, change);
    let retried = tier_runs::runs(&world).into_iter().find(|retried| retried.id == run.id).expect("same forge run");
    let retry = attempts::completed_job(&world, &retried).job;
    assert_eq!(retry.id, attempt.id);
    assert_eq!(retry.attempt, attempt.attempt + 1);
    let words = read_landing_checks(&mut world, &caller, landed);
    let first = job_pin(&words, &run, attempt.id, attempt.attempt, "judged run", "failed");
    let second = job_pin(&words, &retried, retry.id, retry.attempt, "judged run", "passed");
    assert!(words.find(first) < words.find(second), "attempts should be oldest first: {words}");
    let (refusal, error) = follow_job_line(&mut world, &caller, first);
    assert!(error && refusal.starts_with("Forge read failed: job missing"), "{refusal}");
}

const TIER_HOLD_REASON: &str = "runner maintenance";

fn assert_held_panel(world: &mut World, number: u64) {
    let forge_top::PanelStep::Verifying { merge: shown, tiers } = panel(world, number) else {
        panic!("verifying held tier")
    };
    assert_eq!(shown, merge(world, number));
    assert!(
        tiers.iter().any(|line| {
            std::str::from_utf8(line).is_ok_and(|line| {
                line.starts_with("slow") && line.contains("party 1") && line.contains(TIER_HOLD_REASON)
            })
        }),
        "a verifying change should show the holder and reason: {tiers:?}"
    );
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
                forge_top::TierAct::Hold { reason: TIER_HOLD_REASON.as_bytes().into() }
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
            assert_held_panel(&mut world, number);
        }
        if let Some(first) = first {
            until(&mut world, RUN_TICKS, "in-flight run judged while held", |world| tier(world).record.sequence == 2);
            cleared(&mut world, first);
            cleared_result(&world, first, 2);
        }
        let judged = tier(&world).record.sequence;
        if past_bound {
            until(&mut world, RUN_TICKS, "held changes past verification bound", |world| {
                [a, b].iter().all(|number| matches!(task(world, *number).phase, tasks::Phase::Ended(_)))
            });
            for number in [a, b] {
                assert!(matches!(panel(&mut world, number), forge_top::PanelStep::Cleared { uncleared: true, .. }));
                assert!(result(&world, number).contains("Not cleared:"));
            }
        }
        if restart {
            until(&mut world, LANDING_TICKS, "held restart cut", restart_cut);
            world.restart_same();
            until(&mut world, LANDING_TICKS, "restarted with the hold", |world| world.root.ready());
            assert_held_panel(&mut world, b);
        }
        for _ in 0..LANDING_TICKS {
            tier_runs::tick(&mut world);
        }
        assert!(tier(&world).record.run.is_none(), "held tier starts nothing");
        assert_eq!(tier(&world).record.sequence, judged);
        tier_act(&mut world, true);
        until(&mut world, LANDING_TICKS, "release starts next run", |world| {
            tier(world).record.run.is_some() && tier(world).task.is_some()
        });
        let run_task = tier(&world).task.expect("released run task");
        let run = tier(&world).record.run.as_ref().expect("released run");
        assert_eq!(run.number, judged + 1);
        let newest = merge(&world, b);
        assert!(
            run.landings.iter().map(|landing| landing.commit).eq([merge(&world, a), newest]),
            "release should judge the two held landings in order"
        );
        until(&mut world, RUN_TICKS, "released range judged", |world| {
            tier(world).record.sequence == judged + 1 && matches!(task(world, run_task).phase, tasks::Phase::Ended(_))
        });
        let report = tier_report(&world, run_task);
        assert!(report.contains(": green"), "{report}");
        assert!(
            dispatched_runs(&world)
                .iter()
                .any(|run| translate::commit(run.commit) == newest && run.conclusion == Some(raw::Conclusion::Success)),
            "the release should test the newest tip"
        );
        if !past_bound {
            for number in [a, b] {
                cleared(&mut world, number);
                cleared_result(&world, number, judged + 1);
            }
        }
    }
}
