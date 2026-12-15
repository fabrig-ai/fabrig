//! Repair starts and their refusals (temper/docs/design/domain/red-repairs.md, 4 and 10).
use super::*;

const WORDS: &[u8] = b"Triage today's findings";
const GOAL: &[u8] = b"goal";

fn ungranted() -> (World, engine::Assignment) {
    let mut world = repair_world(1, false, None, None);
    seed_findings(&mut world, false, 2, false);
    start_triager(world, 1, true, true, WORDS)
}

#[test]
fn a_person_names_the_stock_goal_for_two_findings_without_a_triager_grant() {
    let (mut world, triager) = ungranted();
    world.send(engine::Event::Party(engine::PartyInput::Application {
        reply_to: ReplyTo::new(Token::new(700)),
        sign_in: world.signed_in.expect("signed in to the project"),
        scope: people::ApplicationScope::Project(1),
        key: [70; 16],
        digest: [70; 32],
        carried: None,
        request: engine::Application::TriageFinding(forge::TriageFinding {
            project: 1,
            number: 1,
            act: forge::Triage::Repair(forge::RepairAct {
                more: Box::new([2]),
                words: b"Fix the shared problem".as_slice().into(),
                answered: None,
                way: Some(GOAL.into()),
            }),
        }),
    }));
    settle(&mut world);
    let Some(forge::TriageFindingAnswer::Repaired(root)) = world.finding_triages.last() else {
        panic!("party repair: {:?}", world.finding_triages);
    };
    let root = *root;
    let task = task(&world, root);
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let recipes = core.work(root).expect("stock work");
    let start = recipes.named(GOAL).expect("stock start");
    assert_eq!(recipes.name.as_ref(), GOAL);
    assert_eq!(recipes.revision, 0);
    assert_eq!(task.recipe.as_deref(), Some(GOAL));
    assert_eq!(task.work, root);
    assert_eq!(task.executor(), tasks::Executor::Agent { charter: 1 });
    assert_eq!(task.requester, tasks::Party::Task(triager.task));
    assert_eq!(task.funder, tasks::Funder::Task(triager.task));
    assert_eq!((task.flags, task.label), (start.template.flags, start.template.label));
    assert!(matches!(task.flags.ended_by, tasks::EndedBy::Closer(_)));
    assert!(task.holdings.iter().any(|hold| matches!(hold, tasks::Holding::Write { resource, .. }
        if resource.path.last().is_some_and(|branch| branch.ends_with(format!("/g{root}").as_bytes())))));
    assert!(task.spec.words.starts_with(
        b"Repair 2 tests failing in tier-a\n\nFix the shared problem\n\nRepository: org/repo. Tier: tier-a."
    ));
    assert!(core::str::from_utf8(&task.spec.words).unwrap().contains("Fixes-finding: 1\nFixes-finding: 2\n"));
    for number in [1, 2] {
        let finding = row(&world, number);
        assert_eq!((finding.state, finding.goal), (forge::FindingState::Routed, Some(root)));
        assert_eq!(finding.repair.as_ref().unwrap().attempts, 1);
    }
    assert_eq!(super::super::super::decided::rows(&world).len(), 0);
    world.close();
}

#[test]
fn an_ungranted_triagers_stock_change_waits_for_its_own_landing_run() {
    let mut world = repair_world(1, false, None, None);
    seed_findings(&mut world, false, 0, false);
    let (mut world, triager) = start_triager(world, 1, true, true, WORDS);
    super::super::external_red(&mut world);
    let filed = findings(&world);
    let [finding] = filed.as_slice() else { panic!("one red finding") };
    let number = finding.number;
    let root = made(&repair(&mut world, &triager, 180, number));
    let change = task(&world, root);
    assert!(matches!(change.executor(), tasks::Executor::Procedure { .. }));
    assert_eq!(change.requester, tasks::Party::Task(triager.task));
    assert_eq!(change.funder, tasks::Funder::Task(triager.task));
    assert_eq!(change.work, root);
    assert_eq!(change.recipe.as_deref(), Some(b"change".as_slice()));
    assert!(change.spec.parameters.iter().any(|param| matches!(param,
        tasks::Parameter::Bytes { name: forge::routing::WAY_CHANGE, value } if !value.is_empty())));
    assert_eq!(row(&world, number).goal, Some(root));
    until(&mut world, LANDING_TICKS, "change producer assigned", |world| {
        world.assigned.iter().any(|assignment| assignment.task != triager.task)
    });
    let producer = world.assigned.iter().find(|assignment| assignment.task != triager.task).unwrap().clone();
    let change = goal_landing::row(&world, root);
    assert_eq!(change.repository, forge_world::REPO);
    assert_eq!(change.base.as_ref(), b"main");
    assert_eq!(change.goal, None, "there is no tracked goal above this change");
    let branch = change.branch.clone();
    super::super::super::change_tool::deliver_change(&mut world, &producer, &branch, b"Repair the failing test");
    let reviews = |world: &World| {
        world.assigned.iter().find(|run| run.task != triager.task && run.task != producer.task).cloned()
    };
    until(&mut world, LANDING_TICKS, "stock review assigned", |world| reviews(world).is_some());
    let review = reviews(&world).unwrap();
    world.send(protocol::turn(Token::new(7), review.task, review.attempt, 1, 0, None, &review.task.to_be_bytes()));
    super::super::super::reviews::finish_review(
        &mut world,
        &review,
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 1,
            fields: Box::new([]),
            words: b"Reviewed".as_slice().into(),
        },
    );
    until(&mut world, LANDING_TICKS, "repair change ends", |world| goal_landing::ended(world, root).is_some());
    assert!(matches!(row(&world, number).repair.as_ref().unwrap().judging, Some(forge::RepairJudging::Landing(_))));
    until(&mut world, RUN_TICKS * 3, "repair landing judged", |world| {
        tier(world).record.last_run == Some(3) && tier(world).posting.is_none()
    });
    assert_back(&world, triager.task, number, root, 1, 3);
    world.close();
}

fn repair_ways(budgets_on: bool) -> (World, engine::Assignment) {
    const OFFER: &[u8] = b"offer = ['mend', 'costly']\n";
    const CHARTER: &[u8] = b"+++\nsettings = 'goal'\n+++\nMend the failed tests.\n";
    const MEND: &[u8] = b"headline = 'Mend the tests'\nstart = 'mend'\n[tasks.mend]\nexecutor = { agent = 'mender' }\n";
    const COSTLY: &[u8] = b"headline = 'Make the expensive fix'\nstart = 'costly'\n[tasks.costly]\nexecutor = { agent = 'mender' }\nbudget = 101\n";
    let mut world = repair_world(1, false, None, None);
    if budgets_on {
        world = world.with_budgets_on();
    }
    seed_findings(&mut world, false, 2, false);
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    let world = super::super::super::work::method_world(
        world,
        &[
            (b".temper/ways.toml", OFFER),
            (b".temper/charters/mender.md", CHARTER),
            (b".temper/ways/mend.toml", MEND),
            (b".temper/ways/costly.toml", COSTLY),
        ],
    );
    let (mut world, triager) = standing_triager(world, 1, true, true, b"Triage\n\nWays: costly, mend\n");
    world.scripted_read_inbox(&triager);
    (world, triager)
}

#[test]
fn a_named_repair_can_exceed_the_triagers_available_spend_when_budgets_are_off() {
    let (mut world, triager) = repair_ways(false);
    crate::forge_routes::budgets_off(&mut world, 179);
    let answer = escalations::finding_call(
        &mut world,
        &triager,
        180,
        r#"{"act":"repair","numbers":[1],"words":"fix","way":"costly"}"#,
    );
    let root = made(&answer);
    let repair = task(&world, root);
    assert_eq!(repair.requester, tasks::Party::Task(triager.task));
    assert_eq!(repair.numbers.budget, 10100);
    assert_eq!(row(&world, 1).goal, Some(root));
    world.close();
}

#[test]
fn an_own_repair_way_uses_its_start_and_refuses_its_unfunded_named_budget() {
    let (mut world, triager) = repair_ways(true);
    let numbers = task(&world, triager.task).numbers;
    let left = numbers.budget - numbers.spent - numbers.spent_below - numbers.reserved;
    let before = row(&world, 1).clone();
    let refusal = escalations::finding_call(
        &mut world,
        &triager,
        180,
        r#"{"act":"repair","numbers":[1],"words":"fix","way":"costly"}"#,
    );
    assert_eq!(
        temper_engine_smith::answer(&refusal).text(),
        format!("the triager's period has {left} left, short of the repair's budget 10100").as_bytes()
    );
    assert_eq!(row(&world, 1), &before);
    assert!(task(&world, triager.task).delegates.is_empty());
    assert_eq!(super::super::super::decided::rows(&world).len(), 0);
    let answer = escalations::finding_call(
        &mut world,
        &triager,
        181,
        r#"{"act":"repair","numbers":[1],"words":"fix","way":"mend"}"#,
    );
    let root = made(&answer);
    let task = task(&world, root);
    let core = jig_domain_core::test_access::core(world.root.test_engine());
    let recipes = core.work(root).expect("project's work");
    assert!(recipes.revision > 0);
    assert_eq!(recipes.name.as_ref(), b"mend");
    assert_eq!(task.recipe.as_deref(), Some(b"mend".as_slice()));
    assert_eq!(task.numbers.budget, left / 2);
    assert_eq!(row(&world, 1).goal, Some(root));
    world.close();
}

#[test]
fn way_refusals_precede_attempts_and_leave_the_findings_untouched() {
    const REMEDY: &str = "; the standing role asks its person to decide or start the work";
    for (words, cases) in [
        (WORDS, &[("goal", "way: this standing role has no grant", true)][..]),
        (
            b"Triage\n\nWays: goal, missing, land, milestone\n",
            &[
                ("change", "way `change` is not in the grant; granted ways: goal, missing, land, milestone", true),
                ("missing", "way `missing` isn't offered in project-1; it offers land, change, goal, milestone", true),
                ("land", "way `land` takes a diff; this start supplies no code", true),
                (
                    "milestone",
                    "way `milestone` starts with a gathering; a repair starts a way whose start is an agent or a change",
                    false,
                ),
            ][..],
        ),
    ] {
        let mut world = repair_world(1, false, None, None);
        let mut exhausted = finding(1);
        exhausted.repair = Some(forge::FindingRepair {
            answered: false,
            goal: 999,
            made: true,
            attempts: 2,
            cancelled: false,
            failing: Box::new([]),
            until: None,
            judging: None,
        });
        world.configure_landing_file(1, landing());
        world.store.seed(Box::new([Record::Forge { row: Box::new(forge::Stored::Finding(exhausted)) }]), Box::new([]));
        let (mut world, triager) = start_triager(world, 1, true, true, words);
        world.scripted_read_inbox(&triager);
        let before = row(&world, 1).clone();
        for (index, (way, why, remedy)) in cases.iter().enumerate() {
            let input = format!(r#"{{"act":"repair","numbers":[1],"words":"fix","way":"{way}"}}"#);
            let answer = escalations::finding_call(&mut world, &triager, 180 + u64::try_from(index).unwrap(), &input);
            let suffix = if *remedy { REMEDY } else { "" };
            assert_eq!(temper_engine_smith::answer(&answer).text(), format!("{why}{suffix}").as_bytes());
            assert_eq!(row(&world, 1), &before);
            assert!(task(&world, triager.task).delegates.is_empty());
            assert_eq!(super::super::super::decided::rows(&world).len(), 0);
        }
        world.close();
    }
}
