//! The gallery's standing triager starts changes and proposes milestones (temper/docs/design/protocol/way-gallery.md, 5).
use super::{PROJECT, REPO, assert_taken, gallery_world};
use crate::forge_routes::{
    Token, Until, World, assigned_chat, engine, goal_closes, light_rules::change_row, live_task, milestones, people,
    raw, reviews::producer_for, tasks, ways,
};
use engine::{ChangeCall, RoleWork, Tool};
use jig_domain_core::test_access;
use temper_engine_domain_forge_change::Status;
use temper_protocol_ways::gallery;

const ENTRY: &[u8] = b"standing-triage";
const CHANNEL: Token = Token::new(7);
const START_ROLE: u8 = 151;
const ACCEPT_PROPOSAL: u8 = 152;
const CALL: u64 = 91;
const HAND: &[u8] = b"change";
const MILESTONE: &[u8] = b"milestone";
const ROLE_BUDGET: u64 = 190_000; // The standing-role fixture in work/use_tools.rs funds a stock change.

fn triager() -> (World, engine::Assignment, u64) {
    triager_with_grant(None)
}

fn triager_with_grant(grant_override: Option<&[u8]>) -> (World, engine::Assignment, u64) {
    let mut world = gallery_world(ENTRY);
    let home = world.root.project_temper_revision(PROJECT).expect("gallery home read");
    assert!(!home.method, "the grant installs no ways.toml");
    let entry = gallery().iter().find(|entry| entry.name == ENTRY).expect("standing triage entry");
    let grant = entry.files.iter().find(|file| file.path == b"grant").expect("gallery grant");
    let words = [b"Triage the project's findings.\n\n".as_slice(), grant_override.unwrap_or(grant.text)].concat();
    let spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker(&mut world, CHANNEL, 0, spend, Box::new([]));
    let charter = test_access::core(world.root.test_engine()).charter_named(b"triager").expect("stock triager charter");
    let ask = world.standing(PROJECT, charter, ROLE_BUDGET, &words);
    let role = assigned_chat(&mut world, START_ROLE, ask);
    let tasks::Party::Person(person) = live_task(&world, role.task).requester else { panic!("the triager's person") };
    (world, role, person)
}

fn named_way(way: &[u8]) -> RoleWork {
    RoleWork { way: Some(way.into()), ..RoleWork::default() }
}

fn change_tool(way: &[u8]) -> Tool {
    Tool::Change {
        changes: Box::new([ChangeCall {
            work: named_way(way),
            ..ChangeCall::words(b"Improve the first example".as_slice().into(), Some(REPO.into()))
        }]),
    }
}

#[test]
fn the_triagers_granted_change_lands_by_hand_it_over() {
    let (mut world, role, person) = triager();
    let answer = world.scripted_call(&role, CALL, change_tool(HAND));
    let engine::CallAnswer::Delegated(made) = answer else { panic!("change: {answer:?}") };
    let [member] = made.as_ref() else { panic!("one change: {made:?}") };
    let change = member.task;
    assert_eq!(live_task(&world, change).requester, tasks::Party::Task(role.task));
    assert_eq!(test_access::core(world.root.test_engine()).work(change).expect("change recipes").name.as_ref(), HAND);

    let producer = producer_for(&mut world, change);
    let next = world.assigned.len();
    let before = world.merges;
    ways::produce(&mut world, change, &producer, &[(b"src/example.rs", b"An improved example.\n")], raw::Check::Passed);
    let floor = ways::floor_words(&world);
    let reviewer = ways::reviewer(&mut world, change, next, &floor);
    assert_eq!(world.merges, before, "the floor's review holds the merge");
    ways::approve(&mut world, &reviewer);
    ways::landed(&mut world, change);

    let row = change_row(&world, change);
    assert_eq!(row.ci.expect("CI asked").status, Status::Passed);
    assert_eq!(world.merges, before + 1);
    assert_taken(&world, change, person, &[change]);
    world.close();
}

#[test]
fn the_triagers_milestone_is_made_only_by_its_person() {
    let (mut world, role, person) = triager();
    let answer = world.scripted_call(
        &role,
        CALL,
        Tool::Goal {
            words: b"Ship the next release".as_slice().into(),
            work: named_way(MILESTONE),
            recipe: None,
            advisor: false,
            agree: false,
        },
    );
    let engine::CallAnswer::Proposed { proposal, holder } = answer else { panic!("milestone proposal: {answer:?}") };
    assert_eq!(holder, tasks::ProposalHolder::Person(person));
    let pending = live_task(&world, role.task).proposal.as_ref().expect("pending milestone proposal");
    assert_eq!(pending.number, proposal);
    let reason = concat!("Start `milestone` (stock at temper-engine ", env!("CARGO_PKG_VERSION"), ", revision 0) for ");
    assert!(pending.reason.starts_with(reason.as_bytes()), "{}", String::from_utf8_lossy(&pending.reason));
    let tasks::ProposalAction::Batch(batch) = &pending.action else { panic!("milestone batch") };
    let [member] = batch.as_ref() else { panic!("one proposed gathering") };
    let milestone = member.number;
    let recipes = member.recipes.clone().expect("proposed milestone recipes");
    assert!(
        test_access::core(world.root.test_engine()).tasks.task(milestone).is_none(),
        "only proposed until acceptance"
    );

    let accepted = milestones::ask(
        &mut world,
        ACCEPT_PROPOSAL,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Task(role.task),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: None,
            },
        ),
    );
    let people::Outcome::Created { first, last, .. } = accepted else { panic!("acceptance: {accepted:?}") };
    assert_eq!((first, last), (milestone, milestone));
    let row = live_task(&world, milestone);
    assert_eq!(row.requester, tasks::Party::Person(person));
    assert_eq!(
        row.executor(),
        tasks::Executor::Procedure { connector: jig_domain_core::RECURRING, code: jig_domain_core::GATHERING }
    );
    assert_eq!((row.work, row.recipe.as_deref()), (milestone, Some(MILESTONE)));
    assert_eq!(recipes.name.as_ref(), MILESTONE);
    assert_eq!(recipes.named(MILESTONE).expect("milestone recipe").gathers.as_deref(), Some(b"goal".as_slice()));
    assert_eq!(test_access::core(world.root.test_engine()).work(milestone), Some(recipes.as_ref()));
    world.close();
}

#[test]
fn the_triagers_refusal_names_its_granted_change_way() {
    let (mut world, role, _) = triager();
    let row = live_task(&world, role.task);
    let delegates = row.delegates.clone();
    let body = engine::Call { completion: row.turn() + 1, position: 1, tool: change_tool(b"careful-newcomer") };
    let before = world.call_errors.len();
    let event = world.protocol.call(CHANNEL, role.task, role.attempt, CALL, body);
    world.send(event);
    world.until(Until::Ready);

    let refusal = &world.call_errors.get(before).expect("ungranted change refused").text;
    let expected = b"way `careful-newcomer` is not in the grant; granted ways: change, milestone;";
    assert!(refusal.starts_with(expected), "{}", String::from_utf8_lossy(refusal));
    assert_eq!(live_task(&world, role.task).delegates, delegates, "the refusal made no task");
    world.close();
}

#[test]
fn a_stock_triager_starts_its_granted_ways_and_its_first_as_default() {
    let (mut world, role, _) = triager_with_grant(Some(b"Ways: goal, change\n"));
    for (number, way, expected) in [
        (91, Some(b"goal".as_slice()), b"goal".as_slice()),
        (92, Some(b"change".as_slice()), b"change".as_slice()),
        (93, None, b"goal".as_slice()),
    ] {
        let call = ChangeCall {
            work: RoleWork { way: way.map(Box::from), ..RoleWork::default() },
            ..ChangeCall::words(b"Improve the first example".as_slice().into(), None)
        };
        let answer = world.scripted_call(
            &role,
            number,
            Tool::Start { batch: Box::new([engine::StartCall { call, advisor: None, agree: None }]) },
        );
        let engine::CallAnswer::Delegated(made) = answer else { panic!("start: {answer:?}") };
        let [member] = made.as_ref() else { panic!("one start: {made:?}") };
        let row = live_task(&world, member.task);
        assert_eq!(row.requester, tasks::Party::Task(role.task));
        assert_eq!(row.work, member.task);
        assert_eq!(test_access::core(world.root.test_engine()).work(member.task).unwrap().name.as_ref(), expected);
        if expected == b"goal" {
            assert!(matches!(row.executor(), tasks::Executor::Agent { .. }));
        } else {
            assert!(matches!(row.executor(), tasks::Executor::Procedure { .. }));
        }
    }
    world.oracle_settle();
}
