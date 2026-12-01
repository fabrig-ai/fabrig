use super::*;

const PROJECT: u32 = 1;
const PARTY: u64 = 1;
const CONVERSATION: u64 = 1;
const PERIOD: u64 = 1;
const MAKE: u64 = 110;
const MARK: u8 = 1;
const LEAVE_HELD: u8 = 2;
const CANCEL: u8 = 3;
const ENTRY: u64 = 1;
const UNKNOWN_PARTY: u64 = 2;

fn conversation() -> (Core, Limits) {
    let (mut core, limits) = tree_core();
    sign_in(&mut core, &limits);
    make_conversation(&mut core, &limits, CONVERSATION, tasks::Party::Person(PARTY), tasks::EndedBy::Result);
    (core, limits)
}

fn uncertain_conversation() -> (Core, Limits) {
    let (mut core, limits) = conversation();
    send_task(
        &mut core,
        &limits,
        tasks::Event::HoldTask { task: CONVERSATION, why: tasks::Hold::Uncertain { entry: ENTRY } },
    );
    (core, limits)
}

#[test]
fn marking_a_conversation_seen_is_admitted() {
    let (mut core, limits) = conversation();
    let subject = Subject::Task { task: CONVERSATION };
    let seen = people::Seen::Conversation { task: CONVERSATION, through: 0 };
    assert_eq!(offers::admit(&core, &limits, PARTY, Act::Seen, &subject, Wall::EPOCH), Admission::Allowed);
    assert_eq!(
        ask_now(
            &mut core,
            &limits,
            MARK,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Own,
                ops::Op::Seen { seen }
            )
        ),
        people::Outcome::MarkedSeen { seen }
    );
}

#[test]
fn an_uncertain_conversation_keeps_its_amendment_offer_bounded() {
    let (core, limits) = uncertain_conversation();
    let subject = Subject::Task { task: CONVERSATION };
    let Admission::Bounded { .. } = offers::admit(&core, &limits, PARTY, Act::Amend, &subject, Wall::EPOCH) else {
        panic!("amend and release remains bounded with an explicit uncertainty choice")
    };
}

fn leave_held(core: &mut Core, limits: &Limits) -> people::Outcome {
    let revision = core.tasks.escalation(CONVERSATION).unwrap().escalation.revision();
    ask_now(
        core,
        limits,
        LEAVE_HELD,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            ops::Op::DecideEscalation {
                task: CONVERSATION,
                revision,
                decision: people::EscalationDecision::Reject { reason: b"leave held".as_slice().into() },
            },
        ),
    )
}

fn routed_conversation() -> (Core, Limits) {
    let (mut core, limits) = uncertain_conversation();
    let revision = core.tasks.escalation(CONVERSATION).unwrap().escalation.revision();
    send_task(
        &mut core,
        &limits,
        tasks::Event::RoutedEscalation {
            task: CONVERSATION,
            revision,
            holder: tasks::EscalationHolder::Person(PARTY),
            entry: ENTRY,
        },
    );
    (core, limits)
}

#[test]
fn leaving_a_conversations_escalation_held_is_admitted() {
    let (mut core, limits) = routed_conversation();
    let subject = Subject::Escalation { task: CONVERSATION };
    let revision = core.tasks.escalation(CONVERSATION).unwrap().escalation.revision();
    assert_eq!(offers::admit(&core, &limits, PARTY, Act::LeaveHeld, &subject, Wall::EPOCH), Admission::Allowed);
    assert_eq!(
        leave_held(&mut core, &limits),
        people::Outcome::EscalationDecided {
            task: CONVERSATION,
            revision,
            by: PARTY,
            at: Wall::EPOCH,
            choice: people::EscalationChoice::Rejected
        }
    );
}

#[test]
fn an_unknown_party_has_no_leave_held_offer() {
    let (core, limits) = routed_conversation();
    assert_eq!(
        offers::escalation(&core, &limits, UNKNOWN_PARTY, Act::LeaveHeld, CONVERSATION),
        Err(people::Refusal::Unknown)
    );
}

#[test]
fn cancelling_a_live_conversation_is_admitted() {
    let (core, limits) = conversation();
    let subject = Subject::Task { task: CONVERSATION };
    assert_eq!(offers::admit(&core, &limits, PARTY, Act::Cancel, &subject, Wall::EPOCH), Admission::Allowed);
}

#[test]
fn cancelling_a_conversation_left_held_is_admitted() {
    let (mut core, limits) = routed_conversation();
    let _outcome = leave_held(&mut core, &limits);
    core.reclaim();
    let subject = Subject::Task { task: CONVERSATION };
    assert_eq!(offers::admit(&core, &limits, PARTY, Act::Cancel, &subject, Wall::EPOCH), Admission::Allowed);
    assert_eq!(
        ask_now(
            &mut core,
            &limits,
            CANCEL,
            jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                ops::Op::Cancel { task: CONVERSATION, reason: b"Finish this chat.".as_slice().into(), grace: None }
            )
        ),
        people::Outcome::Cancelled { task: CONVERSATION }
    );
}

const VISITOR: u64 = 2;
const AMENDING: u32 = 4;
const CHAT: u64 = 2;
const DELEGATE: u64 = 2;
const SAY: Token = Token::new(120);
const WORDS: &[u8] = b"Please continue";

fn make_conversation(core: &mut Core, limits: &Limits, task: u64, requester: tasks::Party, ended_by: tasks::EndedBy) {
    let funder = match requester {
        tasks::Party::Task(parent) => tasks::Funder::Task(parent),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => {
            tasks::Funder::Period { project: PROJECT, period: PERIOD }
        }
    };
    let mut row = new_row(core, task, funder, None);
    row.flags = tasks::Flags { ended_by, conversation: true, ..tasks::Flags::PLAIN };
    send_task(
        core,
        limits,
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(MAKE)),
            creator: requester,
            batch: Box::new([row]),
        },
    );
}

fn words(
    core: &mut Core,
    limits: &Limits,
    in_compound: bool,
    person: u64,
    task: u64,
) -> Result<tasks::Event, people::Refusal> {
    if !in_compound {
        return core.person_message(
            limits,
            PersonMessage {
                request: SAY,
                person,
                project: PROJECT,
                task,
                question: None,
                words: WORDS.into(),
                at: Wall::EPOCH,
            },
        );
    }
    let mut work = Queue::uncapped();
    let role = core.people.role(person, PROJECT);
    compound::route(
        core,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
        &mut work,
        crate::routing::party::dispatch::Party { request: SAY, person, project: PROJECT, role },
        List::from_boxed(Box::new([ops::Op::Message { task, kind: ops::MessageKind::Words, words: WORDS.into() }])),
    );
    let event = work.pop().expect("compound returns a decision or a task operation");
    assert!(work.is_empty());
    if let Work::Event(CoreEvent::People(people::Event::Decided {
        request: SAY,
        outcome: people::Outcome::Refused(people::Refused { at: Some(0), why: people::Why::Refusal(why) }),
    })) = event
    {
        return Err(why);
    }
    let Work::Event(CoreEvent::Tasks(event @ tasks::Event::Compound { .. })) = event else {
        panic!("not a words route");
    };
    Ok(event)
}

#[test]
fn only_the_requester_sends_party_words_to_a_result_ended_conversation() {
    for in_compound in [false, true] {
        let (mut core, mut limits) = tree_core();
        tracking::permit_role(&mut core, &mut limits, AMENDING);
        assert!(core.authority.role(PROJECT, AMENDING).unwrap().requests.allows(authority::RequestKind::Amend));
        make_conversation(&mut core, &limits, CONVERSATION, tasks::Party::Person(PARTY), tasks::EndedBy::Result);
        make_conversation(&mut core, &limits, CHAT, tasks::Party::Person(PARTY), tasks::EndedBy::Requester);
        let before = core.tasks.task(CONVERSATION).unwrap().clone();
        for role in [people::Role::Owner, people::Role::Maintainer, people::Role::Policy { role: AMENDING }] {
            let mut out = Queue::uncapped();
            people::step(
                &mut core.people,
                &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
                people::Event::Roles {
                    project: PROJECT,
                    holdings: Box::new([
                        people::Holding { person: PARTY, role: people::Role::Owner },
                        people::Holding { person: VISITOR, role },
                    ]),
                },
                &mut out,
            );
            assert_eq!(core.people.role(VISITOR, PROJECT), Some(role));
            assert_eq!(
                words(&mut core, &limits, in_compound, VISITOR, CONVERSATION).unwrap_err(),
                people::Refusal::NotRequester { person: PARTY },
                "{role:?}, compound={in_compound}"
            );
            assert_eq!(core.tasks.task(CONVERSATION), Some(&before));
        }
        for (person, task) in [(PARTY, CONVERSATION), (VISITOR, CHAT)] {
            let event = words(&mut core, &limits, in_compound, person, task).expect("words admitted");
            send_task(&mut core, &limits, event);
            let word = core.tasks.task(task).unwrap().inbox.last().unwrap();
            assert_eq!((word.from, word.words.as_ref()), (tasks::Party::Person(person), WORDS));
        }
    }
}

#[test]
fn a_task_requested_conversation_hears_task_words_by_reference_but_not_its_person_ancestor() {
    let (mut core, limits) = tree_core();
    let mut out = Queue::uncapped();
    people::step(
        &mut core.people,
        &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.people },
        people::Event::Roles {
            project: PROJECT,
            holdings: Box::new([people::Holding { person: PARTY, role: people::Role::Member }]),
        },
        &mut out,
    );
    make_conversation(&mut core, &limits, CONVERSATION, tasks::Party::Person(PARTY), tasks::EndedBy::Requester);
    let from = tasks::Party::Task(CONVERSATION);
    make_conversation(&mut core, &limits, DELEGATE, from, tasks::EndedBy::Result);
    let before = core.tasks.task(DELEGATE).unwrap().clone();
    for in_compound in [false, true] {
        assert_eq!(words(&mut core, &limits, in_compound, PARTY, DELEGATE).unwrap_err(), people::Refusal::NotOffered);
        assert_eq!(core.tasks.task(DELEGATE), Some(&before));
    }
    send_task(
        &mut core,
        &limits,
        tasks::Event::Message {
            reply_to: ReplyTo::new(SAY),
            project: PROJECT,
            operation: tasks::Message {
                task: DELEGATE,
                word: tasks::Word {
                    number: 1,
                    from,
                    kind: tasks::MessageKind::Words,
                    words: WORDS.into(),
                    at: Wall::EPOCH,
                    hits: 1,
                    eligible: false,
                    each: false,
                    passed: None,
                },
            },
        },
    );
    let word = core.tasks.task(DELEGATE).unwrap().inbox.last().unwrap();
    assert_eq!((word.from, word.words.as_ref()), (from, WORDS));
}
