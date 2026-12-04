//! Stored landing rules with old set numbers cover the whole branch (change/gates.md, 2).
use skein_lib::Wall;
use temper_engine_domain_forge::{self as top, settings};
use temper_engine_domain_forge_change as change;
use temper_engine_forge_world::{
    World,
    changes::{change_row, change_step, change_step_with_release},
    translate,
};
use temper_protocol_reaches::{Classes, PathSet};

fn classes(pattern: &[u8]) -> settings::Asked {
    settings::Asked {
        kind: 8,
        scope: 5,
        number: 1,
        edit: settings::Edit::Set(settings::SizedValue {
            size: 128,
            value: settings::Value::Classes(Classes {
                items: Box::new([]),
                sets: Box::new([PathSet {
                    number: 1,
                    name: b"protocol".as_slice().into(),
                    patterns: Box::new([pattern.into()]),
                }]),
            }),
        }),
    }
}

fn fixture(path: &[u8]) -> World {
    let mut world = World::new(17);
    world.adopt();
    world.keep_settings(
        1,
        &[
            classes(b"src/protocol.*"),
            settings::Asked {
                kind: 2,
                scope: 5,
                number: 1,
                edit: settings::Edit::Set(settings::SizedValue {
                    size: 128,
                    value: settings::Value::Rule(settings::LandingRule {
                        sets: Box::new([1]),
                        pattern: top::GatePattern {
                            segments: Box::new([b"branch".as_slice().into()]),
                            last: top::GateLast::Exact(b"main".as_slice().into()),
                        },
                        enforce: true,
                        ci: true,
                        up_to_date: true,
                        gates: Box::new([settings::RuleGate {
                            number: 9,
                            blocking: true,
                            freshness: top::JudgeFreshness::Exact,
                        }]),
                        approvals: Box::new([]),
                    }),
                }),
            },
        ],
    );
    world.produce_file(b"temper/51", path, b"change");
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Passed);
    let head = translate::commit(world.branch(b"temper/51"));
    let mut row = change_row();
    row.pull = Some(world.open_pull(b"temper/51", b"main"));
    row.change.last_head = Some(head);
    row.change.state = change::State::Queued { head, ready_since: Wall::EPOCH };
    world.event(top::Event::Change { row });
    world
}

fn asks_gate(world: &mut World, entry: u64) {
    let head = translate::commit(world.branch(b"temper/51"));
    assert_eq!(
        change_step(world, entry, change::Status::Passed, Box::new([])),
        change::Decision::Delegate(change::Delegate::Gate { number: 9, head })
    );
    assert_eq!(world.writes(), 0, "no merge while its blocking gate is short");
}

#[test]
fn a_stored_set_gate_waits_for_every_change_of_the_branch() {
    let mut protocol = fixture(b"src/protocol.c");
    asks_gate(&mut protocol, 1);
    let mut docs = fixture(b"docs/a.md");
    asks_gate(&mut docs, 1);
}

#[test]
fn a_new_head_also_asks_the_stored_rules_gate() {
    let mut world = fixture(b"docs/a.md");
    asks_gate(&mut world, 1);
    world.push_file(b"temper/51", b"src/protocol.h", b"new interface");
    world.status(b"temper/51", skein_fake_forge_domain::api::Check::Passed);
    assert_eq!(
        change_step(&mut world, 2, change::Status::Passed, Box::new([])),
        change::Decision::Hold(change::Cause::BranchMoved)
    );
    let head = translate::commit(world.branch(b"temper/51"));
    assert_eq!(
        change_step_with_release(&mut world, 3, change::Status::Passed, Box::new([]), true),
        change::Decision::Delegate(change::Delegate::Gate { number: 9, head })
    );
    assert_eq!(world.writes(), 0);
}

#[test]
fn the_stored_rule_holds_before_an_update() {
    let mut world = fixture(b"docs/a.md");
    world.push_file(b"main", b"src/protocol.c", b"base interface");
    world.status(b"main", skein_fake_forge_domain::api::Check::Passed);
    asks_gate(&mut world, 1);
}

#[test]
fn a_stored_rule_needs_no_comparison_to_cover_a_change() {
    let mut world = fixture(b"docs/a.md");
    world.reject_comparisons();
    asks_gate(&mut world, 1);
}

#[test]
fn changing_legacy_classes_does_not_wake_a_change() {
    let mut world = fixture(b"docs/a.md");
    asks_gate(&mut world, 1);
    world.take_seen();
    world.keep_settings(2, &[classes(b"docs/**")]);
    assert!(!world.seen().iter().any(|request| matches!(request, top::Request::WakeProcedure { task: 51 })));
}
