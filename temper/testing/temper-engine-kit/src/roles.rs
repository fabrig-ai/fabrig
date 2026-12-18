//! A standing role on a cadence: its turns, the deployment's restart across one, and an amended cadence.
//!
//! The role is of the stock triager's charter, which parks on whatever it hears, made with the cadence the test
//! names. The stock cadence's phase is a Monday of 2026; a test names its own near the deployment's clock, with
//! the period the engine allows at least (an hour).
use crate::agents::live;
use crate::palette::HOME;
use crate::{D, Duration};
use jig_domain_contract::ops::{Amending, Batch, Cadence, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Time, Wall};

/// The stock charter the standing role acts by.
const ROLE: u32 = 14;
/// What the role may spend over its life.
const BUDGET: u64 = 95_000;

impl D {
    /// The wall clock now.
    #[must_use]
    pub fn wall(&self) -> Wall {
        self.world.env.wall
    }

    /// The wall clock `span` from now.
    #[must_use]
    pub fn wall_after(&self, span: Duration) -> Wall {
        Wall::from_nanos(self.world.env.wall.as_nanos().saturating_add(span.as_nanos()))
    }

    /// The owner makes a standing role on `cadence`, as the roles page does, and it parks. Returns its task.
    pub fn seat_cadenced_role(&mut self, cadence: Cadence) -> u64 {
        let ask = self.world.standing(HOME, ROLE, BUDGET, b"Owns the tests");
        let Some(Op::Create { batch: Batch::People(mut batch) }) = ask.ops.into_boxed().into_iter().next() else {
            panic!("the standing role's creation")
        };
        batch[0].cadence = Some(cadence);
        self.act_on(0, Op::Create { batch: Batch::People(batch) });
        self.run_until_quiet();
        self.world
            .store
            .rows
            .values()
            .find_map(|record| match record {
                temper_engine_domain::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
                    if row.executor() == tasks::Executor::Agent { charter: ROLE } =>
                {
                    Some(row.number)
                }
                _ => None,
            })
            .expect("the standing role was made")
    }

    /// The turns of its cadence the role's runs were woken for, in order.
    #[must_use]
    pub fn cadence_turns(&self, role: u64) -> Vec<Wall> {
        let runs = self.world.assigned.iter().filter(|run| run.task == role);
        runs.flat_map(|run| run.messages.iter())
            .filter_map(|word| match word.kind {
                tasks::MessageKind::Cadence { turn } => Some(turn),
                _ => None,
            })
            .collect()
    }

    /// The words the role has not read: what is in its inbox.
    #[must_use]
    pub fn unread(&self, role: u64) -> usize {
        live(&self.world, role).inbox.len()
    }

    /// The owner changes the role's cadence, as the task's amendment page does.
    pub fn amend_cadence(&mut self, role: u64, cadence: Cadence) {
        let revision = live(&self.world, role).revisions.spec;
        let amendment = people::Amendment {
            tracked: None,
            addressed: None,
            instructions: None,
            spec: None,
            wake: None,
            dependencies: None,
            authority: None,
            llm: None,
            reason: b"A new cadence".as_slice().into(),
            cadence: Some(cadence),
            name: None,
        };
        let change = Amending::People { amendment: Box::new(amendment), release: None };
        self.act_on(role, Op::Amend { task: role, revision, change });
        self.run_until_quiet();
    }

    /// The deployment is down for `down` and starts again: its root is new over its store, the worker's link is
    /// made anew, and what fell due while it was down is found by the new root alone.
    pub fn restart_after(&mut self, down: Duration) {
        let world = &mut self.world;
        let at = world.env.now.saturating_add(down);
        world.env.now = at;
        world.env.wall = Wall::from_nanos(at.as_nanos());
        world.fake_env.now = at;
        world.fake_env.wall = world.env.wall;
        world.restart_same();
        crate::hello(world, self.spend, self.closing);
        self.run_until_quiet();
    }

    /// The deployment's clock.
    #[must_use]
    pub fn now(&self) -> Time {
        self.world.env.now
    }

    /// The owner's act in the home project, refused or not, for a test of a refusal.
    pub(crate) fn act_home(&mut self, op: Op) -> Result<people::Outcome, String> {
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        self.act_in(sign_in, ApplicationScope::Project(HOME), op)
    }
}
