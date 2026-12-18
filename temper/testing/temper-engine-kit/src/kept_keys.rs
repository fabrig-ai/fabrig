//! A key asked again: the owner's chat start and message sent under a name of their own, so that sending
//! either again is a replay of the first, as the tools do for a kept request.
use crate::palette::HOME;
use crate::{D, TICKS};
use jig_domain_contract::ops::{Act, Actor, MessageKind, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::starting;

impl D {
    /// The owner starts a chat in the home project under the key `request`: the task the engine answers. Sent
    /// again under the same key, the answer is the first one's.
    pub fn chat_under_key(&mut self, request: u8, words: &str) -> u64 {
        let call = engine::StartChat {
            project: HOME,
            words: words.as_bytes().into(),
            budget: None,
            deadline: None,
            llm: None,
            after: Box::new([]),
        };
        let answer = starting::begin_chat(&mut self.world, request, call);
        let (task, ..) = starting::started(answer, b"chat");
        self.run_until_quiet();
        task
    }

    /// The owner's words to `task` under the key `request`: the outcome, or the refusal's words. Sent again under
    /// the same key, the outcome is the first one's.
    pub fn tell_under_key(&mut self, task: u64, request: u8, words: &str) -> Result<people::Outcome, String> {
        let before = self.world.web_replies.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(request))),
                    sign_in: self.world.signed_in.expect("deployment owner signed in"),
                    key: [request; 16],
                },
                ApplicationScope::Project(HOME),
                Op::Message { task, words: words.as_bytes().into(), kind: MessageKind::Words },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::Refused(why))) => return Err(format!("{why:?}")),
                Some(people::Reply::Refused(why)) => return Err(format!("{why:?}")),
                Some(people::Reply::Outcome(outcome)) => {
                    let outcome = outcome.clone();
                    self.run_until_quiet();
                    return Ok(outcome);
                }
                Some(reply) => panic!("the act got {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("the act got no outcome");
    }

    /// How many tasks are live, of any kind.
    pub fn live_tasks(&self) -> usize {
        self.world
            .store
            .rows
            .values()
            .filter(|record| {
                matches!(record, engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(_))))
            })
            .count()
    }
}
