//! What the milestone's page and the Changes page show of landed work: the milestone's last landing, and each
//! landed change with its goal, its milestone and its piece.
use crate::D;
use crate::palette::HOME;
use jig_domain_people as people;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

/// The landing the milestone's page names as its last: the goal that landed and the change that landed it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LastLanding {
    /// The goal whose work landed.
    pub goal: u64,
    /// The landing change.
    pub change: u64,
}

/// One landed change as the Changes page lists it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LandedChange {
    /// The change's task.
    pub task: u64,
    /// The change's title.
    pub title: String,
    /// The goal that made it, with its title.
    pub goal: Option<(u64, String)>,
    /// The milestone it was made under, with its name.
    pub milestone: Option<(u64, String)>,
    /// The piece of work it belongs to, with its title.
    pub piece: Option<(u64, String)>,
    /// Whether a chat made it.
    pub by_chat: bool,
}

/// The Changes page's landed lists.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChangesPage {
    /// What landed on any branch, newest first.
    pub landed: Vec<LandedChange>,
    /// What landed on the project's landing branch.
    pub main: Vec<LandedChange>,
}

impl D {
    /// The last landing the milestone's page names, if any.
    pub fn milestone_last_landing(&mut self, milestone: u64) -> Option<LastLanding> {
        self.world.milestone_reads.clear();
        let key = self.next_key();
        self.world.send(engine::Event::Party(engine::PartyInput::ForgeRead {
            reply: ReplyTo::new(Token::new(u64::from(key) + 1000)),
            sign_in: self.world.signed_in.expect("deployment owner signed in"),
            scope: people::ApplicationScope::Project(HOME),
            query: engine::ForgeRead::Milestone { project: HOME, task: milestone },
        }));
        self.run_until("the milestone's page", |d| !d.world.milestone_reads.is_empty());
        let totals = self.world.milestone_reads.pop().expect("answered read").expect("milestone totals");
        totals.last_landing.map(|landing| LastLanding { goal: landing.goal, change: landing.change })
    }

    /// The Changes page, as the owner's page shows it.
    pub fn changes_page(&mut self) -> ChangesPage {
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        // The first read starts any ended-row load; a fresh watch sees its answer.
        let _ = self.world.oracle_document(sign_in, HOME, forge_top::changes_subject(HOME));
        let Some(forge_top::Document::Changes(view)) =
            self.world.oracle_document(sign_in, HOME, forge_top::changes_subject(HOME))
        else {
            panic!("the project has no Changes page")
        };
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let from = |from: &Option<forge_top::ChangeFrom>| from.as_ref().map(|from| (from.task, text(&from.title)));
        let rows = |rows: &[forge_top::ChangesLanded]| {
            rows.iter()
                .map(|row| LandedChange {
                    task: row.task,
                    title: text(&row.title),
                    goal: from(&row.goal),
                    milestone: from(&row.milestone),
                    piece: row.work.as_ref().map(|work| (work.piece.task, text(&work.piece.title))),
                    by_chat: row.chat.is_some(),
                })
                .collect()
        };
        ChangesPage { landed: rows(&view.landed), main: rows(&view.landed_default) }
    }
}
