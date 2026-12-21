//! Claims take the effective setting in decision order.
use super::{ASK_TEMPLATE, CHANNEL, PROJECT, World, config, worker_hello};
use jig_domain_host::LinkDown;
use jig_domain_people as people;
use jig_protocol_engine_workers::Event as WireEvent;
use skein_lib::{Duration, List, Reader, ReplyTo, Time, Token};
use temper_engine_domain::{self as engine, Delivery, Event, StoreInput};
use temper_engine_domain_forge::{
    settings::{Kind, Value},
    workspace::{FilesItem, HandBounds},
};
use temper_engine_domain_world::{direct::answer_token, kinds, store::Fault};
use temper_engine_service_vocabulary::{assignment, forges::Forges, values::Values};
use temper_protocol_worker_wire::v1::{self, Record};

fn edit(world: &mut World, against: u32, key: u8, projects: &[u32]) {
    let item = kinds::item(Kind::RunConfinement.number(), 0, 1, &Value::RunConfinement(projects.into()));
    world.driver.send(kinds::change(world.owner, against, key, Box::new([item])));
}

fn begin_chat(world: &mut World, key: u8) {
    world.send_chat(ASK_TEMPLATE, world.owner, key, b"Explain how our work runs");
}

/// Stop after assembly but before sending the assignment to the worker.
fn queued_claim(world: &mut World, commit_prerequisites: bool) -> u64 {
    for _ in 0..32 {
        if let [task] = world.driver.root.pending_assignments().as_slice() {
            assert!(!world.driver.delivered.iter().any(|out| assigned(out, *task)));
            return *task;
        }
        match engine::due(&world.driver.root, &world.driver.env) {
            Some(engine::Due::Fire) => world.driver.fire_at(Duration::from_nanos(world.driver.env.now.as_nanos())),
            None if commit_prerequisites
                && world.driver.events.is_empty()
                && !world.driver.store.pending.is_empty() =>
            {
                let number = world.driver.apply_commit();
                world.driver.send(Event::Store(StoreInput::Committed { number, fill: 0 }));
            }
            Some(engine::Due::Resume) | None => {}
        }
        world.driver.advance(false);
    }
    panic!(
        "claim did not reach assembly; {} pending commits, deadline {:?}",
        world.driver.store.pending.len(),
        world.driver.root.next_deadline(&world.driver.env)
    );
}

/// Leave the final brief load's reply in flight. Its read was already issued,
/// so it can finish preparation without waiting for any subsequent edit.
fn before_final_brief_reply(world: &mut World) {
    use jig_domain_notes::{Range, Scope};
    for _ in 0..32 {
        if let Some((load, Range::Lines { scope: Scope::Deployment, .. })) = world.driver.note_loads.last()
            && world.driver.events.iter().any(|event| answer_token(event) == Some(*load))
        {
            assert!(world.driver.root.pending_assignments().is_empty());
            assert!(world.driver.store.pending.is_empty());
            return;
        }
        world.driver.advance(true);
    }
    panic!("the prompt's deployment notes load did not reach the store");
}

fn assigned(out: &Delivery, task: u64) -> bool {
    matches!(out, Delivery::Assigned { assignment, .. } if assignment.task == task)
}

fn encoded_items(mut run: engine::Assignment) -> Option<v1::Items> {
    run.identity = jig_protocol_charter::run_identity(&[0; 16], run.task, run.conversation);
    let endpoints =
        smith_protocol_translate::Endpoints::new(List::from_boxed(Box::new([smith_protocol_translate::Endpoint {
            number: run.run.policy.model.endpoint,
            dialect: run.run.policy.model.dialect,
            name: b"scripted".as_slice().into(),
        }])));
    let limits = engine::AssignmentLimits {
        charter_bytes: assignment::WORKER_CHARTER_BYTES,
        message_bytes: usize::MAX,
        reply_bytes: 4096,
        forge_rows: temper_engine_smith::ForgeReadBounds::STOCK.rows,
        forge_answer_bytes: temper_engine_smith::ForgeReadBounds::STOCK.answer_bytes,
    };
    let encoding = assignment::Encoding {
        context_routes: assignment::ContextRoutes::configured(&[]),
        limits: v1::CEILINGS,
        endpoints,
    };
    let workstream = run.workstream;
    let wire =
        assignment::down(run, &Forges::with_capacity(0), &encoding, limits, &Values::new(0, 0), CHANNEL, Time::ZERO)
            .expect("assignment encodes");
    let WireEvent::Down { down: LinkDown::Assign { assignment }, parts, .. } = wire else { panic!("assign") };
    match (assignment.assignment.workspace, parts.as_ref()) {
        (None, []) => None,
        (Some(workspace), [part]) => {
            assert_eq!(workspace.workstream, workstream);
            assert_eq!(workspace.items, part.token);
            let mut reader = Reader::new(&part.bytes);
            let items = v1::Items::decode(&encoding.limits, &mut reader).expect("worker items");
            assert!(reader.is_empty());
            Some(items)
        }
        other => panic!("expected one matched workspace part or none: {other:?}"),
    }
}

fn check_mode_only(run: engine::Assignment, confined: bool) {
    assert_eq!(run.confined, confined);
    let items = encoded_items(run);
    if confined {
        let items = items.expect("mode-only items");
        assert!(items.confined);
        assert!(items.repositories.is_empty() && items.documents.is_none() && items.files.is_none());
        assert!(items.rerun.is_none() && !items.read_goals && !items.offer_answers && !items.check_offer_way);
    } else {
        assert!(items.is_none());
    }
}

#[test]
fn run_confinement_stays_with_each_queued_claim_through_later_settings_edits() {
    let mut world = World::stock();
    let start = world.head().number;
    begin_chat(&mut world, 20);
    let before = queued_claim(&mut world, true);
    edit(&mut world, start, 21, &[PROJECT]);
    assert_eq!(world.driver.root.forge().run_confinement(), &[PROJECT]);
    assert_eq!(world.driver.root.pending_assignments().as_slice(), &[before]);
    world.driver.settle();
    let first = world.driver.last_assignment();
    assert_eq!(first.task, before);
    let enabled = world.head().number;
    assert_eq!(enabled, start + 1);
    check_mode_only(first, false);

    edit(&mut world, start, 22, &[]);
    world.driver.settle();
    assert!(matches!(world.reply(22), people::Reply::Outcome(people::Outcome::Refused(people::Refused {
        why: people::Why::Refusal(people::Refusal::Stale { newest }), ..
    })) if *newest == enabled));
    begin_chat(&mut world, 23);
    let during = queued_claim(&mut world, true);
    edit(&mut world, enabled, 24, &[]);
    assert_eq!(world.driver.root.forge().run_confinement(), [0_u32; 0]);
    assert_eq!(world.driver.root.pending_assignments().as_slice(), &[during]);
    world.driver.settle();
    assert_eq!(world.head().number, enabled + 1);
    let mut second = world.driver.last_assignment();
    assert_eq!(second.task, during);
    check_mode_only(second.clone(), true);

    // Attach fixture workspace content to the same claim for the nonempty encoding.
    second.workspace.files = Some(Box::new(FilesItem {
        received: b"received".as_slice().into(),
        to_hand: b"to-hand".as_slice().into(),
        waiting: Box::new([]),
        hand: HandBounds { file_bytes: 1024, files: 1, bytes: 1024 },
    }));
    let items = encoded_items(second).expect("workspace items");
    assert!(items.confined);
    assert_eq!(items.files.expect("file items").received.as_ref(), b"received");

    let third = world.chat(ASK_TEMPLATE, world.owner, 25);
    assert_ne!(third.task, during);
    check_mode_only(third, false);
}

#[test]
fn run_confinement_failed_edit_releases_neither_reply_nor_dependent_claim() {
    let mut world = World::stock();
    let start = world.head().number;
    edit(&mut world, start, 20, &[PROJECT]);
    world.driver.settle();
    let durable = world.head().number;
    assert_eq!(durable, start + 1);
    begin_chat(&mut world, 22);
    before_final_brief_reply(&mut world);
    let commit = world.driver.store.applied + 1;
    world.driver.store.fault(Fault::Fail { commit });
    edit(&mut world, durable, 21, &[]);
    assert_eq!(world.driver.root.forge().run_confinement(), [0_u32; 0], "the accepted edit is visible to claims");
    let task = queued_claim(&mut world, false);
    assert!(matches!(world.driver.store.pending.back(), Some((number, _)) if *number > commit));
    let no_release = |world: &World| {
        assert!(!world.driver.delivered.iter().any(|out| assigned(out, task)
            || matches!(out,
            Delivery::WebReply { to, .. } if *to == ReplyTo::new(Token::new(21)))));
    };
    no_release(&world);
    assert_eq!(world.driver.store.tick(false), Err(commit));
    world.driver.send(Event::Store(StoreInput::Uncommitted { number: commit }));
    for _ in 0..4 {
        world.driver.advance(false);
    }
    no_release(&world);
    assert!(world.driver.stopped);
    assert_eq!(world.head().number, durable);

    world.driver.reopen(config());
    world.driver.settle();
    assert_eq!(world.driver.root.forge().run_confinement(), &[PROJECT]);
    let row = world.driver.task(task).expect("the task was durable before the edit");
    assert_eq!(super::tasks::run_attempt(&row.phase), None, "the dependent claim never became durable");
    world.driver.sign_in();
    world.driver.send(worker_hello());
    world.driver.settle();
    world.owner = world.driver.session();
    let after = world.chat(ASK_TEMPLATE, world.owner, 23);
    check_mode_only(after, true);
}
