//! A subtree of delegates keeps the authority each asked for, rolls its spend up to its roots and ends under the
//! words of whoever cancelled it.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::disallowed_types,
    clippy::wildcard_enum_match_arm,
    clippy::match_like_matches_macro,
    reason = "unit tests build fixtures and inspect selected child events"
)]
use super::revisions::{Harness, task, to};
use crate::*;

const DIRECTOR: u64 = 1;
const OWNER: u64 = 2;
const DELEGATE: u64 = 3;
const OWNER_SPEND: u64 = 20;
const DELEGATE_SPEND: u64 = 10;
const OWNER_TURN: u64 = 2;
const DELEGATE_TURN: u64 = 3;
const REASON: &[u8] = b"the check found the benchmark stalled";

fn grant(last: Last) -> Grant {
    Grant { connector: 0, kind: 1, pattern: Pattern { segments: Box::new([b"kit".as_slice().into()]), last } }
}

fn delegating(depth: u32, tasks: u32) -> Delegation {
    Delegation { kinds: Box::new([AuthorityExecutor::Charter(1)]), tasks, depth }
}

fn make_under(h: &mut Harness, creator: u64, member: New) {
    let out = h.send(Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(creator),
        batch: Box::new([member]),
    });
    assert!(
        out.iter().any(|request| match request {
            Request::Made { .. } => true,
            _ => false,
        }),
        "{out:?}"
    );
}

/// A director, its tracked owner and the owner's delegate, each asking for less than the task above.
fn subtree() -> Harness {
    let mut h = Harness::new();
    let mut director = task(DIRECTOR, &[]);
    director.authority.delegation = delegating(2, 2);
    h.make(vec![director]);
    let mut owner = task(OWNER, &[]);
    owner.tracked = Some(1);
    owner.funder = Funder::Task(DIRECTOR);
    owner.numbers.budget = OWNER_SPEND;
    owner.authority.budget.spend = OWNER_SPEND;
    owner.authority.tools = Tools(7);
    owner.authority.grants = Box::new([grant(Last::Open(b"doc".as_slice().into()))]);
    owner.authority.delegation = delegating(1, 1);
    make_under(&mut h, DIRECTOR, owner);
    let mut delegate = task(DELEGATE, &[]);
    delegate.funder = Funder::Task(OWNER);
    delegate.numbers.budget = DELEGATE_SPEND;
    delegate.authority.budget.spend = DELEGATE_SPEND;
    delegate.authority.tools = Tools(2);
    delegate.authority.grants = Box::new([grant(Last::Exact(b"docs.md".as_slice().into()))]);
    delegate.authority.delegation = Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    make_under(&mut h, OWNER, delegate);
    h
}

fn live(h: &Harness, number: u64) -> &TaskRecord {
    h.domain.task(number).expect("live task")
}

fn start(h: &mut Harness, task: u64) {
    h.send(Event::Prepare { reply_to: to(), task });
    claim(h, task, 1);
}

fn claim(h: &mut Harness, task: u64, attempt: u64) {
    h.send(Event::Claim {
        sources: None,
        fresh: None,
        reply_to: to(),
        task,
        attempt,
        resumed: false,
        budget: 5,
        account: None,
        writes: Box::new([]),
        reasons: Reasons::FIRST,
        offered: Reasons::ALL,
        session_end: None,
    });
    h.send(Event::Started { task, attempt });
}

fn spend(h: &mut Harness, task: u64, cumulative: u64) {
    let out = h.send(Event::Turn {
        refused: Box::new([]),
        reply_to: to(),
        task,
        attempt: 1,
        turn: 1,
        read: None,
        offered: None,
        outstanding: Box::new([]),
        holding_offers: Box::new([]),
        cumulative,
    });
    assert!(
        out.iter().any(|request| match request {
            Request::TurnAcknowledged { .. } => true,
            _ => false,
        }),
        "{out:?}"
    );
}

fn finish(h: &mut Harness, task: u64, cumulative: u64, words: &[u8]) {
    let result = TaskResult::Report { raised: Box::new([]), words: words.into() };
    h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task,
        attempt: 1,
        end: End::Finished { result, cancel_delegates: false },
        saved: None,
        cause: Cause::Priced { cumulative },
        stopped: RunStop::empty(),
    });
    h.send(Event::EffectsSettled { task });
    h.send(Event::Settled { task });
}

#[test]
fn a_subtree_within_its_owners_authority_keeps_what_each_member_asked() {
    let h = subtree();
    let (director, owner, delegate) = (live(&h, DIRECTOR), live(&h, OWNER), live(&h, DELEGATE));
    assert_eq!((owner.requester, delegate.requester), (Party::Task(DIRECTOR), Party::Task(OWNER)));
    assert_eq!((owner.authority.tools, delegate.authority.tools), (Tools(7), Tools(2)));
    assert_eq!((owner.authority.budget.spend, delegate.authority.budget.spend), (OWNER_SPEND, DELEGATE_SPEND));
    assert_eq!(owner.authority.delegation, delegating(1, 1));
    assert_eq!(delegate.authority.delegation, Delegation { kinds: Box::new([]), tasks: 0, depth: 0 });
    assert_eq!(owner.authority.grants.as_ref(), [grant(Last::Open(b"doc".as_slice().into()))]);
    assert_eq!(delegate.authority.grants.as_ref(), [grant(Last::Exact(b"docs.md".as_slice().into()))]);
    assert_eq!(director.delegates.as_ref(), [OWNER]);
    assert_eq!(owner.delegates.as_ref(), [DELEGATE]);
}

#[test]
fn a_subtrees_spend_rolls_up_to_its_roots_as_each_member_ends() {
    let mut h = subtree();
    for task in [DIRECTOR, OWNER, DELEGATE] {
        start(&mut h, task);
    }
    spend(&mut h, OWNER, OWNER_TURN);
    spend(&mut h, DELEGATE, DELEGATE_TURN);
    finish(&mut h, DELEGATE, DELEGATE_TURN, b"done");
    let owner = live(&h, OWNER);
    assert_eq!((owner.tracked, owner.numbers.spent, owner.numbers.spent_below), (Some(1), OWNER_TURN, DELEGATE_TURN));
    finish(&mut h, OWNER, OWNER_TURN, b"subtree done");
    assert_eq!(live(&h, DIRECTOR).numbers.spent_below, OWNER_TURN + DELEGATE_TURN);
}

#[test]
fn an_introduced_ancestor_cancels_a_delegate_and_its_requester_hears_why() {
    let mut h = subtree();
    h.env.limits.result_bytes = 64; // Room for the reason.
    for task in [DIRECTOR, OWNER, DELEGATE] {
        start(&mut h, task);
    }
    let out = h.send(Event::Introduce { reply_to: to(), by: OWNER, left: DIRECTOR, right: DELEGATE });
    assert!(
        out.iter().any(|request| match request {
            Request::Done { .. } => true,
            _ => false,
        }),
        "{out:?}"
    );
    assert!(live(&h, DELEGATE).references.contains(&DIRECTOR));
    assert!(live(&h, DIRECTOR).references.contains(&DELEGATE));
    let out = h.send(Event::Cancel {
        reply_to: to(),
        by: Party::Task(DIRECTOR),
        operation: Cancel { task: DELEGATE, reason: REASON.into(), grace: None, message: None },
    });
    let stops: Vec<_> = out
        .iter()
        .filter(|request| match request {
            Request::Stop { .. } => true,
            _ => false,
        })
        .collect();
    assert_eq!(stops, [&Request::Stop { task: DELEGATE, attempt: 1 }], "only the delegate run is stopped: {out:?}");
    let mut ending = h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: DELEGATE,
        attempt: 1,
        end: End::Parked,
        saved: None,
        cause: Cause::Priced { cumulative: 0 },
        stopped: RunStop::empty(),
    });
    ending.extend(h.send(Event::EffectsSettled { task: DELEGATE }));
    ending.extend(h.send(Event::Settled { task: DELEGATE }));
    let told: Vec<_> = ending
        .iter()
        .filter_map(|request| match request {
            Request::Ended { task, requester, ending: Ending::Cancelled { by, reason, .. }, wake, .. } => {
                Some((*task, *requester, *by, reason.as_ref(), *wake))
            }
            _ => None,
        })
        .collect();
    let by = Party::Task(DIRECTOR);
    assert_eq!(told, [(DELEGATE, Party::Task(OWNER), by, REASON, true)], "the owner is told, and woken: {ending:?}");
    let Stored::Ended(ended) = &h.stored[&Key::Ended(DELEGATE)] else { panic!("the delegate ended") };
    let Phase::Ended(Ending::Cancelled { by: who, reason, .. }) = &ended.phase else { panic!("cancelled: {ended:?}") };
    assert_eq!((*who, reason.as_ref()), (by, REASON));
    assert!(live(&h, OWNER).delegates.is_empty(), "the owner has no delegate left");
}

const SUBOWNER: u64 = 3;
const TESTER: u64 = 4;
const NEXT: u64 = 5;
const M1: &[u8] = b"M1 ended.\nDesign followed.";

/// A director, an owner with room for three delegates, the owner's sub-owner and the sub-owner's tester, all running.
fn milestone_owners() -> Harness {
    let mut h = Harness::new();
    h.env.limits.message_bytes = 256; // M1 and its relayed header.
    h.make(vec![task(DIRECTOR, &[])]);
    let mut owner = task(OWNER, &[]);
    owner.funder = Funder::Task(DIRECTOR);
    owner.authority.delegation = delegating(2, 3);
    make_under(&mut h, DIRECTOR, owner);
    let mut subowner = task(SUBOWNER, &[]);
    subowner.funder = Funder::Task(OWNER);
    subowner.numbers.budget = 30;
    subowner.authority.budget.spend = 30;
    subowner.authority.delegation = delegating(1, 1);
    make_under(&mut h, OWNER, subowner);
    let mut tester = task(TESTER, &[]);
    tester.funder = Funder::Task(SUBOWNER);
    tester.numbers.budget = 10;
    tester.authority.budget.spend = 10;
    make_under(&mut h, SUBOWNER, tester);
    for number in [DIRECTOR, OWNER, SUBOWNER, TESTER] {
        start(&mut h, number);
    }
    h
}

fn words(h: &mut Harness, task: u64, from: u64, number: u64, text: &[u8]) -> Vec<Request> {
    h.send(Event::Message {
        reply_to: to(),
        project: 1,
        operation: Message {
            task,
            word: Word {
                forced: false,
                number,
                from: Party::Task(from),
                kind: MessageKind::Words,
                words: text.into(),
                at: skein_lib::Wall::EPOCH,
                hits: 1,
                eligible: true,
                each: false,
                passed: None,
            },
        },
    })
}

#[test]
fn words_to_a_parked_owner_wake_it_to_delegate_beside_its_live_delegate_and_relay_upward() {
    const RELAY: &[u8] = b"A1's M1 report:\nM1 ended.\nDesign followed.";
    let mut h = milestone_owners();
    h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: OWNER,
        attempt: 1,
        end: End::Parked,
        saved: None,
        cause: Cause::Priced { cumulative: 0 },
        stopped: RunStop::empty(),
    });
    let out = words(&mut h, OWNER, SUBOWNER, 1, M1);
    let woken: Vec<u64> = out
        .iter()
        .filter_map(|request| if let Request::Activate { context } = request { Some(context.task) } else { None })
        .collect();
    assert_eq!(woken, [OWNER], "the words wake the parked owner, and no one else");
    assert!(live(&h, OWNER).inbox.iter().any(|word| word.from == Party::Task(SUBOWNER) && word.words.as_ref() == M1));
    h.send(Event::Prepare { reply_to: to(), task: OWNER });
    claim(&mut h, OWNER, 2);
    let mut next = task(NEXT, &[]);
    next.spec.words = b"M2 sub-owner".as_slice().into();
    next.funder = Funder::Task(OWNER);
    next.numbers.budget = 20;
    next.authority.budget.spend = 20;
    make_under(&mut h, OWNER, next);
    words(&mut h, DIRECTOR, OWNER, 2, RELAY);
    assert_eq!(live(&h, OWNER).attempt, 2, "the delegation and the relay stay in the receiving run");
    assert_eq!(live(&h, NEXT).requester, Party::Task(OWNER));
    assert_eq!(live(&h, NEXT).spec.words.as_ref(), b"M2 sub-owner");
    assert_eq!(live(&h, OWNER).delegates.as_ref(), [SUBOWNER, NEXT], "the new delegate sits beside the live one");
    for number in [SUBOWNER, TESTER] {
        let Phase::Active(Active::Running { .. }) = live(&h, number).phase else { panic!("task {number} runs on") };
    }
    assert!(
        live(&h, DIRECTOR).inbox.iter().any(|word| word.from == Party::Task(OWNER) && word.words.as_ref() == RELAY)
    );
}
