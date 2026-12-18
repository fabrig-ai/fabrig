//! A person other than the owner at work: starting work, proposing, deciding and answering as they do, and the
//! run a person stops.
use crate::agents::live;
use crate::palette::{Ask, HOME, Way};
use crate::{D, Need, Person};
use jig_domain_contract::ops::{Op, Proposed};
use jig_domain_core::documents::ContractLine;
use jig_domain_people as people;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;

/// How a proposal was decided, as the outcome tells the one who decided it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decided {
    /// The party who decided it.
    pub by: u64,
    /// Whether it was accepted.
    pub accepted: bool,
}

impl D {
    /// The person starts work in a way, as `try_work` does for the owner: the refusal comes back where their role
    /// does not let them, or where the work they ask for is past what their role may spend, as words.
    pub fn try_work_as(&mut self, person: Person, way: &Way, ask: Ask) -> Result<u64, String> {
        let owner = self.world.signed_in.replace(person.sign_in);
        let (answer, ask) = self.begin(way, ask);
        self.world.signed_in = owner;
        match answer {
            engine::ApplicationAnswer::Work(forge::WorkOutcome::Started { .. }) => Ok(self.settle(way, answer, ask)),
            engine::ApplicationAnswer::Work(forge::WorkOutcome::Refused { words }) => {
                Err(String::from_utf8_lossy(&words).into_owned())
            }
            other => Err(format!("{other:?}")),
        }
    }

    /// The person asks to give `task` an authority of nothing but `spend` to spend, as its amendment's page does, and
    /// the proposal it becomes where their role does not let them. The refusal comes back where it is none.
    pub fn propose_spend(&mut self, person: Person, task: u64, spend: u64) -> Result<u64, String> {
        let revision = live(&self.world, task).revisions.spec;
        let authority = people::Authority {
            tools: 0,
            grants: Box::new([]),
            delegation: people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            spend,
            deadline: None,
            notes: 0,
            note_resources: Box::new([]),
            models: Some(people::Models::ALL),
        };
        let amendment = people::Amendment {
            tracked: None,
            addressed: None,
            instructions: None,
            spec: None,
            wake: None,
            dependencies: None,
            authority: Some(authority),
            llm: None,
            reason: b"More scope".as_slice().into(),
            cadence: None,
            name: None,
        };
        let proposed = Proposed::Amend { task, revision, amendment: Box::new(amendment) };
        match self.try_act_as(
            person,
            Some(HOME),
            Op::Propose { reason: b"More scope".as_slice().into(), as_holder: false, proposed },
        )? {
            people::Outcome::Proposed { proposal, .. } => Ok(proposal),
            other => Err(format!("no proposal was made: {other:?}")),
        }
    }

    /// The person decides `proposer`'s proposal, accepting it or rejecting it in these words, as the proposals page
    /// does. The refusal comes back where it is none; the proposal already decided answers with who decided it
    /// and how.
    pub fn decide_proposal(
        &mut self,
        by: Person,
        proposer: Person,
        proposal: u64,
        accept: Option<&str>,
    ) -> Result<Decided, String> {
        let decision = match accept {
            None => people::ProposalDecision::Accept,
            Some(reason) => people::ProposalDecision::Reject { reason: reason.as_bytes().into() },
        };
        let op =
            Op::DecideProposal { proposer: people::Proposer::Party(proposer.party), proposal, decision, running: None };
        match self.try_act_as(by, Some(HOME), op)? {
            people::Outcome::ProposalDecided { by, choice, .. } => {
                Ok(Decided { by, accepted: choice == people::ProposalChoice::Accepted })
            }
            other => Err(format!("the proposal was not decided: {other:?}")),
        }
    }

    /// The person gives a card back, as its page's Hand back does: another may take it.
    pub fn hand_back(&mut self, person: Person, ask: &Need) -> Result<(), String> {
        self.try_act_as(person, Some(HOME), Op::HandBackPerson { task: ask.task }).map(|_| ())
    }

    /// The person signs off the ask, as its page does where they hold it: the landing it asked for is approved.
    pub fn sign_off_as(&mut self, person: Person, ask: &Need) -> Result<(), String> {
        let form = self.ask_form(ask.task);
        let ContractLine::Approval { state, .. } = &form.contract else { panic!("task {} asks no approval", ask.task) };
        let result = people::PersonResult::Approved { state: state.clone(), words: None };
        self.try_act_as(person, Some(HOME), Op::AnswerPerson { task: ask.task, revision: form.revision, result })
            .map(|_| ())
    }

    /// The owner stops the task's run, as its page's Stop does: the task is held where the owner placed it, and its
    /// run is told to stop; `worker_stops` is the worker's answer.
    pub fn stop(&mut self, task: u64, reason: &str) {
        self.act_on(task, Op::Stop { task, reason: reason.as_bytes().into() });
    }

    /// The owner lowers what the role may spend on one task to `spend`, as the project's roles page has it.
    pub fn limit_role_spend(&mut self, role: u32, spend: u64) {
        let mut found = self.role(role);
        found.authority.spend = spend;
        self.act_on(0, Op::ChangePolicy { change: people::PolicyChange::Role(found) });
    }

    /// The project's role of this number, as its policy keeps it.
    fn role(&self, number: u32) -> people::PolicyRole {
        let key = engine::Key::Core(jig_domain_core::Key::People(people::Key::Policy(HOME)));
        let Some(engine::Record::Core(jig_domain_core::Record::People(people::Stored::Policy { value, .. }))) =
            self.world.store.rows.get(&key)
        else {
            panic!("the project's policy")
        };
        value.roles.iter().find(|found| found.number == number).expect("the role").clone()
    }
}
