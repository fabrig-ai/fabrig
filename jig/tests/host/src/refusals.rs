//! Check message refusals at the hub's public boundary (domain/hosts/README.md, 9).
use jig_domain_host::FromAgent;
use jig_domain_host::ToAgent;
use jig_domain_host::{Event, LinkDown, LinkUp, Refused, Request};
use skein_lib::Token;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(crate) struct Referee {
    pending: BTreeMap<(Token, Token), BTreeSet<Token>>,
    owners: BTreeMap<Token, (Token, Token)>,
    agents: BTreeMap<Token, (Token, Token)>,
}
impl Referee {
    pub(crate) fn event(&mut self, event: &Event) {
        match event {
            Event::Down(LinkDown::Message { run, attempt, name, .. }) => {
                self.pending.entry((*run, *attempt)).or_default().insert(*name);
            }
            Event::Agent(FromAgent::Started { owner, agent }) => {
                if let Some(key) = self.owners.get(owner) {
                    self.agents.insert(*agent, *key);
                }
            }
            Event::Agent(FromAgent::Refused { owner, name, .. }) => {
                if let Some(key) = self.owners.get(owner) {
                    self.pending.entry(*key).or_default().insert(*name);
                }
            }
            Event::Agent(
                FromAgent::Decoded { .. }
                | FromAgent::Part { .. }
                | FromAgent::Turn { .. }
                | FromAgent::Called { .. }
                | FromAgent::Withdrawn { .. }
                | FromAgent::Piece { .. }
                | FromAgent::Activity { .. }
                | FromAgent::Background { .. }
                | FromAgent::Unauthorized { .. }
                | FromAgent::Usage { .. }
                | FromAgent::Limited { .. }
                | FromAgent::AccountRefused { .. }
                | FromAgent::Finished { .. }
                | FromAgent::StartRefused { .. }
                | FromAgent::StartBusy { .. }
                | FromAgent::StartTransient { .. }
                | FromAgent::StartVersion { .. }
                | FromAgent::Yielded { .. }
                | FromAgent::Faulted { .. }
                | FromAgent::Gone { .. },
            )
            | Event::Job(_)
            | Event::RelayCancelled { .. }
            | Event::Drain
            | Event::DrainPassed
            | Event::CancelAll { .. }
            | Event::Opened { .. }
            | Event::Down(_)
            | Event::AssignFinishing { .. }
            | Event::Prepared { .. }
            | Event::Unprepared { .. }
            | Event::Delivered { .. }
            | Event::UsageRead { .. }
            | Event::ListRead { .. }
            | Event::SourceAnswered { .. }
            | Event::Ask { .. }
            | Event::LinkLost
            | Event::SourceLost
            | Event::Guides { .. }
            | Event::Saved { .. } => {}
        }
    }
    pub(crate) fn admitted(&mut self, owner: Token, run: Token, attempt: Token) {
        self.owners.insert(owner, (run, attempt));
    }
    pub(crate) fn request(&mut self, request: &Request) -> Result<(), String> {
        match request {
            Request::ReadUsage { .. }
            | Request::ReadList { .. }
            | Request::CancelRead { .. }
            | Request::Source { .. }
            | Request::SourceFault => {
                unreachable!("source scheduling has its own world")
            }
            Request::Agent(ToAgent::Message { agent, name, .. }) => {
                if let Some(key) = self.agents.get(agent) {
                    self.pending.entry(*key).or_default().remove(name);
                }
            }
            Request::Up(LinkUp::Turn { run, attempt, turn }) => {
                self.fence((*run, *attempt), turn.read, &turn.refused)?;
            }
            Request::Up(LinkUp::Answer { run, attempt, answer, .. }) => {
                self.fence((*run, *attempt), answer.read, &answer.refused)?;
            }
            Request::Asked { .. }
            | Request::Paused { .. }
            | Request::Job(_)
            | Request::DeliverJob { .. }
            | Request::Up(_)
            | Request::Hello { .. }
            | Request::Agent(
                ToAgent::Answer { .. }
                | ToAgent::Start { .. }
                | ToAgent::AcknowledgePart { .. }
                | ToAgent::Acknowledge { .. }
                | ToAgent::Drain { .. }
                | ToAgent::Cancel { .. }
                | ToAgent::Renewals { .. }
                | ToAgent::Grant { .. },
            )
            | Request::DeliverUnchecked { .. }
            | Request::Deliver { .. }
            | Request::CancelRelay { .. }
            | Request::Prepare { .. }
            | Request::Abort { .. }
            | Request::Save { .. }
            | Request::FinishWorkspace { .. }
            | Request::Release { .. } => {}
        }
        Ok(())
    }
    fn fence(&mut self, key: (Token, Token), read: Option<Token>, refused: &[Refused]) -> Result<(), String> {
        if let Some(read) = read
            && let Some(names) = self.pending.get(&key)
            && names.iter().any(|name| name.raw() <= read.raw() && !refused.iter().any(|item| item.name == *name))
        {
            return Err("each refusal arrives before the first fence that passes it".into());
        }
        let names = self.pending.entry(key).or_default();
        for refused in refused {
            names.remove(&refused.name);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{FromAgent, Referee};
    use jig_domain_host::{Event, LinkUp, MessageRefusal, Refused, Request, Turn};
    use skein_lib::Token;
    #[test]
    fn a_missing_refusal_at_a_passing_fence_is_rejected() {
        let mut referee = Referee::default();
        referee.admitted(Token::new(1), Token::new(31), Token::new(932));
        referee.event(&Event::Agent(FromAgent::Refused {
            owner: Token::new(1),
            name: Token::new(7),
            reason: MessageRefusal::Full,
        }));
        referee.event(&Event::Agent(FromAgent::Refused {
            owner: Token::new(1),
            name: Token::new(6),
            reason: MessageRefusal::Full,
        }));
        let finding = referee
            .request(&Request::Up(LinkUp::Turn {
                run: Token::new(31),
                attempt: Token::new(932),
                turn: Turn {
                    turn: 1,
                    spent: 0,
                    read: Some(Token::new(8)),
                    opens_window: false,
                    refused: Box::new([Refused { name: Token::new(6), reason: MessageRefusal::Full }]),
                    body: Box::new([]),
                },
            }))
            .expect_err("the fence passed a missing refusal");
        assert!(finding.contains("each refusal arrives before the first fence that passes it"), "{finding}");
        assert!(
            referee
                .pending
                .get(&(Token::new(31), Token::new(932)))
                .is_some_and(|names| names.contains(&Token::new(7)) && names.contains(&Token::new(6)))
        );
    }
}
