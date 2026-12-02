//! Copy leases and the watch of a person's standing offers (domain/copies/following.md, 6–7).
use super::{multiple::deliver_exit, *};
use forge_top::{Attend, AttendAnswer};
use temper_client_protocol_wire::{self as client, v1 as c};
use temper_engine_service_vocabulary::{family, forges::Forges};

const OFFERS: Token = Token::new(0x713);
const OUTSIDE_SIGN_IN: Token = Token::new(0x714);
const OUTSIDE_PERSON: u64 = 48;
const LAND: &[u8] = b"land";
const HAND: &[u8] = b"hand-it-over";

pub(super) fn sign_in_other(world: &mut World) {
    world.signed_in = None;
    world.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(OUTSIDE_SIGN_IN),
        identity: people::Identity {
            key: forge_top::user_key(1, OUTSIDE_PERSON),
            login: b"outside".as_slice().into(),
            name: b"Outside".as_slice().into(),
        },
    }));
    world.oracle_settle();
    assert!(world.signed_in.is_some());
}

fn attend(world: &mut World, key: u8, chat: u64, leave: bool) -> AttendAnswer {
    let answer = application(world, key, u64::from(key), Application::Attend(Attend { chat, leave }));
    let ApplicationAnswer::Attend(answer) = answer else { panic!("attendance answer: {answer:?}") };
    answer
}

#[test]
fn a_copy_chat_is_attended_only_by_its_person_and_without_a_durable_lease() {
    let (mut world, chat) = start_watched_chat();
    let turn = first_turn(&mut world, chat);
    reply(&mut world, &turn, engine::Parts::none());
    let ordinary = ordinary_start(&mut world, 182);
    assert_eq!(attend(&mut world, 183, ordinary, false), AttendAnswer::Unknown);
    let owner = world.signed_in;
    sign_in_other(&mut world);
    assert_eq!(attend(&mut world, 184, chat, false), AttendAnswer::Unknown);
    world.signed_in = owner;

    watch_copy(&mut world, chat);
    assert!(!watched_copy(&mut world).attended);
    assert_eq!(attend(&mut world, 185, chat, false), AttendAnswer::Attended);
    assert!(watched_copy(&mut world).attended, "attending marks the copy");
    jump(&mut world, 30);
    assert_eq!(attend(&mut world, 186, chat, false), AttendAnswer::Attended);
    jump(&mut world, 60);
    assert!(world.party_copy(PROJECT, chat).unwrap().attended, "renewal extended the lease");
    jump(&mut world, 31);
    assert!(!world.party_copy(PROJECT, chat).unwrap().attended, "an expired lease reads as absent");
    assert_eq!(attend(&mut world, 187, chat, false), AttendAnswer::Attended);
    assert!(watched_copy(&mut world).attended);
    assert_eq!(attend(&mut world, 188, chat, true), AttendAnswer::Attended);
    assert!(!watched_copy(&mut world).attended, "leaving marks the copy");
    assert_eq!(attend(&mut world, 189, chat, false), AttendAnswer::Attended);
    assert!(watched_copy(&mut world).attended);
    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: COPY_WATCH }));
    world.drain_cut();
    world.crash_restart(chat);
    world.sign_in();
    assert!(!world.party_copy(PROJECT, chat).unwrap().attended);
    world.close();
}

pub(super) fn watch_offers(world: &mut World) {
    let record = client::watching(&c::Watching { watch: c::Watch::Offers });
    let input = jig_protocol_engine_clients::ToApplication::Watch {
        watcher: OFFERS,
        sign_in: world.signed_in.expect("the offers' person"),
        family: client::FORGE,
        version: client::CLIENT_VERSION,
        record,
        scope: ApplicationScope::Own,
        window: core::documents::Window { rows: 0, after: None },
    };
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        input,
        &Forges::with_capacity(0),
        None,
        &family::Deployment { welcome: false, owned: true, program_login: None, push: None },
        None,
        &c::CEILINGS,
    )
    .expect("offers watch translated");
    world.send(event);
}

#[track_caller]
pub(super) fn watched_offers(world: &mut World) -> c::Offers {
    use c::Record;
    let mut latest = None;
    // Phase changes can send a snapshot before the offer changes. Acknowledge
    // each delivery so a mark made while it was in flight can send a newer one.
    for _ in 0..BOUND {
        if let Some(index) = world.oracle_documents.iter().position(|(watcher, _)| *watcher == OFFERS) {
            let (_, document) = world.oracle_documents.remove(index);
            world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: OFFERS }));
            latest = Some(document);
            world.oracle_settle();
        } else if let Some(document) = latest {
            let bytes = family::document(document, &Forges::with_capacity(0), &c::CEILINGS).expect("offers document");
            let mut reader = skein_lib::Reader::new(&bytes);
            let offers = c::Offers::decode(&c::CEILINGS, &mut reader).expect("whole offers record");
            assert!(reader.is_empty());
            return offers;
        } else {
            world.tick();
        }
    }
    panic!("offers watch did not deliver and settle");
}

pub(super) fn numbers(offers: &c::Offers) -> Vec<(u64, u32)> {
    offers.rows.iter().map(|offer| (offer.chat, offer.number)).collect()
}

#[test]
fn an_own_offers_watch_joins_two_chats_and_drops_a_started_offer() {
    use super::super::super::work_documents::{edit, save};
    // Four chat refs, the adopted base, documents and the started handover coexist.
    use temper_engine_domain_world::forge_routes::{StoryLimits, box_limits};
    let mut world = World::configured_stock_limits_with(
        &goal_branch::stock_defaults(),
        &stock::box_model(),
        &box_limits(),
        StoryLimits { forge_branches: Some(8), ..StoryLimits::default() },
    );
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    let mut world = adopted(world);
    host_stock(&mut world);
    let (first, _, _) = started(start(&mut world, COPY_START, chat_request()), b"chat");
    let turn = first_turn(&mut world, first);
    watch_offers(&mut world);
    assert!(watched_offers(&mut world).rows.is_empty());
    deliver_exit(&mut world, &turn, LAND, b"First patch");
    assert_eq!(numbers(&watched_offers(&mut world)), [(first, 1)]);

    let (second, _, _) = started(start(&mut world, 182, chat_request()), b"chat");
    let turn = first_turn(&mut world, second);
    deliver_exit(&mut world, &turn, LAND, b"Other patch");
    assert_eq!(numbers(&watched_offers(&mut world)), [(first, 1), (second, 1)]);

    let turn = say(&mut world, first, 183);
    save(&mut world, &turn, None, b"draft.md", b"A checked draft\n", edit(b"draft.md", wire::DocumentEdit::Added));
    deliver_exit(&mut world, &turn, HAND, b"Hand over the draft");
    let offers = watched_offers(&mut world);
    assert_eq!(numbers(&offers), [(first, 1), (second, 1), (first, 2)]);
    assert!(!offers.cut);
    assert!(offers.rows.iter().all(|offer| !offer.attended));
    let handover = offers.rows.get(2).unwrap();
    assert_eq!(handover.way.as_deref(), Some(HAND));
    assert_eq!(handover.title.as_ref(), DELIVERY_TITLE);
    assert_eq!(
        handover.prompt.as_deref(),
        Some(b"Hand this over? It lands after CI, once up to date, after its review.".as_slice())
    );

    assert_eq!(attend(&mut world, 184, first, false), AttendAnswer::Attended);
    let offers = watched_offers(&mut world);
    assert_eq!(offers.rows.iter().map(|row| row.attended).collect::<Vec<_>>(), [true, false, true]);
    let call = forge_top::AcceptOffer { budget: forge_top::OpenBudget::Amount(3_000), ..accept_request(first, 2) };
    let answer = application(&mut world, 185, 185, Application::AcceptOffer(call));
    assert!(matches!(answer, ApplicationAnswer::Adopt(ApplicationOutcome::OfferStarted { .. })), "{answer:?}");
    assert_eq!(numbers(&watched_offers(&mut world)), [(first, 1), (second, 1)]);

    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: OFFERS }));
    sign_in_other(&mut world);
    watch_offers(&mut world);
    assert!(watched_offers(&mut world).rows.is_empty(), "only the requesting party sees offers");
    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: OFFERS }));
    world.close();
}
