//! A chat's person at its page: closing it with the grace the page gives a run that is still going, the work an
//! accepted offer started, and the page's mark that the replies were read.
use crate::D;
use crate::agents::live;
use jig_domain_contract::ops::Op;
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::Duration;
use temper_engine_domain::Record;

/// The work an accepted offer started, as the engine keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Made {
    /// The words it was started with.
    pub words: Box<[u8]>,
    /// The priority it is tracked at.
    pub tracked: Option<u32>,
    /// The task that asked for it: the chat, for work an offer started.
    pub requester: Option<u64>,
    /// Whether the person's own pool in the project pays for it.
    pub paid_from_pool: bool,
}

/// A question of the chat's work that waits on its person, as the chat's page lists it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WorkQuestion {
    /// The task that holds the question.
    pub task: u64,
    pub number: u64,
    /// The card the chat made of it, if it did.
    pub card: Option<u64>,
}

/// A work an accepted offer started, as the chat's page lists it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChatWork {
    pub offer: u32,
    pub task: u64,
    /// The state the page names: `landing`, `asks you`.
    pub state: String,
    /// The questions the chat answered for its person.
    pub answered: u32,
    /// The questions still waiting on its person.
    pub questions: Vec<WorkQuestion>,
}

impl D {
    /// The work the chat's accepted offers started, as its page lists it.
    pub fn chat_work(&mut self, chat: u64) -> Vec<ChatWork> {
        let project = self.projects.get(&chat).copied().unwrap_or(crate::palette::HOME);
        let Some(view) = self.world.party_copy(project, chat) else { return Vec::new() };
        view.started
            .iter()
            .map(|work| ChatWork {
                offer: work.offer,
                task: work.task,
                state: String::from_utf8_lossy(&work.state).into_owned(),
                answered: work.answered,
                questions: work
                    .questions
                    .iter()
                    .map(|question| WorkQuestion { task: question.task, number: question.number, card: question.card })
                    .collect(),
            })
            .collect()
    }

    /// The live work `task` as the engine keeps it: what an accepted offer started.
    pub fn made(&self, task: u64) -> Made {
        let row = live(&self.world, task);
        Made {
            words: row.spec.words.clone(),
            tracked: row.tracked,
            requester: match row.requester {
                tasks::Party::Task(requester) => Some(requester),
                _ => None,
            },
            paid_from_pool: matches!(row.funder, tasks::Funder::Pool { .. }),
        }
    }

    /// The person closes the chat as the page's Close does while its run is going: the run is asked to finish
    /// and has `grace` to do so before the chat's work is stopped.
    pub fn close_chat_within(&mut self, chat: u64, grace: Duration) {
        let reason = b"Chat closed".as_slice().into();
        self.act_on(chat, Op::Cancel { task: chat, reason, grace: Some(grace) });
    }

    /// The tasks still live, in the order the engine keeps them.
    #[must_use]
    pub fn live_work(&self) -> Vec<u64> {
        let rows = self.world.store.rows.values();
        let live = rows.filter_map(|record| match record {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))) => Some(row.number),
            _ => None,
        });
        live.collect()
    }

    /// The person opens the chat: its page marks the replies through the newest, number `through`, as seen.
    pub fn chat_opened(&mut self, chat: u64, through: u64) {
        let seen = people::Seen::Conversation { task: chat, through };
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        if let Err(why) = self.act_in(sign_in, ApplicationScope::Own, Op::Seen { seen }) {
            panic!("opening chat {chat} was refused: {why}");
        }
        self.run_until_quiet();
    }
}
