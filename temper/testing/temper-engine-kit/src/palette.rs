//! The ways a test can start work in, and what it asks of them. The core of the kit never matches on a way:
//! a way says how it starts, and the agents answer for the charters it runs.
use crate::D;
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::starting;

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

/// A goal: changes into its own branch, landed in main when done.
pub const GOAL: Way = Way { name: "goal", starts: Starts::StartWork { way: "goal" } };
/// A change: written, reviewed and landed in main.
pub const CHANGE: Way = Way { name: "change", starts: Starts::StartWork { way: "change" } };
/// A milestone: design first; each goal started under it is built on its own branch and lands when done.
pub const MILESTONE: Way = Way { name: "milestone", starts: Starts::StartWork { way: "milestone" } };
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
}

impl Ask {
    #[must_use]
    pub fn words(words: impl AsRef<[u8]>) -> Self {
        Self { words: words.as_ref().into(), files: Vec::new(), budget: None, into: None }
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
        let under = ask.into.is_some();
        let key = self.next_key();
        let answer = match way.starts {
            Starts::StartWork { way: name } => {
                // Under a milestone, no way is named: the milestone's `gathers` chooses.
                let mut call = starting::call(ask.into.is_none().then_some(name.as_bytes()));
                call.words = ask.words;
                call.into = ask.into;
                if let Some(budget) = ask.budget {
                    call.values.budget = Some(tasks::TemplateBudget::Amount(budget));
                }
                starting::start(&mut self.world, key, call)
            }
            Starts::StartChat => starting::begin_chat(
                &mut self.world,
                key,
                temper_engine_domain::StartChat {
                    project: 1,
                    words: ask.words,
                    budget: ask.budget.map(tasks::TemplateBudget::Amount),
                    deadline: None,
                    llm: None,
                    after: Box::new([]),
                },
            ),
        };
        // A goal under a milestone starts in the milestone's way, which the milestone's `gathers` chose.
        let task = if under {
            let engine::ApplicationAnswer::Work(forge::WorkOutcome::Started { task, .. }) = answer else {
                panic!("start refused: {answer:?}")
            };
            task
        } else {
            starting::started(answer, way.name.as_bytes()).0
        };
        self.files.insert(task, ask.files);
        task
    }
}
