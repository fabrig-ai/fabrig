//! The ways a test can start work in, and what it asks of them. The core of the kit never matches on a way:
//! a way says how it starts, and the agents answer for the charters it runs.
use crate::D;
use jig_domain_tasks as tasks;
use skein_fake_forge_domain::{self as fake, api as raw};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::starting;
use temper_engine_forge_world::translate;

/// How a way starts its work.
#[derive(Clone, Copy, Debug)]
pub enum Starts {
    /// A named way of the project.
    StartWork { way: &'static str },
    /// A chat.
    StartChat,
}

/// A way a test can start work in.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub name: &'static str,
    pub starts: Starts,
}

impl Way {
    /// A way of the project's own, as `D::add_way` committed it.
    #[must_use]
    pub const fn project(name: &'static str) -> Way {
        Way { name, starts: Starts::StartWork { way: name } }
    }
}

/// A goal: changes into its own branch, landed in main when done.
pub const GOAL: Way = Way { name: "goal", starts: Starts::StartWork { way: "goal" } };
/// A change: written, reviewed and landed in main.
pub const CHANGE: Way = Way { name: "change", starts: Starts::StartWork { way: "change" } };
/// A milestone: design first; each goal started under it is built on its own branch and lands when done.
pub const MILESTONE: Way = Way { name: "milestone", starts: Starts::StartWork { way: "milestone" } };
/// A branch handed in: the stock `land` way, whose producer is the person's pushed branch.
pub const LAND: Way = Way { name: "land", starts: Starts::StartWork { way: "land" } };
/// A chat.
pub const CHAT: Way = Way { name: "chat", starts: Starts::StartChat };

/// A file's path and bytes.
pub(crate) type File = (Box<[u8]>, Box<[u8]>);

/// What a test asks of a way: words, the files its producers commit, a budget, where it goes into.
#[derive(Clone, Debug)]
pub struct Ask {
    pub(crate) words: Box<[u8]>,
    pub(crate) files: Vec<File>,
    pub(crate) budget: Option<u64>,
    pub(crate) into: Option<u64>,
    pub(crate) branch: Option<Box<[u8]>>,
    pub(crate) pushed: bool,
    pub(crate) at: Option<u64>,
    pub(crate) after: Vec<u64>,
    pub(crate) project: Option<u32>,
    pub(crate) repository: Option<forge::DraftRepository>,
}

impl Ask {
    #[must_use]
    pub fn words(words: impl AsRef<[u8]>) -> Self {
        Self {
            words: words.as_ref().into(),
            files: Vec::new(),
            budget: None,
            into: None,
            branch: None,
            pushed: false,
            at: None,
            after: Vec::new(),
            project: None,
            repository: None,
        }
    }

    /// A file the work's producers commit; repeatable. A goal makes one change for each.
    #[must_use]
    pub fn file(mut self, path: impl AsRef<[u8]>, bytes: impl AsRef<[u8]>) -> Self {
        self.files.push((path.as_ref().into(), bytes.as_ref().into()));
        self
    }

    #[must_use]
    pub fn budget(mut self, budget: u64) -> Self {
        self.budget = Some(budget);
        self
    }

    /// Hand in a branch: the kit pushes the ask's files onto a new branch of this name off main, as the owner, and
    /// the work starts from it.
    #[must_use]
    pub fn branch(mut self, name: impl AsRef<[u8]>) -> Self {
        self.branch = Some(name.as_ref().into());
        self
    }

    /// Hand in a branch the person already pushed (or never did), as `D::hand_in` made it, taken at the commit
    /// `at` where one is named: the kit pushes nothing, and the engine finds the branch missing or moved.
    #[must_use]
    pub fn from(mut self, branch: impl AsRef<[u8]>, at: Option<u64>) -> Self {
        self.branch = Some(branch.as_ref().into());
        self.pushed = true;
        self.at = at;
        self
    }

    /// The project the work runs in: the home project (1) unless named, as the adoption of a GitHub repository made
    /// one.
    #[must_use]
    pub const fn project(mut self, project: u32) -> Self {
        self.project = Some(project);
        self
    }

    /// The repository the work is asked to run in, as `--repository OWNER/NAME` names it.
    #[must_use]
    pub fn repository(mut self, owner: impl AsRef<[u8]>, name: impl AsRef<[u8]>) -> Self {
        self.repository = Some(forge::DraftRepository { owner: owner.as_ref().into(), name: name.as_ref().into() });
        self
    }

    /// The tasks the work waits for.
    #[must_use]
    pub fn after(mut self, tasks: &[u64]) -> Self {
        self.after = tasks.to_vec();
        self
    }

    /// Where the work goes into: a goal started under a milestone, which the milestone's `gathers` names the way of.
    #[must_use]
    pub fn into(mut self, task: u64) -> Self {
        self.into = Some(task);
        self
    }
}

impl D {
    /// Start work in a way, as `starting::start` does, and keep the asked files for its producers.
    pub fn work(&mut self, way: &Way, ask: Ask) -> u64 {
        let (answer, ask) = self.begin(way, ask);
        self.settle(way, answer, ask)
    }

    /// Ask the engine to start work in a way: its answer, and the ask as it is left for `settle`.
    pub(crate) fn begin(&mut self, way: &Way, mut ask: Ask) -> (engine::ApplicationAnswer, Ask) {
        let from = ask.branch.take().map(|branch| {
            if !ask.pushed {
                self.push_branch(&branch, &std::mem::take(&mut ask.files));
            }
            let at = ask.at.map(|commit| forge::commit_text(&translate::commit(commit)));
            engine::ways::work::WorkFrom { branch, at }
        });
        let project = ask.project.unwrap_or(HOME);
        let key = self.next_key();
        let answer = match way.starts {
            Starts::StartWork { way: name } => {
                // Under a milestone, no way is named: the milestone's `gathers` chooses.
                let mut call = starting::call(ask.into.is_none().then_some(name.as_bytes()));
                call.project = project;
                call.words = std::mem::take(&mut ask.words);
                call.into = ask.into;
                call.repository = ask.repository.take();
                call.from = from;
                call.after = std::mem::take(&mut ask.after).into();
                if let Some(budget) = ask.budget {
                    call.values.budget = Some(tasks::TemplateBudget::Amount(budget));
                }
                starting::start(&mut self.world, key, call)
            }
            Starts::StartChat => starting::begin_chat(
                &mut self.world,
                key,
                temper_engine_domain::StartChat {
                    project,
                    words: std::mem::take(&mut ask.words),
                    budget: ask.budget.map(tasks::TemplateBudget::Amount),
                    deadline: None,
                    llm: None,
                    after: std::mem::take(&mut ask.after).into(),
                },
            ),
        };
        (answer, ask)
    }

    /// Take the answer of `begin`: the task it started, with its files kept for its producers.
    pub(crate) fn settle(&mut self, way: &Way, answer: engine::ApplicationAnswer, ask: Ask) -> u64 {
        let project = ask.project.unwrap_or(HOME);
        // A goal under a milestone starts in the milestone's way, which the milestone's `gathers` chose.
        let task = if ask.into.is_some() {
            let engine::ApplicationAnswer::Work(forge::WorkOutcome::Started { task, .. }) = answer else {
                panic!("start refused: {answer:?}")
            };
            task
        } else {
            starting::started(answer, way.name.as_bytes()).0
        };
        self.files.insert(task, ask.files);
        self.projects.insert(task, project);
        task
    }
}

/// The home project, where work runs unless it names another.
pub(crate) const HOME: u32 = 1;

/// The forge user who owns the home repository, as its owner signs in.
pub(crate) const OWNER: u64 = 1;

impl D {
    /// The person pushes a new branch `name` off main with one file on it, as the owner does: returns its commit.
    pub fn hand_in(&mut self, name: &[u8], path: &str, bytes: &str) -> u64 {
        self.push_branch(name, &[(path.as_bytes().into(), bytes.as_bytes().into())]);
        self.tip(name).expect("the branch just pushed")
    }

    /// Push `files` onto a new branch `name` off main, a commit for each, as the owner does.
    fn push_branch(&mut self, name: &[u8], files: &[File]) {
        let world = &mut self.world;
        let base = world.main_tip();
        let created = world.external(OWNER, raw::Op::Git(raw::Git::Create { branch: name.into(), commit: base }));
        assert_eq!(created, raw::Answer::Branch(raw::Created::Created), "the branch {name:?} is new");
        for (path, bytes) in files {
            world.fake_env.limits.limits.content_bytes =
                world.fake_env.limits.limits.content_bytes.max(u32::try_from(bytes.len()).expect("a bounded file"));
            fake::advance(&mut world.fake, &world.fake_env, b"org/repo", name, path, bytes, OWNER)
                .expect("the owner pushes the file");
        }
    }
}
