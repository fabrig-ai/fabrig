//! A way's gathering lands its goals as one branch (temper/docs/design/domain/milestones.md, 12).
use super::goal_branch::{branch_tip, forge_hold};
use super::goal_closer::{close_job, result_words, wait_ended, wait_landing};
use super::goal_landing::{finish_run, row, status};
use super::milestones::{ask, stored};
use super::{
    Key, Record, ReplyTo, StoryLimits, Token, Until, World, approval_identity, close_change, engine, fake, forge_top,
    goal_branch, goal_closer, goal_closes, host, live_task, people, raw, reviews, stock, tasks, ways, work,
};
use jig_domain_core::test_access;
use temper_engine_domain::ways::WorkValues;
use temper_engine_domain_world::tier_runs::LANDING_TICKS;

const REPO: &[u8] = b"org/repo";
const MAIN: &[u8] = b"main";
const WAY: &[u8] = b"one-landing";
const TITLE: &[u8] = b"Ship the examples";
const WORKER: Token = Token::new(7);
const OWNER: u64 = 7;
const MILESTONE_BUDGET: u64 = 200_000;
const GOAL_BUDGET: u64 = 148_632;
fn until(world: &mut World, description: &str, met: impl Fn(&World) -> bool) {
    for _ in 0..LANDING_TICKS {
        if met(world) {
            return;
        }
        world.tick();
    }
    assert!(met(world), "{description}: {:?}", world.call_errors);
}

const FILES: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['one-landing']\n"),
    (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nPolish the examples.\n"),
    (
        b".temper/ways/one-landing.toml",
        br"
format = 1
headline = 'Ship the milestone whole'
start = 'milestone'
[tasks.milestone]
executor = 'gathering'
gathers = 'goal'
holds = ['branch']
lands = 'whole'
into = 'base'
gates = []
catch_up = 'after-each-landing'
landing = { ci = true, up_to_date = true, approvals = [{ role = 'owner', people = 1, freshness = 'exact' }] }
[tasks.goal]
executor = { agent = 'goal' }
contract = 'report'
holds = ['branch']
lands = 'whole'
into = 'parent'
gates = []
landing = { ci = false, up_to_date = false }
",
    ),
];

fn world(settle_status: bool) -> World {
    world_with_tier(settle_status, None)
}

fn world_with_tier(settle_status: bool, tier: Option<temper_engine_domain_world::tier_runs::Tier>) -> World {
    let defaults = goal_branch::stock_defaults();
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let mut world = World::configured_stock_limits_with(
        &defaults,
        &stock::box_model(),
        &limits,
        StoryLimits {
            tier,
            close_kind: settle_status.then_some(true),
            goal_closer: true,
            forge_files: Some(16),
            forge_users: Some(3),
            ..StoryLimits::default()
        },
    )
    .with_settings_owner(&forge_top::user_key(1, OWNER));
    world.fake_env.limits.limits.content_bytes = 2048;
    let mut world = work::method_world(world, FILES);
    let spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    let jobs = if settle_status { Box::from([close_change::close_bound()]) } else { Box::default() };
    goal_closes::hello_goal_worker(&mut world, WORKER, 0, spend, jobs);
    world
}

fn start_milestone(world: &mut World) -> (u64, String) {
    let mut call = work::call(Some(WAY));
    call.words = [TITLE, b"\nExamples ship together."].concat().into();
    call.values = WorkValues { budget: Some(tasks::TemplateBudget::Amount(MILESTONE_BUDGET)), ..WorkValues::EMPTY };
    let (task, _, _) = work::started(work::start(world, 106, call), WAY);
    let branch = format!("temper/{task}/g{task}");
    assert_eq!(forge_hold(world, branch.as_bytes()).expect("milestone's own hold").task, task);
    until(world, "milestone branch made", |world| {
        forge_hold(world, branch.as_bytes()).is_some_and(|hold| hold.writer.is_none())
            && world.fake.branch(REPO, branch.as_bytes()).is_some()
    });
    assert_eq!(branch_tip(world, branch.as_bytes()), branch_tip(world, MAIN));
    (task, branch)
}

fn start_goal(world: &mut World, milestone: u64) -> engine::Assignment {
    let mut call = work::call(None);
    call.words = b"Polish the second example".as_slice().into();
    call.into = Some(milestone);
    call.values = WorkValues { budget: Some(tasks::TemplateBudget::Amount(GOAL_BUDGET)), ..WorkValues::EMPTY };
    let at = world.assigned.len();
    let (task, _, _) = work::started(work::start(world, 107, call), WAY);
    let run = reviews::next_assignment(world, at);
    assert_eq!(run.task, task);
    run
}

fn closer(world: &mut World, task: u64) -> u64 {
    for _ in 0..LANDING_TICKS {
        if let Some(closer) = live_task(world, task).closer {
            return closer;
        }
        world.tick();
    }
    let row = live_task(world, task);
    panic!("T{task} did not make a closer: {:?}, {:?}, {:?}", row.phase, row.flags, row.parked_result())
}

fn conclude(world: &mut World, milestone: u64) -> u64 {
    assert!(matches!(
        ask(
            world,
            108,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Conclude { task: milestone }
            )
        ),
        people::Outcome::Concluded { .. }
    ));
    closer(world, milestone)
}

fn close_step(world: &mut World, closer: u64) -> (u64, host::JobAssignment) {
    let job = close_job(world);
    let tasks::Party::Task(change) = live_task(world, job.run.raw()).requester else { panic!("close change") };
    assert_eq!(live_task(world, change).requester, tasks::Party::Task(closer));
    (change, job)
}

fn await_owner(world: &mut World, landing: u64) {
    for _ in 0..LANDING_TICKS {
        let waits = world.root.forge().approval_waits(world.env.wall, &world.env.limits.forge);
        if waits.iter().any(|wait| {
            wait.task == landing && wait.short.iter().any(|approval| approval.role == 0 && approval.required == 1)
        }) {
            return;
        }
        world.tick();
    }
    let change = row(world, landing);
    panic!("no owner approval wait: {:?}, {:?}, {:?}", change.change, change.way_policy, change.drift);
}

fn land_goal(world: &mut World, milestone: u64, branch: &[u8], settle_status: bool) -> u64 {
    let tip = branch_tip(world, branch);
    let goal = start_goal(world, milestone);
    let goal_branch = format!("temper/{milestone}/g{}", goal.task);
    assert_eq!(world.fake.branch(REPO, goal_branch.as_bytes()), Some(tip), "the goal starts at its milestone's tip");
    let head = world.run_push_edit(&goal, goal_branch.as_bytes(), b"example", b"Polished example", 2);
    status(world, head, raw::Check::Passed);
    finish_run(world, &goal, tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() });
    let goal_closer = closer(world, goal.task);
    if settle_status {
        let (_, job) = close_step(world, goal_closer);
        close_change::finish_job_on(world, WORKER, &job);
    }
    let landing = wait_landing(world, goal_closer);
    let change = row(world, landing);
    assert_eq!(change.base.as_ref(), branch);
    assert!(!change.way_policy.expect("goal's branch recipe").landing.ci);
    ways::landed(world, landing);
    wait_ended(world, goal.task);
    landing
}

pub(super) fn totals(world: &mut World, milestone: u64) -> forge_top::MilestoneTotals {
    world.milestone_reads.clear();
    world.send(engine::Event::Party(engine::PartyInput::ForgeRead {
        reply: ReplyTo::new(Token::new(850)),
        sign_in: world.signed_in.expect("owner"),
        scope: people::ApplicationScope::Project(1),
        query: engine::ForgeRead::Milestone { project: 1, task: milestone },
    }));
    until(world, "milestone totals", |world| !world.milestone_reads.is_empty());
    world.milestone_reads.pop().expect("answered milestone read").expect("milestone totals")
}

#[test]
fn a_branch_holding_milestone_lands_its_goals_whole_and_reports() {
    let mut world = world(true);
    let (milestone, branch) = start_milestone(&mut world);
    let tip = branch_tip(&mut world, branch.as_bytes());
    let main_before = fake::advance(&mut world.fake, &world.fake_env, REPO, MAIN, b"news", b"Other work", OWNER)
        .expect("main moves independently of the held branch");
    assert_ne!(tip, main_before);
    let goal_landing = land_goal(&mut world, milestone, branch.as_bytes(), true);
    assert_eq!(branch_tip(&mut world, MAIN), main_before);
    assert!(stored(&world, milestone).last_landing.is_none());

    let milestone_closer = conclude(&mut world, milestone);
    let (close, job) = close_step(&mut world, milestone_closer);
    let step = row(&world, close);
    assert_eq!(step.base.as_ref(), branch.as_bytes());
    assert_eq!(
        live_task(&world, close).spec.words.as_ref(),
        format!("Settle milestone {milestone}'s status.").as_bytes()
    );
    assert_eq!(
        step.close.as_deref().expect("the milestone's close request"),
        format!(r#"{{"version":1,"goal":{milestone},"changes":[{{"task":{goal_landing},"landed":true}}]}}"#).as_bytes()
    );
    close_change::finish_job_on(&mut world, WORKER, &job);
    let at = world.assigned.len();
    let landing = wait_landing(&mut world, milestone_closer);
    assert_eq!(live_task(&world, landing).spec.words.as_ref(), TITLE);
    let change = row(&world, landing);
    assert_eq!((change.branch.as_ref(), change.base.as_ref()), (branch.as_bytes(), MAIN));
    assert_eq!(change.goal, None, "the milestone landing has no goal");
    let head = branch_tip(&mut world, branch.as_bytes());
    status(&mut world, head, raw::Check::Passed);
    let floor = ways::floor_words(&world);
    let review = ways::reviewer(&mut world, landing, at, &floor);
    ways::approve(&mut world, &review);
    // The owner admits the change to the queue; the exact approval must be renewed after an update.
    await_owner(&mut world, landing);
    approval_identity::post_approval(&mut world, landing, OWNER);
    until(&mut world, "milestone branch updated with main's newer tip", |world| {
        world.fake.branch(REPO, branch.as_bytes()).is_some_and(|tip| tip != head)
    });
    let updated = branch_tip(&mut world, branch.as_bytes());
    status(&mut world, updated, raw::Check::Passed);
    await_owner(&mut world, landing);
    let live = totals(&mut world, milestone);
    assert_eq!((live.done, live.failed, live.closed, live.live), (1, 0, 0, 0));
    assert_eq!(live.last_landing, None);
    assert_eq!(branch_tip(&mut world, MAIN), main_before, "no landing without the owner's approval");
    approval_identity::post_approval_read(&mut world, landing, OWNER);
    ways::landed(&mut world, landing);
    wait_ended(&mut world, milestone);
    assert_ne!(branch_tip(&mut world, MAIN), main_before);
    let row = stored(&world, milestone);
    assert_eq!(row.ended.as_ref().expect("milestone end").outcome, forge_top::MilestoneOutcome::Complete);
    let last = row.last_landing.as_ref().expect("milestone's own landing");
    assert_eq!((last.goal, last.change), (milestone, landing));
    let ended = totals(&mut world, milestone);
    assert_eq!((ended.done, ended.failed, ended.closed, ended.live), (1, 0, 0, 0));
    let report = result_words(&world, milestone);
    assert_eq!(report, result_words(&world, milestone_closer));
    let report = std::str::from_utf8(report).expect("closer's report");
    let title = std::str::from_utf8(TITLE).expect("milestone title");
    assert!(
        report.starts_with(&format!(
            "Milestone T{milestone}: {title}\nConcluded: 1 done, 0 failed, 0 cancelled.\nLanded:\n- T{goal_landing} "
        )),
        "{report}"
    );
    assert!(report.contains("\nThe landing: pull request #") && report.contains("merged into main as "), "{report}");
    for part in ["Asked:", "Left by the goal:", "The goal's finish:"] {
        assert!(!report.contains(part), "{report}");
    }
    world.close();
}

#[test]
fn a_milestones_landing_question_reaches_its_maker_and_the_answer_reaches_the_repair() {
    use jig_domain_core::{documents, reads};
    use temper_engine_domain_forge_closer::relay::Stands;

    const QUESTION: &[u8] = b"Should this changed example keep its old heading?";
    const ANSWER: &[u8] = b"Keep the heading.";
    let mut world = world(false);
    let (milestone, branch) = start_milestone(&mut world);
    land_goal(&mut world, milestone, branch.as_bytes(), false);
    let head = branch_tip(&mut world, branch.as_bytes());
    status(&mut world, head, raw::Check::Failed);
    let closer = conclude(&mut world, milestone);
    let landing = wait_landing(&mut world, closer);
    let repair = goal_closer::producer_for(&mut world, landing);
    let down = ask_landing_question(&mut world, &repair, landing, QUESTION);
    let relayed = |world: &World| {
        let row = goal_closer::closer_row(world, closer)?;
        if let Stands::Asked { question, .. } = row.relay.open.as_ref()?.stands { Some(question) } else { None }
    };
    until(&mut world, "closer relayed the landing question", |world| relayed(world).is_some());
    let up = relayed(&world).expect("closer's question");
    let reads::Answer::Page(page) = world.party_read(reads::Read::Inbox {
        group: reads::Group::Questions,
        filter: reads::Filter { project: Some(1), goal: None },
        from: None,
    }) else {
        panic!("maker's inbox")
    };
    assert!(page.rows.iter().any(|entry| matches!(entry, reads::PageRow::Inbox(entry)
        if matches!(&entry.task, documents::TaskLink::Live(chip) if chip.number == milestone)
        && entry.object == documents::InboxObject::Question { message: up })));
    let reads::Answer::Document(document) = world.party_read(reads::Read::Question { task: milestone, message: up })
    else {
        panic!("maker reads the landing question")
    };
    let documents::Document::Question(question) = document.as_ref() else { panic!("question document") };
    assert_eq!(question.from, tasks::Party::Task(closer));
    let initial = std::str::from_utf8(QUESTION).expect("question words");
    assert_eq!(
        question.words.bytes.as_ref(),
        format!("Change {landing}, the milestone's landing, asks:\n\n{initial}").as_bytes()
    );
    ask(
        &mut world,
        111,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task: milestone,
                kind: jig_domain_contract::ops::MessageKind::Answer { question: up },
                words: ANSWER.into(),
            },
        ),
    );
    let resumed = |world: &World| {
        world
            .assigned
            .iter()
            .find(|run| {
                run.task == repair.task
                    && run.attempt > repair.attempt
                    && run.messages.iter().any(|word| {
                        word.kind == tasks::MessageKind::Answer { question: down } && word.words.as_ref() == ANSWER
                    })
            })
            .cloned()
    };
    until(&mut world, "maker's answer reaches the repair", |world| resumed(world).is_some());
    let repair = resumed(&world).expect("repair resumed with the answer");
    let head = world.run_push_edit(&repair, branch.as_bytes(), b"repair", b"Heading kept", 2);
    status(&mut world, head, raw::Check::Passed);
    let tasks::Contract::Change { connector, kind, .. } = live_task(&world, repair.task).contract else {
        panic!("change repair's contract");
    };
    let at = world.assigned.len();
    finish_run(
        &mut world,
        &repair,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(b"Keep the heading".as_slice().into()),
            connector,
            kind,
            resource: forge_top::tag(1, 1),
            words: b"Heading kept.".as_slice().into(),
        },
    );
    let floor = ways::floor_words(&world);
    let review = ways::reviewer(&mut world, landing, at, &floor);
    ways::approve(&mut world, &review);
    await_owner(&mut world, landing);
    approval_identity::post_approval_read(&mut world, landing, OWNER);
    ways::landed(&mut world, landing);
    wait_ended(&mut world, milestone);
    world.close();
}

fn ask_landing_question(world: &mut World, repair: &engine::Assignment, landing: u64, question: &[u8]) -> u64 {
    assert_eq!(live_task(world, repair.task).requester, tasks::Party::Task(landing));
    let answer = world.scripted_call(
        repair,
        110,
        engine::Tool::Message { target: landing, form: engine::MessageForm::Question, words: question.into() },
    );
    let engine::CallAnswer::Sent { message, deferred: false, .. } = answer else {
        let task = live_task(world, repair.task);
        panic!(
            "repair's question refused: {answer:?}, charter {}, tools {:?}, authority {:?}",
            repair.charter, repair.run.policy.tools, task.authority.tools
        )
    };
    let turns = live_task(world, repair.task).turn();
    super::park_after_turn(world, repair, None, turns);
    message
}

#[test]
fn a_failed_milestone_closer_holds_it_until_the_maker_releases_it_to_land() {
    let mut world = world(false);
    let (milestone, branch) = start_milestone(&mut world);
    land_goal(&mut world, milestone, branch.as_bytes(), false);
    world.drain_cut();
    world.restart_with_landing_held(true);
    world.until(Until::Ready);
    let first = conclude(&mut world, milestone);
    world.drain_cut();
    let mut failed = live_task(&world, first).clone();
    assert!(failed.delegates.is_empty(), "the operator hold has prevented the land step");
    // Restore at the durable decision where the procedure has failed, before
    // jig's closing obligations and the result to the milestone have settled.
    failed.phase = tasks::Phase::Closing(tasks::Closing {
        stage: tasks::Stage::Effects,
        ending: tasks::Ending::Failed { reason: b"closer failed".as_slice().into() },
    });
    world.store.seed(
        Box::new([Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(failed))))]),
        Box::new([]),
    );
    world.restart_with_landing_held(false);
    wait_ended(&mut world, first);
    let holder = live_task(&world, milestone);
    let explanation = tasks::hold_words(None, holder).expect("failed closer holds its milestone");
    assert!(explanation.bytes.starts_with(format!("Closer {first} failed.").as_bytes()));
    assert_eq!(holder.closer, None);
    let revision = holder.revisions.hold;
    ask(
        &mut world,
        112,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Release { task: milestone, revision, again: None },
        ),
    );
    let second = closer(&mut world, milestone);
    assert_ne!(first, second);
    let at = world.assigned.len();
    let landing = wait_landing(&mut world, second);
    let head = branch_tip(&mut world, branch.as_bytes());
    status(&mut world, head, raw::Check::Passed);
    let floor = ways::floor_words(&world);
    let review = ways::reviewer(&mut world, landing, at, &floor);
    ways::approve(&mut world, &review);
    await_owner(&mut world, landing);
    approval_identity::post_approval_read(&mut world, landing, OWNER);
    ways::landed(&mut world, landing);
    wait_ended(&mut world, milestone);
    assert_eq!(
        stored(&world, milestone).ended.as_ref().expect("milestone's end").outcome,
        forge_top::MilestoneOutcome::Complete
    );
    assert_eq!(stored(&world, milestone).last_landing.as_ref().expect("new closer landed").change, landing);
    assert!(!world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(first)))));
    world.close();
}

#[test]
fn a_claim_follows_its_goal_and_milestone_into_main() {
    use super::finding_claim_landings::{NUMBER, finding, merged};
    use forge_top::{ClaimTest, FindingClaim, FindingKind, FindingState};
    use temper_engine_domain_forge_change::Wait;
    use temper_engine_domain_world::tier_runs::Tier;
    const CLAIM: u32 = 1;
    const CLAIM_HEAD: [u8; 32] = [41; 32];
    const CLAIM_LANDING: [u8; 32] = [42; 32];
    const CHANGE: u64 = 74;
    const PULL: u64 = 9;
    let tier = Tier { wait: Wait::Landed, ..Tier::default() };
    let mut world = world_with_tier(false, Some(tier));
    let (milestone, branch) = start_milestone(&mut world);
    let goal = start_goal(&mut world, milestone);
    let goal_branch = format!("temper/{milestone}/g{}", goal.task);
    let kept = forge_top::Finding {
        state: FindingState::Routed,
        goal: Some(goal.task),
        claims: CLAIM,
        claim: Some(FindingClaim {
            number: CLAIM,
            change: CHANGE,
            pull: Some(PULL),
            repository: super::forge_world::REPO,
            branch: goal_branch.as_bytes().into(),
            commits: Box::new([CLAIM_HEAD, CLAIM_LANDING]),
            test: Some(ClaimTest { repository: super::forge_world::REPO, id: super::change_claims::TEST.into() }),
            integrated: None,
            sources: Box::default(),
            missed: Box::default(),
        }),
        ..super::change_claims::finding_row(NUMBER, FindingKind::Qa)
    };
    // Begin with the record left by an ordinary change on the goal's branch.
    let head = world.run_push_edit(&goal, goal_branch.as_bytes(), b"example", b"Polished example", 2);
    status(&mut world, head, raw::Check::Passed);
    world.until(Until::ForgeReplies);
    world.store.seed(Box::new([super::change_claims::finding_record(kept)]), Box::new([]));
    world.restart_same();
    world.until(Until::Ready);
    finish_run(&mut world, &goal, tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() });
    let goal_closer = closer(&mut world, goal.task);
    let landing = wait_landing(&mut world, goal_closer);
    ways::landed(&mut world, landing);
    let goal_merge = merged(&world, landing);
    wait_ended(&mut world, goal.task);
    let carried = finding(&world, NUMBER).claim.as_ref().expect("claim carried by the goal");
    assert_eq!((carried.branch.as_ref(), carried.integrated), (branch.as_bytes(), None));
    assert_eq!(carried.commits.as_ref(), [CLAIM_HEAD, CLAIM_LANDING, goal_merge]);

    let milestone_closer = conclude(&mut world, milestone);
    let at = world.assigned.len();
    let landing = wait_landing(&mut world, milestone_closer);
    let tip = branch_tip(&mut world, branch.as_bytes());
    status(&mut world, tip, raw::Check::Passed);
    let floor = ways::floor_words(&world);
    let review = ways::reviewer(&mut world, landing, at, &floor);
    ways::approve(&mut world, &review);
    await_owner(&mut world, landing);
    approval_identity::post_approval_read(&mut world, landing, OWNER);
    ways::landed(&mut world, landing);
    wait_ended(&mut world, milestone);
    let integrated = merged(&world, landing);
    let row = finding(&world, NUMBER);
    let claim = row.claim.as_ref().expect("claim carried by the milestone");
    assert_eq!((row.state, claim.branch.as_ref()), (FindingState::Claimed, MAIN));
    assert_eq!(claim.commits.as_ref(), [CLAIM_HEAD, CLAIM_LANDING, goal_merge, integrated]);
    assert_eq!(claim.integrated.expect("the milestone landed into main").commit, integrated);
    world.oracle_settle();
}
