//! The card a chat made for a question of its work, as its line in Needs you shows it.
use crate::palette::HOME;
use crate::{D, Need};
use jig_domain_core::documents::{Document, InboxObject, PartAsk, RowPart, TaskLink, Watched, Window};
use skein_lib::{List, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_domain as engine;
use temper_engine_domain_world::forge_routes::Until;

/// A card a chat made for a question of its work: whose question it is, and the tasks from that asker up to the
/// chat, each with the kind of work it is ("build", "change", "chat").
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NeedCard {
    pub asker: u64,
    pub question: u64,
    pub path: Vec<(u64, &'static str)>,
}

impl D {
    /// The question of a chat's work that `need` is a card for, and the tasks between the person and the asker
    /// that its line in Needs you shows; none where the need is no card a chat made.
    pub fn need_card(&mut self, need: &Need) -> Option<NeedCard> {
        let watcher = Token::new(8_000 + u64::from(self.next_key()));
        let project = self.projects.get(&need.task).copied().unwrap_or(HOME);
        let mut parts = List::with_capacity(1);
        let ask = PartAsk { owner: wire::FORGE, kind: wire::NEED_PART, version: wire::CLIENT_VERSION };
        parts.push(ask).expect("one part asked");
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
        let part = wire::decode_need_part(record, &w::CEILINGS).expect("decode need part");
        let card = part.card?;
        let path = part.path.iter().map(|node| (node.task, node_kind(&node.kind))).collect();
        Some(NeedCard { asker: card.asker, question: card.question, path })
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
