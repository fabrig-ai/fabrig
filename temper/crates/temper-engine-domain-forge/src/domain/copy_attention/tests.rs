use super::*;
use crate::{Answered, AttendAnswer, CopyOffer, CopyRecord, Event, FinishHook, Limits};
use skein_lib::{Duration, Token};

const PARTY: u64 = 7;
const REQUEST: Token = Token::new(10);
const ANSWER: Token = Token::new(11);
const START: Wall = Wall::from_nanos(1_000_000_000);
const BOUND: u32 = 64;

fn domain() -> Domain {
    crate::tests::domain_with_limits(&Limits { tasks: BOUND + 2, ..crate::tests::LIMITS })
}

fn attend(domain: &mut Domain, chat: u64, leave: bool, wall: Wall) -> Box<[Request]> {
    let env = skein_lib::Env { wall, ..crate::tests::env() };
    let mut out = Queue::uncapped();
    crate::step(
        domain,
        &env,
        Event::Attend { request: REQUEST, token: ANSWER, party: PARTY, authorized: true, call: Attend { chat, leave } },
        &mut out,
    );
    assert_eq!(domain.application_answer(ANSWER), Some(Answered::Attend(AttendAnswer::Attended)));
    let mut requests = List::with_capacity(out.len());
    for _ in 0..out.len() {
        requests.push(out.pop().unwrap()).unwrap();
    }
    requests.into_boxed()
}

fn later(seconds: u64) -> Wall {
    Wall::from_nanos(START.as_nanos().saturating_add(Duration::from_secs(seconds).as_nanos()))
}

#[test]
fn attendance_evicts_the_oldest_renewal_at_sixty_four_chats() {
    let mut domain = domain();
    for chat in 1..=u64::from(BOUND + 1) {
        domain.copies.insert(chat, CopyRecord::new(chat, 1, [0; 32])).unwrap();
    }
    // Grant in reverse task order with ties on the wall; then renew the first grant.
    for chat in (1..=u64::from(BOUND)).rev() {
        let requests = attend(&mut domain, chat, false, START);
        assert!(requests.contains(&Request::Marked { tasks: Box::new([copy_subject(chat), OFFERS_SUBJECT]) }));
    }
    let renewed = u64::from(BOUND);
    let oldest = renewed - 1;
    let newest = renewed + 1;
    assert_eq!(
        attend(&mut domain, renewed, false, later(30)).as_ref(),
        &[Request::ApplicationDone { request: REQUEST, token: ANSWER }]
    );
    let requests = attend(&mut domain, newest, false, later(30));
    assert!(
        requests.contains(&Request::Marked {
            tasks: Box::new([copy_subject(oldest), copy_subject(newest), OFFERS_SUBJECT])
        })
    );
    assert!(!domain.attended(PARTY, oldest, later(30)));
    assert!(domain.attended(PARTY, 1, later(89)));
    assert!(!domain.attended(PARTY, 1, later(90)));
    assert!(domain.attended(PARTY, renewed, later(119)));
    assert!(!domain.attended(PARTY, renewed, later(120)));
    let requests = attend(&mut domain, newest, true, later(30));
    assert!(requests.contains(&Request::Marked { tasks: Box::new([copy_subject(newest), OFFERS_SUBJECT]) }));
    assert!(!domain.attended(PARTY, newest, later(30)));
}

fn offer(kept_at: Wall) -> CopyOffer {
    CopyOffer {
        wake: false,
        landing: None,
        kept_at,
        goals: Box::new([]),
        documents: None,
        number: 1,
        commit: [0; 32],
        base: [0; 32],
        finish: FinishHook::Same,
        title: b"An offer".as_slice().into(),
        body: Box::new([]),
        repairs: None,
        state: CopyOfferState::Standing,
        way: Some(b"land".as_slice().into()),
        revision: 1,
        recipe: b"into = 'base'\nhanded = true\nquestions = 'none'\ngates = []\nrules = []\n".as_slice().into(),
        recipe_digest: None,
        spend: None,
        prompt: b"It lands at once.".as_slice().into(),
        hook: None,
    }
}

#[test]
fn standing_offers_cut_by_keep_time_not_chat_number() {
    let mut domain = domain();
    let mut chats = List::with_capacity(BOUND + 1);
    for chat in 1..=u64::from(BOUND + 1) {
        chats.push(chat).unwrap();
        let mut copy = CopyRecord::new(chat, 1, [0; 32]);
        // The last chat is the oldest; among the other ties, the smallest chat is oldest.
        copy.next_offer = 2;
        copy.offer = Some(offer(if chat == u64::from(BOUND + 1) { Wall::EPOCH } else { START }));
        domain.copies.insert(chat, copy).unwrap();
    }
    let exactly = domain.offers(PARTY, chats.as_slice().get(1..).unwrap(), START);
    assert_eq!(exactly.rows.len(), skein_lib::usize_of(BOUND));
    let order = [u64::from(BOUND + 1)].into_iter().chain(2..=u64::from(BOUND));
    for (row, chat) in exactly.rows.iter().zip(order) {
        assert_eq!(row.chat, chat);
    }
    assert!(!exactly.cut);
    let cut = domain.offers(PARTY, chats.as_slice(), START);
    assert!(cut.cut);
    assert_eq!(cut.rows.len(), skein_lib::usize_of(BOUND));
    for (row, chat) in cut.rows.iter().zip(1..=u64::from(BOUND)) {
        assert_eq!((row.chat, row.number), (chat, 1));
        assert_eq!(row.way.as_deref(), Some(b"land".as_slice()));
        assert_eq!(row.prompt.as_deref(), Some(b"It lands at once.".as_slice()));
    }
}
