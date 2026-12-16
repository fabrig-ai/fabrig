//! Job observations in the shared world (jig/docs/design/domain/hosts/hub.md, 9).
use super::{Event, Hosted, Launch, LinkUp, Request, Token, World, host};

impl World {
    pub(super) fn job_assigned(&mut self, run: Token, attempt: Token, request: &Request) {
        self.job_keys.insert((run, attempt));
        match request {
            Request::Prepare { .. } => self.assigned(run, attempt, request),
            Request::Job(host::ToJob::Run { owner, .. }) => {
                assert!(!self.shut);
                assert_eq!(self.pause, jig_domain_link::PauseState::Taking, "a paused worker admits no job");
                let entry = Hosted {
                    agent: None,
                    delivered: None,
                    prepared: Some(true),
                    launch: Launch::Asked,
                    word: None,
                    stopped_first: false,
                    drained: false,
                };
                assert!(self.hosted.insert(*owner, entry).is_none());
                assert!(self.admitted.insert((run, attempt), *owner).is_none());
            }
            Request::Up(LinkUp::JobAnswer { run: answered, attempt: of, answer }) => {
                assert_eq!((*answered, *of), (run, attempt));
                assert!(matches!(answer, host::JobEnding::Refused(_)));
            }
            other @ (Request::Agent(_)
            | Request::Asked { .. }
            | Request::Paused { .. }
            | Request::Job(host::ToJob::Stop { .. } | host::ToJob::OutputTaken { .. })
            | Request::DeliverJob { .. }
            | Request::ReadUsage { .. }
            | Request::ReadList { .. }
            | Request::CancelRead { .. }
            | Request::Source { .. }
            | Request::SourceFault
            | Request::Up(_)
            | Request::Hello { .. }
            | Request::DeliverUnchecked { .. }
            | Request::Deliver { .. }
            | Request::CancelRelay { .. }
            | Request::Abort { .. }
            | Request::Save { .. }
            | Request::FinishWorkspace { .. }
            | Request::Release { .. }) => panic!("a job is refused, prepared, or run: {other:?}"),
        }
    }

    pub(super) fn job_answered(&mut self, run: Token, attempt: Token, answer: &host::JobEnding) {
        assert!(self.job_keys.contains(&(run, attempt)), "only an assigned job answers");
        if let Some(owner) = self.admitted.get(&(run, attempt)) {
            assert!(self.parent.settled(*owner), "a job answers after Gone, delivery and release");
        }
        if let Some(previous) = self.job_answers.insert((run, attempt), answer.clone()) {
            assert_eq!(&previous, answer, "a kept job answer replays unchanged");
        }
    }

    pub(super) fn job_output(&mut self, up: LinkUp) {
        let LinkUp::Output { run, attempt, output } = &up else { unreachable!("job output") };
        assert!(self.admitted.contains_key(&(*run, *attempt)), "only an admitted job sends output");
        if self.link_keeps_output_locally {
            let event = Event::Down(host::LinkDown::OutputKept { run: *run, attempt: *attempt, output: output.number });
            self.stage.push(super::Arrival { event, stale: false, duplicate: false });
        } else {
            self.send_engine(Request::Up(up));
        }
    }

    pub(super) fn job_opened(&self) -> Event {
        let Event::Opened { stop_bound, workstreams, bounds, application, jobs: _ } = crate::fixtures::opened() else {
            unreachable!("opened fixture");
        };
        Event::Opened { stop_bound, workstreams, bounds, jobs: self.job_kinds.clone(), application }
    }
}

#[cfg(test)]
mod tests;
