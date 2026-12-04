//! Protocol routing of the engine's host deliveries (jig/docs/design/domain/engine/vocabulary.md, 2.7).

use crate::Delivery;
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::engine::host::{Channel, Down};
use jig_domain_host as host;
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use skein_lib::{Queue, ReplyTo, Token, Wall};

pub use jig_domain_core::engine::host::In as Event;

/// Route a host delivery without holding any link state at the root.
pub(super) fn delivery(Channel(channel): Channel, down: Down, writes: bool) -> Delivery {
    match down {
        Down::Link(down, _) => Delivery::Link { channel, down },
        Down::Assign(assignment) => Delivery::Assigned { channel, assignment: *assignment },
        Down::AssignJob(job) => {
            let core::engine::host::Job {
                task,
                attempt,
                workstream,
                kind,
                spec,
                deadline,
                grants,
                workspace,
                result: _,
            } = *job;
            let job = host::JobAssignment {
                run: Token::new(task),
                attempt: Token::new(attempt),
                kind,
                spec,
                deadline,
                grants,
                workspace: if workspace.is_some() {
                    Some(host::Workspace { workstream, items: Token::new(task) })
                } else {
                    None
                },
            };
            Delivery::AssignedJob { channel, job, items: workspace }
        }
        Down::Message { run, attempt, word } => {
            Delivery::Message { channel, task: run.raw(), attempt: attempt.raw(), word }
        }
        Down::Relayed { run, attempt, call: name, answer, .. } => match answer {
            Some(call) => Delivery::CallAnswer { channel, task: run.raw(), attempt: attempt.raw(), name, call, writes },
            None => Delivery::CallBusy { channel, task: run.raw(), attempt: attempt.raw(), name },
        },
        notice @ (Down::ModelGiven(_)
        | Down::TurnBusy { .. }
        | Down::PartBusy { .. }
        | Down::OutputBusy { .. }
        | Down::Refuse { .. }) => Delivery::Host { channel: Channel(channel), down: notice },
    }
}

pub(super) enum Work {
    WatchApplication {
        watcher: Token,
        sign_in: u64,
        scope: jig_domain_people::ApplicationScope,
        number: u16,
        subject: connector::ClientSubject,
        window: core::documents::Window,
    },
    ReadApplication {
        reply: ReplyTo,
        sign_in: u64,
        scope: jig_domain_people::ApplicationScope,
        number: u16,
        subject: connector::ClientSubject,
        window: core::documents::Window,
    },
    Application {
        reply_to: ReplyTo,
        sign_in: u64,
        key: [u8; 16],
        scope: jig_domain_people::ApplicationScope,
        number: u16,
        digest: [u8; 32],
        value: connector::ApplicationRequest,
        carried: Option<core::Carried>,
    },
    ProjectionEffect {
        goal: u64,
        number: u16,
        effect: connector::Effect,
    },
    ConnectorFire {
        number: u16,
    },
    ConnectorResume {
        number: u16,
    },
    Timer(core::Timer),
    CoreForTest(crate::test_support::CoreEvent),
    Engine(core::Event),
    EngineOutputs(Queue<core::Request>),
    Finish,
    Connector {
        number: u16,
        event: connector::Event,
    },
    TopicCall {
        to: ReplyTo,
        key: core::CallKey,
        number: u16,
        topic: u16,
    },
    EffectCall {
        to: ReplyTo,
        key: core::CallKey,
        number: u16,
        effect: connector::Effect,
        deadline: Wall,
        proposal: Option<Box<[u8]>>,
    },
    Answer {
        channel: Token,
        task: u64,
        attempt: u64,
        cumulative: u64,
        end: tasks::End,
        read: Option<u64>,
        refused: Box<[u64]>,
    },
}
