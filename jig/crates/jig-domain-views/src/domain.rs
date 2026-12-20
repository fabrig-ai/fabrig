//! Volatile watch pacing state.
//! No document, task, project or history is kept or interpreted here.
use crate::watch::{self, Watcher};
use crate::{Event, Fact, Limits, Request};
use skein_lib::{Env, Id, List, Lossy, Map, Queue, Slab, Token};

/// A bounded set of watches, discarded on restart.
#[derive(Hash, Debug)]
pub struct Domain {
    pub(crate) watchers: Slab<Watcher>,
    pub(crate) runs: Map<Token, crate::RetainedRun>,
    pub(crate) names: Map<Token, Id<Watcher>>,
    pub(crate) open: u32,
    pub(crate) facts: Lossy<Fact>,
}
impl Domain {
    /// Construct empty volatile pacing state.
    #[must_use]
    pub fn new(limits: &Limits) -> Self {
        Self {
            runs: Map::with_capacity(limits.runs),
            watchers: Slab::with_capacity(crate::limits::slots(limits).expect("valid watch capacities")),
            names: Map::with_capacity(limits.watchers),
            open: 0,
            facts: Lossy::with_capacity(limits.facts),
        }
    }
    /// Open watches, including retired slots awaiting reclaim.
    #[must_use]
    pub fn watchers(&self) -> u32 {
        self.watchers.len()
    }
    /// Whether any admitted watch has not begun closing.
    #[must_use]
    pub const fn has_open_watch(&self) -> bool {
        self.open != 0
    }

    /// Live runs whose current writing is retained, watched or not.
    #[must_use]
    pub fn runs(&self) -> u32 {
        self.runs.len()
    }
    /// Current retained live run names, bounded by `limits.runs`, for the
    /// parent's proof fencing even when none of these runs is watched.
    #[must_use]
    pub fn retained_runs(&self) -> List<Token> {
        let mut tokens = List::with_capacity(self.runs.len());
        for (token, _) in &self.runs {
            tokens.push(*token).expect("retained run count");
        }
        tokens
    }
    /// Retained states in token order. The return type names the container
    /// only because the programming model permits no application iterator type.
    pub fn retained_run_states(&self) -> alloc::collections::btree_map::Iter<'_, Token, crate::RetainedRun> {
        self.runs.iter()
    }
    /// Whether the parent still owes this watch a construction terminal.
    #[must_use]
    pub fn is_making(&self, watcher: Token) -> bool {
        let Some(id) = self.names.get(&watcher) else { return false };
        match self.watchers.get(*id).expect("named watch").state {
            watch::State::Making { .. } | watch::State::ClosingMake { .. } => true,
            watch::State::Idle
            | watch::State::Sending { .. }
            | watch::State::ClosingDelivery { .. }
            | watch::State::ClosingStream { .. } => false,
        }
    }

    /// Whether an admitted watch awaits construction, delivery or stream
    /// acknowledgement after its ending has already been requested.
    #[must_use]
    pub fn is_closing(&self, watcher: Token) -> bool {
        let Some(id) = self.names.get(&watcher) else { return false };
        match self.watchers.get(*id).expect("named watch").state {
            watch::State::ClosingMake { .. }
            | watch::State::ClosingDelivery { .. }
            | watch::State::ClosingStream { .. } => true,
            watch::State::Idle | watch::State::Making { .. } | watch::State::Sending { .. } => false,
        }
    }
    /// Whether an opaque run has any admitted follower.
    #[must_use]
    pub fn follows(&self, run: Token) -> bool {
        for (_, id) in &self.names {
            if let Some(follow) = self.watchers.get(*id).expect("named watch").follow
                && follow.run == run
            {
                return true;
            }
        }
        false
    }
    /// Drain the oldest expendable observation.
    pub fn pop_fact(&mut self) -> Option<Fact> {
        self.facts.pop()
    }
    /// Observations dropped since construction.
    #[must_use]
    pub fn facts_lost(&self) -> u64 {
        self.facts.lost()
    }
    /// Reclaim only watches whose terminal was emitted.
    pub fn reclaim(&mut self) {
        self.watchers.reclaim();
    }
}
/// Apply one parent event and emit its requests.
pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    match event {
        Event::EndWatch { watcher, end } => watch::close(domain, watcher, end, out),
        Event::Watch { watcher, party, subject, window, follow } => {
            watch::open(domain, &env.limits, watcher, party, subject, (window, follow), out);
        }
        Event::Changed { subjects } => watch::changed(domain, &env.limits, &subjects, out),
        Event::WatchChanged { watcher } => watch::changed_one(domain, watcher, out),
        Event::Made { watcher, outcome } => watch::made(domain, watcher, outcome, out),
        Event::Delivered { watcher } => watch::delivered(domain, watcher, out),
        Event::StreamDelivered { watcher } => crate::text::delivered(domain, watcher, out),
        Event::Text { run, turn, offset, text, call } => {
            crate::text::written(domain, env, crate::text::At { run, turn, offset }, &text, call, out);
        }
        Event::Input { run, turn, offset, id, tool, input } => {
            crate::text::input(domain, env, crate::text::At { run, turn, offset }, id, tool, &input, out);
        }
        Event::Called { run, attempt, call } => crate::text::called(domain, env, run, attempt, call, out),
        Event::CallEnded { run, attempt, identity } => crate::text::call_ended(domain, run, attempt, &identity),
        Event::BackgroundBegun { run, attempt, host, number, description } => {
            crate::text::background_begun(domain, env, (run, attempt, host), number, description);
        }
        Event::BackgroundEnded { run, attempt, host, number } => {
            crate::text::background_ended(domain, run, attempt, host, number);
        }
        Event::BackgroundLost { run, attempt } => crate::text::background_lost(domain, run, attempt),
        Event::TurnCommitted { run, attempt, turn } => crate::text::committed(domain, run, attempt, turn),
        Event::RunEnded { run } => crate::text::ended(domain, run),
        Event::Gone { subject, why } => watch::gone(domain, subject, why, out),
    }
}
