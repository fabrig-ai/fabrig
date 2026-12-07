//! The owners' watch sees a raised holding without changing the holder's list (temper/docs/design/domain/finding-holdings.md, 9).
use super::*;

#[test]
fn a_raised_holding_reaches_the_owners_watch_without_changing_the_tasks_mine_list() {
    let mut bounds = limits();
    bounds.people.sign_ins = 3; // Owner before and after restart, then the member.
    bounds.authority.roles = 2;
    let mut config = configuration();
    temper_engine_domain_world::forge_routes::add_reader(&mut config.core.seed_projects[0].policy.policy);
    let (mut driver, run) = configured_driver(&bounds, config, 0, 1);
    settings(&mut driver, None, Some(s::AreaOwner::Task(run.task)));
    for number in 1..=2 {
        assert_eq!(
            application(&mut driver, Application::FileFinding(file(None))),
            ApplicationAnswer::FileFinding(forge::FileFindingAnswer::Filed { number })
        );
    }
    let mut finding = row(&driver, 1).clone();
    let holding = finding.holding.as_mut().expect("filed to the triager task");
    holding.raised = true;
    holding.due = None;
    driver.store.seed(Box::new([Record::Forge { row: Box::new(forge::Stored::Finding(finding)) }]), Box::new([]));
    restart(&mut driver, &run);

    let owner = driver.session();
    let owner_watch = Token::new(900);
    watch_as(&mut driver, owner, owner_watch, Some(forge::FindingState::Routed), true);
    let mine = watched(&driver, owner_watch);
    assert_eq!(mine.rows.iter().map(|row| row.number).collect::<Vec<_>>(), [1]);
    assert!(
        matches!(mine.rows[0].delivery, Some(forge::Delivery::Held(forge::HoldingView { task, raised: true, .. })) if task == run.task)
    );

    let (member, _) = sign_in_member(&mut driver);
    let member_watch = Token::new(901);
    watch_as(&mut driver, member, member_watch, Some(forge::FindingState::New), true);
    let mine = watched(&driver, member_watch);
    assert!(mine.rows.is_empty(), "member's findings: {:?}", mine.rows);

    for (call, state, expected) in
        [(301, forge::FindingState::New, &[2, 1][..]), (302, forge::FindingState::Routed, &[][..])]
    {
        tool_call(
            &mut driver,
            &run,
            call,
            engine::Tool::Finding(engine::FindingCall::List { state: Some(state), mine: true }),
        );
        let Some(engine::CallAnswer::Finding(answer)) = driver.answered(call) else { panic!("finding tool answer") };
        let engine::FindingToolAnswer::List(document) = answer.as_ref() else { panic!("finding list") };
        assert_eq!(document.rows.iter().map(|row| row.number).collect::<Vec<_>>(), expected);
    }
}

pub(super) fn watched(driver: &Driver, watch: Token) -> &forge::Findings {
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let Delivery::ForgeDocument { watcher, document } = delivery
                && *watcher == watch
                && let forge::Document::Findings(document) = document.as_ref()
            {
                Some(document)
            } else {
                None
            }
        })
        .expect("findings watch delivered")
}

pub(super) fn sign_in_member(driver: &mut Driver) -> (u64, u64) {
    let reply = Token::new(991);
    driver.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(reply),
        identity: people::Identity {
            key: forge::user_key(1, 8),
            login: b"member".as_slice().into(),
            name: b"Project member".as_slice().into(),
        },
    }));
    driver.settle();
    let (member, person) = driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let Delivery::WebReply { to, reply: people::Reply::SignedIn { sign_in, person, .. } } = delivery
                && *to == ReplyTo::new(reply)
            {
                Some((*sign_in, *person))
            } else {
                None
            }
        })
        .expect("member signed in");
    let roles_reply = Token::new(992);
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(roles_reply),
                sign_in: driver.session(),
                key: [32; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::SetRoles {
                holdings: Box::new([
                    people::Holding { person: 1, role: people::Role::Owner },
                    people::Holding { person, role: people::Role::Observer },
                ]),
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    driver.settle();
    let outcome = driver.delivered.iter().find_map(|delivery| match delivery {
        Delivery::WebReply { to, reply } if *to == ReplyTo::new(roles_reply) => Some(reply),
        _ => None,
    });
    assert_eq!(outcome, Some(&people::Reply::Outcome(people::Outcome::RolesSet { project: 1 })));
    (member, person)
}
