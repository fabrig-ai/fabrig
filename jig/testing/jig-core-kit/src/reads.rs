//! Read receipts observed at the root/store boundary (`client/domain/contract/reads.md`, section 1).
//! Parties know the last submitted commit and the real store's durable number.
//! They never inspect the core or the journal. Their receipts survive a crash.
use crate::{Store, world::World};
use jig_domain_core::engine::store as engine_store;
use jig_domain_core::{self as core, reads};
use jig_test_domain as root;
use skein_lib::{ReplyTo, Token};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Independent prerequisite for an admitted read's one answer.
#[derive(Debug)]
pub struct Fence(pub u64);

impl Fence {
    /// Reject a terminal observed before the preceding decision was durable.
    ///
    /// # Errors
    /// Returns an error if the store has not applied the prerequisite.
    pub fn answered(&self, durable: u64) -> Result<(), &'static str> {
        if durable < self.0 { Err("read preceded its durable prerequisite") } else { Ok(()) }
    }

    /// A crash preserves every commit whose state a party already read.
    ///
    /// # Errors
    /// Returns an error if restart lost the party's durable prerequisite.
    pub fn restarted(&self, durable: u64) -> Result<(), &'static str> {
        if durable < self.0 { Err("crash retracted an observed read") } else { Ok(()) }
    }
}

/// Scripted parties observe admissions and hold owner-range store requests.
#[derive(Debug)]
pub struct Parties {
    made: u64,
    awaiting: BTreeMap<u64, Fence>,
    admissions: VecDeque<u64>,
    queued: VecDeque<u64>,
    // Keep answered load tokens until restart so late duplicates still fail.
    observed_loads: BTreeMap<Token, Option<u64>>,
    person: BTreeSet<u64>,
    pub loads: Vec<(Token, reads::Range)>,
    pub hold_loads: bool,
    pub receipts: Vec<(u64, u64, reads::Answer)>,
    pub application_receipts:
        Vec<(u64, u64, u16, Result<jig_test_connector::ClientDocument, jig_test_connector::DocumentMissing>)>,
}

impl Parties {
    #[must_use]
    pub fn new(made: u64) -> Self {
        Self {
            made,
            awaiting: BTreeMap::new(),
            admissions: VecDeque::new(),
            queued: VecDeque::new(),
            observed_loads: BTreeMap::new(),
            person: BTreeSet::new(),
            loads: Vec::new(),
            hold_loads: false,
            receipts: Vec::new(),
            application_receipts: Vec::new(),
        }
    }

    pub fn inbound(&mut self, event: &root::Event) {
        match event {
            root::Event::Engine(core::engine::In::Party(core::engine::party::In::Read {
                reader: reads::Reader::Party { .. },
                ..
            }))
            | root::Event::ReadApplication { .. } => {
                let reply = self.queued.pop_front().expect("the independent caller issued this read");
                assert!(self.awaiting.insert(reply, Fence(self.made)).is_none());
                self.admissions.push_back(reply);
            }
            root::Event::Store(engine_store::In::Loaded { load, .. }) => {
                let Some(flight) = self.observed_loads.get_mut(load) else {
                    return;
                };
                let reply = flight.take().expect("one terminal for the observed load");
                self.awaiting.get_mut(&reply).expect("admitted read").0 = self.made;
                if self.person.contains(&reply) {
                    self.admissions.push_front(reply);
                }
            }
            root::Event::CoreForTest(_)
            | root::Event::Link { .. }
            | root::Event::Credential { .. }
            | root::Event::WatchApplication { .. }
            | root::Event::Application { .. }
            | root::Event::Turn { .. }
            | root::Event::Answer { .. }
            | root::Event::WriterRead { .. }
            | root::Event::Timer(_)
            | root::Event::Committed { .. }
            | root::Event::Failed { .. }
            | root::Event::Connector { .. }
            | root::Event::Stop
            | root::Event::ConnectorTimer { .. }
            | root::Event::ProjectionEffect { .. }
            | root::Event::TopicCall { .. }
            | root::Event::EffectCall { .. }
            | root::Event::CallAnswered { .. }
            | root::Event::ConnectorPage { .. }
            | root::Event::StartPageRefused { .. }
            | root::Event::StartBegin { .. }
            | root::Event::Engine(_)
            | root::Event::Store(
                engine_store::In::Opened { .. }
                | engine_store::In::Switched
                | engine_store::In::Fill { .. }
                | engine_store::In::Census(..),
            ) => {}
        }
    }

    /// A typed run call has the same durable fence as a client read.
    pub fn person_requested(&mut self, reply: Token) {
        let reply = reply.raw();
        assert!(self.awaiting.insert(reply, Fence(self.made)).is_none());
        assert!(self.person.insert(reply));
        self.admissions.push_back(reply);
    }

    pub fn commit(&mut self, number: u64) {
        self.made = number;
    }

    pub fn replied(&mut self, reply: ReplyTo, answer: reads::Answer, store: &Store) {
        let reply = reply.into_token().raw();
        self.person.remove(&reply);
        let fence = self.awaiting.remove(&reply).expect("one answer for the admitted read");
        fence.answered(store.applied).expect("read follows every prior commit");
        if self.admissions.front() == Some(&reply) {
            self.admissions.pop_front();
        }
        self.receipts.push((reply, fence.0, answer));
    }

    pub fn application_replied(
        &mut self,
        reply: ReplyTo,
        number: u16,
        answer: Result<jig_test_connector::ClientDocument, jig_test_connector::DocumentMissing>,
        store: &Store,
    ) {
        let reply = reply.into_token().raw();
        self.person.remove(&reply);
        let fence = self.awaiting.remove(&reply).expect("one application read terminal");
        fence.answered(store.applied).expect("application read follows every prior commit");
        if self.admissions.front() == Some(&reply) {
            self.admissions.pop_front();
        }
        self.application_receipts.push((reply, fence.0, number, answer));
    }

    pub fn load(&mut self, load: Token, range: reads::Range, store: &Store) -> Vec<jig_test_store::StoreOut> {
        let reply = self.admissions.pop_front().expect("one owner load for an admitted read");
        self.awaiting
            .get(&reply)
            .expect("admitted read")
            .answered(store.applied)
            .expect("load follows the admission's durable fence");
        assert!(self.observed_loads.insert(load, Some(reply)).is_none());

        self.loads.push((load, range));
        if self.hold_loads { Vec::new() } else { self.complete() }
    }

    pub fn complete(&mut self) -> Vec<jig_test_store::StoreOut> {
        std::mem::take(&mut self.loads)
            .into_iter()
            .map(|(load, range)| {
                jig_test_store::StoreOut::Engine(engine_store::Out::Load {
                    load,
                    range: engine_store::Range::Read(Box::new(range)),
                })
            })
            .collect()
    }

    #[must_use]
    pub fn paused(&self) -> bool {
        self.hold_loads && !self.loads.is_empty()
    }

    pub fn restart(&mut self, durable: u64) {
        for (_, prerequisite, _) in &self.receipts {
            Fence(*prerequisite).restarted(durable).expect("a crash preserves every observed read");
        }
        for (_, prerequisite, _, _) in &self.application_receipts {
            Fence(*prerequisite).restarted(durable).expect("crash preserves every observed connector read");
        }
        self.awaiting.clear();
        self.admissions.clear();
        self.queued.clear();
        self.observed_loads.clear();
        self.person.clear();
        self.loads.clear();
        self.made = durable;
    }
}

pub fn ask(world: &mut World, number: u64, read: reads::Read) {
    world.reads.as_mut().expect("read parties").queued.push_back(20_000 + number);
    world.send(root::Event::Engine(core::engine::In::Party(core::engine::party::In::Read {
        reader: core::reads::Reader::Party {
            reply: ReplyTo::new(Token::new(20_000 + number)),
            sign_in: world.sign_in.expect("signed in"),
        },
        read,
    })));
}

pub fn application(
    world: &mut World,
    number: u64,
    scope: jig_domain_people::ApplicationScope,
    connector: u16,
    subject: jig_test_connector::ClientSubject,
) {
    application_window(
        world,
        number,
        scope,
        connector,
        subject,
        jig_domain_core::documents::Window { rows: 16, after: None },
    );
}

pub fn application_window(
    world: &mut World,
    number: u64,
    scope: jig_domain_people::ApplicationScope,
    connector: u16,
    subject: jig_test_connector::ClientSubject,
    window: jig_domain_core::documents::Window,
) {
    world.reads.as_mut().expect("read parties").queued.push_back(20_000 + number);
    world.send(root::Event::ReadApplication {
        reply: ReplyTo::new(Token::new(20_000 + number)),
        sign_in: world.sign_in.expect("signed in"),
        scope,
        number: connector,
        subject,
        window,
    });
}

#[must_use]
pub fn latest(world: &World) -> &reads::Answer {
    &world.reads.as_ref().expect("read parties").receipts.last().expect("one terminal answer").2
}

pub fn complete(world: &mut World) {
    let requests = world.reads.as_mut().expect("read parties").complete();
    for request in requests {
        world.store.ask(request);
    }
    world.drain();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_answer_does_not_take_a_read_flight() {
        let (config, limits) = crate::world::fixture(1, false);
        let store = Store::new(&limits, &config.core.settings.models);
        let mut parties = Parties::new(store.applied);
        let reply = Token::new(1);
        let load = Token::new(2);
        let range = reads::Range {
            party: 1,
            scope: reads::Scope::Task { task: 1 },
            after: None,
            backwards: false,
            rows: 1,
            bytes: 4096,
        };
        parties.person_requested(reply);
        let requests = parties.load(load, range, &store);
        assert!(
            matches!(&requests[..], [jig_test_store::StoreOut::Engine(engine_store::Out::Load { load: sent, range: engine_store::Range::Read(_) })] if *sent == load)
        );

        parties.inbound(&root::Event::Store(engine_store::In::Loaded {
            load: Token::new(3),
            result: engine_store::Answer::Rows(engine_store::Rows::Records { records: Box::new([]), more: false }),
        }));
        assert!(parties.admissions.is_empty(), "the record answer did not resume the read");

        parties.inbound(&root::Event::Store(engine_store::In::Loaded {
            load,
            result: engine_store::Answer::Rows(engine_store::Rows::Read { rows: Box::new([]), next: None }),
        }));
        assert_eq!(parties.admissions.front(), Some(&reply.raw()));
        assert_eq!(parties.observed_loads.get(&load), Some(&None), "a duplicate still names the observed load");
        parties.replied(ReplyTo::new(reply), reads::Answer::None(reads::Why::Unknown), &store);
        assert_eq!(parties.receipts, [(reply.raw(), store.applied, reads::Answer::None(reads::Why::Unknown))]);
    }
}
