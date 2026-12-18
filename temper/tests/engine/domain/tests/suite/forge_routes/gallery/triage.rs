//! The gallery's standing triager starts changes and proposes milestones (temper/docs/design/protocol/way-gallery.md, 5).
use super::{PROJECT, REPO, gallery_world};
use crate::forge_routes::{Token, Until, World, assigned_chat, engine, goal_closes, live_task, tasks};
use engine::{ChangeCall, RoleWork, Tool};
use jig_domain_core::test_access;
use temper_protocol_ways::gallery;

const ENTRY: &[u8] = b"standing-triage";
const CHANNEL: Token = Token::new(7);
const START_ROLE: u8 = 151;
const CALL: u64 = 91;
const ROLE_BUDGET: u64 = 190_000; // The standing-role fixture in work/use_tools.rs funds a stock change.

fn triager() -> (World, engine::Assignment, u64) {
    triager_with_grant(None)
}

fn triager_with_grant(grant_override: Option<&[u8]>) -> (World, engine::Assignment, u64) {
    let mut world = gallery_world(ENTRY);
    let home = world.root.project_temper_revision(PROJECT).expect("gallery home read");
    assert!(home.files.iter().all(|file| file.path.as_ref() != super::WAYS), "the grant installs no ways.toml");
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
