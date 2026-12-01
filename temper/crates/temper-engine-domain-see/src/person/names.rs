//! Display identities accompanying a person's answer (domain/agent/ask-temper.md, 1).
use super::documents;
use crate::{SeeName, SeeNames};
use alloc::boxed::Box;
use jig_domain_core::reads::CharterFacts;
use jig_domain_core_vocabulary::people::Kind;
use skein_lib::List;

/// The person reads the project and its display facts in the same decision.
#[must_use]
pub fn make(
    project: u32,
    name: Box<[u8]>,
    members: &List<documents::Member>,
    available: &List<CharterFacts>,
) -> SeeNames {
    let mut people = List::with_capacity(members.len());
    for member in members {
        if member.kind == Kind::Person {
            let name = if member.name.bytes.is_empty() { &member.login.bytes } else { &member.name.bytes };
            people.push(SeeName { number: member.party, name: name.clone() }).expect("one name per person");
        }
    }
    let mut charters = List::with_capacity(available.len());
    for charter in available {
        let name = match &charter.name {
            Some(name) => name.clone(),
            None => Box::new([]),
        };
        charters.push(SeeName { number: u64::from(charter.number), name }).expect("one name per charter");
    }
    SeeNames {
        project: SeeName { number: u64::from(project), name },
        people: people.into_boxed(),
        charters: charters.into_boxed(),
    }
}
