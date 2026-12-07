//! One interrupt/result/input-close sequence (protocol/programs-claude-code.md 1.7).
//! Keeps the process-local interrupt sequence, its outstanding response and
//! whether a result is owed; knows no run budget. Keeping stops write control
//! requests, cancel/close signal, and the existing grace escalates both.

use super::Complete;
use super::{Backend, Below, State, tail, turns};
use crate::mcp;
use skein_io::{self as io, kernel};
use skein_lib::{Env, List, Queue};
use smith_domain::llm;
use smith_protocol_llm as protocol;
use smith_protocol_llm::ToDomain;

pub(super) const INTERRUPTED: &[u8] = b"not run: the program turn was interrupted";

impl Backend {
    /// Whether the backend can act on a domain yield request without
    /// repeating an interrupt already waiting on its result (smith/docs/design/protocol/programs-claude-code.md 1.9).
    #[must_use]
    fn can_yield_for_wind_down(&self) -> bool {
        self.startup.phase() == State::Running
            && self.current.owner().is_some()
            && !self.stopping.waiting()
            && self.stopping.intent() != super::stopping::Intent::Finishing
            && !self.turns.result
    }

    /// Relay the domain's request to end main's in-flight program turn before
    /// its finishing note. The result remains this Complete's one terminal.
    pub(super) fn yield_for_wind_down(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) {
        if !self.can_yield_for_wind_down() {
            return;
        }
        self.stopping.intend(super::stopping::Intent::Ordinary);
        if self.active_turn() {
            self.stop(env, true, true, up, below);
            if self.startup.phase() == State::Ending {
                return;
            }
            self.stopping.begin(super::stopping::Action::Yield, self.stopping.next_deadline());
        } else {
            self.deliver(env, up, below);
        }
        self.load_native(below);
    }

    pub(super) fn active_turn(&self) -> bool {
        if self.turns.result {
            return false;
        }
        if self.current.request().is_some()
            || self.current.owner().is_some()
            || self.turns.message.is_some()
            || !self.calls.is_empty()
        {
            return true;
        }
        for call in &self.ledger {
            if !call.answered {
                return true;
            }
        }
        false
    }

    pub(super) fn wind_down(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        request: Complete,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) -> Option<Complete> {
        let choice = &request.prompt.choice;
        match choice {
            llm::ToolChoice::Only(_) | llm::ToolChoice::None
                if self.stopping.intent() == super::stopping::Intent::Ordinary => {}
            llm::ToolChoice::Only(_) | llm::ToolChoice::Auto | llm::ToolChoice::None => return Some(request),
        }
        self.stopping.intend(super::stopping::Intent::Finishing);
        let active = self.active_turn();
        self.current.retain(request, up);
        // Keep the neutral prompt in its existing ownership term until the
        // interrupted result. Encoding now would retain two input ceilings.
        if !active && !self.render_finishing_input(env, up, below) {
            return None;
        }
        self.stop(env, active, true, up, below);
        if !self.stopping.waiting() {
            self.completion_deadline(env, true, up);
        }
        self.load_native(below);
        None
    }

    fn render_finishing_input(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) -> bool {
        // A natural end has no control request. A yield keeps the sequence
        // after its acknowledgement and result, until this finishing input.
        let prefix = if self.interrupt.sequence() == 0 {
            b"".as_slice()
        } else {
            b"(The agent paused your last turn to send the finishing note.)\n".as_slice()
        };
        let rendered = match self.current.request_mut() {
            Some(Complete { prompt, observation, .. }) => tail::render_observed(
                prompt,
                &self.ledger,
                &self.settings.translation,
                self.settings.input_bytes,
                prefix,
                observation.is_some(),
            ),
            None => unreachable!("finishing Complete"),
        };
        match rendered {
            Some(rendered) => {
                self.outgoing = Some(rendered.line);
                if let Some(text) = rendered.text {
                    self.prompt_text_measure(env.now, text);
                }
                true
            }
            None => {
                self.fail(env, llm::Failure::Invalid, b"smith: wind-down input exceeds its bound", up, below);
                false
            }
        }
    }

    pub(super) fn parking_wait(&self) -> bool {
        if self.current.owner().is_some() || self.turns.result {
            return false;
        }
        for call in &self.ledger {
            if call.name.as_ref() == b"wait" && !call.answered {
                return true;
            }
        }
        false
    }

    pub(super) fn stop(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        active: bool,
        keeping: bool,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) {
        self.cancel_native();
        self.flush_deltas(env.now);
        let waiting = self.stopping.waiting();
        let was_keeping = match self.stopping.action() {
            Some(super::stopping::Action::Finish | super::stopping::Action::Yield | super::stopping::Action::Park) => {
                true
            }
            None | Some(super::stopping::Action::Close) => false,
        };
        if keeping && active && !waiting && self.process.child().is_some() {
            match self.interrupt.prepare(self.settings.input_bytes, below) {
                Some(()) => {
                    // Finish any user line already being written before this line.
                    if self.outgoing.is_none() {
                        self.send_interrupt(below);
                    }
                }
                None => {
                    self.fail(env, llm::Failure::Invalid, b"smith: interrupt input exceeds its bound", up, below);
                    if !self.stopping.waiting() {
                        self.stop(env, active, false, up, below);
                    }
                    return;
                }
            }
        }
        let until = if self.process.child().is_some() || self.process.spawning() {
            Some(env.now.saturating_add(self.settings.grace))
        } else {
            None
        };
        self.stopping
            .begin(if keeping { super::stopping::Action::Finish } else { super::stopping::Action::Close }, until);
        if active && let Some(child) = self.process.child() {
            if !keeping && (!waiting || was_keeping) {
                below.push(Below::Io(io::Request::Signal {
                    child,
                    to: kernel::Target::Group,
                    signal: kernel::Signal::Interrupt,
                    reason: kernel::Reason::Unknown,
                }));
            }
        } else if !waiting {
            self.finish_stop(below);
        }
    }

    pub(super) fn send_interrupt(&mut self, below: &mut Queue<Below>) {
        self.interrupt.offer(self.process.pipes().input, below);
    }

    pub(super) fn control_response(&mut self, document: &skein_json::Document, below: &mut Queue<Below>) -> bool {
        let response = mcp::json::field(document, 0, b"response");
        let subtype = mcp::json::text_in(document, mcp::json::field_in(document, response, b"subtype"));
        let id = mcp::json::text_in(document, mcp::json::field_in(document, response, b"request_id"));
        subtype == Some(b"success") && self.interrupt.acknowledge(id, below)
    }

    pub(super) fn stopped_result(
        &mut self,
        env: &Env<protocol::ComponentLimits>,
        up: &mut Queue<ToDomain>,
        below: &mut Queue<Below>,
    ) {
        if self.stopping.action() == Some(super::stopping::Action::Finish) {
            self.outgoing = None;
            self.written = 0;
            if !self.render_finishing_input(env, up, below) {
                return;
            }
        }
        let yielding = self.stopping.action() == Some(super::stopping::Action::Yield);
        if yielding {
            // A complete assistant message retains its text and usage. A partial
            // message has no completion to charge (smith/docs/design/protocol/programs-claude-code.md 1.5, 1.9).
            self.turns.interrupted();
        }
        self.finish_stop(below);
        if self.startup.phase() == State::Running && !self.startup.switching() {
            self.completion_deadline(env, true, up);
        }
    }

    fn refuse_unanswered(&mut self, below: &mut Queue<Below>) {
        let calls = core::mem::replace(&mut self.calls, List::with_capacity(u32::from(self.settings.mcp.calls)));
        for pending in calls.into_boxed() {
            match pending {
                mcp::Up::Call { call, .. } => {
                    self.startup.server_mut().expect("held MCP call").answer(
                        call,
                        mcp::Answer::Error(INTERRUPTED.into()),
                        below,
                    );
                }
                mcp::Up::Prompt { call, .. } => {
                    self.startup.server_mut().expect("held permission prompt").verdict(
                        call,
                        mcp::Verdict::Deny { message: INTERRUPTED.into() },
                        below,
                    );
                }
                mcp::Up::Listening { .. } | mcp::Up::Connected | mcp::Up::Cancel { .. } | mcp::Up::Ended(_) => {
                    unreachable!("held calls")
                }
            }
        }
        for index in 0..self.ledger.len() {
            let call = self.ledger.get_mut(index).expect("ledger cell");
            if !call.builtin
                && !call.answered
                && let Some(rpc) = call.rpc.take()
            {
                self.startup.server_mut().expect("correlated MCP call").answer(
                    rpc,
                    mcp::Answer::Error(INTERRUPTED.into()),
                    below,
                );
            }
        }
    }

    fn finish_stop(&mut self, below: &mut Queue<Below>) {
        self.native_writes = skein_lib::Map::with_capacity(self.native_writes.capacity());
        self.refuse_unanswered(below);
        for index in 0..self.ledger.len() {
            let call = self.ledger.get_mut(index).expect("ledger cell");
            call.drop_reply();
        }
        match self.stopping.action() {
            Some(super::stopping::Action::Close | super::stopping::Action::Park) => {
                if let Some(input) = self.process.pipes().input {
                    below.push(Below::Io(io::Request::Close { entity: input }));
                }
            }
            Some(super::stopping::Action::Finish) => {
                let closed = self.turns.closed;
                self.turns = turns::Turns::new(&self.settings.receiving, self.settings.translation.client.answer);
                self.turns.closed = closed;
                self.send_input(below);
            }
            Some(super::stopping::Action::Yield) | None => {}
        }
        self.stopping.result();
    }
}
