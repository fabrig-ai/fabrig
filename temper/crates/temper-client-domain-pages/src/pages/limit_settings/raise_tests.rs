//! A raise from a held card sends one whole list, once, to the owner (configuration/limit-settings.md, 7).
use super::*;
use crate::tests::fixtures::{acts, chats};
use jig_client::{Event, UnlinkedRequest, Watchable};
use skein_lib::Wall;

const NEWEST: u32 = 5;
const LIMIT: &[u8] = b"forge.entries";

fn client(owner: bool) -> jig_client::Client {
    let mut client = chats::observing_me();
    let mut me = chats::me();
    me.deployment_role = Some(if owner { c::HeldRole::Owner } else { c::HeldRole::Member });
    chats::deliver_me(&mut client, me);
    let mut out = Queue::uncapped();
    client.step_unlinked(
        Time::ZERO,
        Wall::EPOCH,
        Event::Watch { handle: forge::ways::handle(), subject: Watchable::Jig(c::Subject::Settings) },
        &mut out,
    );
    let mut opened = None;
    for request in &out {
        if let UnlinkedRequest::Down { down: jig_client::Down::Open { watch, .. } } = request {
            opened = Some(*watch);
        }
    }
    let watch = opened.expect("the settings watch opens");
    let document = c::SettingsDocument {
        newest: NEWEST,
        settings: List::with_capacity(0),
        held: List::with_capacity(0),
        pending: List::with_capacity(0),
    };
    client.step_unlinked(
        Time::ZERO,
        Wall::EPOCH,
        Event::Up {
            up: jig_client::Up::Watched {
                watch,
                event: c::WatchEvent::Delivered(c::Delivery::Settings(Box::new(document))),
            },
        },
        &mut Queue::uncapped(),
    );
    client
}
fn override_of(name: &[u8], value: u64) -> w::LimitOverride {
    w::LimitOverride { name: name.into(), value, reason: b"kept".as_slice().into() }
}
fn held_pages() -> Pages {
    let mut pages = acts::pages(c::ObjectKey::Escalation(acts::TASK), acts::held(c::ActKind::Release));
    let state = &mut pages.limit_settings;
    let row = w::LimitHold {
        task: acts::TASK,
        limit: LIMIT.into(),
        configured: 8,
        needed: 9,
        revision: acts::NEW_REVISION.value,
    };
    state.holds.insert(row.task, row).expect("one hold");
    let mut overrides = List::with_capacity(2);
    overrides.push(override_of(b"forge.client.entries", 12)).expect("room");
    state.value = Some(w::LimitOverrides { overrides });
    state.revision = Some(NEWEST);
    pages
}
fn raised(pages: &mut Pages, client: &jig_client::Client, revision: u64) -> Queue<Request> {
    let limits = crate::tests::fixtures::limits();
    let mut out = Queue::uncapped();
    act(pages, client, &limits, Act::Raise { task: acts::TASK, revision }, &mut out);
    out
}

#[test]
fn an_owners_raise_sends_one_whole_list_against_the_held_revision_and_lets_the_task_run_on() {
    let mut pages = held_pages();
    let mut out = raised(&mut pages, &client(true), acts::NEW_REVISION.value);
    let sent = acts::sent(&mut out);
    let [c::Ask::ChangeSettings(change)] = sent.as_ref() else { panic!("one change: {sent:?}") };
    assert_eq!((change.against, &change.running), (NEWEST, &c::Running::Stays));
    let [item] = change.items.as_slice() else { panic!("one item") };
    assert_eq!(item.setting, c::Setting::Application { kind: 22, scope: 0, number: 1 });
    let c::SettingEdit::Set(c::SettingSet { value: c::SettingValue::Application(encoded) }) = &item.edit else {
        panic!("the list is set")
    };
    let value = w::LimitOverrides::decode(&w::CEILINGS, &mut Reader::new(encoded)).unwrap();
    let [kept, bumped] = value.overrides.as_slice() else { panic!("the kept row and the raised one") };
    assert_eq!((kept.name.as_ref(), kept.value), (b"forge.client.entries".as_slice(), 12));
    assert_eq!((bumped.name.as_ref(), bumped.value), (LIMIT, 16));
    assert!(pages.limit_settings.sending.is_some(), "the card waits for the answer");
    assert!(!pages.limit_settings.ready(), "no second raise while one is out");
    assert!(raised(&mut pages, &client(true), acts::NEW_REVISION.value).is_empty());
}

#[test]
fn a_member_a_stale_hold_or_a_moved_revision_sends_nothing() {
    let owner = client(true);
    assert!(raised(&mut held_pages(), &client(false), acts::NEW_REVISION.value).is_empty(), "only an owner raises");
    assert!(raised(&mut held_pages(), &owner, acts::NEW_REVISION.value + 1).is_empty(), "the hold has moved on");
    let mut pages = held_pages();
    pages.limit_settings.revision = Some(NEWEST - 1);
    assert!(raised(&mut pages, &owner, acts::NEW_REVISION.value).is_empty(), "the value read is out of date");
    let mut pages = held_pages();
    pages.limit_settings.value = None;
    assert!(raised(&mut pages, &owner, acts::NEW_REVISION.value).is_empty(), "no list read, no raise");
}
