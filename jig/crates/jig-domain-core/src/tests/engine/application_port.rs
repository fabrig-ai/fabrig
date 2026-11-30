//! Outputs to the application keep the mark of the decision that produced them.

use super::{Engine, Event, Request, SEED, application, config, engine, environment, fixtures, fresh_engine};
use crate::engine::{Peer, party};
use crate::{Limits, ProjectCharters, ProjectChartersFault, Record, Write};
use jig_domain_contract::{
    Connector,
    ops::{Act, Actor, Op},
    requests::ApplicationScope,
};
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Env, List, Queue, ReplyTo, Token, Wall};

fn enter(engine: &mut Engine, env: &Env<Limits>, input: application::In) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, Event::Application(input), &mut out);
    out
}

#[test]
fn project_creation_and_period_keep_distinct_decisions() {
    const SOURCE: Connector = Connector(1);
    const PROJECT: u32 = 2;
    const POLICY: u32 = 1;
    const OWNER: u64 = 1;
    const REPLY: Token = Token::new(31);
    const BUDGET: u64 = 50;
    let mut env = environment();
    env.wall = Wall::from_nanos(10);
    env.limits.authority.projects = 2;
    env.limits.people.projects = 3;
    let mut cfg = config(SEED);
    cfg.grants = Box::new([people::ActGrant { connector: SOURCE.0, may: Box::new([people::ActKind::MakeProject]) }]);
    cfg.defaults.policies = skein_lib::Map::with_capacity(1);
    let mut policy = cfg.seed_projects.first().expect("seed project").policy.clone();
    policy.permissions = Box::new([]);
    let period_spend = policy.policy.period_spend;
    cfg.defaults.policies.insert(POLICY, policy).expect("one configured policy");
    let owner = fixtures::newcomer();
    cfg.owners = Box::new([people::InitialOwner { project: people::DEPLOYMENT, identity: owner.key.clone() }]);
    let declarations = crate::tests::empty_declarations(&cfg);
    let mut engine = Engine::new(cfg, &declarations, &env.limits).expect("configured application");
    fixtures::open_core(&mut engine.core, &env);
    let mut signed_in = Queue::uncapped();
    let sign_in = party::In::SignIn { until: None, held: None, reply_to: ReplyTo::new(REPLY), identity: owner };
    engine::step(&mut engine, &env, Event::Party(sign_in), &mut signed_in);
    let act = Act::one(
        Actor::Deployment { connector: SOURCE, key: [17; 16], reply: Some(ReplyTo::new(REPLY)) },
        ApplicationScope::Deployment,
        Op::MakeProject { maker: Some(OWNER), name: "Another project".into(), policy: POLICY },
    );
    let made =
        enter(&mut engine, &env, application::In::Act { act: Box::new(act), carrying: None, models: Box::new([]) });
    let mut projects = 0_u32;
    let mut acted = 0_u32;
    for output in &made {
        if let Request::Held(Peer::Application(application::Out::ProjectMade { project: PROJECT, period })) = output {
            assert_eq!(*period, application::FundingPeriod { number: 1, began: env.wall, next: None, period_spend },);
            projects = projects.checked_add(1).expect("one project");
        }
        if let Request::Held(Peer::Application(application::Out::Acted {
            to,
            outcome: people::Outcome::ProjectMade { project: PROJECT },
        })) = output
            && *to == ReplyTo::new(REPLY)
        {
            acted = acted.checked_add(1).expect("one act reply");
        }
    }
    assert_eq!(projects, 1, "project notification is held: {made:?}");
    assert_eq!(acted, 1, "deployment answer is held at the application's reply: {made:?}");

    let next = Wall::from_nanos(90);
    let out = enter(
        &mut engine,
        &env,
        application::In::Period { project: PROJECT, period: 2, budget: BUDGET, next: Some(next) },
    );
    let mut renewed = false;
    let mut retired = false;
    for output in &out {
        if let Request::Write(Write::Save(Record::Tasks(tasks::Stored::Ledger(row)))) = output
            && row.funder == (tasks::Funder::Period { project: PROJECT, period: 2 })
            && row.numbers.budget == BUDGET
            && let Some(times) = row.period
            && times.next == Some(next)
        {
            renewed = true;
        }
        if let Request::Write(Write::Save(Record::Tasks(tasks::Stored::ClosedLedger(row)))) = output
            && row.funder == (tasks::Funder::Period { project: PROJECT, period: 1 })
            && row.closed
        {
            retired = true;
        }
        if let Request::Held(Peer::Application(_)) | Request::Now(Peer::Application(_)) = output {
            panic!("period changes funding, not projects: {output:?}");
        }
    }
    assert!(renewed, "the new period and its next boundary are written: {out:?}");
    assert!(retired, "renewing retires the previous period: {out:?}");
}

#[test]
fn status_answers_with_allocated_numbers_and_held_transcript_bytes() {
    const REQUEST: Token = Token::new(78);
    let env = environment();
    let mut engine = fresh_engine(&env.limits);
    fixtures::open_core(&mut engine.core, &env);
    let commits = engine.core.counters.deployment().commits + 1;
    engine::seal(&mut engine, true, &mut Queue::uncapped());
    let messages = crate::fresh(&mut engine.core.counters, crate::Family::Message).expect("allocate a message");
    engine.core.begin_transcript(1, 1, None);
    let allowance = u64::from(engine.core.settings.resume_bytes) + u64::from(engine.core.settings.tail_bytes);

    let mut out = enter(&mut engine, &env, application::In::Status { request: REQUEST });
    let Some(Request::Now(Peer::Application(application::Out::Status { request, deployment, transcript_bytes }))) =
        out.pop()
    else {
        panic!("status answers now");
    };
    assert_eq!(request, REQUEST);
    assert_eq!((deployment.messages, deployment.commits, transcript_bytes), (messages, commits, allowance));
    assert!(out.is_empty(), "the snapshot advances no work");
}

#[test]
fn stopping_and_settled_stopping_keep_their_held_reports() {
    let mut env = environment();
    let wait = Duration::from_secs(30);
    env.limits.fleet.restart_wait = wait;
    for settled in [false, true] {
        let mut engine = fresh_engine(&env.limits);
        fixtures::open_core(&mut engine.core, &env);
        if settled {
            assert!(enter(&mut engine, &env, application::In::Settling).is_empty());
        }
        let mut out = enter(&mut engine, &env, application::In::Stopping);
        let finishing = crate::effects::projections::finish_decision(&mut engine.core, &env);
        engine::hosts::emit(&mut engine.core, &env, finishing, &mut out);
        let mut reports = Queue::uncapped();
        for output in &out {
            if let Request::Held(Peer::Application(report)) = output {
                reports.push(report);
            }
        }
        if settled {
            let Some(application::Out::Restarting { wait: got }) = reports.pop() else {
                panic!("the restart word is held first: {out:?}");
            };
            assert_eq!(*got, wait);
        }
        let Some(application::Out::Drained) = reports.pop() else {
            panic!("the drain is held: {out:?}");
        };
        assert!(reports.is_empty(), "one drain and at most one restart word");
    }
}

#[test]
fn charter_refusal_and_notes_index_are_now() {
    const UNKNOWN: u32 = 90;
    const REVISION: u64 = 12;
    const OWNER: Token = Token::new(88);
    let env = environment();
    let mut engine = fresh_engine(&env.limits);
    fixtures::open_core(&mut engine.core, &env);
    let mut out = enter(
        &mut engine,
        &env,
        application::In::Charters(ProjectCharters {
            project: UNKNOWN,
            revision: REVISION,
            source: Box::new([]),
            charters: Box::new([]),
            composed: Box::new([]),
        }),
    );
    let Some(Request::Now(Peer::Application(application::Out::ChartersRefused {
        project: UNKNOWN,
        revision: REVISION,
        fault: ProjectChartersFault::Unknown,
    }))) = out.pop()
    else {
        panic!("the charter set is refused now")
    };
    assert!(out.is_empty());

    let mut scopes = List::with_capacity(1);
    scopes.push(notes::Scope::Deployment).expect("one scope");
    let out = enter(&mut engine, &env, application::In::Index { owner: OWNER, scopes, most: 2 });
    let load = super::notes_page(&out, super::notes_lines());
    let line = super::line(7);
    let loaded = super::notes_records(Box::new([Record::Notes(notes::Record::Line(line.clone()))]), false);
    let mut out = super::notes_terminal(&mut engine, &env, load, loaded);
    let Some(Request::Now(Peer::Application(application::Out::Indexed { owner, lines, more }))) = out.pop() else {
        panic!("one immediate index answer");
    };
    assert_eq!((owner, lines.as_slice(), more), (OWNER, &[line][..], 0));
    assert!(out.is_empty());
}
