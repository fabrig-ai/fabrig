//! Settings proposal admission on the client's wire (`client/domain/contract/requests.md`, 2).

use jig_client_protocol_wire::Record as _;
use jig_client_test_values as client_values;
mod client_settings;
mod client_settings_proposals;

use jig_core_kit::world::Setup;
use skein_world::domain::heap;

#[global_allocator]
static HEAP: heap::Counting = heap::Counting;

use jig_client_protocol_wire as w;
use jig_domain_core::{self as core, settings as s};
use jig_engine_clients_kit::{Peer, fixtures};
use skein_lib::Token;
use skein_lib::{List, Writer};

fn send_proposal(project: u32) -> (Peer, Token) {
    let mut peer = Peer::started(&fixtures::settings());
    let bearer = fixtures::signed_in(&mut peer);
    let setting = w::Setting::Template(w::SettingNumber { number: 2 });
    let mut items = List::with_capacity(1);
    items.push(w::SettingItem { setting, edit: w::SettingEdit::Removed }).expect("one item");
    let size = items
        .iter()
        .map(|item| {
            skein_lib::length::usize_of(item.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
        })
        .sum::<usize>();
    let mut bytes = Writer::new(4 + size);
    bytes.put(&u32::try_from(size).expect("item length").to_be_bytes()).expect("setting item length");
    for item in &items {
        item.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("item encoding");
    }
    let items = bytes.finish();
    let settings = w::ProposeSettings { against: 1, items };
    let action = w::ProposeAction::Settings(settings);
    let ask = w::Ask::Propose(w::Propose { project, action, reason: b"scope probe".as_slice().into() });
    let mut bytes = Writer::new(skein_lib::length::usize_of(
        ask.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    ask.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("ask encoding");
    let request =
        w::Keyed { key: [1; 16], owner: w::Owner::Jig, version: w::VERSION, request: bytes.finish(), value: None };
    let mut bytes = Writer::new(skein_lib::length::usize_of(
        request.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    request.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("request encoding");
    let exchange = peer.post(b"/jig/v1/request", bytes.finish(), Some(&bearer));
    (peer, exchange)
}

#[test]
fn deployment_settings_items_reach_the_core_whole() {
    let (mut peer, exchange) = send_proposal(0);
    let event = peer.take_party();
    let Some(core::engine::party::In::Act { act: _, carrying: Some(core::Carrying::Proposed(change)), .. }) = event
    else {
        panic!("settings event: {event:?}; answer {:?}", peer.answered(exchange))
    };
    assert_eq!(change.against, 1);
    assert_eq!(change.reason.as_ref(), b"scope probe");
    assert_eq!(change.items.as_ref(), &[s::Item { setting: s::Setting::Template(2), edit: s::Edit::Removed }]);
    assert!(peer.answered(exchange).is_none(), "a proposal waits for the core's durable reply");
}

#[test]
fn settings_proposals_are_scoped_to_the_deployment() {
    let (mut peer, exchange) = send_proposal(1);
    assert!(peer.take_party().is_none(), "project scope must not become deployment settings");
    assert_eq!(peer.answered(exchange), Some([].as_slice()));
}

fn grant_deployment_owner(world: &mut jig_core_kit::world::World) {
    use jig_domain_people as people;
    use jig_test_domain::test_support;
    world.send(test_support::drive(test_support::people_input(people::Event::Roles {
        project: people::DEPLOYMENT,
        holdings: Box::new([people::Holding { person: 1, role: people::Role::Owner }]),
    })));
}

#[test]
fn a_real_pending_review_survives_both_wire_translations() {
    use jig_core_kit::reads;
    use jig_core_kit::world::World;
    use jig_domain_people as people;
    use jig_test_domain as root;
    use skein_lib::{Reader, ReplyTo};
    let mut world = World::new(Setup { seed: 6002, ..Setup::default() });
    grant_deployment_owner(&mut world);
    let owner = world.sign_in.expect("owner sign-in");
    world.send(root::Event::Engine(core::engine::In::Party({
        let change = Box::new(s::Proposed {
            against: 1,
            items: Box::new([s::Item { setting: s::Setting::Template(2), edit: s::Edit::Removed }]),
            reason: b"review the removal".as_slice().into(),
        });
        core::engine::party::In::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(700)),
                    sign_in: owner,
                    key: [7; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::Propose {
                    proposed: jig_domain_contract::ops::Proposed::Settings { against: change.against, digest: [7; 32] },
                    reason: change.reason.clone(),
                    as_holder: false,
                },
            )),
            carrying: Some(core::Carrying::Proposed(change)),
            models: Box::new([]),
        }
    })));
    let Some(people::Reply::Outcome(people::Outcome::Proposed { proposal, .. })) = world.people_answers.last() else {
        panic!("settings proposal")
    };
    let proposal = *proposal;
    world.reads = Some(reads::Parties::new(world.store.applied));
    reads::ask(&mut world, 1, core::reads::Read::Proposal { proposer: people::Proposer::Party(1), proposal });
    let answer = reads::latest(&world).clone();
    let limits = fixtures::limits().wire;
    let mut peer = Peer::started(&fixtures::settings());
    let bearer = fixtures::signed_in(&mut peer);
    let proposal = w::ProposalKey { proposer: w::Proposer::Party(w::ProposerParty { value: 1 }), number: proposal };
    let read = w::Read::Proposal(w::ReadProposal { proposal });
    let mut bytes = Writer::new(skein_lib::length::usize_of(
        read.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    read.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("read bytes");
    let envelope = w::Owned { owner: w::Owner::Jig, version: w::VERSION, record: bytes.finish() };
    let mut bytes = Writer::new(skein_lib::length::usize_of(
        envelope.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    envelope.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("owned bytes");
    let exchange = peer.post(b"/jig/v1/read", bytes.finish(), Some(&bearer));
    let Some(core::engine::party::In::Read { reader: core::reads::Reader::Party { reply, .. }, .. }) =
        peer.take_party()
    else {
        panic!("core read")
    };
    peer.answer_read(reply, answer);
    let w::ReadAnswer::Value(value) =
        w::ReadAnswer::decode(&limits, &mut Reader::new(peer.answered(exchange).expect("read answer")))
            .expect("answer record")
    else {
        panic!("read value")
    };
    let link = jig_client_protocol_link::Limits::new(jig_client_kit::test::limits().client.domain, 8)
        .expect("receiving limits");
    let read = jig_client_protocol_link::translate::reads::value(value.record.as_ref(), &link)
        .expect("client decodes the real review");
    let jig_client_domain::contract::ReadValue::Proposal(doc) = read else { panic!("proposal view") };
    let jig_client_domain::contract::ProposalAction::Settings(action) = doc.action else { panic!("settings action") };
    assert_eq!(action.against, 1);
    assert_eq!(action.made, None);
    let review = action.review.expect("pending review");
    assert_eq!(review.newest, 1);
    let item = review.items.iter().next().expect("one review item");
    assert_eq!(item.edit, jig_client_domain::contract::RevisionItemEdit::Removed);
    assert_eq!(
        item.origin,
        jig_client_domain::contract::SettingOrigin::Default(jig_client_domain::contract::OriginRevision {
            revision: 1
        })
    );
    assert_eq!(item.would_be, jig_client_domain::contract::ReviewValue::None);
}
