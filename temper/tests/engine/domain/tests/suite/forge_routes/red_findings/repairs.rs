//! A standing triager's named repair call makes one funded goal (domain/red-repairs.md, 4).
use super::*;
use forge_top::{self as forge, settings as s};
use skein_lib::Wall;
use temper_client_protocol_wire::v1::Record as CodecRecord;

mod ways;

pub(super) fn finding(number: u32) -> forge::Finding {
    forge::Finding {
        filed_tests: None,
        proof: None,
        claims: 0,
        claim: None,
        rate: None,
        trials: None,
        ask: None,
        proved: None,
        escalation: None,
        holding: None,
        project: 1,
        number,
        kind: forge::FindingKind::Red,
        severity: forge::Severity::High,
        area: None,
        state: forge::FindingState::New,
        title: format!("Broken {number}").into_bytes().into(),
        body: b"reproduce".as_slice().into(),
        filer: forge::Filer::Task(99),
        at: Wall::from_nanos(u64::from(number)),
        why: None,
        hander: None,
        goal: None,
        reason: None,
        seen: None,
        cleared: None,
        repair: None,
        signature: Some(forge::FindingSignature {
            repository: forge_world::REPO,
            source: b"tier-a".as_slice().into(),
            ids: Box::new([format!("test {number}").into_bytes().into()]),
            first: Box::new([]),
            many: false,
        }),
        blame: Some(forge::FindingBlame {
            strength: forge::BlameStrength::Unblamed,
            landings: Box::new([]),
            moved: None,
        }),
    }
}
pub(super) fn landing() -> s::ProjectLanding {
    s::ProjectLanding {
        wait: temper_engine_domain_forge_change::Wait::Landed,
        repairs: Some(s::RepairSettings { goals: 2, attempts: 2, deadline_ms: 86_400_000 }),
        ..s::ProjectLanding::default()
    }
}
fn world() -> (World, engine::Assignment) {
    world_with(true, false, 4)
}
pub(super) fn world_with(closer_kind: bool, prior: bool, seeded_findings: u32) -> (World, engine::Assignment) {
    configured(closer_kind, prior, seeded_findings, false, Vec::new(), None)
}

pub(super) fn with_questions() -> (World, engine::Assignment) {
    with_question_findings(Vec::new())
}

pub(super) fn with_question_findings(extra: Vec<forge::Finding>) -> (World, engine::Assignment) {
    configured(true, true, 5, true, extra, None)
}

fn configured(
    closer_kind: bool,
    prior: bool,
    seeded_findings: u32,
    questions: bool,
    extra: Vec<forge::Finding>,
    reaches: Option<&[u8]>,
) -> (World, engine::Assignment) {
    let mut world = repair_world(1, questions, None, None);
    if let Some(reaches) = reaches {
        super::super::decided::write_project_reaches(&mut world, None, reaches, true);
    }
    // The passing baseline would clear the extra reds attributed to the configured tier.
    let tier_baseline = extra.is_empty();
    seed_findings_with(&mut world, prior, seeded_findings, questions, extra);
    start_triager(world, 1, closer_kind, tier_baseline, b"Triage the project's findings\n\nWays: goal, change\n")
}

pub(super) fn project_two(
    words: &[u8],
    findings: Vec<forge::Finding>,
    existing: Option<forge::Decided>,
) -> (World, engine::Assignment) {
    project_two_with_goal(words, findings, existing, &[])
}

pub(in crate::forge_routes) fn project_two_with_goal(
    words: &[u8],
    findings: Vec<forge::Finding>,
    existing: Option<forge::Decided>,
    goal_files: &'static [(&'static [u8], &'static [u8])],
) -> (World, engine::Assignment) {
    let mut world = repair_world_with_goal(2, true, existing.as_ref().map(|_| 1), None, goal_files);
    // Task, Holdings, Now and Ways fit beside one another.
    world.env.limits.brief.sections = 4;
    let client = world.env.limits.forge.client;
    let mut world = world.with_forge_client(client);
    let mut rows = vec![landing_row(2, landing())];
    rows.extend(
        findings
            .into_iter()
            .map(|row| Record::Forge { row: Box::new(forge::Stored::Finding(forge::Finding { project: 2, ..row })) }),
    );
    if let Some(row) = existing {
        rows.push(Record::Forge { row: Box::new(forge::Stored::Decided(row)) });
    }
    world.store.seed(rows.into(), Box::new([]));
    let ways = if goal_files.is_empty() { b"\n\nWays: goal, change\n".as_slice() } else { b"\n\nWays: goal\n" };
    let words = [words, ways].concat();
    start_triager(world, 2, true, false, &words)
}

fn repair_world(project: u32, questions: bool, decided_per_project: Option<u32>, close_kind: Option<bool>) -> World {
    repair_world_with_goal(project, questions, decided_per_project, close_kind, &[])
}

fn repair_world_with_goal(
    project: u32,
    questions: bool,
    decided_per_project: Option<u32>,
    close_kind: Option<bool>,
    goal_files: &'static [(&'static [u8], &'static [u8])],
) -> World {
    World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            second_project: project == 2,
            decided_per_project,
            kinds: true,
            person_executor: questions,
            goal_closer: true,
            scripted_ways: true,
            goal_files,
            close_kind,
            // A repair goal's brief includes its held work recipes.
            brief: Some(temper_limits_fixtures::small().root.brief),
            delegation_depth: Some(5),
            tier: close_kind.is_none().then_some(tier_runs::Tier {
                wait: temper_engine_domain_forge_change::Wait::Landed,
                ..tier_runs::Tier::default()
            }),
            tasks: Some(12),
            slots: Some(3),
            spec_bytes: Some(8192),
            result_bytes: questions.then_some(4096),
            message_bytes: Some(1024),
            message_result_bytes: Some(if questions { 4096 } else { 512 }),
            message_inbox_bytes: Some(if questions { 24576 } else { 8192 }),
            inbox_messages: Some(16),
            inbox_recipients: Some(37),
            call_records: Some(5),
            party_requests: Some(16),
            ..StoryLimits::default()
        },
    )
}

fn start_triager(
    mut world: World,
    project: u32,
    closer_kind: bool,
    tier_baseline: bool,
    words: &[u8],
) -> (World, engine::Assignment) {
    world.adopt_in(project);
    standing_triager(world, project, closer_kind, tier_baseline, words)
}

fn standing_triager(
    mut world: World,
    project: u32,
    closer_kind: bool,
    tier_baseline: bool,
    words: &[u8],
) -> (World, engine::Assignment) {
    if project == 2 {
        world.send(engine::Event::Party(engine::PartyInput::Period { project, period: 1, budget: 1000, next: None }));
    }
    let mut hello = protocol::hello_slots(Token::new(7), 3, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello")
    };
    worker.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    world.send(hello);
    let intent = world.chat(project, words);
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("triager")
    };
    if !closer_kind {
        batch[0].authority.delegation.kinds = batch[0]
            .authority
            .delegation
            .kinds
            .iter()
            .copied()
            .filter(|kind| *kind != people::Executor::Procedure(6))
            .collect();
    }
    batch[0].label = 3;
    batch[0].flags.conversation = false;
    batch[0].flags.ended_by = people::EndedBy::Standing;
    // Leave depth for the repair goal, its closer and the closer's landing change.
    batch[0].authority.delegation.depth = 4;
    batch[0].budget = people::Budget::AsAllowed { cap: Some(100) };
    let triager = assigned_chat(
        &mut world,
        92,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
    if tier_baseline {
        tiers::baseline(&mut world);
    }
    save_in(
        &mut world,
        project,
        15,
        &s::Value::ProjectTriager(s::ProjectTriager { owner: s::AreaOwner::Charter(1) }),
        30,
    );
    (world, triager)
}
fn seed_findings(world: &mut World, prior: bool, seeded_findings: u32, questions: bool) {
    seed_findings_with(world, prior, seeded_findings, questions, Vec::new());
}
fn seed_findings_with(
    world: &mut World,
    prior: bool,
    seeded_findings: u32,
    questions: bool,
    extra: Vec<forge::Finding>,
) {
    let mut landing = landing();
    let repairs = landing.repairs.as_mut().expect("repair story fixture");
    if questions {
        repairs.goals = 1;
    }
    let mut rows = vec![landing_row(1, landing)];
    let findings = (1..=seeded_findings).map(|number| {
        let mut row = finding(number);
        if prior && number == 1 || questions && number == 4 {
            row.repair = Some(forge::FindingRepair {
                answered: false,
                goal: 999,
                made: true,
                attempts: if number == 4 { 2 } else { 1 },
                cancelled: number == 4,
                failing: Box::new([format!("test {number}").into_bytes().into()]),
                until: None,
                judging: None,
            });
        }
        row
    });
    rows.extend(findings.chain(extra).map(|row| Record::Forge { row: Box::new(forge::Stored::Finding(row)) }));
    world.store.seed(rows.into(), Box::new([]));
}
fn landing_row(project: u32, landing: s::ProjectLanding) -> Record {
    let setting = s::SettingRow {
        key: s::SettingKey { kind: 4, scope: project, number: 1, slot: s::SettingSlot::Change },
        edit: s::Edit::Set(s::SizedValue {
            size: s::landing_record(&landing)
                .measure(&temper_client_protocol_wire::v1::CEILINGS)
                .expect("repair story fixture"),
            value: s::Value::Landing(landing),
        }),
    };
    Record::Forge { row: Box::new(forge::Stored::Setting(setting)) }
}

pub(super) fn save(world: &mut World, kind: u32, value: &s::Value, key: u8) {
    save_in(world, 1, kind, value, key);
}
pub(in crate::forge_routes) fn save_in(world: &mut World, project: u32, kind: u32, value: &s::Value, key: u8) {
    let items = Box::new([kinds::item(kind, project, 1, value)]);
    let against = kinds::revision(&world.store.rows);
    world.send(engine::Event::Party({
        let kinds = kinds::decoded(items.as_ref());
        let change = Box::new(jig_domain_core::settings::Change {
            against,
            items,
            running: jig_domain_core::settings::Running::Stays,
        });
        engine::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: world.signed_in.expect("repair story fixture"),
                    key: [key; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [key; 32],
                    projects: jig_domain_core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(jig_domain_core::Carrying::Settings(change)),
            models: Box::new([]),
            kinds,
        }
    }));
    world.until(Until::Ready);
    assert_eq!(kinds::revision(&world.store.rows), against + 1, "kind {kind}: {:?}", world.web_replies.last());
}
pub(super) fn call(run: &engine::Assignment, input: &str) -> engine::Call {
    let input = smith_domain_run::HostInput::attested(input.as_bytes().into()).expect("repair story fixture");
    let temper_engine_smith::Decoded::Call(call) = temper_engine_smith::call(
        smith_domain_run::CallName { activation: run.attempt, completion: 1, position: 1 },
        b"finding",
        &input,
    )
    .expect("repair story fixture") else {
        panic!("finding call")
    };
    call
}
pub(super) fn made(answer: &engine::CallAnswer) -> u64 {
    let engine::CallAnswer::Finding(answer) = answer else { panic!("finding answer {answer:?}") };
    let engine::FindingToolAnswer::Write(reply) = answer.as_ref() else { panic!("finding write") };
    let Ok(forge::FindingDone::Repaired(goal)) = reply.result else { panic!("repair refused: {:?}", reply.result) };
    goal
}
pub(super) fn row(world: &World, number: u32) -> &forge::Finding {
    findings(world).into_iter().find(|row| row.number == number).expect("repair story fixture")
}
fn settle(world: &mut World) {
    world.until(Until::Ready);
}

#[test]
fn a_named_repair_makes_one_funded_goal_and_routes_two_findings_in_its_kept_decision() {
    let (mut world, triager) = world();
    let parent = task(&world, triager.task).clone();
    let input = call(&triager, r#"{"act":"repair","numbers":[2,1],"words":"Fix both from their common cause."}"#);
    world.protocol.defer_render = true;
    let event = world.protocol.call(Token::new(7), triager.task, triager.attempt, 180, input.clone());
    world.send(event);
    let mut atomic = false;
    // A decoded call can submit its decision in the arrival step.
    for tick in 0..=LANDING_TICKS {
        if tick != 0 {
            world.tick();
        }
        for (_, writes) in &world.store.pending {
            let findings = writes.iter().filter(|write| matches!(write, engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Finding(row) if row.state == forge::FindingState::Routed))).count();
            if findings != 0 {
                assert_eq!(findings, 2);
                let decisions = writes.iter().filter(|write| matches!(write, engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Decided(_)))).count();
                assert_eq!(decisions, 1, "repair and its decision row share a commit");
                assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) if row.requester == tasks::Party::Task(triager.task) && row.work == row.number && row.recipe.as_deref() == Some(b"goal"))));
                assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Call { answer: forge::CallPayload::Finding(_), .. }))));
                atomic = true;
            }
        }
        if !world.protocol.pending_renders.is_empty() && row(&world, 1).goal.is_some() && world.store.pending.is_empty()
        {
            break;
        }
    }
    assert!(atomic, "making, both findings and keyed answer share a transaction: {:?}", world.protocol.answers);
    let answer = world.protocol.answers.last().expect("repair story fixture").1.clone();
    let goal = made(&answer);
    let rows = super::super::decided::rows(&world);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].goal, Some(goal));
    assert_eq!(
        temper_engine_smith::answer(&answer).text(),
        format!("Repair started for findings 1/2, 1/1: task {goal}.").as_bytes()
    );
    let goal_row = task(&world, goal);
    assert_eq!(goal_row.executor(), tasks::Executor::Agent { charter: 1 });
    assert_eq!(goal_row.requester, tasks::Party::Task(triager.task));
    assert_eq!(goal_row.funder, tasks::Funder::Task(triager.task));
    let budget =
        (parent.numbers.budget - parent.numbers.spent - parent.numbers.spent_below - parent.numbers.reserved) / 2;
    assert_eq!(goal_row.numbers.budget, budget);
    assert_eq!(task(&world, triager.task).numbers.reserved, parent.numbers.reserved + budget);
    let recipes = jig_domain_core::test_access::core(world.root.test_engine()).work(goal).expect("repair work");
    assert_eq!(recipes.name.as_ref(), b"goal");
    let start = recipes.named(b"goal").expect("stock start");
    assert_eq!((goal_row.work, goal_row.recipe.as_deref()), (goal, Some(b"goal".as_slice())));
    assert_eq!((goal_row.tracked, goal_row.label), (start.template.tracked, start.template.label));
    assert_eq!(goal_row.llm(), None);
    assert_eq!(
        goal_row.flags,
        tasks::Flags {
            ended_by: tasks::EndedBy::Closer(tasks::Closer { connector: 0, code: 6 }),
            conversation: false,
            listed: true,
            retention: tasks::Retention::Kept
        }
    );
    assert_eq!(goal_row.contract, start.template.contract);
    assert_eq!(goal_row.authority.delegation.depth, parent.authority.delegation.depth - 1);
    assert!(
        goal_row.holdings.iter().any(|holding| match holding {
            tasks::Holding::Write { resource, .. } =>
                resource.connector == 0
                    && resource.path.last().is_some_and(|branch| branch.ends_with(format!("/g{goal}").as_bytes())),
            tasks::Holding::Slot { .. } => false,
        }),
        "the goal holds its own goal branch, not just an implicit run branch"
    );
    assert!(goal_row.spec.words.starts_with(
        b"Repair 2 tests failing in tier-a\n\nFix both from their common cause.\n\nRepository: org/repo. Tier: tier-a."
    ));
    assert!(
        goal_row
            .spec
            .words
            .windows(b"Finding 1/1: Broken 1\nAttempt 1 of 2.\n".len())
            .any(|bytes| bytes == b"Finding 1/1: Broken 1\nAttempt 1 of 2.\n")
    );
    assert_routed(&world, goal, triager.task);
    world.drain_cut();
    world.protocol.pending_renders.clear();
    world.protocol.answers.clear();
    world.protocol.defer_render = false;
    world.restart_same();
    settle(&mut world);
    let before = task(&world, triager.task).delegates.clone();
    let event = world.protocol.call(Token::new(7), triager.task, triager.attempt, 180, input);
    world.send(event);
    settle(&mut world);
    assert_eq!(world.answers.last(), Some(&answer));
    assert_eq!(task(&world, triager.task).delegates, before, "key replay makes no second goal");
    assert_eq!(super::super::decided::rows(&world), rows, "key replay makes no second row");
    world.close();
}

#[test]
fn a_named_repair_uses_the_title_above_its_sort() {
    let (mut world, triager) = world();
    let answer = escalations::finding_call(
        &mut world,
        &triager,
        180,
        r#"{"act":"repair","numbers":[2,1],"words":"Repair the tests broken by the queue change\n\nFix both from their common cause.\nKeep their coverage."}"#,
    );
    let goal = made(&answer);
    assert!(task(&world, goal).spec.words.starts_with(
        b"Repair the tests broken by the queue change\n\nFix both from their common cause.\nKeep their coverage.\n\nRepository: org/repo. Tier: tier-a.\n"
    ));
    world.close();
}

fn assert_routed(world: &World, goal: u64, triager: u64) {
    assert_eq!(task(world, goal).connector_holdings(), []);
    let routed = news(world, goal);
    assert_eq!(routed.len(), 2, "one unread news entry per routed finding");
    let heard: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(tasks::ActivityLine {
                task,
                line: tasks::Line::Heard(message),
                ..
            }))) if *task == goal && message.words.starts_with(b"Finding ") => Some(message),
            _ => None,
        })
        .collect();
    assert_eq!(heard.len(), 2);
    let making_wall = heard[0].at;
    for ((number, inbox), activity) in [1, 2].into_iter().zip(routed).zip(heard) {
        let line = format!("Finding 1/{number} for you: Broken {number}\n");
        assert!(inbox.words.starts_with(line.as_bytes()));
        assert_eq!(inbox.hits, 1);
        assert!(activity.words.starts_with(line.as_bytes()));
    }
    for number in [1, 2] {
        let repair = row(world, number).repair.as_ref().expect("repair story fixture");
        let holding = row(world, number).holding.as_ref().expect("repair keeps the former holding's generation");
        assert_eq!(
            (holding.holder, holding.generation, &holding.state, holding.due),
            (None, 1, &forge::HoldingState::Settled, None)
        );
        let subject = format!("finding 1/{number}");
        assert!(
            task(world, triager).connector_holdings().iter().all(|kept| kept.subject.as_ref() != subject.as_bytes())
        );
        assert_eq!((row(world, number).state, row(world, number).goal), (forge::FindingState::Routed, Some(goal)));
        assert_eq!(
            (repair.goal, repair.made, repair.attempts, repair.cancelled, repair.judging),
            (goal, true, 1, false, None)
        );
        let deadline = repair.until.expect("repair story fixture").as_nanos();
        assert_eq!(deadline, making_wall.as_nanos() + Duration::from_millis(86_400_000).as_nanos());
    }
}

#[test]
fn an_owner_repairs_as_the_triagers_delegate_and_keeps_prior_failing_ids_until_judged() {
    let (mut world, triager) =
        configured(true, true, 4, false, Vec::new(), Some(b"[defaults.reaches]\nfindings = 'must-ask'\n"));
    let before = row(&world, 1).repair.as_ref().expect("repair story fixture").failing.clone();
    let project = 1;
    world.send(engine::Event::Party(engine::PartyInput::Application {
        reply_to: ReplyTo::new(Token::new(700)),
        sign_in: world.signed_in.expect("repair story fixture"),
        scope: people::ApplicationScope::Project(project),
        key: [70; 16],
        digest: [70; 32],
        carried: None,
        request: engine::Application::TriageFinding(forge::TriageFinding {
            project,
            number: 1,
            act: forge::Triage::Repair(forge::RepairAct {
                answered: None,
                way: Some(b"goal".as_slice().into()),
                more: Box::new([]),
                words: b"A person approved this retry.".as_slice().into(),
            }),
        }),
    }));
    settle(&mut world);
    let Some(forge::TriageFindingAnswer::Repaired(goal)) = world.finding_triages.last() else {
        panic!("owner repair: {:?}", world.finding_triages)
    };
    let goal = *goal;
    assert_eq!(task(&world, goal).requester, tasks::Party::Task(triager.task));
    assert_eq!(task(&world, goal).funder, tasks::Funder::Task(triager.task));
    assert_eq!(task(&world, goal).llm(), None, "none takes the charter's current default");
    assert!(super::super::decided::rows(&world).is_empty(), "a party repair writes no row");
    let repair = row(&world, 1).repair.as_ref().expect("repair story fixture");
    assert_eq!((repair.goal, repair.attempts, repair.cancelled), (goal, 2, false));
    assert_eq!(repair.failing, before);
    assert!(
        task(&world, goal)
            .spec
            .words
            .windows(b"Attempt 2 of 2.\nStill failing after task 999: 1 of its tests.\ntest 1\n".len())
            .any(|bytes| bytes == b"Attempt 2 of 2.\nStill failing after task 999: 1 of its tests.\ntest 1\n")
    );
    world.close();
}

#[test]
fn repair_refuses_no_standing_triager_permission_and_jigs_making_without_finding_writes() {
    let (mut world, triager) = world();
    save(&mut world, 15, &s::Value::ProjectTriager(s::ProjectTriager { owner: s::AreaOwner::Charter(4) }), 31);
    let before = row(&world, 1).clone();
    let answer =
        world.scripted_call(&triager, 180, call(&triager, r#"{"act":"repair","numbers":[1],"words":"fix"}"#).tool);
    assert_eq!(temper_engine_smith::answer(&answer).text(), b"no triager stands in project 1");
    assert_eq!(row(&world, 1), &before);
    save(&mut world, 15, &s::Value::ProjectTriager(s::ProjectTriager { owner: s::AreaOwner::Charter(1) }), 32);
    world.scripted_read_inbox(&triager);
    let before = row(&world, 1).clone();
    let ask = world.chat(1, b"Another agent");
    let other = assigned_chat(&mut world, 93, ask);
    let answer = world.scripted_call(&other, 181, call(&other, r#"{"act":"repair","numbers":[1],"words":"fix"}"#).tool);
    assert_eq!(
        temper_engine_smith::answer(&answer).text(),
        format!("finding 1/1 is not yours: its owner is task {}", triager.task).as_bytes()
    );
    assert_eq!(row(&world, 1), &before);
    world.close();
    let (mut world, triager) = world_with(false, false, 4);
    world.scripted_read_inbox(&triager);
    let before = row(&world, 1).clone();
    let numbers = task(&world, triager.task).numbers;
    let answer =
        world.scripted_call(&triager, 180, call(&triager, r#"{"act":"repair","numbers":[1],"words":"fix"}"#).tool);
    assert_eq!(temper_engine_smith::answer(&answer).text(), b"Refused: executor");
    assert_eq!(row(&world, 1), &before);
    assert!(task(&world, triager.task).delegates.is_empty());
    assert_eq!(task(&world, triager.task).numbers.reserved, numbers.reserved);
    world.close();
}

#[test]
fn two_live_repair_goals_refuse_a_third_until_one_ends() {
    let (mut world, triager) =
        configured(true, false, 4, false, Vec::new(), Some(b"[defaults.reaches]\nfindings = 'ask'\n"));
    super::super::decided::set_dial(&mut world, forge_top::DialPosition::HandsOff);
    let first =
        world.scripted_call(&triager, 180, call(&triager, r#"{"act":"repair","numbers":[1],"words":"fix one"}"#).tool);
    let first = made(&first);
    let second =
        world.scripted_call(&triager, 181, call(&triager, r#"{"act":"repair","numbers":[2],"words":"fix two"}"#).tool);
    let second = made(&second);
    let before = row(&world, 3).clone();
    let answer = world.scripted_call(
        &triager,
        182,
        call(&triager, r#"{"act":"repair","numbers":[3],"words":"fix three"}"#).tool,
    );
    assert_eq!(
        temper_engine_smith::answer(&answer).text(),
        format!("project 1 has its 2 repairs live: task {first}, task {second}").as_bytes()
    );
    assert_eq!(row(&world, 3), &before);
    assert_eq!(task(&world, triager.task).delegates.as_ref(), &[first, second]);
    assert_eq!(super::super::decided::rows(&world).len(), 2, "cap refusal wrote no row");
    super::super::decided::set_dial(&mut world, forge_top::DialPosition::AsSet);
    let answer = repair(&mut world, &triager, 184, 3);
    assert_eq!(temper_engine_smith::answer(&answer).text(), b"routine repairs ask in project 1: escalate findings 1/3");
    super::super::decided::set_dial(&mut world, forge_top::DialPosition::HandsOff);

    let goal = assignment(&mut world, first);
    finish_repair_goal(&mut world, &goal);
    assert_eq!(row(&world, 1).repair.as_ref().expect("first repair").until, None);
    assert!(row(&world, 2).repair.as_ref().expect("second repair").until.is_some());
    let third = repair(&mut world, &triager, 183, 3);
    let third = made(&third);
    assert!(![first, second].contains(&third));
    assert_eq!(row(&world, 3).goal, Some(third));
    assert!(row(&world, 3).repair.as_ref().expect("third repair").until.is_some());
    world.close();
}

pub(super) fn assignment(world: &mut World, goal: u64) -> engine::Assignment {
    until(world, LANDING_TICKS, "repair goal assigned", |world| world.assigned.iter().any(|run| run.task == goal));
    world.assigned.iter().find(|run| run.task == goal).expect("repair goal assignment").clone()
}

const REPAIR_REPORT: &[u8] = b"Ran the reported tests; none required a change.";

fn report_repair_goal(world: &mut World, goal: &engine::Assignment, report: &[u8]) {
    // Read the offered finding news before reporting.
    world.scripted_read_inbox(goal);
    let mut event = world.protocol.answer(
        Token::new(7),
        goal.task,
        goal.attempt,
        5,
        tasks::End::Finished { result: tasks::TaskResult::Report { words: report.into() }, cancel_delegates: false },
        engine::Parts::none(),
    );
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        panic!("repair goal finish")
    };
    answer.turns = task(world, goal.task).turn();
    world.send(event);
}

fn start_repair_close(world: &mut World, goal: &engine::Assignment, report: &[u8]) -> u64 {
    report_repair_goal(world, goal, report);
    until(world, LANDING_TICKS, "closer or first holding reminder", |world| {
        let row = task(world, goal.task);
        row.closer.is_some() || row.connector_holdings().iter().any(|kept| kept.state.reminder.is_some())
    });
    let closer = task(world, goal.task).closer;
    if let Some(run) = super::reminded_run(world, goal) {
        report_repair_goal(world, &run, report);
    }
    closer.unwrap_or_else(|| {
        until(world, LANDING_TICKS, "repair goal made its closer", |world| task(world, goal.task).closer.is_some());
        task(world, goal.task).closer.expect("repair goal closer")
    })
}

fn finish_repair_goal(world: &mut World, goal: &engine::Assignment) {
    let closer = start_repair_close(world, goal, b"Done");
    until(world, LANDING_TICKS, "repair goal ended by its closer", |world| {
        goal_landing::ended(world, goal.task).is_some()
    });
    let phase = &goal_landing::ended(world, goal.task).expect("repair goal ended").phase;
    assert!(matches!(phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
    assert_eq!(phase, &goal_landing::ended(world, closer).expect("closer ended").phase);
    settle(world);
}

const REPAIR_FINDING: u32 = 1;
const REPAIR_CALL: u64 = 180;

#[test]
fn an_unchanged_repair_closes_without_a_close_job_or_landing() {
    let mut world = repair_world(1, false, None, Some(true));
    seed_findings(&mut world, false, REPAIR_FINDING, false);
    let (mut world, triager) =
        start_triager(world, 1, true, false, b"Triage the project's findings\n\nWays: goal, change\n");
    let number = made(&repair(&mut world, &triager, REPAIR_CALL, REPAIR_FINDING));
    let goal = assignment(&mut world, number);
    let branch = goal.workspace.repositories[0].push.clone().expect("repair goal branch");
    let starting = goal_branch::branch_tip(&mut world, &branch);
    let main = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"unrelated", b"edit", 1)
        .expect("main advances past the repair's starting commit");

    let closer = start_repair_close(&mut world, &goal, REPAIR_REPORT);
    until(&mut world, LANDING_TICKS, "repair ends or asks for a close change", |world| {
        close_attempted(world, closer) || goal_landing::ended(world, goal.task).is_some()
    });
    assert!(!close_attempted(&world, closer), "an unchanged repair must not request the close hook");
    settle(&mut world);

    let report = goal_closer::result_words(&world, goal.task);
    assert!(report.windows(REPAIR_REPORT.len()).any(|part| part == REPAIR_REPORT), "{report:?}");
    assert_eq!(row(&world, REPAIR_FINDING).repair.as_ref().expect("the repair record").until, None);
    assert!(!world.writes.iter().any(|write| matches!(write, skein_forge::api::Write::OpenPull { .. })));
    assert_eq!(goal_branch::branch_tip(&mut world, &branch), starting);
    assert_eq!(goal_branch::branch_tip(&mut world, b"main"), main);
    world.close();
}

fn close_attempted(world: &World, closer: u64) -> bool {
    goal_closer::closer_row(world, closer).is_some_and(|row| !row.close_changes.is_empty())
}

fn repair(world: &mut World, triager: &engine::Assignment, name: u64, number: u32) -> engine::CallAnswer {
    let input = format!(r#"{{"act":"repair","numbers":[{number}],"words":"Fix the remaining failure."}}"#);
    world.scripted_call(triager, name, call(triager, &input).tool)
}

fn assert_back(world: &World, triager: u64, number: u32, goal: u64, attempt: u8, run: u64) {
    let back = row(world, number);
    assert_eq!((back.state, back.goal, back.hander, back.cleared), (forge::FindingState::New, None, None, None));
    let repair = back.repair.as_ref().expect("returned repair");
    assert_eq!((repair.goal, repair.attempts, repair.until, repair.judging), (goal, attempt, None, None));
    assert_eq!(repair.failing.as_ref(), [Box::from(b"suite.alpha".as_slice())]);
    let why = format!("repair task {goal} ended and slow run {run} still fails 1 of its tests");
    assert_eq!(back.why.as_deref(), Some(why.as_bytes()));
    let back_line = format!("Back: {why}");
    let news = news(world, triager);
    assert!(
        news.iter().any(|word| {
            core::str::from_utf8(&word.words).expect("news is text").lines().nth(2) == Some(back_line.as_str())
        }),
        "missing {back_line:?} in {:?}",
        news.iter().map(|word| String::from_utf8_lossy(&word.words)).collect::<Vec<_>>()
    );
}

#[test]
fn a_landed_repair_still_red_returns_for_one_retry_then_asks_before_repairing_again() {
    let (mut world, triager) = world_with(true, false, 0);
    external_red(&mut world);
    let filed = findings(&world);
    let [finding] = filed.as_slice() else { panic!("one red filed by the run") };
    let number = finding.number;
    assert_eq!(finding.state, forge::FindingState::New);
    let first = made(&repair(&mut world, &triager, 180, number));
    let goal = assignment(&mut world, first);
    let branch = goal.workspace.repositories[0].push.clone().expect("repair goal branch");
    let head = world.run_push_edit(&goal, &branch, b"repair", b"partial fix", 1);
    goal_landing::status(&mut world, head, raw::Check::Passed);
    goal_closes::park_goal(&mut world, &goal);
    if let Some(run) = super::reminded_run(&mut world, &goal) {
        goal_closes::park_goal(&mut world, &run);
    }
    let closer = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge::Stored::Closer(row) if row.goal == first => Some(row.task),
                _ => None,
            },
            Record::Core(_) => None,
        })
        .unwrap_or_else(|| panic!("repair goal should make its closer: {:?}", task(&world, first).phase));
    let landing = goal_closer::wait_landing(&mut world, closer);
    until(&mut world, LANDING_TICKS, "repair goal ended at its landing", |world| {
        goal_landing::ended(world, first).is_some()
            && row(world, number).repair.as_ref().expect("landed repair").until.is_none()
    });
    assert_eq!(tier(&world).record.last_run, Some(2), "goal ends before the covering run is judged");
    let merge = tier_runs::merge(&world, landing);
    let waiting = row(&world, number);
    assert_eq!((waiting.state, waiting.goal), (forge::FindingState::Routed, Some(first)));
    let pending = waiting.repair.as_ref().expect("waiting repair");
    assert_eq!(
        (pending.attempts, pending.until, pending.judging),
        (1, None, Some(forge::RepairJudging::Landing(merge)))
    );
    until(&mut world, RUN_TICKS * 3, "repair landing judged", |world| {
        tier(world).record.last_run == Some(3) && tier(world).posting.is_none()
    });
    assert_back(&world, triager.task, number, first, 1, 3);

    let second = made(&repair(&mut world, &triager, 181, number));
    assert_ne!(second, first);
    let words = core::str::from_utf8(&task(&world, second).spec.words).expect("repair spec is text");
    assert!(
        words.contains(&format!("Attempt 2 of 2.\nStill failing after task {first}: 1 of its tests.\n")),
        "{words}"
    );
    let goal = assignment(&mut world, second);
    let main = goal_branch::branch_tip(&mut world, b"main");
    finish_repair_goal(&mut world, &goal);
    assert_eq!(goal_branch::branch_tip(&mut world, b"main"), main, "the retry did not land");
    assert_eq!(tier(&world).record.last_run, Some(3), "no new run for the unlanded repair");
    assert_back(&world, triager.task, number, second, 2, 3);

    let answer = repair(&mut world, &triager, 182, number);
    assert_eq!(
        temper_engine_smith::answer(&answer).text(),
        format!("ask before repairing finding 1/{number} again").as_bytes()
    );
    world.close();
}
