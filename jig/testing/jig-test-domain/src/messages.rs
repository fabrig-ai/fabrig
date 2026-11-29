//! Carry the test world's scripted turns and results across the hosts' port.
use alloc::boxed::Box;
use jig_domain_link::{Ending, MessageRefusal, Refused, Work};
use jig_domain_tasks as tasks;
use jig_protocol_store::tasks_v13::CEILINGS;
use jig_protocol_store_records::codec::tasks::carried;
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

// The test root has no workspace part under this name. Ordinary link input
// cannot claim this marker: only a locally scripted result takes this route.
const SCRIPTED_END: Token = Token::new(u64::MAX);

pub(super) fn ending(end: &tasks::End) -> Ending {
    Ending::Ended {
        outcome: carried::end(end, &CEILINGS).expect("scripted result fits its record"),
        work: Work { left: Some(SCRIPTED_END), saved: None },
    }
}

pub(super) fn scripted(work: &Work) -> bool {
    work.left == Some(SCRIPTED_END)
}

pub(super) fn read_ending(bytes: &[u8]) -> tasks::End {
    carried::read_end(bytes, &CEILINGS).expect("scripted result is encoded by the test root")
}
