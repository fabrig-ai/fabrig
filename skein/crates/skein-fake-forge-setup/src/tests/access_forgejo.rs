//! The access walk on a Forgejo admin's plans: `Reconcile` with adopted repositories and `Adopt`
//! give the bot write on each repository and one hook to the listener.
use super::world::{FORGE, World, done, fail, forgejo_given, stopped};
use core::num::NonZeroU64;
use skein_fake_forge_domain::{self as fake, api::Permission, users::RepoHook};
use skein_forge::forgejo::{
    delivery::SUBSCRIBED,
    request::{Grant, HookSpec, Page, Repo, Request},
};
use skein_forge_setup::{
    call::Auth,
    host::{Event, Plan, Repository},
    item::Item,
    plan::{Outcome, Reply, Stage, Why},
    reconcile::hook_url,
};
use skein_lib::{Rng, Secret, sha256};

const ROOT: u64 = 1;
const ANN: u64 = 2;
const BOB: u64 = 3;

/// The repositories: `ann/app` (10), `bob/lib` (11) and `root/tool` (12), each owned by its user.
const APP: u64 = 10;
const LIB: u64 = 11;
const TOOL: u64 = 12;

fn address() -> core::net::SocketAddr {
    ([127, 0, 0, 1], 8080).into()
}

fn listener() -> Box<[u8]> {
    hook_url(address(), FORGE).expect("a loopback address")
}

/// An admin `root`, plain users `ann` and `bob`, the three repositories and a listener; the bot
/// `kit` is made by the run.
fn world(listening: bool) -> World {
    let mut given = forgejo_given(FORGE);
    if listening {
        given.listener = Some(address());
    }
    let mut world = World::forgejo_as(given, &[(b"root", true), (b"ann", false), (b"bob", false)]);
    world.set(Item::AdminToken, b"root-api");
    let made: [(u32, u64, &[u8], &[u8]); 3] =
        [(10, ANN, b"ann/app", b"app"), (11, BOB, b"bob/lib", b"lib"), (12, ROOT, b"root/tool", b"tool")];
    for (id, owner, full, name) in made {
        fake::create_repository(&mut world.domain, &world.config, id, full, name, owner).expect("a repository");
    }
    world
}

fn reconcile(world: &mut World, adopted: &[u64]) -> Event {
    world.play(Plan::Reconcile { forge: FORGE, adopted: adopted.into() })
}

/// The plan Adopt, which needs the bot a Reconcile makes: it runs one first if there is none.
fn adopt(world: &mut World, repository: Repository) -> Event {
    if world.domain.user_named(b"kit").is_none() {
        assert_eq!(done(reconcile(world, &[])), Outcome::Nothing);
    }
    world.play(Plan::Adopt { forge: FORGE, repository })
}

fn path(owner: &[u8], name: &[u8], expected: Option<u64>) -> Repository {
    let expected = match expected {
        Some(id) => NonZeroU64::new(id),
        None => None,
    };
    Repository::Path { owner: owner.into(), name: name.into(), expected }
}

fn bot(world: &World) -> u64 {
    world.domain.user_named(b"kit").expect("the bot exists").id
}

/// What the bot holds on the repository.
fn held(world: &World, full: &[u8]) -> Permission {
    world.domain.permission(full, bot(world)).expect("a repository")
}

fn hooks(world: &World, id: u64) -> Box<[RepoHook]> {
    world.domain.repository_hooks(u32::try_from(id).expect("a small id"))
}

fn secret(world: &World) -> [u8; 32] {
    sha256::digest(world.get(Item::WebhookSecret).expect("a kept secret"))
}

/// Whether the reply is a document.
fn document(reply: &Reply) -> bool {
    match reply {
        Reply::Document(_) => true,
        Reply::Rows(_)
        | Reply::Empty
        | Reply::Status(_)
        | Reply::Down
        | Reply::GitHubDocument(_)
        | Reply::GitHubRows(_)
        | Reply::GitHubWelcome(_)
        | Reply::Unsigned => false,
    }
}

fn events() -> Box<[Box<[u8]>]> {
    let mut events = skein_lib::List::uncapped();
    for event in SUBSCRIBED {
        events.push(Box::from(event)).expect("room");
    }
    events.into_boxed()
}

/// Whether the repository has exactly the one hook the walk makes.
fn one_hook(world: &World, id: u64) {
    let found = hooks(world, id);
    assert_eq!(found.len(), 1, "one hook on {id}");
    assert_eq!(found[0].url, listener());
    assert_eq!(found[0].events, events());
    assert!(found[0].active);
    assert_eq!(found[0].secret, secret(world));
}

#[test]
fn adopting_two_repositories_gives_the_bot_write_on_both_and_nothing_elsewhere() {
    let mut world = world(true);
    assert_eq!(done(reconcile(&mut world, &[APP, LIB])), Outcome::Nothing);
    assert_eq!(held(&world, b"ann/app"), Permission::Write);
    assert_eq!(held(&world, b"bob/lib"), Permission::Write);
    assert_eq!(held(&world, b"root/tool"), Permission::None);
    one_hook(&world, APP);
    one_hook(&world, LIB);
    assert_eq!(hooks(&world, TOOL).len(), 0);
    assert_eq!(world.domain.permission(b"ann/app", ANN), Ok(Permission::Admin), "the owner keeps its own");
}

#[test]
fn without_a_listener_the_bot_is_granted_and_no_hook_is_made() {
    let mut world = world(false);
    assert_eq!(done(reconcile(&mut world, &[APP])), Outcome::Nothing);
    assert_eq!(held(&world, b"ann/app"), Permission::Write);
    assert_eq!(hooks(&world, APP).len(), 0);
    assert_eq!(world.get(Item::WebhookSecret), None, "no secret is asked for");
}

#[test]
fn a_second_run_keeps_the_grants_and_the_one_hook() {
    let mut world = world(true);
    assert_eq!(done(reconcile(&mut world, &[APP, LIB])), Outcome::Nothing);
    let secret: Box<[u8]> = world.get(Item::WebhookSecret).expect("a kept secret").into();
    assert_eq!(done(reconcile(&mut world, &[APP, LIB])), Outcome::Nothing);
    assert_eq!(held(&world, b"ann/app"), Permission::Write);
    assert_eq!(held(&world, b"bob/lib"), Permission::Write);
    assert_eq!(held(&world, b"root/tool"), Permission::None);
    one_hook(&world, APP);
    one_hook(&world, LIB);
    assert_eq!(world.get(Item::WebhookSecret), Some(&*secret), "the secret is kept");
}

#[test]
fn a_stale_hook_to_our_url_is_remade_and_other_hooks_are_kept() {
    let mut world = world(true);
    let id = u32::try_from(APP).expect("a small id");
    let others = [b"https://elsewhere.invalid/hook".as_slice(), b"http://127.0.0.1:9090/other"];
    for url in others {
        fake::users::repository_hook(&mut world.domain, id, url, b"theirs", &[], true).expect("a hook");
    }
    let stale = fake::users::repository_hook(
        &mut world.domain,
        id,
        &listener(),
        b"old",
        &[Box::from(b"push".as_slice())],
        false,
    )
    .expect("a hook");
    assert_eq!(done(reconcile(&mut world, &[APP])), Outcome::Nothing);
    let found = hooks(&world, APP);
    assert_eq!(found.len(), 3);
    let mut ours = 0_u32;
    for hook in &*found {
        if hook.url == listener() {
            ours += 1;
            assert_ne!(hook.id, stale, "the stale one is gone");
            assert_eq!((hook.events.clone(), hook.active, hook.secret), (events(), true, secret(&world)));
        } else {
            assert!(others.contains(&hook.url.as_ref()), "{:?} is kept", hook.url);
            assert_eq!(hook.secret, sha256::digest(b"theirs"));
        }
    }
    assert_eq!(ours, 1_u32, "ours is made once");
}

#[test]
fn a_bot_with_less_than_write_is_granted_write_and_one_with_more_is_left() {
    let mut world = world(true);
    assert_eq!(done(reconcile(&mut world, &[])), Outcome::Nothing);
    let bot = bot(&world);
    fake::grant(&mut world.domain, b"ann/app", bot, Permission::Read);
    fake::grant(&mut world.domain, b"bob/lib", bot, Permission::Admin);
    assert_eq!(done(reconcile(&mut world, &[APP, LIB])), Outcome::Nothing);
    assert_eq!(held(&world, b"ann/app"), Permission::Write);
    assert_eq!(held(&world, b"bob/lib"), Permission::Admin);
}

#[test]
fn a_reconcile_goes_past_an_adopted_id_that_is_gone() {
    let mut world = world(true);
    assert_eq!(done(reconcile(&mut world, &[APP, 99, LIB])), Outcome::Nothing);
    assert_eq!(held(&world, b"ann/app"), Permission::Write);
    assert_eq!(held(&world, b"bob/lib"), Permission::Write);
    one_hook(&world, LIB);
}

#[test]
fn an_adopt_by_id_grants_the_bot_and_a_missing_id_stops_at_the_repository() {
    let mut world = world(true);
    let id = NonZeroU64::new(LIB).expect("nonzero");
    assert_eq!(done(adopt(&mut world, Repository::Id(id))), Outcome::Nothing);
    assert_eq!(held(&world, b"bob/lib"), Permission::Write);
    assert_eq!(held(&world, b"ann/app"), Permission::None);
    one_hook(&world, LIB);
    let missing = Repository::Id(NonZeroU64::new(99).expect("nonzero"));
    assert_eq!(stopped(adopt(&mut world, missing)), fail(Stage::Repository, b"99", Why::Missing));
}

#[test]
fn an_adopt_before_the_bot_exists_stops_at_the_repository_refused() {
    let mut world = world(true);
    let plan = Plan::Adopt { forge: FORGE, repository: path(b"ann", b"app", None) };
    assert_eq!(stopped(world.play(plan)), fail(Stage::Repository, b"ann/app", Why::Refused(404)));
    assert_eq!(hooks(&world, APP).len(), 0);
}

#[test]
fn an_adopt_by_path_grants_the_bot_and_a_wrong_id_or_path_is_missing() {
    let mut world = world(true);
    assert_eq!(done(adopt(&mut world, path(b"ann", b"app", Some(APP)))), Outcome::Nothing);
    assert_eq!(held(&world, b"ann/app"), Permission::Write);
    one_hook(&world, APP);
    assert_eq!(done(adopt(&mut world, path(b"bob", b"lib", None))), Outcome::Nothing);
    assert_eq!(held(&world, b"bob/lib"), Permission::Write);
    let wrong = path(b"root", b"tool", Some(APP));
    assert_eq!(stopped(adopt(&mut world, wrong)), fail(Stage::Repository, b"root/tool", Why::Missing));
    assert_eq!(held(&world, b"root/tool"), Permission::None);
    assert_eq!(hooks(&world, TOOL).len(), 0);
    let unknown = path(b"nobody", b"none", None);
    assert_eq!(stopped(adopt(&mut world, unknown)), fail(Stage::Repository, b"nobody/none", Why::Missing));
}

#[test]
fn a_plain_users_token_is_no_admin_for_either_plan() {
    let mut world = world(true);
    world.set(Item::AdminToken, b"ann-api");
    let admin = fail(Stage::Admin, b"kit-admin", Why::NotAdmin);
    assert_eq!(stopped(reconcile(&mut world, &[APP])), admin);
    assert_eq!(stopped(world.play(Plan::Adopt { forge: FORGE, repository: path(b"ann", b"app", None) })), admin);
    world.set(Item::AdminToken, b"unknown");
    let refused = fail(Stage::Admin, b"kit-admin", Why::Refused(401));
    assert_eq!(stopped(reconcile(&mut world, &[APP])), refused);
    assert_eq!(stopped(world.play(Plan::Adopt { forge: FORGE, repository: path(b"ann", b"app", None) })), refused);
    assert_eq!(world.domain.user_named(b"kit"), None, "nothing was made");
    assert_eq!(hooks(&world, APP).len(), 0);
}

#[test]
fn a_plain_user_sees_what_it_can_read_and_administers_what_it_owns_or_is_given() {
    let mut world = world(true);
    fake::grant(&mut world.domain, b"bob/lib", ANN, Permission::Read);
    let mut rng = Rng::new(1);
    let env = world.env.with(world.config.clone());
    let mut ask = |request: Request, token: &[u8]| {
        let auth = Auth::Token(Secret::new(token.into()));
        crate::replies::forgejo(&mut world.domain, &env, &mut rng, &request, &auth)
    };
    let at = |owner: &[u8], name: &[u8]| Repo { owner: owner.into(), name: name.into() };
    let hook = HookSpec {
        url: b"http://x/".as_slice().into(),
        secret: Secret::new(b"s".as_slice().into()),
        events: Box::new([]),
        active: true,
    };
    let page = Page { page: None, limit: None };
    let by = |id: u64| Request::RepositoryById { id };
    let seen = document;
    // Ann reads her own and bob's, not root's; the administrator reads all; a stranger nothing.
    for (token, app, lib, tool) in
        [(b"ann-api".as_slice(), true, true, false), (b"bob-api", false, true, false), (b"root-api", true, true, true)]
    {
        assert_eq!(seen(&ask(Request::Repository { at: at(b"ann", b"app") }, token)), app, "{token:?}");
        assert_eq!(seen(&ask(by(LIB), token)), lib, "{token:?}");
        assert_eq!(seen(&ask(Request::Repository { at: at(b"root", b"tool") }, token)), tool, "{token:?}");
        assert_eq!(seen(&ask(by(TOOL), token)), tool, "{token:?}");
    }
    assert_eq!(ask(by(99), b"root-api"), Reply::Status(404));
    assert_eq!(ask(by(u64::MAX), b"root-api"), Reply::Status(404));
    assert_eq!(ask(Request::Repository { at: at(b"ann", b"none") }, b"root-api"), Reply::Status(404));
    assert_eq!(ask(by(APP), b"unknown"), Reply::Status(401));
    // Ann reads bob's repository without administering it: 403 for what the admin's token does.
    let grant =
        Request::AddCollaborator { at: at(b"bob", b"lib"), login: b"kit".as_slice().into(), permission: Grant::Write };
    let write_only = [
        grant.clone(),
        Request::RepoHooks { at: at(b"bob", b"lib"), page },
        Request::CreateRepoHook { at: at(b"bob", b"lib"), hook: hook.clone() },
        Request::DeleteRepoHook { at: at(b"bob", b"lib"), id: 1 },
    ];
    for request in write_only {
        assert_eq!(ask(request.clone(), b"ann-api"), Reply::Status(403), "{request:?}");
        assert_eq!(ask(request.clone(), b"unknown"), Reply::Status(401), "{request:?}");
    }
    // Where it reads nothing, the repository is not there for it.
    let hidden = Request::RepoHooks { at: at(b"root", b"tool"), page };
    assert_eq!(ask(hidden, b"ann-api"), Reply::Status(404));
    // On its own repository, the owner's token is a repository admin, with no grant for the unknown.
    let own = Request::CreateRepoHook { at: at(b"ann", b"app"), hook };
    assert!(document(&ask(own, b"ann-api")));
    let unknown =
        Request::AddCollaborator { at: at(b"ann", b"app"), login: b"ghost".as_slice().into(), permission: Grant::Read };
    assert_eq!(ask(unknown, b"ann-api"), Reply::Status(404));
    assert_eq!(ask(grant, b"root-api"), Reply::Status(404), "the bot does not exist yet");
}

#[test]
fn hooks_are_listed_as_paged() {
    let mut world = world(false);
    let id = u32::try_from(APP).expect("a small id");
    for count in 0..5 {
        let url = skein_lib::bytes::concat(&[b"http://h/", &[b'0'.saturating_add(count)]]);
        fake::users::repository_hook(&mut world.domain, id, &url, b"s", &[], true).expect("a hook");
    }
    let mut rng = Rng::new(1);
    let env = world.env.with(world.config.clone());
    let auth = Auth::Token(Secret::new(b"root-api".as_slice().into()));
    let mut list = |page: u32, limit: u32| {
        let at = Repo { owner: b"ann".as_slice().into(), name: b"app".as_slice().into() };
        let request = Request::RepoHooks { at, page: Page { page: Some(page), limit: Some(limit) } };
        let reply = crate::replies::forgejo(&mut world.domain, &env, &mut rng, &request, &auth);
        let Reply::Rows(rows) = reply else { panic!("expected rows, got {reply:?}") };
        rows.len()
    };
    assert_eq!((list(1, 2), list(2, 2), list(3, 2), list(4, 2)), (2, 2, 1, 0));
}
