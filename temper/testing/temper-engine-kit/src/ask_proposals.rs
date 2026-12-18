//! An asking chat proposes settings to the deployment's owners: the chat that has the settings tools, the
//! proposal as its run makes it, and the settings revision the owners' decision moves.
use crate::D;
use crate::palette::HOME;
use jig_domain_contract::ops::{Batch, Op};
use jig_domain_core::settings as s;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;
use temper_engine_domain::{CallAnswer, Tool};

/// The stock template of an asking chat, and the stock chat charter whose words a story proposes to change.
const ASK_TEMPLATE: u32 = 5;
const CHAT_CHARTER: u32 = 17;

/// The settings item that sets the stock chat charter's instructions.
#[must_use]
pub fn chat_instructions(words: &str) -> s::Item {
    let mut charter = temper_engine_domain_world::starting::stock_defaults()
        .charters
        .into_vec()
        .into_iter()
        .find(|charter| charter.number == CHAT_CHARTER)
        .expect("the stock chat charter");
    charter.policy.instructions = words.as_bytes().into();
    s::Item { setting: s::Setting::Charter(CHAT_CHARTER), edit: s::Edit::Set(s::Value::Charter(Box::new(charter))) }
}

/// How an owner decides a chat's settings proposal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decision {
    /// Accept it; running work stays on its revision, or moves to the new one.
    Accept { moves: bool },
    /// Reject it, in these words.
    Reject(&'static str),
}

impl D {
    /// The owner opens an asking chat, the one whose run has the settings tools, under the charter `ask-temper`. Its
    /// run parks unless told otherwise (`Who::Charter("ask-temper")`). Returns its task.
    pub fn asking_chat(&mut self, words: &str) -> u64 {
        let defaults = temper_engine_domain_world::starting::stock_defaults();
        let template =
            defaults.templates.iter().find(|template| template.number == ASK_TEMPLATE).expect("the asking template");
        let people::TemplateExecutor::Charter(charter) = template.executor else { panic!("an asking charter") };
        let tasks::Contract::Report { words: report } = template.contract else { panic!("an asking report") };
        let intent = self.world.chat(HOME, words.as_bytes());
        let Some(Op::Create { batch: Batch::People(mut batch) }) = intent.ops.into_boxed().into_iter().next() else {
            panic!("a chat's creation")
        };
        batch[0].executor = people::TaskExecutor::Agent { charter };
        batch[0].contract = people::Contract::Report { words: report };
        batch[0].label = template.label;
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        let scope = jig_domain_contract::requests::ApplicationScope::Project(HOME);
        let created = self.act_in(sign_in, scope, Op::Create { batch: Batch::People(batch) });
        let Ok(jig_domain_contract::ops::Outcome::Created { first, .. }) = created else {
            panic!("the asking chat was not made: {created:?}")
        };
        self.run_until_quiet();
        first
    }

    /// The newest settings revision's number.
    #[must_use]
    pub fn settings_revision(&self) -> u32 {
        self.world
            .store
            .rows
            .values()
            .filter_map(|row| match row {
                engine::Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Settings(
                    s::Record::Revision { history: false, revision },
                ))) => Some(revision.head.number),
                _ => None,
            })
            .max()
            .expect("a newest settings revision")
    }

    /// The call that proposes `items` against the revision `against`, for the owners to decide.
    #[must_use]
    pub fn propose_settings(against: u32, items: Vec<s::Item>, reason: &str) -> Tool {
        Tool::ProposeSettings {
            against,
            items: items.into(),
            reason: reason.as_bytes().into(),
            kinds: Box::new([]),
            more: false,
        }
    }

    /// The owner decides the chat's proposal, and the deployment settles.
    pub fn decide_settings(&mut self, chat: u64, proposal: u64, decision: Decision) {
        let owner = self.owner();
        if let Err(why) = self.try_decide_settings(owner, chat, proposal, decision) {
            panic!("the decision on proposal {proposal} was refused: {why}");
        }
    }

    /// The person decides the chat's proposal: the refusal's words where they may not.
    pub fn try_decide_settings(
        &mut self,
        person: crate::Person,
        chat: u64,
        proposal: u64,
        decision: Decision,
    ) -> Result<(), String> {
        let (decision, running) = match decision {
            Decision::Accept { moves } => (
                people::ProposalDecision::Accept,
                Some(if moves { people::Running::Moves } else { people::Running::Stays }),
            ),
            Decision::Reject(reason) => (people::ProposalDecision::Reject { reason: reason.as_bytes().into() }, None),
        };
        let op = Op::DecideProposal { proposer: people::Proposer::Task(chat), proposal, decision, running };
        self.try_act_as(person, Some(people::DEPLOYMENT), op).map(|_| ())
    }

    /// What the owners' decisions on the chat's proposals told its runs, in order and as the run reads them:
    /// "accepted: revision 3 made", "rejected: <their reason>", "withdrawn as stale: the newest is 4".
    #[must_use]
    pub fn heard_decisions(&self, chat: u64) -> Vec<String> {
        let mut words = Vec::new();
        for run in self.world.assigned[..self.agents.runs].iter().filter(|run| run.task == chat) {
            words.extend(run.messages.iter().map(|word| engine::inbox_words(chat, word)));
            let live = self.world.delivered_messages.get(&(run.task, run.attempt)).into_iter().flatten();
            let key = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(chat)));
            if let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
                self.world.store.rows.get(&key)
            {
                for number in live {
                    words.extend(
                        row.inbox.iter().filter(|word| word.number == *number).map(|w| engine::inbox_words(chat, w)),
                    );
                }
            }
        }
        let words = words.into_iter().map(|words| String::from_utf8_lossy(&words).into_owned());
        words
            .filter(|words| ["accepted: ", "rejected: ", "withdrawn as stale: "].iter().any(|at| words.starts_with(at)))
            .collect()
    }

    /// The numbers of the proposals the runs' calls made, in order, as the calls were answered.
    #[must_use]
    pub fn proposals(&self) -> Vec<u64> {
        let proposed = self.called().iter().map(|call| match &call.answer {
            CallAnswer::Proposed { proposal, .. } => Some(*proposal),
            _ => None,
        });
        proposed.flatten().collect()
    }
}
