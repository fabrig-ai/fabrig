use super::fixtures;
use crate::translate;
use skein_lib::List;
use temper_engine_domain as root;
use temper_protocol_worker_wire::v1 as wire;
use temper_protocol_worker_wire::v1::Record;

#[test]
fn offer_admission_answers_cross_from_the_engine_to_the_worker() {
    let limits = fixtures::wire_limits();
    for (number, way, standing) in
        [(7, Some(b"milestone".as_slice()), false), (3, Some(b"land".as_slice()), true), (9, None, false)]
    {
        let way = match way {
            Some(way) => Some(Box::<[u8]>::from(way)),
            None => None,
        };
        let bytes = temper_engine_service::translate::answer(
            root::wire::Answer::Offered { number, way: way.clone(), standing },
            &limits,
        )
        .unwrap();
        assert_eq!(
            temper_worker_service::translate::answer(&bytes, &limits),
            Some(temper_worker_domain::wire::Answer::Offered { number, way, standing })
        );
    }
}

#[test]
fn a_workspace_reaches_items_with_each_remote_made_from_its_base() {
    let assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    let limits = fixtures::wire_limits();
    for (base, remote) in [
        (b"https://forge.example".as_slice(), b"https://forge.example/acme/shop.git".as_slice()),
        (b"https://other.example/root".as_slice(), b"https://other.example/root/acme/shop.git".as_slice()),
    ] {
        let mut forge = fixtures::forges().into_iter().next().unwrap();
        forge.git = base.into();
        let items = translate::items(
            &assignment,
            &fixtures::forge_table(&[forge]),
            &crate::forge::tokens::Tokens::empty(),
            &limits,
        )
        .unwrap()
        .unwrap();
        let first = items.repositories.into_boxed().into_iter().next().unwrap();
        assert_eq!(first.tag, temper_engine_domain_forge::tag(1, 7), "{base:?}");
        assert_eq!(first.remote.as_ref(), remote, "{base:?}");
        assert_eq!(first.git, None, "a forge without its own program uses the worker's git");
        assert_eq!(first.save.as_deref(), Some(b"temper/7/s7".as_slice()), "{base:?}");
    }
}
#[test]
fn a_machine_without_github_gives_each_remote_one_separator() {
    let assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    let mut forge = fixtures::forges().into_iter().next().unwrap();
    forge.git = crate::system::machine_config(None).github.git;
    let items = translate::items(
        &assignment,
        &fixtures::forge_table(&[forge]),
        &crate::forge::tokens::Tokens::empty(),
        &fixtures::wire_limits(),
    )
    .unwrap()
    .unwrap();
    let first = items.repositories.into_boxed().into_iter().next().unwrap();
    assert_eq!(first.remote.as_ref(), b"https://github.com/acme/shop.git");
}
#[test]
fn each_repository_takes_its_forges_git_program() {
    let mut forges = List::with_capacity(3);
    for (number, program) in
        [(2, None), (3, Some(b"/data/other/bin/git".as_slice())), (1, Some(b"/data/demo/bin/git".as_slice()))]
    {
        let mut forge = fixtures::forges().into_iter().next().unwrap();
        forge.number = number;
        if let Some(program) = program {
            forge.git_program = Some(program.into());
        }
        forges.push(forge).unwrap();
    }
    let forges = forges.into_boxed();
    for (number, program) in
        [(1, Some(b"/data/demo/bin/git".as_slice())), (2, None), (3, Some(b"/data/other/bin/git".as_slice()))]
    {
        let mut repository = fixtures::repository(7, b"acme", b"shop");
        repository.provider.forge = number;
        let assignment = fixtures::assignment_with(repository);
        let items = translate::items(
            &assignment,
            &fixtures::forge_table(&forges),
            &crate::forge::tokens::Tokens::empty(),
            &fixtures::wire_limits(),
        )
        .unwrap()
        .unwrap();
        let repository = items.repositories.get(0).unwrap();
        assert_eq!(repository.git.as_deref(), program, "forge {number}");
        assert_eq!(repository.remote.as_ref(), b"https://forge.example/acme/shop.git");
        let workspace = translate::workspace(Some(&items));
        assert_eq!(
            workspace.repositories[0].address.as_resolved().unwrap().git.as_deref(),
            program,
            "worker's forge {number}"
        );
    }
}
fn branch() -> wire::Branch {
    wire::Branch { branch: b"main".as_slice().into() }
}
const CHECKOUT_FORGEJO: u16 = 2;
const CHECKOUT_INSTALLATION: u64 = 41;
const CHECKOUT_SIDE_REMOTE: &[u8] = b"https://other.example/git/ops/side.git";
const CHECKOUT_DOCUMENTS_REF: &[u8] = b"refs/temper/documents/7";
const CHECKOUT_DOCUMENTS_DESTINATION: &[u8] = b"refs/temper/documents/8";

fn expected_checkout_items(home_remote: &[u8], program: &[u8], home_tag: u64, side_tag: u64) -> wire::Items {
    let home_record = wire::Repository {
        name: b"shop".as_slice().into(),
        remote: home_remote.into(),
        git: Some(program.into()),
        tag: home_tag,
        start: wire::Start::Base(branch()),
        access: wire::Access::ReadOnly,
        identity: 1,
        account: Some(CHECKOUT_INSTALLATION),
        save: None,
        admit: false,
        copy: false,
    };
    let side_record = wire::Repository {
        name: b"side".as_slice().into(),
        remote: CHECKOUT_SIDE_REMOTE.into(),
        git: None,
        tag: side_tag,
        identity: 2,
        account: None,
        ..home_record.clone()
    };
    wire::Items {
        repositories: List::from_boxed(Box::new([home_record, side_record])),
        documents: Some(wire::DocumentsItem {
            name: b"documents".as_slice().into(),
            remote: home_remote.into(),
            git: Some(program.into()),
            tag: home_tag,
            identity: 1,
            account: Some(CHECKOUT_INSTALLATION),
            reference: CHECKOUT_DOCUMENTS_REF.into(),
            start: Some([5; 32]),
            writable: true,
            destination: Some(CHECKOUT_DOCUMENTS_DESTINATION.into()),
        }),
        files: None,
        confined: false,
        rerun: Some(3),
        hook_timeout_max_seconds: 900,
        read_goals: false,
        read_offer_wake: false,
        offer_answers: false,
        check_offer_way: false,
    }
}

fn checkout_workspace() -> root::ForgeWorkspace {
    let mut home = fixtures::repository(7, b"Acme", b"shop");
    home.push = None;
    home.save = None;
    let mut side = fixtures::repository(8, b"ops", b"side");
    side.provider.forge = CHECKOUT_FORGEJO;
    side.tag = temper_engine_domain_forge::tag(CHECKOUT_FORGEJO, 8);
    side.identity = 2;
    side.push = None;
    side.save = None;
    root::ForgeWorkspace {
        documents: Some(Box::new(root::DocumentsItem {
            name: b"documents".as_slice().into(),
            tag: home.tag,
            provider: home.provider,
            owner: home.owner.clone(),
            repository: home.name.clone(),
            identity: home.identity,
            reference: CHECKOUT_DOCUMENTS_REF.into(),
            start: Some([5; 32]),
            writable: true,
            destination: Some(CHECKOUT_DOCUMENTS_DESTINATION.into()),
        })),
        repositories: Box::new([home, side]),
        rerun: Some(3),
        hook_timeout_max_seconds: 900,
        files: None,
    }
}

#[test]
fn a_run_binds_its_checkout_addresses_to_the_live_forges_without_changing_items_bytes() {
    use jig_domain_host::LinkDown;
    use jig_protocol_engine_workers::Event;
    use skein_lib::{Time, Token};
    use temper_worker_domain::wire::{CheckoutAddress, GitAddress};

    const GITHUB: u16 = 1;
    let settings = fixtures::engine();
    let encoding = fixtures::encoding(&settings);
    let identity = fixtures::configured_engine().identities.into_iter().next().unwrap();
    let mut values = fixtures::values_with_identity(identity.number, b"test-credential");
    values.tokens = crate::forge::tokens::Tokens::new(&settings);
    values.tokens.keep(&identity, 1);
    values
        .tokens
        .forges
        .get_mut(&GITHUB)
        .unwrap()
        .made
        .push((b"acme".as_slice().into(), CHECKOUT_INSTALLATION))
        .unwrap();

    let mut github = fixtures::forges().into_iter().next().unwrap();
    github.kind = crate::settings::Kind::GitHub;
    let mut forgejo = fixtures::forges().into_iter().next().unwrap();
    forgejo.number = CHECKOUT_FORGEJO;
    forgejo.git = b"https://other.example/git".as_slice().into();
    let mut forges = fixtures::forge_table(&[github, forgejo]);

    let input = checkout_workspace();
    let [home, side] = input.repositories.as_ref() else { panic!("two fixture repositories") };
    for (base, program, home_remote) in [
        (
            b"https://forge.example".as_slice(),
            b"/tools/git".as_slice(),
            b"https://forge.example/Acme/shop.git".as_slice(),
        ),
        (
            b"https://moved.example/git".as_slice(),
            b"/other/git".as_slice(),
            b"https://moved.example/git/Acme/shop.git".as_slice(),
        ),
    ] {
        let github = forges.get_mut(GITHUB).unwrap();
        github.git = base.into();
        github.git_program = Some(program.into());
        let mut run = fixtures::assignment_with(home.clone());
        run.run.policy.resume = false;
        run.workspace = input.clone();
        let Event::Down { down: LinkDown::Assign { assignment }, parts, .. } = crate::assignment::down(
            fixtures::fitted_assignment(run, &settings),
            &forges,
            &encoding,
            fixtures::assignment_limits(&settings),
            &values,
            Token::new(43),
            Time::ZERO,
        )
        .unwrap() else {
            panic!("a run assignment")
        };
        let [part] = parts.as_ref() else { panic!("one workspace part") };
        assert_eq!(assignment.assignment.workspace.as_ref().unwrap().items, part.token);

        let expected = expected_checkout_items(home_remote, program, home.tag, side.tag);
        assert_eq!(part.bytes, expected.encode(&encoding.limits).unwrap(), "workspace item bytes for {base:?}");

        let worker = crate::worker_route::items(&assignment, &parts, &encoding.limits).unwrap();
        let [home, side] = worker.repositories.as_ref() else { panic!("two repositories") };
        let documents = worker.documents.unwrap();
        let resolved = CheckoutAddress::Resolved(GitAddress { remote: home_remote.into(), git: Some(program.into()) });
        assert_eq!(home.address, resolved);
        assert_eq!(home.qualified.as_deref(), Some("Acme/shop"));
        assert_eq!(
            (home.name.as_ref(), home.identity, home.account),
            (b"shop".as_slice(), 1, Some(CHECKOUT_INSTALLATION))
        );
        assert_eq!(
            side.address,
            CheckoutAddress::Resolved(GitAddress { remote: CHECKOUT_SIDE_REMOTE.into(), git: None })
        );
        assert_eq!(side.qualified.as_deref(), Some("ops/side"));
        assert_eq!((side.name.as_ref(), side.identity, side.account), (b"side".as_slice(), 2, None));
        assert_eq!(documents.address, resolved);
        assert_eq!(
            (documents.name.as_ref(), documents.identity, documents.account),
            (b"documents".as_slice(), 1, Some(CHECKOUT_INSTALLATION)),
        );
    }
}

#[test]
fn each_workspace_start_reaches_its_items() {
    let limits = fixtures::wire_limits();
    let rows = [
        (root::ForgeStart::Base(b"main".as_slice().into()), wire::Start::Base(branch())),
        (root::ForgeStart::Branch(b"main".as_slice().into()), wire::Start::Branch(branch())),
        (root::ForgeStart::Saved(b"main".as_slice().into()), wire::Start::Saved(branch())),
        (
            root::ForgeStart::Merge { branch: b"main".as_slice().into(), base: [3; 32] },
            wire::Start::Merge(wire::Merge { branch: b"main".as_slice().into(), base: [3; 32] }),
        ),
    ];
    let mut assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    for (start, expected) in rows {
        assignment.workspace.repositories[0].start = start;
        let items = translate::items(
            &assignment,
            &fixtures::forge_table(&fixtures::forges()),
            &crate::forge::tokens::Tokens::empty(),
            &limits,
        )
        .unwrap()
        .unwrap();
        assert_eq!(items.repositories.get(0).unwrap().start, expected, "{expected:?}");
    }
}
#[test]
fn each_workspace_access_reaches_its_items() {
    let limits = fixtures::wire_limits();
    let mut assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    for (push, expected) in [
        (None, wire::Access::ReadOnly),
        (
            Some(Box::from(b"out".as_slice())),
            wire::Access::Writable(wire::Writable {
                offer: None,
                push: b"out".as_slice().into(),
                expected: None,
                landing: None,
                delivered: None,
                pin: None,
            }),
        ),
    ] {
        assignment.workspace.repositories[0].push = push;
        let items = translate::items(
            &assignment,
            &fixtures::forge_table(&fixtures::forges()),
            &crate::forge::tokens::Tokens::empty(),
            &limits,
        )
        .unwrap()
        .unwrap();
        assert_eq!(items.repositories.get(0).unwrap().access, expected, "{expected:?}");
    }
}
#[test]
fn a_workspace_past_the_wire_bound_or_without_a_forge_is_refused() {
    let assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    let limits = fixtures::wire_limits();
    assert!(
        translate::items(&assignment, &fixtures::forge_table(&[]), &crate::forge::tokens::Tokens::empty(), &limits)
            .is_err(),
        "unconfigured forge"
    );
    for (field, expected) in
        [("remote", wire::paths::REPOSITORY_REMOTE), ("repositories", wire::paths::ITEMS_REPOSITORIES)]
    {
        let mut limits = limits;
        if field == "remote" {
            limits.repository_remote = 4;
        } else {
            limits.items_repositories = 0;
        }
        assert_eq!(
            translate::items(
                &assignment,
                &fixtures::forge_table(&fixtures::forges()),
                &crate::forge::tokens::Tokens::empty(),
                &limits
            )
            .unwrap_err()
            .path,
            expected,
            "{field}"
        );
    }
}
#[test]
fn the_heads_a_run_landed_reach_the_roots_pushed_heads() {
    let mut landed = List::with_capacity(2);
    for (tag, commit) in
        [(temper_engine_domain_forge::tag(1, 1), [3; 32]), (temper_engine_domain_forge::tag(3, 1), [4; 32])]
    {
        landed.push(wire::Landed { tag, commit, checked: true }).unwrap();
    }
    let left = wire::Left { replayed: List::with_capacity(0), landed };
    assert_eq!(
        translate::parts(Some(left), None, None).pushed.as_ref(),
        &[
            temper_engine_domain_forge::Pushed {
                tag: temper_engine_domain_forge::tag(1, 1),
                commit: [3; 32],
                checked: true
            },
            temper_engine_domain_forge::Pushed {
                tag: temper_engine_domain_forge::tag(3, 1),
                commit: [4; 32],
                checked: true
            },
        ]
    );
}
fn saved(landing: wire::Landing, from_saved: bool) -> wire::Saved {
    let mut repositories = List::with_capacity(1);
    repositories.push(wire::SavedRepository { tag: 7, from_saved, landing }).unwrap();
    wire::Saved { repositories, documents: None, unhanded: List::with_capacity(0), unhanded_more: 0 }
}
fn conflicted() -> wire::Landing {
    wire::Landing::Conflicted(wire::Files { files: List::with_capacity(0) })
}
fn explained() -> wire::Landing {
    let diagnostic = wire::Diagnostic { output: Box::new([]), cut: 0 };
    wire::Landing::Explained(wire::PushFailure { repository: Some(7), reason: wire::PushReason::Busy, diagnostic })
}
#[test]
fn a_save_names_each_repository_with_saved_work_after_it() {
    let landed = wire::Landing::Landed(wire::Commit { commit: [3; 32] });
    for (from_saved, landing, expected) in [
        (false, landed.clone(), &[7_u64][..]),
        (true, landed, &[7][..]),
        (false, wire::Landing::Unchanged, &[][..]),
        (true, wire::Landing::Unchanged, &[7][..]),
        (false, conflicted(), &[][..]),
        (true, conflicted(), &[7][..]),
        (false, explained(), &[][..]),
        (true, explained(), &[7][..]),
        (false, wire::Landing::Moved, &[][..]),
        (true, wire::Landing::Moved, &[7][..]),
        (false, wire::Landing::Failed, &[][..]),
        (true, wire::Landing::Failed, &[7][..]),
        (false, wire::Landing::Refused, &[][..]),
        (true, wire::Landing::Refused, &[7][..]),
    ] {
        let row = landing.clone();
        let parts = translate::parts(None, Some(saved(landing, from_saved)), None);
        assert_eq!(parts.saved.as_deref(), Some(expected), "{row:?} {from_saved}");
    }
}
#[test]
fn each_preparation_reaches_the_roots_parts() {
    for (source, expected) in [
        (wire::Missing::Repository, root::Missing::Repository),
        (wire::Missing::Branch, root::Missing::Branch),
        (wire::Missing::Commit, root::Missing::Commit),
    ] {
        let missed = wire::Missed { tag: 7, missing: source.clone() };
        assert_eq!(
            translate::parts(None, None, Some(wire::Preparation::Missing(missed))).preparation,
            Some(root::Preparation::Missing { tag: 7, missing: expected }),
            "{source:?}"
        );
    }
    for (source, expected) in [
        (wire::Preparation::Transient, None),
        (wire::Preparation::Refused(wire::Tag { tag: 7 }), Some(root::Preparation::Refused { tag: 7 })),
    ] {
        let row = source.clone();
        assert_eq!(translate::parts(None, None, Some(source)).preparation, expected, "{row:?}");
    }
}

#[test]
fn an_empty_workspace_has_no_items() {
    let mut assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    assignment.workspace.repositories = Box::new([]);
    assert_eq!(
        translate::items(
            &assignment,
            &fixtures::forge_table(&fixtures::forges()),
            &crate::forge::tokens::Tokens::empty(),
            &fixtures::wire_limits()
        ),
        Ok(None)
    );
}
#[test]
fn absent_parts_leave_the_roots_parts_empty() {
    assert_eq!(translate::parts(None, None, None), root::Parts::none());
}

#[test]
fn a_configured_identity_encodes_as_forgejos_kind() {
    let configured = fixtures::configured_engine().identities.into_iter().next().unwrap();
    let limits = fixtures::wire_limits();
    let bytes = translate::identity(&configured, &limits).unwrap();
    let value = wire::Identity::decode(&limits, &mut skein_lib::Reader::new(bytes.expose())).unwrap();
    let expected = wire::Identity {
        kind: wire::Kind::Forgejo(wire::Token { token: configured.token }),
        login: configured.login,
        name: configured.author.name,
        email: configured.author.email,
    };
    assert_eq!(value, expected);
}

#[test]
fn repositories_without_a_published_entry_carry_no_account() {
    for kind in [crate::settings::Kind::Forgejo, crate::settings::Kind::GitHub] {
        let mut forge = fixtures::forges().into_iter().next().unwrap();
        forge.kind = kind;
        let assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
        let items = translate::items(
            &assignment,
            &fixtures::forge_table(&[forge]),
            &crate::forge::tokens::Tokens::empty(),
            &fixtures::wire_limits(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(items.repositories.get(0).unwrap().account, None, "{kind:?}");
    }
}

#[test]
fn a_repositorys_account_reaches_the_workers_domain() {
    let assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    let limits = fixtures::wire_limits();
    let original = translate::items(
        &assignment,
        &fixtures::forge_table(&fixtures::forges()),
        &crate::forge::tokens::Tokens::empty(),
        &limits,
    )
    .unwrap()
    .unwrap();
    let mut expected = translate::workspace(Some(&original));
    expected.repositories[0].account = Some(19);
    let mut repositories = List::with_capacity(1);
    let repository = original.repositories.get(0).unwrap().clone();
    repositories.push(wire::Repository { account: Some(19), ..repository }).unwrap();
    let items = wire::Items {
        confined: original.confined,
        files: None,
        offer_answers: false,
        check_offer_way: false,
        read_goals: false,
        read_offer_wake: false,
        documents: None,
        repositories,
        rerun: None,
        hook_timeout_max_seconds: 3600,
    };
    let bytes = temper_protocol_worker_wire::items(&items);
    let decoded = wire::Items::decode(&limits, &mut skein_lib::Reader::new(&bytes)).unwrap();
    assert_eq!(translate::workspace(Some(&decoded)), expected);
}

#[test]
fn landing_comparison_roundtrips_and_read_only_access_strips_it() {
    let limits = fixtures::wire_limits();
    for writable in [false, true] {
        let mut repository = fixtures::repository(7, b"acme", b"shop");
        repository.landing = Some(b"main".as_slice().into());
        if !writable {
            repository.push = None;
        }
        let assignment = fixtures::assignment_with(repository);
        let items = translate::items(
            &assignment,
            &fixtures::forge_table(&fixtures::forges()),
            &crate::forge::tokens::Tokens::empty(),
            &limits,
        )
        .unwrap()
        .unwrap();
        let encoded = temper_protocol_worker_wire::items(&items);
        let decoded = wire::Items::decode(&limits, &mut skein_lib::Reader::new(&encoded)).expect("items roundtrip");
        let workspace = translate::workspace(Some(&decoded));
        match &workspace.repositories[0].access {
            temper_worker_domain::wire::Access::Writable { landing, .. } => {
                assert!(writable);
                assert_eq!(landing.as_deref(), Some(b"main".as_slice()));
            }
            temper_worker_domain::wire::Access::ReadOnly => assert!(!writable),
            temper_worker_domain::wire::Access::Prefixes { .. } => panic!("this run has one writable branch"),
            temper_worker_domain::wire::Access::CreateOnly { .. } => panic!("this run is not a publication job"),
        }
    }
}

#[test]
fn each_repository_keeps_its_own_saved_work_destination() {
    let mut run = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    let mut other = fixtures::repository(8, b"acme", b"other");
    other.save = Some(b"other/7/s7".as_slice().into());
    run.workspace.repositories = Box::new([run.workspace.repositories[0].clone(), other]);
    let items = translate::items(
        &run,
        &fixtures::forge_table(&fixtures::forges()),
        &crate::forge::tokens::Tokens::empty(),
        &fixtures::wire_limits(),
    )
    .unwrap()
    .unwrap();
    let workspace = translate::workspace(Some(&items));
    let saves = [workspace.repositories[0].save.as_deref(), workspace.repositories[1].save.as_deref()];
    assert_eq!(saves, [Some(b"temper/7/s7".as_slice()), Some(b"other/7/s7".as_slice())]);
}

#[test]
fn a_conflicted_preparation_reaches_the_engine_with_its_tag_and_head() {
    use temper_worker_domain::wire as worker;
    let source = worker::Preparation::Conflicted { tag: 7, head: [3; 32] };
    let resource = translate::preparation(&source).expect("permanent resource");
    let bytes = temper_protocol_worker_wire::preparation(&resource);
    let decoded = wire::Preparation::decode(&fixtures::wire_limits(), &mut skein_lib::Reader::new(&bytes)).unwrap();
    assert_eq!(
        translate::parts(None, None, Some(decoded)).preparation,
        Some(root::Preparation::Conflicted { tag: 7, head: [3; 32] })
    );
}

#[test]
fn a_merged_start_carries_its_branch_and_heads_in_order() {
    let limits = fixtures::wire_limits();
    let mut assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    assignment.workspace.repositories[0].start =
        root::ForgeStart::Merged { branch: b"main".as_slice().into(), heads: Box::new([[4; 32], [3; 32], [4; 32]]) };
    let items = translate::items(
        &assignment,
        &fixtures::forge_table(&fixtures::forges()),
        &crate::forge::tokens::Tokens::empty(),
        &limits,
    )
    .unwrap()
    .unwrap();
    let bytes = temper_protocol_worker_wire::items(&items);
    let decoded = wire::Items::decode(&limits, &mut skein_lib::Reader::new(&bytes)).unwrap();
    assert_eq!(
        translate::workspace(Some(&decoded)).repositories[0].start,
        temper_worker_domain::wire::Start::Merged {
            branch: b"main".as_slice().into(),
            heads: Box::new([[4; 32], [3; 32], [4; 32]])
        }
    );
}

#[test]
fn documents_assignment_reaches_the_worker_with_every_member() {
    use jig_domain_host::LinkDown;
    use jig_protocol_engine_workers::Event;
    use skein_lib::{Time, Token};
    use temper_worker_domain::wire::{CheckoutAddress, DocumentsItem, GitAddress};

    let settings = fixtures::engine();
    let encoding = fixtures::encoding(&settings);
    let mut forge = fixtures::forges().into_iter().next().unwrap();
    forge.kind = crate::settings::Kind::GitHub;
    forge.git = b"https://forge.example".as_slice().into();
    forge.git_program = Some(b"project-git".as_slice().into());
    let forges = fixtures::forge_table(&[forge]);
    let identity = fixtures::configured_engine().identities.into_iter().next().unwrap();
    let mut values = fixtures::values_with_identity(identity.number, b"test-credential");
    values.tokens = crate::forge::tokens::Tokens::new(&settings);
    values.tokens.keep(&identity, 1);
    values.tokens.forges.get_mut(&identity.forge).unwrap().made.push((b"acme".as_slice().into(), 41)).unwrap();

    for (writable, start) in [(true, None), (true, Some([7; 32])), (false, Some([9; 32]))] {
        let home = fixtures::repository(7, b"acme", b"shop");
        let mut run = fixtures::assignment_with(home.clone());
        let reference = b"refs/temper/7/d7".as_slice();
        run.workspace.documents = Some(Box::new(root::DocumentsItem {
            destination: None,
            tag: home.tag,
            name: b"documents-2".as_slice().into(),
            provider: home.provider,
            owner: home.owner,
            repository: home.name,
            identity: identity.number,
            reference: reference.into(),
            start,
            writable,
        }));
        if writable && start.is_none() {
            run.workspace.repositories = Box::new([]);
        }
        let Event::Down { down: LinkDown::Assign { assignment }, parts, .. } = crate::assignment::down(
            fixtures::fitted_assignment(run, &settings),
            &forges,
            &encoding,
            fixtures::assignment_limits(&settings),
            &values,
            Token::new(43),
            Time::ZERO,
        )
        .unwrap() else {
            panic!("run assignment and its workspace items");
        };
        let worker = crate::worker_route::items(&assignment, &parts, &encoding.limits).unwrap();
        assert_eq!(worker.repositories.len(), usize::from(!(writable && start.is_none())));
        assert_eq!(
            worker.documents,
            Some(DocumentsItem {
                destination: None,
                tag: home.tag,
                name: b"documents-2".as_slice().into(),
                address: CheckoutAddress::Resolved(GitAddress {
                    remote: b"https://forge.example/acme/shop.git".as_slice().into(),
                    git: Some(b"project-git".as_slice().into()),
                }),
                identity: identity.number,
                account: Some(41),
                reference: reference.into(),
                start,
                writable,
            })
        );
    }
}

#[test]
fn documents_save_reaches_the_engine_without_replacing_saved_repository_tags() {
    use jig_domain_host::{Ending, LinkUp, RunAnswer, Work};
    use skein_lib::Token;
    use temper_engine_domain_forge::{CopyDiagnostic, CopyLanding, CopyPushFailure, CopyPushReason};
    use temper_worker_domain::wire::{self as worker, Landing, PushDiagnostic, PushFailure, PushReason};
    let limits = fixtures::wire_limits();
    let token = Token::new(21);
    let detail = b"notes.txt: not a Markdown file";
    let answer = RunAnswer {
        bound: None,
        cut: Box::new([]),
        read: None,
        refused: Box::new([]),
        turns: 0,
        spent: 0,
        ending: Ending::Parked { work: Work { left: None, saved: Some(token) } },
    };
    for (outcome, expected) in [
        (Landing::Landed { commit: [7; 32] }, CopyLanding::Landed { commit: [7; 32] }),
        (
            Landing::Explained {
                failure: PushFailure {
                    repository: None,
                    reason: PushReason::Refused,
                    diagnostic: PushDiagnostic::new(detail, 0),
                },
            },
            CopyLanding::Explained(CopyPushFailure {
                repository: None,
                reason: CopyPushReason::Refused,
                diagnostic: CopyDiagnostic { output: detail.as_slice().into(), cut: 0 },
            }),
        ),
        (Landing::Moved, CopyLanding::Moved),
    ] {
        let work = worker::Work {
            unhanded: Box::new([]),
            unhanded_more: 0,
            documents: Some(Box::new(outcome)),
            landed: Box::new([]),
            replayed: Box::new([]),
            saved: None,
        };
        let parts = crate::worker_route::answer_parts(&answer, &work, None);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].token, token);
        let up = LinkUp::Answer { run: Token::new(7), attempt: Token::new(2), answer: answer.clone() };
        assert_eq!(
            crate::workers::parts(&up, &parts, &limits),
            Some(root::Parts { documents: Some(Box::new(expected)), ..root::Parts::none() })
        );
    }
}

#[test]
fn documents_admission_carries_all_edits_and_the_cut_patch_to_the_engine() {
    use temper_worker_domain::wire as worker;
    let branch = b"refs/temper/7/d7".as_slice();
    let patch = b"--- a/design.md\n+++ b/design.md\n@@ -1 +1 @@\n-Old\n+New\n".as_slice();
    let ask = worker::Ask::Admit {
        documents_parent: None,
        merge_base: None,
        finish_hook: false,
        claims: None,
        tag: 7,
        branch: branch.into(),
        expected: Some([2; 32]),
        commit: [3; 32],
        offer: None,
        rewind: false,
        documents: Some(worker::DocumentsChange {
            files: Box::new([
                worker::EditedDocument { name: b"added.md".as_slice().into(), edit: worker::DocumentEdit::Added },
                worker::EditedDocument { name: b"design.md".as_slice().into(), edit: worker::DocumentEdit::Changed },
                worker::EditedDocument { name: b"old.md".as_slice().into(), edit: worker::DocumentEdit::Removed },
            ]),
            patch: patch.into(),
            cut: 31,
        }),
    };
    let bytes = crate::worker_route::translate::ask(ask);
    let decoded = temper_engine_service::translate::ask(&bytes, &fixtures::wire_limits());
    assert_eq!(
        decoded,
        Some(root::wire::Ask::Admit {
            goals: root::wire::goals::Delivery::NotRead,
            documents_parent: None,
            merge_base: None,
            finish_hook: false,
            claims: None,
            tag: 7,
            branch: branch.into(),
            expected: Some([2; 32]),
            commit: [3; 32],
            copy: Box::default(),
            documents: Some(root::DocumentsChange {
                files: Box::new([
                    root::EditedDocument { name: b"added.md".as_slice().into(), edit: root::DocumentEdit::Added },
                    root::EditedDocument { name: b"design.md".as_slice().into(), edit: root::DocumentEdit::Changed },
                    root::EditedDocument { name: b"old.md".as_slice().into(), edit: root::DocumentEdit::Removed },
                ]),
                patch: patch.into(),
                cut: 31,
            }),
        })
    );
}

#[test]
fn a_trial_request_and_each_ending_cross_the_worker_wire() {
    use temper_worker_domain::wire as worker;

    let limits = fixtures::wire_limits();
    let source: Box<[u8]> = b"source with spaces".as_slice().into();
    let ids = Box::<[Box<[u8]>]>::from([b"-id".as_slice().into(), b"\xff another".as_slice().into()]);
    let request = root::wire::TrialRequest {
        project: 7,
        number: 39,
        claim: 3,
        source: source.clone(),
        ids: ids.clone(),
        trials: 5,
    };
    let spec = temper_engine_service::translate::trial_spec(&request, &limits).expect("engine writes trial spec");
    let spec = temper_worker_service::worker_route::job_spec(temper_worker_domain::tooling::TRIAL_KIND, &spec, &limits)
        .expect("worker reads trial spec");
    assert!(spec.command.is_empty());
    assert_eq!(
        spec.trial.as_deref(),
        Some(&worker::TrialRequest { project: 7, number: 39, claim: 3, source, ids, trials: 5 })
    );

    let log = Box::<[u8]>::from([b'x'; 2048]);
    let words = Box::<[u8]>::from([b'y'; 512]);
    for (on_worker, on_engine) in [
        (worker::TrialEnd::Done, root::wire::TrialEnd::Done),
        (worker::TrialEnd::Time, root::wire::TrialEnd::Time),
        (worker::TrialEnd::Failed { trial: 3, log: log.clone() }, root::wire::TrialEnd::Failed { trial: 3, log }),
        (worker::TrialEnd::Unrun { words: words.clone() }, root::wire::TrialEnd::Unrun { words }),
    ] {
        let bytes = temper_worker_service::worker_route::trial_result(
            &worker::TrialResult { passed: 2, cpu_ms: u64::from(u32::MAX) + 32, end: on_worker },
            &limits,
        )
        .expect("worker writes trial result");
        assert_eq!(
            temper_engine_service::translate::trial_result(&bytes, &limits),
            Some(root::wire::TrialResult { passed: 2, cpu_ms: u64::from(u32::MAX) + 32, end: on_engine })
        );
    }
}

#[test]
fn push_admission_carries_claims_and_exact_head_evidence_from_worker_to_engine() {
    use temper_worker_domain::wire as worker;

    let test = b"suite.findings::claimed".as_slice();
    let reverted = [19; 32];
    let bytes = crate::worker_route::translate::ask(worker::Ask::Admit {
        claims: Some(worker::AdmitClaims {
            lines: Box::new([
                worker::ClaimLine { finding: 41, test: None },
                worker::ClaimLine { finding: 41, test: Some(test.into()) },
            ]),
            reverts: Box::new([reverted]),
        }),
        tag: 7,
        branch: b"temper/7/c41".as_slice().into(),
        expected: None,
        commit: [3; 32],
        offer: None,
        rewind: false,
        documents: None,
        documents_parent: None,
        merge_base: Some([2; 32]),
        finish_hook: true,
    });
    let decoded = temper_engine_service::translate::ask(&bytes, &fixtures::wire_limits());
    let Some(root::wire::Ask::Admit { claims, merge_base, finish_hook, .. }) = decoded else {
        panic!("expected Admit: {decoded:?}")
    };
    assert_eq!(merge_base, Some([2; 32]));
    assert!(finish_hook);
    assert_eq!(
        claims,
        Some(Box::new(root::wire::AdmitClaims {
            lines: Box::new([
                root::wire::ClaimLine { finding: 41, test: None },
                root::wire::ClaimLine { finding: 41, test: Some(test.into()) },
            ]),
            reverts: Box::new([reverted]),
        }))
    );
}
