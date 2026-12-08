//! A chat's volatile attendance and a person's standing offers (temper/docs/design/domain/copies/following.md, 6–7).
use crate::{
    ATTEND_LEASE, Attend, CopyOfferState, Domain, OFFERS_SUBJECT, Offers, Request, STANDING_OFFERS, StandingOffer,
    copy_subject,
};
use alloc::boxed::Box;
use skein_lib::{List, Map, Queue, Set, Wall};

const ATTENDED_CHATS: u32 = 64;

#[derive(Clone, Copy, Hash, Debug)]
struct Lease {
    party: u64,
    until: Wall,
    order: u64,
}

#[derive(Hash, Debug)]
pub(super) struct Attendance {
    leases: Map<u64, Lease>,
    order: u64,
}

impl Attendance {
    pub(super) fn new(tasks: u32) -> Self {
        Self { leases: Map::with_capacity(tasks), order: 0 }
    }

    fn attended(&self, party: u64, chat: u64, wall: Wall) -> bool {
        match self.leases.get(&chat) {
            Some(lease) => lease.party == party && wall < lease.until,
            None => false,
        }
    }

    pub(super) fn forget(&mut self, chat: u64) -> bool {
        self.leases.remove(&chat).is_some()
    }

    pub(super) fn attend(&mut self, party: u64, call: Attend, wall: Wall, out: &mut Queue<Request>) {
        let was_attended = self.attended(party, call.chat, wall);
        if call.leave {
            if let Some(lease) = self.leases.get(&call.chat)
                && lease.party == party
            {
                self.forget(call.chat);
            }
            if was_attended {
                out.push(Request::Marked { tasks: Box::new([copy_subject(call.chat), OFFERS_SUBJECT]) });
            }
            return;
        }

        let renewed = match self.leases.remove(&call.chat) {
            Some(lease) => lease.party == party,
            None => false,
        };
        let mut oldest = None;
        let mut count = 0_u32;
        if !renewed {
            for (chat, lease) in &self.leases {
                if lease.party == party {
                    count = count.saturating_add(1);
                    let age = (lease.order, *chat);
                    oldest = Some(match oldest {
                        Some(held) => core::cmp::min(held, age),
                        None => age,
                    });
                }
            }
        }
        let evicted = if count == ATTENDED_CHATS {
            let (_, chat) = oldest.expect("a full party has an oldest lease");
            let lease = self.leases.remove(&chat).expect("the oldest lease is still held");
            (wall < lease.until).then_some(chat)
        } else {
            None
        };
        let until = Wall::from_nanos(wall.as_nanos().saturating_add(ATTEND_LEASE.as_nanos()));
        self.order = self.order.saturating_add(1);
        self.leases.insert(call.chat, Lease { party, until, order: self.order }).expect("one lease per live copy");
        if !was_attended && wall < until {
            let tasks = match evicted {
                Some(chat) => Box::from([copy_subject(chat), copy_subject(call.chat), OFFERS_SUBJECT].as_slice()),
                None => Box::from([copy_subject(call.chat), OFFERS_SUBJECT].as_slice()),
            };
            out.push(Request::Marked { tasks });
        } else if let Some(chat) = evicted {
            out.push(Request::Marked { tasks: Box::new([copy_subject(chat), OFFERS_SUBJECT]) });
        }
    }
}

impl Domain {
    #[must_use]
    pub fn attended(&self, party: u64, chat: u64, wall: Wall) -> bool {
        self.attendance.attended(party, chat, wall)
    }

    /// The root supplies the party's live chats; the forge owns the offers and their ordering.
    #[must_use]
    pub fn offers(&self, party: u64, chats: &[u64], wall: Wall) -> Offers {
        let mut newest = Set::with_capacity(STANDING_OFFERS);
        let mut cut = false;
        for chat in chats {
            let Some(copy) = self.copy(*chat) else { continue };
            let applying = super::copy_repair::applying(self, copy);
            if let Some(offer) = &copy.offer {
                cut |= select(&mut newest, *chat, offer, applying);
            }
            for entry in &copy.offers {
                cut |= select(&mut newest, *chat, &entry.offer, applying);
            }
        }
        let mut rows = List::with_capacity(newest.len());
        for (_, chat, number) in &newest {
            let copy = self.copy(*chat).expect("the selection came from a copy");
            let offer = copy.offer(*number).expect("the selection names the standing offer");
            rows.push(StandingOffer {
                chat: *chat,
                number: *number,
                way: offer.way.clone(),
                title: super::copy_branch::offer_title(offer),
                prompt: if offer.prompt.is_empty() { None } else { Some(offer.prompt.clone()) },
                attended: self.attended(party, *chat, wall),
            })
            .expect("at most the selected rows");
        }
        Offers { rows: rows.into_boxed(), cut }
    }
}

fn select(newest: &mut Set<(Wall, u64, u32)>, chat: u64, offer: &crate::CopyOffer, applying: Option<u32>) -> bool {
    if applying == Some(offer.number) || offer.state != CopyOfferState::Standing || offer.way.is_none() {
        return false;
    }
    let key = (offer.kept_at, chat, offer.number);
    let cut = newest.len() == STANDING_OFFERS;
    if cut {
        let first = *newest.first().expect("full offer selection");
        if key <= first {
            return true;
        }
        assert!(newest.remove(&first), "the selection still holds its oldest offer");
    }
    newest.insert(key).expect("one slot for the selected offer");
    cut
}

#[cfg(test)]
mod tests;
