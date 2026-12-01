//! A proposal is judged at the entrance, not at call staging or replay.
use super::*;
use crate::settings::{self as s, Edit, Item, Setting};
use jig_domain_contract::requests::{self, ApplicationScope};

const WORDS: &[u8] = b"the new limits leave the project no room";
const TOOL: &[u8] = b"propose_settings";

fn assigned_at_entrance() -> (Engine, Env<Limits>, Token) {
    let (engine, env, assembled) = committed_claim_with_entrance(0, true);
    assign(engine, env, assembled)
}

fn propose_call(attempt: Token, name: &[u8]) -> host::In {
    let host::In::Call(mut call) = staged(attempt, name) else { panic!("a staged call") };
    call.tool = TOOL.into();
    host::In::Call(call)
}

#[test]
fn a_whole_run_proposal_asks_before_room_and_refuses_without_changing_state() {
    let (mut engine, env, attempt) = assigned_at_entrance();
    let (to, key) = admit_staged(&mut engine, &env, attempt, b"final settings part");
    let right = to.into_token();
    let item = Item { setting: Setting::Charter(1), edit: Edit::Reset };
    let change = s::Proposed { against: 1, items: Box::new([item.clone()]), reason: b"review".as_slice().into() };
    let (op, carrying) = change.into_act_parts();
    let act =
        ops::Act::one(ops::Actor::Run { call: key, reply: ReplyTo::new(right) }, ApplicationScope::Project(1), op);
    let hash = BuildHasherDefault::<DefaultHasher>::default();
    let before = hash.hash_one(&engine.core);
    let mut out = step(
        &mut engine,
        &env,
        Event::Hosting(Hosting::Act { act: Box::new(act), carrying: Some(carrying), models: Box::new([]) }),
    );
    let Some(Request::AskApplication(ask)) = out.pop() else { panic!("a whole proposal asks: {out:?}") };
    assert!(ask.roles.is_none() && out.is_empty());
    let facts = ask.settings.expect("a run's settings facts");
    assert_eq!(facts.items.as_ref(), &[item]);
    assert_eq!(facts.names.as_ref(), &[(1, "Project 1".into())]);
    assert!(facts.values.preview().charter(1, &[], &env.limits).is_some());
    let out = step(
        &mut engine,
        &env,
        Event::Application(application::In::EntranceJudged {
            reply: ask.reply,
            verdict: application::ActVerdict::Refused { at: 0, setting: Setting::Charter(1), words: WORDS.into() },
        }),
    )
    .into_boxed();
    let [Request::Now(Peer::Application(application::Out::RunSettingsRefused { to, words }))] = out.as_ref() else {
        panic!("the application gets the original host reply and its words, but no write: {out:?}");
    };
    assert_eq!(*to, ReplyTo::new(right));
    assert_eq!(words.as_ref(), WORDS);
    assert_eq!(hash.hash_one(&engine.core), before, "no proposal or call record is kept by the refusal");
}

#[test]
fn a_non_final_part_is_only_a_staged_call() {
    let (mut engine, env, attempt) = assigned_at_entrance();
    let mut out = host(&mut engine, &env, FIRST, propose_call(attempt, b"more settings"));
    let Some(Request::Ask(
        CONNECTOR,
        jig_domain_contract::Ask::Requests(requests::Ask::Call {
            to, disposition: requests::Disposition::Fresh, ..
        }),
    )) = out.pop()
    else {
        panic!("staging only hands the call to its connector: {out:?}")
    };
    assert!(out.is_empty(), "no entrance ask accompanies a staged part");
    let answer = SettledCall {
        serial: 0,
        tool: TOOL.into(),
        answer: SettledAnswer::Host { error: false, body: b"Holding".as_slice().into() },
    };
    let resumed =
        step(&mut engine, &env, Event::Hosting(Hosting::Answered { to, answer: Some(answer.clone()) })).into_boxed();
    let [Request::Now(Peer::Host(FIRST, Down::Relayed { answer: Some(relayed), .. }))] = resumed.as_ref() else {
        panic!("answering the part only relays its holding answer: {resumed:?}");
    };
    assert_eq!(*relayed, answer);
}

#[test]
fn a_replayed_proposal_call_does_not_repeat_the_entrance() {
    let (mut engine, env, attempt) = assigned_at_entrance();
    let (to, key) = admit_staged(&mut engine, &env, attempt, b"kept settings proposal");
    let to = retain_part(&mut engine, &env, to, key);
    let call = SettledCall {
        serial: 0,
        tool: TOOL.into(),
        answer: SettledAnswer::Host { error: false, body: b"Proposed".as_slice().into() },
    };
    let mut settlement = step(&mut engine, &env, Event::Hosting(Hosting::Rendered { to, key, call }));
    let Some(Request::Write(_)) = settlement.pop() else {
        panic!("the call settles before replay");
    };
    let Some(Request::Held(Peer::Resume(resume))) = settlement.pop() else { panic!("durable replay") };
    assert!(settlement.is_empty());
    drop(step(&mut engine, &env, Event::Resume(resume)));
    engine::reclaim(&mut engine);
    let replay = host(&mut engine, &env, FIRST, propose_call(attempt, b"retry proposal")).into_boxed();
    let [
        Request::Held(Peer::Resume(resume)),
        Request::Ask(CONNECTOR, jig_domain_contract::Ask::Requests(requests::Ask::Drop { owner: OWNER })),
    ] = replay.as_ref()
    else {
        panic!("the kept response is relayed instead of asking the application: {replay:?}")
    };
    let delivered = step(&mut engine, &env, Event::Resume(*resume)).into_boxed();
    let [Request::Now(Peer::Host(FIRST, Down::Relayed { answer: Some(answer), .. }))] = delivered.as_ref() else {
        panic!("the replay relays its kept response: {delivered:?}")
    };
    assert_eq!(answer.tool.as_ref(), TOOL);
    assert_eq!(answer.answer, SettledAnswer::Host { error: false, body: b"Proposed".as_slice().into() });
}
