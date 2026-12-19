//! Project asks reach the core with the correct scope.
use super::*;
const PARTY: u64 = 1;
const OTHER: u64 = 2;
const SIGN_IN: u64 = 10;
const PROJECT: u32 = 1;
const KEY: u8 = 1;

#[test]
#[expect(clippy::disallowed_macros, reason = "step tests are ordinary Rust (testing-strategy.md, section 10)")]
fn the_deployments_sole_owner_is_its_one_owner_or_none() {
    for (project, holdings, expected) in [
        (DEPLOYMENT, vec![], None),
        (DEPLOYMENT, vec![(PARTY, Role::Owner)], Some(PARTY)),
        (DEPLOYMENT, vec![(PARTY, Role::Owner), (OTHER, Role::Member)], Some(PARTY)),
        (DEPLOYMENT, vec![(PARTY, Role::Owner), (OTHER, Role::Owner)], None),
        (DEPLOYMENT, vec![(PARTY, Role::Maintainer)], None),
        (DEPLOYMENT, vec![(PARTY, Role::Policy { role: 9 })], None),
        (PROJECT, vec![(PARTY, Role::Owner)], None),
    ] {
        let mut test = Test::new(LIMITS);
        test.signin(PARTY, SIGN_IN, identity(0, PARTY));
        test.signin(OTHER, SIGN_IN + 1, identity(0, OTHER));
        test.send(Event::Roles {
            project,
            holdings: holdings.iter().map(|&(person, role)| Holding { person, role }).collect(),
        });
        assert_eq!(test.d.sole_owner(), expected, "project {project}, holdings {holdings:?}");
    }
}

#[test]
fn project_asks_route_with_their_own_scopes_role() {
    for (ask, project, role) in [
        (
            PartyIntent::one(
                ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::MakeProject { name: "Tally".into(), policy: 1, maker: None },
            ),
            DEPLOYMENT,
            Some(Role::Owner),
        ),
        (
            PartyIntent::one(
                ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::Rename { name: "Tally".into() },
            ),
            PROJECT,
            Some(Role::Maintainer),
        ),
    ] {
        let mut test = Test::new(LIMITS);
        test.signin(PARTY, SIGN_IN, identity(0, PARTY));
        for (project, role) in [(DEPLOYMENT, Role::Owner), (PROJECT, Role::Maintainer)] {
            test.send(Event::Roles { project, holdings: Box::new([Holding { person: PARTY, role }]) });
        }
        let rows = test.request(SIGN_IN, KEY, ask.clone());
        let routed = rows.iter().find_map(|row| {
            if let Request::Route { person, project, role, intent, .. } = row {
                Some((*person, *project, *role, intent.as_ref()))
            } else {
                None
            }
        });
        assert_eq!(routed, Some((PARTY, project, role, &ask)));
    }
}
#[test]
fn an_unknown_project_is_refused_without_saving_or_routing() {
    let mut test = Test::new(LIMITS);
    test.signin(PARTY, SIGN_IN, identity(0, PARTY));
    let rows = test.request(
        SIGN_IN,
        KEY,
        PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Rename { name: "12".into() },
        ),
    );
    assert_eq!(rows.len(), 1);
    assert_eq!(reply(&rows), Reply::Refused(Refusal::Unknown));
}

#[test]
fn settings_admission_is_the_deployment_owners_and_replays_by_digest() {
    let mut test = Test::new(LIMITS);
    test.signin(PARTY, SIGN_IN, identity(0, PARTY));
    let ask = PartyIntent::one(
        ApplicationScope::Deployment,
        jig_domain_contract::ops::Op::ChangeSettings { against: 1, digest: [17; 32], projects: Box::default() },
    );
    for held in [None, Some(Role::Member)] {
        if let Some(role) = held {
            test.send(Event::Roles { project: DEPLOYMENT, holdings: Box::new([Holding { person: PARTY, role }]) });
        }
        let rows = test.request(SIGN_IN, 2 + u8::from(held.is_some()), ask.clone());
        assert_eq!(reply(&rows), Reply::Outcome(Outcome::refused(Refusal::Role { held })));
        assert_eq!(
            rows.iter().filter_map(|row| if let Request::Route { .. } = row { Some(()) } else { None }).count(),
            0
        );
    }
    test.send(Event::Roles { project: DEPLOYMENT, holdings: Box::new([Holding { person: PARTY, role: Role::Owner }]) });
    // A refused key keeps its refusal once the party holds the role.
    assert_eq!(
        reply(&test.request(SIGN_IN, 3, ask.clone())),
        Reply::Outcome(Outcome::refused(Refusal::Role { held: Some(Role::Member) }))
    );
    let rows = test.request(SIGN_IN, KEY, ask.clone());
    assert_eq!(
        rows.iter().find_map(|row| {
            if let Request::Route { person, project, role, .. } = row { Some((*person, *project, *role)) } else { None }
        }),
        Some((PARTY, DEPLOYMENT, Some(Role::Owner)))
    );
    let request = route(&rows);
    let outcome = Outcome::SettingsChanged { revision: 2 };
    assert_eq!(
        reply(&test.send(Event::Decided { request, outcome: outcome.clone() })),
        Reply::Outcome(outcome.clone())
    );
    assert_eq!(reply(&test.request(SIGN_IN, KEY, ask)), Reply::Outcome(outcome));
    assert_eq!(
        reply(&test.request(
            SIGN_IN,
            KEY,
            PartyIntent::one(
                ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings { against: 1, digest: [18; 32], projects: Box::default() }
            )
        )),
        Reply::Refused(Refusal::KeyConflict)
    );
    assert_eq!(
        reply(&test.request(
            SIGN_IN,
            KEY,
            PartyIntent::one(
                ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::MakeProject { name: "Other".into(), policy: 1, maker: None }
            )
        )),
        Reply::Refused(Refusal::KeyConflict)
    );
}

#[test]
fn a_settings_change_naming_a_project_is_for_that_projects_owner_whatever_the_deployment_role() {
    let change = |project: u32| {
        PartyIntent::one(
            ApplicationScope::Deployment,
            jig_domain_contract::ops::Op::ChangeSettings {
                against: 1,
                digest: [19; 32],
                projects: Box::new([project]),
            },
        )
    };
    for held in [None, Some(Role::Observer), Some(Role::Member), Some(Role::Maintainer), Some(Role::Policy { role: 9 })]
    {
        let mut test = Test::new(LIMITS);
        test.signin(PARTY, SIGN_IN, identity(0, PARTY));
        // The project exists, held by someone else, before the party holds any role in it.
        test.send(Event::Roles {
            project: PROJECT,
            holdings: Box::new([Holding { person: OTHER, role: Role::Owner }]),
        });
        if let Some(role) = held {
            test.send(Event::Roles { project: PROJECT, holdings: Box::new([Holding { person: PARTY, role }]) });
        }
        let rows = test.request(SIGN_IN, KEY, change(PROJECT));
        assert_eq!(reply(&rows), Reply::Outcome(Outcome::refused(Refusal::Role { held })), "{held:?}");
        let routed =
            rows.iter().filter_map(|row| if let Request::Route { .. } = row { Some(()) } else { None }).count();
        assert_eq!(routed, 0, "{held:?}: nothing routed");
    }
    let mut test = Test::new(LIMITS);
    test.signin(PARTY, SIGN_IN, identity(0, PARTY));
    test.send(Event::Roles { project: PROJECT, holdings: Box::new([Holding { person: PARTY, role: Role::Owner }]) });
    let rows = test.request(SIGN_IN, KEY, change(PROJECT));
    let routed = rows
        .iter()
        .find_map(|row| if let Request::Route { project, role, .. } = row { Some((*project, *role)) } else { None });
    assert_eq!(routed, Some((DEPLOYMENT, None)), "the owner's change is routed at the deployment");
    let rows = test.request(SIGN_IN, 2, change(PROJECT + 7));
    assert_eq!(reply(&rows), Reply::Outcome(Outcome::refused(Refusal::Unknown)));
}

#[test]
fn a_member_cannot_move_running_work_and_the_key_keeps_the_refusal() {
    let mut test = Test::new(LIMITS);
    test.signin(PARTY, SIGN_IN, identity(0, PARTY));
    let ask =
        PartyIntent::one(ApplicationScope::Deployment, jig_domain_contract::ops::Op::MoveToNewest { revision: 7 });
    for held in [None, Some(Role::Member)] {
        if let Some(role) = held {
            test.send(Event::Roles { project: DEPLOYMENT, holdings: Box::new([Holding { person: PARTY, role }]) });
        }
        let key = 2 + u8::from(held.is_some());
        let rows = test.request(SIGN_IN, key, ask.clone());
        assert_eq!(reply(&rows), Reply::Outcome(Outcome::refused(Refusal::Role { held })));
        assert_eq!(
            rows.iter().filter_map(|row| if let Request::Route { .. } = row { Some(()) } else { None }).count(),
            0
        );
    }
    test.send(Event::Roles { project: DEPLOYMENT, holdings: Box::new([Holding { person: PARTY, role: Role::Owner }]) });
    assert_eq!(
        reply(&test.request(SIGN_IN, 3, ask)),
        Reply::Outcome(Outcome::refused(Refusal::Role { held: Some(Role::Member) }))
    );
}
#[test]
fn setting_budgets_routes_only_for_a_deployment_owner() {
    use jig_domain_contract::{ops::Op, settings::Budgets};
    let mut test = Test::new(LIMITS);
    test.signin(PARTY, SIGN_IN, identity(0, PARTY));
    test.send(Event::Roles { project: PROJECT, holdings: Box::new([Holding { person: PARTY, role: Role::Owner }]) });
    let op = Op::SetBudgets { budgets: Budgets::Off };
    let ask = PartyIntent::one(ApplicationScope::Deployment, op.clone());
    assert_eq!(
        reply(&test.request(SIGN_IN, 2, ask.clone())),
        Reply::Outcome(Outcome::refused(Refusal::Role { held: None }))
    );
    test.send(Event::Roles {
        project: DEPLOYMENT,
        holdings: Box::new([Holding { person: PARTY, role: Role::Member }]),
    });
    assert_eq!(
        reply(&test.request(SIGN_IN, 3, ask.clone())),
        Reply::Outcome(Outcome::refused(Refusal::Role { held: Some(Role::Member) }))
    );
    test.send(Event::Roles { project: DEPLOYMENT, holdings: Box::new([Holding { person: PARTY, role: Role::Owner }]) });
    assert_eq!(
        reply(&test.request(SIGN_IN, 4, PartyIntent::one(ApplicationScope::Project(PROJECT), op))),
        Reply::Refused(Refusal::Unknown)
    );
    let rows = test.request(SIGN_IN, KEY, ask.clone());
    assert!(rows.iter().any(|row| {
        if let Request::Route { person: PARTY, project: DEPLOYMENT, role: Some(Role::Owner), intent, .. } = row {
            intent.as_ref() == &ask
        } else {
            false
        }
    }));
}

#[test]
fn an_owners_move_to_newest_is_routed_and_its_answer_replayed() {
    let mut test = Test::new(LIMITS);
    test.signin(PARTY, SIGN_IN, identity(0, PARTY));
    test.send(Event::Roles { project: DEPLOYMENT, holdings: Box::new([Holding { person: PARTY, role: Role::Owner }]) });
    let ask =
        PartyIntent::one(ApplicationScope::Deployment, jig_domain_contract::ops::Op::MoveToNewest { revision: 7 });
    let rows = test.request(SIGN_IN, KEY, ask.clone());
    assert!(rows.iter().any(|row| if let Request::Route { person, project, role, intent: routed, models, .. } = row {
        (*person, *project, *role) == (PARTY, DEPLOYMENT, Some(Role::Owner))
            && routed.as_ref() == &ask.clone()
            && models.is_empty()
    } else {
        false
    }));
    let outcome = Outcome::MovedToNewest { newest: 9, moved: 3, stayed: 1 };
    assert_eq!(
        reply(&test.send(Event::Decided { request: route(&rows), outcome: outcome.clone() })),
        Reply::Outcome(outcome.clone())
    );
    let replay = test.request(SIGN_IN, KEY, ask);
    assert_eq!(reply(&replay), Reply::Outcome(outcome));
    assert_eq!(
        replay.iter().filter_map(|row| if let Request::Route { .. } = row { Some(()) } else { None }).count(),
        0
    );
    assert_eq!(
        reply(&test.request(
            SIGN_IN,
            KEY,
            PartyIntent::one(ApplicationScope::Deployment, jig_domain_contract::ops::Op::MoveToNewest { revision: 8 })
        )),
        Reply::Refused(Refusal::KeyConflict)
    );
}

#[test]
fn set_visibility_is_routed_to_the_core_for_its_project() {
    for public in [false, true] {
        let mut test = Test::new(LIMITS);
        test.signin(PARTY, SIGN_IN, identity(0, PARTY));
        test.send(Event::Roles {
            project: PROJECT,
            holdings: Box::new([Holding { person: PARTY, role: Role::Owner }]),
        });
        let ask = PartyIntent::one(
            ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::SetVisibility { public },
        );
        let rows = test.request(SIGN_IN, KEY, ask.clone());
        assert!(rows.iter().any(|row| {
            if let Request::Route { person, project, role, intent: routed, models, .. } = row {
                (*person, *project, *role) == (PARTY, PROJECT, Some(Role::Owner))
                    && routed.as_ref() == &ask.clone()
                    && models.is_empty()
            } else {
                false
            }
        }));
        let outcome = Outcome::VisibilitySet { project: PROJECT, public };
        let decided = test.send(Event::Decided { request: route(&rows), outcome: outcome.clone() });
        assert_eq!(reply(&decided), Reply::Outcome(outcome.clone()));
        assert!(decided.iter().any(|row| {
            if let Request::Save { record: Stored::Answer { outcome: saved, .. } } = row {
                saved == &outcome
            } else {
                false
            }
        }));
        let replay = test.request(SIGN_IN, KEY, ask);
        assert_eq!(reply(&replay), Reply::Outcome(outcome));
        assert_eq!(
            replay.iter().filter_map(|row| if let Request::Route { .. } = row { Some(()) } else { None }).count(),
            0
        );
        assert_eq!(
            reply(&test.request(
                SIGN_IN,
                KEY,
                PartyIntent::one(
                    ApplicationScope::Project(PROJECT),
                    jig_domain_contract::ops::Op::SetVisibility { public: !public }
                )
            )),
            Reply::Refused(Refusal::KeyConflict)
        );
    }
}

#[test]
fn set_visibility_keeps_a_role_refusal_under_its_key() {
    for (project, held) in [(DEPLOYMENT, None), (PROJECT, Some(Role::Member))] {
        let mut test = Test::new(LIMITS);
        test.signin(PARTY, SIGN_IN, identity(0, PARTY));
        if let Some(role) = held {
            test.send(Event::Roles { project, holdings: Box::new([Holding { person: PARTY, role }]) });
        }
        let ask = PartyIntent::one(
            ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::SetVisibility { public: true },
        );
        let rows = test.request(SIGN_IN, KEY, ask.clone());
        let outcome = Outcome::refused(Refusal::Role { held });
        assert_eq!(reply(&rows), Reply::Outcome(outcome.clone()));
        assert!(rows.iter().any(|row| if let Request::Save { record: Stored::Answer { outcome: saved, .. } } = row {
            saved == &outcome
        } else {
            false
        }));
        assert_eq!(
            rows.iter().filter_map(|row| if let Request::Route { .. } = row { Some(()) } else { None }).count(),
            0
        );
        assert_eq!(reply(&test.request(SIGN_IN, KEY, ask)), Reply::Outcome(outcome));
    }
}
