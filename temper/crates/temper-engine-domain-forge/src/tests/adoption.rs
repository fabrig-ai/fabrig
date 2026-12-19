//! Core admission and the bounded retained application outcome.
use super::*;
use jig_domain_contract as contract;
use jig_domain_people as people;
use skein_lib::List;

#[test]
fn writer_readoption_needs_collaborator_access_and_retries_as_admin() {
    use skein_forge::api;
    let mut d = domain();
    let writer = adopted();
    outputs(&mut d, Event::Restore { record: Stored::Forge(records::record(1)) });
    outputs(&mut d, Event::Restore { record: Stored::Repository(writer.clone()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    d.writers.insert(1, 17).expect("fixture writer differs from the link's user");
    let human = api::Collaborator { user: 42, permission: api::Permission::Admin };
    let bot = api::Collaborator { user: 17, permission: api::Permission::Write };
    for (key, link, permission, protection, collaborators) in [
        (4, None, api::Permission::Write, Err(api::Error::Forbidden), Err(api::Error::Forbidden)),
        (
            5,
            None,
            api::Permission::Admin,
            Ok(api::Answer::Protection(None)),
            Ok(api::Answer::Collaborators { collaborators: Box::new([human.clone(), bot.clone()]), more: false }),
        ),
        (
            6,
            Some(Link { user: 7, person: 31 }),
            api::Permission::Admin,
            Ok(api::Answer::Protection(None)),
            Ok(api::Answer::Collaborators {
                collaborators: Box::new([
                    human.clone(),
                    bot.clone(),
                    api::Collaborator { user: 7, permission: api::Permission::Admin },
                ]),
                more: false,
            }),
        ),
    ] {
        d.records.get_mut(&1).expect("restored forge").person = link;
        fixtures::begin_adoption(&mut d, Token::new(key), fixtures::adoption());
        for answer in [
            Ok(api::Answer::Permission(api::UserPermission { user: 1, login: Box::new([]), permission })),
            Ok(api::Answer::Settings(writer.settings.clone())),
            protection,
        ] {
            fixtures::answer_next(&mut d, answer);
        }
        let requests = fixtures::answer_next(&mut d, collaborators);
        if permission == api::Permission::Write {
            let Some(Request::Adopted { result: Err(api::Error::Forbidden), .. }) = requests.last() else {
                panic!("forbidden collaborators must refuse re-adoption even after write permission");
            };
            assert_eq!(d.repository(REPO), Some(&writer), "failed re-adoption keeps the writer");
            assert_eq!(d.home(writer.project), Some(&writer), "failed re-adoption keeps the home");
            for request in &requests {
                if let Request::Save { record: Stored::Repository(_), .. } = request {
                    panic!("failed re-adoption must not save a repository");
                }
            }
        } else {
            let Some(Request::Adopted { result: Ok(value), .. }) = requests.last() else {
                panic!("repository admin can import the human on re-adoption");
            };
            assert_eq!(value.collaborators.as_ref(), core::slice::from_ref(&human), "adoption {key}");
            assert_eq!(&value.repository, &writer);
            fixtures::workflows_absent(&mut d);
        }
        let outcome = if permission == api::Permission::Write {
            people::Outcome::refused(people::Refusal::Unknown)
        } else {
            people::Outcome::Adopted { project: writer.project }
        };
        outputs(&mut d, Event::ApplicationAnswered { request: Token::new(key), outcome });
    }
}

#[test]
fn adopting_seeds_no_person_linked_user() {
    use skein_forge::api;
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Forge(records::record(1)) });
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(
        &mut d,
        Event::Restore { record: Stored::PersonLink(PersonLink { forge: 1, person: 4, user: 42, at: 11 }) },
    );
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    fixtures::begin_adoption(&mut d, Token::new(4), fixtures::adoption());
    for answer in [
        api::Answer::Permission(api::UserPermission {
            user: 1,
            login: Box::new([]),
            permission: api::Permission::Admin,
        }),
        api::Answer::Settings(adopted().settings),
        api::Answer::Protection(None),
    ] {
        fixtures::answer_next(&mut d, Ok(answer));
    }
    let stranger = api::Collaborator { user: 43, permission: api::Permission::Write };
    let out = fixtures::answer_next(
        &mut d,
        Ok(api::Answer::Collaborators {
            collaborators: Box::new([
                api::Collaborator { user: 42, permission: api::Permission::Admin },
                stranger.clone(),
            ]),
            more: false,
        }),
    );
    let Some(Request::Adopted { result: Ok(adoption), .. }) = out.last() else { panic!("adopted: {out:?}") };
    assert_eq!(adoption.collaborators.as_ref(), &[stranger]);
}

#[test]
fn context_beside_a_writer_preserves_its_home_and_readoption() {
    use skein_forge::api;
    let mut d = domain();
    let writer = adopted();
    outputs(&mut d, Event::Restore { record: Stored::Repository(writer.clone()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);

    let mut context = fixtures::adoption();
    context.project += 1;
    context.role = Role::Context;
    context.home = false;
    fixtures::begin_adoption(&mut d, Token::new(4), context);
    for answer in [
        api::Answer::Permission(api::UserPermission {
            user: 1,
            login: Box::from(b"".as_slice()),
            permission: api::Permission::Read,
        }),
        api::Answer::Settings(writer.settings.clone()),
        api::Answer::Protection(None),
    ] {
        fixtures::answer_next(&mut d, Ok(answer));
    }
    let requests =
        fixtures::answer_next(&mut d, Ok(api::Answer::Collaborators { collaborators: Box::new([]), more: false }));
    let [.., Request::Adopted { result: Ok(value), .. }] = requests.as_ref() else { panic!("context adopted") };
    assert_eq!(value.repository.role, Role::Context);
    assert_eq!(value.repository.project, writer.project + 1);
    assert!(value.repository.kinds.read && !value.repository.kinds.push && !value.repository.home);
    let mut shared = writer.clone();
    shared.contexts = Box::new([writer.project + 1]);
    assert!(requests.contains(&Request::Save {
        record: Stored::Repository(shared.clone()),
        release: None,
        read_afresh: None,
    }));
    assert_eq!(d.repository(REPO), Some(&shared));
    assert_eq!(d.home(writer.project), Some(&shared));
    assert_context_view(&d, writer.project + 1);
    assert_eq!(d.readable_repositories(writer.project).as_ref(), core::slice::from_ref(&shared));
    assert_eq!(d.repository_tag(writer.project, tag(1, 2)), Some(shared.clone()));
    assert!(d.context_repositories(writer.project, 2).unwrap().is_empty());
    let mut restarted = domain();
    outputs(&mut restarted, Event::Restore { record: Stored::Repository(shared) });
    outputs(&mut restarted, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut restarted, Event::CatchUp);

    assert_context_view(&restarted, writer.project + 1);
    let again = adopt_context(&mut d, writer.project + 1, 6);
    for request in &again {
        assert!(!matches!(request, Request::Save { record: Stored::Repository(_), .. }));
    }
    assert_eq!(d.repository(REPO).unwrap().contexts.as_ref(), &[writer.project + 1]);

    fixtures::begin_adoption(&mut d, Token::new(5), fixtures::adoption());
    for answer in [
        api::Answer::Permission(api::UserPermission {
            user: 1,
            login: Box::from(b"".as_slice()),
            permission: api::Permission::Write,
        }),
        api::Answer::Settings(writer.settings),
        api::Answer::Protection(None),
    ] {
        fixtures::answer_next(&mut d, Ok(answer));
    }
    let requests =
        fixtures::answer_next(&mut d, Ok(api::Answer::Collaborators { collaborators: Box::new([]), more: false }));
    let Some(Request::Adopted { result: Ok(_), .. }) = requests.last() else { panic!("writer re-adopts") };
    let home = d.home(writer.project).expect("writer keeps its home");
    assert_eq!(home.role, Role::Owned);
    assert!(home.kinds.push);
    assert_context_view(&d, writer.project + 1);
}

fn assert_context_view(d: &Domain, project: u32) {
    let row = d.repository_tag(project, tag(1, 2)).expect("context resolves a repository tag");
    assert_eq!(row.project, project);
    assert_eq!(row.role, Role::Context);
    assert!(!row.home);
    assert_eq!(
        row.kinds,
        Kinds {
            read: true,
            push: false,
            open: false,
            land: false,
            review: false,
            status: false,
            comment: false,
            issue: false,
            branch: false,
        }
    );
    assert_eq!(d.readable_repositories(project).as_ref(), core::slice::from_ref(&row));
    assert_eq!(d.context_repositories(project, 2).unwrap().as_ref(), &[REPO]);
    assert!(d.writable_repositories(project).is_empty());
    assert!(d.home(project).is_none());
    let item = d
        .workspace_item(items::Seed {
            project,
            modify: true,
            task: 9,
            parent: None,
            repository: REPO,
            run_branch: b"temper/9/r9".as_slice().into(),
            saved_branch: None,
        })
        .expect("context checkout");
    assert!(item.push.is_none() && item.landing.is_none() && !item.delivers);
    assert_eq!(item.start, items::Start::Base(b"main".as_slice().into()));
}

fn adopt_context(d: &mut Domain, project: u32, key: u64) -> Box<[Request]> {
    let mut request = fixtures::adoption();
    request.project = project;
    request.role = Role::Context;
    request.home = false;
    let settings = adopted().settings;
    let mut out = Queue::uncapped();
    crate::adoption::making_asked(d, &env(), Token::new(key), request, REPO, &mut out);
    for answer in [
        skein_forge::api::Answer::Permission(skein_forge::api::UserPermission {
            user: 1,
            login: Box::new([]),
            permission: skein_forge::api::Permission::Read,
        }),
        skein_forge::api::Answer::Settings(settings),
        skein_forge::api::Answer::Protection(None),
    ] {
        fixtures::answer_next(d, Ok(answer));
    }
    let requests = fixtures::answer_next(
        d,
        Ok(skein_forge::api::Answer::Collaborators { collaborators: Box::new([]), more: false }),
    );
    if d.repository(REPO).unwrap().project == project {
        fixtures::workflows_absent(d);
    }
    requests
}

#[test]
fn context_projects_are_bounded_including_the_first_context_and_readoption_is_free() {
    for writer in [true, false] {
        let mut d = domain();
        let mut row = adopted();
        if !writer {
            row.role = Role::Context;
            row.home = false;
        }
        outputs(&mut d, Event::Restore { record: Stored::Repository(row.clone()) });
        outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
        outputs(&mut d, Event::CatchUp);

        let first = if writer { 6 } else { 5 };
        for project in (first..).take(usize::try_from(LIMITS.judge_projects).unwrap()) {
            let requests = adopt_context(&mut d, project, u64::from(project) + 10);
            assert!(matches!(requests.last(), Some(Request::Adopted { result: Ok(_), .. })));
        }
        let requests = adopt_context(&mut d, first, 40);
        assert!(matches!(requests.last(), Some(Request::Adopted { result: Ok(_), .. })));
        let mut request = fixtures::adoption();
        request.project = first + LIMITS.judge_projects;
        request.role = Role::Context;
        request.home = false;
        let refused = fixtures::begin_adoption(&mut d, Token::new(41), request);
        assert!(
            matches!(refused.last(), Some(Request::Adopted { result: Err(skein_forge::api::Error::TooLarge(excess)), .. })
            if *excess == skein_forge::api::Excess::exact(skein_forge::api::Bound::Forge,
                u64::from(LIMITS.judge_projects), u64::from(LIMITS.judge_projects + 1)))
        );
        outputs(
            &mut d,
            Event::ApplicationAnswered {
                request: Token::new(41),
                outcome: people::Outcome::refused(people::Refusal::Unknown),
            },
        );
        assert_eq!(
            d.application_outcome(Token::new(41)),
            Some(&ApplicationOutcome::ForgeRefused(AdoptionRefusal::TooLarge))
        );
        assert!(ready(&mut d).is_empty(), "one past the bound reaches no permission read");
        assert_eq!(d.repository(REPO).unwrap().project, row.project);
    }
}

#[test]
fn releasing_a_context_project_saves_the_writer_without_its_context() {
    let mut d = domain();
    let mut row = adopted();
    row.contexts = Box::new([6, 7]);
    outputs(&mut d, Event::Restore { record: Stored::Repository(row) });
    let mut out = Queue::uncapped();
    crate::adoption::release(&mut d, &env(), 6, &mut out);
    let mut expected = adopted();
    expected.contexts = Box::new([7]);
    assert_eq!(d.repository(REPO), Some(&expected));
    assert_eq!(d.repository_tag(6, tag(1, 2)), None);
    assert_context_view(&d, 7);
    let mut saved = false;
    for request in &out {
        saved |= *request
            == Request::Save { record: Stored::Repository(expected.clone()), release: None, read_afresh: None };
        assert!(!matches!(request, Request::Erase { key: Key::Repository(_) | Key::Client(_), .. }));
    }
    assert!(saved);
    crate::adoption::release(&mut d, &env(), 5, &mut out);
    assert!(d.repository(REPO).is_none(), "the writer's release drops its contexts too");
    let mut context_only = adopted();
    context_only.role = Role::Context;
    context_only.home = false;
    context_only.contexts = Box::new([7]);
    outputs(&mut d, Event::Restore { record: Stored::Repository(context_only) });
    crate::adoption::release(&mut d, &env(), 5, &mut out);
    assert_eq!(d.repository(REPO).unwrap().project, 7, "a context-only row stays for the remaining adopter");
    assert_context_view(&d, 7);
}

#[test]
fn ending_a_forge_drops_contexts_but_keeps_the_named_writer_row() {
    let mut d = domain();
    let mut shared = adopted();
    shared.contexts = Box::new([6]);
    outputs(&mut d, Event::Restore { record: Stored::Forge(records::record(1)) });
    outputs(&mut d, Event::Restore { record: Stored::Repository(shared) });
    outputs(&mut d, Event::Restore { record: Stored::Names { task: 7, resources: Box::new([branch()]) } });
    let mut out = Queue::uncapped();
    assert!(crate::removal::begin(&mut d, 1, &mut out));
    assert_eq!(d.repository(REPO), Some(&adopted()));
    assert_eq!(d.repository_tag(6, tag(1, 2)), None);
    assert_eq!(d.repository_tag(5, tag(1, 2)), Some(adopted()));
    assert!(d.readable_repositories(6).is_empty());
    assert!(d.context_repositories(6, 2).unwrap().is_empty());
    let mut saved = false;
    for request in &out {
        saved |= matches!(request, Request::Save { record: Stored::Repository(row), .. } if row.contexts.is_empty());
    }
    assert!(saved);
}

#[test]
fn restored_context_projects_fit_the_configured_bound_including_the_first_context() {
    for first_context in [false, true] {
        for extra in [0, 1] {
            let mut d = domain();
            let mut row = adopted();
            if first_context {
                row.role = Role::Context;
                row.home = false;
            }
            let count = LIMITS.judge_projects + extra - u32::from(first_context);
            let mut contexts = List::with_capacity(count);
            for project in 6..6 + count {
                contexts.push(project).unwrap();
            }
            row.contexts = contexts.into_boxed();
            outputs(&mut d, Event::Restore { record: Stored::Repository(row.clone()) });
            if extra == 0 {
                assert_eq!(d.restore_fit_failure(), None);
                assert_eq!(d.repository(REPO), Some(&row));
            } else {
                assert_eq!(
                    d.restore_fit_failure(),
                    Some(&RestoreFit {
                        family: Some(RecordKind::Repository),
                        set: RestoreSet::ContextProjects,
                        held: u64::from(LIMITS.judge_projects + 1),
                        additional: 0,
                        limit: u64::from(LIMITS.judge_projects),
                    })
                );
                assert!(d.repository(REPO).is_none());
            }
        }
    }
}

#[test]
fn an_adoption_refuses_a_prefix_whose_branches_exceed_authority_segments_before_a_call() {
    let mut d = domain();
    let mut adoption = fixtures::adoption();
    adoption.prefix = Box::from(b"temper/live-x/".as_slice());
    outputs(
        &mut d,
        Event::Application {
            role: None,
            carried: None,
            request: Token::new(4),
            token: Token::new(9),
            retention: Duration::from_secs(60),
            ask: Ask::Adopt(adoption),
        },
    );
    assert_eq!(
        d.application_outcome(Token::new(9)),
        Some(&ApplicationOutcome::ForgeRefused(AdoptionRefusal::TooLarge))
    );
    assert!(ready(&mut d).is_empty(), "no forge read for a prefix that cannot fit");
}

#[test]
fn an_adoption_accepts_a_prefix_whose_branches_fit_authority_segments() {
    use skein_forge::api;
    let mut d = domain();
    fixtures::begin_adoption(&mut d, Token::new(4), fixtures::adoption());
    for answer in [
        api::Answer::Permission(api::UserPermission {
            user: 1,
            login: Box::from(b"".as_slice()),
            permission: api::Permission::Write,
        }),
        api::Answer::Branches(Box::new([])),
        api::Answer::Settings(adopted().settings),
        api::Answer::Protection(None),
    ] {
        fixtures::answer_next(&mut d, Ok(answer));
    }
    let requests =
        fixtures::answer_next(&mut d, Ok(api::Answer::Collaborators { collaborators: Box::new([]), more: false }));
    let [.., Request::Adopted { result: Ok(value), .. }] = requests.as_ref() else { panic!("adoption accepted") };
    assert_eq!(value.repository.prefix.as_ref(), b"temper/");
}

#[test]
fn an_adoption_keeps_its_landing_apart_from_the_default_branch() {
    use skein_forge::api;
    let mut d = domain();
    let mut adoption = fixtures::adoption();
    adoption.landing = b"staging".as_slice().into();
    fixtures::begin_adoption(&mut d, Token::new(4), adoption);
    for answer in [
        api::Answer::Permission(api::UserPermission {
            user: 1,
            login: Box::new([]),
            permission: api::Permission::Write,
        }),
        api::Answer::Branches(Box::new([])),
        api::Answer::Settings(adopted().settings),
    ] {
        fixtures::answer_next(&mut d, Ok(answer));
    }
    let (call, op) = fixtures::next_call(&mut d);
    assert_eq!(op, api::Op::Read(api::Read::Protection { branch: b"staging".as_slice().into() }));
    fixtures::answer(&mut d, call, Ok(api::Answer::Protection(None)));
    let requests =
        fixtures::answer_next(&mut d, Ok(api::Answer::Collaborators { collaborators: Box::new([]), more: false }));
    let [.., Request::Adopted { result: Ok(value), .. }] = requests.as_ref() else { panic!("adoption accepted") };
    assert_eq!(value.repository.landing.as_ref(), b"staging");
    assert_eq!(value.repository.settings.default_branch.as_ref(), b"main");
    let mut saved = None;
    for request in &requests {
        if let Request::Save { record: Stored::Repository(row), .. } = request {
            saved = Some(row);
        }
    }
    let saved = saved.expect("adopted repository saved");
    assert_eq!(saved.landing.as_ref(), b"staging");
    assert_eq!(saved.settings.default_branch.as_ref(), b"main");
    outputs(
        &mut d,
        Event::ApplicationAnswered {
            request: Token::new(4),
            outcome: people::Outcome::Adopted { project: saved.project },
        },
    );
    let Some(ApplicationOutcome::Adopted(outcome)) = d.application_outcome(Token::new(4)) else {
        panic!("adopted outcome")
    };
    assert_eq!(outcome.landing.as_ref(), b"staging");
}

#[test]
fn an_adoption_answers_what_temper_may_do_with_the_repository() {
    use skein_forge::api;
    let all = Kinds {
        read: true,
        push: true,
        open: true,
        land: true,
        review: true,
        status: true,
        comment: true,
        issue: true,
        branch: true,
    };
    for (permission, merges, kinds) in [
        (api::Permission::Write, true, all),
        (api::Permission::Admin, true, all),
        (api::Permission::Write, false, Kinds { land: false, ..all }),
    ] {
        let mut d = domain();
        fixtures::begin_adoption(&mut d, Token::new(4), fixtures::adoption());
        let mut settings = adopted().settings;
        settings.merge = merges;
        settings.squash = false;
        settings.rebase = false;
        for answer in [
            api::Answer::Permission(api::UserPermission { user: 1, login: Box::new([]), permission }),
            api::Answer::Branches(Box::new([])),
            api::Answer::Settings(settings),
            api::Answer::Protection(None),
        ] {
            fixtures::answer_next(&mut d, Ok(answer));
        }
        let requests =
            fixtures::answer_next(&mut d, Ok(api::Answer::Collaborators { collaborators: Box::new([]), more: false }));
        let Some(Request::Adopted { result: Ok(value), .. }) = requests.last() else { panic!("adopted: {requests:?}") };
        let project = value.repository.project;
        outputs(
            &mut d,
            Event::ApplicationAnswered { request: Token::new(4), outcome: people::Outcome::Adopted { project } },
        );
        assert_eq!(
            d.application_outcome(Token::new(4)),
            Some(&ApplicationOutcome::Adopted(AdoptedRepository {
                landing: b"main".as_slice().into(),
                repository: REPO,
                owner: b"org".as_slice().into(),
                name: b"repo".as_slice().into(),
                role: Role::Owned,
                home: true,
                kinds,
                protection: Protection::Absent,
            })),
            "{permission:?}, merging {merges}"
        );
    }
}

#[test]
fn an_adoption_the_forge_will_not_read_is_refused_as_the_forge_says() {
    use skein_forge::api::Error;
    for (error, why) in [
        (Error::Forbidden, AdoptionRefusal::NoAccess),
        (Error::Missing, AdoptionRefusal::NotFound),
        (Error::NotInstalled, AdoptionRefusal::NotInstalled),
    ] {
        let mut d = domain();
        fixtures::begin_adoption(&mut d, Token::new(4), fixtures::adoption());
        let requests = fixtures::answer_next(&mut d, Err(error));
        let Some(Request::Adopted { result: Err(held), .. }) = requests.last() else {
            panic!("the refused read ends the adoption: {requests:?}")
        };
        assert_eq!(*held, error);
        outputs(
            &mut d,
            Event::ApplicationAnswered {
                request: Token::new(4),
                outcome: people::Outcome::refused(people::Refusal::Unknown),
            },
        );
        assert_eq!(d.application_outcome(Token::new(4)), Some(&ApplicationOutcome::ForgeRefused(why)), "{error:?}");
        assert!(d.repository(REPO).is_none());
    }
}

#[test]
fn an_adoption_locates_its_repository_before_any_other_read() {
    let mut d = domain();
    d.configured.get_mut(&1).unwrap().mode = Mode::Connected;
    outputs(
        &mut d,
        Event::Application {
            role: None,
            carried: None,
            request: Token::new(4),
            token: Token::new(9),
            retention: Duration::from_secs(60),
            ask: Ask::Adopt(fixtures::adoption()),
        },
    );
    let sent = ready(&mut d);
    let [Request::Call { repository, op, .. }] = sent.as_ref() else { panic!("one locate call") };
    assert_eq!(*repository, skein_forge::api::Repository { forge: 1, repository: 0 });
    assert_eq!(
        *op,
        skein_forge::api::Op::Read(skein_forge::api::Read::Locate {
            owner: Box::from(&b"org"[..]),
            name: Box::from(&b"repo"[..]),
        })
    );
}

#[test]
fn an_adoption_refuses_fields_outside_its_bounds_before_a_call() {
    for field in 0_u8..5 {
        for bytes in [&[][..], &[b'a'; 129][..]] {
            let mut d = domain();
            let mut request = fixtures::adoption();
            match field {
                0 => request.host = bytes.into(),
                1 => request.owner = bytes.into(),
                2 => request.name = bytes.into(),
                3 => request.prefix = bytes.into(),
                4 => request.landing = bytes.into(),
                _ => panic!("field"),
            }
            outputs(
                &mut d,
                Event::Application {
                    role: None,
                    carried: None,
                    request: Token::new(4),
                    token: Token::new(9),
                    retention: Duration::from_secs(60),
                    ask: Ask::Adopt(request),
                },
            );
            assert_eq!(
                d.application_outcome(Token::new(9)),
                Some(&ApplicationOutcome::ForgeRefused(AdoptionRefusal::TooLarge)),
                "field {field}"
            );
            assert!(ready(&mut d).is_empty());
        }
    }
}

#[test]
fn a_core_refusal_is_kept_as_jigs_refusal() {
    let mut d = domain();
    outputs(
        &mut d,
        Event::Application {
            role: None,
            carried: None,
            request: Token::new(4),
            token: Token::new(9),
            retention: Duration::from_secs(60),
            ask: Ask::Adopt(fixtures::adoption()),
        },
    );
    let requests = outputs(
        &mut d,
        Event::ApplicationAnswered {
            request: Token::new(4),
            outcome: people::Outcome::refused(people::Refusal::Unknown),
        },
    );
    assert!(requests.contains(&Request::ApplicationDone { request: Token::new(4), token: Token::new(9) }));
    assert_eq!(d.application_outcome(Token::new(9)), Some(&ApplicationOutcome::CoreRefused(people::Refusal::Unknown)));
}

#[test]
fn a_full_outcome_table_drops_the_oldest_answer_for_the_application() {
    let mut d = domain();
    for index in 1..=LIMITS.applications {
        let request = Token::new(u64::from(index));
        outputs(
            &mut d,
            Event::Application {
                role: None,
                carried: None,
                request,
                token: request,
                retention: Duration::from_secs(60),
                ask: Ask::Adopt(fixtures::adoption()),
            },
        );
        outputs(
            &mut d,
            Event::ApplicationAnswered { request, outcome: people::Outcome::refused(people::Refusal::Unknown) },
        );
    }
    let requests = outputs(
        &mut d,
        Event::Application {
            role: None,
            carried: None,
            request: Token::new(99),
            token: Token::new(99),
            retention: Duration::from_secs(60),
            ask: Ask::Adopt(fixtures::adoption()),
        },
    );
    assert!(requests.contains(&Request::Erase { key: Key::Application(1) }));
    assert!(!requests.contains(&Request::ApplicationAgain { request: Token::new(99), why: people::Again::Busy }));
    assert_eq!(d.application_outcome(Token::new(1)), None);
    let requests = outputs(
        &mut d,
        Event::ApplicationAnswered {
            request: Token::new(99),
            outcome: people::Outcome::refused(people::Refusal::Unknown),
        },
    );
    assert!(requests.contains(&Request::ApplicationDone { request: Token::new(99), token: Token::new(99) }));
    assert_eq!(d.application_outcome(Token::new(99)), Some(&ApplicationOutcome::CoreRefused(people::Refusal::Unknown)));
}

#[test]
fn a_kept_outcome_is_saved_with_the_end_of_its_retention() {
    let mut d = domain();
    let mut adoption = fixtures::adoption();
    adoption.forge = 9;
    let requests = outputs(
        &mut d,
        Event::Application {
            role: None,
            carried: None,
            request: Token::new(4),
            token: Token::new(9),
            retention: Duration::from_secs(60),
            ask: Ask::Adopt(adoption),
        },
    );
    let row = Stored::Application {
        token: 9,
        until: Wall::from_nanos(160_000_000_000),
        outcome: ApplicationOutcome::ForgeRefused(AdoptionRefusal::NoSuchForge),
    };
    assert!(requests.contains(&Request::Save { record: row, release: None, read_afresh: None }));
    assert!(requests.contains(&Request::ApplicationDone { request: Token::new(4), token: Token::new(9) }));
}

#[test]
fn an_outcome_past_its_retention_is_erased_at_the_next_application() {
    let mut d = domain();
    let outcome = ApplicationOutcome::CoreRefused(people::Refusal::Unknown);
    outputs(&mut d, Event::Restore { record: Stored::Application { token: 9, until: env().wall, outcome } });
    let requests = outputs(
        &mut d,
        Event::Application {
            role: None,
            carried: None,
            request: Token::new(4),
            token: Token::new(10),
            retention: Duration::from_secs(60),
            ask: Ask::Adopt(fixtures::adoption()),
        },
    );
    assert!(requests.contains(&Request::Erase { key: Key::Application(9) }));
    assert_eq!(d.application_outcome(Token::new(9)), None);
}

#[test]
fn not_installed_is_a_terminal_application_refusal_rather_than_a_retry() {
    let mut d = domain();
    d.configured.get_mut(&1).unwrap().mode = Mode::Connected;
    outputs(
        &mut d,
        Event::Application {
            role: None,
            carried: None,
            request: Token::new(4),
            token: Token::new(9),
            retention: Duration::from_secs(60),
            ask: Ask::Adopt(fixtures::adoption()),
        },
    );
    let sent = ready(&mut d);
    let [Request::Call { call, .. }] = sent.as_ref() else { panic!("locate call") };
    let requests = outputs(
        &mut d,
        Event::Client(skein_forge_client::Event::Answered {
            call: *call,
            cost: 0,
            free: 0,
            rate: None,
            result: Err(skein_forge::api::Error::NotInstalled),
        }),
    );
    assert!(requests.contains(&Request::ApplicationDone { request: Token::new(4), token: Token::new(9) }));
    assert_eq!(
        d.application_outcome(Token::new(9)),
        Some(&ApplicationOutcome::ForgeRefused(AdoptionRefusal::NotInstalled))
    );
    assert!(d.adoptions.is_empty(), "nothing is adopted");
}

#[test]
fn a_configured_forge_without_a_writer_refuses_adoption_before_any_read() {
    let mut d = Domain::new(
        &LIMITS,
        4,
        Config { push: None, namespace: Box::from(b"test".as_slice()), writers: Box::new([]) },
        &[GitIdentity { forge: 1, credential: 1 }],
        &configured(),
        false,
    )
    .unwrap();
    outputs(
        &mut d,
        Event::Application {
            role: None,
            carried: None,
            request: Token::new(4),
            token: Token::new(9),
            retention: Duration::from_secs(60),
            ask: Ask::Adopt(fixtures::adoption()),
        },
    );
    assert_eq!(
        d.application_outcome(Token::new(9)),
        Some(&ApplicationOutcome::ForgeRefused(AdoptionRefusal::Unreachable))
    );
    assert!(ready(&mut d).is_empty(), "no Locate before Connected");
}
#[test]
fn a_stopped_forge_keeps_its_writer_but_refuses_adoption_before_a_read() {
    let mut d = domain();
    outputs(
        &mut d,
        Event::Connection { forge: 1, state: Connection::Stopped { reason: Box::from(b"key refused".as_slice()) } },
    );
    outputs(
        &mut d,
        Event::Application {
            role: None,
            carried: None,
            request: Token::new(4),
            token: Token::new(9),
            retention: Duration::from_secs(60),
            ask: Ask::Adopt(fixtures::adoption()),
        },
    );
    assert_eq!(
        d.application_outcome(Token::new(9)),
        Some(&ApplicationOutcome::ForgeRefused(AdoptionRefusal::Unreachable))
    );
    assert_eq!(d.writers.get(&1), Some(&7));
    assert!(ready(&mut d).is_empty());
}

#[test]
fn each_admission_conflict_keeps_its_own_reason() {
    for why in [AdoptionRefusal::AnotherProject, AdoptionRefusal::HomeHeld, AdoptionRefusal::PrefixOccupied] {
        let mut d = domain();
        if why != AdoptionRefusal::PrefixOccupied {
            let mut row = adopted();
            if why == AdoptionRefusal::AnotherProject {
                row.project += 1;
            } else {
                row.provider.repository += 1;
            }
            outputs(&mut d, Event::Restore { record: Stored::Repository(row) });
            outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
            outputs(&mut d, Event::CatchUp);
        }
        let request = Token::new(4);
        let mut requests = fixtures::begin_adoption(&mut d, request, fixtures::adoption());
        if why == AdoptionRefusal::PrefixOccupied {
            fixtures::answer_next(
                &mut d,
                Ok(skein_forge::api::Answer::Permission(skein_forge::api::UserPermission {
                    user: 1,
                    login: Box::from(b"".as_slice()),
                    permission: skein_forge::api::Permission::Write,
                })),
            );
            requests = fixtures::answer_next(
                &mut d,
                Ok(skein_forge::api::Answer::Branches(Box::new([Box::from(b"temper/foreign".as_slice())]))),
            );
        }
        assert!(
            requests.contains(&Request::Adopted { reply_to: request, result: Err(skein_forge::api::Error::Refused) }),
            "{why:?}"
        );
        let requests = outputs(
            &mut d,
            Event::ApplicationAnswered { request, outcome: people::Outcome::refused(people::Refusal::Unknown) },
        );
        let outcome = ApplicationOutcome::ForgeRefused(why);
        assert_eq!(d.application_outcome(request), Some(&outcome));
        assert!(requests.contains(&Request::Save {
            record: Stored::Application { token: request.raw(), until: Wall::from_nanos(160_000_000_000), outcome },
            release: None,
            read_afresh: None
        }));
        assert!(requests.contains(&Request::ApplicationDone { request, token: request }));
    }
}

#[test]
fn thirty_two_adoptions_are_answered_during_retention() {
    let limits = Limits { applications: 32, ..LIMITS };
    let env = Env { limits, ..env() };
    let mut d = Domain::new(
        &limits,
        4,
        Config {
            push: None,
            namespace: Box::from(b"test".as_slice()),
            writers: Box::new([skein_forge_client::Writer { forge: 1, author: 7 }]),
        },
        &[GitIdentity { forge: 1, credential: 1 }],
        &configured(),
        false,
    )
    .expect("valid connector");
    let mut out = Queue::uncapped();
    for number in 1..=32 {
        let request = Token::new(number);
        let mut adoption = fixtures::adoption();
        adoption.forge = 9;
        step(
            &mut d,
            &env,
            Event::Application {
                role: None,
                carried: None,
                request,
                token: request,
                retention: Duration::from_secs(86400),
                ask: Ask::Adopt(adoption),
            },
            &mut out,
        );
        let mut done = false;
        while let Some(output) = out.pop() {
            if output == (Request::ApplicationDone { request, token: request }) {
                done = true;
            }
        }
        assert!(done, "adoption {number}, including fifth and 32nd, must answer");
        assert_eq!(
            d.application_outcome(request),
            Some(&ApplicationOutcome::ForgeRefused(AdoptionRefusal::NoSuchForge))
        );
    }
    assert_eq!(
        d.application_outcome(Token::new(1)),
        Some(&ApplicationOutcome::ForgeRefused(AdoptionRefusal::NoSuchForge)),
        "earlier answers remain retained"
    );
    let request = Token::new(33);
    step(
        &mut d,
        &env,
        Event::Application {
            role: None,
            carried: None,
            request,
            token: request,
            retention: Duration::from_secs(86400),
            ask: Ask::Adopt(fixtures::adoption()),
        },
        &mut out,
    );
    assert_eq!(out.pop(), Some(Request::Erase { key: Key::Application(1) }));
    while let Some(output) = out.pop() {
        assert_ne!(output, Request::ApplicationAgain { request, why: people::Again::Busy });
    }
    assert_eq!(d.application_outcome(Token::new(1)), None);
    step(
        &mut d,
        &env,
        Event::ApplicationAnswered { request, outcome: people::Outcome::refused(people::Refusal::Unknown) },
        &mut out,
    );
    assert_eq!(d.application_outcome(request), Some(&ApplicationOutcome::CoreRefused(people::Refusal::Unknown)));
    assert_eq!(
        out.pop(),
        Some(Request::Save {
            record: Stored::Application {
                token: request.raw(),
                until: Wall::from_nanos(env.wall.as_nanos() + Duration::from_secs(86400).as_nanos()),
                outcome: ApplicationOutcome::CoreRefused(people::Refusal::Unknown),
            },
            release: None,
            read_afresh: None,
        })
    );
    assert_eq!(out.pop(), Some(Request::ApplicationDone { request, token: request }));
    assert!(out.is_empty());
}

const FIRST_REQUEST: Token = Token::new(4);
const FIRST_ANSWER: Token = Token::new(9);
const FIRST_PROJECT: u32 = 5;

fn made_domain(id: u64) -> Domain {
    let mut d = domain();
    outputs(
        &mut d,
        Event::Connection { forge: 1, state: Connection::Connected { id: 7, login: b"bot".as_slice().into() } },
    );
    d.first
        .insert(
            1,
            First {
                org: b"org".as_slice().into(),
                repository: b"repo".as_slice().into(),
                state: FirstState::Made { id },
                playground: false,
                sample: true,
                label: b"temper-host".as_slice().into(),
            },
        )
        .unwrap();
    d
}

fn first_request(d: &mut Domain, name: &[u8]) -> Box<[Request]> {
    outputs(
        d,
        Event::Application {
            role: None,
            carried: None,
            request: FIRST_REQUEST,
            token: FIRST_ANSWER,
            retention: Duration::from_secs(60),
            ask: Ask::AdoptFirst(AdoptFirst {
                project: FIRST_PROJECT,
                forge: 1,
                host: b"forge.example".as_slice().into(),
                owner: b"org".as_slice().into(),
                name: name.into(),
                source: FirstSource::Made,
            }),
        },
    )
}

#[test]
fn first_home_refuses_ineligible_targets_or_projects_before_access() {
    let taken = adopted();
    let mut nonempty = taken.clone();
    nonempty.provider.repository = taken.provider.repository + 1;
    nonempty.home = false;
    let mut elsewhere = taken.clone();
    elsewhere.project += 1;
    for (name, existing, why) in [
        (b"different".as_slice(), None, AdoptionRefusal::NotFound),
        (b"repo".as_slice(), Some(taken), AdoptionRefusal::HomeHeld),
        (b"repo".as_slice(), Some(nonempty), AdoptionRefusal::HomeHeld),
        (b"repo".as_slice(), Some(elsewhere), AdoptionRefusal::AnotherProject),
    ] {
        let mut d = made_domain(u64::from(REPO.repository));
        if let Some(row) = &existing {
            d.repositories.insert(row.provider, Box::new(row.clone())).unwrap();
        }
        let out = first_request(&mut d, name);
        assert_eq!(out.len(), 2, "only the kept refusal and its completion: {out:?}");
        assert_eq!(out.last(), Some(&Request::ApplicationDone { request: FIRST_REQUEST, token: FIRST_ANSWER }));
        assert_eq!(d.application_outcome(FIRST_ANSWER), Some(&ApplicationOutcome::ForgeRefused(why)));
        assert!(ready(&mut d).is_empty(), "no access, read, or project part");
        if let Some(row) = &existing {
            assert_eq!(d.repository(row.provider), Some(row));
        }
    }
}

#[test]
fn first_home_runs_ordinary_access_and_reads_only_for_the_located_setup_id() {
    use skein_forge::api;
    let exact = u64::from(REPO.repository);
    for expected in [exact + (1_u64 << 32_u32), exact] {
        let mut d = made_domain(expected);
        let requests = first_request(&mut d, b"repo");
        assert_eq!(
            requests.as_ref(),
            &[Request::AdoptAccess {
                forge: 1,
                request: FIRST_REQUEST,
                owner: b"org".as_slice().into(),
                name: b"repo".as_slice().into(),
                expected: core::num::NonZeroU64::new(expected),
            }]
        );
        assert!(ready(&mut d).is_empty(), "no bot read before checked admin access");
        outputs(&mut d, Event::AccessAnswered { forge: 1, request: FIRST_REQUEST, answer: Ok(()) });
        let out = fixtures::answer_next(&mut d, Ok(api::Answer::Located { repository: REPO.repository }));
        if expected != exact {
            assert_eq!(
                d.application_outcome(FIRST_ANSWER),
                Some(&ApplicationOutcome::ForgeRefused(AdoptionRefusal::NotFound))
            );
            assert_eq!(out.last(), Some(&Request::ApplicationDone { request: FIRST_REQUEST, token: FIRST_ANSWER }));
            assert!(d.repository(REPO).is_none());
            continue;
        }
        let [Request::ApplicationPart { request: FIRST_REQUEST, adoption, repository: REPO }] = out.as_ref() else {
            panic!("one normal part after Locate: {out:?}");
        };
        assert_eq!(
            (adoption.project, adoption.role, adoption.home, adoption.ci),
            (FIRST_PROJECT, Role::Owned, true, true)
        );
        assert_eq!(adoption.prefix.as_ref(), b"temper/");
        assert!(adoption.checks.is_empty());
        // A setup sample uses main, independently of the provider's default.
        outputs(&mut d, Event::Adopt { request: FIRST_REQUEST });
        let mut settings = adopted().settings;
        settings.default_branch = b"trunk".as_slice().into();
        for answer in [
            api::Answer::Permission(api::UserPermission {
                user: 7,
                login: b"bot".as_slice().into(),
                permission: api::Permission::Write,
            }),
            api::Answer::Branches(Box::default()),
            api::Answer::Settings(settings),
        ] {
            fixtures::answer_next(&mut d, Ok(answer));
        }
        let sent = ready(&mut d);
        let [Request::Call { call, op: api::Op::Read(api::Read::Protection { branch }), .. }] = sent.as_ref() else {
            panic!("the normal protection read")
        };
        assert_eq!(branch.as_ref(), b"main");
        fixtures::answer(&mut d, *call, Ok(api::Answer::Protection(None)));
        let out = fixtures::answer_next(
            &mut d,
            Ok(api::Answer::Collaborators { collaborators: Box::default(), more: false }),
        );
        let Some(Request::Adopted { result: Ok(_), .. }) = out.last() else { panic!("adoption completed") };
        let held = d.home(FIRST_PROJECT).unwrap();
        assert_eq!(held.provider, REPO);
        assert_eq!(held.landing.as_ref(), b"main");
        assert_eq!(held.settings.default_branch.as_ref(), b"trunk");
    }
}

fn start_access(d: &mut Domain) -> Box<[Request]> {
    outputs(
        d,
        Event::Application {
            role: None,
            carried: None,
            request: Token::new(4),
            token: Token::new(9),
            retention: Duration::from_secs(60),
            ask: Ask::Adopt(fixtures::adoption()),
        },
    )
}
fn asks_access(mode: Mode) {
    let mut d = domain();
    d.configured.get_mut(&1).unwrap().mode = mode;
    let requests = start_access(&mut d);
    assert_eq!(
        requests.as_ref(),
        &[Request::AdoptAccess {
            forge: 1,
            request: Token::new(4),
            owner: b"org".as_slice().into(),
            name: b"repo".as_slice().into(),
            expected: None,
        }]
    );
    assert!(ready(&mut d).is_empty(), "no bot read before access");
    outputs(&mut d, Event::AccessAnswered { forge: 1, request: Token::new(4), answer: Ok(()) });
    let sent = ready(&mut d);
    let [Request::Call { op, .. }] = sent.as_ref() else { panic!("one Locate after access") };
    assert_eq!(
        *op,
        skein_forge::api::Op::Read(skein_forge::api::Read::Locate {
            owner: b"org".as_slice().into(),
            name: b"repo".as_slice().into()
        })
    );
    assert!(
        outputs(&mut d, Event::AccessAnswered { forge: 1, request: Token::new(4), answer: Ok(()) }).is_empty(),
        "a duplicate cannot start another read"
    );
}
#[test]
fn an_adoption_on_a_managed_forge_asks_access_before_any_read() {
    asks_access(Mode::Managed);
}
#[test]
fn an_adoption_on_an_owned_forge_asks_access_before_any_read() {
    asks_access(Mode::Owned);
}
#[test]
fn a_refused_access_refuses_the_adoption_with_no_read() {
    for why in [
        AdoptionRefusal::NoAccess,
        AdoptionRefusal::NotFound,
        AdoptionRefusal::Unreachable,
        AdoptionRefusal::InFlight,
        AdoptionRefusal::InvalidAnswer,
    ] {
        let mut d = domain();
        start_access(&mut d);
        let requests = outputs(&mut d, Event::AccessAnswered { forge: 1, request: Token::new(4), answer: Err(why) });
        assert!(requests.contains(&Request::ApplicationDone { request: Token::new(4), token: Token::new(9) }));
        assert_eq!(d.application_outcome(Token::new(9)), Some(&ApplicationOutcome::ForgeRefused(why)));
        assert!(ready(&mut d).is_empty(), "no read after {why:?}");
        assert!(d.adoptions.is_empty());
        assert!(outputs(&mut d, Event::AccessAnswered { forge: 1, request: Token::new(4), answer: Ok(()) }).is_empty());
    }
}
#[test]
fn a_connected_forge_asks_no_access() {
    for (mode, kind) in [(Mode::Connected, Kind::Forgejo), (Mode::Fake, Kind::Forgejo), (Mode::Managed, Kind::GitHub)] {
        let mut d = domain();
        let config = d.configured.get_mut(&1).unwrap();
        config.mode = mode;
        config.kind = kind;
        assert!(start_access(&mut d).is_empty());
        let sent = ready(&mut d);
        let [Request::Call { op, .. }] = sent.as_ref() else { panic!("one Locate without setup") };
        assert_eq!(
            *op,
            skein_forge::api::Op::Read(skein_forge::api::Read::Locate {
                owner: b"org".as_slice().into(),
                name: b"repo".as_slice().into(),
            })
        );
    }
}

#[test]
fn readoption_of_every_writer_role_skips_prefix_whose_heads_were_freed() {
    use skein_forge::api;
    for role in [Role::Owned, Role::Adopted, Role::Fork] {
        let mut d = domain();
        let mut writer = adopted();
        writer.role = role;
        d.repositories.insert(REPO, Box::new(writer.clone())).unwrap();
        let mut adoption = fixtures::adoption();
        adoption.role = role;
        let request = Token::new(4);
        fixtures::begin_adoption(&mut d, request, adoption);
        fixtures::answer_next(
            &mut d,
            Ok(api::Answer::Permission(api::UserPermission {
                user: 1,
                login: Box::new([]),
                permission: api::Permission::Admin,
            })),
        );
        assert!(d.heads.is_empty(), "no owned head can prove the prefix's making");
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, api::Op::Read(api::Read::Settings));
        fixtures::answer(&mut d, call, Ok(api::Answer::Settings(writer.settings)));
        fixtures::answer_next(&mut d, Ok(api::Answer::Protection(None)));
        let out =
            fixtures::answer_next(&mut d, Ok(api::Answer::Collaborators { collaborators: Box::new([]), more: false }));
        let mut succeeded = false;
        for request in &out {
            if let Request::Adopted { result: Ok(_), .. } = request {
                succeeded = true;
            }
        }
        assert!(succeeded, "{role:?}: {out:?}");
    }
}

#[test]
fn first_context_only_and_erased_adoptions_still_refuse_an_unowned_prefix() {
    use skein_forge::api;
    for (existing, erased) in [(None, false), (Some(Role::Context), false), (Some(Role::Owned), true)] {
        let mut d = domain();
        if let Some(role) = existing {
            let mut row = adopted();
            row.role = role;
            d.repositories.insert(REPO, Box::new(row)).unwrap();
        }
        if erased {
            outputs(
                &mut d,
                Event::Ask(contract::Ask::Lifecycle(contract::lifecycle::Ask::ReleaseProject { project: 5 })),
            );
            assert!(d.repositories.is_empty());
        }
        let request = Token::new(4);
        fixtures::begin_adoption(&mut d, request, fixtures::adoption());
        fixtures::answer_next(
            &mut d,
            Ok(api::Answer::Permission(api::UserPermission {
                user: 1,
                login: Box::new([]),
                permission: api::Permission::Admin,
            })),
        );
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, api::Op::Read(api::Read::Branches { prefix: b"temper/".as_slice().into() }));
        let out =
            fixtures::answer(&mut d, call, Ok(api::Answer::Branches(Box::new([b"temper/old".as_slice().into()]))));
        assert!(out.contains(&Request::Adopted { reply_to: request, result: Err(api::Error::Refused) }));
        for saved in &out {
            assert!(
                !matches!(saved, Request::Save { record: Stored::Repository(_), .. }),
                "a refused prefix keeps no repository"
            );
        }
        assert_eq!(d.repository(REPO).is_some(), existing.is_some() && !erased, "{existing:?}");
        outputs(
            &mut d,
            Event::ApplicationAnswered { request, outcome: people::Outcome::refused(people::Refusal::Unknown) },
        );
        assert_eq!(
            d.application_outcome(request),
            Some(&ApplicationOutcome::ForgeRefused(AdoptionRefusal::PrefixOccupied))
        );
    }
}

const SELECTED_INSTALLATION: u64 = 11;
fn selected_domain() -> Domain {
    let mut d = domain();
    let config = d.configured.get_mut(&1).expect("first forge");
    config.kind = Kind::GitHub;
    config.mode = Mode::Connected;
    outputs(
        &mut d,
        Event::Connection { forge: 1, state: Connection::Connected { id: 7, login: b"bot".as_slice().into() } },
    );
    outputs(
        &mut d,
        Event::Installation {
            forge: 1,
            installation: SELECTED_INSTALLATION,
            state: Some(Installation { account: Some((13, b"org".as_slice().into())), stray: false, suspended: false }),
        },
    );
    d
}
fn selected_start(d: &mut Domain, expected: u64) {
    let out = outputs(
        d,
        Event::Application {
            role: None,
            carried: None,
            request: FIRST_REQUEST,
            token: FIRST_ANSWER,
            retention: Duration::from_secs(60),
            ask: Ask::AdoptFirst(AdoptFirst {
                project: FIRST_PROJECT,
                forge: 1,
                host: b"forge.example".as_slice().into(),
                owner: b"org".as_slice().into(),
                name: b"repo".as_slice().into(),
                source: FirstSource::Selected { installation: SELECTED_INSTALLATION, repository: expected },
            }),
        },
    );
    assert!(out.is_empty(), "GitHub does not grant setup access: {out:?}");
}
#[test]
fn a_selected_path_substitution_is_refused_before_project_admission() {
    use skein_forge::api;
    let exact = u64::from(REPO.repository);
    for expected in [exact + 1, exact + (1_u64 << 32_u32)] {
        let mut d = selected_domain();
        selected_start(&mut d, expected);
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(
            op,
            api::Op::Read(api::Read::Locate { owner: b"org".as_slice().into(), name: b"repo".as_slice().into() })
        );
        let out = fixtures::answer(&mut d, call, Ok(api::Answer::Located { repository: REPO.repository }));
        assert_eq!(out.len(), 2, "only the kept refusal and completion: {out:?}");
        assert_eq!(out.last(), Some(&Request::ApplicationDone { request: FIRST_REQUEST, token: FIRST_ANSWER }));
        assert_eq!(
            d.application_outcome(FIRST_ANSWER),
            Some(&ApplicationOutcome::ForgeRefused(AdoptionRefusal::NotFound))
        );
        assert!(d.repository(REPO).is_none());
        assert!(ready(&mut d).is_empty());
    }
}
#[test]
fn selected_first_home_reads_and_keeps_protection_for_the_settings_branch() {
    use skein_forge::api;
    for (permission, branch, occupied, expected_refusal) in [
        (api::Permission::Write, b"trunk".as_slice(), false, None),
        (api::Permission::Write, b"trunk".as_slice(), true, None),
        (api::Permission::None, b"trunk".as_slice(), false, Some(AdoptionRefusal::NoAccess)),
        (api::Permission::Write, b"bad..branch".as_slice(), false, Some(AdoptionRefusal::InvalidAnswer)),
    ] {
        let mut d = selected_domain();
        selected_start(&mut d, u64::from(REPO.repository));
        let out = fixtures::answer_next(&mut d, Ok(api::Answer::Located { repository: REPO.repository }));
        let [Request::ApplicationPart { request: FIRST_REQUEST, adoption, repository: REPO }] = out.as_ref() else {
            panic!("one normal part: {out:?}")
        };
        assert_eq!(
            (adoption.project, adoption.role, adoption.home, adoption.ci),
            (FIRST_PROJECT, Role::Owned, true, true)
        );
        assert_eq!(adoption.prefix.as_ref(), b"temper/");
        assert!(adoption.checks.is_empty());
        outputs(&mut d, Event::Adopt { request: FIRST_REQUEST });
        let mut out = fixtures::answer_next(
            &mut d,
            Ok(api::Answer::Permission(api::UserPermission { user: 7, login: b"bot".as_slice().into(), permission })),
        );
        if permission == api::Permission::Write {
            let (call, op) = fixtures::next_call(&mut d);
            assert_eq!(op, api::Op::Read(api::Read::Branches { prefix: b"temper/".as_slice().into() }));
            if occupied {
                fixtures::answer(&mut d, call, Ok(api::Answer::Branches(Box::new([b"temper/old".as_slice().into()]))));
                let (call, op) = fixtures::next_call(&mut d);
                assert_eq!(op, api::Op::Read(api::Read::Branches { prefix: b"temper7/".as_slice().into() }));
                fixtures::answer(&mut d, call, Ok(api::Answer::Branches(Box::default())));
            } else {
                fixtures::answer(&mut d, call, Ok(api::Answer::Branches(Box::default())));
            }
            let mut settings = adopted().settings;
            settings.default_branch = branch.into();
            out = fixtures::answer_next(&mut d, Ok(api::Answer::Settings(settings)));
        }
        if let Some(why) = expected_refusal {
            assert!(d.repository(REPO).is_none(), "refused before save");
            let [Request::Adopted { result: Err(_), .. }] = out.as_ref() else { panic!("admission refusal: {out:?}") };
            outputs(
                &mut d,
                Event::ApplicationAnswered {
                    request: FIRST_REQUEST,
                    outcome: people::Outcome::refused(people::Refusal::Unknown),
                },
            );
            assert_eq!(d.application_outcome(FIRST_ANSWER), Some(&ApplicationOutcome::ForgeRefused(why)));
            continue;
        }
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, api::Op::Read(api::Read::Protection { branch: b"trunk".as_slice().into() }));
        let rule = api::Protection {
            queue: false,
            signatures: false,
            linear: true,
            code_owners: true,
            bypass: api::Bypass::Never,
            branch: branch.into(),
            contexts: Box::default(),
            approvals: 1,
            dismiss_stale: false,
        };
        fixtures::answer(&mut d, call, Ok(api::Answer::Protection(Some(rule.clone()))));
        let out = fixtures::answer_next(
            &mut d,
            Ok(api::Answer::Collaborators { collaborators: Box::default(), more: false }),
        );
        let Some(Request::Adopted { result: Ok(_), .. }) = out.last() else { panic!("adopted: {out:?}") };
        let held = d.home(FIRST_PROJECT).expect("saved home");
        assert_eq!(held.provider, REPO);
        assert_eq!(held.landing.as_ref(), b"trunk");
        assert_eq!(held.prefix.as_ref(), if occupied { b"temper7/".as_slice() } else { b"temper/" });
        assert_eq!(held.protection, Protection::Rule(rule));
        let mut saved = false;
        for request in &out {
            saved |= matches!(request, Request::Save { record: Stored::Repository(row), .. } if row == held);
        }
        assert!(saved, "the chosen prefix is saved with the repository");

        outputs(
            &mut d,
            Event::ApplicationAnswered {
                request: FIRST_REQUEST,
                outcome: people::Outcome::Adopted { project: FIRST_PROJECT },
            },
        );
        let Some(ApplicationOutcome::Adopted(answer)) = d.application_outcome(FIRST_ANSWER) else {
            panic!("kept adoption answer")
        };
        assert_eq!(answer.landing.as_ref(), b"trunk");
    }
}

#[test]
fn selected_first_home_refuses_occupied_fallback_and_failed_branch_reads() {
    use skein_forge::api;
    for (on_fallback, answer, why) in [
        (
            true,
            Ok(api::Answer::Branches(Box::new([b"temper7/old".as_slice().into()]))),
            AdoptionRefusal::PrefixOccupied,
        ),
        (true, Err(api::Error::Forbidden), AdoptionRefusal::NoAccess),
        (false, Err(api::Error::Forbidden), AdoptionRefusal::NoAccess),
    ] {
        let mut d = selected_domain();
        selected_start(&mut d, u64::from(REPO.repository));
        fixtures::answer_next(&mut d, Ok(api::Answer::Located { repository: REPO.repository }));
        outputs(&mut d, Event::Adopt { request: FIRST_REQUEST });
        fixtures::answer_next(
            &mut d,
            Ok(api::Answer::Permission(api::UserPermission {
                user: 7,
                login: b"bot".as_slice().into(),
                permission: api::Permission::Write,
            })),
        );
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, api::Op::Read(api::Read::Branches { prefix: b"temper/".as_slice().into() }));
        let call = if on_fallback {
            fixtures::answer(&mut d, call, Ok(api::Answer::Branches(Box::new([b"temper/old".as_slice().into()]))));
            let (call, op) = fixtures::next_call(&mut d);
            assert_eq!(op, api::Op::Read(api::Read::Branches { prefix: b"temper7/".as_slice().into() }));
            call
        } else {
            call
        };
        let out = fixtures::answer(&mut d, call, answer);
        let [Request::Adopted { reply_to: FIRST_REQUEST, result: Err(_) }] = out.as_ref() else {
            panic!("one refusal with no save: {out:?}")
        };
        outputs(
            &mut d,
            Event::ApplicationAnswered {
                request: FIRST_REQUEST,
                outcome: people::Outcome::refused(people::Refusal::Unknown),
            },
        );
        assert_eq!(d.application_outcome(FIRST_ANSWER), Some(&ApplicationOutcome::ForgeRefused(why)));
        assert!(d.repository(REPO).is_none());
        assert!(ready(&mut d).is_empty(), "no read after refusing {why:?}");
    }
}

#[test]
fn a_refused_save_keeps_no_store_row_and_answers_its_key_with_the_same_faults() {
    let mut d = domain();
    let faults: Box<[Box<[u8]>]> = Box::new([b".temper/: the batch changes no file".as_slice().into()]);
    let mut out = Queue::uncapped();
    let refusal = WaysRefusal { faults: faults.clone(), past: 2 };
    d.refuse_ways(&env(), Token::new(4), Token::new(9), Duration::from_secs(60), refusal, &mut out);
    let requests = collected(out);
    assert_eq!(requests.as_ref(), [Request::ApplicationDone { request: Token::new(4), token: Token::new(9) }]);
    assert_eq!(d.application_outcome(Token::new(9)), None, "the refusal is no stored application");
    let replay = Some(Answered::WaysRefused { faults, past: 2 });
    assert_eq!(d.application_answer(Token::new(9)), replay);
    assert_eq!(d.application_answer(Token::new(9)), replay, "every replay of the key reads the same answer");
}
