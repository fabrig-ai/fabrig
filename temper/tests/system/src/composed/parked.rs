//! A parked producer's delivered and saved edits across a moved landing
//! branch (temper/docs/design/domain/worker/checkouts.md, **Saved work**).
use super::{Script, VecDeque, World, call, engine, questioning_config, run, tasks};

// The goal creates the waiting change and its producer before the independent change runs.
const CHANGE: u64 = 2;
const PRODUCER: u64 = 4;
// The clean story resumes three times; each activation uses the composed world's landing patience.
const RESUMES: u32 = 3;

impl World {
    /// A goal's producer delivers one edit, writes two more, and asks;
    /// the independent change moves the goal to `moved_path`.
    #[must_use]
    pub fn parked_edits(seed: u64, moved_path: &[u8], script: Script) -> Self {
        let goal = Script {
            pace: None,
            cue: b"You run one goal.".as_slice().into(),
            turns: Box::new([
                call(b"start", br#"{"batch":[{"recipe":"waiting","words":"Make edits and keep saved work","questions":"up"},{"recipe":"change","words":"Advance the goal"}]}"#),
                call(b"wait", b"{}"),
            ]),
        };
        let mut world = Self::configured_with(seed, goal.clone(), true, questioning_config);
        super::questioning_way(&mut world);
        world.work_start.entry = Some(super::work_start::work(b"goal", b"Run the goal and its changes.", 600));
        let write = serde_json::to_vec(&serde_json::json!({
            "path": std::str::from_utf8(moved_path).expect("fixture path"),
            "content": "goal moved\n",
        }))
        .expect("fixture write");
        let moving = Script {
            pace: None,
            cue: b"Run only what your change needs".as_slice().into(),
            turns: Box::new([
                call(b"write", &write),
                call(b"finish", br#"{"title":"Advance the goal","body":"Give the waiting producer new context."}"#),
            ]),
        };
        world.scripts = VecDeque::from([goal, script, moving]);
        world
    }

    /// Answers each question in turn, then checks the delivered head.
    pub fn continue_parked_edits(&mut self, files: &[(&[u8], &[u8])]) {
        self.until_producer_answer(0);
        assert!(matches!(self.agent().answer(), run::Answer::Parked { .. }));
        let mut attempt = self.assignment().attempt;
        let branch = self.assignment().workspace.repositories[0].push.clone().expect("producer push branch");
        let first = self.forge.branch(b"org/repo", &branch).expect("first delivery exists");
        let base = self.reviewed_change().base.clone();
        let goal = self.advance_goal_for_producer(&base);
        let mut starts = Vec::new();
        for resume in 0..RESUMES {
            let until = self.landing_patience();
            loop {
                let key = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(CHANGE)));
                if matches!(self.store.rows.get(&key),
                    Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))))
                    if !row.questions.is_empty())
                    || !self.landing_tick(until)
                {
                    break;
                }
            }
            let spawns = self.observed.spawns;
            self.answer_producer_question();
            for _ in 0..super::STEPS {
                self.wait_tick();
                if self.assignment().task == PRODUCER
                    && self.assignment().attempt > attempt
                    && self.observed.spawns > spawns
                    && !self.lanes[0].process.prepared()
                {
                    break;
                }
            }
            if self.assignment().task != PRODUCER {
                let prompt = self.agent().prompts().last().expect("goal prompt");
                let outputs: Vec<_> = prompt
                    .messages
                    .iter()
                    .flat_map(|m| &m.parts)
                    .filter_map(|part| {
                        if let skein_fake_llm_domain::api::Part::ToolOutput { output, .. } = part {
                            Some(String::from_utf8_lossy(output))
                        } else {
                            None
                        }
                    })
                    .collect();
                panic!(
                    "the producer must resume after answer {resume}: {outputs:?}; {:?}",
                    self.store.change(CHANGE).map(|row| row.change.state)
                );
            }
            let repository = &self.assignment().workspace.repositories[0];
            starts.push((
                repository.start.clone(),
                repository.save.clone(),
                self.agent().disk().files().get(b"repo/kept.txt".as_slice()).map(|bytes| bytes.to_vec()),
            ));
            self.until_producer_answer(attempt);
            if matches!(self.agent().answer(), run::Answer::Accepted { .. }) {
                let head = self.forge.branch(b"org/repo", &branch).expect("final delivery exists");
                for (path, content) in files {
                    self.assert_producer_file(head, path, content);
                }
                assert!(self.forge.is_ancestor(first, head), "the first delivery remains an ancestor");
                assert!(self.forge.is_ancestor(goal, head), "the goal tip remains an ancestor");
                for (start, save, kept) in starts {
                    assert!(
                        matches!(start, engine::ForgeStart::Merge { branch, .. } if Some(branch.as_ref()) == save.as_deref()),
                        "each resumed producer merges its saved branch"
                    );
                    assert_eq!(
                        kept.as_deref(),
                        Some(b"saved work\n".as_slice()),
                        "saved edits are on the worker's disk at the run's start"
                    );
                }
                self.run();
                return;
            }
            assert!(matches!(self.agent().answer(), run::Answer::Parked { .. }));
            attempt = self.assignment().attempt;
            self.run();
        }
        panic!("the producer did not finish after its questions");
    }
}
