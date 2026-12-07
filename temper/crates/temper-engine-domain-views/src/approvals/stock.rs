//! Owner-only stock notices (temper/docs/design/client/forge/records-stock.md, 1).
use super::StockNeed;
use alloc::boxed::Box;
use jig_domain_contract::settings::{PartyKind, Roster};
use skein_lib::List;
use temper_engine_domain_forge as forge;

/// Stock notices for the watcher, from project rosters in project order.
#[must_use]
pub fn stock_needs(
    forge: &forge::Domain,
    party: u64,
    rosters: &[Roster],
    mut room: usize,
) -> (Box<[StockNeed]>, usize) {
    let mut rows = List::with_capacity(8);
    // The core supplies the watcher's project rosters in project order.
    for roster in rosters {
        let forge::InForce::Stock(stock) = forge.temper_in_force(roster.scope) else { continue };
        for member in &roster.members {
            if member.number != party || member.kind != PartyKind::Person || member.role.number() != 0 {
                continue;
            }
            let need = StockNeed {
                project: roster.scope,
                commit: stock.commit,
                words: stock.words.clone(),
                since: stock.since,
            };
            let Some(left) = room.checked_sub(need.owned_bytes()) else { return (rows.into_boxed(), room) };
            room = left;
            rows.push(need).expect("bounded stock notices");
            break;
        }
        if rows.room() == 0 {
            break;
        }
    }
    (rows.into_boxed(), room)
}

#[cfg(test)]
mod tests;
