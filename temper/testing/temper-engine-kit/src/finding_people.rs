//! What the project's owner does with a finding on its page, beyond filing and routing it.
use crate::palette::HOME;
use crate::{D, TICKS};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::forge_routes::Until;
use temper_engine_domain_world::starting::send_application;

impl D {
    /// The owner routes the finding `number` to the task `task`, as the findings page lets them, and learns
    /// whether it was kept: the refusal's words where the task is no live goal.
    ///
    /// # Errors
    /// The words the route was refused in.
    pub fn try_route_finding(&mut self, number: u32, task: u64) -> Result<(), String> {
        let key = self.next_key();
        let before = self.world.finding_triages.len();
        let triage = forge::TriageFinding { project: HOME, number, act: forge::Triage::Route(task) };
        send_application(&mut self.world, key, u64::from(key), engine::Application::TriageFinding(triage));
        self.world.until(Until::Ready);
        for _ in 0..TICKS {
            if self.world.finding_triages.len() > before {
                break;
            }
            self.world.tick();
        }
        match self.world.finding_triages.get(before) {
            Some(forge::TriageFindingAnswer::Triaged) => Ok(()),
            Some(forge::TriageFindingAnswer::Refused(why)) => {
                Err(String::from_utf8_lossy(&why.words(HOME, number, b"")).into_owned())
            }
            other => panic!("the route's answer: {other:?}"),
        }
    }
}
