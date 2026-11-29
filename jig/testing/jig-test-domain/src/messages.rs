//! Carry the test world's scripted answers across the hosts' port.
use alloc::boxed::Box;
use jig_domain_link::{Ending, MessageRefusal, Refused, Work};
use skein_lib::{List, Token};

pub(super) const fn read(read: Option<u64>) -> Option<Token> {
    if let Some(read) = read { Some(Token::new(read)) } else { None }
}

pub(super) fn refusals(numbers: Box<[u64]>) -> Box<[Refused]> {
    let mut refused = List::with_capacity(u32::try_from(numbers.len()).expect("bounded refused messages"));
    for number in numbers {
        refused.push(Refused { name: Token::new(number), reason: MessageRefusal::TooLarge }).expect("one per refusal");
    }
    refused.into_boxed()
}

pub(super) fn ending() -> Ending {
    Ending::Ended { outcome: Box::new([]), work: Work { left: None, saved: None } }
}
