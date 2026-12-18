//! What a person does about a question beyond answering it: adding a dependency to the change that asks, or
//! cancelling the card that put the question to them.
use crate::agents::live;
use crate::palette::HOME;
use crate::{D, Need, TICKS};
use jig_domain_contract::ops::party::Amendment;
use jig_domain_contract::ops::{Actor, Amending, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;

impl D {
    /// Make `task` wait for `dependency` as well, as its person does in amending it.
    pub fn depend(&mut self, task: u64, dependency: u64) {
        let revision = live(&self.world, task).revisions.spec;
        let amendment = Amendment {
            name: None,
            tracked: None,
            addressed: None,
            instructions: None,
            spec: None,
            wake: None,
            dependencies: Some(Box::new([dependency])),
            authority: None,
            llm: None,
            reason: b"Land the prerequisite first".as_slice().into(),
            cadence: None,
        };
        let change = Amending::People { amendment: Box::new(amendment), release: None };
        self.act_on(task, Op::Amend { task, revision, change });
    }
}
