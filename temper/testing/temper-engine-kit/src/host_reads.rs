//! A run's reads and amendments of the tasks around it, as its host answers them: a task named at the spec
//! revision it holds, and the revision a stale call is told.
use crate::D;
use crate::agents::live;
use temper_engine_domain as engine;
use temper_engine_domain_world::fixtures::task_amendment;

/// The reason the kit gives an amendment a run makes.
const REASON: &[u8] = b"Follow the agreed order";

impl D {
    /// The spec revision a live task holds now.
    #[must_use]
    pub fn spec_revision(&self, task: u64) -> u64 {
        live(&self.world, task).revisions.spec
    }

    /// A run's call to amend the live task's specification to `words`, naming the spec `revision` it read.
    #[must_use]
    pub fn amending(&self, task: u64, revision: u64, words: &str) -> engine::Tool {
        let amendment = task_amendment(Some(words.as_bytes()), None, REASON);
        engine::Tool::Amend { keep_parameters: false, target: task, revision, amendment }
    }
}

/// The spec revision an amend was told its task had moved to, none for any other answer.
#[must_use]
pub fn moved_spec(answer: &engine::CallAnswer) -> Option<u64> {
    match answer {
        engine::CallAnswer::Moved { now: jig_domain_people::Moved::Spec { revision }, .. } => Some(*revision),
        _ => None,
    }
}
