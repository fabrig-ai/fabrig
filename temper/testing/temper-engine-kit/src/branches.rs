//! A goal's branch: what its person does to the work that holds it.
use crate::D;
use jig_domain_contract::ops::Op;

impl D {
    /// Cancel a task, as its person does, in these words: a goal's landing, or the goal itself.
    pub fn cancel_task(&mut self, task: u64, reason: &str) {
        self.act_on(task, Op::Cancel { task, reason: reason.as_bytes().into(), grace: None });
    }
}
