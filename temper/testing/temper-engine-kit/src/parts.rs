//! The parts of a task as a page asks for them: the attention a piece shows, and the names a need carries.
use crate::agents::live;
use crate::palette::HOME;
use crate::{D, Need};
use jig_domain_core::documents::{
    Document, InboxObject, PartAsk, QueryOrder, RowPart, TaskLine, TaskLink, TaskQuery, Watched, Window,
};
use jig_domain_core::reads::{Answer, Read};
use skein_lib::{List, Reader, Token};
use temper_client_protocol_wire::v1::Record as _;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_domain as engine;
use temper_engine_domain_world::forge_routes::Until;

/// A page's part of a task, by the task it describes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Change,
    Goal,
    Milestone,
}

/// What a part says needs a person, in the order it ranks: a hold, a failure, a repair, the reds owed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Attention {
    /// A task of the piece is held by its person, or stuck: the task named.
    Held(u64),
    /// A change is held by the forge's side of its work.
    ForgeHeld,
    /// A goal ended failed.
    Failed,
    /// A change is being repaired.
    Repairing,
    /// A hold the piece's goal is asked to settle.
    HeldRepairing,
    /// A forge hold the piece's goal is asked to settle.
    ForgeHeldRepairing,
    /// Failing landings the piece is owed an answer for.
    Reds(u32),
    /// A close is being repaired.
    CloseRepairing,
}

/// A task a need names, with the title it shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Named {
    pub task: u64,
    pub title: Box<[u8]>,
}

/// Whom a need names, as its line in Needs you shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NeedNames {
    pub requester: Option<Named>,
    pub milestone: Option<Named>,
    pub goal: Option<Named>,
}

/// A card a chat made for a question of its work: whose question it is, and the tasks from that asker up to the
/// chat, each with the kind of work it is ("build", "change", "chat").
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NeedCard {
    pub asker: u64,
    pub question: u64,
    pub path: Vec<(u64, &'static str)>,
}

fn named(from: Option<w::ChangeFrom>) -> Option<Named> {
    from.map(|from| Named { task: from.task, title: from.title })
}

fn attention(found: w::Attention) -> Attention {
    match found {
        w::Attention::Held(held) => Attention::Held(held.task),
        w::Attention::ForgeHeld(_) => Attention::ForgeHeld,
        w::Attention::Failed(_) => Attention::Failed,
        w::Attention::Repairing(_) => Attention::Repairing,
        w::Attention::Reds(reds) => Attention::Reds(reds.owed),
        w::Attention::CloseRepairing(_) => Attention::CloseRepairing,
        w::Attention::HeldRepairing(_) => Attention::HeldRepairing,
        w::Attention::ForgeHeldRepairing(_) => Attention::ForgeHeldRepairing,
    }
}

fn ask(kind: u32) -> PartAsk {
    PartAsk { owner: wire::FORGE, kind, version: wire::CLIENT_VERSION }
}

fn made(line: &TaskLine) -> &[u8] {
    let Some(RowPart::Made(bytes)) = line.parts.get(0) else { panic!("the row has no made part: {:?}", line.parts) };
    bytes
}

impl D {
    /// What the `part` of `task` says needs a person, as its page reads it: none when nothing does.
    pub fn attention(&mut self, task: u64, part: Part) -> Option<Attention> {
        let kind = match part {
            Part::Change => wire::CHANGE_PART,
            Part::Goal => wire::GOAL_PART,
            Part::Milestone => wire::MILESTONE_PART,
        };
        let record = live(&self.world, task);
        let mut parts = List::with_capacity(1);
        parts.push(ask(kind)).expect("one part asked");
        let query = TaskQuery {
            project: Some(self.projects.get(&task).copied().unwrap_or(HOME)),
            requester: Some(record.requester),
            root: Some(record.root),
            parent: None,
            label: Some(record.label),
            phase: None,
            executor: None,
            tracked: None,
            work_roots: false,
            order: QueryOrder::Number,
            parts,
        };
        let Answer::Tasks(page) = self.world.party_read(Read::Tasks { query, live: None, ended: None }) else {
            panic!("task {task}'s part is no task page")
        };
        let line = page.live.iter().find(|line| line.chip.number == task).expect("the task's own line");
        let mut reader = Reader::new(made(line));
        let found = match part {
            Part::Change => w::ChangePart::decode(&w::CEILINGS, &mut reader).expect("change part").attention,
            Part::Goal => w::GoalPart::decode(&w::CEILINGS, &mut reader).expect("goal part").attention,
            Part::Milestone => w::MilestonePart::decode(&w::CEILINGS, &mut reader).expect("milestone part").attention,
        };
        found.map(attention)
    }

    /// The requester, milestone and goal `need` names, as its line in Needs you shows them.
    pub fn need_names(&mut self, need: &Need) -> NeedNames {
        let part = self.need_part(need);
        NeedNames { requester: named(part.requester), milestone: named(part.milestone), goal: named(part.goal) }
    }

    /// The question of a chat's work that `need` is a card for, and the tasks between the person and the asker
    /// that its line in Needs you shows; none where the need is no card a chat made.
    pub fn need_card(&mut self, need: &Need) -> Option<NeedCard> {
        let part = self.need_part(need);
        let card = part.card?;
        let path = part.path.iter().map(|node| (node.task, node_kind(&node.kind))).collect();
        Some(NeedCard { asker: card.asker, question: card.question, path })
    }

    fn need_part(&mut self, need: &Need) -> w::NeedPart {
        let watcher = Token::new(8_000 + u64::from(self.next_key()));
        let project = self.projects.get(&need.task).copied().unwrap_or(HOME);
        let mut parts = List::with_capacity(1);
        parts.push(ask(wire::NEED_PART)).expect("one part asked");
        self.world.send(engine::Event::Party(engine::PartyInput::Watch {
            watcher,
            sign_in: self.world.signed_in.expect("deployment owner signed in"),
            subject: Watched::Inbox { project: Some(project), parts },
            window: Window { rows: 8, after: None },
        }));
        self.world.until(Until::Ready);
        let Some((_, Document::Inbox(inbox))) = self.world.documents.iter().rev().find(|(name, _)| *name == watcher)
        else {
            panic!("Needs you was not delivered to the watch")
        };
        let row = inbox
            .needs
            .iter()
            .find(|row| {
                let task = match &row.task {
                    TaskLink::Live(chip) | TaskLink::Retained { chip, .. } => chip.number,
                    TaskLink::Stored { number, .. } => *number,
                };
                task == need.task && !matches!(row.object, InboxObject::Escalation { .. })
            })
            .unwrap_or_else(|| panic!("Needs you shows no row for {need:?}"));
        let [RowPart::Made(record)] = row.parts.as_slice() else { panic!("no need part: {:?}", row.parts) };
        wire::decode_need_part(record, &w::CEILINGS).expect("decode need part")
    }
}

fn node_kind(kind: &w::NeedNodeKind) -> &'static str {
    match kind {
        w::NeedNodeKind::Build => "build",
        w::NeedNodeKind::Repair => "repair",
        w::NeedNodeKind::Resolution => "resolution",
        w::NeedNodeKind::Change => "change",
        w::NeedNodeKind::Goal => "goal",
        w::NeedNodeKind::Milestone => "milestone",
        w::NeedNodeKind::Chat => "chat",
        w::NeedNodeKind::Task => "task",
    }
}
