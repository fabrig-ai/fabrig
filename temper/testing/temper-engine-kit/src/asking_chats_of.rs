//! An asking chat of a person other than the deployment's owner, and the call that changes a line it keeps.
use crate::palette::HOME;
use crate::{D, Person};
use jig_domain_contract::ops::{Batch, Op};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use temper_engine_domain::{RememberAction, Tool};

/// The stock template of an asking chat.
const ASK_TEMPLATE: u32 = 5;

/// A run's tool call changing line `line` of its person's list to these words.
#[must_use]
pub fn remember_change(line: u32, words: &str) -> Tool {
    Tool::Remember { action: RememberAction::Change { line, text: words.as_bytes().into() } }
}

impl D {
    /// `person` opens an asking chat in the home project, under the charter `ask-temper`. Returns its task.
    pub fn asking_chat_as(&mut self, person: Person, words: &str) -> u64 {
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
        let scope = jig_domain_contract::requests::ApplicationScope::Project(HOME);
        let created = self.act_in(person.sign_in, scope, Op::Create { batch: Batch::People(batch) });
        let Ok(jig_domain_contract::ops::Outcome::Created { first, .. }) = created else {
            panic!("the asking chat was not made: {created:?}")
        };
        self.run_until_quiet();
        first
    }
}
