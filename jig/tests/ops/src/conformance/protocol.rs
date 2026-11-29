//! The scripted agent's protocol calls and observed answers.
use super::Peers;
use crate::worker::{self, AgentEvent, Output};
use jig_conformance::{Clock, Input, referee::Violation};
use jig_domain_host as host;
use jig_ops_domain as root;
use skein_lib::Time;
use std::collections::VecDeque;

pub(super) fn route(peers: &mut Peers, now: Time, outputs: Vec<Output>) -> Vec<Input<root::Event>> {
    let mut work = VecDeque::from(outputs);
    let mut events = Vec::new();
    while let Some(output) = work.pop_front() {
        match output {
            Output::Link(value) => events.push(Input::Event(peers.protocol.arrival(worker::input(value)))),
            Output::Agent(request) => {
                if let host::ToAgent::Answer { answer: host::CallAnswer::Relayed { error, text }, .. } = &request {
                    peers.call_answers.push((*error, text.clone()));
                }
                let reports = if let Some(state) = &mut peers.scenario {
                    state.agent(request)
                } else {
                    peers.agents.answer(request)
                };
                for report in reports {
                    peers.agents.stepped(&report, now.as_nanos());
                    work.extend(peers.worker.agent(now, AgentEvent::Report(report)));
                }
            }
        }
    }
    events
}

pub(super) fn poll(peers: &mut Peers, clock: Clock, ready: bool) -> Result<Vec<Input<root::Event>>, Violation> {
    let now = Time::from_nanos(clock.now);
    let outputs = peers.worker.poll(now, ready);
    let mut events = route(peers, now, outputs);
    let reports = if let Some(state) = &mut peers.scenario {
        let reports = state.poll(clock);
        for report in &reports {
            if let host::FromAgent::Turn { owner, turn } = report
                && let Some((task, attempt)) = state.assigned(*owner)
            {
                peers.observer.completion(clock.now, task, attempt, turn.spent).map_err(super::finding)?;
            }
        }
        reports.into_iter().map(AgentEvent::Report).collect()
    } else {
        peers.agents.poll(clock)
    };
    for report in reports {
        let outputs = peers.worker.agent(now, report);
        events.extend(route(peers, now, outputs));
    }
    Ok(events)
}

impl Peers {
    /// Ask through the scripted agent using a fresh smith call name.
    pub fn tool_call(&mut self, clock: Clock, tool: &[u8], input: &[u8], writes: bool) -> Vec<root::Event> {
        let report = self.agents.tool_call(tool, input, writes);
        self.agent_report(clock, report)
    }

    /// A scripted active agent finishes with exactly the supplied result bytes.
    pub fn finish_result(&mut self, clock: Clock, outcome: &[u8]) -> Vec<root::Event> {
        let report = self.agents.finish_result(outcome);
        self.agent_report(clock, report)
    }

    fn agent_report(&mut self, clock: Clock, report: host::FromAgent) -> Vec<root::Event> {
        let now = Time::from_nanos(clock.now);
        let outputs = self.worker.agent(now, AgentEvent::Report(report));
        route(self, now, outputs)
            .into_iter()
            .map(|input| match input {
                Input::Event(event) => event,
                Input::Committed(_) | Input::Failed(_) => unreachable!("the worker only gives link inputs"),
            })
            .collect()
    }

    /// A worker record on the same channel the scripted worker uses.
    #[must_use]
    pub fn host_up(&mut self, up: host::LinkUp) -> root::Event {
        self.protocol.arrival(crate::worker::up_event(up))
    }
}
