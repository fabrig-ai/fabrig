//! The scripted agents: each does the obvious thing for its charter's run or its kind's job, and a run or job
//! nobody scripted panics naming it. Agents are keyed by the run's charter name or the job's kind, never by way.
use crate::{CHANNEL, D};
use jig_domain_host as host;
use jig_domain_tasks as tasks;
use skein_fake_forge_domain::{self as fake};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use temper_engine_domain as engine;
use temper_engine_domain::{Key, Record};
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_forge_change::{Delegate, Repair};
use temper_engine_forge_world::{self as forge_world, translate};
use temper_protocol_worker_wire::v1::{self, Record as _};

/// What the agents remember between runs.
#[derive(Default)]
pub(crate) struct Agents {
    /// Runs of `World::assigned` already acted on.
    pub(crate) runs: usize,
    /// A goal's changes, once it has started them.
    goals: BTreeMap<u64, Vec<u64>>,
    calls: u64,
    /// The questions a goal's default has answered.
    answered: BTreeSet<u64>,
    /// The holds for spent questions a goal's default has released, by message.
    released: BTreeSet<u64>,
}

/// The stock charters' names, by number.
pub(crate) fn charters() -> &'static BTreeMap<u32, Box<[u8]>> {
    static NAMES: OnceLock<BTreeMap<u32, Box<[u8]>>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let defaults = temper_engine_domain_world::starting::stock_defaults();
        defaults
            .charters
            .iter()
            .filter_map(|charter| charter.name.as_ref().map(|name| (charter.number, name.clone())))
            .collect()
    })
}

pub(crate) fn live(world: &engine_world::World, task: u64) -> &tasks::TaskRecord {
    match world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task)))) {
        Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) => row,
        _ => panic!("task {task} is not live"),
    }
}

fn ended(world: &engine_world::World, task: u64) -> bool {
    world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task))))
}

use temper_engine_domain_world::forge_routes as engine_world;

impl D {
    /// Act on the runs and jobs the world has handed out since the last time. True when there was any.
    pub(crate) fn act(&mut self) -> bool {
        let mut acted = false;
        while let Some(run) = self.world.assigned.get(self.agents.runs).map(|run| run.assignment.clone()) {
            self.agents.runs += 1;
            acted = true;
            // A run of a project charter goes by the charter's name; it acts by the stock role it was told, or its own.
            let name = match live(&self.world, run.task).scope() {
                Some(tasks::CharterRef::Project(name)) => name.clone(),
                _ => charters().get(&run.charter).cloned().unwrap_or_else(|| Box::from(&b"?"[..])),
            };
            if self.scripted(&run, &name) {
                continue;
            }
            if matches!(
                run.workspace.repositories.first().map(|item| &item.start),
                Some(engine::ForgeStart::Merge { .. })
            ) {
                self.resolve(&run);
                continue;
            }
            let role =
                self.roles.iter().find(|(charter, _)| charter.as_bytes() == name.as_ref()).map(|(_, role)| *role);
            match role.map_or(name.as_ref(), str::as_bytes) {
                b"goal" => self.goal(&run),
                b"implementer" => self.implementer(&run),
                b"reviewer" => self.finish(
                    &run,
                    tasks::TaskResult::Verdict {
                        raised: Box::new([]),
                        code: 1,
                        fields: Box::new([]),
                        words: b"approved".as_slice().into(),
                    },
                ),
                b"triager" => self.triage(&run),
                b"status" => self.write_status(&run),
                b"ask-temper" => self.park(&run),
                b"chat" => self
                    .finish(&run, tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() }),
                other => panic!(
                    "no script for the run of task {} under charter {} ({})",
                    run.task,
                    run.charter,
                    String::from_utf8_lossy(other)
                ),
            }
        }
        while !self.world.jobs.is_empty() {
            let job = self.world.jobs.remove(0);
            acted = true;
            match job.kind.0 {
                forge_top::LAND_KIND => self.land(&job),
                forge_top::MERGE_KIND => self.merge(&job),
                forge_top::CLOSE_KIND => self.close_check(&job),
                forge_top::WRITE_KIND => self.write(&job),
                other => panic!("no script for the job of kind {other}"),
            }
        }
        acted
    }

    /// How many runs of the task the agents have acted on.
    #[must_use]
    pub fn runs(&self, task: u64) -> usize {
        self.world.assigned[..self.agents.runs].iter().filter(|run| run.task == task).count()
    }

    /// A call number no earlier call of the kit used.
    pub(crate) fn call_number(&mut self) -> u64 {
        self.agents.calls += 1;
        1000 + self.agents.calls
    }

    pub(crate) fn finish(&mut self, run: &engine::Assignment, result: tasks::TaskResult) {
        let end = tasks::End::Finished { result, cancel_delegates: false };
        let event = self.world.protocol.answer(CHANNEL, run.task, run.attempt, 5, end, engine::Parts::none());
        self.world.send(event);
    }

    /// The goal's first run starts a change for each file it was asked and parks; once they ended it reports.
    fn goal(&mut self, run: &engine::Assignment) {
        self.answer_questions(run);
        self.release_spent(run);
        self.write_report(run);
        self.write_plan(run);
        if self.repair(run) {
            return;
        }
        let Some(changes) = self.agents.goals.get(&run.task).cloned() else {
            let files = self.files.get(&run.task).cloned().unwrap_or_default();
            if files.is_empty() {
                self.report_goal(run);
                return;
            }
            // A goal asked to repair findings names them in each change, as the words it was given say.
            let mut claims = String::new();
            for line in String::from_utf8_lossy(&live(&self.world, run.task).spec.words).lines() {
                if line.starts_with("Fixes-finding: ") {
                    claims.push('\n');
                    claims.push_str(line);
                }
            }
            let batch = files
                .iter()
                .map(|(path, _)| {
                    let words = if claims.is_empty() {
                        format!("Add {}", String::from_utf8_lossy(path))
                    } else {
                        format!("Add {}\n{claims}", String::from_utf8_lossy(path))
                    };
                    let mut call = engine::ChangeCall::words(words.into_bytes().into_boxed_slice(), None);
                    call.recipe = Some(b"change".as_slice().into());
                    engine::StartCall { call, advisor: None, agree: None, wake_mark: false }
                })
                .collect();
            let number = self.call_number();
            let answer = self.world.scripted_call(run, number, engine::Tool::Start { batch });
            let engine::CallAnswer::Delegated(changes) = answer else { panic!("the goal's start: {answer:?}") };
            assert_eq!(changes.len(), files.len(), "one change for each file");
            for (change, file) in changes.iter().zip(files) {
                self.files.insert(change.task, vec![file]);
            }
            self.agents.goals.insert(run.task, changes.iter().map(|change| change.task).collect());
            self.park(run);
            return;
        };
        if changes.iter().all(|change| ended(&self.world, *change)) {
            self.report_goal(run);
        } else {
            self.park(run);
        }
    }

    pub(crate) fn park(&mut self, run: &engine::Assignment) {
        self.world.scripted_read_inbox(run);
        let turns = live(&self.world, run.task).turn();
        let mut event =
            self.world.protocol.answer(CHANNEL, run.task, run.attempt, 0, tasks::End::Parked, engine::Parts::none());
        let engine::Event::Worker(engine::WorkerInput::Link {
            link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
            ..
        }) = &mut event
        else {
            panic!("worker answer")
        };
        answer.turns = turns;
        self.world.send(event);
    }

    /// Answer what the goal heard: a question passed up from a change with `Proceed`, or, once the person's card
    /// that the goal deferred it for has its result, with the person's words.
    fn answer_questions(&mut self, run: &engine::Assignment) {
        let person = run.messages.iter().find_map(|word| match (&word.kind, word.from) {
            (tasks::MessageKind::Result(_), tasks::Party::Task(_)) => Some(word.words.clone()),
            _ => None,
        });
        for word in &run.messages {
            let tasks::Party::Task(change) = word.from else { continue };
            let (question, words) = match &word.kind {
                tasks::MessageKind::Question => (word.number, b"Proceed".as_slice().into()),
                tasks::MessageKind::DeferralMet { question } => {
                    (*question, person.clone().unwrap_or_else(|| b"Proceed".as_slice().into()))
                }
                _ => continue,
            };
            if self.agents.answered.insert(question) {
                let number = self.call_number();
                self.world.goal_answer(run, number, change, question, &words);
            }
        }
    }

    /// A change of the goal held for its spent questions says so to the goal: release it, so that the question it
    /// holds passes up to the goal, which answers it as it answers the others.
    fn release_spent(&mut self, run: &engine::Assignment) {
        for word in &run.messages {
            let tasks::Party::Task(change) = word.from else { continue };
            if !word.words.starts_with(b"its questions are spent") || !self.agents.released.insert(word.number) {
                continue;
            }
            let row = live(&self.world, change);
            if !matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Procedure, .. }) {
                continue;
            }
            let revision = row.revisions.hold;
            let number = self.call_number();
            let answer =
                self.world.scripted_call(run, number, engine::Tool::Release { target: change, revision, again: None });
            assert!(
                matches!(answer, engine::CallAnswer::Revised { .. }),
                "the goal's release of change {change} was refused: {answer:?}"
            );
        }
    }

    /// Finish a goal that may have heard messages: read them, then report.
    fn report_goal(&mut self, run: &engine::Assignment) {
        self.world.scripted_read_inbox(run);
        let turns = live(&self.world, run.task).turn();
        let key = Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(run.task)));
        let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(proof)))) =
            self.world.store.rows.get(&key)
        else {
            panic!("the goal's run proof");
        };
        let read = proof.turn.as_ref().and_then(|turn| turn.read);
        let end = tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: b"Ready to land".as_slice().into() },
            cancel_delegates: false,
        };
        let mut event = self.world.protocol.answer(CHANNEL, run.task, run.attempt, 5, end, engine::Parts::none());
        let engine::Event::Worker(engine::WorkerInput::Link {
            link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
            ..
        }) = &mut event
        else {
            panic!("worker answer")
        };
        answer.turns = turns;
        answer.read = read.map(skein_lib::Token::new);
        self.world.send(event);
    }

    /// Commit the change's files on its base tip, push them, and finish with the change. A repair of its CI or of
    /// a person's request for changes commits `kit/<change>.fix` on the branch tip instead.
    pub(crate) fn implementer(&mut self, run: &engine::Assignment) {
        self.push_files(run);
        self.finish_with_change(run);
    }

    /// Commit the change's files (or a repair's fix) and push them as the producer's head.
    pub(crate) fn push_files(&mut self, run: &engine::Assignment) {
        let tasks::Party::Task(change) = run.requester else {
            panic!("the producer of task {} has no change", run.task)
        };
        let row = self.world.store.change(change).expect("the producer's change");
        // A repair of the change's CI, or of a person's request, commits its fix, whatever files the change was asked for.
        let repair = matches!(
            row.delegate,
            Some((task, Delegate::Repair(Repair::Ci | Repair::Review { .. }))) if task == run.task
        );
        let files = if repair {
            vec![(format!("kit/{change}.fix").into_bytes().into_boxed_slice(), b"fixed".as_slice().into())]
        } else {
            self.files.get(&change).cloned().filter(|files| !files.is_empty()).unwrap_or_else(|| {
                vec![(format!("kit/{change}.md").into_bytes().into_boxed_slice(), b"added".as_slice().into())]
            })
        };
        let world = &mut self.world;
        let item = &run.workspace.repositories[0];
        let branch = item.push.clone().expect("the producer's branch");
        let repository = skein_lib::bytes::concat(&[&item.owner, b"/", &item.name]);
        let mut head = world
            .fake
            .branch(&repository, &branch)
            .or_else(|| world.fake.branch(&repository, &row.base))
            .expect("the change's base tip");
        for (path, bytes) in &files {
            head = world.worker_commit(head, path, bytes);
        }
        world.worker_push((CHANNEL, run.task, run.attempt), item, &branch, head, 2);
    }

    /// Finish with the change, whatever was pushed: the change finds its branch as it is.
    pub(crate) fn finish_with_change(&mut self, run: &engine::Assignment) {
        let tasks::Contract::Change { connector, .. } = live(&self.world, run.task).contract else {
            panic!("the producer's change contract")
        };
        let provider = run.workspace.repositories.first().map_or(forge_world::REPO, |item| item.provider);
        let result = tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(b"Add files".as_slice().into()),
            connector,
            kind: 2,
            resource: forge_top::tag(provider.forge, provider.repository),
            words: b"pushed".as_slice().into(),
        };
        self.finish(run, result);
    }

    /// The land job: squash a member onto the branch, or push the proved commit; then answer Landed, or answer
    /// the conflict where the member and the branch changed a file differently.
    fn land(&mut self, job: &host::JobAssignment) {
        let request = forge_top::jobs::land_request(&job.spec).expect("a land request");
        if let v1::Land::Member(spec) = &request.land {
            let below = fake::commit_count(&request.tip).expect("the branch tip is a fake commit");
            let head = fake::commit_count(&spec.head).expect("the member head is a fake commit");
            let conflicts = self.land_conflicts(below, head);
            if !conflicts.is_empty() {
                let mut files = skein_lib::List::with_capacity(u32::try_from(conflicts.len()).expect("bounded"));
                for file in conflicts {
                    files.push(file).expect("a bounded list of files");
                }
                let result =
                    v1::LandAnswer::Conflict(v1::Files { files }).encode(&v1::CEILINGS).expect("a bounded answer");
                self.answer_land(job, result);
                return;
            }
        }
        let world = &mut self.world;
        let commit = match &request.land {
            v1::Land::Member(spec) => {
                assert_eq!(spec.combine, v1::LandCombine::Squash, "the kit lands members squashed");
                let below = fake::commit_count(&request.tip).expect("the branch tip is a fake commit");
                let head = fake::commit_count(&spec.head).expect("the member head is a fake commit");
                let files =
                    forge_world::landings::stack_files(&world.fake, below, head, world.fake_env.limits.limits.commits);
                fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(below), None, files, &spec.squash)
                    .expect("the land job squashes the member")
            }
            v1::Land::Commit(commit) => fake::commit_count(&commit.commit).expect("the proved commit is a fake commit"),
        };
        world.job_push(CHANNEL, job, &request.branch, commit, 2);
        let result = v1::LandAnswer::Landed(v1::Commit { commit: translate::commit(commit) })
            .encode(&v1::CEILINGS)
            .expect("a bounded land result");
        self.answer_land(job, result);
    }

    /// End the land job with its answer.
    fn answer_land(&mut self, job: &host::JobAssignment, result: Box<[u8]>) {
        let end = self.world.protocol.answer_job(
            CHANNEL,
            job.run.raw(),
            job.attempt.raw(),
            host::JobEnding::Finished { result, work: host::Work { left: None, saved: None } },
        );
        self.world.send(end);
    }
}
