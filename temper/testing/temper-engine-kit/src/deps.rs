//! A person's amendment of what a task waits on, seen with its refusal.
use crate::agents::live;
use crate::palette::HOME;
use crate::{D, TICKS};
use jig_domain_contract::ops::party::Amendment;
use jig_domain_contract::ops::{Actor, Amending, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;

impl D {
    /// The owner sets what `task` waits on to exactly `dependencies`, as they do in amending it, and the wait for
    /// the outcome: the refusal's words where the amendment was refused. A dependency left out is removed.
    pub fn try_depend(&mut self, task: u64, dependencies: &[u64]) -> Result<(), String> {
        let revision = live(&self.world, task).revisions.spec;
        let amendment = Amendment {
            name: None,
            tracked: None,
            addressed: None,
            instructions: None,
            spec: None,
            wake: None,
            dependencies: Some(dependencies.into()),
            authority: None,
            llm: None,
            reason: b"Wait for the prerequisites".as_slice().into(),
            cadence: None,
        };
        let change = Amending::People { amendment: Box::new(amendment), release: None };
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
                Op::Amend { task, revision, change },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        for _ in 0..TICKS {
            match self.world.web_replies.get(before) {
                Some(people::Reply::Outcome(people::Outcome::Refused(why))) => return Err(format!("{why:?}")),
                Some(people::Reply::Refused(why)) => return Err(format!("{why:?}")),
                Some(people::Reply::Outcome(_)) => return Ok(()),
                Some(reply) => panic!("the amendment of task {task} got {reply:?}"),
                None => self.world.tick(),
            }
        }
        panic!("the amendment of task {task} got no outcome");
    }

    /// The run of `task` that a script left unanswered (`Act::Wait`) reports, as a chat's does by default, and
    /// the wait for it to settle: a task with a dependency still to be met is kept by it.
    pub fn report_run(&mut self, task: u64) {
        let row = live(&self.world, task);
        let attempt = row.attempt;
        let run = self.world.assigned[..self.agents.runs]
            .iter()
            .rev()
            .find(|run| run.task == task && run.attempt == attempt)
            .cloned()
            .unwrap_or_else(|| panic!("task {task} has no run to report"));
        self.finish(&run, tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() });
        self.run_until_quiet();
    }
}
