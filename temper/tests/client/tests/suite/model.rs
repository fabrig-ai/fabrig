//! Shared setup over existing fixtures and the standard client harness.
use jig_client_kit::harness::{ClientId, Until, World};
use skein_fake_person::{Find, Step};
use skein_ui::Role;
use skein_world::domain::Verdict;
use temper_client_domain::Address;
use temper_client_world::{app::Temper, fixtures as f, front::Joint};

pub type Pages = World<Temper, Joint>;

pub fn see(role: Role, name: &[u8]) -> Step<Address> {
    Step::See { find: Find::exactly_named(role, name), within: f::WITHIN }
}
pub fn press(role: Role, name: &[u8]) -> Step<Address> {
    Step::Press { find: Find::exactly_named(role, name) }
}
pub fn follow(world: &mut Pages, client: ClientId, steps: Vec<Step<Address>>) {
    world.person(client, steps);
    let result = world.run(Until::Done);
    assert_eq!(result.verdict, Verdict::Passed, "{result:?}");
}
