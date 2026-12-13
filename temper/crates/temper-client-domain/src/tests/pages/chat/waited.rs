use super::{DELEGATED, EMPTY, f, watches};
use jig_client::{Client, Down, Event, Told, UnlinkedRequest, Watchable, contract as c};
use skein_lib::{List, Queue, Time, Wall};
use temper_client_domain_pages::pages::chat::{NamedWait, OfferLanding};
use temper_fixtures::client_documents::{LANDING_CHANGE, LANDING_OFFER, landing_wait};

const ONE: u32 = 1; // One listed or independently read delegate.
const OTHER_CHAT: u64 = 70;
const PERSON: u64 = 21;
const OTHER_PERSON: u64 = 22;

fn delegate(number: u64) -> c::Task {
    let mut task = f::change();
    task.chip.task = number;
    task.requester = c::Requester::Task(f::TASK);
    task
}

fn open(listed: &[c::Task], called: &[u64]) -> f::Fixture {
    open_parent(parent(listed), called)
}

fn parent(listed: &[c::Task]) -> c::Task {
    let mut parent = f::task();
    parent.delegates = List::uncapped();
    for child in listed {
        parent.delegates.push(c::LiveDelegate { chip: child.chip.clone(), takeover_budget: 0 }).unwrap();
    }
    parent.chip.details.details.live_delegates = parent.delegates.len();
    parent
}

fn open_parent(parent: c::Task, called: &[u64]) -> f::Fixture {
    let mut fixture = f::opened();
    f::activity(&mut fixture, called, f::POSITION);
    deliver_parent(&mut fixture, parent);
    fixture
}

fn deliver_parent(fixture: &mut f::Fixture, parent: c::Task) {
    f::deliver(&mut fixture.client, fixture.watch, parent);
    fixture.chat.told(Time::ZERO, &fixture.client, Told::Changed { handle: fixture.chat.document }, &mut fixture.out);
}

fn deliver(fixture: &mut f::Fixture, documents: &[c::Task]) {
    let watched = watches(&mut fixture.out);
    for document in documents {
        let handle = document_handle(&watched, document.chip.task);
        let watch = open_document(&mut fixture.client, handle, document.chip.task);
        f::deliver(&mut fixture.client, watch, document.clone());
        fixture.chat.told(Time::ZERO, &fixture.client, Told::Changed { handle }, &mut fixture.out);
    }
}

fn document_handle(watched: &[(jig_client::Handle, u64)], task: u64) -> jig_client::Handle {
    for &(handle, number) in watched {
        if number == task {
            return handle;
        }
    }
    panic!("the chat must ask to watch the delegate");
}

fn open_document(client: &mut Client, handle: jig_client::Handle, task: u64) -> skein_lib::Token {
    let mut out = Queue::uncapped();
    client.step_unlinked(
        Time::ZERO,
        Wall::EPOCH,
        Event::Watch { handle, subject: Watchable::Jig(c::Subject::Task { task }) },
        &mut out,
    );
    for request in &out {
        if let UnlinkedRequest::Down {
            down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Task { task: opened }), .. },
        } = request
            && *opened == task
        {
            return *watch;
        }
    }
    panic!("the delegate's document watch must open");
}

const NAMED: &[(u64, bool)] = &[(DELEGATED, false)];

fn assert_waited(fixture: &f::Fixture, me: Option<u64>, count: u32, named: &[(u64, bool)]) {
    let waited = fixture.chat.waited(&fixture.client, me);
    let mut ordered = List::with_capacity(waited.named.len());
    for one in &waited.named {
        let NamedWait::Delegate(delegate) = one else { panic!("a delegate wait") };
        ordered.push((delegate.task.chip.task, delegate.you)).unwrap();
    }
    assert_eq!((waited.count, ordered.as_slice()), (count, named));
    assert_eq!(fixture.chat.waiting_delegates(&fixture.client), count);
}

#[test]
fn waited_reconciles_the_chat_and_delegate_documents_delivered_apart() {
    let running = delegate(DELEGATED);
    let mut ended = running.clone();
    ended.result = Some(c::TaskResult::Document(Box::new(f::result(&ended, c::Ending::Done, None))));
    let mut unrelated = running.clone();
    unrelated.requester = c::Requester::Task(OTHER_CHAT);
    let listed = core::slice::from_ref(&running);
    let called = &[DELEGATED][..];
    for (links, calls, documents, count, named) in [
        (&[][..], called, listed, ONE, NAMED),
        (&[][..], called, core::slice::from_ref(&unrelated), EMPTY, &[][..]),
        (listed, &[][..], &[][..], ONE, &[][..]),
        (listed, &[][..], listed, ONE, NAMED),
        (listed, &[][..], core::slice::from_ref(&ended), EMPTY, &[][..]),
    ] {
        let mut fixture = open(links, calls);
        deliver(&mut fixture, documents);
        assert_waited(&fixture, None, count, named);
    }
}

fn landing_parent(listed: &[c::Task]) -> c::Task {
    let mut parent = parent(listed);
    let wait = landing_wait(f::TASK, LANDING_SINCE);
    parent.waits = List::from_boxed(Box::new([wait.clone()]));
    parent.wait_count = ONE;
    parent.wait = Some(wait);
    parent.waits_on = c::WaitsOn::Nothing;
    parent
}

const LANDING_SINCE: Wall = Wall::from_nanos(10);

#[test]
fn a_landing_is_counted_and_named_after_live_delegates() {
    const BOTH: u32 = 2; // The running delegate and the offer's landing.
    let children = [delegate(DELEGATED)];
    let mut fixture = open_parent(landing_parent(&children), &[]);
    deliver(&mut fixture, &children);
    let waited = fixture.chat.waited(&fixture.client, None);
    let [NamedWait::Delegate(first), NamedWait::Landing(landing)] = waited.named.as_slice() else {
        panic!("delegate then landing: {waited:?}");
    };
    assert_eq!(first.task.chip.task, DELEGATED);
    assert_eq!(*landing, OfferLanding { offer: LANDING_OFFER, change: LANDING_CHANGE, since: LANDING_SINCE });
    assert_eq!(waited.count, BOTH);
    assert_eq!(fixture.chat.waiting_delegates(&fixture.client), ONE);
}

#[test]
fn a_landing_goes_when_the_chats_own_waits_drop_it() {
    let mut parent = landing_parent(&[]);
    let mut fixture = open_parent(parent.clone(), &[]);
    parent.waits.clear();
    parent.wait_count = EMPTY;
    // Leave the line's first wait in place: the chat reads the document's own waits.
    deliver_parent(&mut fixture, parent);
    assert_waited(&fixture, None, EMPTY, &[]);
}

const OLDEST: u64 = 30;
const NEWEST_LOW: u64 = 31;
const NEWEST_HIGH: u64 = 32;
const RETRY: u64 = 33;
const OWNER_RETRY: u64 = 34;
const HELD: u64 = 35;
const QUESTION: u64 = 36;
const SEVEN: u32 = 7; // The seven delegates in the order fixture below.
const EARLY: Wall = Wall::from_nanos(1);
const LATER: Wall = Wall::from_nanos(2);

fn question(task: &mut c::Task, party: u64) {
    task.chip.executor = c::ChipExecutor::Party { party };
    f::phase(task, c::ChipPhase::Person { address: c::PersonAddress::Party(party), taken_by: None, since: None });
}

#[test]
fn waited_orders_by_the_delegates_own_phase_retry_age_and_number() {
    let mut documents = [OLDEST, QUESTION, NEWEST_HIGH, RETRY, HELD, NEWEST_LOW, OWNER_RETRY].map(delegate);
    let listed = documents.clone();
    for task in &mut documents {
        task.made = match task.chip.task {
            NEWEST_LOW | NEWEST_HIGH | OWNER_RETRY => LATER,
            _ => EARLY,
        };
        match task.chip.task {
            QUESTION => question(task, PERSON),
            NEWEST_HIGH => question(task, OTHER_PERSON),
            HELD => f::phase(task, c::ChipPhase::Held { reason: c::HoldCategory::Stopped, revision: 1 }),
            RETRY => {
                task.chip.details.details.retry = Some(c::RetryNotice::Failed {
                    class: c::FailureClass::Temporary,
                    count: 1,
                    allowance: 2,
                    reason: None,
                });
            }
            OWNER_RETRY => {
                task.chip.details.details.retry = Some(c::RetryNotice::OwnerFailed {
                    class: c::HoldFailure::Lost,
                    count: 1,
                    allowance: 2,
                    reason: None,
                });
            }
            _ => {}
        }
    }
    let mut fixture = open(&listed, &[]);
    deliver(&mut fixture, &documents);
    assert_waited(
        &fixture,
        Some(PERSON),
        SEVEN,
        &[
            (QUESTION, true),
            (HELD, false),
            (OWNER_RETRY, false),
            (RETRY, false),
            (NEWEST_LOW, false),
            (NEWEST_HIGH, false),
            (OLDEST, false),
        ],
    );
}
