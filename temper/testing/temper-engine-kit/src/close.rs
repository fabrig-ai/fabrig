//! A goal's close: the deployment that has the close job, and the close command that settles the goal's status or
//! refuses it, as the goal's `.temper/hooks/close` does.
use crate::{CHANNEL, D, deploy_with};
use jig_domain_host as host;
use jig_domain_link::JobBound;
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_fake_forge_domain::{self as fake, api as raw};
use std::fmt::Write as _;
use temper_engine_domain as engine;
use temper_engine_forge_world::translate;
use temper_engine_service_vocabulary::limits::close_bound as stock_close_bound;

/// What a close command answers when it settled the goal's status.
const SETTLED: &[u8] = br#"{"settled":["status"]}"#;
/// What a close command answers when it settled nothing and pushed no commit.
const NOTHING: &[u8] = br#"{"settled":[]}"#;
/// The commit tree a refusal names; the engine takes it as it comes.
const TREE: &str = "2222222222222222222222222222222222222222";
/// The description of the goal's report note.
const REPORT_DESCRIPTION: &str = "report: the goal's work so far.";
/// The test counts a refusal is made against.
const COUNTS: [u8; 32] = [0x33; 32];

/// The close job as the kit's worker takes it: its result has room for a long refusal.
pub(crate) fn close_bound() -> JobBound {
    JobBound { result: 8192, ..stock_close_bound() }
}

/// A deployment of its own whose goals close once their work lands: a close job, and a closer made for each goal.
/// The close command settles the goal's status unless a test told it to refuse (`close_refuses`).
#[must_use]
pub fn deploy_closing() -> D {
    deploy_with(|limits| {
        limits.close_kind = Some(true);
        limits.goal_closer = true;
    })
}

impl D {
    /// The next close command of the goal's close fails with these failures, as the close check names them in
    /// its refusal: the close holds, and a release asks again.
    pub fn close_refuses(&mut self, goal: u64, failures: &[&str]) {
        self.refusals.push((goal, failures.iter().map(|failure| (*failure).to_owned()).collect()));
    }

    /// The next close command of the goal's close has nothing to settle: it pushes no commit.
    pub fn close_settles_nothing(&mut self, goal: u64) {
        self.quiet_closes.push(goal);
    }

    /// The goal's first run writes this report, as its note, before it starts any change: what it says of what it
    /// asked and what it left.
    pub fn goal_reports(&mut self, goal: u64, report: &str) {
        self.reports.insert(goal, report.to_owned());
    }

    /// The goal, when a held task escalates to it, starts a change for this file and parks, leaving the task held: its
    /// next wake only. Work that lands in the goal's branch supersedes a held close.
    pub fn goal_repairs(&mut self, goal: u64, path: &str, bytes: &str) {
        self.repairs.insert(goal, (path.to_owned(), bytes.to_owned(), false));
    }

    /// Like `goal_repairs`, and the goal releases the held task once it has started the repair: the task waits for
    /// the repair, then goes on.
    pub fn goal_repairs_and_releases(&mut self, goal: u64, path: &str, bytes: &str) {
        self.repairs.insert(goal, (path.to_owned(), bytes.to_owned(), true));
    }

    /// The owner moves main to the tip of this branch of the home repository: main holds the work the branch has.
    pub fn main_takes(&mut self, branch: &str) {
        let head = self.world.fake.branch(b"org/repo", branch.as_bytes()).expect("the branch to take");
        let old = self.world.fake.branch(b"org/repo", b"main").expect("main");
        let push = raw::Git::Push { branch: b"main".as_slice().into(), commit: head, expected: Some(old) };
        assert_eq!(
            self.world.external(crate::palette::OWNER, raw::Op::Git(push)),
            raw::Answer::Pushed(raw::Pushed::Pushed),
            "the owner moves main to the branch's tip"
        );
    }

    /// The goal heard a held task's escalation and was told to repair: start the repair's change, release the held
    /// task if told to, and park. True when it did.
    pub(crate) fn repair(&mut self, run: &engine::Assignment) -> bool {
        let held = run.messages.iter().find_map(|word| match word.kind {
            tasks::MessageKind::Escalation { task, .. } => Some(task),
            _ => None,
        });
        let Some(held) = held else { return false };
        let Some((path, bytes, release)) = self.repairs.remove(&run.task) else { return false };
        let mut call = engine::ChangeCall::words(format!("Repair {path}").into_bytes().into_boxed_slice(), None);
        call.recipe = Some(b"change".as_slice().into());
        let batch = Box::new([engine::StartCall { call, advisor: None, agree: None, wake_mark: false }]);
        let number = self.call_number();
        let answer = self.world.scripted_call(run, number, engine::Tool::Start { batch });
        let engine::CallAnswer::Delegated(made) = answer else { panic!("the goal's repair did not start: {answer:?}") };
        let [change] = made.as_ref() else { panic!("one change for the repair: {made:?}") };
        self.files.insert(change.task, vec![(path.as_bytes().into(), bytes.as_bytes().into())]);
        if release {
            let revision = crate::agents::live(&self.world, held).revisions.hold;
            let number = self.call_number();
            let answer =
                self.world.scripted_call(run, number, engine::Tool::Release { target: held, revision, again: None });
            assert!(
                matches!(answer, engine::CallAnswer::Revised { .. }),
                "the goal's release of task {held}: {answer:?}"
            );
        }
        self.park(run);
        true
    }

    /// Whether the goal's branch holds the work of main: every file main has, as main has it. A catch-up lands
    /// squashed, so the branch's history does not say.
    fn holds_main(&self, tip: u64, main: u64) -> bool {
        let tree = |commit| &self.world.fake.object(commit).expect("a commit of the fake forge").tree;
        let goal = tree(tip);
        tree(main).iter().all(|(path, content)| goal.get(path) == Some(content))
    }

    /// Write the report the test gave the goal, once, as the goal's note.
    pub(crate) fn write_report(&mut self, run: &engine::Assignment) {
        let Some(report) = self.reports.remove(&run.task) else { return };
        let number = self.call_number();
        let answer = self.world.scripted_call(
            run,
            number,
            engine::Tool::Note {
                entry: notes::New {
                    name: 0,
                    scope: notes::Scope::Goal { project: 1, goal: run.task },
                    description: REPORT_DESCRIPTION.as_bytes().into(),
                    body: report.as_bytes().into(),
                    references: skein_lib::List::with_capacity(1),
                    author: notes::Author::Task { task: run.task, attempt: run.attempt },
                },
                recalled: None,
                headline: None,
                records: Box::new([]),
            },
        );
        assert!(
            matches!(answer, engine::CallAnswer::NoteWritten { .. }),
            "the goal's report was not written: {answer:?}"
        );
    }

    /// The close job: refuse the goal's branch if the test told it to; say it is outdated when main holds
    /// work it lacks; else commit the settled status on the close change's own branch.
    pub(crate) fn close_check(&mut self, job: &host::JobAssignment) {
        let item = self.world.job_workspaces[&job.run.raw()].repositories[0].clone();
        let engine::ForgeStart::Commit(start) = &item.start else {
            panic!("the close job's checkout does not start at the goal's branch tip: {:?}", item.start)
        };
        let tip = fake::commit_count(start).expect("the goal's branch tip is a fake commit");
        let repository = skein_lib::bytes::concat(&[&item.owner, b"/", &item.name]);
        let main = self.world.fake.branch(&repository, b"main").expect("main");
        let refusal = self.refusals.iter().position(|(goal, _)| self.within(job.run.raw(), *goal));
        let result: Box<[u8]> = if let Some(at) = refusal {
            let (_, failures) = self.refusals.remove(at);
            refusal_words(translate::commit(tip), translate::commit(main), &failures).into_bytes().into_boxed_slice()
        } else if !self.holds_main(tip, main) {
            let head =
                String::from_utf8_lossy(&temper_engine_domain_forge::commit_text(&translate::commit(tip))).into_owned();
            format!(r#"{{"outdated":{{"head":"{head}","why":"window"}}}}"#).into_bytes().into_boxed_slice()
        } else if let Some(at) = self.quiet_closes.iter().position(|goal| self.within(job.run.raw(), *goal)) {
            self.quiet_closes.remove(at);
            NOTHING.into()
        } else {
            let own = item.push.clone().expect("the close change's branch");
            let commit = self.world.worker_commit(tip, b"status", &job.run.raw().to_be_bytes());
            self.world.job_push(CHANNEL, job, &own, commit, 2);
            SETTLED.into()
        };
        let end = self.world.protocol.answer_job(
            CHANNEL,
            job.run.raw(),
            job.attempt.raw(),
            host::JobEnding::Finished { result, work: host::Work { left: None, saved: None } },
        );
        self.world.send(end);
    }
}

/// A close check's refusal of the goal's branch `head` against `base`, naming `failures`.
fn refusal_words(head: [u8; 32], base: [u8; 32], failures: &[String]) -> String {
    let hex = |commit: [u8; 32]| {
        let text = temper_engine_domain_forge::commit_text(&commit);
        String::from_utf8_lossy(&text).into_owned()
    };
    let mut names = String::new();
    for (at, failure) in failures.iter().enumerate() {
        if at > 0 {
            names.push(',');
        }
        let _ = write!(names, "\"{}\"", failure.replace('\\', "\\\\").replace('"', "\\\""));
    }
    format!(
        "{{\"refused\":{{\"head\":\"{}\",\"tree\":\"{TREE}\",\"base\":\"{}\",\"counts\":\"{}\",\"failures\":[{names}]}}}}\n",
        hex(head),
        hex(base),
        hex(COUNTS)
    )
}
