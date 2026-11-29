//! Protocol routing of the engine's host deliveries (jig/docs/design/domain/engine/contracts.md, 4).

use crate::{Delivery, Domain, Request, messages};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::engine::{
    In,
    host::{Channel, Down, Ending},
};
use jig_domain_host as host;
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use skein_lib::{Queue, ReplyTo, Token, Wall};

pub use jig_domain_core::engine::host::In as Event;

/// Route a host delivery without holding any link state at the root.
pub(super) fn delivery(Channel(channel): Channel, down: Down, writes: bool) -> Delivery {
    match down {
        Down::Link(down) => Delivery::Link { channel, down },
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
        Down::Relayed { run, attempt, call: name, answer } => match answer {
            Some(call) => Delivery::CallAnswer { channel, task: run.raw(), attempt: attempt.raw(), name, call, writes },
            None => Delivery::CallBusy { channel, task: run.raw(), attempt: attempt.raw(), name },
        },
        Down::TurnBusy { run, attempt, turn } => Delivery::Core(core::Held::TurnBusy { channel, run, attempt, turn }),
        Down::PartBusy { run, attempt, part } => Delivery::Core(core::Held::PartBusy { channel, run, attempt, part }),
        Down::Refuse { hello } => Delivery::Core(core::Held::Refuse { channel, hello }),
        Down::Answer { .. } => unreachable!("the root reads an answer in its decision"),
        Down::Dropped { .. } => unreachable!("this root does not keep answer parts"),
    }
}

/// Refuse the private marker on every ordinary link entrance, including `In::Host`.
pub(super) fn forged_ending(input: &In) -> Option<Channel> {
    if let In::Host(channel, Event::Up(host::LinkUp::Answer { answer, .. })) = input
        && let host::Ending::Ended { work, .. } = &answer.ending
        && messages::scripted(work)
    {
        return Some(*channel);
    }
    None
}

pub(super) fn answer(
    domain: &mut Domain,
    channel: Channel,
    payload: Token,
    ending: Ending,
    end: Option<tasks::End>,
    work: &mut Queue<Work>,
) {
    let end = if let Some(end) = end {
        end
    } else if let Ending::Run(ending) = ending
        && let host::Ending::Ended { outcome, work: result } = *ending
    {
        if messages::scripted(&result) {
            messages::read_ending(&outcome)
        } else {
            domain.now.push(Request::ReadResult { channel: channel.0, payload, outcome });
            return;
        }
    } else {
        unreachable!("only a finished run needs a protocol reading");
    };
    work.push(Work::Engine(In::Host(channel, Event::Answer { payload, end, saved: None, invalid_saved: false })));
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
    Core(core::Event),
    Engine(In),
    EngineOutputs(Queue<core::engine::Out>),
    ResumeFleet,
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
