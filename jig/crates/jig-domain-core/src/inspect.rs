//! Borrow the core-owned facts an inspection of its children cannot know.
use crate::{CallKey, Core, Timer, routing::flight::Flight};
use jig_domain_tasks::New;
use skein_lib::{Map, ReplyTo, Time, Token, Wall};

impl Core {
    /// Number of project-summary snapshots made since this core started, across all watched projects.
    #[must_use]
    pub fn inspection_summary_makings(&self) -> u64 {
        self.watches.summary_makings()
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_read_loads(&self) -> u32 {
        self.loads.reads()
    }

    /// For the inspection adapter: timers held for the next start (domain/testing-fakes.md, 1.1).
    #[must_use]
    pub fn inspection_timer_withheld(&self, timer: Timer) -> bool {
        (self.stopping() && timer.waits_while_stopping())
            || (self.settling() && (timer.new_work() || timer == Timer::Answers))
    }

    /// The armed core bound of a task, separate from the tasks child's clocks.
    #[must_use]
    pub fn inspection_wait_bound(&self, task: u64) -> Option<Time> {
        self.waits.alarms().at(task, self.decision.now(), self.decision.wall())
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn inspection_now(&self) -> Time {
        self.decision.now()
    }

    /// The bound alarm has decided a hold and awaits the run's end (domain/testing-fakes.md, 1.1).
    #[must_use]
    pub fn inspection_wait_hold_pending(&self, task: u64) -> bool {
        self.waits.alarms().hold_pending(task)
    }

    /// The wall time sampled by the core when it last stepped.
    #[must_use]
    pub const fn inspection_wall(&self) -> Wall {
        self.decision.wall()
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_batch(&self, owner: Token) -> Option<(u64, &[New], Time)> {
        for (id, flight) in self.flights.iter() {
            match flight {
                Flight::AwaitingResources(Some(batch)) => {
                    if batch.reply_to == ReplyTo::new(owner) {
                        return Some((id.token().raw(), &batch.members, batch.deadline));
                    }
                }
                Flight::AwaitingResources(None)
                | Flight::Party { .. }
                | Flight::PartyPart { .. }
                | Flight::PersonTask { .. }
                | Flight::Goal { .. }
                | Flight::PersonProposal(_)
                | Flight::Call { .. }
                | Flight::Made { .. }
                | Flight::PersonEscalation(_)
                | Flight::ProcedureProposal { .. }
                | Flight::Internal(_)
                | Flight::Moving { .. }
                | Flight::EndedMark { .. }
                | Flight::Key { .. }
                | Flight::Application { .. }
                | Flight::Watch { .. }
                | Flight::Delegating { .. }
                | Flight::Saying { .. }
                | Flight::ResultRead(_)
                | Flight::CreatingInputs { .. }
                | Flight::Creating { .. }
                | Flight::CreatingDelegates { .. }
                | Flight::Claim(_)
                | Flight::ProcedureCreation { .. }
                | Flight::EffectStaging
                | Flight::Effect { .. }
                | Flight::Note(_)
                | Flight::SettingsOffering { .. }
                | Flight::PublicAnswer { .. }
                | Flight::ResumePublic { .. }
                | Flight::ResumeHost { .. }
                | Flight::ResumeStart(_)
                | Flight::Retired => {}
            }
        }
        None
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub fn inspection_placement(&self, task: u64) -> Option<Token> {
        self.runs.proof(task)?.placement
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    /// The first pending call if `after` is `None`, otherwise the next key strictly after it.
    #[must_use]
    pub fn inspection_pending_call_after(&self, after: Option<CallKey>) -> Option<CallKey> {
        self.calls.pending_after(after)
    }

    /// For its worlds' inspection adapter (skein/docs/design/testing/inspection.md, 2).
    #[must_use]
    pub const fn inspection_closing_connectors(&self) -> &Map<(u64, u16), ()> {
        self.effects.closing_connectors()
    }
}
