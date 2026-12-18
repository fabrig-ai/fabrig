//! A person's trial of an account of their own: a try runs one task of the trial charter, and the run's first
//! turn answers it.
use crate::{CHANNEL, D};
use jig_domain_accounts as accounts;
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core as core;
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::protocol;

impl D {
    /// The owner adds a key account of their own with the stock provider and tries it: the trial's task, whose
    /// run (`Who::Charter("trial")`) a story answers by `answer_trial`.
    pub fn try_account(&mut self) -> u64 {
        let (key, sign_in) = (self.next_key(), self.world.signed_in.expect("deployment owner signed in"));
        let carried = core::Carried { number: 1_u64 << 63, digest: [8; 32] };
        let change = people::AccountChange::AddKey { provider: 1, join: None, digest: carried.digest };
        let actor = Actor::Party { reply: ReplyTo::new(Token::new(u64::from(key))), sign_in, key: [key; 16] };
        let op = Op::AccountChange { holder: people::AccountHolder::Own, change };
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(actor, ApplicationScope::Own, op)),
            carrying: Some(core::Carrying::Key(carried)),
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        self.run_until_quiet();
        let account = self.world.store.rows.values().find_map(|row| match row {
            engine::Record::Core(core::Record::Accounts(accounts::Stored::Account {
                number,
                holder: accounts::Holder::Party(_),
                ..
            })) => Some(*number),
            _ => None,
        });
        let key = self.next_key();
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: ApplicationScope::Own,
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            sign_in,
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::Try { account: account.expect("the person's key account"), again: false },
        }));
        let claimed = self.world.assigned.len();
        self.run_until("the trial's run is claimed", |d| d.world.assigned.len() > claimed);
        self.world.assigned.last().expect("the trial's run").task
    }

    /// The trial's run answers on its first turn, in these words.
    pub fn answer_trial(&mut self, task: u64, words: &str) {
        let attempt = self.world.assigned.iter().rev().find(|run| run.task == task).expect("the trial's run").attempt;
        self.world.send(protocol::turn(CHANNEL, task, attempt, 1, 1, None, words.as_bytes()));
        self.run_until_quiet();
    }
}
