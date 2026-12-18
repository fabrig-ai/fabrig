//! A Forgejo's users and access tokens: who a secret answers, what a refused
//! change leaves, and the image.
use super::*;
use crate::image::Refusal;
use crate::users::{Limits as UserLimits, User, enable, revoke, token, user};

const USERS: UserLimits = UserLimits { users: 2, tokens: 2, name_bytes: 8 };

fn bare() -> Harness {
    Harness::new(calm())
}

/// Users enabled with `ann` (1) and the administrator `root` (2).
fn world() -> Harness {
    let mut h = bare();
    enable(&mut h.domain, USERS).unwrap();
    assert_eq!(user(&mut h.domain, b"ann", false), Ok(1));
    assert_eq!(user(&mut h.domain, b"root", true), Ok(2));
    h
}

fn section(image: &[u8]) -> Option<usize> {
    for start in 0..image.len() {
        if image.get(start..start.checked_add(8).expect("an offset")) == Some(b"FJUSERS1".as_slice()) {
            return Some(start);
        }
    }
    None
}

#[test]
fn a_token_answers_its_user_and_a_revoked_or_unknown_one_none() {
    let mut h = world();
    token(&mut h.domain, 1, b"api", b"secret-a").unwrap();
    token(&mut h.domain, 2, b"api", b"secret-b").unwrap();
    assert_eq!(h.domain.token_user(b"secret-a"), Some(1));
    assert_eq!(h.domain.token_user(b"secret-b"), Some(2));
    assert_eq!(h.domain.user(1), Some(&User { id: 1, login: copy_of(b"ann"), admin: false }));
    assert!(h.domain.user(2).unwrap().admin);
    assert_eq!(h.domain.user(3), None);
    revoke(&mut h.domain, b"secret-a").unwrap();
    assert_eq!(h.domain.token_user(b"secret-a"), None);
    assert_eq!(h.domain.token_user(b"secret-b"), Some(2), "another token stays");
    assert_eq!(h.domain.token_user(b"unknown"), None);
    assert_eq!(revoke(&mut h.domain, b"unknown"), Ok(()));
}

#[test]
fn a_domain_without_users_knows_nobody() {
    let mut h = bare();
    assert_eq!(h.domain.token_user(b"secret"), None);
    assert_eq!(h.domain.user(1), None);
    assert_eq!(user(&mut h.domain, b"ann", false), Err(Error::Full));
    assert_eq!(enable(&mut h.domain, USERS), Ok(()));
    assert_eq!(enable(&mut h.domain, USERS), Err(Error::Exists));
}

#[test]
fn a_refused_change_leaves_the_tables_as_they_were() {
    let mut h = world();
    token(&mut h.domain, 1, b"api", b"secret-a").unwrap();
    token(&mut h.domain, 2, b"api", b"secret-b").unwrap();
    let before = h.domain.image().unwrap();
    assert_eq!(user(&mut h.domain, b"ann", true), Err(Error::Exists), "a login is unique");
    assert_eq!(user(&mut h.domain, b"third", false), Err(Error::Full), "a full table");
    assert_eq!(user(&mut h.domain, b"much-too-long", false), Err(Error::TooLarge));
    assert_eq!(token(&mut h.domain, 1, b"api", b"secret-c"), Err(Error::Full), "a full table");
    assert_eq!(token(&mut h.domain, 1, b"api", b"secret-a"), Err(Error::Exists));
    assert_eq!(token(&mut h.domain, 3, b"api", b"secret-c"), Err(Error::Missing(What::Account)));
    assert_eq!(token(&mut h.domain, 1, b"much-too-long", b"secret-c"), Err(Error::TooLarge));
    assert_eq!(h.domain.image().unwrap(), before);
    assert_eq!(h.domain.token_user(b"secret-c"), None);
}

#[test]
fn an_image_keeps_users_and_token_digests_not_secrets() {
    let mut h = world();
    token(&mut h.domain, 1, b"api", b"secret-a").unwrap();
    token(&mut h.domain, 2, b"git", b"secret-b").unwrap();
    let image = h.domain.image().unwrap();
    assert!(section(&image).is_some());
    for secret in [b"secret-a", b"secret-b"] {
        for window in image.windows(secret.len()) {
            assert_ne!(window, secret.as_slice(), "no secret in the image");
        }
    }
    let mut restored = Domain::from_image(&calm(), &image).unwrap();
    assert_eq!(restored.image().unwrap(), image);
    assert_eq!(restored.user(1), h.domain.user(1));
    assert_eq!(restored.user(2), h.domain.user(2));
    assert_eq!(restored.token_user(b"secret-a"), Some(1));
    assert_eq!(restored.token_user(b"secret-b"), Some(2));
    revoke(&mut restored, b"secret-a").unwrap();
    assert_eq!(restored.token_user(b"secret-a"), None);
    assert_eq!(user(&mut h.domain, b"third", false), Err(Error::Full), "the limits are kept");
    let mut tokenless = Domain::from_image(&calm(), &image).unwrap();
    assert_eq!(token(&mut tokenless, 1, b"api", b"secret-c"), Err(Error::Full), "the limits are kept");
}

#[test]
fn an_image_without_users_has_no_section_and_a_truncated_one_is_refused() {
    let h = bare();
    let image = h.domain.image().unwrap();
    assert_eq!(section(&image), None);
    let restored = Domain::from_image(&calm(), &image).unwrap();
    assert_eq!(restored.image().unwrap(), image);
    let mut h = world();
    token(&mut h.domain, 1, b"api", b"secret-a").unwrap();
    let image = h.domain.image().unwrap();
    let start = section(&image).expect("a section of users");
    assert!(Domain::from_image(&calm(), &image[..start]).is_ok(), "the section is optional");
    for end in start.checked_add(1).expect("an offset")..image.len() {
        assert!(Domain::from_image(&calm(), &image[..end]).err().is_some(), "cut at {end}");
    }
    let longer = skein_lib::bytes::concat(&[&image, &[0]]);
    assert_eq!(Domain::from_image(&calm(), &longer).err(), Some(Refusal::Malformed("trailing bytes")));
}
