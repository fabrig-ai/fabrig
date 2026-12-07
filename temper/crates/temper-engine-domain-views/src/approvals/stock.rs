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
        if !person_owner(roster, party) {
            continue;
        }
        let need =
            StockNeed { project: roster.scope, commit: stock.commit, words: stock.words.clone(), since: stock.since };
        let Some(left) = room.checked_sub(need.owned_bytes()) else { break };
        room = left;
        rows.push(need).expect("bounded stock notices");
        if rows.room() == 0 {
            break;
        }
    }
    (rows.into_boxed(), room)
}

/// Project notices go only to its owners who are people, not service holders.
#[must_use]
pub fn person_owner(roster: &Roster, party: u64) -> bool {
    for member in &roster.members {
        if member.number == party && member.kind == PartyKind::Person && member.role.number() == 0 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests;
