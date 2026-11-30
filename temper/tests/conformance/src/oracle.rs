//! Public readback through the conformance harness (temper testing/tiers.md, 1).
use crate::{Event, Temper};
use jig_conformance::{
    Harness,
    referee::{Promise, Violation},
};
use jig_domain_core::{documents, reads};
use skein_lib::{ReplyTo, Token};
use std::collections::BTreeMap;
use temper_engine_domain::{Delivery, Event as Input, PartyInput};
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::oracle;

const REPLY: u64 = 0x4e34_0000;

#[derive(Default)]
pub(super) struct Replies {
    documents: BTreeMap<u64, forge::Document>,
}
impl Replies {
    pub(super) fn receive(&mut self, delivery: &Delivery) {
        match delivery {
            Delivery::ForgeDocument { watcher, document } if watcher.raw() >= REPLY => {
                self.documents.insert(watcher.raw(), *document.clone());
            }
            Delivery::Panel { watcher, panel } if watcher.raw() >= REPLY => {
                self.documents.insert(watcher.raw(), forge::Document::Change(*panel.clone()));
            }
            _ => {}
        }
    }
}

fn read(world: &mut Harness<Temper>, sign_in: u64, read: reads::Read) -> Result<reads::Answer, Violation> {
    let before = world.peers.reads.len();
    world.give(jig_domain_core::engine::Event::Party(jig_domain_core::engine::party::In::Read {
        reader: reads::Reader::Party { reply: ReplyTo::new(Token::new(REPLY)), sign_in },
        read,
    }));
    world.drain()?;
    Ok(world.peers.reads[before..]
        .iter()
        .find(|(name, _)| *name == REPLY)
        .expect("oracle read answered through the harness")
        .1
        .clone())
}

fn document(
    world: &mut Harness<Temper>,
    sign_in: u64,
    project: u32,
    subject: u64,
    (connector, rows): (u16, u32),
) -> Result<Option<forge::Document>, Violation> {
    #[cfg(test)]
    {
        let (configuration, limits) =
            crate::config::root(world.systems.state.seed, world.systems.state.scenario, world.systems.state.story);
        assert_eq!(
            (connector, rows),
            (configuration.core.connectors[0], limits.documents.rows),
            "shared watch parameters"
        );
    }
    let watcher = Token::new(REPLY);
    world.send(Event::Root(Input::Party(PartyInput::Watch {
        watcher,
        sign_in,
        subject: documents::Watched::Application {
            scope: jig_domain_people::ApplicationScope::Project(project),
            connector,
            subject: Token::new(subject),
        },
        window: documents::Window { rows, after: None },
    })));
    world.drain()?;
    let answer = world.systems.state.oracle.documents.remove(&REPLY);
    world.send(Event::Root(Input::Party(PartyInput::Unwatch { watcher })));
    world.drain()?;
    Ok(answer)
}

pub(super) fn close(world: &mut Harness<Temper>) -> Result<(), Violation> {
    let (configuration, _) =
        crate::config::root(world.systems.state.seed, world.systems.state.scenario, world.systems.state.story);
    let connector = configuration.core.connectors[0];
    crate::stories::wait(world, |world| world.domain.root.caught_up(connector))?;
    let mut snapshot = oracle::Snapshot::reads_only(&world.store.rows, skein_lib::Wall::from_nanos(world.clock().now));
    for (sign_in, query) in &snapshot.queries {
        snapshot.answers.push(read(world, *sign_in, query.clone())?);
    }
    let subjects = oracle::forge_subjects(&world.store.rows);
    // Fixture inputs stay fixed through readback and its cold restart. Retain
    // only the two watch parameters, with the constructed configuration dropped.
    let watch = (!subjects.is_empty()).then(|| {
        let (configuration, limits) =
            crate::config::root(world.systems.state.seed, world.systems.state.scenario, world.systems.state.story);
        (configuration.core.connectors[0], limits.documents.rows)
    });
    let mut documents = Vec::new();
    for (sign_in, project, subject) in &subjects {
        documents.push(document(
            world,
            *sign_in,
            *project,
            *subject,
            watch.expect("document subjects have watch parameters"),
        )?);
    }
    let forges = world.domain.root.forges();
    world.crash()?;
    // Cold startup can drain immediate work while a fresh forge read awaits its
    // timer. Read back after catching up, which follows the opening.
    crate::stories::wait(world, |world| world.domain.root.caught_up(connector))?;
    oracle::compare_forges(forges, world.domain.root.forges())
        .map_err(|why| Violation { promise: Promise::Lost, why })?;
    for (index, (sign_in, query)) in snapshot.queries.iter().enumerate() {
        snapshot
            .compare_answer(index, read(world, *sign_in, query.clone())?)
            .map_err(|why| Violation { promise: Promise::Lost, why })?;
    }
    for ((sign_in, project, subject), before) in subjects.into_iter().zip(documents) {
        oracle::compare_forge(
            project,
            subject,
            before,
            document(world, sign_in, project, subject, watch.expect("document subjects have watch parameters"))?,
        )
        .map_err(|why| Violation { promise: Promise::Lost, why })?;
    }
    Ok(())
}
