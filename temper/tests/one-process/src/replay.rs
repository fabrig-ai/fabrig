//! The kept visit under the forge referee (temper/docs/design/playground.md, 9;
//! skein/docs/design/playground.md, 6.2).

use crate::referee::forge::Forge;
use skein_lib::Time;
use skein_sim_world::Turns;
use temper_playground::{programs, programs::Process, stories, story};

/// The one-process world's forge referee over the playground's composition, observing every turn.
pub struct Refereed {
    forge: Forge,
    finding: Option<String>,
}

impl Turns<Process<()>> for Refereed {
    fn turned(&mut self, _now: Time, processes: &[Process<()>]) {
        if self.finding.is_none() {
            self.finding = self.forge.observe(processes).err();
        }
    }
}

/// The log's digests and the forge referee's verdict at its end, without teardown.
#[derive(Debug)]
pub enum Replayed {
    Complete,
    Incomplete { why: String },
    Differs(skein_playground::replay::Differs),
}

/// Replays the log's text over the story at its seed and start, with the visitor's reach and
/// factory parameters installed; the forge referee judges its end. The log's digests check the visitor's answers.
#[must_use]
#[expect(clippy::result_large_err, reason = "the replay wrapper preserves the complete mismatch diagnostic")]
pub fn whiteboard_arrival(log: &[u8]) -> Replayed {
    let read = match skein_ui_web::log::read(log) {
        Ok(read) => read,
        Err(why) => return Replayed::Incomplete { why: format!("session log refused: {why:?}") },
    };
    if !matches!(read.end, skein_ui_web::log::End::At { .. }) {
        return Replayed::Incomplete { why: "the Whiteboard arrival recording is cut".into() };
    }
    let start = stories::WHITEBOARD.start(read.seed, read.start);
    let mut turns = Refereed { finding: None, forge: Forge::whiteboard_arrival(start.fakes.forge.clone()) };
    let world = temper_playground::world(start);
    let parameters = story::parameters(&world);
    match programs::with(parameters, || skein_playground::replay::replay(world, story::reach(), &read, &mut turns)) {
        Err(differs) => Replayed::Differs(differs),
        Ok(world) => {
            eprintln!("refereed replay: world {} ns, {} world steps", world.now().as_nanos(), world.steps());
            if let Some(why) = turns.finding {
                Replayed::Incomplete { why }
            } else if turns.forge.forge_complete()
                && matches!(&world.processes()[0], Process::Service(service) if service.service.engine_domain().is_some_and(|engine| engine.forge().project_landing_totals(1).1 == 7))
            {
                Replayed::Complete
            } else {
                Replayed::Incomplete {
                    why: "main must hold all seven Whiteboard landings at an observed pushed head or its merge commit"
                        .into(),
                }
            }
        }
    }
}
