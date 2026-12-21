use crate::*;
mod closer_words;
mod drift;
mod effect_words;
mod finding_holding;
mod finding_proof;
mod forge_user;
mod history_read;
mod landing_settings;
mod news_delivery;
mod parts;
mod purpose;
mod relay_words;
mod rules_by_path;
mod tree_branches;

#[test]
fn a_recipe_for_a_producer_does_not_supply_its_pull_title() {
    use jig_domain_core_vocabulary::tasks::Parameter;
    use routing::{WAY_CHANGE, initial_change_title};

    let title = Parameter::Bytes { name: 10, value: b"Requested fix".as_slice().into() };
    let way = Parameter::Bytes { name: WAY_CHANGE, value: b"Recorded recipe".as_slice().into() };
    assert!(initial_change_title(&[title.clone(), way.clone()]).is_empty());

    let branch = Parameter::Bytes { name: 3, value: b"temper/4/handed".as_slice().into() };
    assert_eq!(initial_change_title(&[title, way, branch]).as_ref(), b"Requested fix");
}

#[test]
#[expect(clippy::disallowed_methods, clippy::disallowed_types, reason = "the test builds titles of exact lengths")]
fn a_handed_branchs_title_is_fitted_to_the_bound_or_defaults_when_empty() {
    use jig_domain_core_vocabulary::tasks::Parameter;
    use routing::initial_change_title;

    let branch = Parameter::Bytes { name: 3, value: b"temper/4/handed".as_slice().into() };
    let titled =
        |words: &[u8]| initial_change_title(&[Parameter::Bytes { name: 10, value: words.into() }, branch.clone()]);
    let cut = |prefix: &[u8], times: usize| [prefix.repeat(times).as_slice(), "…".as_bytes()].concat();
    for (words, title) in [
        (b"Export v1.2. JSON! Keep CSV.".to_vec(), b"Export v1.2. JSON! Keep CSV.".to_vec()),
        (b"x".repeat(255), b"x".repeat(255)),
        (b"x".repeat(256), b"x".repeat(256)),
        (b"x".repeat(257), cut(b"x", 253)),
        ("é".as_bytes().repeat(129), cut("é".as_bytes(), 126)),
        (Vec::new(), b"Update repository".to_vec()),
    ] {
        assert_eq!(titled(&words).as_ref(), title.as_slice(), "{} bytes", words.len());
    }
    assert_eq!(initial_change_title(core::slice::from_ref(&branch)).as_ref(), b"Update repository");
}

#[test]
fn a_checkout_without_a_push_has_no_save_landing_or_delivery() {
    use crate::workspace::ForgeStart;
    use alloc::boxed::Box;

    const BASE: &[u8] = b"main";
    const RUN: &[u8] = b"temper/7/r7";
    const SAVE: &[u8] = b"temper/7/s7";
    let repository = adopted();
    for (push, save, landing, delivers) in
        [(None, None, None, false), (Some(Box::from(RUN)), Some(SAVE), Some(BASE), true)]
    {
        let item = items::Item {
            copy: None,
            delivers: true,
            provider: repository.provider,
            name: repository.name.clone(),
            host: repository.host.clone(),
            owner: repository.owner.clone(),
            start: items::Start::Base(BASE.into()),
            push: Some(RUN.into()),
            landing: Some(BASE.into()),
            pin: None,
            delivered: None,
            holder: None,
            credential: Some(1),
            bytes: 0,
        };
        let checkout = routing::workspace_repository(item, push.clone(), SAVE.into()).expect("a checkout");
        assert_eq!(checkout.start, ForgeStart::Base(BASE.into()));
        assert_eq!(
            (checkout.push.as_deref(), checkout.save.as_deref(), checkout.landing.as_deref(), checkout.delivers),
            (push.as_deref(), save, landing, delivers),
        );
    }
}

#[test]
fn stored_repository_bytes_count_its_landing() {
    let mut row = adopted();
    let before = stored_bytes(&Stored::Repository(row.clone())).unwrap();
    row.landing = b"staging".as_slice().into();
    assert_eq!(stored_bytes(&Stored::Repository(row)), before.checked_add(3));
}

#[test]
fn effect_lookups_report_declared_writes_and_exclude_other_kinds() {
    use EffectForm::{Creation, Transition};
    use Recovery::{Conditional, Idempotent};
    for (kind, shape, waits) in [
        (0, None, false),
        (1, None, false), // read, not a write
        (3, Some((Creation, Conditional)), false),
        (4, Some((Transition, Conditional)), true),
        (11, Some((Transition, Idempotent)), false),
        (18, None, false),
    ] {
        assert_eq!((effect_shape(kind), waits_for_dependencies(kind)), (shape, waits), "kind {kind}");
    }
}

#[test]
fn owner_words_end_on_a_whole_character() {
    // 1,666 three-byte characters plus two ASCII bytes make 5,000 bytes.
    const CHARACTERS: usize = 1_666;
    // The last full three-byte character before the 4,096-byte store limit.
    const KEPT_BYTES: usize = 4_095;
    let mut input = "猫".repeat(CHARACTERS);
    input.push_str("ab");
    assert_eq!(owner_words(input.as_bytes()).as_ref(), &input.as_bytes()[..KEPT_BYTES]);
}

const REPO: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 2 };
pub(crate) fn adopted() -> Repository {
    Repository {
        contexts: Box::new([]),
        landing: b"main".as_slice().into(),
        refusals: Box::default(),
        workflows: Box::default(),
        project: 5,
        home: true,
        provider: REPO,
        host: Box::from(&b"forge.example"[..]),
        owner: Box::from(&b"org"[..]),
        name: Box::from(&b"repo"[..]),
        prefix: Box::from(&b"temper/"[..]),
        role: Role::Owned,
        ci: true,
        checks: Box::new([]),
        kinds: Kinds {
            read: true,
            push: true,
            open: true,
            land: true,
            review: true,
            status: true,
            comment: true,
            issue: true,
            branch: true,
        },
        protection: Protection::Absent,
        settings: skein_forge::api::Settings {
            default_branch: Box::from(&b"main"[..]),
            merge: true,
            squash: true,
            rebase: false,
        },
    }
}
