//! Outside expectations for document freshness and provisional stream prefixes.
//! Observations come from the scripted parent and watcher terminals, never the
//! child's state (`domain/engine/views.md`; `client/domain/contract/watches.md`, 1).
use jig_domain_views::{Call, End, Event, Follow, Limits, Request, TurnName, Window};
use skein_lib::{Time, Token, Wall};
use skein_world::domain::{Expectations, Judge, Referee as Harness};
use std::collections::{BTreeMap, BTreeSet};

/// A document made by the scripted owner after the named generation changed.
#[derive(Clone, Debug)]
pub struct Document {
    pub generation: u64,
    pub bytes: Vec<u8>,
}
#[derive(Debug)]
struct Watch {
    party: Token,
    subject: Token,
    window: Window,
    follow: Option<Follow>,
    making: bool,
    document_flight: bool,
    made: Option<u64>,
    last: Option<u64>,
    stream_flight: Option<(TurnName, u32)>,
    positions: BTreeMap<TurnName, u32>,
}
#[derive(Debug)]
enum Seen {
    Asked { watcher: Token, party: Token, subject: Token, window: Window, follow: Option<Follow> },
    Changed { subject: Token, generation: u64 },
    Made { watcher: Token, document: Document },
    MadeTerminal { watcher: Token },
    DocumentTaken { watcher: Token },
    StreamTaken { watcher: Token },
    Text { run: Token, turn: TurnName, offset: u32, text: Vec<u8>, call: Option<Call> },
    Called { run: Token, call: Call },
    Watching { watcher: Token },
    Make { watcher: Token, subject: Token, window: Window },
    Deliver { watcher: Token },
    Stream { watcher: Token, turn: TurnName, from: u32, to: u32, text: Vec<u8>, cut: bool, call: Option<Call> },
    Ended { watcher: Token, end: End },
    Refused { watcher: Token },
    Input,
}
#[derive(Debug, Default)]
struct Text {
    bytes: Vec<u8>,
    call: Option<Call>,
    beginning: u32,
    cut: bool,
}
#[derive(Debug)]
struct Checks {
    limits: Limits,
    asked: BTreeMap<Token, Watch>,
    open: BTreeMap<Token, Watch>,
    generations: BTreeMap<Token, u64>,
    text: BTreeMap<(Token, TurnName), Text>,
    deliveries: u64,
    ended: Vec<(Token, End)>,
}
impl Expectations for Checks {
    type Seen = Seen;
    type Name = Token;
    type Stimulus = ();
    #[expect(clippy::too_many_lines, reason = "each public observation checks one outside invariant")]
    fn observe(&mut self, seen: Seen, judge: &mut Judge<Token, ()>) {
        match seen {
            Seen::Asked { watcher, party, subject, window, follow } => {
                let mut positions = BTreeMap::new();
                if let Some(follow) = follow
                    && let Some(turn) = follow.turn
                {
                    positions.insert(turn, follow.offset);
                }
                judge.check(
                    self.asked
                        .insert(
                            watcher,
                            Watch {
                                party,
                                subject,
                                window,
                                follow,
                                making: false,
                                document_flight: false,
                                made: None,
                                last: None,
                                stream_flight: None,
                                positions,
                            },
                        )
                        .is_none(),
                    "unique admission request",
                );
            }
            Seen::Changed { subject, generation } => {
                self.generations.insert(subject, generation);
            }
            Seen::Watching { watcher } => {
                let Some(watch) = self.asked.remove(&watcher) else {
                    judge.fail("parent admitted this watch");
                    return;
                };
                judge.check(self.open.insert(watcher, watch).is_none(), "unique open watch");
                judge.check(
                    self.open.len() <= skein_lib::length::usize_of(self.limits.watchers),
                    "global watch capacity",
                );
                let mut parties = BTreeMap::<Token, u32>::new();
                let mut runs = BTreeSet::new();
                for watch in self.open.values() {
                    *parties.entry(watch.party).or_default() += 1;
                    if let Some(follow) = watch.follow {
                        runs.insert(follow.run);
                    }
                }
                judge.check(
                    parties.values().all(|count| *count <= self.limits.watchers_per_party),
                    "party watch capacity",
                );
                judge.check(
                    runs.len() <= skein_lib::length::usize_of(self.limits.watchers),
                    "followed runs are bounded by open watches, independently of retained-run admission",
                );
            }
            Seen::Make { watcher, subject, window } => {
                let Some(watch) = self.open.get_mut(&watcher) else {
                    judge.fail("open watch");
                    return;
                };
                judge.check(watch.subject == subject, "subject echoed");
                judge.check(watch.window == window, "window echoed");
                judge.check(!watch.document_flight && !watch.making, "one construction or document in flight");
                watch.making = true;
            }
            Seen::Made { watcher, document } => {
                let Some(watch) = self.open.get_mut(&watcher) else {
                    judge.fail("open watch");
                    return;
                };
                judge.check(watch.making, "owner was asked to make");
                judge.check(
                    document.bytes.len() <= skein_lib::length::usize_of(watch.window.rows),
                    "document respects its window",
                );
                judge.check(
                    document.generation == *self.generations.get(&watch.subject).unwrap_or(&0),
                    "owner made the current state",
                );
                watch.made = Some(document.generation);
            }
            Seen::MadeTerminal { watcher } => {
                let Some(watch) = self.open.get_mut(&watcher) else {
                    judge.fail("open watch");
                    return;
                };
                judge.check(watch.making, "outstanding construction");
                watch.making = false;
            }
            Seen::Deliver { watcher } => {
                let Some(watch) = self.open.get_mut(&watcher) else {
                    judge.fail("open watch");
                    return;
                };
                judge.check(!watch.document_flight && !watch.making, "one document in flight");
                let Some(made) = watch.made.take() else {
                    judge.fail("owner made a document");
                    return;
                };
                watch.last = Some(made);
                watch.document_flight = true;
                self.deliveries += 1;
            }
            Seen::DocumentTaken { watcher } => {
                let Some(watch) = self.open.get_mut(&watcher) else {
                    judge.fail("open watch");
                    return;
                };
                judge.check(watch.document_flight, "document terminal has its flight");
                watch.document_flight = false;
            }
            Seen::Text { run, turn, offset, text, call } => {
                let known = self.text.contains_key(&(run, turn));
                let source = self.text.entry((run, turn)).or_default();
                let offset_index = skein_lib::length::usize_of(offset);
                if offset_index > source.bytes.len() {
                    source.beginning = offset;
                    source.cut |= known;
                    source.bytes.resize(offset_index, 0);
                } else {
                    judge.check(
                        source.bytes.get(offset_index..) == text.get(..source.bytes.len() - offset_index),
                        "repeated host prefixes agree",
                    );
                }
                source.bytes.truncate(offset_index);
                source.bytes.extend_from_slice(&text);
                let Ok(end) = u32::try_from(source.bytes.len()) else {
                    judge.fail("source length");
                    return;
                };
                let beginning = end.saturating_sub(self.limits.text_bytes);
                source.cut |= beginning > source.beginning;
                source.beginning = source.beginning.max(beginning);
                if let Some(call) = call {
                    let Some(call) = observed_call(call, source.call.as_ref(), judge) else {
                        return;
                    };
                    source.call = Some(call);
                }
            }
            Seen::Called { run, call } => {
                if let Some((_, source)) = self.text.iter_mut().rfind(|((owner, _), _)| *owner == run) {
                    let Some(call) = observed_call(call, source.call.as_ref(), judge) else {
                        return;
                    };
                    source.call = Some(call);
                }
            }
            Seen::Stream { watcher, turn, from, to, text, cut, call } => {
                let Some(watch) = self.open.get_mut(&watcher) else {
                    judge.fail("open watch");
                    return;
                };
                judge.check(watch.stream_flight.is_none(), "one provisional stream in flight");
                let Some(follow) = watch.follow else {
                    judge.fail("watch follows this run");
                    return;
                };
                let Some(source) = self.text.get(&(follow.run, turn)) else {
                    judge.fail("host wrote this named turn");
                    return;
                };
                let requested = *watch.positions.get(&turn).unwrap_or(&0);
                let Ok(end) = u32::try_from(source.bytes.len()) else {
                    judge.fail("source length");
                    return;
                };
                let beginning = source.beginning;
                let position = if (beginning..=end).contains(&requested) { requested } else { 0 };
                if !cut {
                    judge.check(from == position, "each turn keeps its own offset");
                }
                judge.check(cut == (source.cut || from > position), "a gap or trimmed suffix marks the turn cut");
                let Ok(length) = u32::try_from(text.len()) else {
                    judge.fail("bounded text");
                    return;
                };
                judge.check(to.checked_sub(from) == Some(length), "absolute positions describe bytes");
                judge.check(
                    text.len() <= skein_lib::length::usize_of(self.limits.text_bytes),
                    "bounded retained suffix",
                );
                judge.check(
                    source.bytes.get(skein_lib::length::usize_of(from)..skein_lib::length::usize_of(to))
                        == Some(text.as_slice()),
                    "provisional bytes are a prefix-consistent source copy",
                );
                if let Some(call) = &call {
                    judge.check(
                        call.identity.id.len() + call.tool.len() + call.input.len()
                            <= skein_lib::length::usize_of(self.limits.text_bytes),
                        "bounded provisional call",
                    );
                }
                judge.check(call == source.call, "current call belongs to this turn");
                watch.stream_flight = Some((turn, to));
            }
            Seen::StreamTaken { watcher } => {
                let Some(watch) = self.open.get_mut(&watcher) else {
                    judge.fail("open watch");
                    return;
                };
                let Some((turn, to)) = watch.stream_flight.take() else {
                    judge.fail("stream terminal has its flight");
                    return;
                };
                watch.positions.insert(turn, to);
            }
            Seen::Ended { watcher, end } => {
                let Some(watch) = self.open.remove(&watcher) else {
                    judge.fail("one end per admitted watch");
                    return;
                };
                judge.check(
                    !watch.document_flight && !watch.making && watch.stream_flight.is_none(),
                    "end follows every outstanding terminal",
                );
                self.ended.push((watcher, end));
            }
            Seen::Input => judge.fail("input has separate unit stories; this world scripts text and made calls"),
            Seen::Refused { watcher } => {
                judge.check(!self.open.contains_key(&watcher), "refusal opens nothing");
                judge.check(self.asked.remove(&watcher).is_some(), "refused admission was asked");
            }
        }
    }
}

/// The world's referee, using skein's observation harness.
#[derive(Debug)]
pub struct Referee {
    harness: Harness<Checks>,
}
impl Default for Referee {
    fn default() -> Self {
        Self::new(crate::world::LIMITS)
    }
}
impl Referee {
    #[must_use]
    pub fn new(limits: Limits) -> Self {
        Self {
            harness: Harness::new(Checks {
                limits,
                asked: BTreeMap::new(),
                open: BTreeMap::new(),
                generations: BTreeMap::new(),
                text: BTreeMap::new(),
                deliveries: 0,
                ended: Vec::new(),
            }),
        }
    }
    fn observe(&mut self, seen: Seen) {
        self.harness.observe(Time::ZERO, seen, &mut Vec::new());
    }
    pub fn changed(&mut self, subject: Token, generation: u64) {
        self.observe(Seen::Changed { subject, generation });
    }
    pub fn made(&mut self, watcher: Token, document: Document) {
        self.observe(Seen::Made { watcher, document });
    }
    #[expect(clippy::match_same_arms, reason = "each background event is explicitly outside the stream referee")]
    pub fn before(&mut self, event: &Event) {
        match event {
            Event::Watch { watcher, party, subject, window, follow } => self.observe(Seen::Asked {
                watcher: *watcher,
                party: *party,
                subject: *subject,
                window: *window,
                follow: *follow,
            }),
            Event::Made { watcher, .. } => self.observe(Seen::MadeTerminal { watcher: *watcher }),
            Event::Delivered { watcher } => self.observe(Seen::DocumentTaken { watcher: *watcher }),
            Event::StreamDelivered { watcher } => self.observe(Seen::StreamTaken { watcher: *watcher }),
            Event::Text { run, turn, offset, text, call } => self.observe(Seen::Text {
                run: *run,
                turn: *turn,
                offset: *offset,
                text: text.to_vec(),
                call: call.clone(),
            }),
            Event::Called { run, call, .. } => self.observe(Seen::Called { run: *run, call: call.clone() }),
            Event::Input { .. } => self.observe(Seen::Input),
            // Background changes are checked through the documents they cause, not the text stream.
            Event::BackgroundBegun { .. } => {}
            Event::BackgroundEnded { .. } => {}
            Event::BackgroundLost { .. } => {}
            Event::Changed { .. }
            | Event::WatchChanged { .. }
            | Event::Gone { .. }
            | Event::RunEnded { .. }
            | Event::CallEnded { .. }
            | Event::TurnCommitted { .. }
            | Event::EndWatch { .. } => {}
        }
    }
    pub fn saw(&mut self, requests: &[Request]) {
        for request in requests {
            let seen = match request {
                Request::Watching { watcher } => Seen::Watching { watcher: *watcher },
                Request::Make { watcher, subject, window } => {
                    Seen::Make { watcher: *watcher, subject: *subject, window: *window }
                }
                Request::Deliver { watcher } => Seen::Deliver { watcher: *watcher },
                Request::Stream { watcher, turn, from, to, text, cut, call, .. } => Seen::Stream {
                    watcher: *watcher,
                    turn: *turn,
                    from: *from,
                    to: *to,
                    text: text.to_vec(),
                    cut: *cut,
                    call: call.clone(),
                },
                Request::Ended { watcher, end } => Seen::Ended { watcher: *watcher, end: *end },
                Request::Refused { watcher, .. } => Seen::Refused { watcher: *watcher },
            };
            self.observe(seen);
        }
    }
    #[must_use]
    pub fn in_flight(&self, watcher: Token) -> bool {
        self.harness.expectations().open.get(&watcher).is_some_and(|watch| watch.document_flight)
    }
    #[must_use]
    pub fn stream_in_flight(&self, watcher: Token) -> bool {
        self.harness.expectations().open.get(&watcher).is_some_and(|watch| watch.stream_flight.is_some())
    }
    #[must_use]
    pub fn live(&self) -> usize {
        self.harness.expectations().open.len()
    }
    #[must_use]
    pub fn deliveries(&self) -> u64 {
        self.harness.expectations().deliveries
    }
    #[must_use]
    pub fn ended(&self) -> &[(Token, End)] {
        &self.harness.expectations().ended
    }
    #[must_use]
    pub fn open_names(&self) -> Vec<Token> {
        self.harness.expectations().open.keys().copied().collect()
    }
    #[must_use]
    pub fn open_subjects(&self) -> Vec<Token> {
        self.harness.expectations().open.values().map(|watch| watch.subject).collect()
    }
    pub fn check_holding(&self, seed: u64) -> Result<(), String> {
        self.harness.check_holding(seed)
    }
    pub fn assert_caught_up(&self) {
        if let Err(why) = self.check_caught_up() {
            panic!("{why}");
        }
    }
    pub fn check_caught_up(&self) -> Result<(), String> {
        let checks = self.harness.expectations();
        for watch in checks.open.values() {
            if watch.last != Some(*checks.generations.get(&watch.subject).unwrap_or(&0)) {
                return Err("last delivery follows the final subject change".into());
            }
        }
        Ok(())
    }
}

fn observed_call(mut call: Call, previous: Option<&Call>, judge: &mut Judge<Token, ()>) -> Option<Call> {
    call.began = Some(match previous {
        Some(previous) if previous.identity == call.identity => {
            let Some(began) = previous.began else {
                judge.fail("source first seen");
                return None;
            };
            began
        }
        Some(_) | None => Wall::EPOCH,
    });
    Some(call)
}
