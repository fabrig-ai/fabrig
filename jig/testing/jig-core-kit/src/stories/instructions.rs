//! Starting facts for a charter instruction amendment and cold continuation.
use crate::world::Setup;
use crate::{reads::Parties, world::World};
use jig_domain_core::{self as core, documents};
use jig_domain_link::Hello;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{ReplyTo, Token};

#[must_use]
pub fn world(seed: u64) -> World {
    let mut w = World::new(Setup { seed, ..Setup::default() });
    w.reads = Some(Parties::new(w.store.applied));
    w
}
#[must_use]
pub fn row(w: &World, task: u64) -> &tasks::TaskRecord {
    match w.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)))) {
        Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) => row,
        other => panic!("live task: {other:?}"),
    }
}
#[must_use]
pub fn change(words: &[u8]) -> people::Amendment {
    people::Amendment {
        instructions: Some(words.into()),
        ..jig_test_profile::fixtures::person_unchanged(b"new evidence")
    }
}
#[must_use]
pub fn task_document(w: &mut World, task: u64, request: u64) -> documents::Task {
    crate::reads::ask(w, request, core::reads::Read::Task { task });
    let core::reads::Answer::Document(document) = crate::reads::latest(w) else {
        panic!("document read");
    };
    let documents::Document::Task(doc) = &**document else {
        panic!("task document");
    };
    *doc.clone()
}
pub fn sign_in(w: &mut World) {
    w.grant_account(1);
    w.send(root::Event::Engine(jig_domain_core::Event::Host(
        jig_domain_core::engine::host::Channel(Token::new(7)),
        jig_domain_core::engine::host::In::Hello {
            worker: 0,
            hello: Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                bounds: jig_test_profile::fixtures::bounds(),
                stop_bound: skein_lib::Duration::from_millis(100),
                slots: 2,
                workstreams: Box::new([]),
                hosting: Box::new([]),
            },
        },
    )));
    w.send(root::Event::Engine(core::Event::Party(core::engine::party::In::SignIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(70_010)),
        identity: people::Identity {
            key: people::IdentityKey { provider: 0, subject: 7_u64.to_be_bytes().into() },
            login: b"person".as_slice().into(),
            name: b"Person".as_slice().into(),
        },
    })));
}
