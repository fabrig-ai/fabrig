//! Pending protocol events and attempts, without their content or credentials.
use super::{Worker, hub, root};
use crate::diagnostics::{self, LinkEvent, WorkerEvent};
use jig_domain_link::{Hosting, Phase};
use skein_lib::{List, Time};

impl Worker {
    #[must_use]
    pub fn pending(&self, now: Time) -> diagnostics::Worker {
        let hosting = self.root.hosting();
        let mut attempts =
            List::with_capacity(hosting.len().checked_add(self.root.kept_answers()).expect("host attempts"));
        for attempt in &hosting {
            attempts.push(*attempt).expect("room for hosting and retained answers");
        }
        for index in 0..self.root.kept_answers() {
            if let Some(hub::LinkUp::Answer { run, attempt, .. }) = self.root.host().answer_at(index) {
                attempts
                    .push(Hosting { run, attempt, phase: Phase::Answered })
                    .expect("room for hosting and retained answers");
            }
        }
        let mut events = List::with_capacity(self.events.len());
        for event in &self.events {
            if let Some(tag) = event_tag(event) {
                events.push(tag).expect("at most one tag per queued event");
            }
        }
        diagnostics::Worker {
            work_pending: self.work_pending(now),
            started: self.started,
            aborted: self.aborted.is_some(),
            root_ready: self.root.is_ready(),
            events,
            process_events: self.process_events.len(),
            io: self.io.len(),
            submitted: self.submitted.len(),
            outputs: self.out.len(),
            link_outputs: self.link_out.len(),
            retained_turns: self.root.retained_turns(),
            kept_answers: self.root.kept_answers(),
            next_deadline: self.next_deadline(),
            attempts,
        }
    }
}

pub(super) fn cancelling(event: &root::Event) -> Option<crate::worker_alone::Note> {
    match event {
        root::Event::Link(link) => match link {
            hub::LinkDown::Cancel { run, attempt } => {
                Some(crate::worker_alone::Note::Cancelling { run: run.raw(), attempt: attempt.raw() })
            }
            hub::LinkDown::Pause { .. }
            | hub::LinkDown::Asked { .. }
            | hub::LinkDown::ReadUsage { .. }
            | hub::LinkDown::ReadList { .. }
            | hub::LinkDown::Sources { .. }
            | hub::LinkDown::Check { .. }
            | hub::LinkDown::SignOut { .. }
            | hub::LinkDown::AssignJob { .. }
            | hub::LinkDown::Assign { .. }
            | hub::LinkDown::Message { .. }
            | hub::LinkDown::Relayed { .. }
            | hub::LinkDown::ModelGiven { .. }
            | hub::LinkDown::PartKept { .. }
            | hub::LinkDown::OutputKept { .. }
            | hub::LinkDown::TurnKept { .. }
            | hub::LinkDown::Acknowledge { .. }
            | hub::LinkDown::Grant { .. } => None,
        },
        root::Event::RedsAsk { .. }
        | root::Event::RedsAnswer { .. }
        | root::Event::AdmitAsk { .. }
        | root::Event::AdmitAnswer { .. }
        | root::Event::SourceAnswered { .. }
        | root::Event::UsageRead { .. }
        | root::Event::ListRead { .. }
        | root::Event::Assign { .. }
        | root::Event::AssignJob { .. }
        | root::Event::Ready
        | root::Event::Lost
        | root::Event::GracePassed
        | root::Event::ResendPart { .. }
        | root::Event::ResendOutput { .. }
        | root::Event::Resend { .. }
        | root::Event::RelayCancelled { .. }
        | root::Event::Process(_)
        | root::Event::Job { .. }
        | root::Event::JobOutput { .. }
        | root::Event::PreMerge { .. }
        | root::Event::Live { .. }
        | root::Event::Decoded { .. }
        | root::Event::ModelDecoded { .. }
        | root::Event::Trial { .. }
        | root::Event::Warm { .. }
        | root::Event::FinishEncoded { .. }
        | root::Event::LandEncoded { .. }
        | root::Event::Encoded { .. }
        | root::Event::Activity { .. }
        | root::Event::Done { .. }
        | root::Event::EncodedGuides { .. }
        | root::Event::Shutdown { .. } => None,
    }
}

fn event_tag(event: &root::Event) -> Option<WorkerEvent> {
    Some(match event {
        root::Event::RedsAsk { .. }
        | root::Event::RedsAnswer { .. }
        | root::Event::AdmitAsk { .. }
        | root::Event::AdmitAnswer { .. } => WorkerEvent::Link(LinkEvent::Asked),
        root::Event::SourceAnswered { .. } | root::Event::UsageRead { .. } | root::Event::ListRead { .. } => {
            WorkerEvent::SourceAnswered
        }
        root::Event::Assign { .. } | root::Event::AssignJob { .. } => WorkerEvent::Assign,
        root::Event::Link(link) => match link {
            hub::LinkDown::Pause { .. } => WorkerEvent::Link(LinkEvent::Pause),
            hub::LinkDown::Asked { .. } => WorkerEvent::Link(LinkEvent::Asked),
            hub::LinkDown::ReadUsage { .. } | hub::LinkDown::ReadList { .. } => WorkerEvent::Link(LinkEvent::ReadList),
            hub::LinkDown::Sources { .. } => WorkerEvent::Link(LinkEvent::Sources),
            hub::LinkDown::Check { .. } => WorkerEvent::Link(LinkEvent::Check),
            hub::LinkDown::SignOut { .. } => WorkerEvent::Link(LinkEvent::SignOut),
            hub::LinkDown::AssignJob { .. } | hub::LinkDown::Assign { .. } => WorkerEvent::Link(LinkEvent::Assign),
            hub::LinkDown::Message { .. } => WorkerEvent::Link(LinkEvent::Message),
            hub::LinkDown::Relayed { .. } | hub::LinkDown::ModelGiven { .. } => WorkerEvent::Link(LinkEvent::Relayed),
            hub::LinkDown::PartKept { .. } => WorkerEvent::Link(LinkEvent::PartKept),
            hub::LinkDown::OutputKept { .. } => return None,
            hub::LinkDown::TurnKept { .. } => WorkerEvent::Link(LinkEvent::TurnKept),
            hub::LinkDown::Acknowledge { .. } => WorkerEvent::Link(LinkEvent::Acknowledge),
            hub::LinkDown::Cancel { .. } => WorkerEvent::Link(LinkEvent::Cancel),
            hub::LinkDown::Grant { .. } => WorkerEvent::Link(LinkEvent::Grant),
        },
        root::Event::Ready => WorkerEvent::Ready,
        root::Event::Lost => WorkerEvent::Lost,
        root::Event::GracePassed => WorkerEvent::GracePassed,
        root::Event::ResendPart { .. } | root::Event::ResendOutput { .. } | root::Event::Resend { .. } => {
            WorkerEvent::Resend
        }
        root::Event::RelayCancelled { .. } => WorkerEvent::RelayCancelled,
        root::Event::Process(_) | root::Event::Job { .. } | root::Event::Trial { .. } | root::Event::Warm { .. } => {
            WorkerEvent::Process
        }
        root::Event::JobOutput { .. } => return None,
        root::Event::Live { .. } => WorkerEvent::Live,
        root::Event::Decoded { .. } | root::Event::ModelDecoded { .. } => WorkerEvent::Decoded,
        root::Event::Encoded { .. }
        | root::Event::EncodedGuides { .. }
        | root::Event::FinishEncoded { .. }
        | root::Event::LandEncoded { .. } => WorkerEvent::Encoded,
        root::Event::Activity { .. } => WorkerEvent::Activity,
        root::Event::Done { .. } | root::Event::PreMerge { .. } => WorkerEvent::Done,
        root::Event::Shutdown { .. } => WorkerEvent::Shutdown,
    })
}
