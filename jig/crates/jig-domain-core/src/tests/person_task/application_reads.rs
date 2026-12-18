//! The in-process reads of projectless work (jig/docs/design/domain/engine/peers.md, 1).
use super::*;
use crate::engine::{self, Engine, Event, party};
use application::{AccountChoice, AccountLimit, Facts, Read, TaskWatch};

fn party_input(engine: &mut Engine, env: &Env<Limits>, input: party::In) -> Queue<Request> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, Event::Party(input), &mut out);
    out
}

fn held_facts(engine: &mut Engine, env: &Env<Limits>, read: Read) -> Facts {
    let to = Token::new(32);
    let mut out = party_input(engine, env, party::In::ReadFacts { reply: ReplyTo::new(to), read });
    let Some(Request::Held(Peer::Application(application::Out::Facts { reply, facts }))) = out.pop() else {
        panic!("read's held answer: {out:?}");
    };
    assert_eq!(reply.into_token(), to);
    assert!(out.is_empty(), "a read advances no work");
    facts
}

#[test]
fn application_facts_distinguish_person_and_deployment_reads() {
    let (mut core, env) = fixture();
    person_account(&mut core, &env, 1, 1, accounts::Kind::Key, None);
    person_account(&mut core, &env, 2, 2, accounts::Kind::Key, None);
    host_accounts(&mut core, &env, &[1, 2]);
    let task = make_person(&mut core, &env);
    core.lifecycle.set_opened_for_test(true);
    let mut engine = Engine::from_core(core);
    let Facts::PersonAccount(AccountChoice::NotTheirs) =
        held_facts(&mut engine, &env, Read::PersonAccount { party: OTHER, account: 2, charter: 1 })
    else {
        panic!("another party's account must be refused");
    };
    let Facts::PersonAccount(AccountChoice::Held(choice)) =
        held_facts(&mut engine, &env, Read::PersonAccount { party: PERSON, account: 2, charter: 1 })
    else {
        panic!("payer's read holds a later account");
    };
    assert_eq!((choice.account, choice.main.unwrap().model), (Some(2), 1));
    let Facts::DeploymentAccount(account) = held_facts(&mut engine, &env, Read::DeploymentAccount { provider: 2 })
    else {
        panic!("deployment account answer");
    };
    assert_eq!(account, None, "a person's account is not held by the deployment");
    for (charter, expected) in [(1, &[task][..]), (2, &[][..])] {
        let Facts::ProjectlessTasks(tasks) = held_facts(&mut engine, &env, Read::ProjectlessTasks { charter }) else {
            panic!("deployment task numbers");
        };
        assert_eq!(tasks.as_slice(), expected);
    }
}

#[test]
fn a_persons_only_account_is_the_default_choice() {
    let (mut core, env) = fixture();
    person_account(&mut core, &env, 1, 1, accounts::Kind::Key, None);
    host_accounts(&mut core, &env, &[1]);
    core.lifecycle.set_opened_for_test(true);
    let mut engine = Engine::from_core(core);
    let Facts::PersonAccount(AccountChoice::Default) =
        held_facts(&mut engine, &env, Read::PersonAccount { party: PERSON, account: 1, charter: 1 })
    else {
        panic!("the only account is the default, naming no llm");
    };
    let Facts::PersonAccount(AccountChoice::NotTheirs) =
        held_facts(&mut engine, &env, Read::PersonAccount { party: PERSON, account: 9, charter: 1 })
    else {
        panic!("an account nobody holds is not theirs");
    };
}

#[test]
fn deployment_charter_base_reads_follow_current_settings_without_overlay_words() {
    use crate::settings::{Changed, Overlay, Setting, Value};
    use jig_domain_contract::{ops::Reasons, settings::CharterPart};
    use skein_lib::Set;

    const WANTED: &[u8] = b"wanted";
    const BASE: &[u8] = b"Base instructions.";
    const REPLACED: &[u8] = b"Replacement instructions.";
    let (mut core, env) = fixture();
    let setting = Setting::Charter(1);
    let current = core.settings.current_mut();
    let default = current.defaults.get_mut(&setting).unwrap();
    let Value::Charter(charter) = &mut default.value else { panic!("a default charter") };
    charter.name = Some(WANTED.into());
    charter.policy.instructions = BASE.into();
    let part = CharterPart { on: Reasons::FIRST, instructions: b"Base part.".as_slice().into() };
    charter.parts = Box::new([part.clone()]);
    let mut other = default.clone();
    let Value::Charter(charter) = &mut other.value else { unreachable!() };
    charter.number = 2;
    charter.name = Some(b"not-requested".as_slice().into());
    current.defaults.insert(Setting::Charter(2), other.clone()).unwrap();
    let Value::Charter(charter) = &mut other.value else { unreachable!() };
    charter.number = 1;
    charter.name = Some(WANTED.into());
    charter.policy.instructions = REPLACED.into();

    let mut overlay = Overlay::empty();
    overlay.instructions = b"Added instructions.".as_slice().into();
    overlay.parts = Box::new([CharterPart { on: Reasons::RESULT, instructions: b"Added part.".as_slice().into() }]);
    let mut engine = Engine::from_core(core);
    for (revision, value, expected) in [
        (1, Some(Value::Overlay(Box::new(overlay))), Some(BASE)),
        (2, Some(other.value), Some(REPLACED)),
        (3, None, None),
    ] {
        engine.core.settings.current_mut().changes.insert(setting, Changed { value, revision }).unwrap();
        let mut names = Set::with_capacity(2);
        names.insert(WANTED.into()).unwrap();
        names.insert(b"missing".as_slice().into()).unwrap();
        let Facts::DeploymentCharterBases(bases) =
            held_facts(&mut engine, &env, Read::DeploymentCharterBases { names })
        else {
            panic!("charter bases answer");
        };
        if let Some(expected) = expected {
            let [base] = bases.as_ref() else { panic!("only the requested charter is present") };
            assert_eq!(base.name.as_ref(), WANTED);
            assert_eq!(base.instructions.as_ref(), expected);
            assert_eq!(base.parts.as_ref(), core::slice::from_ref(&part));
        } else {
            assert!(bases.is_empty(), "removal does not fall back to the default");
        }
    }
}

#[test]
fn application_task_watch_is_payer_scoped_and_carries_the_refused_runs_limit() {
    let (mut core, env) = fixture();
    person_account(&mut core, &env, 1, 1, accounts::Kind::Key, None);
    host_accounts(&mut core, &env, &[1]);
    let task = make_person(&mut core, &env);
    let mut engine = Engine::from_core(core);
    let mut out = party_input(&mut engine, &env, party::In::WatchTaskForApplication { task, party: OTHER, account: 1 });
    finish(&mut engine, &env, &mut out);
    let Some(Request::Held(Peer::Application(application::Out::TaskWatch(TaskWatch::Ended { task: ended })))) =
        out.pop()
    else {
        panic!("another party's watch must end without a document");
    };
    assert_eq!(ended, task);
    assert!(out.is_empty(), "no document reaches the other party");

    let mut out =
        party_input(&mut engine, &env, party::In::WatchTaskForApplication { task, party: PERSON, account: 1 });
    finish(&mut engine, &env, &mut out);
    let Some(Request::Held(Peer::Application(application::Out::TaskWatch(TaskWatch::Document(doc))))) = out.pop()
    else {
        panic!("the payer's initial Task document");
    };
    assert_eq!((doc.chip.number, doc.kept_account), (task, None));
    claim(&mut engine.core, &env, task, Some(1));
    let limit = Wall::from_nanos(900);
    account(&mut engine.core, &env.limits, accounts::Event::Limited { account: 1, reset: Some(Time::from_nanos(900)) });
    let mut out = Queue::uncapped();
    engine::core_event(
        &mut engine.core,
        &env,
        CoreEvent::Tasks(tasks::Event::Activation {
            reads_project: false,
            reply_to: ReplyTo::new(Token::new(1)),
            task,
            attempt: 1,
            end: tasks::End::Refused,
            saved: None,
            cause: tasks::Cause::Unpriced,
            stopped: jig_domain_tasks::RunStop::empty(),
        }),
        &mut out,
    );
    let mut refused = None;
    for request in &out {
        if let Request::Held(Peer::Application(application::Out::TaskWatch(TaskWatch::RunRefused {
            task,
            took,
            limit,
        }))) = request
        {
            assert!(refused.replace((*task, *took, *limit)).is_none(), "one refused attempt");
        }
    }
    assert_eq!(refused, Some((task, Some(1), Some(AccountLimit { until: Some(limit) }))));
    let mut out = party_input(&mut engine, &env, party::In::UnwatchTaskForApplication { task });
    engine.core.touch_task_number(&env.limits, task);
    finish(&mut engine, &env, &mut out);
    for request in &out {
        if let Request::Held(Peer::Application(application::Out::TaskWatch(_))) = request {
            panic!("an unwatched task delivers nothing");
        }
    }
}
