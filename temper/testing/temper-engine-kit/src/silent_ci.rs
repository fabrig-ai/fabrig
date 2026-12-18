//! A silent CI: a head whose `build` the runner takes and never reports.
use crate::D;
use skein_fake_forge_domain::api as raw;

impl D {
    /// Run until the task's branch has the head its producer pushed, and leave that head's `build` pending with no
    /// job behind it: the kit's CI has judged the head, and the runner then goes quiet, so the change never reads a
    /// verdict nor a runner. The deployment is not yet quiet when this returns.
    pub fn run_until_ci_silent(&mut self, task: u64) {
        self.run_until("the change's head was left silent", |d| d.silence_head(task));
    }

    fn silence_head(&mut self, task: u64) -> bool {
        let Some(branch) = self.branch_of(task) else { return false };
        let Some(head) = self.world.fake.branch(b"org/repo", &branch) else { return false };
        if self.world.fake.branch(b"org/repo", b"main") == Some(head) || !self.judged.contains(&head) {
            return false;
        }
        let write = raw::Write::Status {
            commit: head,
            context: b"build".as_slice().into(),
            state: raw::Check::Pending,
            description: Box::new([]),
            link: Box::new([]),
        };
        assert_eq!(
            self.world.external_at(b"org/repo", 1, raw::Op::Write(write)),
            raw::Answer::Done,
            "silencing {head}"
        );
        true
    }
}
