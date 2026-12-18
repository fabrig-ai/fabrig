//! GitHub's Apps and installations: the bots' stored grants, reach, news and
//! the image.
use super::*;
use crate::apps::{Access, Change, Limits as AppLimits, News, Reach};
use crate::{
    Limits,
    image::Refusal,
    {account, create_app, enable, install, revoke_key, set_app_grants, set_hook, set_reach, suspend, uninstall},
};

const BOT: u64 = 60;
const OTHER: &[u8] = b"ai/other";
const ELSEWHERE: &[u8] = b"other/x";

const APPS: AppLimits =
    AppLimits { accounts: 3, apps: 2, installations: 3, listed: 2, news: 3, permissions: 2, name_bytes: 8 };

fn config() -> Config {
    Config { limits: Limits { repositories: 4, ..LIMITS }, ..calm() }
}

/// Three repositories, `ai/kit` (id 2), `ai/other` (3) and `other/x` (4),
/// before Apps are enabled.
fn bare() -> Harness {
    let config = config();
    let mut h = Harness::with(config.clone(), setup());
    for (id, name) in [(3, OTHER), (4, ELSEWHERE)] {
        let mut more = setup();
        more.id = id;
        more.name = copy_of(name);
        crate::repository(&mut h.domain, &config, more);
    }
    h
}

/// Apps enabled with the account `ai` (1) and the account `other` (2).
fn world() -> Harness {
    let mut h = bare();
    enable(&mut h.domain, APPS).unwrap();
    assert_eq!(account(&mut h.domain, b"ai", true), Ok(1));
    assert_eq!(account(&mut h.domain, b"other", false), Ok(2));
    h
}

fn at(start: usize, more: usize) -> usize {
    start.checked_add(more).expect("an offset")
}

fn after(id: u64) -> u64 {
    id.checked_add(1).expect("an id")
}

fn contents(access: Access) -> Box<[(Box<[u8]>, Access)]> {
    Box::new([(copy_of(b"issues"), Access::Read), (copy_of(b"contents"), access)])
}

fn app(h: &mut Harness) -> u64 {
    create_app(&mut h.domain, 1, b"kit", BOT, contents(Access::Write), names(&[b"push"])).unwrap()
}

fn held(h: &Harness, repository: &[u8], user: u64) -> Permission {
    h.domain.repositories.get(h.domain.id(repository)).expect("a repository").permission(user)
}

fn grants(h: &Harness) -> [Permission; 3] {
    [held(h, REPOSITORY, BOT), held(h, OTHER, BOT), held(h, ELSEWHERE, BOT)]
}

fn news(domain: &mut Domain) -> Box<[News]> {
    let mut all = List::with_capacity(16);
    while let Some(news) = domain.pop_news() {
        all.push(news).expect("room");
    }
    all.into_boxed()
}

#[test]
fn an_installation_grants_the_bot_exactly_what_it_reaches() {
    let mut h = world();
    let app = app(&mut h);
    let id = install(&mut h.domain, app, 1, Reach::Listed(Box::new([3]))).unwrap();
    assert_eq!(grants(&h), [Permission::None, Permission::Write, Permission::None]);
    set_reach(&mut h.domain, id, Reach::Listed(Box::new([2, 4]))).unwrap();
    assert_eq!(
        grants(&h),
        [Permission::Write, Permission::None, Permission::None],
        "another account's repository is never reached"
    );
    set_reach(&mut h.domain, id, Reach::All).unwrap();
    assert_eq!(grants(&h), [Permission::Write, Permission::Write, Permission::None]);
    set_app_grants(&mut h.domain, app, contents(Access::Admin), Box::new([])).unwrap();
    assert_eq!(grants(&h), [Permission::Admin, Permission::Admin, Permission::None]);
    set_app_grants(&mut h.domain, app, contents(Access::Read), Box::new([])).unwrap();
    assert_eq!(grants(&h), [Permission::Read, Permission::Read, Permission::None]);
    set_app_grants(&mut h.domain, app, Box::new([(copy_of(b"issues"), Access::Write)]), Box::new([])).unwrap();
    assert_eq!(grants(&h), [Permission::None; 3], "no contents grant gives nothing");
}

#[test]
fn an_installation_lists_the_repositories_it_reaches_and_an_app_is_found_by_its_slug() {
    let mut h = world();
    let app = app(&mut h);
    assert_eq!(h.domain.app_named(b"kit").expect("the App").id, app);
    assert!(h.domain.app_named(b"other").is_none());
    let id = install(&mut h.domain, app, 1, Reach::All).unwrap();
    assert_eq!(*h.domain.reached(id), [(2, copy_of(REPOSITORY)), (3, copy_of(OTHER))]);
    set_reach(&mut h.domain, id, Reach::Listed(Box::new([3, 4]))).unwrap();
    assert_eq!(*h.domain.reached(id), [(3, copy_of(OTHER))]);
    suspend(&mut h.domain, id, true).unwrap();
    assert!(h.domain.reached(id).is_empty());
    assert!(h.domain.reached(99).is_empty());
}

#[test]
fn suspending_uninstalling_and_withholding_contents_move_the_grants() {
    let mut h = world();
    let app = app(&mut h);
    let head = h.commit(FIRST, &[(b"src", b"one")]);
    assert_eq!(h.push(BOT, b"work", head), Err(Error::Forbidden));
    let id = install(&mut h.domain, app, 1, Reach::All).unwrap();
    assert_eq!(grants(&h), [Permission::Write, Permission::Write, Permission::None]);
    assert_eq!(h.push(BOT, b"work", head), Ok(Answer::Pushed(Pushed::Pushed)), "a call checks the stored grant");
    suspend(&mut h.domain, id, true).unwrap();
    assert_eq!(grants(&h), [Permission::None; 3]);
    assert_eq!(h.push(BOT, b"more", head), Err(Error::Forbidden));
    suspend(&mut h.domain, id, false).unwrap();
    assert_eq!(grants(&h), [Permission::Write, Permission::Write, Permission::None]);
    crate::withhold(&mut h.domain, id, b"issues", true).unwrap();
    assert_eq!(grants(&h), [Permission::Write, Permission::Write, Permission::None], "another permission");
    crate::withhold(&mut h.domain, id, b"contents", true).unwrap();
    assert_eq!(grants(&h), [Permission::None; 3]);
    assert_eq!(h.domain.installation(id).unwrap().withheld.len(), 2);
    crate::withhold(&mut h.domain, id, b"contents", false).unwrap();
    assert_eq!(grants(&h), [Permission::Write, Permission::Write, Permission::None]);
    uninstall(&mut h.domain, id).unwrap();
    assert_eq!(grants(&h), [Permission::None; 3]);
    assert!(h.domain.installation(id).is_none());
    assert_eq!(h.push(BOT, b"again", head), Err(Error::Forbidden));
    let again = install(&mut h.domain, app, 1, Reach::All).unwrap();
    assert_eq!(again, after(id), "an installation id is not given twice");
}

#[test]
fn two_installations_of_one_bot_give_it_the_larger_grant() {
    let mut h = world();
    let first = app(&mut h);
    let second = create_app(&mut h.domain, 2, b"kit2", BOT, contents(Access::Admin), Box::new([])).unwrap();
    assert_eq!((first, second), (1, 2));
    let small = install(&mut h.domain, first, 1, Reach::All).unwrap();
    let large = install(&mut h.domain, second, 1, Reach::Listed(Box::new([2]))).unwrap();
    assert_eq!(grants(&h), [Permission::Admin, Permission::Write, Permission::None]);
    assert_eq!(&*h.domain.installations(first), &[small]);
    assert_eq!(&*h.domain.installations(second), &[large]);
    uninstall(&mut h.domain, large).unwrap();
    assert_eq!(grants(&h), [Permission::Write, Permission::Write, Permission::None]);
}

#[test]
fn a_repository_added_later_is_picked_up() {
    let mut h = world();
    let app = app(&mut h);
    install(&mut h.domain, app, 2, Reach::All).unwrap();
    assert_eq!(grants(&h), [Permission::None, Permission::None, Permission::Write]);
    let mut more = setup();
    more.id = 9;
    more.name = copy_of(b"other/y");
    crate::repository(&mut h.domain, &config(), more);
    assert_eq!(held(&h, b"other/y", BOT), Permission::Write);
}

#[test]
fn reaching_needs_the_account_the_reach_and_no_suspension() {
    let mut h = world();
    let app = app(&mut h);
    let id = install(&mut h.domain, app, 1, Reach::All).unwrap();
    assert!(h.domain.reaches(id, REPOSITORY));
    assert!(h.domain.reaches(id, OTHER));
    assert!(!h.domain.reaches(id, ELSEWHERE), "another account's repository");
    assert!(!h.domain.reaches(after(id), REPOSITORY), "an unknown installation");
    set_reach(&mut h.domain, id, Reach::Listed(Box::new([3, 4]))).unwrap();
    assert!(!h.domain.reaches(id, REPOSITORY));
    assert!(h.domain.reaches(id, OTHER));
    assert!(!h.domain.reaches(id, ELSEWHERE));
    suspend(&mut h.domain, id, true).unwrap();
    assert!(!h.domain.reaches(id, OTHER));
}

#[test]
fn news_comes_in_order_and_what_does_not_fit_is_counted() {
    let mut h = world();
    let app = app(&mut h);
    set_hook(&mut h.domain, app, Some(copy_of(b"hook"))).unwrap();
    revoke_key(&mut h.domain, app).unwrap();
    set_app_grants(&mut h.domain, app, contents(Access::Write), Box::new([])).unwrap();
    assert_eq!(&*news(&mut h.domain), &[], "setting up an App or an account tells nothing");
    let id = install(&mut h.domain, app, 1, Reach::All).unwrap();
    suspend(&mut h.domain, id, true).unwrap();
    suspend(&mut h.domain, id, false).unwrap();
    crate::withhold(&mut h.domain, id, b"issues", true).unwrap();
    set_reach(&mut h.domain, id, Reach::All).unwrap();
    assert_eq!(h.domain.news_lost(), 2);
    let told = |change| News { app, installation: id, account: 1, change };
    assert_eq!(&*news(&mut h.domain), &[told(Change::Created), told(Change::Suspended), told(Change::Unsuspended)]);
    crate::withhold(&mut h.domain, id, b"issues", false).unwrap();
    set_reach(&mut h.domain, id, Reach::Listed(Box::new([2]))).unwrap();
    uninstall(&mut h.domain, id).unwrap();
    assert_eq!(&*news(&mut h.domain), &[told(Change::Repositories), told(Change::Repositories), told(Change::Deleted)]);
    assert_eq!(h.domain.news_lost(), 2);
}

/// What a refused change must leave as it was.
struct Kept {
    image: Box<[u8]>,
    grants: [Permission; 3],
}

fn kept(h: &mut Harness) -> Kept {
    news(&mut h.domain);
    Kept { image: h.domain.image().unwrap(), grants: grants(h) }
}

fn refused<T: core::fmt::Debug>(h: &mut Harness, kept: &Kept, result: Result<T, Error>, error: Error) {
    assert_eq!(result.unwrap_err(), error);
    assert!(h.domain.image().unwrap() == kept.image, "the image is unchanged");
    assert_eq!(grants(h), kept.grants);
    assert_eq!(h.domain.pop_news(), None);
}

#[test]
fn nothing_works_before_apps_are_enabled() {
    let mut h = bare();
    let kept = kept(&mut h);
    let result = account(&mut h.domain, b"ai", true);
    refused(&mut h, &kept, result, Error::Full);
    let result = create_app(&mut h.domain, 1, b"kit", BOT, Box::new([]), Box::new([]));
    refused(&mut h, &kept, result, Error::Full);
    let result = set_hook(&mut h.domain, 1, None);
    refused(&mut h, &kept, result, Error::Full);
    let result = revoke_key(&mut h.domain, 1);
    refused(&mut h, &kept, result, Error::Full);
    let result = set_app_grants(&mut h.domain, 1, Box::new([]), Box::new([]));
    refused(&mut h, &kept, result, Error::Full);
    let result = install(&mut h.domain, 1, 1, Reach::All);
    refused(&mut h, &kept, result, Error::Full);
    let result = uninstall(&mut h.domain, 1);
    refused(&mut h, &kept, result, Error::Full);
    let result = suspend(&mut h.domain, 1, true);
    refused(&mut h, &kept, result, Error::Full);
    let result = set_reach(&mut h.domain, 1, Reach::All);
    refused(&mut h, &kept, result, Error::Full);
    let result = crate::withhold(&mut h.domain, 1, b"contents", true);
    refused(&mut h, &kept, result, Error::Full);
    assert!(h.domain.app(1).is_none() && h.domain.installations(1).is_empty() && !h.domain.reaches(1, REPOSITORY));
    enable(&mut h.domain, APPS).unwrap();
    assert_eq!(enable(&mut h.domain, APPS), Err(Error::Exists));
}

#[test]
fn a_refused_change_changes_nothing() {
    let mut h = world();
    let app = app(&mut h);
    let id = install(&mut h.domain, app, 1, Reach::Listed(Box::new([2]))).unwrap();
    assert_eq!(account(&mut h.domain, b"c", false), Ok(3));
    let kept = kept(&mut h);
    let result = account(&mut h.domain, b"123456789", false);
    refused(&mut h, &kept, result, Error::TooLarge);
    let result = account(&mut h.domain, b"d", false);
    refused(&mut h, &kept, result, Error::Full);
    let result = create_app(&mut h.domain, 9, b"kit", BOT, Box::new([]), Box::new([]));
    refused(&mut h, &kept, result, Error::Missing(What::Account));
    let result = create_app(&mut h.domain, 1, b"123456789", BOT, Box::new([]), Box::new([]));
    refused(&mut h, &kept, result, Error::TooLarge);
    let result = create_app(&mut h.domain, 1, b"kit", BOT, contents(Access::Read), names(&[b"123456789"]));
    refused(&mut h, &kept, result, Error::TooLarge);
    let result = create_app(&mut h.domain, 1, b"kit", BOT, Box::new([]), names(&[b"a", b"b", b"c"]));
    refused(&mut h, &kept, result, Error::Full);
    let result = set_hook(&mut h.domain, 9, None);
    refused(&mut h, &kept, result, Error::Missing(What::App));
    let result = set_hook(&mut h.domain, 1, Some(copy_of(b"123456789")));
    refused(&mut h, &kept, result, Error::TooLarge);
    let result = revoke_key(&mut h.domain, 9);
    refused(&mut h, &kept, result, Error::Missing(What::App));
    let result = set_app_grants(&mut h.domain, 9, Box::new([]), Box::new([]));
    refused(&mut h, &kept, result, Error::Missing(What::App));
    let result = set_app_grants(&mut h.domain, 1, Box::new([]), names(&[b"a", b"b", b"c"]));
    refused(&mut h, &kept, result, Error::Full);
    let result = install(&mut h.domain, 9, 1, Reach::All);
    refused(&mut h, &kept, result, Error::Missing(What::App));
    let result = install(&mut h.domain, 1, 9, Reach::All);
    refused(&mut h, &kept, result, Error::Missing(What::Account));
    let result = install(&mut h.domain, 1, 1, Reach::Listed(Box::new([2, 3, 4])));
    refused(&mut h, &kept, result, Error::Full);
    let result = uninstall(&mut h.domain, after(id));
    refused(&mut h, &kept, result, Error::Missing(What::Installation));
    let result = suspend(&mut h.domain, after(id), true);
    refused(&mut h, &kept, result, Error::Missing(What::Installation));
    let result = set_reach(&mut h.domain, after(id), Reach::All);
    refused(&mut h, &kept, result, Error::Missing(What::Installation));
    let result = set_reach(&mut h.domain, id, Reach::Listed(Box::new([2, 3, 4])));
    refused(&mut h, &kept, result, Error::Full);
    let result = crate::withhold(&mut h.domain, after(id), b"contents", true);
    refused(&mut h, &kept, result, Error::Missing(What::Installation));
    let result = crate::withhold(&mut h.domain, id, b"123456789", true);
    refused(&mut h, &kept, result, Error::TooLarge);
    crate::withhold(&mut h.domain, id, b"a", true).unwrap();
    crate::withhold(&mut h.domain, id, b"b", true).unwrap();
    let kept = self::kept(&mut h);
    let result = crate::withhold(&mut h.domain, id, b"c", true);
    refused(&mut h, &kept, result, Error::Full);
    for _ in 1..APPS.installations {
        install(&mut h.domain, app, 1, Reach::All).unwrap();
    }
    let kept = self::kept(&mut h);
    let result = install(&mut h.domain, app, 1, Reach::All);
    refused(&mut h, &kept, result, Error::Full);
    create_app(&mut h.domain, 1, b"two", BOT.checked_add(1).unwrap(), Box::new([]), Box::new([])).unwrap();
    let kept = self::kept(&mut h);
    let result = create_app(&mut h.domain, 1, b"three", BOT.checked_add(2).unwrap(), Box::new([]), Box::new([]));
    refused(&mut h, &kept, result, Error::Full);
}

#[test]
fn a_grant_that_does_not_fit_is_refused() {
    let mut h = world();
    let app = app(&mut h);
    for user in 100..103 {
        crate::grant(&mut h.domain, REPOSITORY, user, Permission::Read);
    }
    assert_eq!(h.domain.repositories.get(h.domain.id(REPOSITORY)).unwrap().permissions.len(), LIMITS.users);
    let kept = kept(&mut h);
    let result = install(&mut h.domain, app, 1, Reach::All);
    refused(&mut h, &kept, result, Error::Full);
    assert!(h.domain.installations(app).is_empty());
    let id = install(&mut h.domain, app, 1, Reach::Listed(Box::new([3]))).unwrap();
    news(&mut h.domain);
    let kept = self::kept(&mut h);
    let result = set_reach(&mut h.domain, id, Reach::Listed(Box::new([2])));
    refused(&mut h, &kept, result, Error::Full);
    assert_eq!(h.domain.installation(id).unwrap().reach, Reach::Listed(Box::new([3])));
    assert_eq!(grants(&h), [Permission::None, Permission::Write, Permission::None]);
}

fn section(image: &[u8]) -> Option<usize> {
    for start in 0..image.len() {
        if image.get(start..at(start, 8)) == Some(b"GHAPPS01".as_slice()) {
            return Some(start);
        }
    }
    None
}

#[test]
fn an_image_without_apps_has_no_section_and_restores_as_before() {
    let h = bare();
    let image = h.domain.image().unwrap();
    assert_eq!(section(&image), None);
    let restored = Domain::from_image(&config(), &image).unwrap();
    assert_eq!(restored.image().unwrap(), image);
    assert!(restored.app(1).is_none());
}

#[test]
fn an_image_keeps_the_tables_not_the_news() {
    let mut h = world();
    let app = app(&mut h);
    set_hook(&mut h.domain, app, Some(copy_of(b"hook"))).unwrap();
    revoke_key(&mut h.domain, app).unwrap();
    let first = install(&mut h.domain, app, 1, Reach::Listed(Box::new([2, 3]))).unwrap();
    let second = install(&mut h.domain, app, 2, Reach::All).unwrap();
    crate::withhold(&mut h.domain, second, b"issues", true).unwrap();
    suspend(&mut h.domain, second, true).unwrap();
    let third = install(&mut h.domain, app, 1, Reach::All).unwrap();
    uninstall(&mut h.domain, third).unwrap();
    let image = h.domain.image().unwrap();
    let mut restored = Domain::from_image(&config(), &image).unwrap();
    assert_eq!(restored.image().unwrap(), image);
    assert_eq!(restored.app(app), h.domain.app(app));
    assert!(restored.app(app).unwrap().key_revoked);
    assert_eq!(restored.installation(first), h.domain.installation(first));
    assert_eq!(restored.installation(second), h.domain.installation(second));
    assert_eq!(restored.installation(third), None);
    assert_eq!(restored.account(2), h.domain.account(2));
    assert_eq!(&*restored.installations(app), &[first, second]);
    assert!(restored.reaches(first, OTHER));
    assert_eq!(restored.pop_news(), None);
    assert_eq!(restored.news_lost(), 0);
    let held = restored.repositories.get(restored.id(OTHER)).unwrap().permission(BOT);
    assert_eq!(held, Permission::Write, "the grants are in the repositories");
    assert_eq!(install(&mut restored, app, 1, Reach::All), Ok(third + 1));
}

#[test]
fn a_truncated_or_over_limit_section_is_refused() {
    let mut h = world();
    let app = app(&mut h);
    install(&mut h.domain, app, 1, Reach::Listed(Box::new([2]))).unwrap();
    let image = h.domain.image().unwrap();
    let start = section(&image).expect("a section of Apps");
    assert!(Domain::from_image(&config(), &image[..start]).is_ok(), "the section is optional");
    for end in at(start, 1)..image.len() {
        assert!(Domain::from_image(&config(), &image[..end]).err().is_some(), "cut at {end}");
    }
    let longer = skein_lib::bytes::concat(&[&image, &[0]]);
    assert_eq!(Domain::from_image(&config(), &longer).err(), Some(Refusal::Malformed("trailing bytes")));
    let accounts = at(start, 8);
    let fewer = skein_lib::bytes::concat(&[&image[..accounts], &0u32.to_be_bytes(), &image[at(accounts, 4)..]]);
    assert_eq!(Domain::from_image(&config(), &fewer).err(), Some(Refusal::Limits("accounts")));
    let installed = at(start, 36);
    let skipped = skein_lib::bytes::concat(&[&image[..installed], &0u64.to_be_bytes(), &image[at(installed, 8)..]]);
    assert_eq!(Domain::from_image(&config(), &skipped).err(), Some(Refusal::Malformed("installation id")));
}
