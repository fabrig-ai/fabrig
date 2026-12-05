//! Live content, fenced at admission and at drain (domain/hosts/hub.md, section 5).
use skein_lib::{Env, Id, Token};

use crate::hosted::Hosted;
use crate::{Hub, Limits, LinkUp, LiveKind, Piece};

pub(crate) fn reported(domain: &mut Hub, env: &Env<Limits>, owner: Token, piece: Piece) {
    let Some(hosting) = crate::activity::live(domain, owner) else {
        domain.facts.fence_piece();
        return;
    };
    let entry = domain.hosted.get(Id::<Hosted>::from_token(owner)).expect("a live attempt is hosted");
    let asked = match &piece.kind {
        LiveKind::Text => entry.live.text,
        LiveKind::Reasoning => entry.live.reasoning,
        LiveKind::Input { .. } => entry.live.input,
    };
    if !asked
        || crate::assignment::len(&piece.bytes) > u64::from(env.limits.piece_bytes)
        || piece.turn <= entry.taken_turns()
    {
        domain.facts.fence_piece();
        return;
    }
    domain.facts.piece(LinkUp::Piece { run: hosting.run, attempt: hosting.attempt, piece });
}

pub(crate) fn pop_activity(domain: &mut Hub) -> Option<LinkUp> {
    for _ in 0..domain.facts.activity_len() {
        let record = domain.facts.pop_activity()?;
        let valid_hub = match &record {
            LinkUp::Piece { run, attempt, piece } => pending(domain, *run, *attempt, piece.turn),
            LinkUp::Output { .. } => continue,
            LinkUp::Activity { .. }
            | LinkUp::Background { .. }
            | LinkUp::UsageRead { .. }
            | LinkUp::Usage { .. }
            | LinkUp::ListRead { .. }
            | LinkUp::Ask { .. }
            // jig/docs/design/domain/engine/fleet.md, A paused worker leaves placement too.
            | LinkUp::Paused { .. }
            | LinkUp::Draining
            | LinkUp::Logins { .. }
            | LinkUp::SignedOut { .. }
            | LinkUp::Unauthorized { .. }
            | LinkUp::Limited { .. }
            | LinkUp::AccountRefused { .. }
            | LinkUp::Call { .. }
            | LinkUp::Model { .. }
            | LinkUp::Part { .. }
            | LinkUp::Turn { .. }
            | LinkUp::JobAnswer { .. }
            | LinkUp::Guides { .. }
            | LinkUp::Answer { .. } => true,
        };
        if valid_hub {
            return Some(record);
        }
        domain.facts.fence_piece();
    }
    None
}

fn pending(domain: &Hub, run: Token, attempt: Token, turn: u32) -> bool {
    let Some(id) = domain.names.get(&run) else { return false };
    if crate::activity::live(domain, id.token()).is_none() {
        return false;
    }
    let entry = domain.hosted.get(*id).expect("a named run is hosted");
    entry.attempt == attempt && turn > entry.taken_turns()
}
