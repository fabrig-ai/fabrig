//! A person's trial of an account of their own: a try runs one task of the trial charter, and the run's first
//! turn answers it.
use crate::{CHANNEL, D};
use jig_domain_contract::requests::ApplicationScope;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::protocol;

impl D {
    /// The owner adds a key account of their own with the stock provider, finds it on their accounts page and
    /// tries it: the trial's task, whose run (`Who::Charter("trial")`) a story answers by `answer_trial`.
    pub fn try_account(&mut self) -> u64 {
        let owner = self.owner();
        self.add_key(owner, 8, 1, None).expect("the key is kept");
        let [account] = self.accounts_of(owner).accounts.try_into().expect("the person's one key account");
        let (key, sign_in) = (self.next_key(), owner.sign_in);
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: ApplicationScope::Own,
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            sign_in,
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::Try { account: account.number, again: false },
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
