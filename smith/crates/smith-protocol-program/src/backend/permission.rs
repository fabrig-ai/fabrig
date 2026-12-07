//! Permission replies wait for the domain's next Complete (smith/docs/design/protocol/programs-claude-code.md 1.7).
//! Held prompts share the MCP queue's capacity and payload bound. Correlation
//! uses the provider's tool id, or its name/input when the id is absent.

use super::Complete;
use super::PIPE_BYTES;
use super::{Backend, Below, State, policy};
use crate::mcp;
use alloc::boxed::Box;
use skein_lib::{List, Queue};
use smith_domain::llm;

impl Backend {
    pub(super) fn permission(&mut self, prompt: mcp::Up, below: &mut Queue<Below>) {
        let (call, tool_name, input, tool_use_id) = match prompt {
            mcp::Up::Prompt { call, tool_name, input, tool_use_id } => (call, tool_name, input, tool_use_id),
            mcp::Up::Call { .. }
            | mcp::Up::Connected
            | mcp::Up::Listening { .. }
            | mcp::Up::Cancel { .. }
            | mcp::Up::Ended(_) => {
                unreachable!("permission prompt")
            }
        };
        if self.startup.phase() == State::Ending || self.stopping.waiting() {
            self.startup.server_mut().expect("stopped permission prompt").verdict(
                call,
                mcp::Verdict::Deny { message: super::stop::INTERRUPTED.into() },
                below,
            );
            return;
        }
        if self.native.is_some() {
            self.calls.push(mcp::Up::Prompt { call, tool_name, input, tool_use_id }).expect("bounded held prompts");
            return;
        }
        let Some(index) = self.permission_ready(&tool_name, &input, tool_use_id.as_deref()) else {
            self.calls.push(mcp::Up::Prompt { call, tool_name, input, tool_use_id }).expect("bounded held prompts");
            return;
        };
        let verdict = match self.current.request() {
            Some(Complete { prompt, .. }) => match &prompt.choice {
                llm::ToolChoice::Auto => {
                    policy::judge(&tool_name, &input, self.grants(), &self.mounts, self.settings.path_bytes)
                }
                llm::ToolChoice::Only(names) => mcp::Verdict::Deny { message: outside(names) },
                llm::ToolChoice::None => {
                    mcp::Verdict::Deny { message: b"not run: allowed calls now: none".as_slice().into() }
                }
            },
            None => return,
        };
        match verdict {
            mcp::Verdict::Allow { updated_input } => {
                let held = self.ledger.get_mut(index).expect("allowed built-in");
                if tool_name.as_ref() == b"Bash" && held.name.as_ref() == b"Bash" {
                    held.background_input = super::background::input(&input);
                }
                self.native_permission(index, &tool_name, &input, call, updated_input, below);
            }
            verdict @ mcp::Verdict::Deny { .. } => {
                self.startup.server_mut().expect("permission server").verdict(call, verdict, below);
            }
        }
    }

    pub(super) fn permission_ready(
        &mut self,
        tool_name: &[u8],
        input: &[u8],
        tool_use_id: Option<&[u8]>,
    ) -> Option<u32> {
        for index in 0..self.ledger.len() {
            let held = self.ledger.get_mut(index).expect("ledger entry");
            let same = match tool_use_id {
                Some(id) => id == held.id.as_ref(),
                None => {
                    held.name.as_ref() == tool_name
                        && super::calls::equal(
                            &held.input,
                            input,
                            self.settings.translation.client.depth,
                            self.settings.translation.stated.call_input_bytes,
                        )
                }
            };
            if held.builtin && !held.answered && !held.prompted && same && held.message < self.permitted_message {
                held.prompted = true;
                return Some(index);
            }
        }
        None
    }
}

pub(super) fn outside(names: &[llm::Served]) -> Box<[u8]> {
    let mut bytes = List::with_capacity(PIPE_BYTES);
    for byte in b"not run: allowed calls now: " {
        bytes.push(*byte).expect("prefix fits");
    }
    for tool in names {
        let name = match tool {
            llm::Served::Finish => b"finish".as_slice(),
            llm::Served::Save => b"save",
            llm::Served::Deliver => b"deliver",
            llm::Served::Wait => b"wait",
            llm::Served::SubAgent | llm::Served::InspectAgent => b"sub_agent",
            llm::Served::Host(tool) => &tool.name,
        };
        for byte in name {
            bytes.push(*byte).expect("finishing tool names fit");
        }
        bytes.push(b' ').expect("finishing names fit");
    }
    // The fixed finishing choice contains finish and, when granted, deliver.
    skein_lib::bytes::concat(&[bytes.as_slice()])
}
