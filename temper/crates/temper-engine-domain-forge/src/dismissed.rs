pub use temper_engine_domain_forge_vocabulary::dismissed::*;

use crate::{Answered, Domain, Key, Request, Stored};
use alloc::boxed::Box;
use skein_lib::{List, Queue, Token};

pub(crate) fn dismiss(
    d: &mut Domain,
    request: Token,
    token: Token,
    party: u64,
    what: PersonFact,
    out: &mut Queue<Request>,
) {
    let answer = if let PersonFact::KeepAsking { .. } = what {
        DismissAnswer::Refused
    } else if d.dismissed.contains_key(&(party, what)) {
        DismissAnswer::Dismissed
    } else if d.dismissed.len() == d.dismissed.capacity() || party_full(d, party) {
        DismissAnswer::TooLarge
    } else {
        d.dismissed.insert((party, what), ()).expect("dismissal room checked");
        out.push(Request::Save { record: Stored::Dismissed { party, what }, release: None, read_afresh: None });
        out.push(Request::Marked { tasks: Box::new([DISMISSED_SUBJECT]) });
        DismissAnswer::Dismissed
    };
    d.connect.answer(request, token, Answered::Dismiss(answer), out);
}

pub(crate) fn erase_project(d: &mut Domain, project: u32, out: &mut Queue<Request>) {
    let mut erases = List::with_capacity(d.dismissed.len());
    for ((party, what), ()) in &d.dismissed {
        let held = match what {
            PersonFact::ToBegin { project }
            | PersonFact::GoalFrom { project, .. }
            | PersonFact::KeepAsking { project, .. }
            | PersonFact::Ways { project } => project,
        };
        if *held == project {
            erases.push((*party, *what)).expect("bounded dismissal rows");
        }
    }
    if !erases.is_empty() {
        for (party, what) in erases.into_boxed() {
            d.dismissed.remove(&(party, what));
            out.push(Request::Erase { key: Key::Dismissed { party, what } });
        }
        out.push(Request::Marked { tasks: Box::new([DISMISSED_SUBJECT]) });
    }
}

fn party_full(d: &Domain, party: u64) -> bool {
    let mut count = 0_u32;
    for ((owner, _), ()) in d.dismissed.range((party, PersonFact::ToBegin { project: 0 })..) {
        if *owner != party {
            break;
        }
        count = count.saturating_add(1);
        if count == temper_client_protocol_wire::DISMISSED {
            return true;
        }
    }
    false
}
