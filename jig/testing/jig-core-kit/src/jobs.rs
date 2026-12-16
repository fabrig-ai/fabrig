//! Scripted procedure and job peers (jig/docs/design/domain/engine/executors.md, 5).
use crate::world::World;
use jig_domain_contract as jig;
use jig_domain_core as core;
use jig_domain_link::{Hello, Hosting, JobBound, JobEnding, JobKind, Phase, Work};
use jig_protocol_store as store;
use skein_lib::{Duration, Token};

// Register the output frames alongside the usual task history.
pub const OUTPUT_STORE: store::OwnerSets = store::OwnerSets {
    sets: &[store::OwnerSet {
        families: &[
            store::KeptFamily { retired: &[], types: &[], frames: None, ..store::STORE_FAMILIES[3] },
            store::KeptFamily { retired: &[], types: &[], ..store::STORE_FAMILIES[4] },
        ],
        jobs: &[],
        level: None,
        ..store::JIG_STORE_SET
    }],
};

#[must_use]
pub fn bound(kind: u32) -> JobBound {
    JobBound { kind: JobKind(kind), spec: 64, result: 32, deadline: Duration::from_secs(60) }
}

#[must_use]
pub fn finished() -> JobEnding {
    JobEnding::Finished { result: b"result".as_slice().into(), work: Work { left: None, saved: None } }
}

/// The replacement worker link lists the job that is still claimed.
pub fn hello_hosting_on(world: &mut World, channel: Token, task: u64, attempt: u64) {
    use core::engine::host::{Channel, In};
    world.send(jig_test_domain::Event::Engine(core::Event::Host(
        Channel(channel),
        In::Hello {
            worker: 1,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::new([bound(7)]),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: Duration::from_millis(100),
                slots: 1,
                workstreams: Box::new([]),
                hosting: Box::new([Hosting {
                    run: Token::new(task),
                    attempt: Token::new(attempt),
                    phase: Phase::Active,
                }]),
            },
        },
    )));
}

/// The connector delegates a child and waits for its result.
#[must_use]
pub fn delegate_step(world: &World, task: u64, child: core::Delegate) -> core::Event {
    let (step, connector, code, context) = world.procedure_inputs.last().expect("procedure input");
    assert_eq!(context.task, task);
    core::Event::Connector(
        jig::Connector(*connector),
        jig::Up::Procedures(jig::procedures::Up::Step {
            task,
            step: *step,
            code: u32::from(*code),
            decision: core::ProcedureStep {
                card: None,
                ops: Box::new([jig::ops::Op::Create { batch: jig::ops::Batch::Tasks(Box::new([child])) }]),
                ..core::ProcedureStep::new(core::StepEnd::Wait)
            },
        }),
    )
}
