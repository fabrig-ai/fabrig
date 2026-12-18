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
        self.as_owner(task, Op::Amend { task, revision, change });
    }

    /// Cancel the card of a need, as its person does when they will not answer.
    pub fn cancel_card(&mut self, need: &Need, reason: &str) {
        let op = Op::Cancel { task: need.task, reason: reason.as_bytes().into(), grace: None };
        self.as_owner(need.task, op);
    }

    /// An act of the owner in the project `task` runs in, and the wait for its outcome.
    fn as_owner(&mut self, task: u64, op: Op) {
        let project = self.projects.get(&task).copied().unwrap_or(HOME);
        let key = self.next_key();
        let before = self.world.web_replies.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: self.world.signed_in.expect("deployment owner signed in"),
                    key: [key; 16],
                },
                ApplicationScope::Project(project),
                op,
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::Refused(why))) => {
                    panic!("the act on task {task} was refused: {why:?}")
                }
                Some(people::Reply::Outcome(_)) => return,
                Some(reply) => panic!("the act on task {task} got {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("the act on task {task} got no outcome");
    }
}
