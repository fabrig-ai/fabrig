//! The core and client joined through the clients' component and link
//! (client/domain/testing.md, 5). The component owns encoding and acknowledgements;
//! the session supplies clocks, transport faults and external observations.
use super::{
    component::Composition,
    engine::{Driver, Packet, held_event, now_event},
    truth::Truth,
};
use crate::harness::{ClientId, Observed};
use jig_client_domain::contract as client;
use jig_client_test_domain::{Event, Limits, Request};
use jig_domain_core as core;
use jig_domain_people as people;
use jig_test_domain as root;
use skein_lib::{Duration, List, Time, Wall};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
mod approval;
mod offers;
mod offline;
mod signing;

#[derive(Debug, PartialEq, Eq)]
pub enum Invalid {
    Shell,
    InternalPacket,
}

/// A terminal provider exchange, outside the keyed request table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInFailure {
    Refused(client::Refusal),
    SignedOut,
    Capacity,
}
#[derive(Debug)]
pub enum Incoming {
    Authenticated { client: ClientId, person: u64, expires: Wall },
    SignInAgain { client: ClientId, why: people::Again },
    SignInFailed { client: ClientId, failure: SignInFailure },
    Callback { client: ClientId, event: Event },
    SignedOut { client: ClientId, sign_in: u64 },
}
/// Opt-in external packet evidence, copied only after whole admission. Neither
/// list is reconstructed from a domain or used to decide an offer.
pub struct TaskOffers {
    pub source: skein_lib::List<core::acts::Offered>,
    pub native: skein_lib::List<client::Offered>,
    pub source_task: Box<core::documents::Task>,
    pub native_task: Box<client::Task>,
}

/// Both lists from the same whole admitted owner value.
pub struct CardOffers {
    /// The engine's unchanged supplied list.
    pub source: List<jig_domain_core::acts::Offered>,
    /// The receiving client's unchanged supplied list.
    pub native: List<client::Offered>,
}

/// Protocol queues owned outside the client and engine roots. Business decisions
/// remain in the engine; parked requests retain their complete shell values.
pub struct Session {
    pub driver: Driver,
    limits: Limits,
    component: Composition,
    source_tasks: BTreeMap<(ClientId, skein_lib::Token), Box<core::documents::Document>>,
    source_reads: BTreeMap<(ClientId, skein_lib::Token), core::reads::Answer>,
    truth: Truth,
    parked: BTreeMap<ClientId, Vec<Request>>,
    unsigned: BTreeSet<ClientId>,
    reloaded: BTreeSet<ClientId>,
    sign_in_again: BTreeMap<ClientId, people::Again>,
    sign_in_failures: BTreeMap<ClientId, SignInFailure>,
    callbacks: Vec<(ClientId, Event)>,
    sign_outs: BTreeMap<ClientId, VecDeque<u64>>,
    delayed: Vec<(ClientId, Event)>,
    delay_until: Option<Time>,
    lost_answers: BTreeSet<(ClientId, skein_lib::Token)>,
    lost_final_answers: u64,
    offline_until: Option<Time>,
    source_events: Vec<root::Event>,
    scheduled_sources: Vec<(Time, root::Event)>,
    stopped_seen: bool,
    lifecycle: Vec<Observed>,
    task_offers: Option<BTreeMap<(ClientId, u64), TaskOffers>>,
    card_offers: Option<BTreeMap<(ClientId, client::ObjectKey), CardOffers>>,
    stream_heartbeat: Option<Duration>,
    stream_due: BTreeMap<ClientId, Time>,
}
impl Session {
    #[cfg(test)]
    pub(super) fn transcript_text_limit(&mut self, bytes: u32) {
        self.limits.client.domain.text = bytes;
        self.limits.client.domain.long_text = bytes;
        self.limits.client.domain.turn_text = bytes;
        self.limits.client.domain.turn_bytes = bytes;
        self.component.receiving(self.limits.client.domain);
    }

    #[must_use]
    pub fn new(driver: Driver, limits: Limits, _codec: jig_protocol_transcript::Limits) -> Self {
        let truth = Truth::seen(&driver.world.store.rows);
        let component = Composition::new(&driver, limits.client.domain);
        Self {
            driver,
            component,
            limits,
            source_tasks: BTreeMap::new(),
            source_reads: BTreeMap::new(),
            truth,
            parked: BTreeMap::new(),
            unsigned: BTreeSet::new(),
            reloaded: BTreeSet::new(),
            sign_in_again: BTreeMap::new(),
            sign_in_failures: BTreeMap::new(),
            callbacks: Vec::new(),
            sign_outs: BTreeMap::new(),
            delayed: Vec::new(),
            delay_until: None,
            lost_answers: BTreeSet::new(),
            lost_final_answers: 0,
            offline_until: None,
            source_events: Vec::new(),
            scheduled_sources: Vec::new(),
            stopped_seen: false,
            lifecycle: Vec::new(),
            task_offers: None,
            card_offers: None,
            stream_heartbeat: None,
            stream_due: BTreeMap::new(),
        }
    }

    /// Actual final callbacks removed at the lost connection door, not scheduled faults.
    #[must_use]
    pub fn lost_final_answers(&self) -> u64 {
        self.lost_final_answers
    }

    /// Capture only card offers when a story asserts no whole Task offer packet.
    pub fn capture_card_offers(&mut self) {
        self.task_offers = None;
        self.card_offers = Some(BTreeMap::new());
    }

    /// Enable latest whole Task packet evidence for a public journey. Ordinary
    /// worlds keep this off and allocate no copies of the offered lists.
    pub fn capture_task_offers(&mut self) {
        self.task_offers = Some(BTreeMap::new());
        self.card_offers = Some(BTreeMap::new());
    }

    /// Supply the protocol stream's comment interval (protocol/client/wire.md, 2).
    /// Its two-span tolerance must fit the client's configured silence timeout
    /// (client/domain/client/watches.md, 1); neither configured duration is changed.
    pub fn stream_heartbeat(&mut self, span: Duration) {
        assert!(span != Duration::ZERO && span.as_nanos() <= self.limits.client.domain.heartbeat.as_nanos() / 2);
        self.stream_heartbeat = Some(span);
    }

    /// The source and receiving lists from the same admitted original packet.
    #[must_use]
    pub fn task_offers(&self, client: ClientId, task: u64) -> Option<&TaskOffers> {
        self.task_offers.as_ref()?.get(&(client, task))
    }

    /// Original engine and receiving offered lists for an admitted card read.
    #[must_use]
    pub fn card_offers(&self, client: ClientId, key: client::ObjectKey) -> Option<&CardOffers> {
        self.card_offers.as_ref()?.get(&(client, key))
    }

    /// Keys of the original admitted card packets for an external observer.
    #[must_use]
    pub fn card_offer_keys(&self, client: ClientId) -> Vec<client::ObjectKey> {
        self.card_offers.as_ref().map_or_else(Vec::new, |rows| {
            rows.keys().filter_map(|(owner, key)| if *owner == client { Some(*key) } else { None }).collect()
        })
    }

    /// Start with an externally supplied identity and genuine configured Hello.
    pub fn bind(&mut self, client: ClientId, party: u64, identity: people::Identity, now: Time, wall: Wall) {
        self.stopping().expect("whole original stopped routes");
        if self.driver.transport.is_bound(client) {
            self.detach(client, now, wall);
            self.driver.transport.replace_identity(client, party, identity);
        } else {
            self.driver.transport.bind(client, party, identity);
        }
        self.hello(client);
        self.sign_in(client, now, wall);
    }

    /// Bind a client whose protocol has no authenticated secret. Identity is
    /// retained for the provider exchange; it does not create a core session
    /// (protocol/client/README.md, section 5 and protocol/client/sign-in.md).
    pub fn bind_unsigned(&mut self, client: ClientId, party: u64, identity: people::Identity, now: Time, wall: Wall) {
        self.stopping().expect("whole original stopped routes");
        if self.driver.transport.is_bound(client) {
            self.detach(client, now, wall);
            self.driver.transport.replace_identity(client, party, identity);
        } else {
            self.driver.transport.bind(client, party, identity);
        }
        self.unsigned.insert(client);
        self.hello(client);
    }

    fn drop_stream_me(&mut self) {
        for client in self.driver.transport.clients() {
            if self.driver.transport.sign_in(client).is_some()
                && !self.callbacks.iter().any(|(owner, event)| {
                    *owner == client
                        && matches!(event, Event::Client { event: jig_client::Event::Up {
                    up: jig_client::Up::WatchEnded { watch, .. }
                } } if *watch == skein_lib::Token::new(0))
                })
            {
                self.callbacks.push((
                    client,
                    crate::test::up(jig_client::Up::WatchEnded {
                        watch: skein_lib::Token::new(0),
                        end: client::WatchEnd::Dropped,
                    }),
                ));
            }
        }
    }

    /// A fresh root receives genuine stream negotiation and recreates its own
    /// reads/watches. Existing authentication remains the owner's actual session.
    pub fn reload(&mut self, client: ClientId, now: Time, wall: Wall) {
        self.detach(client, now, wall);
        if self.driver.transport.sign_in(client).is_some() {
            self.reloaded.insert(client);
            self.callbacks.push((client, crate::test::up(jig_client::Up::SignedIn)));
        }
        self.hello(client);
    }

    /// Replace the layout verdict independently of core business configuration and Me.
    pub fn set_served(&mut self, served: bool) {
        self.driver.transport.set_served(served);
        for client in self.driver.transport.clients() {
            self.hello(client);
        }
    }

    /// Supply external source events at declared world times. This ordinary
    /// transport owns delivery; the real core decides each outcome.
    pub fn sources_at(&mut self, mut sources: Vec<(Time, root::Event)>) {
        self.scheduled_sources.append(&mut sources);
        self.scheduled_sources.sort_by_key(|(at, _)| *at);
    }

    #[must_use]
    pub fn next_due(&self) -> Option<Time> {
        let due = if self.callbacks.is_empty() {
            if self.driver.world.stopped {
                if self.stopped_seen { None } else { Some(Time::ZERO) }
            } else if let Some(until) = self.offline_until {
                Some(until)
            } else {
                let heartbeat = if self.delay_until.is_none() { self.stream_due.values().copied().min() } else { None };
                [self.driver.next_due(), self.component.next_deadline(), self.delay_until, heartbeat]
                    .into_iter()
                    .flatten()
                    .min()
            }
        } else {
            Some(Time::ZERO)
        };
        let source = if self.driver.world.stopped || self.offline_until.is_some() {
            None
        } else {
            self.scheduled_sources.first().map(|(at, _)| *at)
        };
        [due, source].into_iter().flatten().min()
    }

    fn hello(&mut self, client: ClientId) {
        self.stopping().expect("whole original stopped routes");
        let value = (client, crate::test::up(self.driver.transport.hello()));
        if self.offline() {
            self.delayed.push(value);
        } else {
            self.callbacks.push(value);
            self.component.open_stream(client);
        }
    }

    fn source(&mut self, now: Time, wall: Wall, event: root::Event) {
        if self.offline() {
            self.source_events.push(event);
        } else {
            self.driver.send(now, wall, event);
        }
    }

    /// The fixture supplies the cold-root configuration and recovery deadline.
    /// Retained owner sessions and keyed answers remain in the actual store;
    /// every old protocol route and pending document flight is retired.
    /// # Errors
    /// Reports an original watch callback routing error.
    pub fn restart(&mut self, configuration: root::Config, now: Time, wall: Wall, until: Time) -> Result<(), Invalid> {
        self.keep_reload_bootstrap();
        self.delayed.clear();
        self.delay_until = None;
        self.lost_answers.clear();
        self.source_events.clear();
        let watches = self.driver.transport.watches();
        for watcher in &watches {
            let Incoming::Callback { client, event } = self.dropped(*watcher) else {
                return Err(Invalid::InternalPacket);
            };
            self.callbacks.push((client, event));
        }
        self.drop_stream_me();
        for client in self.driver.transport.clients() {
            self.component.detach(client);
            self.driver.transport.detach(client);
        }
        self.driver.restart(configuration, now, wall);
        self.stopped_seen = false;
        for watcher in watches {
            self.driver.send(
                now,
                wall,
                root::Event::Engine(core::engine::In::Party(core::engine::party::In::Unwatch { watcher })),
            );
        }
        self.offline_until = Some(until);
        Ok(())
    }

    #[must_use]
    pub fn offline(&self) -> bool {
        self.offline_until.is_some() || self.driver.world.stopped
    }

    /// The existing world records the root's actual Stop request. Retire the
    /// failed connection once, without an answer, a Taken or a guessed reason.
    fn stopping(&mut self) -> Result<(), Invalid> {
        if !self.driver.world.stopped || self.stopped_seen {
            return Ok(());
        }
        self.callbacks.clear();
        self.delayed.clear();
        self.delay_until = None;
        self.lost_answers.clear();
        for watcher in self.driver.transport.watches() {
            let Incoming::Callback { client, event } = self.dropped(watcher) else {
                return Err(Invalid::InternalPacket);
            };
            self.callbacks.push((client, event));
        }
        self.drop_stream_me();
        for client in self.driver.transport.clients() {
            self.component.detach(client);
            self.driver.transport.detach(client);
        }
        self.stopped_seen = true;
        self.lifecycle.push(Observed::Reachable { live: false });
        Ok(())
    }

    fn recover(&mut self, now: Time, wall: Wall) -> Result<(), Invalid> {
        self.offline_until = None;
        for client in self.driver.transport.clients() {
            if self.reloaded.contains(&client) && self.driver.transport.sign_in(client).is_some() {
                self.callbacks.push((client, crate::test::up(jig_client::Up::SignedIn)));
            }
            self.hello(client);
        }
        if self.delay_until.is_none_or(|until| now >= until) {
            self.callbacks.append(&mut self.delayed);
        }
        for event in std::mem::take(&mut self.source_events) {
            self.driver.send(now, wall, event);
        }
        for (client, requests) in std::mem::take(&mut self.parked) {
            for request in requests {
                self.send(client, now, wall, request)?;
            }
        }
        Ok(())
    }

    /// Delay decoded link callbacks at the front boundary until the supplied deadline.
    pub fn delay(&mut self, until: Time) {
        self.delay_until = Some(self.delay_until.map_or(until, |old| old.max(until)));
        self.delayed.append(&mut self.callbacks);
    }

    /// Lose one exact final wire attempt after its actual answer was made; the
    /// owner still retains its key and independent durable observations.
    pub fn lose_answer(&mut self, client: ClientId, attempt: skein_lib::Token) {
        let final_for_attempt = |(owner, event): &(ClientId, Event)| {
            *owner == client
                && matches!(event, Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Answer { attempt: actual, envelope: skein_lib::RequestEnvelope::Final, .. } } } if *actual == attempt)
        };
        let before = self.callbacks.len().checked_add(self.delayed.len()).expect("finite callbacks");
        self.callbacks.retain(|event| !final_for_attempt(event));
        self.delayed.retain(|event| !final_for_attempt(event));
        if before == self.callbacks.len().checked_add(self.delayed.len()).expect("finite callbacks") {
            self.lost_answers.insert((client, attempt));
        }
    }

    /// Drop only the specified protocol watch, report that transport fact and
    /// close the actual owner watch without acknowledging its pending document.
    /// # Errors
    /// Returns a packet routing error without choosing an owner outcome.
    pub fn drop_watch(
        &mut self,
        client: ClientId,
        native: skein_lib::Token,
        now: Time,
        wall: Wall,
    ) -> Result<(), Invalid> {
        self.stopping()?;
        let Some(watcher) = self.driver.transport.watch_token(client, native) else { return Ok(()) };
        self.callbacks.retain(|(owner, event)| !(*owner == client && matches!(event,
            Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched { watch, .. } } } if *watch == native
        )));
        self.component.clock(now, wall);
        self.component
            .event(jig_protocol_engine_clients::Event::WatchEnded { watcher, why: jig_domain_views::End::Unwatched });
        self.pump(now, wall)?;
        for (owner, event) in &mut self.callbacks {
            if *owner == client
                && let Event::Client { event: jig_client::Event::Up { up: jig_client::Up::WatchEnded { watch, end } } } =
                    event
                && *watch == native
            {
                *end = client::WatchEnd::Dropped;
            }
        }
        self.driver.send(
            now,
            wall,
            root::Event::Engine(core::engine::In::Party(core::engine::party::In::Unwatch { watcher })),
        );
        Ok(())
    }

    /// # Errors
    /// Rejects an unsupported whole request. An absent authenticated session parks
    /// its original value without creating any owner route or changing its names.
    pub fn send(&mut self, client: ClientId, now: Time, wall: Wall, request: Request) -> Result<(), Invalid> {
        self.stopping()?;
        if self.offline() {
            self.disconnected(client, request);
            return Ok(());
        }
        let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request else {
            return Err(Invalid::Shell);
        };
        if self.driver.transport.sign_in(client).is_none() && !self.unsigned.contains(&client) {
            self.parked
                .entry(client)
                .or_default()
                .push(Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } });
            return Ok(());
        }
        if let jig_client::Down::Close { watch } = &down {
            self.callbacks.retain(|(owner, event)| !(*owner == client && matches!(event, Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched { watch: actual, .. } } } if actual == watch)));
        }
        self.component.clock(now, wall);
        self.component.send(client, down);
        self.pump(now, wall)
    }

    fn pump(&mut self, now: Time, wall: Wall) -> Result<(), Invalid> {
        for value in self.component.pump(&mut self.driver) {
            if let Incoming::Callback { client, event: Event::Client { event: jig_client::Event::Up { up } } } = &value
            {
                if let jig_client::Up::Watched {
                    watch,
                    event: client::WatchEvent::Document { value: client::Delivery::Task(_), .. },
                } = up
                    && let Some(source) = self.source_tasks.remove(&(*client, *watch))
                {
                    self.capture_task_packet(&source, &value);
                }
                if let jig_client::Up::ReadDone { read, .. } = up
                    && let Some(source) = self.source_reads.remove(&(*client, *read))
                {
                    offers::read(&mut self.card_offers, &source, &value);
                }
            }
            self.incoming(value, now, wall)?;
        }
        Ok(())
    }

    fn incoming(&mut self, value: Incoming, now: Time, wall: Wall) -> Result<(), Invalid> {
        match value {
            Incoming::Callback { client, event } => {
                if matches!(
                    event,
                    Event::Client {
                        event: jig_client::Event::Up {
                            up: jig_client::Up::Watched { .. } | jig_client::Up::WatchEnded { .. }
                        }
                    } | Event::First(jig_client_test_domain::first::Event::Watch { .. })
                ) {
                    self.stream_event(client, now);
                }
                if let Event::Client {
                    event:
                        jig_client::Event::Up {
                            up: jig_client::Up::Answer { attempt, envelope: skein_lib::RequestEnvelope::Final, .. },
                        },
                } = &event
                    && self.lost_answers.remove(&(client, *attempt))
                {
                    self.lost_final_answers += 1;
                    return Ok(());
                }
                if self.delay_until.is_some_and(|until| now < until) {
                    self.delayed.push((client, event));
                } else {
                    self.callbacks.push((client, event));
                }
            }
            Incoming::SignedOut { client, sign_in } => {
                self.callbacks.retain(|(owner, _)| *owner != client);
                self.delayed.retain(|(owner, _)| *owner != client);
                self.unsigned.insert(client);
                self.sign_outs.entry(client).or_default().push_back(sign_in);
                self.incoming(Incoming::Callback { client, event: Event::SignedOut }, now, wall)?;
            }
            Incoming::SignInAgain { client, why } => {
                self.sign_in_again.insert(client, why);
                if self.driver.transport.sign_in(client).is_none() {
                    self.unsigned.insert(client);
                }
            }
            Incoming::SignInFailed { client, failure } => {
                self.sign_in_failures.insert(client, failure);
                if self.driver.transport.sign_in(client).is_none() {
                    self.unsigned.insert(client);
                }
            }
            Incoming::Authenticated { client, .. } => {
                self.callbacks.push((client, crate::test::up(jig_client::Up::SignedIn)));
                self.unsigned.remove(&client);
                self.sign_in_again.remove(&client);
                self.sign_in_failures.remove(&client);
                if let Some(requests) = self.parked.remove(&client) {
                    for request in requests {
                        self.send(client, now, wall, request)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn dropped(&mut self, watcher: skein_lib::Token) -> Incoming {
        let route = self.driver.transport.end_watch(watcher).expect("live watch route");
        let event = match route.subject {
            super::transport::Watched::Jig(_) => {
                crate::test::up(jig_client::Up::WatchEnded { watch: route.native, end: client::WatchEnd::Dropped })
            }
            super::transport::Watched::Application { .. } => {
                Event::First(jig_client_test_domain::first::Event::Ended {
                    watch: route.native,
                    end: jig_client_test_domain::family::WatchEnd::Dropped,
                })
            }
        };
        Incoming::Callback { client: route.client, event }
    }

    fn stream_event(&mut self, client: ClientId, now: Time) {
        let Some(span) = self.stream_heartbeat else { return };
        self.stream_due.insert(client, now.saturating_add(span));
        for watcher in self.driver.transport.watches() {
            let Some(watch) = self.driver.transport.watch(watcher) else { continue };
            if watch.client != client {
                continue;
            }
            let event = match watch.subject {
                super::transport::Watched::Jig(_) => {
                    crate::test::up(jig_client::Up::Watched { watch: watch.native, event: client::WatchEvent::Alive })
                }
                super::transport::Watched::Application { .. } => {
                    Event::First(jig_client_test_domain::first::Event::Watch {
                        watch: watch.native,
                        event: jig_client_test_domain::family::WatchEvent::Alive,
                    })
                }
            };
            if self.delay_until.is_some_and(|until| now < until) {
                self.delayed.push((client, event));
            } else {
                self.callbacks.push((client, event));
            }
        }
    }

    fn capture_task_packet(&mut self, document: &core::documents::Document, value: &Incoming) {
        if let (
            Some(captured),
            core::documents::Document::Task(source),
            Incoming::Callback {
                client,
                event:
                    Event::Client {
                        event:
                            jig_client::Event::Up {
                                up:
                                    jig_client::Up::Watched {
                                        event:
                                            client::WatchEvent::Document { value: client::Delivery::Task(native), .. },
                                        ..
                                    },
                            },
                    },
            },
        ) = (&mut self.task_offers, document, value)
        {
            captured.insert(
                (*client, source.chip.number),
                TaskOffers {
                    source: source.acts.clone(),
                    native: native.acts.clone(),
                    source_task: source.clone(),
                    native_task: native.clone(),
                },
            );
        }
    }

    pub(super) fn held(&mut self, delivery: root::Delivery, now: Time, wall: Wall) -> Result<(), Invalid> {
        use jig_protocol_engine_clients::{Event as E, FromApplication};
        if self.task_offers.is_some()
            && let root::Delivery::Party(core::engine::party::Out::Delivery { watcher, document }) = &delivery
            && matches!(document.as_ref(), core::documents::Document::Task(_))
            && let Some(route) = self.driver.transport.watch(*watcher)
        {
            self.source_tasks.insert((route.client, route.native), document.clone());
        }
        match delivery {
            root::Delivery::Party(core::engine::party::Out::Read { reply, answer }) => {
                let token = reply.into_token();
                if self.card_offers.is_some()
                    && let Some(super::transport::Reply::Read { client, read, .. }) = self.driver.transport.reply(token)
                {
                    self.source_reads.insert((*client, *read), answer.clone());
                }
                self.driver.transport.take_reply(token);
                self.component.event(E::Read { reply: skein_lib::ReplyTo::new(token), answer });
            }
            root::Delivery::Party(core::engine::party::Out::Reply { to, reply }) => {
                self.component.reply(&mut self.driver, to, reply);
            }
            root::Delivery::Party(held) => {
                if let Some(event) = held_event(held) {
                    self.component.event(event);
                }
            }
            root::Delivery::Application { to, number, outcome } => {
                let token = to.into_token();
                self.driver.transport.take_reply(token);
                let to = skein_lib::ReplyTo::new(token);
                self.component.event(E::Application(FromApplication::Answered {
                    to,
                    family: number,
                    record: jig_client_test_protocol_wire::codec::outcome(&outcome),
                }));
            }
            root::Delivery::ApplicationRead { reply, number, answer } => {
                let token = reply.into_token();
                self.driver.transport.take_reply(token);
                let reply = skein_lib::ReplyTo::new(token);
                self.component.event(E::Application(FromApplication::Read {
                    reply,
                    family: number,
                    record: Some(jig_client_test_protocol_wire::codec::read_answer(&answer)),
                }));
            }
            root::Delivery::ApplicationDocument { watcher, number, document } => {
                self.component.event(E::Application(FromApplication::Delivery {
                    watcher,
                    family: number,
                    record: jig_client_test_protocol_wire::codec::document(&document),
                }));
            }
            root::Delivery::ProjectMade { .. } | root::Delivery::EngineApplication(_) => {}
            other @ (root::Delivery::Projection { .. }
            | root::Delivery::Message { .. }
            | root::Delivery::AssignedJob { .. }
            | root::Delivery::Link { .. }
            | root::Delivery::Host { .. }
            | root::Delivery::CallBusy { .. }
            | root::Delivery::CallAnswer { .. }
            | root::Delivery::Assigned { .. }
            | root::Delivery::Assemble(_)
            | root::Delivery::Hosting(_)
            | root::Delivery::System { .. }
            | root::Delivery::LostRead { .. }
            | root::Delivery::Store(_)
            | root::Delivery::Connector(..)
            | root::Delivery::Resume(_)
            | root::Delivery::ConnectorLoad { .. }
            | root::Delivery::Procedure { .. }) => return unrouted_delivery(&other),
        }
        self.pump(now, wall)
    }

    fn immediate(&mut self, value: core::engine::party::Out, now: Time, wall: Wall) -> Result<(), Invalid> {
        if let core::engine::party::Out::SignInRefused { to } = value {
            let token = to.into_token();
            self.driver.transport.take_reply(token);
            self.component
                .event(jig_protocol_engine_clients::Event::SignInRefused { to: skein_lib::ReplyTo::new(token) });
            return self.pump(now, wall);
        }
        if let Some(event) = now_event(value) {
            self.component.event(event);
        }
        self.pump(now, wall)
    }

    /// # Errors
    /// Reports an unimplemented actual carrier or whole receiving refusal. The
    /// loop reads only externally released peer packets, not private root state.
    pub fn poll(&mut self, now: Time, wall: Wall) -> Result<Vec<(ClientId, Event)>, Invalid> {
        self.stopping()?;
        self.component.clock(now, wall);
        if self.driver.world.stopped {
            return Ok(std::mem::take(&mut self.callbacks));
        }
        if let Some(until) = self.offline_until {
            if now < until {
                return Ok(std::mem::take(&mut self.callbacks));
            }
            self.recover(now, wall)?;
        }
        self.pump(now, wall)?;
        let ready = self.scheduled_sources.partition_point(|(at, _)| *at <= now);
        let sources: Vec<_> = self.scheduled_sources.drain(..ready).collect();
        for (_, event) in sources {
            self.source(now, wall, event);
        }
        if self.delay_until.is_some_and(|until| now >= until) {
            self.delay_until = None;
            self.callbacks.append(&mut self.delayed);
        }
        loop {
            let packets = self.driver.poll(now, wall);
            self.stopping()?;
            if self.driver.world.stopped {
                break;
            }
            if packets.is_empty() {
                break;
            }
            for packet in packets {
                match packet {
                    Packet::Held { delivery, .. } => self.held(*delivery, now, wall)?,
                    Packet::Immediate(value) => self.immediate(*value, now, wall)?,
                }
            }
        }
        self.stream_due.retain(|client, _| {
            self.driver
                .transport
                .watches()
                .iter()
                .any(|watcher| self.driver.transport.watch(*watcher).is_some_and(|watch| watch.client == *client))
        });
        if !self.driver.world.stopped && self.delay_until.is_none() {
            let due: Vec<_> =
                self.stream_due.iter().filter_map(|(client, at)| (*at <= now).then_some(*client)).collect();
            for client in due {
                self.stream_event(client, now);
            }
        }
        Ok(std::mem::take(&mut self.callbacks))
    }

    /// Drain complete applied store images before the shell consumes callbacks.
    /// No callback or request supplies the durability index or retained facts.
    pub fn observed(&mut self) -> Vec<Observed> {
        let mut values: Vec<_> =
            self.driver.snapshots().into_iter().flat_map(|snapshot| self.truth.applied(snapshot)).collect();
        values.append(&mut self.lifecycle);
        values
    }

    /// A sign-out answer belongs only to the session whose secret it carried.
    pub(super) fn delivers_sign_out(&mut self, client: ClientId) -> bool {
        let sign_in = self
            .sign_outs
            .get_mut(&client)
            .and_then(VecDeque::pop_front)
            .expect("sign-out callback retains its exchange");
        self.driver.transport.sign_in(client).is_none_or(|current| current == sign_in)
    }

    /// Detach old routes without acknowledging their pending documents or
    /// reusing their tokens. The client supplies new reads/watches after reload.
    pub fn detach(&mut self, client: ClientId, now: Time, wall: Wall) {
        self.component.clock(now, wall);
        self.component.detach(client);
        self.pump(now, wall).expect("detached component stream");
        self.stream_due.remove(&client);
        self.sign_outs.remove(&client);
        self.parked.remove(&client);
        self.callbacks.retain(|(owner, _)| *owner != client);
        self.delayed.retain(|(owner, _)| *owner != client);
        self.lost_answers.retain(|(owner, _)| *owner != client);
        for watcher in self.driver.transport.detach(client) {
            self.driver.send(
                now,
                wall,
                root::Event::Engine(core::engine::In::Party(core::engine::party::In::Unwatch { watcher })),
            );
        }
    }
}

fn unrouted_delivery(other: &root::Delivery) -> Result<(), Invalid> {
    assert!(!jig_core_kit::client_peer::ClientPeer::accepts(other), "all released peer variants are explicitly routed");
    Err(Invalid::InternalPacket)
}

#[cfg(test)]
impl Session {
    fn business_poll(&mut self, now: Time, wall: Wall) -> Result<Vec<(ClientId, Event)>, Invalid> {
        Ok(crate::joint::business_callbacks(self.poll(now, wall)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::joint::{take_signed_in, transport::Reply};
    use jig_core_kit::peers::Peers;
    use skein_lib::Token;

    fn session() -> (Session, Time, Wall) {
        configured_session(jig_test_profile::config(8455), Peers::new(Vec::new(), Vec::new()))
    }

    fn configured_session(configuration: root::Config, peers: Peers) -> (Session, Time, Wall) {
        session_with_limits(configuration, jig_test_profile::limits(), peers)
    }

    fn session_with_limits(
        configuration: root::Config,
        mut owner_limits: root::Limits,
        peers: Peers,
    ) -> (Session, Time, Wall) {
        let now = Time::from_nanos(17);
        let wall = Wall::from_nanos(1_000_000_000_000);
        owner_limits.core.tasks.batch = owner_limits.core.tasks.batch.max(owner_limits.core.authority.batch);
        for charter in &configuration.core.defaults.charters {
            let bytes = core::policy_owned_bytes(&charter.policy).expect("fixture run policy size");
            owner_limits.core.run_bytes =
                owner_limits.core.run_bytes.max(u32::try_from(bytes).expect("fixture run bound"));
        }
        let room = owner_limits.core.routes;
        let connectors = jig_test_connector::OUTPUTS_BOUND.checked_mul(2).expect("two fixture connectors");
        owner_limits.journal.writes =
            owner_limits.journal.writes.max(room.checked_add(connectors).expect("fixture writes"));
        let driver = Driver::new(configuration, owner_limits, peers, now, wall);
        let mut limits = crate::test::limits();
        limits.client.domain.turn_text = 4096;
        limits.client.domain.turn_bytes = 4096;
        limits.client.domain.rows = 32;
        limits.client.domain.projects = 64;
        limits.jig.roles = 64;
        limits.client.domain.text = 4096;
        limits.client.domain.long_text = 4096;
        limits.client.domain.document_bytes = 1_048_576;
        let codec = jig_protocol_transcript::Limits {
            smith: smith_transcript::v8::CEILINGS,
            bytes: 1_048_576,
            turn: client::TurnLimits { messages: 64, blocks: 16, text: 65_536, outcome: 65_536 },
        };
        (Session::new(driver, limits, codec), now, wall)
    }
    fn identity() -> people::Identity {
        people::Identity {
            key: people::IdentityKey { provider: 0, subject: 7_u64.to_be_bytes().into() },
            login: Box::from(b"login".as_slice()),
            name: Box::from(b"Person".as_slice()),
        }
    }
    fn frame(watch: Token) -> Request {
        Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down {
                down: jig_client::Down::Open {
                    watch,
                    subject: jig_client::Watchable::Jig(client::Subject::Me),
                    holds: None,
                },
            },
        }
    }

    #[test]
    fn the_joint_referee_catches_a_peer_dropping_an_actual_normal_delivery_acknowledgement() {
        let (mut session, now, wall) = session();
        let client = ClientId(0);
        let native = Token::new(19);
        session.bind(client, 1, identity(), now, wall);
        session.business_poll(now, wall).expect("actual sign-in");
        session.send(client, now, wall, frame(native)).expect("actual frame watch");
        let callbacks = session.business_poll(now, wall).expect("actual root delivery");
        assert!(callbacks.iter().any(|(owner, event)| *owner == client && matches!(event,
            Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched { watch, event: client::WatchEvent::Document { .. } } } } if *watch == native)));
        let watcher = session.driver.transport.watch_token(client, native).expect("original owner route");
        session.driver.referee.consumed(watcher);
        let acknowledgement = core::engine::party::In::Delivered { watcher };
        assert!(
            matches!(&acknowledgement, core::engine::party::In::Delivered { watcher: actual } if *actual == watcher)
        );
        assert_eq!(
            session.driver.referee.check(),
            Err(super::super::referee::MissingAcknowledgement(watcher)),
            "taking locally cannot stand in for the dropped root input"
        );
        session.driver.send(now, wall, root::Event::Engine(core::engine::In::Party(acknowledgement)));
        assert_eq!(session.driver.referee.check(), Ok(()));
    }

    #[test]
    fn a_closed_actual_watch_returns_its_terminal_before_the_same_native_watch_reopens() {
        let (mut session, now, wall) = session();
        let client = ClientId(0);
        session.bind(client, 1, identity(), now, wall);
        let _ = session.business_poll(now, wall).expect("actual authentication");
        let native = Token::new(19);
        session.send(client, now, wall, frame(native)).expect("actual owner watch");
        let original = session.driver.transport.watch_token(client, native).expect("original route");
        session
            .send(
                client,
                now,
                wall,
                Request::Unlinked {
                    request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Close { watch: native } },
                },
            )
            .expect("actual close");
        let mut callbacks = session.business_poll(now, wall).expect("discard late body and finish actual flight");
        callbacks.extend(session.business_poll(now, wall).expect("actual owning terminal"));
        assert!(
            matches!(callbacks.as_slice(), [(owner, Event::Client { event: jig_client::Event::Up { up: jig_client::Up::WatchEnded {
            watch, end: client::WatchEnd::Closed,
        } } })] if *owner == client && *watch == native)
        );
        assert!(session.driver.transport.watch(original).is_none());
        session.send(client, now, wall, frame(native)).expect("replacement actual watch");
        let replacement = session.driver.transport.watch_token(client, native).expect("replacement route");
        assert_ne!(replacement, original);
        let callbacks = session.business_poll(now, wall).expect("replacement body");
        assert!(
            matches!(callbacks.as_slice(), [(owner, Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched {
            watch, event: client::WatchEvent::Document { value: client::Delivery::Me(_), .. },
        } } })] if *owner == client && *watch == native)
        );
    }

    #[test]
    #[expect(clippy::too_many_lines, reason = "checks heartbeat and closure ownership across shared stream routes")]
    fn stream_comments_keep_each_open_watch_alive_without_recreating_closed_routes() {
        let (mut session, now, wall) = session();
        let client = ClientId(0);
        session.stream_heartbeat(Duration::from_millis(50));
        session.bind(client, 1, identity(), now, wall);
        let _ = session.business_poll(now, wall).expect("actual authentication");
        for watch in [Token::new(19), Token::new(u64::MAX)] {
            session.send(client, now, wall, frame(watch)).expect("actual owner watch");
        }
        let first = session.business_poll(now, wall).expect("actual Me packets");
        assert_eq!(
            first
                .iter()
                .filter(|(_, event)| matches!(
                    event,
                    Event::Client {
                        event: jig_client::Event::Up {
                            up: jig_client::Up::Watched {
                                event: client::WatchEvent::Document { value: client::Delivery::Me(_), .. },
                                ..
                            }
                        }
                    }
                ))
                .count(),
            2
        );
        let rows = session.driver.world.store.rows.clone();
        let applied = session.driver.world.store.applied;
        let commits = session.driver.world.commits.len();
        let due = now.saturating_add(Duration::from_millis(50));
        assert_eq!(session.next_due(), Some(due));
        assert!(
            session
                .business_poll(now.saturating_add(Duration::from_millis(49)), wall)
                .expect("quiet stream")
                .is_empty()
        );
        let mut comments = session.poll(due, wall).expect("actual quiet-stream comment");
        comments.retain(|(_, event)| !matches!(event, Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched { watch, .. } } } if *watch == Token::new(0)));
        assert_eq!(comments.len(), 2);
        assert!(comments.iter().all(|(owner, event)| *owner == client
            && matches!(
                event,
                Event::Client {
                    event: jig_client::Event::Up {
                        up: jig_client::Up::Watched { event: client::WatchEvent::Alive, .. }
                    }
                }
            )));
        let mut tokens: Vec<_> = comments
            .iter()
            .filter_map(|(_, event)| match event {
                Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched { watch, .. } } } => {
                    Some(*watch)
                }
                Event::Start { .. }
                | Event::Went { .. }
                | Event::Act { .. }
                | Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Answer { .. } } }
                | Event::Jig(_)
                | Event::First(_)
                | Event::SignedOut
                | Event::Client { .. } => None,
            })
            .collect();
        tokens.sort();
        assert_eq!(tokens, vec![Token::new(19), Token::new(u64::MAX)]);
        assert_eq!(session.driver.world.store.rows, rows);
        assert_eq!(session.driver.world.store.applied, applied);
        assert_eq!(session.driver.world.commits.len(), commits);
        assert!(
            session.driver.transport.taken(client, Token::new(19)).is_none(),
            "Alive did not ACK the normal flight"
        );
        session
            .send(
                client,
                due,
                wall,
                Request::Unlinked {
                    request: jig_client::UnlinkedRequest::Down {
                        down: jig_client::Down::Close { watch: Token::new(19) },
                    },
                },
            )
            .expect("close original watch");
        let _ = session.poll(due, wall).expect("original close");
        let next = due.saturating_add(Duration::from_millis(50));
        let mut comments = session.poll(next, wall).expect("remaining original route");
        comments.retain(|(_, event)| !matches!(event, Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched { watch, .. } } } if *watch == Token::new(0)));
        assert!(
            matches!(comments.as_slice(), [(owner, Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched {
            watch, event: client::WatchEvent::Alive,
        } } })] if *owner == client && *watch == Token::new(u64::MAX))
        );
        session.detach(client, next, wall);
        assert!(
            session
                .business_poll(next.saturating_add(Duration::from_millis(50)), wall)
                .expect("detached stream")
                .is_empty()
        );
        assert!(session.stream_due.is_empty());
    }

    #[test]
    fn real_provider_invalid_identity_is_retained_after_release_and_only_an_explicit_exchange_replaces_it() {
        invalid_identity_is_retained_until_an_explicit_exchange();
    }

    fn invalid_identity_is_retained_until_an_explicit_exchange() {
        let (mut session, now, wall) = session();
        let mut invalid = identity();
        invalid.key.subject = Box::new([]);
        session.bind_unsigned(ClientId(0), 1, invalid, now, wall);
        let _ = session.business_poll(now, wall).expect("actual Hello");
        session.sign_in(ClientId(0), now, wall);
        let captured = &session.driver.world.client_peer.as_ref().expect("actual external peer").delivered;
        assert!(captured.iter().any(|(_, value)| matches!(
            value,
            root::Delivery::Party(core::engine::party::Out::Reply {
                reply: people::Reply::Refused(people::Refusal::Limit { which: people::LimitKind::Identity }),
                ..
            })
        )));
        assert!(session.business_poll(now, wall).expect("provider refusal is a normal exchange terminal").is_empty());
        assert!(matches!(session.sign_in_failure(ClientId(0)), Some(SignInFailure::Capacity)));
        assert_eq!(session.driver.transport.sign_in(ClientId(0)), None);
        let applied = session.driver.world.store.applied;
        assert!(session.business_poll(now, wall).expect("no automatic retry").is_empty());
        assert_eq!(session.driver.world.store.applied, applied);
        assert!(session.sign_in_failure(ClientId(0)).is_some());
        // The explicit exchange resolves the owner seeded before sign-in,
        // despite the rejected identity's unused candidate number.
        session.driver.transport.replace_identity(ClientId(0), 1, identity());
        session.sign_in(ClientId(0), now, wall);
        assert!(session.driver.world.client_peer.as_ref().expect("actual external peer").delivered.iter().any(
            |(_, value)| matches!(
                value,
                root::Delivery::Party(core::engine::party::Out::Reply {
                    reply: people::Reply::SignedIn { person: 1, .. },
                    ..
                })
            )
        ));
        let callbacks =
            take_signed_in(ClientId(0), session.business_poll(now, wall).expect("explicit admitted provider exchange"));
        assert!(matches!(
            callbacks.as_slice(),
            [(
                ClientId(0),
                Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Served { served: true } } }
            )]
        ));
        assert!(session.driver.transport.sign_in(ClientId(0)).is_some());
        assert!(session.sign_in_failure(ClientId(0)).is_none());
    }

    #[test]
    fn immediate_provider_capacity_is_one_original_terminal_and_does_not_consume_another_reply_owner() {
        let (mut session, now, wall) = session();
        session.bind_unsigned(ClientId(0), 1, identity(), now, wall);
        let _ = session.business_poll(now, wall).expect("Hello");
        session.sign_in(ClientId(0), now, wall);
        let to = session
            .driver
            .transport
            .reply_tokens()
            .into_iter()
            .find(|token| matches!(session.driver.transport.reply(*token), Some(Reply::SignIn { .. })))
            .expect("component provider route");
        session.driver.world.client_peer.as_mut().expect("joint peer").delivered.clear();
        session
            .immediate(core::engine::party::Out::SignInRefused { to: skein_lib::ReplyTo::new(to) }, now, wall)
            .expect("actual capacity terminal");
        assert_eq!(session.sign_in_failure(ClientId(0)), Some(&SignInFailure::Capacity));
        assert!(session.driver.transport.reply(to).is_none());
        assert_eq!(session.driver.transport.sign_in(ClientId(0)), None);
        assert!(session.business_poll(now, wall).expect("no callback or retry").is_empty());
        session
            .immediate(core::engine::party::Out::SignInRefused { to: skein_lib::ReplyTo::new(to) }, now, wall)
            .expect("late terminal is already retired");
        let other = session.driver.transport.reply_to(Reply::SignOut { client: ClientId(0), sign_in: 1 }).into_token();
        assert_eq!(
            session.immediate(
                core::engine::party::Out::SignInRefused { to: skein_lib::ReplyTo::new(other) },
                now,
                wall
            ),
            Ok(())
        );
        assert!(session.driver.transport.reply(other).is_none());
    }

    #[test]
    fn requests_wait_for_authentication_independently_of_me_durability() {
        let (mut session, now, wall) = session();
        session.driver.world.cut = Some(jig_core_kit::world::Cut::Submitted(session.driver.world.store.applied + 1));
        session.bind(ClientId(0), 1, identity(), now, wall);
        let native = Token::new(u64::MAX);
        session.send(ClientId(0), now, wall, frame(native)).expect("original request parks");
        assert_eq!(session.driver.transport.watch_token(ClientId(0), native), None);
        let callbacks = session.business_poll(now, wall).expect("Hello is protocol-owned");
        assert_eq!(callbacks.len(), 1, "actual callbacks: {callbacks:?}");
        assert!(matches!(
            &callbacks[0],
            (
                ClientId(0),
                Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Served { served: true } } }
            )
        ));
        assert!(session.driver.withhold_completion().expect("actual authentication becomes durable").is_none());
        assert!(session.business_poll(now, wall).expect("completion withheld").is_empty());
        assert_eq!(session.observed(), vec![Observed::Durable { commit: session.driver.world.store.applied, at: now }]);
        assert!(session.observed().is_empty(), "one applied image is transferred once");
        session.driver.release_commits();
        let callbacks = take_signed_in(
            ClientId(0),
            session.business_poll(now, wall).expect("genuine session flushes original request"),
        );
        // The wire verdict arrives with the first Me, after the fixture's early verdict.
        let [
            (
                ClientId(0),
                Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Served { served: true } } },
            ),
            (client, event),
        ] = callbacks.as_slice()
        else {
            panic!("layout verdict and delivery: {callbacks:?}");
        };
        assert_eq!(*client, ClientId(0));
        let Event::Client {
            event:
                jig_client::Event::Up {
                    up:
                        jig_client::Up::Watched {
                            watch,
                            event: client::WatchEvent::Document { value: client::Delivery::Me(value), .. },
                        },
                },
        } = event
        else {
            panic!("actual whole Me")
        };
        assert_eq!(*watch, native);
        assert_eq!(value.party.number, 1);
        assert!(session.driver.transport.sign_in(ClientId(0)).is_some());
        assert!(session.business_poll(now, wall).expect("normal flight is still pending").is_empty());
        session.received(ClientId(0), now, wall, event);
        assert!(
            session.driver.transport.taken(ClientId(0), native).is_none(),
            "normal Taken was emitted once by the shell callback"
        );
    }

    #[test]
    fn real_protocol_loop_detaches_one_tabs_equal_tokens_and_discards_its_late_owner_callbacks() {
        let (mut session, now, wall) = session();
        session.bind(ClientId(0), 1, identity(), now, wall);
        session.bind(ClientId(1), 1, identity(), now, wall);
        let callbacks = session.business_poll(now, wall).expect("both genuine sign-ins");
        let callbacks = take_signed_in(ClientId(1), take_signed_in(ClientId(0), callbacks));
        assert_eq!(callbacks.len(), 2);
        let native = Token::new(9);
        for client in [ClientId(0), ClientId(1)] {
            session.send(client, now, wall, frame(native)).expect("original watch");
        }
        let first = session.driver.transport.watch_token(ClientId(0), native).expect("first route");
        let second = session.driver.transport.watch_token(ClientId(1), native).expect("second route");
        assert_ne!(first, second);
        session.detach(ClientId(0), now, wall);
        let callbacks = session.business_poll(now, wall).expect("old route cannot deliver late");
        assert_eq!(callbacks.len(), 1, "actual callbacks: {callbacks:?}");
        assert!(
            matches!(&callbacks[0], (ClientId(1), Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched { watch, event: client::WatchEvent::Document { value: client::Delivery::Me(_), .. } } } }) if *watch == native),
            "actual callbacks: {callbacks:?}"
        );
        assert!(session.driver.transport.watch(first).is_none());
        assert!(session.driver.transport.watch(second).is_some());
    }

    #[test]
    fn real_protocol_loop_keeps_an_actual_unknown_watch_terminal_separate_from_normal_document_acknowledgement() {
        let (mut session, now, wall) = session();
        session.bind(ClientId(0), 1, identity(), now, wall);
        session.business_poll(now, wall).expect("genuine authentication");
        let native = Token::new(9);
        session
            .send(
                ClientId(0),
                now,
                wall,
                Request::Unlinked {
                    request: jig_client::UnlinkedRequest::Down {
                        down: jig_client::Down::Open {
                            watch: native,
                            subject: jig_client::Watchable::Jig(client::Subject::Run {
                                task: u64::MAX,
                                turn: None,
                                offset: 0,
                            }),
                            holds: None,
                        },
                    },
                },
            )
            .expect("owner decides visibility");
        let callbacks = session.business_poll(now, wall).expect("actual volatile terminal");
        assert_eq!(callbacks.len(), 1, "actual callbacks: {callbacks:?}");
        assert!(
            matches!(&callbacks[0], (ClientId(0), Event::Client { event: jig_client::Event::Up { up: jig_client::Up::WatchEnded { watch, end: client::WatchEnd::Unknown } } }) if *watch == native),
            "actual callbacks: {callbacks:?}"
        );
        assert!(session.driver.transport.watch_token(ClientId(0), native).is_none());
        assert!(session.driver.transport.taken(ClientId(0), native).is_none());
    }
    #[test]
    fn a_reloaded_epoch_discards_old_me_and_preserves_routes() {
        let (mut session, now, wall) = session();
        for client in [ClientId(0), ClientId(1)] {
            session.bind(client, 1, identity(), now, wall);
        }
        let callbacks = session.business_poll(now, wall).expect("both real sessions");
        let callbacks = take_signed_in(ClientId(1), take_signed_in(ClientId(0), callbacks));
        assert_eq!(callbacks.len(), 2);
        let native = Token::new(9);
        for client in [ClientId(0), ClientId(1)] {
            session.send(client, now, wall, frame(native)).expect("actual Me watch");
        }
        let old = session.driver.transport.watch_token(ClientId(0), native).expect("old tab route");
        let sibling = session.driver.transport.watch_token(ClientId(1), native).expect("sibling route");
        let packets = session.driver.poll(now, wall);
        assert_eq!(packets.len(), 2, "both actual owner Frames are held at the peer");
        session.reload(ClientId(0), now, wall);
        assert_eq!(session.next_due(), Some(Time::ZERO));
        assert!(session.driver.transport.watch(old).is_none());
        assert!(session.driver.transport.watch(sibling).is_some());
        for packet in packets {
            let Packet::Held { delivery, .. } = packet else { panic!("real held Me") };
            session.held(*delivery, now, wall).expect("old route discarded without acknowledging");
        }
        session.send(ClientId(0), now, wall, frame(native)).expect("root supplies its new watch");
        let callbacks = take_signed_in(
            ClientId(0),
            session.business_poll(now, wall).expect("actual fresh Me plus untouched sibling"),
        );
        let reopened = session.driver.transport.watch_token(ClientId(0), native).expect("fresh route after hello");
        assert_ne!(old, reopened);
        assert_eq!(callbacks.len(), 3);
        assert!(matches!(
            &callbacks[0],
            (ClientId(0), Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Served { .. } } })
        ));
        let owners: Vec<_> = callbacks
            .iter()
            .filter_map(|(client, event)| {
                if matches!(
                    event,
                    Event::Client {
                        event: jig_client::Event::Up {
                            up: jig_client::Up::Watched {
                                event: client::WatchEvent::Document { value: client::Delivery::Me(_), .. },
                                ..
                            }
                        }
                    }
                ) {
                    Some(*client)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(owners, vec![ClientId(1), ClientId(0)]);
        assert_eq!(session.driver.transport.watch_token(ClientId(1), native), Some(sibling));
        assert!(session.driver.transport.taken(ClientId(0), native).is_none());
        assert!(session.driver.transport.taken(ClientId(0), native).is_none());
    }
    #[test]
    fn delayed_me_callbacks_preserve_the_document_until_its_deadline() {
        let (mut session, now, wall) = session();
        session.bind(ClientId(0), 1, identity(), now, wall);
        session.business_poll(now, wall).expect("actual authentication");
        let native = Token::new(9);
        session.send(ClientId(0), now, wall, frame(native)).expect("original Me watch");
        let until = Time::from_nanos(1000);
        session.delay(until);
        assert!(session.business_poll(now, wall).expect("owner packets delayed at protocol boundary").is_empty());
        assert_eq!(
            session
                .delayed
                .iter()
                .filter(|(_, event)| matches!(
                    event,
                    Event::Client {
                        event: jig_client::Event::Up {
                            up: jig_client::Up::Watched { event: client::WatchEvent::Document { .. }, .. }
                        }
                    }
                ))
                .count(),
            1
        );
        assert!(session.driver.transport.watch_token(ClientId(0), native).is_some());
        assert!(session.business_poll(Time::from_nanos(999), wall).expect("before supplied deadline").is_empty());
        let callbacks = session.business_poll(until, wall).expect("same whole actual Me released");
        assert_eq!(callbacks.len(), 1);
        assert!(
            matches!(&callbacks[0], (ClientId(0), Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched {
            watch, event: client::WatchEvent::Document { value: client::Delivery::Me(value), .. },
        } } }) if *watch == native && value.party.number == 1)
        );
        session.received(ClientId(0), until, wall, &callbacks[0].1);
        assert!(session.driver.transport.taken(ClientId(0), native).is_none());
        assert!(session.business_poll(until, wall).expect("no duplicate callback").is_empty());
    }

    #[test]
    fn dropping_a_watch_preserves_sibling_me_deliveries() {
        let (mut session, now, wall) = session();
        for client in [ClientId(0), ClientId(1)] {
            session.bind(client, 1, identity(), now, wall);
        }
        session.business_poll(now, wall).expect("actual independent sessions");
        let native = Token::new(9);
        for client in [ClientId(0), ClientId(1)] {
            session.send(client, now, wall, frame(native)).expect("real Me watches");
        }
        let dropped = session.driver.transport.watch_token(ClientId(0), native).expect("original route");
        let sibling =
            session.driver.transport.watch_token(ClientId(1), native).expect("independent equal native token");
        session.drop_watch(ClientId(0), native, now, wall).expect("actual external protocol drop");
        let callbacks = session.business_poll(now, wall).expect("late original Me is discarded");
        assert_eq!(callbacks.len(), 2);
        assert!(
            matches!(&callbacks[0], (ClientId(0), Event::Client { event: jig_client::Event::Up { up: jig_client::Up::WatchEnded { watch, end: client::WatchEnd::Dropped } } }) if *watch == native)
        );
        assert!(
            matches!(&callbacks[1], (ClientId(1), Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Watched { watch, event: client::WatchEvent::Document { value: client::Delivery::Me(_), .. } } } }) if *watch == native)
        );
        assert!(session.driver.transport.watch(dropped).is_none());
        assert!(session.driver.transport.watch(sibling).is_some());
        assert!(session.driver.transport.taken(ClientId(0), native).is_none());
        session.received(ClientId(1), now, wall, &callbacks[1].1);
        assert!(session.driver.transport.taken(ClientId(1), native).is_none());
    }

    #[test]
    fn a_failed_actual_commit_retires_old_flights_without_an_answer_and_parks_exact_retries_until_cold_restart() {
        let (mut session, now, wall) = session();
        session.bind(ClientId(0), 1, identity(), now, wall);
        session.business_poll(now, wall).expect("genuine authentication");
        let _ = session.observed();
        let native = Token::new(u64::MAX);
        session.send(ClientId(0), now, wall, frame(native)).expect("original Me watch");
        let watcher = session.driver.transport.watch_token(ClientId(0), native).expect("original route");
        let durable = session.driver.world.store.applied;
        let rows = session.driver.world.store.rows.clone();
        session
            .driver
            .world
            .store
            .fault(jig_core_kit::Fault::Fail { commit: durable.checked_add(1).expect("next actual transaction") });
        let key = [17; 16];
        let request = |attempt| Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down {
                down: jig_client::Down::Send {
                    attempt,
                    key,
                    request: jig_client::Ask::Jig(Box::new(client::Ask::Stop {
                        project: 1,
                        task: u64::MAX,
                        reason: jig_client::contract::Text::new(
                            Box::from(b"Stopped from the task card".as_slice()),
                            u32::MAX,
                        )
                        .expect("fixture reason fits"),
                    })),
                    value: None,
                },
            },
        };
        session.send(ClientId(0), now, wall, request(Token::new(31))).expect("actual owner submit");
        assert!(session.driver.world.stopped, "existing Failed completion stops the real root");
        let callbacks = session.business_poll(now, wall).expect("actual connection departure");
        assert!(
            matches!(callbacks.as_slice(), [(ClientId(0), Event::Client { event: jig_client::Event::Up { up: jig_client::Up::WatchEnded {
            watch, end: client::WatchEnd::Dropped } } })] if *watch == native)
        );
        assert!(session.driver.transport.watch(watcher).is_none());
        assert!(session.driver.transport.taken(ClientId(0), native).is_none());
        assert_eq!(session.driver.world.store.applied, durable);
        assert_eq!(session.driver.world.store.rows, rows);
        assert_eq!(session.observed(), vec![Observed::Reachable { live: false }]);
        assert!(session.business_poll(now, wall).expect("stopped root has no fabricated replies").is_empty());
        assert_eq!(session.observed().len(), 0);
        assert_eq!(session.next_due(), None);
        let retry = Token::new(32);
        session.send(ClientId(0), now, wall, request(retry)).expect("exact later attempt is parked");
        assert_eq!(session.parked.get(&ClientId(0)).expect("parked retry"), &[request(retry)]);
        assert!(session.business_poll(now, wall).expect("no timed fake recovery").is_empty());
        let until = now.saturating_add(skein_lib::Duration::from_secs(1));
        session.restart(jig_test_profile::config(8455), now, wall, until).expect("actual cold root");
        assert!(session.business_poll(now, wall).expect("supplied offline span").is_empty());
        let callbacks = session.business_poll(until, wall).expect("real restart and original retry");
        assert!(callbacks.iter().any(|(client, value)| *client == ClientId(0)
            && matches!(value, Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Answer { attempt, envelope: skein_lib::RequestEnvelope::Final, answer: Some(_), .. } } } if *attempt == retry)));
        assert!(matches!(
            callbacks.first(),
            Some((ClientId(0), Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Served { .. } } }))
        ));
        assert_eq!(
            session
                .observed()
                .iter()
                .filter(|value| matches!(value, Observed::Made { key: actual, .. } if *actual == key))
                .count(),
            1
        );
    }

    #[test]
    fn a_lost_actual_final_answer_replays_the_original_owner_key_without_a_second_durable_made_fact() {
        let (mut session, now, wall) = session();
        session.bind(ClientId(0), 1, identity(), now, wall);
        session.business_poll(now, wall).expect("genuine authentication");
        let _ = session.observed();
        let first = Token::new(31);
        let retry = Token::new(32);
        let key = [255; 16];
        let request = |attempt| Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down {
                down: jig_client::Down::Send {
                    attempt,
                    key,
                    request: jig_client::Ask::Jig(Box::new(client::Ask::Stop {
                        project: 1,
                        task: u64::MAX,
                        reason: jig_client::contract::Text::new(
                            Box::from(b"Stopped from the task card".as_slice()),
                            u32::MAX,
                        )
                        .expect("fixture reason fits"),
                    })),
                    value: None,
                },
            },
        };
        session.lose_answer(ClientId(0), first);
        session.send(ClientId(0), now, wall, request(first)).expect("owner receives whole original ask");
        assert!(session.business_poll(now, wall).expect("only original final callback is lost").is_empty());
        let made = session.observed();
        assert_eq!(
            made.iter()
                .filter(|value| matches!(value, Observed::Made { party: 1, key: actual, .. } if *actual == key))
                .count(),
            1
        );
        assert!(matches!(made.first(), Some(Observed::Durable { .. })));
        session.send(ClientId(0), now, wall, request(retry)).expect("new attempt retains original key");
        let callbacks = session.business_poll(now, wall).expect("actual owner replays retained whole answer");
        assert_eq!(callbacks.len(), 1);
        assert!(
            matches!(&callbacks[0], (ClientId(0), Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Answer { attempt, envelope: skein_lib::RequestEnvelope::Final, answer: Some(_), .. } } }) if *attempt == retry)
        );
        assert!(
            session
                .observed()
                .iter()
                .all(|value| !matches!(value, Observed::Made { key: actual, .. } if *actual == key))
        );
        assert!(session.business_poll(now, wall).expect("callback is consumed once").is_empty());
    }
    #[test]
    fn the_original_owner_sign_out_reply_waits_for_its_actual_commit_and_preserves_another_tabs_session() {
        let (mut session, now, wall) = session();
        for client in [ClientId(0), ClientId(1)] {
            session.bind(client, 1, identity(), now, wall);
        }
        session.business_poll(now, wall).expect("two genuine independent sessions");
        let first = session.driver.transport.sign_in(ClientId(0)).expect("first owner session");
        let sibling = session.driver.transport.sign_in(ClientId(1)).expect("sibling owner session");
        assert_ne!(first, sibling);
        session.driver.world.cut = Some(jig_core_kit::world::Cut::Submitted(session.driver.world.store.applied + 1));
        session.sign_out(ClientId(0), now, wall);
        assert!(session.driver.withhold_completion().expect("actual session erasure is durable").is_none());
        assert!(session.business_poll(now, wall).expect("withheld actual sign-out completion").is_empty());
        assert_eq!(session.driver.transport.sign_in(ClientId(0)), Some(first));
        session.driver.release_commits();
        let callbacks = session.business_poll(now, wall).expect("durable original sign-out reply");
        assert_eq!(callbacks.len(), 1);
        assert!(matches!(&callbacks[0], (ClientId(0), Event::SignedOut)));
        assert_eq!(session.driver.transport.sign_in(ClientId(0)), None);
        assert_eq!(session.driver.transport.sign_in(ClientId(1)), Some(sibling));
        assert!(session.driver.world.store.rows.values().all(|row| !matches!(row,
            root::Record::Core(core::Record::People(people::Stored::SignIn { number, .. })) if *number == first)));
        assert!(session.driver.world.store.rows.values().any(|row| matches!(row,
            root::Record::Core(core::Record::People(people::Stored::SignIn { number, .. })) if *number == sibling)));
    }

    #[test]
    fn cold_root_restart_parks_the_original_keyed_attempt_until_the_supplied_deadline_and_replays_one_durable_answer() {
        let (mut session, now, wall) = session();
        session.bind(ClientId(0), 1, identity(), now, wall);
        session.business_poll(now, wall).expect("genuine authentication");
        let sign_in = session.driver.transport.sign_in(ClientId(0));
        let _ = session.observed();
        let key = [211; 16];
        let request = |attempt| Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down {
                down: jig_client::Down::Send {
                    attempt,
                    key,
                    request: jig_client::Ask::Jig(Box::new(client::Ask::Stop {
                        project: 1,
                        task: u64::MAX,
                        reason: jig_client::contract::Text::new(
                            Box::from(b"Stopped from the task card".as_slice()),
                            u32::MAX,
                        )
                        .expect("fixture reason fits"),
                    })),
                    value: None,
                },
            },
        };
        let first = Token::new(311);
        session.send(ClientId(0), now, wall, request(first)).expect("actual original attempt");
        session.business_poll(now, wall).expect("first actual answer");
        let made = session.observed();
        assert_eq!(
            made.iter().filter(|value| matches!(value, Observed::Made { key: actual, .. } if *actual == key)).count(),
            1
        );
        let until = now.saturating_add(skein_lib::Duration::from_secs(1));
        session.restart(jig_test_profile::config(8455), now, wall, until).expect("actual cold restart");
        assert!(session.offline());
        assert!(session.business_poll(now, wall).expect("implicit me ends with the stream").is_empty());
        assert_eq!(session.next_due(), Some(until));
        let retry = Token::new(312);
        let before = session.driver.world.store.rows.clone();
        session.send(ClientId(0), now, wall, request(retry)).expect("whole retry is parked");
        assert!(session.business_poll(now, wall).expect("offline source sends no answer").is_empty());
        assert_eq!(session.driver.world.store.rows, before);
        assert_eq!(session.driver.transport.sign_in(ClientId(0)), sign_in);
        let corrected_wall = Wall::from_nanos(wall.as_nanos() - 1);
        let callbacks = session.business_poll(until, corrected_wall).expect("actual recovery replays retained key");
        assert!(!session.offline());
        assert!(matches!(
            &callbacks[0],
            (ClientId(0), Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Served { .. } } })
        ));
        assert_eq!(callbacks.iter().filter(|(_, value)| matches!(value, Event::Client { event: jig_client::Event::Up { up: jig_client::Up::Answer { attempt, envelope: skein_lib::RequestEnvelope::Final, answer: Some(_), .. } } } if *attempt == retry)).count(), 1);
        assert!(
            session
                .observed()
                .iter()
                .all(|value| !matches!(value, Observed::Made { key: actual, .. } if *actual == key))
        );
        assert_eq!(session.driver.world.clocks(), (until, corrected_wall));
        assert!(session.business_poll(until, corrected_wall).expect("callback transferred once").is_empty());
    }

    #[test]
    fn cold_restart_drops_old_normal_callbacks_and_equal_sibling_watch_tokens_without_taking_replacement_flights() {
        let (mut session, now, wall) = session();
        for client in [ClientId(0), ClientId(1)] {
            session.bind(client, 1, identity(), now, wall);
        }
        session.business_poll(now, wall).expect("actual sibling authentication");
        let native = Token::new(u64::MAX);
        let open = || Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down {
                down: jig_client::Down::Open {
                    watch: native,
                    subject: jig_client::Watchable::Jig(client::Subject::Me),
                    holds: None,
                },
            },
        };
        for client in [ClientId(0), ClientId(1)] {
            session.send(client, now, wall, open()).expect("original frame watch");
        }
        let old = session.business_poll(now, wall).expect("normal old flights");
        assert_eq!(old.len(), 2);
        let owner = session.driver.transport.watch_token(ClientId(0), native).expect("original owner token");
        let until = now.saturating_add(skein_lib::Duration::from_secs(1));
        session.restart(jig_test_profile::config(8455), now, wall, until).expect("cold root restart");
        let dropped = session.business_poll(now, wall).expect("only original departed watches");
        assert_eq!(dropped.len(), 2);
        for client in [ClientId(0), ClientId(1)] {
            assert!(dropped.iter().any(|(actual, value)| *actual == client && matches!(value, Event::Client { event: jig_client::Event::Up { up: jig_client::Up::WatchEnded { watch, end: client::WatchEnd::Dropped } } } if *watch == native)));
            assert!(session.driver.transport.watch_token(client, native).is_none());
        }
        session.business_poll(until, wall).expect("connection recovers");
        for client in [ClientId(0), ClientId(1)] {
            session.send(client, until, wall, open()).expect("replacement open after recovery");
        }
        let callbacks = session.business_poll(until, wall).expect("new normal flights");
        let replacement = session.driver.transport.watch_token(ClientId(0), native).expect("replacement owner token");
        assert_ne!(replacement, owner);
        let current = callbacks
            .iter()
            .find(|(client, value)| {
                *client == ClientId(0)
                    && matches!(
                        value,
                        Event::Client {
                            event: jig_client::Event::Up {
                                up: jig_client::Up::Watched { event: client::WatchEvent::Document { .. }, .. }
                            }
                        }
                    )
            })
            .expect("new frame");
        // Old owner packets are no longer transferred after disconnect. Only
        // receipt of a current callback releases the new normal flight.
        assert!(session.driver.transport.watch(owner).is_none());
        session.received(current.0, until, wall, &current.1);
        assert!(session.driver.transport.taken(ClientId(0), native).is_none());
        assert!(session.driver.transport.taken(ClientId(1), native).is_none());
    }
    mod carried;
    mod llm;
    mod offline;
    mod project_names;
}

mod received;
