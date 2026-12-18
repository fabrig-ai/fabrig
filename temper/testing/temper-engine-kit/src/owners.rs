//! An owner's sign-off as the pages offer it: the ask that Needs you shows, taken and answered by the owner, and
//! the roster that decides who may take it.
use crate::palette::HOME;
use crate::{D, Need, Person, Record, Role, TICKS};
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_core::documents::{ContractLine, Document, PersonTask};
use jig_domain_core::reads::{Answer, Read};
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

impl D {
    /// The owners who signed the change's landing, as its page shows them: each by the name the page gives, or the
    /// person's number where it gives none. Empty where no one signed.
    pub fn signed(&mut self, change: u64) -> Vec<String> {
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        let Some(forge_top::Document::Change(panel)) = self.world.oracle_document(sign_in, HOME, change) else {
            return Vec::new();
        };
        let name = |signed: &forge_top::ChangesSigned| match &signed.name {
            Some(name) => String::from_utf8_lossy(name).into_owned(),
            None => format!("person {}", signed.person),
        };
        panel.signed.iter().map(name).collect()
    }

    /// The owner concludes the milestone, as its page offers: no more goals are gathered, and it closes and lands.
    pub fn conclude(&mut self, milestone: u64) {
        let owner = self.owner();
        if let Err(why) = self.act_by(owner, Op::Conclude { task: milestone }) {
            panic!("the conclusion of milestone {milestone} was refused: {why}");
        }
    }

    /// The owner takes the sign-off ask and approves it, as they do on its page: the landing it asked for is signed.
    pub fn sign_off(&mut self, ask: &Need) {
        if let Err(why) = self.try_sign_off(ask) {
            panic!("the sign-off of task {} was refused: {why}", ask.task);
        }
    }

    /// Like `sign_off`, but where the answer is refused, the refusal comes back in place of a panic.
    pub fn try_sign_off(&mut self, ask: &Need) -> Result<(), String> {
        let owner = self.owner();
        self.take_ask(owner, ask)?;
        let form = self.ask_form(ask.task);
        let ContractLine::Approval { state, .. } = &form.contract else { panic!("task {} asks no approval", ask.task) };
        let result = people::PersonResult::Approved { state: state.clone(), words: None };
        self.answer_ask(ask, form.revision, result)
    }

    /// The owner takes the sign-off ask and refuses it, in these words: the change is asked to be repaired.
    pub fn refuse_sign_off(&mut self, ask: &Need, words: &str) {
        let owner = self.owner();
        if let Err(why) = self.take_ask(owner, ask) {
            panic!("the owner could not take the sign-off of task {}: {why}", ask.task);
        }
        let form = self.ask_form(ask.task);
        let result = people::PersonResult::Failure { reason: words.as_bytes().into() };
        if let Err(why) = self.answer_ask(ask, form.revision, result) {
            panic!("the refusal of task {} was refused: {why}", ask.task);
        }
    }

    /// The person takes the sign-off ask, as its page offers; the refusal comes back where they may not.
    pub fn take_ask(&mut self, person: Person, ask: &Need) -> Result<(), String> {
        self.act_by(person, Op::TakePerson { task: ask.task })
    }

    /// The person sets the project's roster, as they do on its roles page: these people hold these roles. The
    /// refusal comes back where they may not. The deployment must be one with roles for it (`deploy_with` of
    /// `collaborator_roles`).
    pub fn set_roles(&mut self, by: Person, holdings: &[(Person, Role)]) -> Result<(), String> {
        let holdings = holdings.iter().map(|(person, role)| people::Holding { person: person.party, role: *role });
        self.act_by(by, Op::SetRoles { holdings: holdings.collect() })
    }

    /// The operator makes `person` the owner of the project, as a roster set outside the pages is: no one who is not
    /// an owner can make an owner on the roles page. The deployment must be one with roles for it.
    pub fn own_project(&mut self, person: Person) {
        let world = &mut self.world;
        world.drain_cut();
        let holdings = Box::new([people::Holding { person: person.party, role: Role::Owner }]);
        let roster = Record::Core(jig_domain_core::Record::People(people::Stored::Roles { project: HOME, holdings }));
        world.store.seed(Box::new([roster]), Box::new([]));
        world.restart_same();
        crate::hello(world, self.spend, self.closing);
        self.run_until_quiet();
    }

    fn answer_ask(&mut self, ask: &Need, revision: u64, result: people::PersonResult) -> Result<(), String> {
        let owner = self.owner();
        self.act_by(owner, Op::AnswerPerson { task: ask.task, revision, result })
    }

    /// The form of a person's task, as its page shows it.
    fn ask_form(&mut self, task: u64) -> Box<PersonTask> {
        let Answer::Document(document) = self.world.party_read(Read::PersonTask { task }) else {
            panic!("no form for task {task}")
        };
        let Document::PersonTask(form) = *document else { panic!("task {task} is no card") };
        form
    }

    /// An act of the person in the home project, and the wait for its outcome.
    fn act_by(&mut self, person: Person, op: Op) -> Result<(), String> {
        let key = self.next_key();
        let before = self.world.web_replies.len();
        self.world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: person.sign_in,
                    key: [key; 16],
                },
                ApplicationScope::Project(HOME),
                op,
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::Refused(why))) => return Err(format!("{why:?}")),
                Some(people::Reply::Refused(why)) => return Err(format!("{why:?}")),
                Some(people::Reply::Outcome(_)) => {
                    self.run_until_quiet();
                    return Ok(());
                }
                Some(reply) => panic!("the act got {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("the act got no outcome");
    }
}
