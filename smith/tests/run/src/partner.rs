//! Contracts: smith/docs/design/domain/run.md, 12;
//! skein/docs/foundation/testing-strategy.md, 2.2.

//! A scripted conversation partner: what the run's conversations would be,
//! the session child domain and the LLM behind it, played from a seed.
//!
//! It speaks the run's conversation vocabulary, as the top level will once it
//! translates the session's, and plays the conversations' contract:
//!
//! - An opening is refused (`Ended` as busy or invalid, with no `Started`) or
//!   started at once.
//! - A started conversation requests a run completion permit before each
//!   turn. After its latency, the turn emits its cumulative own/subtree
//!   `Priced` and exact single-completion `Used`. After each, the script draws what the LLM does next: fail
//!   (`Ended` with a fault), call `finish` (`Delegated`, then wait for its
//!   `Return`), ask for sub-agents, call a declared host tool, deliver a
//!   separate mid-run change, wait, yield (`Yielded`, then wait for `Say` or
//!   `Close`), or carry on. A finish declares an
//!   outcome that fits the host's charters or one that breaks them, a change,
//!   verdict, report or declared failure. An ask may want more than the asker has, or an LLM
//!   the charter does not list, and may ask for a small share. A sub-agent
//!   may not finish: where main would, it yields its answer.
//! - A write runs alone, as a session runs it: a finish, or an ask for a
//!   sub-agent that may modify or run commands. A granted delivery and a host
//!   write use that same exclusive schedule. Asks for sub-agents that may
//!   only look are read-only, and a turn may make several, which the session
//!   runs side by side: the LLM carries on once they have all returned.
//! - It keeps to its share of the budget as a session keeps to its ceilings:
//!   it requests a turn only while its own turns and inclusive spend have
//!   room; the run additionally denies starts at its shared scalar ceiling.
//!   After a turn that went past any part of its share, it
//!   settles that turn's call, if it made one, and ends out of budget. It
//!   expires, out of time, when its time runs out.
//! - `wait` first receives its own result; only then does the partner yield so
//!   the run can park. Host calls may return busy, lose a decided answer, or
//!   return the recorded answer on the original or a retry relay.
//! - A call carries the conversation's expiry as its deadline, and the run
//!   runs the race: the conversation waits for the call to return, past its
//!   expiry too, then carries on, or ends out of time if it has expired.
//! - `Say` comes only while it is yielded; `Close` at any time. Closed, it
//!   withdraws its call in flight and waits for it to return, settles for
//!   a while (a turn in flight may win the race with the close and be spent),
//!   then sends its one `Ended`. A `Say` or `Close` for a conversation that
//!   has ended is dropped, as a stale handle is.
//!
//! What it does at a later time it asks the world to wake it for. Each wake
//! names the conversation and which of its wakes it is, so a wake that a
//! later one replaced is ignored.

use std::collections::{BTreeMap, BTreeSet};

use skein_lib::{Duration, Rng, Time, Token};
use smith_domain_run::charter::Families;
use smith_domain_run::outcome::{Change, Declared, DeclaredFailure, Field, Item, Report, Verdict};
use smith_domain_run::{
    Ask, Budget, End, Event, Exhausted, Fault, HostEffect, HostInput, Opening, Returned, Spend, Stop,
};

use skein_world::domain::Span;

/// How the partner behaves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Script {
    /// Optional real integer rates; absent keeps the historical scripted charge oracle.
    pub prices: Option<smith_domain_run::Prices>,

    /// Conversations at once. An opening beyond them is refused as busy.
    pub conversations: u32,
    /// The chance, per mille, that an opening is refused as invalid.
    pub invalid: u32,
    /// How long a turn takes.
    pub turn: Span,
    /// The tokens a turn spends: input and output drawn from `1..=` the
    /// largest of each, cache reads and writes each from `0..=` the largest.
    pub input: u64,
    /// Inclusive largest output-token count generated for a turn.
    pub output: u64,
    /// Inclusive largest cache-read and cache-write token count generated for a turn.
    pub cache: u64,
    /// After each turn, the chance, per mille, that the conversation fails,
    /// that the LLM calls `finish`, and that it yields; otherwise it carries
    /// on.
    pub faults: u32,
    /// Chance per mille of a finish after a generated turn.
    pub finishes: u32,
    /// Chance per mille of a sub-agent ask after a generated turn.
    pub asks: u32,
    /// Chance per mille of a granted host-tool call after a turn.
    pub host_calls: u32,
    /// Chance per mille of a granted mid-run delivery after a turn.
    pub deliveries: u32,
    /// Chance per mille of a granted wait after a turn.
    pub waits: u32,
    /// Chance per mille of a yield after a generated turn.
    pub yields: u32,
    /// Of asks, the chance, per mille, that it is one the run cannot grant,
    /// and that it asks for a small share.
    pub bad_asks: u32,
    /// Chance per mille of an explicit smaller share on a sub-agent ask.
    pub shares: u32,
    /// The most read-only asks a turn makes at once.
    pub parallel: u32,
    /// Of finishes, the chance, per mille, that the outcome is a change
    /// rather than a verdict, and that it fits the host's charters.
    pub changes: u32,
    /// Chance per mille of a report form; zero preserves the earlier fixture's random draws.
    pub reports: u32,
    /// Chance per mille of a declared failure after report selection; zero preserves earlier random draws.
    pub failures: u32,
    /// Chance per mille that a generated finish meets the charter.
    pub good: u32,
    /// The chance, per mille, that a yield stops for something other than the
    /// end of a turn.
    pub odd_stops: u32,
    /// How long a closed conversation takes to settle.
    pub settle: Span,
    /// The chance, per mille, that a turn in flight wins the race with a close.
    pub races: u32,
}

/// What the partner asks of the world.
#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "fixed diagnostic tails keep boundary records bounded without allocation"
)]
pub enum Out {
    /// Simulated session requests the pure run admission gate before
    /// starting a completion.
    Permit { conversation: Token, peer: Token },

    /// An event for the run.
    Event(Event),
    /// The fake session's opaque answer part, following the completion's usage.
    AnswerPart(Token),
    /// Wake the partner at `at` for `peer`'s wake numbered `wake`.
    Wake {
        /// Injected monotonic time at which this wake becomes due.
        at: Time,
        /// Opaque conversation identity to wake.
        peer: Token,
        /// Seeded wake sequence distinguishing the peer's current alarm from a stale one.
        wake: u64,
    },
}

/// What the partner counted.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Tally {
    /// Finish terminals redirected to queued person messages.
    pub crossed_finishes: u32,
    /// Successful settled wait results, independent of accepted outcomes.
    pub waiting: u32,
    /// Mid-run delivery results returned to a continuing conversation.
    pub delivered: u32,
    /// Host results, unknown outcomes and pre-relay refusals returned to the partner.
    pub host_answered: u32,
    pub host_unknown: u32,
    pub host_rejected: u32,
    pub opened: u32,
    pub refused: u32,
    pub turns: u32,
    pub yields: u32,
    pub nudged: u32,
    pub faults: u32,
    /// Finishes called, sub-agents asked for, and how they returned.
    pub finishes: u32,
    pub asks: u32,
    pub answered: u32,
    pub unanswered: u32,
    pub ask_refused: u32,
    pub accepted: u32,
    pub rejected: u32,
    pub checks_failed: u32,
    pub moved: u32,
    pub unpushed: u32,
    pub cancelled: u32,
    pub timed_out: u32,
    pub busy: u32,
    /// Calls withdrawn as the conversation closed.
    pub withdrawn: u32,
    /// Conversations that ended at a ceiling of their share, or out of time.
    pub ceilings: u32,
    pub expired: u32,
    pub closed: u32,
    /// Turns in flight that won the race with a close.
    pub races: u32,
    /// `Say` and `Close` for conversations that had ended.
    pub stale: u32,
}

/// Seeded scripted conversation peer retaining pending talks, calls and close races.
pub struct Partner {
    script: Script,
    rng: Rng,
    talks: BTreeMap<Token, Talk>,
    /// Conversations that have ended, which a stale `Say` or `Close` may name.
    ended: BTreeSet<Token>,
    /// The conversation each finish in flight is of.
    calls: BTreeMap<Token, Token>,
    deliver_calls: BTreeSet<Token>,
    /// Names for conversations and calls.
    serial: u64,
    /// What every conversation has spent, by its `Used`.
    spent: Spend,
    tally: Tally,
    tell_turns: bool,
}

/// A started conversation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Choice {
    Auto,
    Finishing,
    Answering,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ParkTurn {
    Wait,
    HostSingle,
    HostPair,
    Delegate,
    Child,
    Spent,
    Cut,
}

struct Talk {
    /// The run's name for it.
    conversation: Token,
    /// Whether it may finish, and its families.
    finish: bool,
    choice: Choice,
    final_allowance: Option<Duration>,
    wait: bool,
    deliver: bool,
    host_tools: Vec<(Box<[u8]>, HostEffect)>,
    families: Families,
    budget: Budget,
    expires: Time,
    spent: Spend,
    subtree_spent: u64,
    phase: Phase,
    /// The wake that counts; earlier ones are stale.
    wake: u64,
    told: u32,
    park: Option<ParkTurn>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    /// Current completion requested but unsent; no wake or lower right exists.
    Requesting,

    /// A turn is in flight: its wake ends it.
    Turning,
    /// Waiting for `Say` or `Close`: its wake is the expiry.
    Yielded,
    /// Its `pending` calls (a finish, or asks for sub-agents) are in flight,
    /// with no wake: the run returns them by the conversation's expiry.
    /// `over` is the part of the share the turn that called went past, if
    /// any.
    Calling { pending: u32, over: Option<Exhausted> },
    /// Closed, it withdrew its `pending` calls, and waits for them to return;
    /// then it settles.
    Withdrawn { pending: u32 },
    /// Closed, settling: its wake ends it. `in_flight` says a turn was.
    Closing { in_flight: bool },
}

impl Partner {
    /// The opaque turn body with a wait call and no result for it.
    pub(crate) const WITHHELD_WAIT_RECORD: Token = Token::new(0);

    /// Constructs empty bounded state under the supplied immutable limits; no IO or clocks are consulted.
    #[must_use]
    pub fn new(script: Script, seed: u64) -> Partner {
        Partner {
            script,
            rng: Rng::new(seed),
            talks: BTreeMap::new(),
            ended: BTreeSet::new(),
            calls: BTreeMap::new(),
            deliver_calls: BTreeSet::new(),
            serial: 0,
            spent: Spend::ZERO,
            tally: Tally::default(),
            tell_turns: false,
        }
    }

    /// Enable opaque settled Turn records for message-fence component stories.
    pub fn tell_turns(&mut self) {
        self.tell_turns = true;
    }

    /// Conversations started and not ended, and finishes in flight.
    #[must_use]
    pub fn live(&self) -> usize {
        self.talks.len() + self.calls.len()
    }

    /// What every conversation has spent.
    #[must_use]
    pub fn spent(&self) -> Spend {
        self.spent
    }

    /// Observed counters retained by this scripted peer.
    #[must_use]
    pub fn tally(&self) -> Tally {
        self.tally
    }

    /// The most a turn may spend.
    #[must_use]
    pub fn turn_max(&self) -> Spend {
        let Script { input, output, cache, .. } = self.script;
        let mut maximum = Spend {
            units: input,
            turns: 1,
            input: Some(input),
            output: Some(output),
            cache_read: Some(cache),
            cache_write: Some(cache),
            reasoning: None,
        };
        if let Some(prices) = self.script.prices {
            maximum.units = scripted_price(prices, maximum);
        }
        maximum
    }

    /// Delivers a new typed opening to the scripted peer or session and retains its pending terminal obligations.
    pub fn open(&mut self, now: Time, conversation: Token, opening: &Opening, out: &mut Vec<Out>) {
        let full = self.talks.len() >= usize::try_from(self.script.conversations).expect("a u32 fits");
        if full || self.rng.chance(self.script.invalid) {
            let end = if full { End::Busy } else { End::Invalid };
            out.push(Out::Event(Event::Ended { conversation, end, spend: Spend::ZERO, detail: Box::default() }));
            self.tally.refused += 1;
            return;
        }
        let peer = self.mint();
        let expires = now.saturating_add(opening.budget.time);
        let talk = Talk {
            conversation,
            finish: opening.finish,
            choice: Choice::Auto,
            final_allowance: opening.final_turn.as_ref().map(|final_turn| final_turn.allowance),
            wait: opening.wait,
            deliver: opening.deliver,
            host_tools: opening.host_tools.iter().map(|tool| (tool.name.clone(), tool.effect)).collect(),
            families: opening.families,
            budget: opening.budget,
            expires,
            spent: Spend::ZERO,
            subtree_spent: 0,
            phase: Phase::Requesting,
            wake: 0,
            told: 0,
            park: None,
        };
        self.talks.insert(peer, talk);
        out.push(Out::Event(Event::Started { conversation, peer }));
        self.tally.opened += 1;
        self.carry_on(peer, out);
    }

    pub(crate) fn arm_park(&mut self, out: &[Out], park: ParkTurn) {
        if let Some(Out::Event(Event::Started { peer, .. })) = out.first() {
            self.talks.get_mut(peer).expect("a started conversation").park = Some(park);
        }
    }

    pub(crate) fn cut_return(&mut self, call: Token) {
        let peer = self.calls[&call];
        self.talks.get_mut(&peer).expect("a cut call retains its conversation").park = Some(ParkTurn::Cut);
    }

    /// Schedules another seeded turn for a live conversation.
    pub fn say(&mut self, peer: Token, out: &mut Vec<Out>) {
        let Some(talk) = self.talks.get(&peer) else {
            assert!(self.ended.contains(&peer), "a stale say names a conversation that ended");
            self.tally.stale += 1;
            return;
        };
        assert_eq!(talk.phase, Phase::Yielded, "the run says something only to a yielded conversation");
        self.tally.nudged += 1;
        self.carry_on(peer, out);
    }

    /// Requests session closure; lower terminals must still be delivered before settlement.
    pub fn close(&mut self, now: Time, peer: Token, out: &mut Vec<Out>) {
        let settle = self.draw(self.script.settle);
        let Some(talk) = self.talks.get_mut(&peer) else {
            assert!(self.ended.contains(&peer), "a stale close names a conversation that ended");
            self.tally.stale += 1;
            return;
        };
        let conversation = talk.conversation;
        let in_flight = match talk.phase {
            Phase::Turning => true,
            Phase::Yielded | Phase::Requesting => false,
            // It withdraws its calls in flight and waits for them to return,
            // with no wake.
            Phase::Calling { pending, over: _ } => {
                talk.phase = Phase::Withdrawn { pending };
                for (call, of) in &self.calls {
                    if *of == peer {
                        out.push(Out::Event(Event::Withdraw { conversation, call: *call }));
                        self.tally.withdrawn += 1;
                    }
                }
                return;
            }
            Phase::Withdrawn { .. } | Phase::Closing { .. } => panic!("the run closes a conversation once"),
        };
        talk.phase = Phase::Closing { in_flight };
        self.wake(now.saturating_add(settle), peer, out);
    }

    /// The run's answer to the call `call`.
    pub fn returned(&mut self, now: Time, call: Token, result: &Returned, bill: u64, out: &mut Vec<Out>) {
        let peer = self.calls.remove(&call).expect("a return names a call in flight");
        let mid_delivery = self.deliver_calls.remove(&call);
        match result {
            Returned::HostAnswered(_) => self.tally.host_answered += 1,
            Returned::HostUnknown => self.tally.host_unknown += 1,
            Returned::HostTooLarge { .. } | Returned::HostReportedTooLarge | Returned::HostRejected(_) => {
                self.tally.host_rejected += 1;
            }
            Returned::Waited { .. } | Returned::Withheld => self.tally.waiting += 1,
            Returned::Crossed { .. } => self.tally.crossed_finishes += 1,
            Returned::Delivered(_) if mid_delivery => self.tally.delivered += 1,
            Returned::Accepted | Returned::Delivered(_) => self.tally.accepted += 1,
            Returned::Nothing(_) | Returned::DeliveryRefused(_) | Returned::DeliveryFailed { .. } => {
                self.tally.unpushed += 1;
            }
            Returned::Rejected { .. } => self.tally.rejected += 1,
            Returned::ChecksFailed { .. } | Returned::ChecksNotJudged { .. } => self.tally.checks_failed += 1,
            Returned::Stale => self.tally.moved += 1,
            Returned::Cancelled => self.tally.cancelled += 1,
            Returned::TimedOut => self.tally.timed_out += 1,
            Returned::Busy => self.tally.busy += 1,
            Returned::Answered { .. } => self.tally.answered += 1,
            Returned::Unanswered { .. } => self.tally.unanswered += 1,
            Returned::Refused { .. } => self.tally.ask_refused += 1,
        }
        let talk = self.talks.get_mut(&peer).expect("a conversation outlives its calls");
        talk.subtree_spent = talk.subtree_spent.checked_add(bill).expect("bounded child bill");
        out.push(Out::Event(Event::Priced {
            conversation: talk.conversation,
            own_spent: talk.spent.units,
            subtree_spent: talk.subtree_spent,
        }));
        let expires = talk.expires;
        let phase = talk.phase;
        if matches!(phase, Phase::Calling { pending: 1, .. } | Phase::Withdrawn { pending: 1 }) {
            self.tell(peer, *result == Returned::Withheld, out);
        }
        match phase {
            Phase::Calling { pending, over } if pending > 1 => {
                self.talks.get_mut(&peer).expect("a pending talk").phase = Phase::Calling { pending: pending - 1, over }
            }
            Phase::Withdrawn { pending } if pending > 1 => {
                self.talks.get_mut(&peer).expect("a pending talk").phase = Phase::Withdrawn { pending: pending - 1 }
            }
            // Its last call in flight returned.
            Phase::Calling { pending: _, over: _ } if *result == Returned::Withheld => {
                self.talks.get_mut(&peer).expect("withheld wait parks its conversation").phase = Phase::Yielded;
            }
            Phase::Calling { pending: _, over } => match over {
                Some(exhausted) => self.end(peer, End::Budget(exhausted), out),
                None if now >= expires => self.end(peer, End::Budget(Exhausted::Time), out),
                None if matches!(result, Returned::Waited { .. } | Returned::Crossed { .. }) => {
                    let talk = self.talks.get_mut(&peer).expect("a waiting main");
                    talk.phase = Phase::Yielded;
                    out.push(Out::Event(Event::Yielded {
                        held: None,
                        conversation: talk.conversation,
                        stop: Stop::EndTurn,
                        text: b"Waiting for a message."[..].into(),
                    }));
                    self.tally.yields += 1;
                    self.wake(expires, peer, out);
                }
                None => self.carry_on(peer, out),
            },
            Phase::Withdrawn { pending: _ } => {
                let settle = self.draw(self.script.settle);
                let talk = self.talks.get_mut(&peer).expect("a live conversation");
                talk.phase = Phase::Closing { in_flight: false };
                self.wake(now.saturating_add(settle), peer, out);
            }
            Phase::Requesting | Phase::Turning | Phase::Yielded | Phase::Closing { .. } => {
                panic!("a return comes while its call is in flight")
            }
        }
    }

    /// The wake numbered `wake` for `peer` has come.
    pub fn woken(&mut self, now: Time, peer: Token, wake: u64, out: &mut Vec<Out>) {
        let Some(talk) = self.talks.get_mut(&peer) else { return };
        if talk.wake != wake {
            return;
        }
        let (phase, expires) = (talk.phase, talk.expires);
        match phase {
            Phase::Turning if now >= expires => self.end(peer, End::Budget(Exhausted::Time), out),
            Phase::Turning => self.turn(peer, out),
            Phase::Yielded => {
                assert!(now >= expires, "a yielded conversation wakes only when it expires");
                self.end(peer, End::Budget(Exhausted::Time), out);
            }
            Phase::Requesting | Phase::Calling { .. } | Phase::Withdrawn { .. } => {
                unreachable!("a call in flight waits without a wake")
            }
            Phase::Closing { in_flight } => {
                if in_flight && self.rng.chance(self.script.races) {
                    self.spend(peer, out);
                    self.tally.races += 1;
                }
                self.end(peer, End::Closed, out);
            }
        }
    }

    /// A turn in flight completes; the script draws what comes next.
    fn turn(&mut self, peer: Token, out: &mut Vec<Out>) {
        self.spend(peer, out);
        let talk = self.talks.get(&peer).expect("a turn is of a live conversation");
        let over = overspent(&talk.budget, talk.spent);
        let (finish, agents, wait, deliver, host_tools) = (
            talk.finish,
            talk.families.agents && talk.choice == Choice::Auto,
            talk.wait && talk.choice == Choice::Auto,
            talk.deliver,
            !talk.host_tools.is_empty() && talk.choice == Choice::Auto,
        );
        let roll = u32::try_from(self.rng.below(1000)).expect("below 1000");
        if let Some(park) = talk.park.filter(|park| *park != ParkTurn::Spent) {
            self.park_turn(peer, park, out);
            return;
        }
        if talk.choice == Choice::Answering && roll >= self.script.faults {
            let conversation = talk.conversation;
            self.tell(peer, false, out);
            self.talks.get_mut(&peer).expect("final answer is still live").phase = Phase::Yielded;
            out.push(Out::Event(Event::Yielded {
                held: None,
                conversation,
                stop: Stop::Budget,
                text: b"Here is what I found before my share ended.".as_slice().into(),
            }));
            self.tally.yields += 1;
            return;
        }

        let Script { faults, finishes, asks, host_calls, deliveries, waits, yields, .. } = self.script;
        let finishing = faults.saturating_add(finishes);
        let asking = finishing.saturating_add(asks);
        let hosting = asking.saturating_add(host_calls);
        let delivering = hosting.saturating_add(deliveries);
        let waiting = delivering.saturating_add(waits);
        if roll < faults {
            let fault = if self.rng.chance(500) {
                Fault::Provider
            } else {
                Fault::Completion {
                    failure: smith_domain_run::CompletionFailure::Limit {
                        which: smith_domain_run::Limit::History,
                        bound: 65_536,
                    },
                    evidence: smith_domain_run::CompletionEvidence::Unsent,
                    model: 0,
                    attempts: 0,
                    report: smith_domain_run::Report::none(),
                }
            };
            self.tally.faults += 1;
            self.end(peer, End::Fault(fault), out);
        } else if roll < finishing && finish {
            self.finish(peer, over, out);
        } else if roll >= finishing && roll < asking && agents && over.is_none() {
            self.ask(peer, out);
        } else if roll >= asking && roll < hosting && host_tools && over.is_none() {
            self.host_call(peer, out);
        } else if roll >= hosting && roll < delivering && deliver && over.is_none() {
            self.deliver(peer, out);
        } else if roll >= delivering && roll < waiting && wait && over.is_none() {
            self.call(peer, None, [Ask::Wait], out);
        } else if let Some(exhausted) = over {
            // Past its share with no call to settle: it ends.
            self.tally.ceilings += 1;
            self.end(peer, End::Budget(exhausted), out);
        } else if roll < waiting.saturating_add(yields) || roll < finishing {
            let stop = if self.rng.chance(self.script.odd_stops) {
                match self.rng.below(3) {
                    0 => Stop::MaxTokens,
                    1 => Stop::Refusal,
                    _ => Stop::NoCalls,
                }
            } else {
                Stop::EndTurn
            };
            self.tell(peer, false, out);
            let talk = self.talks.get_mut(&peer).expect("a turn is of a live conversation");
            talk.phase = Phase::Yielded;
            let (conversation, expires) = (talk.conversation, talk.expires);
            out.push(Out::Event(Event::Yielded {
                held: None,
                conversation,
                stop,
                text: b"I have looked into it."[..].into(),
            }));
            self.tally.yields += 1;
            self.wake(expires, peer, out);
        } else {
            self.carry_on(peer, out);
        }
    }

    fn park_turn(&mut self, peer: Token, park: ParkTurn, out: &mut Vec<Out>) {
        let talk = self.talks.get_mut(&peer).expect("a live park conversation");
        talk.park = Some(ParkTurn::Spent);
        out.push(Out::AnswerPart(talk.conversation));
        match park {
            ParkTurn::Wait => self.call(peer, None, [Ask::Wait], out),
            ParkTurn::HostSingle | ParkTurn::HostPair => {
                let (tool, effect) = &talk.host_tools[0];
                let ask = || Ask::Host {
                    tool: tool.clone(),
                    effect: *effect,
                    input: HostInput::attested(b"{}".as_slice().into()).expect("bounded object"),
                };
                let first = ask();
                let pair = (park == ParkTurn::HostPair).then(ask);
                self.call(peer, None, std::iter::once(first).chain(pair), out);
            }
            ParkTurn::Delegate => {
                let ask = Ask::SubAgent {
                    brief: b"Look into the parser.".as_slice().into(),
                    families: Families { agents: false, ..talk.families },
                    llm: None,
                    share: smith_domain_run::Share::UNASKED,
                };
                // The scripted answer has a text block before its call.
                self.call_at(peer, None, 1, [ask], out);
            }
            // Its next completion must be held across the drain.
            ParkTurn::Child => self.carry_on(peer, out),
            ParkTurn::Spent | ParkTurn::Cut => unreachable!("a cut conversation takes no further turn"),
        }
    }

    /// The LLM calls `finish`, with an outcome drawn from the script.
    fn finish(&mut self, peer: Token, over: Option<Exhausted>, out: &mut Vec<Out>) {
        let outcome = self.outcome();
        self.tally.finishes += 1;
        let asks = [Ask::Finish { outcome }];
        self.call(peer, over, asks, out);
    }

    /// The LLM asks for sub-agents, as the script draws them: one, or several
    /// that may only look.
    fn ask(&mut self, peer: Token, out: &mut Vec<Out>) {
        let count = self.rng.between(1, u64::from(self.script.parallel.max(1)));
        let asks: Vec<Ask> = (0..count).map(|_| self.sub_agent(peer, count > 1)).collect();
        self.tally.asks += u32::try_from(count).expect("a few");
        self.call(peer, None, asks, out);
    }

    fn host_call(&mut self, peer: Token, out: &mut Vec<Out>) {
        let tools = &self.talks[&peer].host_tools;
        let index = usize::try_from(self.rng.below(tools.len() as u64)).expect("bounded declarations");
        let (tool, effect) = tools[index].clone();
        let input = HostInput::attested(b"{}".as_slice().into()).expect("bounded object");
        self.call(peer, None, [Ask::Host { tool, effect, input }], out);
    }

    fn deliver(&mut self, peer: Token, out: &mut Vec<Out>) {
        let change = Change {
            fields: Box::new([
                Field { name: b"title".as_slice().into(), value: b"Update".as_slice().into() },
                Field { name: b"body".as_slice().into(), value: b"The parser now passes.".as_slice().into() },
            ]),
        };
        self.call(peer, None, [Ask::Deliver { change }], out);
    }

    /// An ask for a sub-agent, as the script draws it: `read_only`, if it may
    /// only look.
    fn sub_agent(&mut self, peer: Token, read_only: bool) -> Ask {
        let own = self.talks[&peer].families;
        let bad = self.rng.chance(self.script.bad_asks);
        let mut families = Families { agents: self.rng.chance(500) && own.agents, ..own };
        if read_only {
            families.tools.modify = false;
            families.tools.shell = false;
        }
        let mut llm = if self.rng.chance(300) { Some(b"fake-2"[..].into()) } else { None };
        if bad {
            // More than it has, if it lacks anything and may want it; else an
            // unknown LLM.
            if read_only || (own.tools.shell && own.tools.modify) {
                llm = Some(b"fake-9"[..].into());
            } else {
                families.tools.shell = true;
                families.tools.modify = true;
            }
        }
        let share = if self.rng.chance(self.script.shares) {
            smith_domain_run::Share {
                turns: Some(u32::try_from(self.rng.between(1, 3)).expect("small")),
                time: Some(Duration::from_secs(self.rng.between(1, 4_000))),
            }
        } else {
            smith_domain_run::Share::UNASKED
        };
        let brief = b"Look into the parser, and say what you found."[..].into();
        Ask::SubAgent { brief, families, llm, share }
    }

    /// The LLM's turn called the run for `asks`, side by side, `over` its
    /// share if it went past it. Each call is due by the conversation's
    /// expiry.
    fn call(&mut self, peer: Token, over: Option<Exhausted>, asks: impl IntoIterator<Item = Ask>, out: &mut Vec<Out>) {
        self.call_at(peer, over, 0, asks, out);
    }

    fn call_at(
        &mut self,
        peer: Token,
        over: Option<Exhausted>,
        first_position: u32,
        asks: impl IntoIterator<Item = Ask>,
        out: &mut Vec<Out>,
    ) {
        let mut pending = 0;
        for ask in asks {
            let call = self.mint();
            if matches!(ask, Ask::Deliver { .. }) {
                self.deliver_calls.insert(call);
            }
            let talk = &self.talks[&peer];
            let (conversation, deadline) = (talk.conversation, talk.expires);
            self.calls.insert(call, peer);
            out.push(Out::Event(Event::Delegated {
                held: None,
                conversation,
                call,
                ask,
                deadline,
                name: smith_domain_run::CallName {
                    activation: 1,
                    completion: talk.spent.turns,
                    position: first_position + pending,
                },
            }));
            pending += 1;
        }
        let talk = self.talks.get_mut(&peer).expect("a live conversation calls");
        talk.phase = Phase::Calling { pending, over };
    }

    /// An outcome to declare, from any of four forms, that fits the host's
    /// charters or one that does not.
    fn outcome(&mut self) -> Declared {
        if self.script.reports > 0 && self.rng.chance(self.script.reports) {
            let good = self.rng.chance(self.script.good);
            return Declared::Report(Report {
                text: Box::new([]),
                fields: Box::new([Field {
                    name: b"source".as_slice().into(),
                    value: if good { b"README.md".as_slice().into() } else { Box::new([]) },
                }]),
            });
        }
        if self.script.failures > 0 && self.rng.chance(self.script.failures) {
            let good = self.rng.chance(self.script.good);
            return Declared::Failure(DeclaredFailure {
                reason: if good { b"Required access is unavailable.".as_slice().into() } else { Box::new([]) },
                fields: Box::new([Field {
                    name: b"cause".as_slice().into(),
                    value: b"missing-access".as_slice().into(),
                }]),
            });
        }
        let change = self.rng.chance(self.script.changes);
        let good = self.rng.chance(self.script.good);
        if change {
            let title = if good { b"Fix the parser"[..].into() } else { Box::default() };
            return Declared::Change(Change {
                fields: Box::new([
                    smith_domain_run::outcome::Field { name: b"title".as_slice().into(), value: title },
                    smith_domain_run::outcome::Field {
                        name: b"body".as_slice().into(),
                        value: b"It accepts tabs now."[..].into(),
                    },
                ]),
            });
        }
        let comment = |kind: &[u8], fields: &[&[u8]]| Item {
            kind: kind.into(),
            fields: fields.iter().map(|name| Field { name: (*name).into(), value: b"...".as_slice().into() }).collect(),
        };
        let (name, children): (&[u8], Box<[Item]>) = match (good, self.rng.below(3)) {
            (true, 0) => (b"approve", Box::new([])),
            (true, _) => {
                let count = self.rng.between(1, 3);
                (b"request-changes", (0..count).map(|_| comment(b"nit", &[b"path", b"body"])).collect())
            }
            (false, 0) => (b"reject", Box::new([])),
            (false, 1) => (b"request-changes", Box::new([])),
            (false, _) => (b"request-changes", Box::new([comment(b"praise", &[b"path"])])),
        };
        Declared::Verdict(Verdict {
            name: name.into(),
            text: b"See the comments."[..].into(),
            items: children,
            fields: Box::new([]),
        })
    }

    /// The LLM goes on: another turn, unless the share leaves no room for one.
    fn carry_on(&mut self, peer: Token, out: &mut Vec<Out>) {
        let talk = self.talks.get_mut(&peer).expect("a live conversation");
        if let Some(exhausted) = ceiling(&talk.budget, talk.spent) {
            self.tally.ceilings += 1;
            self.end(peer, End::Budget(exhausted), out);
            return;
        }
        // An old yielded deadline does not own this conversation while its
        // next unsent completion waits for the gate.
        talk.wake += 1;
        talk.phase = Phase::Requesting;
        out.push(Out::Permit { conversation: talk.conversation, peer });
    }

    /// Start only after the pure gate accepts; denial invents no usage.
    pub fn permitted(
        &mut self,
        now: Time,
        peer: Token,
        permit: smith_domain_run::CompletionPermit,
        out: &mut Vec<Out>,
    ) {
        // A prior Close owns its delayed settlement; an old queued
        // permission cannot revive it or invent a second terminal.
        let Some(talk) = self.talks.get(&peer) else {
            return;
        };
        if talk.phase != Phase::Requesting {
            return;
        }
        match permit {
            smith_domain_run::CompletionPermit::Denied(exhausted) => {
                self.end(peer, End::Budget(exhausted), out);
                return;
            }
            smith_domain_run::CompletionPermit::Closing => {
                self.end(peer, End::Closed, out);
                return;
            }
            smith_domain_run::CompletionPermit::Allowed => {}
            smith_domain_run::CompletionPermit::Final { note } => {
                drop(note);
                self.talks.get_mut(&peer).expect("a final main completion").choice = Choice::Finishing;
            }
            smith_domain_run::CompletionPermit::Held => return,
        }
        let latency = self.draw(self.script.turn);
        let talk = self.talks.get_mut(&peer).expect("a live admitted conversation");
        if let Some(allowance) = talk.final_allowance {
            let remaining_turns = talk.budget.turns.saturating_sub(talk.spent.turns);
            if remaining_turns <= 1 || talk.expires.saturating_since(now) <= allowance {
                talk.choice = Choice::Answering;
            }
        }
        talk.phase = Phase::Turning;
        let at = now.saturating_add(latency).min(talk.expires);
        self.wake(at, peer, out);
    }

    fn spend(&mut self, peer: Token, out: &mut Vec<Out>) {
        let Script { input, output, cache, .. } = self.script;
        let mut spend = Spend {
            units: 0,
            turns: 1,
            input: Some(self.rng.between(1, input)),
            output: Some(self.rng.between(1, output)),
            cache_read: Some(self.rng.below(cache.saturating_add(1))),
            cache_write: Some(self.rng.below(cache.saturating_add(1))),
            reasoning: None,
        };
        spend.units = match self.script.prices {
            Some(prices) => scripted_price(prices, spend),
            None => spend.input.expect("scripted input is reported"),
        };
        let talk = self.talks.get_mut(&peer).expect("a live conversation spends");
        talk.spent = talk.spent.accumulate(spend).expect("bounded scripted usage");
        self.spent = self.spent.accumulate(spend).expect("bounded scripted usage");
        talk.subtree_spent = talk.subtree_spent.checked_add(spend.units).expect("bounded fixture bill");
        self.tally.turns += 1;
        out.push(Out::Event(Event::Priced {
            conversation: talk.conversation,
            own_spent: talk.spent.units,
            subtree_spent: talk.subtree_spent,
        }));
        out.push(Out::Event(Event::Used { conversation: talk.conversation, spend }));
    }

    fn tell(&mut self, peer: Token, withheld: bool, out: &mut Vec<Out>) {
        let talk = self.talks.get_mut(&peer).expect("a settled live talk");
        if talk.park == Some(ParkTurn::Cut)
            || (!self.tell_turns && talk.park.is_none())
            || talk.told >= talk.spent.turns
        {
            return;
        }
        talk.told += 1;
        let record =
            if talk.park.is_some() && withheld { Self::WITHHELD_WAIT_RECORD } else { Token::new(u64::from(talk.told)) };
        out.push(Out::Event(Event::Turn {
            conversation: talk.conversation,
            record,
            sequence: talk.told,
            opens_window: talk.told == 1,
        }));
    }

    fn end(&mut self, peer: Token, end: End, out: &mut Vec<Out>) {
        let talk = self.talks.remove(&peer).expect("a conversation ends once");
        self.ended.insert(peer);
        if end == End::Closed {
            self.tally.closed += 1;
        }
        if end == End::Budget(Exhausted::Time) {
            self.tally.expired += 1;
        }
        out.push(Out::Event(Event::Ended {
            conversation: talk.conversation,
            end,
            spend: talk.spent,
            detail: Box::default(),
        }));
    }

    /// Replaces `peer`'s wake with one at `at`.
    fn wake(&mut self, at: Time, peer: Token, out: &mut Vec<Out>) {
        let talk = self.talks.get_mut(&peer).expect("a live conversation is woken");
        talk.wake += 1;
        out.push(Out::Wake { at, peer, wake: talk.wake });
    }

    fn mint(&mut self) -> Token {
        self.serial += 1;
        Token::new(self.serial)
    }

    fn draw(&mut self, span: Span) -> Duration {
        span.draw(&mut self.rng)
    }
}

/// The part of `budget` that leaves no room to start another turn after
/// `spent`: no turn, input or output left.
fn ceiling(budget: &Budget, spent: Spend) -> Option<Exhausted> {
    if spent.turns >= budget.turns {
        Some(Exhausted::Turns)
    } else if spent.units >= budget.spend {
        Some(Exhausted::Spend)
    } else {
        None
    }
}

/// The first part of `budget` that `spent` has gone past, if any.
fn overspent(budget: &Budget, spent: Spend) -> Option<Exhausted> {
    if spent.turns > budget.turns {
        Some(Exhausted::Turns)
    } else if spent.units > budget.spend {
        Some(Exhausted::Spend)
    } else {
        None
    }
}

// An outside bill oracle: raw callback counts at the injected rates, rounded once.
fn scripted_price(prices: smith_domain_run::Prices, spend: Spend) -> u64 {
    let numerator = u128::from(spend.input.expect("scripted input")) * u128::from(prices.input)
        + u128::from(spend.output.expect("scripted output")) * u128::from(prices.output)
        + u128::from(spend.cache_read.expect("scripted cache read")) * u128::from(prices.cached)
        + u128::from(spend.cache_write.expect("scripted cache write"))
            * u128::from(prices.cache_write.unwrap_or(prices.input));
    u64::try_from(numerator.div_ceil(u128::from(prices.unit))).expect("bounded scripted price")
}
