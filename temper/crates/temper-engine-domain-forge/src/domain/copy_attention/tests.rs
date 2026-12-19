use super::*;
use crate::{Answered, AttendAnswer, CopyExitOffer, CopyOffer, CopyRecord, Event, FinishHook, Limits};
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

fn answer_to(domain: &mut Domain, party: u64, chat: u64, authorized: bool) -> (AttendAnswer, u32) {
    let env = skein_lib::Env { wall: START, ..crate::tests::env() };
    let mut out = Queue::uncapped();
    let call = Attend { chat, leave: false };
    crate::step(domain, &env, Event::Attend { request: REQUEST, token: ANSWER, party, authorized, call }, &mut out);
    let Some(Answered::Attend(answer)) = domain.application_answer(ANSWER) else { panic!("an attend answer") };
    (answer, out.len())
}

#[test]
fn an_attend_is_unknown_unless_it_comes_from_the_chats_person_and_the_chat_has_a_copy() {
    const COPY: u64 = 3;
    const ORDINARY: u64 = 4;
    for (rule, chat, authorized, answer) in [
        ("the chat's person attends its copy", COPY, true, AttendAnswer::Attended),
        ("another party is not the chat's person", COPY, false, AttendAnswer::Unknown),
        ("an ordinary task holds no copy", ORDINARY, true, AttendAnswer::Unknown),
    ] {
        let mut domain = domain();
        domain.copies.insert(COPY, CopyRecord::new(COPY, 1, [0; 32])).unwrap();
        let (got, requests) = answer_to(&mut domain, PARTY, chat, authorized);
        assert_eq!(got, answer, "{rule}");
        // An unknown chat is answered and nothing more: no lease, no mark.
        assert_eq!(domain.attended(PARTY, chat, START), answer == AttendAnswer::Attended, "{rule}");
        assert_eq!(requests, if answer == AttendAnswer::Attended { 2 } else { 1 }, "{rule}");
    }
}

#[test]
fn a_lease_ends_by_expiry_or_leaving_and_each_attending_after_either_marks_the_copy_again() {
    const CHAT: u64 = 1;
    let mut domain = domain();
    domain.copies.insert(CHAT, CopyRecord::new(CHAT, 1, [0; 32])).unwrap();
    let marked = Request::Marked { tasks: Box::new([copy_subject(CHAT), OFFERS_SUBJECT]) };
    let done = Request::ApplicationDone { request: REQUEST, token: ANSWER };
    // (rule, seconds after the start, whether it leaves, whether it marks the copy, attended at that wall)
    for (rule, wall, leave, marks, attended) in [
        ("attending begins the lease", 0, false, true, true),
        ("attending again within it only renews", 30, false, false, true),
        ("the renewal ran the lease from its own wall", 119, false, false, true),
        ("an expired lease reads as absent, and attending begins another", 300, false, true, true),
        ("leaving ends the lease and marks the copy", 301, true, true, false),
        ("leaving a lease already left marks nothing", 302, true, false, false),
        ("attending after leaving begins another", 303, false, true, true),
    ] {
        let requests = attend(&mut domain, CHAT, leave, later(wall));
        assert_eq!(requests.contains(&marked), marks, "{rule}");
        assert!(requests.contains(&done) || marks, "{rule}");
        assert_eq!(domain.attended(PARTY, CHAT, later(wall)), attended, "{rule}");
    }
    // The lease is the root's alone: a domain made anew, as after a restart, holds none.
    assert!(!self::domain().attended(PARTY, CHAT, later(303)));
}

#[test]
fn offers_list_each_standing_exit_with_its_title_prompt_and_attendance_and_leave_out_a_started_one() {
    const FIRST: u64 = 1;
    const SECOND: u64 = 2;
    let mut domain = domain();
    let landing = CopyOffer { number: 1, title: b"The first chat's edit".as_slice().into(), ..offer(later(1)) };
    let handover = CopyOffer {
        number: 2,
        title: b"Hand over the draft".as_slice().into(),
        way: Some(b"change".as_slice().into()),
        prompt: b"It lands after CI, once up to date, after its review.".as_slice().into(),
        ..offer(later(3))
    };
    let mut first = CopyRecord::new(FIRST, 1, [0; 32]);
    first.next_offer = 3;
    first.offer = Some(landing);
    first.offers = Box::new([CopyExitOffer { offer: handover.clone(), saves_after: 0 }]);
    domain.copies.insert(FIRST, first).unwrap();
    let mut second = CopyRecord::new(SECOND, 1, [0; 32]);
    second.next_offer = 2;
    second.offer = Some(CopyOffer { title: b"The second chat's edit".as_slice().into(), ..offer(later(2)) });
    domain.copies.insert(SECOND, second).unwrap();
    let chats = [FIRST, SECOND];
    let rows = |domain: &Domain, party| {
        let offers = domain.offers(party, &chats, later(4));
        assert!(!offers.cut);
        let mut rows = List::uncapped();
        for row in &offers.rows {
            let shown = (row.chat, row.number, row.way.clone(), row.title.clone(), row.prompt.clone(), row.attended);
            rows.push(shown).unwrap();
        }
        rows.into_boxed()
    };
    let landing_prompt: Option<Box<[u8]>> = Some(b"It lands at once.".as_slice().into());
    let handover_prompt: Option<Box<[u8]>> =
        Some(b"It lands after CI, once up to date, after its review.".as_slice().into());
    let way = |name: &[u8]| -> Option<Box<[u8]>> { Some(name.into()) };
    let expected = |attended: bool| -> Box<[_]> {
        Box::new([
            (FIRST, 1, way(b"land"), b"The first chat's edit".as_slice().into(), landing_prompt.clone(), attended),
            (SECOND, 1, way(b"land"), b"The second chat's edit".as_slice().into(), landing_prompt.clone(), false),
            (FIRST, 2, way(b"change"), b"Hand over the draft".as_slice().into(), handover_prompt.clone(), attended),
        ])
    };
    assert_eq!(rows(&domain, PARTY), expected(false), "the offers by keep time, none attended");
    attend(&mut domain, FIRST, false, later(4));
    assert_eq!(rows(&domain, PARTY), expected(true), "attending a chat marks each of its offers");
    for row in &rows(&domain, PARTY + 1) {
        assert!(!row.5, "attendance is the party's own");
    }

    // The handover is accepted: its offer starts work and is no longer a standing offer.
    let mut first = domain.copies.get(&FIRST).unwrap().clone();
    first.offers = Box::new([CopyExitOffer {
        offer: CopyOffer { state: CopyOfferState::Started { task: 9 }, ..handover },
        saves_after: 0,
    }]);
    domain.copies.insert(FIRST, first).unwrap();
    let left = rows(&domain, PARTY);
    let [one, other] = left.as_ref() else { panic!("two standing offers are left: {left:?}") };
    assert_eq!([(one.0, one.1), (other.0, other.1)], [(FIRST, 1), (SECOND, 1)]);
}
