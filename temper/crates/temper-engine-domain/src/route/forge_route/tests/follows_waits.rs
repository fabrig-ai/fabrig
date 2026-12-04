//! The root holds a stalled follow and applies its retained act on release.
use super::super::{FOLLOW_CODE, forge, tasks};
use super::{SHA1, SHA256, adopted, forge_request, fresh_procedure_forge, offer_procedure, restore_forge};
use crate::{Decision, Domain, Limits, Work};
use alloc::boxed::Box;
use skein_lib::{Duration, Env, Queue, ReplyTo, Token};

const PROJECT: u32 = 1;
const FOLLOW: u32 = 1;
const OPERATOR: u64 = 1;
const WORDS: &[u8] = b"no progress at reading its source for 30 minutes: waiting for the tip of org/repo main";
const SKIP: &[u8] = b"not needed on this branch";

pub(in crate::route) fn follow_fixture(owner: forge::settings::FollowOwner) -> (Domain, Env<Limits>, u64) {
    use forge::settings as s;
    let (mut domain, mut env, task) =
        crate::tests::live_task(None, tasks::Executor::Procedure { connector: 0, code: FOLLOW_CODE });
    domain.forge.restore_begin(env.wall);
    fresh_procedure_forge(&mut domain, &env);
    crate::tests::follow_way_settings(&mut domain, &mut env);
    let mut repo = adopted(1);
    repo.project = PROJECT;
    repo.home = false;
    let source = repo.provider;
    restore_forge(&mut domain, &env, forge::Stored::Repository(repo));
    let setting = s::Follow {
        source: s::FollowSource { repository: source, branch: b"main".as_slice().into(), paths: Box::new([]) },
        target: s::FollowTarget { repository: source, branch: b"release".as_slice().into() },
        owner,
        start: s::FollowStart::Owner,
        way: None,
        check: s::FollowCheck {
            workflow: b"tests.yml".as_slice().into(),
            artifact: b"results".as_slice().into(),
            format: temper_engine_domain_forge_tiers::Format::Junit,
        },
    };
    let e = crate::translate::environment_forge(&env);
    let mut out = Queue::uncapped();
    domain.forge.keep_settings(
        &e,
        1,
        None,
        &[s::Asked {
            kind: 12,
            scope: PROJECT,
            number: FOLLOW,
            edit: s::Edit::Set(s::SizedValue { size: 128, value: s::Value::Follow(setting) }),
        }],
        &mut out,
    );
    (domain, env, task)
}

fn follow() -> (Domain, Env<Limits>, u64) {
    let (mut domain, env, task) = follow_fixture(forge::settings::FollowOwner::Person(OPERATOR));
    let mut row = domain.forge.follow_row(PROJECT, FOLLOW).expect("accepted follow").clone();
    row.task = Some(task);
    row.queue = Box::new([forge::FollowEntry {
        before: SHA1,
        after: SHA256,
        pull: None,
        commits: Box::new([]),
        more_commits: 0,
        files: None,
        more_files: 0,
        change: None,
        state: forge::FollowState::Ended(b"did not land".as_slice().into()),
        word: true,
        remake: false,
        notice_owed: false,
    }]);
    forge::step(
        &mut domain.forge,
        &crate::translate::environment_forge(&env),
        forge::Event::Follow { row },
        &mut Queue::uncapped(),
    );
    (domain, env, task)
}

fn route(domain: &mut Domain, env: &Env<Limits>) {
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::route_into(domain, env, &mut decision);
    crate::tests::accept_test_decision(domain, &env.limits.journal, decision, true);
}

#[test]
fn a_released_follow_applies_the_skip_kept_while_held() {
    let (mut domain, env, task) = follow();
    forge_request(&mut domain, &env, forge::Request::FollowStalled { task, words: Box::from(WORDS) });
    route(&mut domain, &env);
    let tasks::Phase::Held { why: tasks::Hold::Stalled, source: Some(source), .. } =
        &jig_domain_core::test_access::core(&domain.engine).tasks.task(task).unwrap().phase
    else {
        panic!("the stalled source read holds its procedure task")
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("a forge hold account") };
    assert!(words.starts_with(WORDS));
    let act = forge::FollowAct::Skip { after: SHA256, reason: Box::from(SKIP) };
    let request = Token::new(73);
    domain.work.push(Work::Forge(forge::Event::FollowAct {
        request,
        token: request,
        retention: Some(Duration::from_secs(60)),
        project: PROJECT,
        follow: FOLLOW,
        act: act.clone(),
        authorized: true,
    }));
    route(&mut domain, &env);
    let row = domain.forge.follow_task(task).expect("held follow");
    assert_eq!(row.pending.as_ref(), Some(&act));
    assert_eq!(row.queue.len(), 1);
    let notices = crate::tests::drive_task(
        &mut domain,
        &env,
        jig_domain_tasks::Event::Release {
            reply_to: ReplyTo::new(request),
            by: tasks::Party::Person(OPERATOR),
            operation: jig_domain_tasks::Release { task, revision: None, again: None, message: None },
        },
    );
    let mut decision = Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::tests::route_requests_for_test(&mut domain, &env, &mut decision, notices);
    crate::tests::accept_test_decision(&mut domain, &env.limits.journal, decision, true);
    offer_procedure(&mut domain, &env, task);
    route(&mut domain, &env);
    let row = domain.forge.follow_task(task).expect("released follow");
    assert_eq!(row.pending, None);
    assert!(row.queue.is_empty());
    assert!(!domain.forge.inspection_follow_held(task));
}
