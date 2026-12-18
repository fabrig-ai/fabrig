//! A change that starts before its dependency lands: the dependency's producer reports a head it has checked
//! and goes on working, and the producer of the change waiting on it starts from that head.
use crate::{CHANNEL, D};
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_world::protocol;
use temper_engine_forge_world::translate;

impl D {
    /// An implementer commits its files, pushes them and reports the head as checked, and parks: a change waiting
    /// for this one may start from it. The producer finishes when it is told to go on (`D::tell`).
    pub(crate) fn push_checked(&mut self, run: &engine::Assignment) {
        self.push_files(run);
        let item = &run.workspace.repositories[0];
        let repository = skein_lib::bytes::concat(&[&item.owner, b"/", &item.name]);
        let branch = item.push.clone().expect("the producer's branch");
        let head = self.world.fake.branch(&repository, &branch).expect("the producer's pushed head");
        let parts = engine::Parts {
            pushed: Box::new([forge_top::Pushed { tag: item.tag, commit: translate::commit(head), checked: true }]),
            ..engine::Parts::none()
        };
        self.world.scripted_read_inbox(run);
        let turns = crate::agents::live(&self.world, run.task).turn();
        let mut event = self.world.protocol.answer(CHANNEL, run.task, run.attempt, 0, tasks::End::Parked, parts);
        let engine::Event::Worker(engine::WorkerInput::Link {
            link: engine::Link::Up { up: jig_domain_host::LinkUp::Answer { answer, .. }, .. },
            ..
        }) = &mut event
        else {
            panic!("worker answer")
        };
        answer.turns = turns;
        self.world.send(event);
    }

    /// An implementer pushes its work and then finds the head it was to start from conflicts with its base: its
    /// preparation fails naming that head.
    pub(crate) fn conflicted(&mut self, run: &engine::Assignment) {
        let item = &run.workspace.repositories[0];
        let engine::ForgeStart::Merged { heads, .. } = &item.start else {
            panic!("task {}'s run did not start from a dependency's head: {:?}", run.task, item.start)
        };
        let head = *heads.first().expect("a dependency head");
        let event = protocol::failed_preparation(
            CHANNEL,
            run.task,
            run.attempt,
            engine::Preparation::Conflicted { tag: item.tag, head },
        );
        self.world.send(event);
    }
}

impl D {
    /// The producer of `change` that was left unanswered after it reported a checked head goes on: it commits
    /// again and finishes with its change, as an implementer does by default.
    pub fn go_on(&mut self, change: u64) {
        let run = self.world.assigned[..self.agents.runs]
            .iter()
            .rev()
            .find(|run| run.requester == tasks::Party::Task(change))
            .cloned()
            .unwrap_or_else(|| panic!("change {change} has no run to go on"));
        self.implementer(&run);
    }
}
