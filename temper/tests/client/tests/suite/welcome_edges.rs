//! Welcome scenarios that wait on world features the Joint lacks; each names what it needs. The rest are carried by
//! the view's and the domain's own tests.
use jig_client_kit::harness::{ClientId, Until, World};
use skein_fake_person::{Find, Step as PersonStep};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_domain::ChatsFilter;
use temper_client_domain::{Address, Place, Step, address};
use temper_client_world::{app::Temper, fixtures as f, front::Joint};

type Pages = World<Temper, Joint>;

fn welcome(step: Step) -> Address {
    Address::Welcome { step }
}

fn see(role: Role, name: &[u8]) -> PersonStep<Address> {
    PersonStep::See { find: Find::exactly_named(role, name), within: f::WITHIN }
}

fn gone(role: Role, name: &[u8]) -> PersonStep<Address> {
    PersonStep::Gone { find: Find::exactly_named(role, name), within: f::WITHIN }
}

fn follow(world: &mut Pages, client: ClientId, steps: Vec<PersonStep<Address>>) {
    world.person(client, steps);
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, Verdict::Passed, "{outcome:?}");
}

// Welcome deliberately has no link-state node (client/pages/README.md).
// Establish the world's visible Online expectation at Chats before navigating.
fn open_from_chats(world: &mut Pages, step: Step) -> ClientId {
    let client = world.client(f::PARTY, Address::Chats { filter: ChatsFilter::All });
    follow(world, client, vec![see(Role::Heading { level: 1 }, b"Talk to an agent.")]);
    follow(world, client, vec![PersonStep::Go { address: welcome(step) }]);
    client
}

#[test]
#[ignore = "needs: non-deployment-owner identity with a usable accounts document; Joint binds only its configured owner identity"]
fn non_deployment_owner_with_account_ignores_forge_requirement() {
    let mut world = f::world(f::SEED);
    let client = open_from_chats(&mut world, Step::Welcome);
    follow(&mut world, client, vec![see(Role::Heading { level: 1 }, b"Talk to an agent.")]);
}

#[test]
#[ignore = "needs: per-subject delivery hold/release for playground, accounts, forges and me; run all 24 arrival orders"]
fn landing_waits_for_every_fact_in_each_order() {
    let mut world = f::accounts_world(f::SEED);
    let client = world.client(f::PARTY, welcome(Step::Welcome));
    // Hold three subjects, deliver the fourth, and assert only the heading;
    // release each prefix, then expect the cards or a replacement to Chats.
    follow(
        &mut world,
        client,
        vec![see(Role::Heading { level: 1 }, b"Welcome to temper"), gone(Role::Button, b"Set up temper")],
    );
}

#[test]
#[ignore = "needs: per-subject refused/failed/ended/not-served replies for playground, accounts, forges and me"]
fn terminal_missing_facts_stop_waiting_without_inventing_setup() {
    let mut world = f::accounts_world(f::SEED);
    let client = world.client(f::PARTY, welcome(Step::Welcome));
    follow(&mut world, client, vec![see(Role::Button, b"Set up temper"), gone(Role::Region, b"Playground")]);
}

#[test]
#[ignore = "needs: browser raw-address and history observer; the world starts and moves using typed Address only"]
fn noncanonical_address_is_replaced_without_a_history_entry() {
    assert_eq!(address::parse(b"/welcome?at=done"), Place::Address(welcome(Step::Welcome)));
    // Open the raw URL, then observe replace('/welcome') and Back.
}
