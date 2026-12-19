//! The landing by turn the goals' news is told of: a project whose goals' changes land straight in main, a few
//! together, and what a goal heard of them as its activity pages read it.
use crate::D;
use jig_domain_core::reads::{Answer, PageRow, Read};
use jig_domain_tasks as tasks;
use temper_engine_domain_forge as forge;
use temper_engine_forge_world::translate;

/// How many changes land together.
const BATCH: u32 = 3;

/// The project's home files: landing by turn, three at a time; a goal whose changes land into the repository's main
/// and are built by the stock implementer.
const FILES: &[(&[u8], &[u8])] = &[
    (b".temper/landing.toml", b"[landing]\nby = \"turn\"\nbatch = 3\n"),
    (b".temper/ways.toml", b"offer = ['goal']\n"),
    (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nComplete the task within its authority.\n"),
    (
        b".temper/charters/implementer.md",
        b"+++\nsettings = 'implementer'\n+++\nComplete the task within its authority.\n",
    ),
    (
        b".temper/ways/goal.toml",
        b"headline = 'Goal'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'goal' }\ntracked = true\n\
          delegates = { change = {} }\n[tasks.change]\nexecutor = 'change'\ninto = 'base'\nproducer = 'implementer'\n\
          gates = []\n[tasks.implementer]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n",
    ),
];

/// A deployment whose project lands by turn, three changes together, and whose goal's changes land straight in main.
#[must_use]
pub fn deploy_batching() -> D {
    let mut d = crate::deploy_with(|limits| {
        limits.turn = true;
        limits.landing_members = Some(BATCH);
        limits.batch = Some(u16::try_from(BATCH).expect("a small batch"));
    });
    d.add_way(FILES);
    d
}

impl D {
    /// The landing news the task heard, oldest first, each line whole ("landing N: change C landed at ..."): its
    /// activity read page by page from the newest line to the first.
    pub fn landing_news(&mut self, task: u64) -> Vec<String> {
        let mut news = Vec::new();
        let mut before = None;
        loop {
            let Answer::Page(page) = self.world().party_read(Read::Activity { task, before }) else {
                panic!("task {task}'s activity is no page")
            };
            for row in &page.rows {
                if let PageRow::Activity { line, .. } = row
                    && let tasks::Line::Heard(word) = &line.line
                    && word.words.starts_with(b"landing ")
                {
                    news.push(String::from_utf8_lossy(&word.words).into_owned());
                }
            }
            match page.next {
                Some(next) => before = Some(next),
                None => break,
            }
        }
        news.reverse();
        news
    }

    /// A commit as the landing news names it.
    #[must_use]
    pub fn commit_named_in_news(&self, commit: u64) -> String {
        String::from_utf8_lossy(&forge::commit_text(&translate::commit(commit))).into_owned()
    }
}
