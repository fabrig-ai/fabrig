//! Manifest, Convert and Install: the states, the code and the link.
use super::world::{FORGE, World, done, fail, forge, given, stopped};
use crate::FakeHost;
use skein_forge::github::document::{Account, AppOwner};
use skein_forge_setup::{
    github::manifest::Target,
    host::{Need, Plan},
    item::Item,
    plan::{Outcome, Stage, Why},
};
use skein_lib::{Secret, bytes};

fn manifest(world: &mut World) -> Box<[u8]> {
    let Outcome::Manifest { state, .. } = done(world.play(Plan::Manifest { forge: FORGE, target: Target::Personal }))
    else {
        panic!("a manifest");
    };
    state
}
fn convert(world: &mut World, code: &Secret, state: &[u8]) -> skein_forge_setup::host::Event {
    world.play(Plan::Convert { forge: FORGE, code: code.clone(), state: state.into() })
}

#[test]
fn convert_writes_the_identity_in_order_then_the_user() {
    let mut world = World::new();
    let (app, code) = world.app(b"kit-app");
    assert_eq!(app, 1);
    let state = manifest(&mut world);
    let end = convert(&mut world, &code, &state);
    let owner = AppOwner { id: 1, login: b"ai".as_slice().into(), kind: Account::Organization };
    assert_eq!(done(end), Outcome::Made { owner: Some(owner) });
    assert_eq!(
        world.writes().as_ref(),
        [Item::AppMade, Item::AppId, Item::AppSlug, Item::AppKey, Item::User].as_slice()
    );
    assert_eq!(world.get(Item::AppMade), Some(1_u64.to_le_bytes().as_slice()));
    assert_eq!(world.get(Item::AppId), Some(1_u64.to_le_bytes().as_slice()));
    assert_eq!(world.get(Item::AppSlug), Some(b"kit-app".as_slice()));
    assert_eq!(world.get(Item::AppKey), Some(FakeHost::key(1).expose()));
    assert_eq!(world.get(Item::User), Some(60_u64.to_le_bytes().as_slice()));
    assert_eq!(world.hook(1).as_deref(), Some(b"https://kit-app.invalid/".as_slice()));
}

#[test]
fn a_reused_code_is_refused() {
    let mut world = World::new();
    let (_, code) = world.app(b"kit-app");
    let state = manifest(&mut world);
    done(convert(&mut world, &code, &state));
    let state = manifest(&mut world);
    let failure = stopped(convert(&mut world, &code, &state));
    assert_eq!(failure, fail(Stage::App, b"convert", Why::Refused(404)));
}

#[test]
fn an_unknown_code_and_an_expired_code_are_refused() {
    let mut world = World::new();
    let (_, code) = world.app(b"kit-app");
    let state = manifest(&mut world);
    let other = Secret::new(b"0123456789abcdef".as_slice().into());
    assert_eq!(stopped(convert(&mut world, &other, &state)), fail(Stage::App, b"convert", Why::Refused(404)));
    // The code lived from 0 to 600 s; a state drawn at 500 s outlives it.
    world.at(500);
    let state = manifest(&mut world);
    world.at(700);
    assert_eq!(stopped(convert(&mut world, &code, &state)), fail(Stage::App, b"convert", Why::Refused(404)));
}

#[test]
fn a_bad_state_stops_as_unknown_whatever_is_wrong_with_it() {
    let mut world = World::new();
    world.request(skein_forge_setup::host::Request::Add(forge(given(5))));
    let (_, code) = world.app(b"kit-app");
    let unknown = [b'0'; 32];
    let unknown = stopped(convert(&mut world, &code, &unknown));
    assert_eq!(unknown, fail(Stage::State, b"convert", Why::Unknown));

    // Used: taken by the first conversion.
    let state = manifest(&mut world);
    done(convert(&mut world, &code, &state));
    assert_eq!(stopped(convert(&mut world, &code, &state)), fail(Stage::State, b"convert", Why::Unknown));

    // Expired at its life's end, not before.
    let state = manifest(&mut world);
    world.at(599);
    let live = manifest(&mut world);
    world.at(600);
    assert_eq!(stopped(convert(&mut world, &code, &state)), fail(Stage::State, b"convert", Why::Unknown));
    // The other forge's, and another plan's: the install's state does not convert, and the
    // manifest's does not accept.
    let mut other = fail(Stage::State, b"convert", Why::Unknown);
    other.forge = 5;
    let wrong = stopped(world.play(Plan::Convert { forge: 5, code: code.clone(), state: live.clone() }));
    assert_eq!(wrong, other);
    let Outcome::Install { state: accept, .. } = done(world.play(Plan::Install { forge: FORGE })) else {
        panic!("an install link");
    };
    assert_eq!(stopped(convert(&mut world, &code, &accept)), fail(Stage::State, b"convert", Why::Unknown));
    let plan = Plan::Accept { forge: FORGE, installation: 1.try_into().expect("nonzero"), state: Some(live) };
    assert_eq!(stopped(world.play(plan)), fail(Stage::State, b"accept", Why::Unknown));
}

#[test]
fn only_as_many_states_live_as_the_limits_allow() {
    let mut world = World::new();
    let first = manifest(&mut world);
    manifest(&mut world);
    manifest(&mut world);
    // Two states fit; the oldest went.
    let (_, code) = world.app(b"kit-app");
    assert_eq!(stopped(convert(&mut world, &code, &first)), fail(Stage::State, b"convert", Why::Unknown));
}

#[test]
fn install_reads_the_slug_and_links_to_the_installation_page() {
    let mut world = World::new();
    world.set(Item::AppSlug, b"kit-app");
    let Outcome::Install { state, url } = done(world.play(Plan::Install { forge: FORGE })) else {
        panic!("an install link");
    };
    assert_eq!(world.needs.as_slice(), [Need::Read(Item::AppSlug)]);
    let expected = bytes::concat(&[b"https://github.test/apps/kit-app/installations/new?state=", &state]);
    assert_eq!(url, expected);
    assert_eq!(state.len(), 32);
    // Without a slug the install stops, and its state is not left behind.
    world.forget(Item::AppSlug);
    let failure = stopped(world.play(Plan::Install { forge: FORGE }));
    assert_eq!(failure, fail(Stage::App, b"slug", Why::Missing));
}
