//! A Forgejo admin's Reconcile with nothing adopted: the bot, its two tokens, `User` and the orgs.
use super::world::{FORGE, World, done, fail, forgejo_given, stopped};
use core::num::NonZeroU64;
use skein_fake_forge_domain as fake;
use skein_forge_setup::{
    given::Given,
    host::{Event, Plan, Repository},
    item::Item,
    plan::{Outcome, Stage, Why},
};
use skein_lib::{List, Secret};

/// What the given's word makes of a bot's full name.
const MARKER: &[u8] = b"kit:bot";

const ROOT: u64 = 1;
const ANN: u64 = 2;

/// An admin `root` (1) and a plain user `ann` (2); the bot `kit` is made by the run, and the orgs
/// `acme` and `beta` are given to `root`.
fn world() -> World {
    let mut given = forgejo_given(FORGE);
    given.orgs = Box::new([b"acme".as_slice().into(), b"beta".as_slice().into()]);
    given.org_owner = Some(b"root".as_slice().into());
    with(given)
}

fn with(given: Given) -> World {
    let mut world = World::forgejo_as(given, &[(b"root", true), (b"ann", false)]);
    world.set(Item::AdminToken, b"root-api");
    world
}

fn reconcile(world: &mut World) -> Event {
    world.play(Plan::Reconcile { forge: FORGE, adopted: Box::new([]) })
}

/// The bot's id: it exists, no administrator, with temper's marker.
fn bot(world: &World) -> u64 {
    let bot = world.domain.user_named(b"kit").expect("the bot exists");
    assert!(!bot.admin);
    assert_eq!(bot.email.as_ref(), b"kit@example.invalid");
    assert_eq!(bot.full_name.as_ref(), MARKER);
    bot.id
}

/// The names of the user's tokens.
fn names(world: &World, user: u64) -> Box<[Box<[u8]>]> {
    let mut names = List::uncapped();
    for (_, name) in &world.domain.tokens_of(user) {
        names.push(name.clone()).expect("room");
    }
    names.into_boxed()
}

/// Two token names, in order.
fn pair(first: &[u8], second: &[u8]) -> Box<[Box<[u8]>]> {
    Box::new([first.into(), second.into()])
}

fn kept(world: &World, item: Item) -> Box<[u8]> {
    world.get(item).expect("a kept item").into()
}

#[test]
fn a_fresh_forge_gets_its_bot_tokens_user_and_orgs() {
    let mut world = world();
    assert_eq!(done(reconcile(&mut world)), Outcome::Nothing);
    let id = bot(&world);
    assert_eq!(names(&world, id), pair(b"kit-api", b"kit-git"));
    for item in [Item::ApiToken, Item::GitToken] {
        assert_eq!(world.domain.token_user(&kept(&world, item)), Some(id), "{item:?} is the bot's");
    }
    assert_eq!(world.get(Item::User), Some(id.to_le_bytes().as_slice()));
    for name in [b"acme".as_slice(), b"beta"] {
        assert_eq!(world.domain.org(name).expect("an org").owner, ROOT);
    }
    assert_eq!(names(&world, ROOT).len(), 2, "the admin's own tokens stay");
}

#[test]
fn a_second_run_changes_nothing() {
    let mut world = world();
    assert_eq!(done(reconcile(&mut world)), Outcome::Nothing);
    let id = bot(&world);
    let tokens = world.domain.tokens_of(id);
    let (api, git) = (kept(&world, Item::ApiToken), kept(&world, Item::GitToken));
    let writes = world.writes().len();
    assert_eq!(done(reconcile(&mut world)), Outcome::Nothing);
    assert_eq!(bot(&world), id);
    assert_eq!(world.domain.tokens_of(id), tokens, "both tokens still answer and are kept");
    assert_eq!((kept(&world, Item::ApiToken), kept(&world, Item::GitToken)), (api, git));
    assert_eq!(world.writes().len(), writes, "nothing is written again");
    assert_eq!(world.domain.org(b"acme").expect("an org").id, 1);
    assert_eq!(world.domain.org(b"beta").expect("an org").id, 2, "no org is made twice");
}

#[test]
fn a_revoked_token_is_remade_and_the_other_kept() {
    let mut world = world();
    assert_eq!(done(reconcile(&mut world)), Outcome::Nothing);
    let id = bot(&world);
    let before = world.domain.tokens_of(id);
    let (api, git) = (kept(&world, Item::ApiToken), kept(&world, Item::GitToken));
    fake::users::revoke(&mut world.domain, &api).expect("revoked");
    assert_eq!(done(reconcile(&mut world)), Outcome::Nothing);
    let after = world.domain.tokens_of(id);
    assert_eq!(names(&world, id), pair(b"kit-git", b"kit-api"));
    assert_eq!(after[0], before[1], "the git token is kept");
    assert_ne!(kept(&world, Item::ApiToken), api);
    assert_eq!(world.domain.token_user(&kept(&world, Item::ApiToken)), Some(id));
    assert_eq!(kept(&world, Item::GitToken), git);
}

#[test]
fn a_token_that_no_longer_answers_is_deleted_by_name_and_remade() {
    let mut world = world();
    assert_eq!(done(reconcile(&mut world)), Outcome::Nothing);
    let id = bot(&world);
    let (old, api) = (kept(&world, Item::GitToken), kept(&world, Item::ApiToken));
    world.set(Item::GitToken, b"forgotten");
    assert_eq!(done(reconcile(&mut world)), Outcome::Nothing);
    assert_eq!(world.domain.token_user(&old), None, "the old token of the name is gone");
    assert_eq!(names(&world, id), pair(b"kit-api", b"kit-git"), "one of each name");
    assert_eq!(world.domain.token_user(&kept(&world, Item::GitToken)), Some(id));
    assert_eq!(kept(&world, Item::ApiToken), api, "the other token is kept");
}

#[test]
fn a_token_of_another_user_is_remade() {
    let mut world = world();
    assert_eq!(done(reconcile(&mut world)), Outcome::Nothing);
    let id = bot(&world);
    world.set(Item::ApiToken, b"ann-api");
    assert_eq!(done(reconcile(&mut world)), Outcome::Nothing);
    assert_eq!(world.domain.token_user(&kept(&world, Item::ApiToken)), Some(id));
    assert_eq!(names(&world, id).len(), 2);
    assert_eq!(names(&world, ANN).len(), 2, "ann's tokens are not touched");
}

#[test]
fn a_token_that_is_no_admins_stops_not_admin_and_an_unknown_one_is_refused() {
    let mut world = world();
    world.set(Item::AdminToken, b"ann-api");
    assert_eq!(stopped(reconcile(&mut world)), fail(Stage::Admin, b"kit-admin", Why::NotAdmin));
    world.set(Item::AdminToken, b"unknown");
    assert_eq!(stopped(reconcile(&mut world)), fail(Stage::Admin, b"kit-admin", Why::Refused(401)));
    world.forget(Item::AdminToken);
    assert_eq!(stopped(reconcile(&mut world)), fail(Stage::Admin, b"kit-admin", Why::Missing));
    assert_eq!(world.domain.user_named(b"kit"), None, "nothing was made");
    assert_eq!(world.writes().len(), 0);
}

#[test]
fn an_existing_bot_login_must_be_marked_and_no_admin() {
    let mut world = world();
    fake::users::user_full(&mut world.domain, b"kit", true, b"", MARKER).expect("an admin of the login");
    assert_eq!(stopped(reconcile(&mut world)), fail(Stage::Bot, b"kit", Why::BotIsAdmin));
    let mut world = self::world();
    fake::users::user_full(&mut world.domain, b"kit", false, b"", b"Kit the person").expect("a user");
    assert_eq!(stopped(reconcile(&mut world)), fail(Stage::Bot, b"kit", Why::Unmarked));
    assert_eq!(world.writes().len(), 0);
}

#[test]
fn an_existing_marked_bot_is_kept_and_given_its_tokens() {
    let mut world = world();
    let id = fake::users::user_full(&mut world.domain, b"kit", false, b"kit@example.invalid", MARKER).expect("a bot");
    assert_eq!(done(reconcile(&mut world)), Outcome::Nothing);
    assert_eq!(bot(&world), id);
    assert_eq!(names(&world, id), pair(b"kit-api", b"kit-git"));
}

#[test]
fn a_given_person_is_named_by_their_id_or_none() {
    let mut given = forgejo_given(FORGE);
    given.person = Some(b"ann".as_slice().into());
    let mut world = with(given.clone());
    assert_eq!(done(reconcile(&mut world)), Outcome::Person { id: NonZeroU64::new(ANN) });
    given.person = Some(b"nobody".as_slice().into());
    let mut world = with(given);
    assert_eq!(done(reconcile(&mut world)), Outcome::Person { id: None });
    assert!(world.domain.user_named(b"kit").is_some(), "the rest was done first");
}

#[test]
fn a_check_with_the_written_tokens_names_the_bot() {
    let mut world = world();
    assert_eq!(done(reconcile(&mut world)), Outcome::Nothing);
    let id = bot(&world);
    let outcome = done(world.play(Plan::Check { forge: FORGE }));
    assert_eq!(outcome, Outcome::Identity { id, login: b"kit".as_slice().into() });
}

#[test]
fn a_forgejo_forge_plays_no_other_plan_yet() {
    let mut world = world();
    let admin = fail(Stage::Admin, b"kit-admin", Why::Unexpected);
    let plans = [
        Plan::Reconcile { forge: FORGE, adopted: Box::new([1]) },
        Plan::TakeOver { forge: FORGE, admin_token: Secret::new(b"root-api".as_slice().into()) },
        Plan::Adopt { forge: FORGE, repository: Repository::Id(NonZeroU64::MIN) },
        Plan::Create {
            forge: FORGE,
            org: b"acme".as_slice().into(),
            repository: b"app".as_slice().into(),
            files: Box::new([]),
        },
        Plan::Copy {
            forge: FORGE,
            org: b"acme".as_slice().into(),
            repository: b"app".as_slice().into(),
            from: b"x/y".as_slice().into(),
            files: Box::new([]),
        },
    ];
    for plan in plans {
        assert_eq!(stopped(world.play(plan)), admin);
    }
    assert_eq!(world.domain.user_named(b"kit"), None, "nothing was made");
}

#[test]
fn every_request_checks_its_caller_as_forgejo_does() {
    use skein_forge::forgejo::request::{Page, Request};
    use skein_forge_setup::call::Auth;
    use skein_forge_setup::plan::Reply;
    let mut world = world();
    let mut rng = skein_lib::Rng::new(1);
    let mut ask = |request: Request, token: &[u8]| {
        let auth = Auth::Token(Secret::new(token.into()));
        crate::replies::forgejo(&mut world.domain, &mut rng, &request, &auth)
    };
    let login: Box<[u8]> = b"ann".as_slice().into();
    let page = Page { page: None, limit: None };
    let admin_only = [
        Request::CreateUser {
            login: b"x".as_slice().into(),
            email: b"x@y".as_slice().into(),
            full_name: Box::default(),
            password: Secret::new(b"pw".as_slice().into()),
            must_change_password: false,
        },
        Request::Tokens { login: login.clone(), page },
        Request::CreateToken { login: login.clone(), name: b"n".as_slice().into(), scopes: Box::new([]) },
        Request::DeleteToken { login: login.clone(), id: 1 },
        Request::CreateOrg { person: login.clone(), name: b"o".as_slice().into() },
    ];
    for request in admin_only {
        assert_eq!(ask(request.clone(), b"ann-api"), Reply::Status(403), "{request:?}");
        assert_eq!(ask(request.clone(), b"unknown"), Reply::Status(401), "{request:?}");
        assert_ne!(ask(request, b"root-api"), Reply::Status(403));
    }
    for request in [
        Request::User,
        Request::UserOf { login },
        Request::ApiSettings,
        Request::Org { name: b"nothing".as_slice().into() },
    ] {
        assert_eq!(ask(request.clone(), b"unknown"), Reply::Status(401), "{request:?}");
        assert_ne!(ask(request.clone(), b"ann-api"), Reply::Status(401), "{request:?}");
        assert_ne!(ask(request, b"ann-api"), Reply::Status(403));
    }
    let nobody = Auth::Bearer(Secret::new(b"root-api".as_slice().into()));
    assert_eq!(crate::replies::forgejo(&mut world.domain, &mut rng, &Request::User, &nobody), Reply::Status(401));
}
