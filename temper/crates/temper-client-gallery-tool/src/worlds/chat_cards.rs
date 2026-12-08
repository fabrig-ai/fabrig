//! A copy chat's card and its original question (client/web/gallery-journey-states.md, 1).
use super::{List, Solo, base_task, c, doc, documents, finish_document, now, offers};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

pub(crate) const CHAT: u64 = 805;
pub(crate) const CHANGE: u64 = 811;
pub(crate) const BUILD: u64 = 812;
pub(crate) const QUESTION: u64 = 7;
pub(crate) const CARD: u64 = 815;
pub(crate) const TITLE: &str = "Export checksums";
pub(crate) const HEAD: &str = "Which checksum should it use?";
pub(crate) const PICK: &str = "Use SHA-256";
pub(crate) const ASKER_TITLE: &str = "Write the checksum manifest";

pub(crate) fn asker() -> c::Task {
    let mut task = base_task(CHANGE, ASKER_TITLE);
    task.chip.executor = c::ChipExecutor::Procedure { connector: wire::FORGE, kind: 2 };
    task.flags.conversation = false;
    task.requester = c::Requester::Task(CHAT);
    finish_document(task)
}
const CARD_WORDS: &str = "Which checksum should it use?\n\nThe export needs a checksum in its manifest.\n\nChoice: Use BLAKE3\nChoice: Use SHA-256 (recommended)";

pub(crate) fn sample(name: Option<&str>) -> bool {
    matches!(name, Some("chat-view-card" | "chat-view-card-answered" | "chat-terminal-card"))
}

pub(crate) fn person(party: u64) -> c::PersonTask {
    let mut task = base_task(CARD, HEAD);
    let address = c::PersonAddress::Party(party);
    let since = Some(now(Solo));
    task.chip.executor = c::ChipExecutor::Party { party };
    task.chip.details.details.executor = c::Executor::Person(address);
    task.chip.details.phase = c::ChipPhase::Person { address, taken_by: None, since };
    task.chip.phase = task.chip.details.phase.compact();
    task.spec.specification.words = doc(CARD_WORDS);
    c::PersonTask {
        task: task.chip,
        revision: task.spec_revision,
        requester: c::Requester::Task(CHAT),
        spec: task.spec,
        address,
        taken_by: None,
        since,
        stall: None,
        deadline: None,
        contract: c::TaskContractDocument::Report { words: 4096 },
        results: List::with_capacity(0),
        cut: false,
        acts: offers(&[c::ActKind::Answer]),
    }
}

pub(crate) fn need_person(party: u64) -> c::PersonTask {
    let mut card = person(party);
    card.spec.specification.words = doc(concat!(
        "Which checksum should it use?\n\nThe export needs a checksum in its manifest.\n\n",
        "Your work asks: Which checksum belongs in the manifest?\n\n",
        "Choice: Use BLAKE3\nChoice: Use SHA-256 (recommended)",
    ));
    card
}

pub(crate) fn entry(party: u64) -> c::InboxEntry {
    let mut entry = documents::entry(c::ObjectKey::PersonTask(CARD), 1, 1, now(Solo), None);
    entry.task = c::TaskLink::Live(person(party).task);
    entry.parts = List::from_boxed(Box::new([documents::need_part(&w::NeedPart {
        requester: None,
        milestone: None,
        goal: None,
        path: List::from_boxed(Box::new(documents::dependency_path(BUILD, CHANGE, CHAT))),
        card: Some(w::NeedCard {
            asker: CHANGE,
            question: QUESTION,
            reach: w::Reach {
                kind: w::ReachKind::Dependency,
                class: w::ReachClass::Ask,
                reason: w::ReachReason::Kind,
                under: 0,
                sets: 0,
                matched: 0,
                dial: w::ReachDial::AsSet,
                words: Box::default(),
            },
        }),
    })]));
    entry
}

pub(super) fn task(party: u64) -> c::Task {
    let mut task = base_task(CHAT, TITLE);
    task.budget.numbers.budget = 40;
    task.budget.left = 40;
    task.chip.details.details.budget = task.budget.clone();
    task.chip.details.details.live_delegates = 1;
    task.delegates = List::from_boxed(Box::new([c::LiveDelegate { chip: person(party).task, takeover_budget: 0 }]));
    task
}

pub(super) fn copy(attended: bool) -> jig_client::Family {
    let copy = w::CopyAnswer {
        branch: b"temper/checksums".as_slice().into(),
        head: [3; 32],
        base: [1; 32],
        saved: None,
        conflicts: List::with_capacity(0),
        offer: None,
        change: None,
        asks: List::with_capacity(0),
        state: w::CopyState::Pairing,
        exits: List::with_capacity(0),
        offers: List::from_boxed(Box::new([w::StandingOffer {
            number: 1,
            commit: [3; 32],
            title: b"Export the checksum manifest".as_slice().into(),
            saves_after: 0,
            prompt: None,
            way: Some(b"land".as_slice().into()),
            documents: None,
            goals: List::with_capacity(0),
        }])),
        started: List::from_boxed(Box::new([w::CopyStarted {
            offer: 2,
            way: b"land".as_slice().into(),
            task: CHANGE,
            state: b"asks you".as_slice().into(),
            milestone: None,
            reds: List::with_capacity(0),
            questions: List::from_boxed(Box::new([w::CopyWorkQuestion {
                task: CHANGE,
                number: QUESTION,
                card: Some(CARD),
            }])),
            answered: 0,
            cut: false,
            title: b"Export checksums".as_slice().into(),
        }])),
        attended,
        repair_holding: None,
        sent_files: List::with_capacity(0),
        handed_files: List::with_capacity(0),
    };
    jig_client::Family {
        family: wire::FORGE,
        version: wire::CLIENT_VERSION,
        bytes: copy.encode(&w::CEILINGS).expect("copy card fixture"),
    }
}
