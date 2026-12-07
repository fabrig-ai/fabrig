//! What the client keeps (temper/docs/design/client/pages/README.md).
use crate::{
    Address, ChatsFilter,
    address::{Filter as InboxFilter, InboxDetail, Kind as InboxKind, NeedKey, TaskNeed},
    pages::{
        self, Pages, Request,
        needs::{self, Act, Label, Toasted},
    },
    tests::fixtures::{self, acts as f},
};
use jig_client::{
    Key, Outcome, Told,
    contract::{self as c, ObjectKey},
};
use skein_lib::{Duration, List, Queue, Time, Wall};
use temper_client_protocol_wire::{self as wire, v1 as w};
const FIRST: ObjectKey = f::QUESTION;
const REPORT: ObjectKey = ObjectKey::PersonTask(f::TASK);
const SECOND: ObjectKey = ObjectKey::Question { task: f::TASK, message: 4 };
const THIRD: ObjectKey = ObjectKey::Question { task: f::TASK, message: 5 };
const OTHER_PROJECT: u32 = 2;
// Session's bound, README 3.5; one past it exercises eviction/refusal.
const CAPACITY: u32 = 64;
const OVER_CAPACITY: u32 = 65;
const BEFORE_TOAST: u64 = 4499;
const TOAST_DUE: u64 = 4500;
const BEFORE_HOLD: u64 = 4999;
const HOLD_DUE: u64 = 5000;
const SECOND_CHOICE: u64 = 1000;
const SECOND_HOLD: u64 = 6000;
const CHOICE: &[u8] = b"Use the first";
fn fixture() -> Pages {
    let mut pages = f::pages(FIRST, f::question());
    let (mut root, watch) = fixtures::inbox_home(crate::address::Filter::ALL);
    fixtures::inbox_entries(&mut root, watch, List::with_capacity(0));
    let mut inbox = root.pages.inbox.take().unwrap();
    inbox.cards = pages.inbox.take().unwrap().cards;
    pages.inbox = Some(inbox);
    pages.inbox.as_mut().unwrap().cards.get_mut(0).unwrap().group = c::InboxGroup::Questions;
    pages
}
fn three_needs() -> Pages {
    let mut pages = fixture();
    add(&mut pages, SECOND, fixtures::PROJECT);
    add(&mut pages, THIRD, fixtures::PROJECT);
    pages
}
fn add(pages: &mut Pages, object: ObjectKey, project: u32) {
    let mut card = pages.inbox().unwrap().cards.get(0).unwrap().clone();
    card.object = object;
    card.project = Some(project);
    card.words = None;
    pages.inbox.as_mut().unwrap().cards.push(card).unwrap();
}
fn answer_fixtures() -> [(Box<Pages>, ObjectKey); 2] {
    let mut person = fixture();
    let object = ObjectKey::PersonTask(f::TASK);
    add(&mut person, object, fixtures::PROJECT);
    let card = person.inbox.as_mut().unwrap().cards.get_mut(1).unwrap();
    card.page = Some(f::person(c::ActKind::Answer));
    card.group = c::InboxGroup::PersonTasks;
    [(Box::new(fixture()), FIRST), (Box::new(person), object)]
}
fn report(bound: u32) -> Pages {
    let c::ReadValue::PersonTask(mut task) = f::person(c::ActKind::Answer) else { panic!("report task") };
    task.contract = c::TaskContractDocument::Report { words: bound };
    let words = c::Text::new(b"Drop the flaky test?\nChoice: Drop it\nChoice: Keep it".as_slice().into(), 64).unwrap();
    task.spec.specification.words = c::DocumentText::complete(words);
    let mut pages = f::pages(REPORT, c::ReadValue::PersonTask(task));
    pages.inbox.as_mut().unwrap().cards.get_mut(0).unwrap().group = c::InboxGroup::PersonTasks;
    pages
}
fn event(pages: &mut Pages, millis: u64, event: pages::Event) -> Queue<Request> {
    let limits = fixtures::limits();
    let mut env = fixtures::env(&limits);
    env.now = Time::ZERO.saturating_add(Duration::from_millis(millis));
    env.wall = Wall::from_nanos(Duration::from_millis(millis).as_nanos());
    let mut out = Queue::uncapped();
    pages::step(pages, &env, crate::unlinked(&limits, fixtures::SEED).client(), event, &mut out);
    out
}
fn act(pages: &mut Pages, millis: u64, act: Act) -> Queue<Request> {
    event(pages, millis, pages::Event::Act { act: pages::Act::Needs(act) })
}
fn choose(pages: &mut Pages, millis: u64, object: ObjectKey) -> Queue<Request> {
    act(pages, millis, Act::Choose { object, words: Box::from(CHOICE) })
}
fn fire(pages: &mut Pages, millis: u64) -> Queue<Request> {
    let limits = fixtures::limits();
    let mut env = fixtures::env(&limits);
    env.now = Time::ZERO.saturating_add(Duration::from_millis(millis));
    let mut out = Queue::uncapped();
    pages::fire(pages, &env, crate::unlinked(&limits, fixtures::SEED).client(), &mut out);
    out
}
fn lines(pages: &Pages) -> Box<[&needs::Answered]> {
    pages.needs().answered(Wall::EPOCH, needs::ANSWERED_ON_NEEDS, None)
}
fn open(pages: &Pages) -> Box<[ObjectKey]> {
    let mut objects = List::with_capacity(pages.inbox().unwrap().cards.len());
    for card in &pages.needs().open(pages.inbox().unwrap()) {
        objects.push(card.object).unwrap();
    }
    objects.into_boxed()
}
fn sent(out: &mut Queue<Request>) -> (Key, c::Ask) {
    let Some(Request::Client(jig_client::Event::Send { key, name: None, request: jig_client::Ask::Jig(ask) })) =
        out.pop()
    else {
        panic!("one held answer")
    };
    assert!(out.is_empty());
    (key, *ask)
}
fn expected(object: ObjectKey, words: &[u8], project: u32) -> c::Ask {
    let words = c::Text::new(Box::from(words), temper_client_protocol_wire::CUE_BYTES).unwrap();
    let on = match object {
        ObjectKey::Question { task, message } => c::AnswerOn::Question { task, message, words },
        ObjectKey::PersonTask(task) => {
            c::AnswerOn::Person { task, revision: f::REVISION, answer: c::PersonAnswer::Words(words) }
        }
        ObjectKey::Task(_)
        | ObjectKey::Proposal(_)
        | ObjectKey::Escalation(_)
        | ObjectKey::Result(_)
        | ObjectKey::Words { .. }
        | ObjectKey::Note { .. } => panic!("answer fixture"),
    };
    c::Ask::Answer { project, on }
}
fn repeated(count: u32, suffix: &[u8]) -> Box<[u8]> {
    let mut words = List::with_capacity(count.checked_add(u32::try_from(suffix.len()).unwrap()).unwrap());
    for _ in 0..count {
        words.push(b'a').unwrap();
    }
    for byte in suffix {
        words.push(*byte).unwrap();
    }
    words.into_boxed()
}
fn reply(pages: &mut Pages, words: &[u8]) -> Queue<Request> {
    reply_to(pages, FIRST, words)
}
fn frame(pages: &mut Pages, env: &skein_lib::Env<crate::Limits>, client: &jig_client::Client) {
    pages::step(
        pages,
        env,
        client,
        pages::Event::Told { told: Told::Changed { handle: pages::me_handle() } },
        &mut Queue::uncapped(),
    );
}
fn reply_to(pages: &mut Pages, object: ObjectKey, words: &[u8]) -> Queue<Request> {
    let mut limits = fixtures::limits();
    limits.client.domain.text = temper_client_protocol_wire::CUE_BYTES;
    limits.client.domain.long_text = temper_client_protocol_wire::CUE_BYTES;
    limits.client.domain.turn_text = temper_client_protocol_wire::CUE_BYTES;
    let env = fixtures::env(&limits);
    let client = super::composer::root(&limits);
    frame(pages, &env, client.client());
    let mut out = Queue::uncapped();
    for act in [
        pages::Act::Needs(Act::OpenReply { object }),
        pages::Act::CardWords { object, words: Box::from(words) },
        pages::Act::Needs(Act::SendReply { object }),
    ] {
        pages::step(pages, &env, client.client(), pages::Event::Act { act }, &mut out);
    }
    out
}

const fn inbox_address() -> Address {
    Address::Inbox { filter: crate::address::Filter::ALL }
}
const fn open_object(object: ObjectKey) -> pages::Act {
    pages::Act::Needs(Act::Open { object })
}
fn open_act(pages: &Pages, approvals: &crate::forge::approvals::Approvals) -> Option<pages::Act> {
    Some(pages.needs().open_all(pages.inbox().unwrap(), approvals)?.open())
}
fn pager(pages: &Pages, approvals: &crate::forge::approvals::Approvals) -> Option<pages::Act> {
    Some(pages.needs().shown_all(pages.inbox().unwrap(), approvals)?.open())
}
fn chats() -> Address {
    Address::Chats { filter: ChatsFilter::All }
}
fn went(pages: &mut Pages, address: Address) {
    event(pages, 0, pages::Event::Went { address });
}
fn outcome(pages: &mut Pages, key: Key, outcome: Outcome) {
    event(pages, HOLD_DUE, pages::Event::Told { told: Told::Answered { key, outcome } });
}
fn done() -> Outcome {
    Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::Amended {
        task: f::TASK,
    }))))
}
#[test]
fn choice_is_held_until_five_seconds_toast_until_four_and_half() {
    let mut pages = fixture();
    assert!(choose(&mut pages, 0, FIRST).is_empty());
    assert_eq!(open(&pages).as_ref(), []);
    assert!(pages.needs().held(needs::Subject::Object(FIRST)));
    let answered = lines(&pages);
    assert_eq!(answered.len(), 1);
    assert_eq!(answered[0].label, Label::Choice(Box::from(CHOICE)));
    assert_eq!(answered[0].title.as_ref(), f::chip().title.bytes());
    assert_eq!(answered[0].at, Wall::EPOCH);
    assert_eq!(
        pages.needs().toast(),
        Some(&Toasted::Answered { subject: needs::Subject::Object(FIRST), label: Label::Choice(Box::from(CHOICE)) })
    );
    assert_eq!(pages::next_deadline(&pages), Some(Time::ZERO.saturating_add(needs::TOAST)));
    assert!(fire(&mut pages, BEFORE_TOAST).is_empty());
    assert!(pages.needs().toast().is_some());
    let shown = pages::shown(&pages);
    assert!(fire(&mut pages, TOAST_DUE).is_empty());
    assert!(pages::shown(&pages) > shown);
    assert_eq!(pages.needs().toast(), None);
    assert_eq!(pages::next_deadline(&pages), Some(Time::ZERO.saturating_add(needs::HOLD)));
    assert!(fire(&mut pages, BEFORE_HOLD).is_empty());
    let (key, ask) = sent(&mut fire(&mut pages, HOLD_DUE));
    assert_eq!(key.asker, crate::owner::Owner::Pages.asker());
    assert_eq!(key.number, 1);
    assert_eq!(ask, expected(FIRST, CHOICE, fixtures::PROJECT));
    assert!(!pages.needs().held(needs::Subject::Object(FIRST)));
    assert_eq!(lines(&pages).len(), 1);
    assert_eq!(pages::next_deadline(&pages), None);
    assert!(fire(&mut pages, SECOND_HOLD).is_empty());
}
#[test]
fn held_send_survives_navigation_without_an_inbox() {
    for (mut pages, object) in answer_fixtures() {
        choose(&mut pages, 0, object);
        for card in pages.inbox.as_mut().unwrap().cards.iter_mut() {
            if let Some(c::ReadValue::PersonTask(task)) = &mut card.page {
                task.revision = f::NEW_REVISION;
            }
        }
        went(&mut pages, chats());
        assert!(pages.inbox().is_none());
        assert_eq!(sent(&mut fire(&mut pages, HOLD_DUE)).1, expected(object, CHOICE, fixtures::PROJECT));
    }
}

#[test]
fn undo_restores_the_card_in_place_and_never_sends() {
    for (mut pages, object) in answer_fixtures() {
        add(&mut pages, SECOND, fixtures::PROJECT);
        choose(&mut pages, 0, object);
        assert!(pages.needs().held(needs::Subject::Object(object)));
        act(&mut pages, BEFORE_HOLD, Act::Undo { subject: needs::Subject::Object(object) });
        assert!(open(&pages).contains(&object));
        assert!(open(&pages).contains(&SECOND));
        assert!(lines(&pages).is_empty());
        assert_eq!(pages.needs().toast(), None);
        assert!(fire(&mut pages, HOLD_DUE).is_empty());
        assert!(fire(&mut pages, SECOND_HOLD).is_empty());
    }
}

#[test]
fn undo_at_the_deadline_cannot_retract_the_answer() {
    let mut pages = fixture();
    choose(&mut pages, 0, FIRST);
    act(&mut pages, HOLD_DUE, Act::Undo { subject: needs::Subject::Object(FIRST) });
    assert_eq!(sent(&mut fire(&mut pages, HOLD_DUE)).1, expected(FIRST, CHOICE, fixtures::PROJECT));
    act(&mut pages, SECOND_HOLD, Act::Undo { subject: needs::Subject::Object(FIRST) });
    assert_eq!(lines(&pages).len(), 1);
}
#[test]
fn reply_trims_words_and_sends_the_full_answer() {
    for (mut pages, object) in answer_fixtures() {
        assert!(reply_to(&mut pages, object, b" \tFull reply\r\n").is_empty());
        assert!(!pages.needs().replying(object));
        assert_eq!(pages.inbox().unwrap().cards.get(u32::from(object != FIRST)).unwrap().words, None);
        assert_eq!(lines(&pages)[0].title.as_ref(), f::chip().title.bytes());
        assert_eq!(lines(&pages)[0].label, Label::Reply(Box::from(*b"Full reply")));
        assert_eq!(
            pages.needs().toast(),
            Some(&Toasted::Answered {
                subject: needs::Subject::Object(object),
                label: Label::Reply(Box::from(*b"Full reply"))
            })
        );
        for card in pages.inbox.as_mut().unwrap().cards.iter_mut() {
            if let Some(c::ReadValue::PersonTask(task)) = &mut card.page {
                task.revision = f::NEW_REVISION;
            }
        }
        went(&mut pages, chats());
        assert_eq!(sent(&mut fire(&mut pages, HOLD_DUE)).1, expected(object, b"Full reply", fixtures::PROJECT));
    }
}

#[test]
fn reply_labels_cut_only_past_sixty_whole_characters() {
    // README 3.5: 60 whole characters, or the first 57 and an ellipsis.
    const WHOLE: u32 = 60;
    const OVER: u32 = 61;
    const PREFIX: u32 = 57;
    const BEFORE_MULTIBYTE: u32 = 56;
    for (words, label) in [
        (repeated(WHOLE, b""), repeated(WHOLE, b"")),
        (repeated(OVER, b""), repeated(PREFIX, "…".as_bytes())),
        (repeated(BEFORE_MULTIBYTE, "ébbbb".as_bytes()), repeated(BEFORE_MULTIBYTE, "é…".as_bytes())),
        (repeated(PREFIX, "ébbb".as_bytes()), repeated(PREFIX, "…".as_bytes())),
    ] {
        let mut pages = fixture();
        reply(&mut pages, &words);
        assert_eq!(lines(&pages)[0].label, Label::Reply(label));
        assert_eq!(sent(&mut fire(&mut pages, HOLD_DUE)).1, expected(FIRST, &words, fixtures::PROJECT));
    }
}
#[test]
fn blank_reply_keeps_the_form_and_sends_nothing() {
    let mut pages = fixture();
    assert!(reply(&mut pages, b" \t\r\n").is_empty());
    assert!(pages.needs().replying(FIRST));
    assert!(lines(&pages).is_empty());
    assert!(fire(&mut pages, HOLD_DUE).is_empty());
}
#[test]
fn undo_reply_restores_its_words_on_the_card() {
    let mut pages = fixture();
    reply(&mut pages, b"My answer");
    act(&mut pages, BEFORE_HOLD, Act::Undo { subject: needs::Subject::Object(FIRST) });
    assert_eq!(pages.inbox().unwrap().cards.get(0).unwrap().words.as_ref().unwrap().bytes(), b"My answer");
    assert!(fire(&mut pages, HOLD_DUE).is_empty());
}
#[test]
fn only_one_reply_form_opens_and_cancel_clears_its_words() {
    let mut pages = fixture();
    add(&mut pages, SECOND, fixtures::PROJECT);
    act(&mut pages, 0, Act::OpenReply { object: FIRST });
    act(&mut pages, 0, Act::OpenReply { object: SECOND });
    assert!(!pages.needs().replying(FIRST));
    assert!(pages.needs().replying(SECOND));
    f::act(&mut pages, pages::Act::CardWords { object: SECOND, words: Box::from(*b"draft") });
    act(&mut pages, 0, Act::CancelReply);
    assert!(!pages.needs().replying(SECOND));
    assert_eq!(pages.inbox().unwrap().cards.get(1).unwrap().words, None);
}
#[test]
fn two_choices_have_separate_deadlines_and_ordered_keys() {
    let mut pages = fixture();
    add(&mut pages, SECOND, fixtures::PROJECT);
    choose(&mut pages, 0, FIRST);
    choose(&mut pages, SECOND_CHOICE, SECOND);
    let first = sent(&mut fire(&mut pages, HOLD_DUE));
    assert_eq!(first.1, expected(FIRST, CHOICE, fixtures::PROJECT));
    assert!(pages.needs().held(needs::Subject::Object(SECOND)));
    assert_eq!(pages::next_deadline(&pages), Some(Time::ZERO.saturating_add(Duration::from_millis(5500))));
    let second = sent(&mut fire(&mut pages, SECOND_HOLD));
    assert_eq!(second.1, expected(SECOND, CHOICE, fixtures::PROJECT));
    assert!(first.0.number < second.0.number);
}
#[test]
fn unsuccessful_outcomes_reopen_the_card_until_a_second_answer() {
    for refused in [
        Outcome::NotKept,
        Outcome::Unknown,
        Outcome::Limit,
        Outcome::Unconfirmed,
        Outcome::Held,
        Outcome::Full { held: CAPACITY, room_at: Wall::EPOCH },
        Outcome::Unsent,
        Outcome::Lost,
        Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused { refusal: c::Refusal::NotOffered, at: None })),
    ] {
        for (mut pages, object) in answer_fixtures() {
            choose(&mut pages, 0, object);
            let key = sent(&mut fire(&mut pages, HOLD_DUE)).0;
            outcome(&mut pages, key, refused.clone());
            assert!(lines(&pages).is_empty());
            assert!(open(&pages).contains(&object));
            assert_eq!(pages.needs().refused(object), Some(&refused));
            let Some(Toasted::AnswerRefused { object: returned, outcome, .. }) = pages.needs().toast() else {
                panic!("a new refusal notice")
            };
            assert_eq!((*returned, outcome), (object, &refused));
            choose(&mut pages, SECOND_HOLD, object);
            assert_eq!(pages.needs().refused(object), None);
        }
    }
}

#[test]
fn refusal_replaces_the_toast_but_not_another_answers_undo() {
    let mut pages = fixture();
    add(&mut pages, SECOND, fixtures::PROJECT);
    choose(&mut pages, 0, FIRST);
    let key = sent(&mut fire(&mut pages, HOLD_DUE)).0;
    choose(&mut pages, HOLD_DUE, SECOND);
    outcome(&mut pages, key, Outcome::Lost);
    let Some(Toasted::AnswerRefused { object: FIRST, .. }) = pages.needs().toast() else {
        panic!("the first card's refusal replaces the second card's toast")
    };
    assert!(pages.needs().held(needs::Subject::Object(SECOND)));
    assert!(fire(&mut pages, HOLD_DUE + BEFORE_TOAST).is_empty());
    assert!(pages.needs().toast().is_some());
    assert!(fire(&mut pages, HOLD_DUE + TOAST_DUE).is_empty());
    assert_eq!(pages.needs().toast(), None);
    assert_eq!(pages.needs().refused(FIRST), Some(&Outcome::Lost));
    act(&mut pages, HOLD_DUE + TOAST_DUE, Act::Undo { subject: needs::Subject::Object(SECOND) });
    assert!(lines(&pages).is_empty());
    assert!(fire(&mut pages, HOLD_DUE * 2).is_empty());
}

#[test]
fn done_keeps_the_answered_line_and_does_not_reopen() {
    let mut pages = fixture();
    choose(&mut pages, 0, FIRST);
    let key = sent(&mut fire(&mut pages, HOLD_DUE)).0;
    outcome(&mut pages, key, done());
    assert_eq!(lines(&pages).len(), 1);
    assert_eq!(open(&pages).as_ref(), []);
    assert_eq!(pages.needs().refused(FIRST), None);
}
#[test]
fn later_moves_last_keeps_its_count_and_advances_shown() {
    let mut pages = fixture();
    add(&mut pages, SECOND, fixtures::PROJECT);
    act(&mut pages, 0, Act::OpenReply { object: FIRST });
    act(&mut pages, 0, Act::Later { object: FIRST });
    assert_eq!(open(&pages).as_ref(), [SECOND, FIRST]);
    assert_eq!(
        pages.needs().shown(pages.inbox().unwrap(), &crate::forge::approvals::Approvals::default()).unwrap().object(),
        Some(SECOND)
    );
    assert!(pages.needs().later(FIRST));
    assert!(!pages.needs().replying(FIRST));
    assert_eq!(pages.needs().toast(), Some(&Toasted::Later));
    choose(&mut pages, 0, SECOND);
    assert_eq!(
        pages.needs().shown(pages.inbox().unwrap(), &crate::forge::approvals::Approvals::default()).unwrap().object(),
        Some(FIRST)
    );
    choose(&mut pages, 0, FIRST);
    assert!(!pages.needs().later(FIRST));
}
#[test]
fn arrival_shows_the_first_need_in_the_pager_only() {
    let pages = three_needs();
    let approvals = crate::forge::approvals::Approvals::default();
    assert_eq!((open_act(&pages, &approvals), pager(&pages, &approvals)), (None, Some(open_object(FIRST))));
}
#[test]
fn open_selects_the_card_with_homes_project_filter() {
    for (address, show) in [
        (Address::Home { project: fixtures::PROJECT }, Some(Some(fixtures::PROJECT))),
        (chats(), Some(None)),
        (Address::Inbox { filter: crate::address::Filter::ALL }, None),
        (
            Address::Inbox {
                filter: crate::address::Filter { project: Some(fixtures::PROJECT), ..crate::address::Filter::ALL },
            },
            None,
        ),
    ] {
        let mut pages = fixture();
        went(&mut pages, address.clone());
        let mut out = act(&mut pages, 0, Act::Open { object: SECOND });
        assert_eq!(
            out.pop(),
            match show {
                Some(project) => Some(Request::Show {
                    address: Address::Inbox {
                        filter: crate::address::Filter { project, ..crate::address::Filter::ALL }
                    }
                }),
                None => None,
            }
        );
        assert!(out.is_empty());
        assert_eq!(pages.address(), &address);
        if let Some(project) = show {
            went(
                &mut pages,
                Address::Inbox { filter: crate::address::Filter { project, ..crate::address::Filter::ALL } },
            );
        }
        let Address::Inbox { filter } = *pages.address() else { panic!("arrived at Needs you") };
        let mut inbox = fixture().inbox.unwrap();
        inbox.filter = filter;
        pages.inbox = Some(inbox);
        add(&mut pages, SECOND, fixtures::PROJECT);
        assert_eq!(open_act(&pages, &crate::forge::approvals::Approvals::default()), Some(open_object(SECOND)));
    }
}
fn after_answers(reply: Option<&[u8]>) -> [Option<pages::Act>; 2] {
    let mut pages = three_needs();
    let approvals = crate::forge::approvals::Approvals::default();
    act(&mut pages, 0, Act::Open { object: SECOND });
    [SECOND, THIRD].map(|object| {
        if let Some(words) = reply {
            reply_to(&mut pages, object, words);
        } else {
            choose(&mut pages, 0, object);
        }
        open_act(&pages, &approvals)
    })
}
#[test]
fn choices_advance_after_the_open_need_without_wrapping() {
    let positions = after_answers(None);
    assert_eq!(positions, [Some(open_object(THIRD)), None]);
}
#[test]
fn replies_advance_after_the_open_need_without_wrapping() {
    let positions = after_answers(Some(b"My reply"));
    assert_eq!(positions, [Some(open_object(THIRD)), None]);
}
#[test]
fn undo_restores_the_last_answer_without_opening_it() {
    let mut pages = three_needs();
    act(&mut pages, 0, Act::Open { object: THIRD });
    choose(&mut pages, 0, THIRD);
    act(&mut pages, 0, Act::Undo { subject: needs::Subject::Object(THIRD) });
    assert_eq!(open_act(&pages, &crate::forge::approvals::Approvals::default()), None);
}
#[test]
fn at_clears_on_answer_later_or_leaving_and_missing_falls_back() {
    let mut pages = fixture();
    add(&mut pages, SECOND, fixtures::PROJECT);
    act(&mut pages, 0, Act::Open { object: SECOND });
    act(&mut pages, 0, Act::Later { object: SECOND });
    assert_eq!(
        pages.needs().shown(pages.inbox().unwrap(), &crate::forge::approvals::Approvals::default()).unwrap().object(),
        Some(FIRST)
    );
    act(&mut pages, 0, Act::Open { object: SECOND });
    choose(&mut pages, 0, SECOND);
    assert_eq!(
        pages.needs().shown(pages.inbox().unwrap(), &crate::forge::approvals::Approvals::default()).unwrap().object(),
        Some(FIRST)
    );
    act(&mut pages, 0, Act::Undo { subject: needs::Subject::Object(SECOND) });
    assert_eq!(
        pages.needs().shown(pages.inbox().unwrap(), &crate::forge::approvals::Approvals::default()).unwrap().object(),
        Some(FIRST)
    );
    act(&mut pages, 0, Act::Open { object: SECOND });
    pages.inbox.as_mut().unwrap().cards.truncate(1);
    assert_eq!(
        pages.needs().shown(pages.inbox().unwrap(), &crate::forge::approvals::Approvals::default()).unwrap().object(),
        Some(FIRST)
    );
    went(&mut pages, chats());
    went(&mut pages, Address::Inbox { filter: crate::address::Filter::ALL });
    pages.inbox = fixture().inbox;
    add(&mut pages, SECOND, fixtures::PROJECT);
    assert_eq!(
        pages.needs().shown(pages.inbox().unwrap(), &crate::forge::approvals::Approvals::default()).unwrap().object(),
        Some(FIRST)
    );
}
#[test]
fn navigation_closes_the_reply_form() {
    let mut pages = fixture();
    act(&mut pages, 0, Act::OpenReply { object: FIRST });
    went(&mut pages, chats());
    assert!(!pages.needs().replying(FIRST));
}
#[test]
fn answered_windows_exclude_the_edge_and_filter_project_in_order() {
    let mut pages = fixture();
    add(&mut pages, SECOND, OTHER_PROJECT);
    choose(&mut pages, 0, FIRST);
    choose(&mut pages, SECOND_CHOICE, SECOND);
    let mut objects = List::with_capacity(CAPACITY);
    for line in &lines(&pages) {
        let needs::Subject::Object(object) = line.subject else { panic!("expected inbox answer") };
        objects.push(object).unwrap();
    }
    assert_eq!(objects.as_slice(), [FIRST, SECOND]);
    for window in [needs::ANSWERED_ON_HOME, needs::ANSWERED_ON_NEEDS] {
        let before = Wall::from_nanos(window.as_nanos() - 1);
        let edge = Wall::from_nanos(window.as_nanos());
        assert_eq!(pages.needs().answered(before, window, Some(fixtures::PROJECT)).len(), 1);
        assert!(pages.needs().answered(edge, window, Some(fixtures::PROJECT)).is_empty());
        assert_eq!(pages.needs().answered(edge, window, None)[0].subject, needs::Subject::Object(SECOND));
    }
}
#[test]
fn signout_and_outofdate_drop_every_session_field_unsent() {
    for link in [jig_client::Link::SignedOut, jig_client::Link::OutOfDate] {
        let mut pages = fixture();
        add(&mut pages, SECOND, OTHER_PROJECT);
        add(&mut pages, THIRD, OTHER_PROJECT);
        choose(&mut pages, 0, FIRST);
        let key = sent(&mut fire(&mut pages, HOLD_DUE)).0;
        outcome(&mut pages, key, Outcome::Unsent);
        choose(&mut pages, SECOND_HOLD, SECOND);
        act(&mut pages, SECOND_HOLD, Act::Later { object: THIRD });
        act(&mut pages, SECOND_HOLD, Act::Open { object: SECOND });
        act(&mut pages, SECOND_HOLD, Act::OpenReply { object: FIRST });
        event(&mut pages, SECOND_HOLD, pages::Event::Link { link });
        assert!(lines(&pages).is_empty());
        assert!(!pages.needs().held(needs::Subject::Object(SECOND)));
        assert!(!pages.needs().later(THIRD));
        assert!(!pages.needs().replying(FIRST));
        assert_eq!(pages.needs().refused(FIRST), None);
        assert_eq!(pages.needs().toast(), None);
        assert_eq!(pages::next_deadline(&pages), None);
        assert_eq!(
            pages
                .needs()
                .shown(pages.inbox().unwrap(), &crate::forge::approvals::Approvals::default())
                .unwrap()
                .object(),
            Some(FIRST)
        );
        assert!(fire(&mut pages, SECOND_HOLD + HOLD_DUE).is_empty());
    }
}
#[test]
fn invalid_or_unoffered_cards_cannot_be_chosen() {
    let mut missing_project = fixture();
    missing_project.inbox.as_mut().unwrap().cards.get_mut(0).unwrap().project = None;
    let mut pending = fixture();
    pending.inbox.as_mut().unwrap().cards.get_mut(0).unwrap().key =
        Some(Key { asker: crate::owner::Owner::Pages.asker(), number: 1 });
    let mut task_page = fixture();
    went(&mut task_page, Address::Task { task: f::TASK });
    task_page.cards_mut().unwrap().push(fixture().inbox().unwrap().cards.get(0).unwrap().clone()).unwrap();
    let mut refused = fixture();
    let mut question = f::question();
    if let c::ReadValue::Question(question) = &mut question {
        question.acts = f::offered(c::ActKind::Answer, c::Admission::Refused(c::Refusal::NotOffered));
    }
    refused.inbox.as_mut().unwrap().cards.get_mut(0).unwrap().page = Some(question);
    let mut role = f::person(c::ActKind::Answer);
    if let c::ReadValue::PersonTask(task) = &mut role {
        task.address = c::PersonAddress::Role(0);
    }
    for mut pages in [
        Box::new(f::pages(ObjectKey::PersonTask(f::TASK), role)),
        Box::new(missing_project),
        Box::new(pending),
        Box::new(task_page),
        Box::new(refused),
        Box::new(f::pages(FIRST, f::proposal(c::ActKind::Accept, c::Admission::Allowed))),
        Box::new(f::pages(ObjectKey::Proposal(f::PROPOSAL), f::question())),
    ] {
        let object = pages.cards().unwrap().get(0).unwrap().object;
        assert!(choose(&mut pages, 0, object).is_empty());
        assert!(lines(&pages).is_empty());
        assert_eq!(pages.needs().toast(), None);
        assert!(fire(&mut pages, HOLD_DUE).is_empty());
    }
}
#[test]
fn choice_words_hold_at_cue_bound_and_refuse_past_it() {
    for (length, count) in
        [(temper_client_protocol_wire::CUE_BYTES, 1), (temper_client_protocol_wire::CUE_BYTES + 1, 0)]
    {
        let mut pages = fixture();
        act(&mut pages, 0, Act::Choose { object: FIRST, words: repeated(length, b"") });
        assert_eq!(lines(&pages).len(), count);
    }
}
#[test]
fn a_choice_sends_at_the_report_bound_and_refuses_past_it() {
    const CHOICE: &[u8] = b"Drop it";
    for (bound, fits) in [(1, false), (7, true)] {
        let mut pages = report(bound);
        assert!(act(&mut pages, 0, Act::Choose { object: REPORT, words: Box::from(CHOICE) }).is_empty());
        let mut out = fire(&mut pages, HOLD_DUE);
        if fits {
            assert_eq!(lines(&pages).len(), 1);
            assert_eq!(sent(&mut out).1, expected(REPORT, CHOICE, fixtures::PROJECT));
        } else {
            assert!(lines(&pages).is_empty());
            assert_eq!(open(&pages).as_ref(), [REPORT]);
            assert!(pages.needs().replying(REPORT));
            assert_eq!(pages.needs().toast(), None);
            assert!(out.is_empty());
            assert_eq!(
                pages.needs().refused(REPORT),
                Some(&Outcome::Answered(jig_client::Answered::Jig(c::Answer::Refused {
                    refusal: c::Refusal::Limit { which: c::Limit::Words { limit: bound } },
                    at: None
                })))
            );
        }
    }
}
fn capacity_fixture() -> Pages {
    let mut pages = fixture();
    let template = pages.inbox().unwrap().cards.get(0).unwrap().clone();
    let mut cards = List::with_capacity(OVER_CAPACITY);
    for number in 0..u64::from(OVER_CAPACITY) {
        let mut card = template.clone();
        card.object = ObjectKey::Question { task: f::TASK, message: number };
        cards.push(card).unwrap();
    }
    pages.inbox.as_mut().unwrap().cards = cards;
    pages
}
fn object(number: u32) -> ObjectKey {
    ObjectKey::Question { task: f::TASK, message: u64::from(number) }
}
#[test]
fn full_answered_evicts_oldest_unheld_and_keeps_held_lines() {
    let mut pages = capacity_fixture();
    choose(&mut pages, 0, object(0));
    fire(&mut pages, HOLD_DUE);
    for number in 1..OVER_CAPACITY {
        choose(&mut pages, SECOND_HOLD, object(number));
    }
    assert_eq!(lines(&pages).len(), usize::try_from(CAPACITY).unwrap());
    assert_eq!(lines(&pages)[0].subject, needs::Subject::Object(object(1)));
    assert_eq!(open(&pages).as_ref(), [object(0)]);
    assert!(pages.needs().held(needs::Subject::Object(object(CAPACITY))));
}
#[test]
fn all_held_at_capacity_refuses_the_next_answer() {
    let mut pages = capacity_fixture();
    for number in 0..OVER_CAPACITY {
        choose(&mut pages, 0, object(number));
    }
    assert_eq!(lines(&pages).len(), usize::try_from(CAPACITY).unwrap());
    assert_eq!(open(&pages).as_ref(), [object(CAPACITY)]);
    assert!(!pages.needs().held(needs::Subject::Object(object(CAPACITY))));
}
#[test]
fn later_evicts_the_oldest_mark_at_capacity() {
    let mut pages = capacity_fixture();
    for number in 0..OVER_CAPACITY {
        act(&mut pages, 0, Act::Later { object: object(number) });
    }
    assert!(!pages.needs().later(object(0)));
    assert!(pages.needs().later(object(1)));
    assert!(pages.needs().later(object(CAPACITY)));
}
#[test]
fn refusals_evict_the_oldest_outcome_at_capacity() {
    let mut pages = capacity_fixture();
    for number in 0..OVER_CAPACITY {
        choose(&mut pages, 0, object(number));
        let key = sent(&mut fire(&mut pages, HOLD_DUE)).0;
        outcome(&mut pages, key, Outcome::Lost);
    }
    assert_eq!(pages.needs().refused(object(0)), None);
    assert_eq!(pages.needs().refused(object(1)), Some(&Outcome::Lost));
    assert_eq!(pages.needs().refused(object(CAPACITY)), Some(&Outcome::Lost));
}
#[test]
fn later_clears_the_refusal_and_the_chosen_at() {
    let mut pages = fixture();
    add(&mut pages, SECOND, fixtures::PROJECT);
    choose(&mut pages, 0, FIRST);
    let key = sent(&mut fire(&mut pages, HOLD_DUE)).0;
    outcome(&mut pages, key, Outcome::NotKept);
    act(&mut pages, SECOND_HOLD, Act::Open { object: FIRST });
    act(&mut pages, SECOND_HOLD, Act::Later { object: FIRST });
    assert_eq!(pages.needs().refused(FIRST), None);
    assert_eq!(
        pages.needs().shown(pages.inbox().unwrap(), &crate::forge::approvals::Approvals::default()).unwrap().object(),
        Some(SECOND)
    );
}
#[test]
fn undo_preserves_another_cards_toast() {
    let mut pages = fixture();
    add(&mut pages, SECOND, fixtures::PROJECT);
    choose(&mut pages, 0, FIRST);
    choose(&mut pages, SECOND_CHOICE, SECOND);
    act(&mut pages, SECOND_CHOICE, Act::Undo { subject: needs::Subject::Object(FIRST) });
    assert_eq!(
        pages.needs().toast(),
        Some(&Toasted::Answered { subject: needs::Subject::Object(SECOND), label: Label::Choice(Box::from(CHOICE)) })
    );
}
#[test]
fn repeated_choice_joins_the_held_answer() {
    let mut pages = fixture();
    choose(&mut pages, 0, FIRST);
    choose(&mut pages, SECOND_CHOICE, FIRST);
    assert_eq!(lines(&pages).len(), 1);
    assert_eq!(sent(&mut fire(&mut pages, HOLD_DUE)).1, expected(FIRST, CHOICE, fixtures::PROJECT));
    assert!(fire(&mut pages, SECOND_HOLD).is_empty());
}

fn root_event(root: &mut crate::Domain, event: crate::Event) -> Queue<crate::Request> {
    super::welcome::event(root, event)
}
fn opens(out: &Queue<crate::Request>) -> List<skein_lib::Token> {
    let mut watches = List::with_capacity(out.len());
    for request in out {
        if let crate::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down:
                        jig_client::Down::Open {
                            watch, subject: jig_client::Watchable::Jig(c::Subject::Inbox { .. }), ..
                        },
                },
        } = request
        {
            watches.push(*watch).unwrap();
        }
    }
    watches
}
fn standing(out: &Queue<Request>, watching: bool) -> u32 {
    let mut count = 0_u32;
    for request in out {
        if let Request::Client(event) = request {
            if watching {
                if let jig_client::Event::Watch {
                    handle,
                    subject: jig_client::Watchable::Jig(c::Subject::Inbox { .. }),
                } = event
                    && *handle == needs::handle()
                {
                    count = count.checked_add(1).unwrap();
                }
            } else if *event == (jig_client::Event::Unwatch { handle: needs::handle() }) {
                count = count.checked_add(1).unwrap();
            }
        }
    }
    count
}
fn page_event(pages: &mut Pages, client: &jig_client::Client, event: pages::Event) -> Queue<Request> {
    let mut out = Queue::uncapped();
    pages::step(pages, &fixtures::env(&fixtures::limits()), client, event, &mut out);
    out
}
fn count_root() -> (crate::Domain, skein_lib::Token) {
    let (root, inbox, _) = approval_root();
    (root, inbox)
}
fn approval_root() -> (crate::Domain, skein_lib::Token, skein_lib::Token) {
    let mut root = crate::unlinked(&fixtures::limits(), fixtures::SEED);
    let me = fixtures::start(&mut root, List::with_capacity(0));
    let out = super::welcome::deliver(&mut root, me, c::Delivery::Me(Box::new(fixtures::chats::me())));
    let watches = opens(&out);
    assert_eq!(watches.len(), 1);
    let approvals = crate::tests::approvals::opening(&out).expect("session approvals");
    (root, *watches.get(0).unwrap(), approvals)
}
const NO_GOAL_CHANGE: u64 = 83;
type ApprovalCase = (
    &'static str,
    crate::address::Filter,
    &'static [ObjectKey],
    bool,
    Option<ObjectKey>,
    Option<ObjectKey>,
    &'static [ObjectKey],
    Option<ObjectKey>,
);
fn approval_cases() -> &'static [ApprovalCase] {
    use crate::{
        address::{Filter, Kind},
        tests::approvals as a,
    };
    const APPROVAL: ObjectKey = ObjectKey::Task(a::CHANGE);
    const OTHER_APPROVAL: ObjectKey = ObjectKey::Task(a::OTHER_CHANGE);
    const NO_GOAL: ObjectKey = ObjectKey::Task(NO_GOAL_CHANGE);
    &[
        (
            "all",
            Filter::ALL,
            &[FIRST, SECOND],
            true,
            None,
            None,
            &[FIRST, SECOND, APPROVAL, OTHER_APPROVAL, NO_GOAL],
            Some(FIRST),
        ),
        (
            "project",
            Filter { project: Some(fixtures::PROJECT), ..Filter::ALL },
            &[],
            true,
            None,
            None,
            &[APPROVAL, NO_GOAL],
            Some(APPROVAL),
        ),
        (
            "goal",
            Filter { goal: Some(a::GOAL), ..Filter::ALL },
            &[],
            true,
            None,
            None,
            &[APPROVAL, OTHER_APPROVAL],
            Some(APPROVAL),
        ),
        (
            "project and goal",
            Filter { project: Some(OTHER_PROJECT), goal: Some(a::GOAL), ..Filter::ALL },
            &[],
            true,
            None,
            None,
            &[OTHER_APPROVAL],
            Some(OTHER_APPROVAL),
        ),
        (
            "kind",
            Filter { kind: Some(Kind::Question), ..Filter::ALL },
            &[FIRST],
            true,
            None,
            None,
            &[FIRST],
            Some(FIRST),
        ),
        (
            "later approval",
            Filter::ALL,
            &[FIRST],
            true,
            Some(APPROVAL),
            Some(APPROVAL),
            &[FIRST, OTHER_APPROVAL, NO_GOAL, APPROVAL],
            Some(FIRST),
        ),
        (
            "later inbox",
            Filter::ALL,
            &[FIRST, SECOND],
            true,
            Some(FIRST),
            None,
            &[SECOND, APPROVAL, OTHER_APPROVAL, NO_GOAL, FIRST],
            Some(SECOND),
        ),
        (
            "open approval",
            Filter::ALL,
            &[FIRST],
            true,
            None,
            Some(OTHER_APPROVAL),
            &[FIRST, APPROVAL, OTHER_APPROVAL, NO_GOAL],
            Some(OTHER_APPROVAL),
        ),
        ("unknown inbox", Filter::ALL, &[FIRST], false, None, None, &[], None),
    ]
}
#[test]
fn a_milestone_filter_takes_approvals_of_its_merged_goals() {
    use crate::tests::approvals as a;
    let (mut root, _, approvals) = approval_root();
    let filter = crate::address::Filter { goal: Some(700), ..crate::address::Filter::ALL };
    root_event(&mut root, crate::Event::Went { place: crate::Place::Address(Address::Inbox { filter }) });
    let goal = root.pages.inbox.as_mut().unwrap().goal.take().unwrap();
    let handle = goal.handle;
    let mut known = fixture().inbox.take().unwrap();
    known.cards.clear();
    known.goal = Some(goal);
    known.filter = filter;
    root.pages.inbox = Some(known);
    let mut milestone = fixtures::chat::task();
    milestone.chip.task = 700;
    milestone.chip.details.details.executor =
        c::Executor::Procedure { connector: jig_client::shapes::RECURRING, code: jig_client::shapes::GATHERING };
    let mut out = Queue::uncapped();
    crate::route::told(
        &mut root,
        &fixtures::env(&fixtures::limits()),
        Told::Page {
            handle,
            page: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(Box::new(milestone)))),
        },
        &mut out,
    );
    let mut ended = None;
    for request in &out {
        if let crate::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down {
                    down: jig_client::Down::Read { read, what: jig_client::Readable::Jig(c::Read::Tasks { query, .. }) },
                },
        } = request
            && query.parent == Some(700)
        {
            ended = Some(*read);
        }
    }
    let line = super::goals::line(a::GOAL, Wall::EPOCH);
    root_event(
        &mut root,
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::ReadDone {
                    read: ended.expect("milestone's ended goals read"),
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(
                        c::TaskPage {
                            ended_mark: 0,
                            live: List::uncapped(),
                            live_after: None,
                            ended: c::EndedGroup::Rows {
                                rows: List::from_boxed(Box::new([line])),
                                after: None,
                                cut: false,
                            },
                        },
                    )))),
                },
            },
        },
    );
    a::deliver(
        &mut root,
        approvals,
        &[
            a::row(a::CHANGE, fixtures::PROJECT, Some(a::GOAL)),
            a::row(NO_GOAL_CHANGE, fixtures::PROJECT, None),
            a::row(a::OTHER_CHANGE, fixtures::PROJECT, Some(999)),
        ],
        0,
    );
    let needs = root.pages().needs().needs(root.pages().inbox().unwrap(), root.forge().approvals());
    assert_eq!(needs.len(), 1);
    assert_eq!(needs[0].object(), Some(ObjectKey::Task(a::CHANGE)));
}

#[test]
fn needs_take_the_approvals_after_the_inbox_by_its_filter() {
    use crate::tests::approvals as a;
    for (name, filter, objects, known, later, at, expected, shown) in approval_cases() {
        let (mut root, _, watch) = approval_root();
        let mut cards = if *known { fixture() } else { f::pages(FIRST, f::question()) };
        let inbox = cards.inbox.as_mut().unwrap();
        let template = inbox.cards.get(0).unwrap().clone();
        inbox.cards.clear();
        inbox.filter = *filter;
        for object in *objects {
            let mut card = template.clone();
            card.object = *object;
            card.group = c::InboxGroup::Questions;
            inbox.cards.push(card).unwrap();
        }
        root.pages.inbox = cards.inbox.take();
        a::deliver(
            &mut root,
            watch,
            &[
                a::row(a::CHANGE, fixtures::PROJECT, Some(a::GOAL)),
                a::row(a::OTHER_CHANGE, OTHER_PROJECT, Some(a::GOAL)),
                a::row(NO_GOAL_CHANGE, fixtures::PROJECT, None),
            ],
            0,
        );
        if let Some(object) = at {
            root_event(
                &mut root,
                crate::Event::Act { action: crate::Action::Pages(pages::Act::Needs(Act::Open { object: *object })) },
            );
        }
        if let Some(object) = later {
            root_event(
                &mut root,
                crate::Event::Act { action: crate::Action::Pages(pages::Act::Needs(Act::Later { object: *object })) },
            );
            assert!(root.pages().needs().later(*object), "{name}");
        }
        let session = root.pages().needs();
        let inbox = root.pages().inbox().unwrap();
        let needs = session.needs(inbox, root.forge().approvals());
        let mut objects = List::with_capacity(u32::try_from(needs.len()).unwrap());
        for need in &needs {
            objects.push(need.object().expect("fixture has an object")).unwrap();
        }
        assert_eq!(objects.as_slice(), *expected, "{name}");
        let all = session.all(inbox, root.forge().approvals());
        let mut shared = List::uncapped();
        for need in &all {
            assert_eq!(need.severity(session.findings()), None, "{name}");
            let pages::findings::Need::Existing(need) = need else { panic!("no findings") };
            shared.push(need.object().expect("fixture has an object")).unwrap();
        }
        assert_eq!(shared.as_slice(), *expected, "shared order without findings: {name}");
        let selected = match session.shown(inbox, root.forge().approvals()) {
            Some(need) => need.object(),
            None => None,
        };
        assert_eq!(selected, *shown, "{name}");
    }
}
#[test]
fn standing_watch_opens_once_for_project_closes_on_welcome_and_signout_and_reopens() {
    let (root, _) = count_root();
    let mut pages = Pages::new();
    let client = root.client();
    let project = pages::Act::Project { project: fixtures::PROJECT };
    let welcome = Address::Welcome { step: crate::Step::Ready };
    assert_eq!(needs::handle().number, u64::MAX - 3);
    assert_eq!(standing(&page_event(&mut pages, client, pages::Event::Link { link: jig_client::Link::Live }), true), 0);
    assert_eq!(standing(&page_event(&mut pages, client, pages::Event::Act { act: project.clone() }), true), 1);
    assert_eq!(standing(&page_event(&mut pages, client, pages::Event::Act { act: project.clone() }), true), 0);
    assert_eq!(standing(&page_event(&mut pages, client, pages::Event::Went { address: welcome.clone() }), false), 1);
    assert_eq!(standing(&page_event(&mut pages, client, pages::Event::Act { act: project.clone() }), true), 0);
    for link in [jig_client::Link::SignedOut, jig_client::Link::OutOfDate] {
        assert_eq!(standing(&page_event(&mut pages, client, pages::Event::Went { address: chats() }), true), 1);
        assert_eq!(standing(&page_event(&mut pages, client, pages::Event::Link { link }), false), 1);
        assert_eq!(
            standing(&page_event(&mut pages, client, pages::Event::Link { link: jig_client::Link::Live }), true),
            0
        );
        assert_eq!(standing(&page_event(&mut pages, client, pages::Event::Act { act: project.clone() }), true), 1);
        page_event(&mut pages, client, pages::Event::Went { address: welcome.clone() });
    }
}
#[test]
fn across_count_counts_shared_proposals_once_and_subtracts_a_held_answer() {
    let (mut root, watch) = count_root();
    let mut rows = List::with_capacity(3);
    for (object, project) in [(FIRST, fixtures::PROJECT), (SECOND, OTHER_PROJECT)] {
        rows.push(crate::tests::documents::entry(object, project, 1, Wall::EPOCH, None)).unwrap();
    }
    let mut proposal =
        crate::tests::documents::entry(ObjectKey::Proposal(f::PROPOSAL), fixtures::PROJECT, 1, Wall::EPOCH, None);
    proposal.project = None;
    proposal.projects = List::with_capacity(2);
    proposal.projects.push(fixtures::PROJECT).unwrap();
    proposal.projects.push(OTHER_PROJECT).unwrap();
    rows.push(proposal).unwrap();
    let inbox = crate::tests::documents::inbox(rows, 99, c::Count { value: 0, limited: false }, 0, false);
    super::welcome::deliver(&mut root, watch, c::Delivery::Inbox(Box::new(inbox)));
    assert_eq!(
        root.pages().needs().count_across(root.client(), root.forge().approvals()),
        needs::Count { count: 3, cut: false }
    );
    assert_eq!(root.pages().needs().count(root.client(), root.forge().approvals(), fixtures::PROJECT).count, 2);
    root.pages.inbox = fixture().inbox.take();
    root_event(
        &mut root,
        crate::Event::Act {
            action: crate::Action::Pages(pages::Act::Needs(Act::Choose { object: FIRST, words: Box::from(CHOICE) })),
        },
    );
    assert!(root.pages().needs().held(needs::Subject::Object(FIRST)));
    assert_eq!(root.pages().needs().count_across(root.client(), root.forge().approvals()).count, 2);
    assert_eq!(root.pages().needs().count(root.client(), root.forge().approvals(), fixtures::PROJECT).count, 1);
}

#[test]
fn standing_count_is_cut_only_when_needs_run_past_the_window() {
    for updates in [false, true] {
        let (mut root, watch) = count_root();
        let mut rows = List::with_capacity(5);
        for number in 1..=4 {
            rows.push(crate::tests::documents::entry(
                ObjectKey::Question { task: f::TASK, message: number },
                fixtures::PROJECT,
                number,
                Wall::EPOCH,
                None,
            ))
            .unwrap();
        }
        if updates {
            rows.push(crate::tests::documents::entry(
                ObjectKey::Result(f::TASK),
                fixtures::PROJECT,
                5,
                Wall::EPOCH,
                None,
            ))
            .unwrap();
        }
        let inbox = crate::tests::documents::inbox(rows, 4, c::Count { value: 0, limited: false }, 0, true);
        super::welcome::deliver(&mut root, watch, c::Delivery::Inbox(Box::new(inbox)));
        let expected = needs::Count { count: 4, cut: !updates };
        assert_eq!(root.pages().needs().count(root.client(), root.forge().approvals(), fixtures::PROJECT), expected);
        assert_eq!(root.pages().needs().count_across(root.client(), root.forge().approvals()), expected);
    }
}

#[test]
fn standing_count_filters_projects_subtracts_answered_keeps_later_and_reports_cut_and_end() {
    for (inbox_cut, more) in [(false, 1), (true, 0)] {
        let (mut root, watch, approvals) = approval_root();
        assert_eq!(
            root.pages().needs().count(root.client(), root.forge().approvals(), fixtures::PROJECT),
            needs::Count::default()
        );
        crate::tests::approvals::deliver(
            &mut root,
            approvals,
            &[
                crate::tests::approvals::row(crate::tests::approvals::CHANGE, fixtures::PROJECT, None),
                crate::tests::approvals::row(crate::tests::approvals::OTHER_CHANGE, OTHER_PROJECT, None),
            ],
            more,
        );
        assert_eq!(root.pages().needs().count_across(root.client(), root.forge().approvals()), needs::Count::default());
        let mut rows = List::with_capacity(4);
        for (object, project) in [
            (FIRST, fixtures::PROJECT),
            (SECOND, fixtures::PROJECT),
            (THIRD, OTHER_PROJECT),
            (ObjectKey::Result(f::TASK), fixtures::PROJECT),
        ] {
            rows.push(crate::tests::documents::entry(object, project, 1, Wall::EPOCH, None)).unwrap();
        }
        let inbox = crate::tests::documents::inbox(rows, 99, c::Count { value: 1, limited: false }, 0, inbox_cut);
        let before = pages::shown(root.pages());
        super::welcome::deliver(&mut root, watch, c::Delivery::Inbox(Box::new(inbox)));
        assert!(pages::shown(root.pages()) > before);
        assert_eq!(
            root.pages().needs().count(root.client(), root.forge().approvals(), fixtures::PROJECT),
            needs::Count { count: 3, cut: more > 0 }
        );
        assert_eq!(
            root.pages().needs().count_across(root.client(), root.forge().approvals()),
            needs::Count { count: 5, cut: more > 0 }
        );
        let mut cards = fixture();
        add(&mut cards, SECOND, fixtures::PROJECT);
        root.pages.inbox = cards.inbox.take();
        root_event(
            &mut root,
            crate::Event::Act {
                action: crate::Action::Pages(pages::Act::Needs(Act::Later {
                    object: ObjectKey::Task(crate::tests::approvals::CHANGE),
                })),
            },
        );
        assert_eq!(root.pages().needs().count(root.client(), root.forge().approvals(), fixtures::PROJECT).count, 3);
        assert_eq!(root.pages().needs().count_across(root.client(), root.forge().approvals()).count, 5);
        root_event(
            &mut root,
            crate::Event::Act {
                action: crate::Action::Pages(pages::Act::Needs(Act::Choose {
                    object: FIRST,
                    words: Box::from(CHOICE),
                })),
            },
        );
        assert_eq!(root.pages().needs().count(root.client(), root.forge().approvals(), fixtures::PROJECT).count, 2);
        assert_eq!(root.pages().needs().count_across(root.client(), root.forge().approvals()).count, 4);
        let before = pages::shown(root.pages());
        let out = root_event(
            &mut root,
            crate::Event::Client {
                event: jig_client::Event::Up {
                    up: jig_client::Up::WatchEnded { watch, end: c::WatchEnd::SubjectEnded },
                },
            },
        );
        assert!(pages::shown(root.pages()) > before);
        assert_eq!(
            root.pages().needs().count(root.client(), root.forge().approvals(), fixtures::PROJECT),
            needs::Count::default()
        );
        assert_eq!(root.pages().needs().count_across(root.client(), root.forge().approvals()), needs::Count::default());
        assert!(opens(&out).is_empty());
    }
}

#[test]
fn reply_past_choice_bound_is_held_whole_for_the_engine() {
    let words = repeated(temper_client_protocol_wire::CUE_BYTES.checked_add(1).unwrap(), b"");
    let mut limits = fixtures::limits();
    limits.client.domain.long_text = 2048;
    let env = fixtures::env(&limits);
    let client = super::composer::root(&limits);
    for explicitly_open in [false, true] {
        for (mut pages, object) in answer_fixtures() {
            if explicitly_open {
                act(&mut pages, 0, Act::OpenReply { object });
            }
            frame(&mut pages, &env, client.client());
            let mut out = Queue::uncapped();
            for act in
                [pages::Act::CardWords { object, words: words.clone() }, pages::Act::Needs(Act::SendReply { object })]
            {
                pages::step(&mut pages, &env, client.client(), pages::Event::Act { act }, &mut out);
            }
            assert!(out.is_empty());
            assert!(
                pages.needs().held(needs::Subject::Object(object)),
                "{object:?}: reply opened explicitly: {explicitly_open}"
            );
            let (_, ask) = sent(&mut fire(&mut pages, HOLD_DUE));
            let sent = c::Text::new(words.clone(), limits.client.domain.long_text).unwrap();
            let on = if object == FIRST {
                c::AnswerOn::Question { task: f::TASK, message: f::MESSAGE, words: sent }
            } else {
                c::AnswerOn::Person { task: f::TASK, revision: f::REVISION, answer: c::PersonAnswer::Words(sent) }
            };
            assert_eq!(ask, c::Ask::Answer { project: fixtures::PROJECT, on });
        }
    }
    let object = ObjectKey::Proposal(f::PROPOSAL);
    let mut pages = f::pages(object, f::proposal(c::ActKind::Reject, c::Admission::Allowed));
    frame(&mut pages, &env, client.client());
    for (words, kept) in [
        (repeated(limits.client.domain.text, b""), true),
        (repeated(limits.client.domain.text.checked_add(1).unwrap(), b""), false),
    ] {
        let mut out = Queue::uncapped();
        pages::step(
            &mut pages,
            &env,
            client.client(),
            pages::Event::Act { act: pages::Act::CardWords { object, words: words.clone() } },
            &mut out,
        );
        assert!(out.is_empty());
        assert!(!pages.needs().replying(object));
        let card_words = pages.inbox().unwrap().cards.get(0).unwrap().words.as_ref().unwrap().bytes();
        if kept {
            assert_eq!(card_words, &*words);
        } else {
            assert_eq!(card_words.len(), usize::try_from(limits.client.domain.text).unwrap());
        }
    }
}

#[test]
fn a_choice_pressed_while_the_inbox_reads_again_is_held_and_sent() {
    for filter in [
        crate::address::Filter { project: Some(fixtures::PROJECT), ..crate::address::Filter::ALL },
        crate::address::Filter::ALL,
    ] {
        let (mut root, watch) = fixtures::inbox_home(filter);
        let rows = refresh_rows();
        fixtures::inbox_entries(&mut root, watch, rows.clone());
        if filter.project.is_some() {
            let queries = root.pages().inbox().unwrap().queries;
            for (index, handle) in queries.into_iter().enumerate() {
                let rows = if index == 0 { rows.clone() } else { List::with_capacity(0) };
                refresh_page(
                    &mut root,
                    handle,
                    c::ReadValue::Inbox(Box::new(c::InboxPage {
                        rows,
                        cut: false,
                        before: None,
                        after: None,
                        selection: None,
                    })),
                );
            }
        }
        let handle = root.pages().inbox().unwrap().cards.get(0).unwrap().handle;
        let mut question = f::question();
        if let c::ReadValue::Question(question) = &mut question {
            question.words = c::DocumentText::complete(f::text(b"Which?\nChoice: Use the first"));
        }
        refresh_page(&mut root, handle, question);
        let choose = Act::Choose { object: FIRST, words: Box::from(CHOICE) };
        root_act(&mut root, 0, choose.clone());
        root_act(&mut root, 0, Act::Undo { subject: needs::Subject::Object(FIRST) });
        fixtures::inbox_entries(&mut root, watch, refresh_rows());
        let out = root_act(&mut root, 0, choose);
        assert!(out.is_empty(), "{out:?}");
        assert!(root.pages().needs().held(needs::Subject::Object(FIRST)), "choice during refresh at {filter:?}");
        assert!(root_fire(&mut root, BEFORE_HOLD).is_empty());
        assert_eq!(sent(&mut root_fire(&mut root, HOLD_DUE)).1, expected(FIRST, CHOICE, fixtures::PROJECT));
        assert!(root_fire(&mut root, SECOND_HOLD).is_empty());
    }
}
// Filtered Needs you holds Tell's naming reads on the same client that opened them.
fn root_act(root: &mut crate::Domain, millis: u64, act: Act) -> Queue<Request> {
    let mut env = fixtures::env(&fixtures::limits());
    env.now = Time::ZERO.saturating_add(Duration::from_millis(millis));
    env.wall = Wall::from_nanos(Duration::from_millis(millis).as_nanos());
    let mut out = Queue::uncapped();
    pages::step(&mut root.pages, &env, &root.client, pages::Event::Act { act: pages::Act::Needs(act) }, &mut out);
    out
}
fn root_fire(root: &mut crate::Domain, millis: u64) -> Queue<Request> {
    let mut env = fixtures::env(&fixtures::limits());
    env.now = Time::ZERO.saturating_add(Duration::from_millis(millis));
    let mut out = Queue::uncapped();
    pages::fire(&mut root.pages, &env, &root.client, &mut out);
    out
}
const FIRST_AT: u64 = 1;
const SECOND_AT: u64 = super::findings::FINDING_AT + 1;
const QUESTIONS: [(ObjectKey, u64); 2] = [(FIRST, FIRST_AT), (SECOND, SECOND_AT)];
fn deliver_questions(root: &mut crate::Domain, watch: skein_lib::Token, questions: &[(ObjectKey, u64)]) {
    let mut rows = List::with_capacity(u32::try_from(questions.len()).unwrap());
    for (object, at) in questions {
        rows.push(crate::tests::documents::entry(*object, fixtures::PROJECT, *at, Wall::from_nanos(*at), None))
            .unwrap();
    }
    fixtures::inbox_entries(root, watch, rows);
    for (object, at) in questions {
        let mut handle = None;
        for card in &root.pages().inbox().unwrap().cards {
            if card.object == *object {
                handle = Some(card.handle);
                break;
            }
        }
        let c::ReadValue::Question(mut question) = f::question() else { panic!("question fixture") };
        question.since = Wall::from_nanos(*at);
        refresh_page(root, handle.expect("question read"), c::ReadValue::Question(question));
    }
}
fn mixed_needs() -> (crate::Domain, skein_lib::Token) {
    let (mut root, watch) = super::findings::backlog_root();
    deliver_questions(&mut root, watch, &QUESTIONS);
    (root, watch)
}
fn open_finding() -> pages::Act {
    pages::Act::Finding(pages::findings::Act::Open { id: super::findings::ID })
}
fn root_page_act(root: &mut crate::Domain, act: pages::Act) -> Queue<crate::Request> {
    root_event(root, crate::Event::Act { action: crate::Action::Pages(act) })
}
fn root_went(root: &mut crate::Domain, address: Address) -> Queue<crate::Request> {
    root_event(root, crate::Event::Went { place: crate::Place::Address(address) })
}
#[test]
fn open_names_a_finding_and_close_releases_it() {
    let (mut root, _) = mixed_needs();
    root_page_act(&mut root, open_finding());
    let opened = open_act(root.pages(), root.forge().approvals());
    root_page_act(&mut root, pages::Act::Needs(Act::Close));
    let closed = open_act(root.pages(), root.forge().approvals());
    assert_eq!([opened, closed], [Some(open_finding()), None]);
}
#[test]
fn held_backlog_advances_to_the_need_after_the_finding() {
    let (mut root, _) = mixed_needs();
    root_page_act(&mut root, open_finding());
    root_page_act(&mut root, pages::Act::Finding(pages::findings::Act::Backlog { id: super::findings::ID }));
    let successor = open_act(root.pages(), root.forge().approvals());
    let subject = needs::Subject::Finding(super::findings::ID);
    root_page_act(&mut root, pages::Act::Needs(Act::Undo { subject }));
    assert_eq!([successor, open_act(root.pages(), root.forge().approvals())], [const { Some(open_object(SECOND)) }; 2]);
}
#[test]
fn a_document_update_removing_the_open_need_closes_it() {
    let (mut root, watch) = fixtures::inbox_home(crate::address::Filter::ALL);
    deliver_questions(&mut root, watch, &QUESTIONS);
    root_page_act(&mut root, open_object(SECOND));
    deliver_questions(&mut root, watch, &[(FIRST, FIRST_AT)]);
    let approvals = root.forge().approvals();
    assert_eq!((open_act(root.pages(), approvals), pager(root.pages(), approvals)), (None, Some(open_object(FIRST))));
}
#[test]
fn returning_to_needs_reopens_neither_questions_nor_findings() {
    for (opening, away) in [(open_object(SECOND), chats()), (open_finding(), Address::AllHome)] {
        let (mut root, watch) = mixed_needs();
        root_page_act(&mut root, opening);
        let away = root_went(&mut root, away);
        let back = root_went(&mut root, inbox_address());
        let watch = opens(&back).get(0).or(opens(&away).get(0)).copied().unwrap_or(watch);
        deliver_questions(&mut root, watch, &QUESTIONS);
        assert_eq!(open_act(root.pages(), root.forge().approvals()), None);
    }
}
fn refresh_rows() -> List<c::InboxEntry> {
    let mut rows = List::with_capacity(1);
    rows.push(fixtures::inbox_entry(FIRST, c::InboxGroup::Questions, fixtures::PROJECT, 1)).unwrap();
    rows
}
fn refresh_page(root: &mut crate::Domain, handle: jig_client::Handle, value: c::ReadValue) {
    crate::route::told(
        root,
        &fixtures::env(&fixtures::limits()),
        Told::Page { handle, page: jig_client::Readout::Jig(c::ReadResult::Value(value)) },
        &mut Queue::uncapped(),
    );
}

#[test]
fn later_reply_undo_choose_sends_the_choice_once() {
    let mut pages = fixture();
    act(&mut pages, 0, Act::Later { object: FIRST });
    reply(&mut pages, b"Reply words");
    act(&mut pages, SECOND_CHOICE, Act::Undo { subject: needs::Subject::Object(FIRST) });
    choose(&mut pages, SECOND_CHOICE, FIRST);
    // A late completion for an earlier send cannot take a new held line.
    outcome(&mut pages, Key { asker: crate::owner::Owner::Pages.asker(), number: 1 }, Outcome::Lost);
    assert!(fire(&mut pages, HOLD_DUE).is_empty());
    assert!(pages.needs().held(needs::Subject::Object(FIRST)));
    assert_eq!(sent(&mut fire(&mut pages, SECOND_HOLD)).1, expected(FIRST, CHOICE, fixtures::PROJECT));
    assert!(fire(&mut pages, SECOND_HOLD + HOLD_DUE).is_empty());
}
#[test]
fn a_refused_choice_or_full_session_says_the_answer_was_not_sent() {
    let mut cue = fixture();
    act(&mut cue, 0, Act::Choose { object: FIRST, words: repeated(temper_client_protocol_wire::CUE_BYTES + 1, b"") });
    let mut full = capacity_fixture();
    for number in 0..CAPACITY {
        choose(&mut full, 0, object(number));
    }
    choose(&mut full, 0, object(CAPACITY));
    for (pages, object, count) in
        [(&mut cue, FIRST, 0), (&mut full, object(CAPACITY), usize::try_from(CAPACITY).unwrap())]
    {
        assert_eq!(lines(pages).len(), count);
        assert!(!pages.needs().held(needs::Subject::Object(object)));
        assert_eq!(pages.needs().toast(), Some(&Toasted::NotSent));
    }
    assert!(fire(&mut cue, HOLD_DUE).is_empty());
    let mut out = fire(&mut full, HOLD_DUE);
    let mut sends = 0;
    while let Some(request) = out.pop() {
        if let Request::Client(jig_client::Event::Send { request: jig_client::Ask::Jig(ask), .. }) = request {
            assert_ne!(*ask, expected(object(CAPACITY), CHOICE, fixtures::PROJECT));
            sends += 1;
        }
    }
    assert_eq!(sends, CAPACITY);
}

fn composer_act(pages: &mut Pages, root: &crate::Domain, limits: &crate::Limits, act: pages::Act) -> Queue<Request> {
    let mut out = Queue::uncapped();
    pages::step(pages, &fixtures::env(limits), root.client(), pages::Event::Act { act }, &mut out);
    out
}
fn composer_reply(words: Box<[u8]>) -> (Pages, crate::Domain, crate::Limits) {
    let limits = super::composer::limits();
    let root = super::composer::root(&limits);
    let mut pages = fixture();
    composer_act(&mut pages, &root, &limits, pages::Act::CardWords { object: FIRST, words });
    (pages, root, limits)
}
fn composer_words(pages: &Pages) -> &[u8] {
    pages.inbox().unwrap().cards.get(0).unwrap().words.as_ref().unwrap().bytes()
}
#[test]
fn a_report_reply_uses_the_lesser_of_the_task_and_persons_bounds() {
    let limits = super::composer::limits();
    let root = super::composer::root(&limits);
    let send = pages::Act::Needs(Act::SendReply { object: REPORT });
    for (report_bound, excess, fitting) in [
        (1, Box::from("é".as_bytes()), Box::from(b"x".as_slice())),
        (4096, repeated(super::composer::BOUND + 1, b""), repeated(super::composer::BOUND, b"")),
    ] {
        let mut pages = report(report_bound);
        frame(&mut pages, &fixtures::env(&limits), root.client());
        composer_act(&mut pages, &root, &limits, pages::Act::CardWords { object: REPORT, words: excess.clone() });
        assert!(composer_act(&mut pages, &root, &limits, send.clone()).is_empty());
        assert!(lines(&pages).is_empty());
        assert_eq!(composer_words(&pages), &*excess);
        assert!(fire(&mut pages, HOLD_DUE).is_empty());
        composer_act(&mut pages, &root, &limits, pages::Act::CardWords { object: REPORT, words: fitting.clone() });
        assert!(composer_act(&mut pages, &root, &limits, send.clone()).is_empty());
        assert!(pages.needs().held(needs::Subject::Object(REPORT)));
        let c::Ask::Answer { on: c::AnswerOn::Person { answer: c::PersonAnswer::Words(words), .. }, .. } =
            sent(&mut fire(&mut pages, HOLD_DUE)).1
        else {
            panic!("person task reply")
        };
        assert_eq!(words.bytes(), &*fitting);
    }
}

#[test]
fn a_kilobyte_pasted_is_sent_whole() {
    let words = super::composer::words(super::composer::BOUND);
    let (mut pages, root, limits) = composer_reply(words.clone());
    assert_eq!(composer_words(&pages), &*words);
    composer_act(&mut pages, &root, &limits, pages::Act::Needs(Act::SendReply { object: FIRST }));
    assert!(pages.needs().held(needs::Subject::Object(FIRST)));
    let c::Ask::Answer { on: c::AnswerOn::Question { words: sent, .. }, .. } = sent(&mut fire(&mut pages, HOLD_DUE)).1
    else {
        panic!("reply")
    };
    assert_eq!(sent.bytes(), &*words);
}
#[test]
fn a_paste_past_the_bound_stays_and_sends_nothing() {
    for &(typed, kept, beyond, excess) in super::composer::PAST {
        let (mut pages, root, limits) = composer_reply(super::composer::words(typed));
        let words = super::composer::words(kept);
        assert_eq!(composer_words(&pages), &*words);
        assert_eq!(pages.needs().reply_beyond, beyond);
        assert!(
            composer_act(&mut pages, &root, &limits, pages::Act::Needs(Act::SendReply { object: FIRST })).is_empty()
        );
        assert!(lines(&pages).is_empty());
        assert!(!pages.needs().held(needs::Subject::Object(FIRST)));
        assert_eq!(pages.needs().toast(), None);
        assert_eq!(composer_words(&pages), &*words);
        assert_eq!(
            pages::composer::over(composer_words(&pages), pages.needs().reply_beyond, super::composer::BOUND),
            excess
        );
        assert!(fire(&mut pages, HOLD_DUE).is_empty());
        composer_act(&mut pages, &root, &limits, pages::Act::CardWords { object: FIRST, words: Box::from(*b"short") });
        assert_eq!(pages.needs().reply_beyond, 0);
        composer_act(&mut pages, &root, &limits, pages::Act::Needs(Act::SendReply { object: FIRST }));
        assert!(pages.needs().held(needs::Subject::Object(FIRST)));
        assert_eq!(sent(&mut fire(&mut pages, HOLD_DUE)).1, expected(FIRST, b"short", fixtures::PROJECT));
    }
}

fn asked_row(number: u32, task: u64, at: u64, reach: &temper_protocol_reaches::Reach) -> w::Asked {
    w::Asked { number, task, at, reach: temper_protocol_reaches::reach_record(reach), answered: None }
}

fn why_root(state: &str, rows: &[(u64, u64, temper_protocol_reaches::Reach)]) -> crate::Domain {
    let mut asked = List::with_capacity(16);
    for (index, (task, at, reach)) in rows.iter().enumerate() {
        asked.push(asked_row(u32::try_from(index.checked_add(1).unwrap()).unwrap(), *task, *at, reach)).unwrap();
    }
    why_at(state, Address::Home { project: fixtures::PROJECT }, asked).0
}

fn why_at(state: &str, address: Address, asked: List<w::Asked>) -> (crate::Domain, Queue<crate::Request>) {
    let limits = fixtures::limits();
    let mut root = crate::unlinked(&limits, fixtures::SEED);
    let me = fixtures::start(&mut root, List::with_capacity(0));
    let mut out = root_event(
        &mut root,
        crate::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch: me,
                    event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(fixtures::chats::me()))),
                },
            },
        },
    );
    if state == "unwatched" {
        return (root, out);
    }
    out = root_event(&mut root, crate::Event::Went { place: crate::Place::Address(address) });
    let subject = crate::forge::decided::watch(fixtures::PROJECT, &limits.forge).unwrap();
    let mut watch = None;
    for request in &out {
        if let crate::Request::Unlinked {
            request:
                jig_client::UnlinkedRequest::Down { down: jig_client::Down::Open { watch: found, subject: opened, .. } },
        } = request
            && *opened == subject
        {
            watch = Some(*found);
            break;
        }
    }
    let watch = watch.expect("the project's decided document opens");
    if state != "unknown" {
        let up = if state == "ended" {
            jig_client::Up::WatchEnded { watch, end: c::WatchEnd::NotAllowed }
        } else {
            let document =
                w::Decisions { project: fixtures::PROJECT, rows: List::with_capacity(0), asked, cut: state == "cut" };
            jig_client::Up::FamilyDelivered {
                watch,
                record: jig_client::Family {
                    family: wire::FORGE,
                    version: wire::CLIENT_VERSION,
                    bytes: wire::decisions(&document),
                },
                digest: [0; 32],
            }
        };
        root_event(&mut root, crate::Event::Client { event: jig_client::Event::Up { up } });
    }
    (root, out)
}
#[test]
#[expect(clippy::too_many_lines, reason = "each row names one question matching or document readiness rule")]
fn why_matches_the_asking_task_and_time_and_waits_for_its_document() {
    use temper_protocol_reaches::{Class, Kind, Reach, Reason};
    let reach = Reach {
        kind: Kind::Implementation,
        class: Class::Ask,
        reason: Reason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        dial: temper_protocol_reaches::Dial::AsSet,
        words: None,
    };
    let other = Reach { kind: Kind::Tests, ..reach };
    let expected = Some(needs::Why::Reach { project: fixtures::PROJECT, reach });
    let mut question = f::question();
    if let c::ReadValue::Question(q) = &mut question {
        q.from = Some(c::Requester::Task(42));
        q.since = Wall::from_nanos(20);
    }
    let mut own = question.clone();
    if let c::ReadValue::Question(q) = &mut own {
        q.from = None;
    }
    let mut person = f::person(c::ActKind::Answer);
    if let c::ReadValue::PersonTask(p) = &mut person {
        p.requester = c::Requester::Task(42);
    }
    let mut timed_person = person.clone();
    if let c::ReadValue::PersonTask(p) = &mut timed_person {
        p.since = Some(Wall::from_nanos(20));
    }
    let mut funds = f::held(c::ActKind::Release);
    if let c::ReadValue::Escalation(e) = &mut funds {
        e.task.hold.as_mut().unwrap().reason = c::HoldCategory::Budget;
    }
    let mut ordinary = person.clone();
    if let c::ReadValue::PersonTask(p) = &mut ordinary {
        p.address = c::PersonAddress::Role(1);
    }
    for (name, page, group, state, rows, why, ready) in [
        (
            "newest eligible",
            question.clone(),
            c::InboxGroup::Questions,
            "delivered",
            Box::from([(42, 20, reach), (42, 10, other)].as_slice()),
            expected.clone(),
            true,
        ),
        (
            "later ignored",
            question.clone(),
            c::InboxGroup::Questions,
            "delivered",
            Box::from([(42, 20, reach), (42, 21, other)].as_slice()),
            expected.clone(),
            true,
        ),
        (
            "other task ignored",
            question.clone(),
            c::InboxGroup::Questions,
            "delivered",
            Box::from([(42, 20, reach), (43, 20, other)].as_slice()),
            expected.clone(),
            true,
        ),
        (
            "own task",
            own,
            c::InboxGroup::Questions,
            "delivered",
            Box::from([(f::TASK, 20, reach)].as_slice()),
            expected.clone(),
            true,
        ),
        (
            "person requester newest",
            person,
            c::InboxGroup::PersonTasks,
            "delivered",
            Box::from([(42, 50, reach), (42, 20, other)].as_slice()),
            expected.clone(),
            true,
        ),
        (
            "person timestamp",
            timed_person,
            c::InboxGroup::PersonTasks,
            "delivered",
            Box::from([(42, 20, reach), (42, 21, other)].as_slice()),
            expected.clone(),
            true,
        ),
        (
            "direct",
            question.clone(),
            c::InboxGroup::Questions,
            "delivered",
            Box::from([].as_slice()),
            Some(needs::Why::Direct),
            true,
        ),
        ("cut", question.clone(), c::InboxGroup::Questions, "cut", Box::from([].as_slice()), None, true),
        (
            "cut with row",
            question.clone(),
            c::InboxGroup::Questions,
            "cut",
            Box::from([(42, 20, reach)].as_slice()),
            expected,
            true,
        ),
        ("unwatched", question.clone(), c::InboxGroup::Questions, "unwatched", Box::from([].as_slice()), None, true),
        ("ended", question.clone(), c::InboxGroup::Questions, "ended", Box::from([].as_slice()), None, true),
        ("unknown", question.clone(), c::InboxGroup::Questions, "unknown", Box::from([].as_slice()), None, false),
        (
            "decided",
            question,
            c::InboxGroup::Questions,
            "delivered",
            Box::from([(42, 20, Reach { class: Class::Decide, ..reach })].as_slice()),
            Some(needs::Why::Direct),
            true,
        ),
        (
            "invalid reach",
            f::question(),
            c::InboxGroup::Questions,
            "delivered",
            Box::from([(f::TASK, 0, Reach { reason: Reason::Set { number: 0, name: None }, ..reach })].as_slice()),
            Some(needs::Why::Direct),
            true,
        ),
        (
            "proposal",
            f::proposal(c::ActKind::Accept, c::Admission::Allowed),
            c::InboxGroup::Proposals,
            "unknown",
            Box::from([].as_slice()),
            Some(needs::Why::Proposal),
            true,
        ),
        (
            "held",
            f::held(c::ActKind::Release),
            c::InboxGroup::Escalations,
            "unknown",
            Box::from([].as_slice()),
            Some(needs::Why::Held),
            true,
        ),
        (
            "funds",
            funds,
            c::InboxGroup::Escalations,
            "unknown",
            Box::from([].as_slice()),
            Some(needs::Why::Funds),
            true,
        ),
        ("ordinary person", ordinary, c::InboxGroup::PersonTasks, "unknown", Box::from([].as_slice()), None, true),
    ] {
        let root = why_root(state, &rows);
        let mut pages = fixture();
        let card = pages.inbox.as_mut().unwrap().cards.get_mut(0).unwrap();
        card.page = Some(page);
        card.group = group;
        assert_eq!(needs::why(&root, needs::Need::Card(card)), why, "{name}");
        assert_eq!(needs::ready(&root, needs::Need::Card(card)), ready, "{name}");
    }
    let root = why_root("unknown", &[]);
    let approval = crate::forge::approvals::Row {
        task: f::TASK,
        project: fixtures::PROJECT,
        goal: None,
        forge: 1,
        kind: crate::forge::forges::Kind::Forgejo,
        owner: b"work".as_slice().into(),
        name: b"hello".as_slice().into(),
        pull: 1,
        address: Box::default(),
        title: Box::default(),
        since: Wall::EPOCH,
        scope: fixtures::PROJECT,
        rule: 1,
        role: 1,
        required: 1,
        counted: 0,
        sets: Box::new([]),
        whole: true,
        yours: crate::forge::approvals::Yours::Counts,
        signed: Box::new([]),
        can_sign: Box::new([]),
        can_sign_more: 0,
        size: None,
        bound: None,
    };
    assert_eq!(needs::why(&root, needs::Need::Approval(&approval)), None, "approval");
    assert!(needs::ready(&root, needs::Need::Approval(&approval)), "approval");
}

const PATH_CHAT: u64 = 1;
const PATH_CHANGE: u64 = 2;
const PATH_BUILD: u64 = 3;
const PATH_ASK: u64 = f::MESSAGE;
const PATH_CARD: ObjectKey = ObjectKey::Question { task: PATH_CHAT, message: PATH_ASK };
const PATH_SINCE: u64 = 20;
const CHAT_JUDGED_AT: u64 = PATH_SINCE + 1;

fn path_root(state: &str, nodes: &[w::NeedNode], asked: List<w::Asked>) -> crate::Domain {
    let (mut root, out) = why_at(state, Address::AllHome, asked);
    let watch = opens(&out).as_slice().last().copied().expect("the Home inbox watch");
    let mut row = fixtures::inbox_entry(PATH_CARD, c::InboxGroup::Questions, fixtures::PROJECT, 1);
    let c::ReadValue::Question(mut question) = f::question() else { panic!("question fixture") };
    question.task.task = PATH_CHAT;
    question.from = Some(c::Requester::Task(PATH_CHANGE));
    question.message = PATH_ASK;
    question.since = Wall::from_nanos(PATH_SINCE);
    row.task = c::TaskLink::Live(question.task.clone());
    row.parts = List::from_boxed(Box::new([crate::tests::documents::need_path(nodes)]));
    fixtures::inbox_entries(&mut root, watch, List::from_boxed(Box::new([row])));
    let handle = path_card(&root).handle;
    refresh_page(&mut root, handle, c::ReadValue::Question(question));
    root
}

fn path_card(root: &crate::Domain) -> &pages::inbox::Card {
    root.pages().inbox().unwrap().cards.get(0).expect("chat's question card")
}

fn path_reach(kind: temper_protocol_reaches::Kind) -> temper_protocol_reaches::Reach {
    use temper_protocol_reaches::{Class, Dial, Reach, Reason};
    Reach {
        kind,
        class: Class::Ask,
        reason: Reason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        dial: Dial::AsSet,
        words: None,
    }
}

fn chat_row(answered: Option<w::Answered>, reach: &temper_protocol_reaches::Reach) -> w::Asked {
    w::Asked { answered, ..asked_row(1, PATH_CHAT, CHAT_JUDGED_AT, reach) }
}

#[test]
fn a_matching_chat_judgement_supplies_the_path_judgement_and_why() {
    use temper_protocol_reaches::{Kind, Reason};
    let nodes = crate::tests::documents::dependency_path(PATH_BUILD, PATH_CHANGE, PATH_CHAT);
    let builder = asked_row(2, PATH_BUILD, PATH_SINCE, &path_reach(Kind::Implementation));
    for (reason, state) in [
        (Reason::Kind, "delivered"),
        (Reason::Set { number: 1, name: skein_lib::Name::from_checked(b"schemas") }, "delivered"),
        (Reason::Always, "cut"),
    ] {
        let reach = temper_protocol_reaches::Reach { reason, ..path_reach(Kind::Dependency) };
        let answered = Some(w::Answered { asker: PATH_CHANGE, question: PATH_ASK, head: None });
        let asked = List::from_boxed(Box::new([chat_row(answered, &reach), builder.clone()]));
        let root = path_root(state, &nodes, asked);
        let need = needs::Need::Card(path_card(&root));
        let path = needs::path(&root, need).expect("path on the card");
        assert_eq!(path.nodes.as_slice(), nodes);
        assert_eq!(path.judgement, needs::Judgement::Asked { reach });
        assert_eq!(needs::why(&root, need), Some(needs::Why::Reach { project: fixtures::PROJECT, reach }));
    }
}

#[test]
fn another_questions_judgement_leaves_the_builders_why() {
    use temper_protocol_reaches::Kind;
    let nodes = crate::tests::documents::dependency_path(PATH_BUILD, PATH_CHANGE, PATH_CHAT);
    let implementation = path_reach(Kind::Implementation);
    let wording = path_reach(Kind::Wording);
    let dependency = path_reach(Kind::Dependency);
    for row in [
        asked_row(1, PATH_CHANGE, PATH_SINCE, &dependency), // no chat row
        chat_row(Some(w::Answered { asker: PATH_CHAT, question: PATH_ASK, head: None }), &dependency),
        chat_row(Some(w::Answered { asker: PATH_CHANGE, question: PATH_ASK + 1, head: None }), &dependency),
        w::Asked {
            task: PATH_CHANGE,
            ..chat_row(Some(w::Answered { asker: PATH_CHANGE, question: PATH_ASK, head: None }), &dependency)
        },
    ] {
        let asked = List::from_boxed(Box::new([
            row,
            asked_row(2, PATH_BUILD, PATH_SINCE - 1, &wording),
            asked_row(3, PATH_BUILD, PATH_SINCE, &implementation),
            asked_row(4, PATH_BUILD, PATH_SINCE + 1, &wording),
        ]));
        let root = path_root("delivered", &nodes, asked);
        let need = needs::Need::Card(path_card(&root));
        assert_eq!(needs::path(&root, need).unwrap().judgement, needs::Judgement::Unjudged);
        assert_eq!(
            needs::why(&root, need),
            Some(needs::Why::Reach { project: fixtures::PROJECT, reach: implementation })
        );
    }
}

#[test]
fn an_incomplete_document_leaves_only_the_path_nodes() {
    let nodes = crate::tests::documents::dependency_path(PATH_BUILD, PATH_CHANGE, PATH_CHAT);
    for (state, ready) in [("cut", true), ("ended", true), ("unknown", false)] {
        let root = path_root(state, &nodes, List::with_capacity(0));
        let need = needs::Need::Card(path_card(&root));
        let path = needs::path(&root, need).unwrap();
        assert_eq!(path.nodes.as_slice(), nodes, "{state}");
        assert_eq!(path.judgement, needs::Judgement::Unknown, "{state}");
        assert_eq!(needs::ready(&root, need), ready, "{state}");
    }
}

#[test]
fn an_empty_path_keeps_the_senders_reason() {
    use temper_protocol_reaches::Kind;
    let reach = path_reach(Kind::Implementation);
    let asked = List::from_boxed(Box::new([asked_row(1, PATH_CHANGE, PATH_SINCE, &reach)]));
    let root = path_root("delivered", &[], asked);
    let need = needs::Need::Card(path_card(&root));
    assert!(needs::path(&root, need).is_none());
    assert_eq!(needs::why(&root, need), Some(needs::Why::Reach { project: fixtures::PROJECT, reach }));
}

#[test]
fn close_folds_the_open_reply() {
    let mut pages = three_needs();
    act(&mut pages, 0, Act::Open { object: SECOND });
    act(&mut pages, 0, Act::OpenReply { object: SECOND });
    assert!(pages.needs().replying(SECOND));
    act(&mut pages, 0, Act::Close);
    assert!(!pages.needs().replying(SECOND));
}

#[test]
fn needs_interleave_approvals_with_inbox_cards_oldest_first_and_later_last() {
    use crate::tests::approvals as a;
    let (mut root, _, watch) = approval_root();
    let mut cards = fixture();
    add(&mut cards, SECOND, fixtures::PROJECT);
    add(&mut cards, THIRD, fixtures::PROJECT);
    let inbox = cards.inbox.as_mut().unwrap();
    for (index, since) in [20, 1, 30].into_iter().enumerate() {
        let card = inbox.cards.get_mut(u32::try_from(index).unwrap()).unwrap();
        let Some(c::ReadValue::Question(question)) = &mut card.page else { panic!("question fixture") };
        question.since = Wall::from_nanos(since);
    }
    root.pages.inbox = cards.inbox.take();
    let mut first = a::row(a::CHANGE, fixtures::PROJECT, None);
    first.since = 10;
    let mut second = a::row(a::OTHER_CHANGE, fixtures::PROJECT, None);
    second.since = 25;
    a::deliver(&mut root, watch, &[first, second], 0);
    root_event(
        &mut root,
        crate::Event::Act { action: crate::Action::Pages(pages::Act::Needs(Act::Later { object: SECOND })) },
    );
    let session = root.pages().needs();
    let inbox = root.pages().inbox().unwrap();
    let approvals = root.forge().approvals();
    let expected = [ObjectKey::Task(a::CHANGE), FIRST, ObjectKey::Task(a::OTHER_CHANGE), THIRD, SECOND];
    let mut cards = List::with_capacity(5);
    for need in &session.needs(inbox, approvals) {
        cards.push(need.object().expect("fixture has an object")).unwrap();
    }
    assert_eq!(cards.as_slice(), expected);
    cards.clear();
    for need in &session.all(inbox, approvals) {
        let pages::findings::Need::Existing(need) = need else { panic!("no findings") };
        cards.push(need.object().expect("fixture has an object")).unwrap();
    }
    assert_eq!(cards.as_slice(), expected);
}

fn addressed(filter: InboxFilter, key: NeedKey) -> Address {
    Address::InboxDetail { filter, detail: InboxDetail::Need(key) }
}
fn question_key(object: ObjectKey) -> NeedKey {
    let ObjectKey::Question { task, message } = object else { panic!("expected a question") };
    NeedKey::Task { task, at: Some(TaskNeed::Question(message)) }
}
fn addressed_key(root: &crate::Domain) -> Option<NeedKey> {
    root.pages().needs().open_all(root.pages().inbox().unwrap(), root.forge().approvals())?.key()
}
fn navigation(out: &Queue<crate::Request>) -> Box<[(Address, bool)]> {
    let mut shows = List::with_capacity(out.len());
    for request in out {
        if let crate::Request::Show { address, replace } = request {
            shows.push((address.clone(), *replace)).unwrap();
        }
    }
    shows.into_boxed()
}
fn addressing_rows(objects: &[ObjectKey]) -> List<c::InboxEntry> {
    let mut rows = List::with_capacity(u32::try_from(objects.len()).unwrap());
    for (index, object) in objects.iter().enumerate() {
        let at = u64::try_from(index).unwrap().checked_add(1).unwrap();
        rows.push(crate::tests::documents::entry(*object, fixtures::PROJECT, at, Wall::from_nanos(at), None)).unwrap();
    }
    rows
}

#[test]
fn a_direct_question_address_matches_its_number_and_never_falls_through() {
    let detail = addressed(InboxFilter::ALL, question_key(SECOND));
    let mut root = crate::unlinked(&fixtures::limits(), fixtures::SEED);
    let me = fixtures::start(&mut root, List::with_capacity(0));
    // Open the URL before the session's first frame and inbox delivery.
    let boot = root_went(&mut root, detail.clone());
    let frame = super::welcome::deliver(&mut root, me, c::Delivery::Me(Box::new(fixtures::chats::me())));
    let watches = opens(&boot);
    let after_frame = opens(&frame);
    let watch = *watches.get(0).or(after_frame.get(0)).expect("the detail reads the inbox");
    assert_eq!(root.pages().address(), &detail);
    assert_eq!(navigation(&boot).as_ref(), &[]);
    assert_eq!(navigation(&frame).as_ref(), &[]);
    assert!(addressed_key(&root).is_none());
    deliver_questions(&mut root, watch, &QUESTIONS);
    assert_eq!(addressed_key(&root), Some(question_key(SECOND)));
    let gone = fixtures::inbox_entries(&mut root, watch, addressing_rows(&[FIRST]));
    assert!(addressed_key(&root).is_none());
    assert_eq!(navigation(&gone).as_ref(), &[(inbox_address(), true)]);
}

fn deliver_needs_page(root: &mut crate::Domain, result: c::ReadResult) -> Queue<crate::Request> {
    let handle = root.pages().inbox().unwrap().queries[0];
    let mut out = Queue::uncapped();
    crate::route::told(
        root,
        &fixtures::env(&fixtures::limits()),
        Told::Page { handle, page: jig_client::Readout::Jig(result) },
        &mut out,
    );
    out
}
fn needs_page(objects: &[ObjectKey], cut: bool, after: Option<c::Cursor>) -> c::ReadResult {
    c::ReadResult::Value(c::ReadValue::Inbox(Box::new(c::InboxPage {
        rows: addressing_rows(objects),
        cut,
        after,
        before: None,
        selection: None,
    })))
}

#[test]
fn a_cut_partial_or_refused_needs_read_does_not_resolve_absence_or_uniqueness() {
    let filter = InboxFilter { project: Some(fixtures::PROJECT), kind: Some(InboxKind::Question), ..InboxFilter::ALL };
    let filtered_list = Address::Inbox { filter };
    let cursor = c::Cursor::new(Box::from([17]), 1).unwrap();
    for key in [NeedKey::Task { task: f::TASK, at: None }, question_key(SECOND)] {
        let (mut root, watch) = fixtures::inbox_home(filter);
        root_went(&mut root, addressed(filter, key));
        fixtures::inbox_entries(&mut root, watch, addressing_rows(&[FIRST]));
        let incomplete = [
            needs_page(&[FIRST], false, Some(cursor.clone())),
            c::ReadResult::None(c::ReadNone::Refused),
            needs_page(&[FIRST], true, None),
        ];
        for (index, page) in incomplete.into_iter().enumerate() {
            if index == 2 {
                fixtures::inbox_entries(&mut root, watch, addressing_rows(&[FIRST]));
            }
            let out = deliver_needs_page(&mut root, page);
            assert_eq!(navigation(&out).as_ref(), &[], "{key:?} cannot be declared missing on an incomplete read");
            assert!(addressed_key(&root).is_none(), "{key:?} cannot select the only retained row");
        }
        fixtures::inbox_entries(&mut root, watch, addressing_rows(&[FIRST]));
        let out = deliver_needs_page(&mut root, needs_page(&[FIRST], false, None));
        if key == question_key(SECOND) {
            assert_eq!(navigation(&out).as_ref(), &[(filtered_list.clone(), true)]);
        } else {
            assert_eq!(addressed_key(&root), Some(question_key(FIRST)));
            assert_eq!(navigation(&out).as_ref(), &[]);
            fixtures::inbox_entries(&mut root, watch, addressing_rows(&[FIRST, SECOND]));
            let out = deliver_needs_page(&mut root, needs_page(&[FIRST, SECOND], false, None));
            assert_eq!(
                navigation(&out).as_ref(),
                &[(filtered_list.clone(), true)],
                "the bare address is now ambiguous"
            );
        }
    }
}

#[test]
fn an_addressed_unread_row_takes_the_last_card_slot() {
    let (mut root, watch) = fixtures::inbox_home(InboxFilter::ALL);
    let window = root.pages().inbox().unwrap().window;
    let target = object(window);
    let mut objects = List::with_capacity(window.checked_add(1).unwrap());
    for number in 0..=window {
        objects.push(object(number)).unwrap();
    }
    let key = question_key(target);
    root_went(&mut root, addressed(InboxFilter::ALL, key));
    fixtures::inbox_entries(&mut root, watch, addressing_rows(objects.as_slice()));
    let inbox = root.pages().inbox().unwrap();
    assert_eq!(inbox.cards.len(), window);
    let mut selected = None;
    for card in &inbox.cards {
        assert_ne!(card.object, object(window.checked_sub(1).unwrap()));
        if card.object == target {
            selected = Some(card.handle);
        }
    }
    let handle = selected.expect("bounded open read");
    let shown = root.pages().needs().open_all(inbox, root.forge().approvals()).unwrap();
    let pages::findings::Need::Row(_) = shown else { panic!("expected unread row") };
    assert_eq!(shown.key(), Some(key));
    refresh_page(&mut root, handle, f::question());
    let inbox = root.pages().inbox().unwrap();
    assert_eq!(addressed_key(&root), Some(key));
    let shown = root.pages().needs().open_all(inbox, root.forge().approvals()).unwrap();
    let pages::findings::Need::Existing(needs::Need::Card(_)) = shown else { panic!("expected read card") };
    fixtures::inbox_entries(&mut root, watch, addressing_rows(objects.as_slice()));
    let inbox = root.pages().inbox().unwrap();
    let shown = root.pages().needs().open_all(inbox, root.forge().approvals()).unwrap();
    let pages::findings::Need::Existing(needs::Need::Card(_)) = shown else {
        panic!("the refresh must keep the read card")
    };
}

#[test]
fn stepping_replaces_the_detail_at_the_same_filter_and_keeps_list_reads() {
    let (mut root, watch) = fixtures::inbox_home(InboxFilter::ALL);
    deliver_questions(&mut root, watch, &QUESTIONS);
    let entries = root.pages().inbox().unwrap().entries;
    let first = addressed(InboxFilter::ALL, question_key(FIRST));
    let second = addressed(InboxFilter::ALL, question_key(SECOND));
    assert_eq!(
        navigation(&root_page_act(&mut root, pages::Act::Go { address: first.clone() })).as_ref(),
        &[(first.clone(), false)]
    );
    assert_eq!(opens(&root_went(&mut root, first)).as_slice(), &[]);
    let next = root_page_act(&mut root, pages::Act::StepNeed { key: question_key(SECOND) });
    assert_eq!(navigation(&next).as_ref(), &[(second.clone(), true)]);
    assert_eq!(opens(&root_went(&mut root, second)).as_slice(), &[]);
    assert_eq!(addressed_key(&root), Some(question_key(SECOND)));
    let at_end = root_page_act(&mut root, pages::Act::StepNeed { key: question_key(THIRD) });
    assert_eq!(navigation(&at_end).as_ref(), &[]);
    let back = root_event(&mut root, crate::Event::Returned { place: crate::Place::Address(inbox_address()) });
    assert_eq!(opens(&back).as_slice(), &[]);
    assert_eq!(root.pages().inbox().unwrap().entries, entries);
    assert!(addressed_key(&root).is_none());
}

#[test]
fn holding_an_addressed_answer_replaces_with_its_successor_or_the_list_and_undo_stays_there() {
    let (mut root, watch) = fixtures::inbox_home(InboxFilter::ALL);
    deliver_questions(&mut root, watch, &QUESTIONS);
    root_went(&mut root, addressed(InboxFilter::ALL, question_key(FIRST)));
    for (object, address) in [(FIRST, addressed(InboxFilter::ALL, question_key(SECOND))), (SECOND, inbox_address())] {
        let out = root_page_act(&mut root, pages::Act::Needs(Act::Choose { object, words: Box::from(CHOICE) }));
        assert_eq!(navigation(&out).as_ref(), &[(address.clone(), true)]);
        assert!(root.pages().needs().held(needs::Subject::Object(object)));
        root_went(&mut root, address.clone());
        let undo = root_page_act(&mut root, pages::Act::Needs(Act::Undo { subject: needs::Subject::Object(object) }));
        assert_eq!(navigation(&undo).as_ref(), &[]);
        assert_eq!(root.pages().address(), &address);
        assert_eq!(root_fire(&mut root, HOLD_DUE).len(), 0);
    }
    assert!(addressed_key(&root).is_none());
}

#[test]
fn an_immediate_act_waits_for_the_delivery_that_removes_its_need() {
    let (mut root, watch) = fixtures::inbox_home(InboxFilter::ALL);
    let object = ObjectKey::Proposal(f::PROPOSAL);
    let key = if let c::Proposer::Task(task) = f::PROPOSAL.proposer {
        NeedKey::Task { task, at: Some(TaskNeed::Proposal(f::PROPOSAL.number)) }
    } else {
        panic!("expected a task proposal")
    };
    fixtures::inbox_entries(&mut root, watch, addressing_rows(&[object]));
    let handle = root.pages().inbox().unwrap().cards.get(0).unwrap().handle;
    refresh_page(&mut root, handle, f::proposal(c::ActKind::Withdraw, c::Admission::Allowed));
    let detail = addressed(InboxFilter::ALL, key);
    root_went(&mut root, detail.clone());
    root_page_act(&mut root, f::decide(object, c::ActKind::Withdraw));
    let out = root_page_act(&mut root, pages::Act::Confirm);
    let mut sends = 0_u32;
    for request in &out {
        if let crate::Request::Unlinked {
            request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { .. } },
        } = request
        {
            sends = sends.checked_add(1).unwrap();
        }
    }
    assert_eq!(sends, 1);
    assert_eq!(navigation(&out).as_ref(), &[]);
    assert_eq!(root.pages().address(), &detail);
    let after = fixtures::inbox_entries(&mut root, watch, addressing_rows(&[]));
    assert_eq!(navigation(&after).as_ref(), &[(inbox_address(), true)]);
}
