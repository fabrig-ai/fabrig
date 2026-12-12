//! The part of temper's versioned tool vocabulary that translates directly to
//! jig's operations and reads (jig/docs/design/domain/engine/decoding.md, 3).
use alloc::boxed::Box;
use jig_domain_contract::ops::{Op, Proposed, party::Proposer};
use jig_domain_core::tasks::{MessageKind, ProposalAction};
use jig_domain_core::{
    engine::host,
    reads::{Read, Standing},
};
use temper_engine_domain::{Call, CallInput, MessageForm, ProposedAction, Tool};

pub(super) fn call(body: Call, task_room: u32) -> CallInput {
    let Call { completion, position, tool } = body;
    if completion == 0 {
        // The staged fence refuses an invalid proof before taking up any tool.
        return staged(completion, position, tool);
    }
    let op = match tool {
        Tool::ReadTask { task, field, from } => {
            return read(completion, position, Read::RelatedTaskText { task, field, from, room: task_room }, 0);
        }
        Tool::ReadModels { from } => {
            return read(completion, position, Read::Models { from, room: task_room }, 0);
        }
        Tool::Settings { read: settings, from } => return read(completion, position, settings.into_read(), from),
        Tool::Recall { by, page } => return read(completion, position, Read::Recall { by, page }, 0),
        Tool::Message { target, form: MessageForm::Question, words } => {
            Op::Message { task: target, kind: MessageKind::Question, words }
        }
        Tool::DeferHolding { subject, until, words } => Op::DeferHolding { subject, until, words },
        Tool::Message { target, form: MessageForm::Defer { question, until }, words } => {
            Op::Defer { task: target, question, until, words }
        }
        Tool::Introduce { left, right } => Op::Introduce { left, right },
        Tool::MarkRead { messages } => Op::MarkRead { messages },
        Tool::Cancel { target, reason } => Op::Cancel { task: target, reason, grace: None },
        Tool::Release { target, revision, again } => Op::Release { task: target, revision, again },
        Tool::Measure { target, revision } => Op::Measure { task: target, revision },
        Tool::Decide { proposer, proposal, decision } => {
            Op::DecideProposal { proposer: Proposer::Task(proposer), proposal, decision, running: None }
        }
        Tool::DecideEscalation { task, revision, decision } => Op::DecideEscalation { task, revision, decision },
        Tool::Withdraw { proposal } => Op::Withdraw { proposal },
        Tool::Propose { action, reason, as_holder } => {
            let action = match action {
                action @ (ProposedAction::Effect { .. } | ProposedAction::Batch(_)) => {
                    return staged(completion, position, Tool::Propose { action, reason, as_holder });
                }
                ProposedAction::Amend { task, revision, amendment } => {
                    ProposalAction::Amend { task, revision, amendment }
                }
                ProposedAction::Widen { task, authority } => ProposalAction::Widen { task, authority },
                ProposedAction::Release { task, hold, revision } => {
                    ProposalAction::ReleasePlaced { task, hold, revision }
                }
            };
            Op::Propose { proposed: Proposed::Task(action), reason, as_holder }
        }
        Tool::Subscribe { kind } => Op::Subscribe { kind },
        Tool::Unsubscribe { subscription } => Op::Unsubscribe { subscription },
        Tool::Note { entry, headline, recalled, records } => Op::Note { entry, headline, recalled, records },
        Tool::NoteLines { entry, headline, recalled, range, records } => {
            Op::NoteLines { entry, headline, recalled, range, records }
        }
        tool @ (Tool::Amend { .. }
        | Tool::Start { .. }
        | Tool::Change { .. }
        | Tool::Decided(_)
        | Tool::Delegate { .. }
        | Tool::Document { .. }
        | Tool::EffectForge { .. }
        | Tool::Finding(_)
        | Tool::Follow(_)
        | Tool::Goal { .. }
        | Tool::Message { form: MessageForm::Words | MessageForm::Answer { .. }, .. }
        | Tool::ProposeSettings { .. }
        | Tool::ProposeSettingsNote { .. }
        | Tool::ReadBranchFile { .. }
        | Tool::ReadNamedTests { .. }
        | Tool::ReadForge { .. }
        | Tool::ReadNamed { .. }
        | Tool::ReadWays { .. }
        | Tool::Red(_)
        | Tool::Rejected(_)
        | Tool::RejectedControl(_)
        | Tool::RejectedMessage(_)
        | Tool::RejectedNote(_)
        | Tool::RejectedProposal(_)
        | Tool::Remember { .. }
        | Tool::See { .. }
        | Tool::SubscribeForge { .. }
        | Tool::SubscribeNamedForge { .. }
        | Tool::Unavailable) => return staged(completion, position, tool),
    };
    CallInput::Jig { decoded: host::Decoded::Act { completion, position, op: Box::new(op), carrying: None }, from: 0 }
}

fn staged(completion: u32, position: u32, tool: Tool) -> CallInput {
    CallInput::Tool(Call { completion, position, tool })
}

fn read(completion: u32, position: u32, read: Read, from: u32) -> CallInput {
    CallInput::Jig { decoded: host::Decoded::Read { completion, position, standing: Standing::Itself, read }, from }
}
