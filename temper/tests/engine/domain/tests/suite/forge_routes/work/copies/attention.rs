//! A person's standing offers watch, and a second person signed in beside the owner.
use super::*;
use temper_client_protocol_wire::{self as client, v1 as c};
use temper_engine_service_vocabulary::{family, forges::Forges};

const OFFERS: Token = Token::new(0x713);
const OUTSIDE_SIGN_IN: Token = Token::new(0x714);
const OUTSIDE_PERSON: u64 = 48;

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
