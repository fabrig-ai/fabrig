//! A person's chats list, as their page reads and watches it: the newest live chats they own, across their
//! projects or in one, each with the chat's state, its own change and the work its offers started.
use crate::{D, TICKS, link::Person, people};
use jig_domain_core::documents::{Watched, Window};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;

/// The forge the chats are kept by.
const FORGE: u16 = 1;
/// The token the chats read is answered to; each watch has one of its own.
const READ: Token = Token::new(0x4e40);

/// A chat's row in a person's chats list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChatLine {
    pub chat: u64,
    pub project: u32,
    /// The chat's title as its task shows it.
    pub title: String,
    /// Where the chat stands, in the page's words: `paused`, `asks you`, `landing`.
    pub state: String,
    /// The task of the change the chat handed in, with where it stands.
    pub change: Option<(u64, String)>,
    /// The work its offers started, by task.
    pub started: Vec<u64>,
    /// Whether the list was cut for more chats than it holds.
    pub cut: bool,
}

/// A page's watch of the person's chats list.
#[derive(Clone, Copy, Debug)]
pub struct ChatsWatch(Token);

fn lines(chats: &forge_top::Chats) -> Vec<ChatLine> {
    chats
        .rows
        .iter()
        .map(|row| ChatLine {
            chat: row.chat,
            project: row.project,
            title: String::from_utf8_lossy(&row.title).into_owned(),
            state: format!("{:?}", row.state).to_lowercase(),
            change: row
                .change
                .as_ref()
                .map(|change| (change.task, String::from_utf8_lossy(&change.state).into_owned())),
            started: row.started.iter().map(|work| work.task).collect(),
            cut: chats.cut,
        })
        .collect()
}

impl D {
    /// The person reads their chats list, newest activity first: the rows of every project they are in, or of
    /// `project`. None where the read is refused, as for a project they hold no role in.
    pub fn chats(&mut self, person: Person, project: Option<u32>) -> Option<Vec<ChatLine>> {
        self.world.send(engine::Event::Party(engine::PartyInput::ForgeRead {
            reply: ReplyTo::new(READ),
            sign_in: person.sign_in,
            scope: people::ApplicationScope::Deployment,
            query: engine::ForgeRead::Chats { project },
        }));
        for _ in 0..TICKS {
            if let Some(index) = self.world.chats_reads.iter().position(|(reply, _)| *reply == ReplyTo::new(READ)) {
                return Some(lines(&self.world.chats_reads.remove(index).1));
            }
            if let Some(index) = self.world.reads.iter().position(|(reply, _)| *reply == ReplyTo::new(READ)) {
                drop(self.world.reads.remove(index));
                return None;
            }
            self.world.tick();
        }
        panic!("the chats read got no answer");
    }

    /// A page of the person's opens their chats list, for every project or for `project`.
    pub fn watch_chats(&mut self, person: Person, project: Option<u32>) -> ChatsWatch {
        match self.try_watch_chats(person, project) {
            Ok(watch) => watch,
            Err(why) => panic!("the chats watch was refused: {why}"),
        }
    }

    /// Like `watch_chats`, but where the watch is refused, as for a project the person holds no role in, the
    /// refusal comes back in place of a panic.
    pub fn try_watch_chats(&mut self, person: Person, project: Option<u32>) -> Result<ChatsWatch, String> {
        let key = self.next_key();
        let watcher = Token::new(u64::from(key) + 2_000);
        let scope = match project {
            None => people::ApplicationScope::Own,
            Some(project) => people::ApplicationScope::Project(project),
        };
        let before = self.world.watch_refusals.replace(Vec::new());
        self.world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: person.sign_in,
            subject: Watched::Application { scope, connector: FORGE, subject: Token::new(forge_top::CHATS_SUBJECT) },
            window: Window { rows: 1, after: None },
        }));
        self.run_until_quiet();
        let refused = std::mem::replace(&mut self.world.watch_refusals, before).unwrap_or_default();
        match refused.iter().find(|(refused, _)| *refused == watcher) {
            Some((_, refusal)) => Err(format!("{refusal:?}")),
            None => Ok(ChatsWatch(watcher)),
        }
    }

    /// The list the watch was last given, once the page has taken what it was given before.
    pub fn chats_seen(&mut self, watch: ChatsWatch) -> Vec<ChatLine> {
        self.world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: watch.0 }));
        self.run_until_quiet();
        let seen = self.world.oracle_documents.iter().rev().find_map(|(watcher, document)| match document {
            forge_top::Document::Chats(chats) if *watcher == watch.0 => Some(lines(chats)),
            _ => None,
        });
        seen.unwrap_or_else(|| panic!("no chats list was delivered to the watch {:?}", watch.0))
    }
}
