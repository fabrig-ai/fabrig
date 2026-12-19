//! An owner's change of the deployment's settings: its refusals, its history bound, its moves and its policy copy.
use super::project_policy::{OWNER, PROJECT, SIGN_IN, ask, fixture, outcome, project_core_with_limits, send};
use crate::engine::Request;
use crate::settings as s;
use crate::tests::*;

fn change_against(core: &mut Core, limits: &Limits, against: u32, key: u8, items: Box<[s::Item]>) -> Box<[Output]> {
    send(core, limits, {
        let change = Box::new(s::Change { against, items, running: s::Running::Stays });
        CoreEvent::Act {
            act: Box::new(ops::Act::one(
                ops::Actor::Party { reply: ReplyTo::new(Token::new(91)), sign_in: SIGN_IN, key: [key; 16] },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [key; 32],
                    projects: crate::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(Carrying::Settings(change)),
            models: Box::new([]),
        }
    })
}

fn charter_item(core: &Core, instructions: &[u8]) -> s::Item {
    let mut charter = core.settings.current().charter(1).unwrap().clone();
    charter.policy.instructions = instructions.into();
    s::Item { setting: s::Setting::Charter(1), edit: s::Edit::Set(s::Value::Charter(Box::new(charter))) }
}

fn unconfigured_charter_item(core: &Core) -> s::Item {
    let mut charter = core.settings.current().charter(1).unwrap().clone();
    charter.number = 33;
    charter.policy.instructions = b"x".as_slice().into();
    charter.policy.model.name = b"not-configured".as_slice().into();
    s::Item { setting: s::Setting::Charter(33), edit: s::Edit::Set(s::Value::Charter(Box::new(charter))) }
}

/// The settings records a decision writes.
fn settings_saves(output: &[Output]) -> u32 {
    let mut saves = 0_u32;
    for request in output {
        if let Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Settings(_))))) = request {
            saves = saves.checked_add(1).unwrap();
        }
    }
    saves
}

fn reference(at: u32) -> people::Outcome {
    people::Outcome::refused(people::Refusal::NotWellFormed {
        at,
        why: people::Malformed::Settings { setting: s::Setting::Charter(33), fault: s::Fault::Reference, detail: None },
    })
}

fn moved(newest: u32, moved: u32, stayed: u32) -> people::Outcome {
    people::Outcome::MovedToNewest { newest, moved, stayed }
}

#[test]
fn an_owners_change_is_refused_for_its_base_its_items_and_their_references_and_changes_nothing() {
    let mut room = limits();
    room.tasks.charters = 2;
    let (mut core, limits) = project_core_with_limits(OWNER, &[OWNER], &room);
    let first = charter_item(&core, b"Changed by review");
    let before = core.settings.current().charter(1).cloned();
    let rows: [(&str, u32, Box<[s::Item]>, people::Outcome); 4] = [
        (
            "a change against an older revision is stale",
            0,
            Box::new([first.clone()]),
            people::Outcome::refused(people::Refusal::Stale { newest: 1 }),
        ),
        (
            "a change without items states nothing",
            1,
            Box::default(),
            people::Outcome::refused(people::Refusal::NotWellFormed {
                at: 0,
                why: people::Malformed::SettingsUnchanged,
            }),
        ),
        (
            "a charter naming an unconfigured model is a reference fault",
            1,
            Box::new([unconfigured_charter_item(&core)]),
            reference(0),
        ),
        (
            "the fault names the item that carries it",
            1,
            Box::new([first.clone(), unconfigured_charter_item(&core)]),
            reference(1),
        ),
    ];
    let mut key = 0_u8;
    for (row, against, items, expected) in rows {
        key += 1;
        let output = change_against(&mut core, &limits, against, key, items);
        assert_eq!(outcome(&output), expected, "{row}");
        assert_eq!(core.settings.current().newest(), 1, "{row}");
        assert_eq!(settings_saves(&output), 0, "{row}: no settings record is written");
        assert_eq!(core.settings.current().charter(1).cloned(), before, "{row}: the charter is unchanged");
    }
}

fn move_to_newest(core: &mut Core, limits: &Limits, key: u8, revision: u32) -> people::Outcome {
    outcome(&ask(
        core,
        limits,
        SIGN_IN,
        key,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            ops::Op::MoveToNewest { revision },
        ),
    ))
}

#[test]
fn a_history_bound_keeps_that_many_predecessors_beside_the_newest() {
    let mut bound = limits();
    bound.settings.history = 2;
    let (mut core, limits) = project_core_with_limits(OWNER, &[OWNER], &bound);
    for step in 1_u32..=4 {
        let item = charter_item(&core, &[b'r', u8::try_from(step).unwrap()]);
        let output = change_against(&mut core, &limits, step, u8::try_from(step).unwrap(), Box::new([item]));
        assert_eq!(outcome(&output), people::Outcome::SettingsChanged { revision: step + 1 });
        let mut erased = [0_u32; 4];
        let mut count = 0_usize;
        for request in &output {
            if let Output::Port(Request::Write(Write::Erase(Key::Core(CoreKey::Settings(s::Key::History(number)))))) =
                request
            {
                erased[count] = *number;
                count += 1;
            }
        }
        // The first two changes keep every older revision; each later one forgets the oldest it held.
        let expected: &[u32] = if step <= 2 { &[] } else { &[step - 2] };
        assert_eq!(&erased[..count], expected, "after change {step}");
    }
    assert_eq!(core.settings.current().newest(), 5);
    assert_eq!(crate::reads::settings::oldest(&core, &limits), 3);
}

#[test]
fn moving_to_the_newest_names_what_moved_and_refuses_an_unknown_revision() {
    let (mut core, limits) = fixture();
    let rows = [
        ("the newest moves nothing", 51, 1, moved(1, 0, 0)),
        ("again under another key", 52, 1, moved(1, 0, 0)),
        ("a revision past the newest is unknown", 53, 7, people::Outcome::refused(people::Refusal::Unknown)),
    ];
    for (row, key, revision, expected) in rows {
        assert_eq!(move_to_newest(&mut core, &limits, key, revision), expected, "{row}");
        assert_eq!(core.settings.current().newest(), 1, "{row}");
    }
}

#[test]
fn a_changed_future_policy_is_copied_only_by_projects_made_after_it() {
    let mut room = limits();
    room.people.projects = 3;
    room.authority.projects = 2;
    let (mut core, limits) = project_core_with_limits(OWNER, &[OWNER], &room);
    // The seeded project is project one: the next make takes number two.
    core.counters.deployment.projects = 1;
    let old = core.settings.current().policy(1).unwrap().clone();
    let mut next = old.clone();
    next.policy.period_spend -= 1;
    for role in &mut next.policy.roles {
        role.period_spend = role.period_spend.min(next.policy.period_spend);
    }
    let item = s::Item { setting: s::Setting::Policy(1), edit: s::Edit::Set(s::Value::Policy(Box::new(next.clone()))) };
    assert_eq!(
        outcome(&change_against(&mut core, &limits, 1, 41, Box::new([item]))),
        people::Outcome::SettingsChanged { revision: 2 }
    );
    let made = ask(
        &mut core,
        &limits,
        SIGN_IN,
        42,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Deployment,
            ops::Op::MakeProject { name: "After".into(), policy: 1, maker: None },
        ),
    );
    assert_eq!(outcome(&made), people::Outcome::ProjectMade { project: 2 });
    assert_eq!(core.authority.policy(PROJECT).unwrap().period_spend, old.policy.period_spend);
    assert_eq!(core.authority.policy(2).unwrap().period_spend, next.policy.period_spend);
    assert_ne!(old.policy.period_spend, next.policy.period_spend);
}
