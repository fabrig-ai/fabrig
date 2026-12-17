//! The scripted CI: each new branch head of the home repository with no `build` verdict passes.
use crate::D;
use skein_fake_forge_domain::api as raw;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_forge_world::{self as forge_world, translate};

impl D {
    /// Judge the heads not yet judged. True when any got a verdict.
    pub(crate) fn pass_ci(&mut self) -> bool {
        let heads: Vec<(Box<[u8]>, u64)> =
            self.world.fake.branches(b"org/repo").iter().map(|(branch, head)| (branch.clone(), *head)).collect();
        let mut passed = false;
        for (branch, head) in heads {
            if !self.judged.insert(head) {
                continue;
            }
            let answer = self.world.fake.inspect(
                &self.world.fake_env.limits,
                b"org/repo",
                &raw::Read::Statuses { commit: head },
            );
            let judged = matches!(&answer, Ok(raw::Answer::Statuses(statuses)) if statuses.iter().any(|status| status.context.as_ref() == b"build" && status.state != raw::Check::Pending));
            if judged {
                continue;
            }
            // A status written as the worker alone sends no fake Actions delivery: hint the commit and the branch.
            let write = raw::Write::Status {
                commit: head,
                context: b"build".as_slice().into(),
                state: raw::Check::Passed,
                description: Box::new([]),
                link: Box::new([]),
            };
            assert_eq!(self.world.external(1, raw::Op::Write(write)), raw::Answer::Done, "the status of {head}");
            for change in
                [skein_forge::api::Change::Commit(translate::commit(head)), skein_forge::api::Change::Branch(branch)]
            {
                let hint = skein_forge::api::Hint { repository: forge_world::REPO, change, key: None };
                self.world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint { hint })));
            }
            passed = true;
        }
        passed
    }
}
