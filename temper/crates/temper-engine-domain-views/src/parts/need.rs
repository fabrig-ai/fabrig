//! A need's live provenance (temper/docs/design/client/forge/parts.md, 3–4).
use alloc::boxed::Box;
use jig_domain_contract::parts::{RelatedTask, TaskFacts};
use jig_domain_core::documents::TaskLine;
use jig_domain_core_vocabulary::tasks;
use temper_client_protocol_wire::v1::{ChangeFrom, NeedPart};

pub(super) fn of(line: &TaskLine, facts: &TaskFacts) -> Option<NeedPart> {
    if line.ended_at.is_some() || facts.root.is_none() {
        return None;
    }
    let mut requester = None;
    let mut milestone = None;
    let mut goal = None;
    let mut child = ChangeFrom { task: line.chip.number, title: title(&line.chip.title.bytes) };
    for parent in &facts.requester_chain {
        if parent.ended_at.is_some() {
            break;
        }
        let named = name(parent);
        if requester.is_none() {
            requester = Some(named.clone());
        }
        if tasks::gathering::executor(parent.executor) {
            milestone = Some(named.clone());
            goal = Some(child);
        }
        child = named;
    }
    Some(NeedPart { requester, milestone, goal })
}

fn name(row: &RelatedTask) -> ChangeFrom {
    ChangeFrom { task: row.number, title: row.title.bytes.clone() }
}

fn title(bytes: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::copy_of(skein_lib::bytes::utf8_prefix(bytes, 256))
}
