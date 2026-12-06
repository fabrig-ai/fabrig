//! A finding's grouped person question and its one-use repair choice (domain/escalations.md, 2–7).
use super::*;
use forge_top::{self as forge, settings as s};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_service_vocabulary::{family, forges};
use w::Record as _;

pub(super) const CALL: &str = r#"{"act":"escalate","numbers":[4,5],"question":"Two tests broke in temper. Repair them?","context":"Both fail since S7 landed.","choices":["A repair goal","Backlog them"],"noun":"reds","phrase":"in temper","repair":0,"because":"decision"}"#;
const SPEC: &str = "Two tests broke in temper. Repair them?\n\nBoth fail since S7 landed.\n\nChoice: A repair goal (recommended)\nChoice: Backlog them\nFindings: 2/4 2/5\nGroup: reds · in temper";

fn question(world: &mut World, by: &engine::Assignment, name: u64, input: &str) -> (u64, engine::CallAnswer) {
    let answer = finding_call(world, by, name, input);
    let Ok(forge::FindingDone::Escalated(task)) = reply(&answer).result else { panic!("{answer:?}") };
    (task, answer)
}
pub(super) fn reply(answer: &engine::CallAnswer) -> &forge::FindingReply {
    let engine::CallAnswer::Finding(answer) = answer else { panic!("finding answer") };
    let engine::FindingToolAnswer::Write(reply) = answer.as_ref() else { panic!("finding write") };
    reply
}
pub(super) fn finding_call(world: &mut World, by: &engine::Assignment, name: u64, input: &str) -> engine::CallAnswer {
    world.scripted_call(by, name, repairs::call(by, input).tool)
}
fn escalation(world: &World, number: u64) -> Option<&forge::Escalation> {
    let Record::Forge { row } = world.store.rows.get(&Key::Forge(forge::Key::Escalation { task: number }))? else {
        panic!("escalation record")
    };
    let forge::Stored::Escalation(row) = row.as_ref() else { panic!("escalation row") };
    Some(row)
}
pub(super) fn report(world: &mut World, number: u64, words: &[u8], key: u8) {
    let project = task(world, number).project;
    let revision = task(world, number).revisions.person;
    act(
        world,
        key,
        project,
        jig_domain_contract::ops::Op::AnswerPerson {
            task: number,
            revision,
            result: people::PersonResult::Report { words: words.into() },
        },
    );
}
fn act(world: &mut World, key: u8, project: u32, operation: jig_domain_contract::ops::Op) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(key))),
                sign_in: world.signed_in.expect("owner"),
                key: [key; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Project(project),
            operation,
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.until(Until::Ready);
}

#[test]
fn the_triagers_question_is_a_person_delegate_and_replays_without_a_second_task() {
    let (mut world, triager) = project_two([Some(1), Some(1)]);
    let made = repairs::call(&triager, CALL);
    world.protocol.defer_render = true;
    let event = world.protocol.call(Token::new(7), triager.task, triager.attempt, 180, made.clone());
    world.send(event);
    let mut atomic = false;
    for tick in 0..=LANDING_TICKS {
        if tick != 0 {
            world.tick();
        }
        for (_, writes) in &world.store.pending {
            let questions = writes.iter().filter(|write| matches!(write, engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Escalation(_)))).count();
            if questions != 0 {
                let links = writes.iter().filter(|write| matches!(write, engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Finding(row) if row.escalation.is_some()))).count();
                assert_eq!((questions, links), (1, 2));
                assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) if matches!(row.executor(), tasks::Executor::Person(_)))));
                assert!(writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Call { answer: forge::CallPayload::Finding(_), .. }))));
                atomic = true;
            }
        }
        if !world.protocol.pending_renders.is_empty() && world.store.pending.is_empty() {
            break;
        }
    }
    assert!(
        atomic,
        "task, named response and both membership links share one commit: {:?}",
        world.protocol.answers.last()
    );
    let candidates: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|row| {
            if let Record::Forge { row } = row
                && let forge::Stored::Escalation(row) = row.as_ref()
            {
                Some(row.task)
            } else {
                None
            }
        })
        .collect();
    let [number] = candidates.as_slice() else { panic!("one escalation: {candidates:?}") };
    let number = *number;
    let row = task(&world, number);
    assert_eq!(row.executor(), tasks::Executor::Person(tasks::PersonAddress::Person(1)));
    assert_eq!(row.requester, tasks::Party::Task(triager.task));
    assert_eq!(row.funder, tasks::Funder::Task(triager.task));
    assert_eq!(row.numbers.budget, 0);
    assert_eq!(row.authority.tools, tasks::Tools(0));
    assert!(row.authority.grants.is_empty());
    assert_eq!(row.authority.delegation.tasks, 0);
    assert_eq!(row.authority.delegation.depth, 0);
    assert_eq!(row.contract, tasks::Contract::Report { words: 4096 });
    assert_eq!(&*row.spec.words, SPEC.as_bytes());
    assert_eq!(&*escalation(&world, number).unwrap().findings, &[4, 5]);
    for finding in [4, 5] {
        assert_eq!(repairs::row(&world, finding).escalation, Some(number));
    }
    let before = task(&world, triager.task).delegates.clone();
    world.protocol.defer_render = false;
    world.restart_same();
    world.until(Until::Ready);
    let event = world.protocol.call(Token::new(7), triager.task, triager.attempt, 180, made);
    world.send(event);
    world.until(Until::Ready);
    assert_eq!(&*task(&world, triager.task).delegates, &*before);
    let host = temper_engine_smith::answer(world.answers.last().expect("replayed answer"));
    assert_eq!(host.text(), format!("Escalation {number} made for findings 2/4, 2/5.").as_bytes());
    assert!(!host.error());
    world.close();
}

fn project_two(blamed: [Option<u64>; 2]) -> (World, engine::Assignment) {
    let mut world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits {
            kinds: true,
            person_executor: true,
            second_project: true,
            result_bytes: Some(4096),
            message_inbox_bytes: Some(16384),
            inbox_messages: Some(16),
            spec_bytes: Some(4096),
            tasks: Some(12),
            slots: Some(3),
            ..StoryLimits::default()
        },
    );
    let rows = [4, 5]
        .into_iter()
        .zip(blamed)
        .map(|(number, person)| {
            let mut row = repairs::finding(number);
            row.project = 2;
            row.blame.as_mut().expect("red blame").landings = Box::new([forge::BlamedLanding {
                members: Box::new([]),
                commit: [1; 32],
                goals: Box::new([forge::BlamedGoal { goal: 7, person, milestone: None }]),
            }]);
            Record::Forge { row: Box::new(forge::Stored::Finding(row)) }
        })
        .collect();
    world.store.seed(rows, Box::new([]));
    world.sign_in();
    world.send(engine::Event::Party(engine::PartyInput::Period { project: 2, period: 1, budget: 1000, next: None }));
    world.send(protocol::hello_slots(Token::new(7), 3, Box::new([])));
    let intent = world.chat(2, b"Triage project two's findings");
    let scope = intent.scope;
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("triager")
    };
    batch[0].label = 3;
    batch[0].flags.conversation = false;
    batch[0].flags.ended_by = people::EndedBy::Standing;
    let triager = assigned_chat(
        &mut world,
        92,
        jig_domain_people::PartyIntent::one(
            scope,
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
    repairs::save_in(
        &mut world,
        2,
        15,
        &s::Value::ProjectTriager(s::ProjectTriager { owner: s::AreaOwner::Charter(1) }),
        93,
    );
    (world, triager)
}

#[test]
fn mixed_or_unreachable_culprits_ask_the_triagers_person() {
    for blame in [[Some(200), Some(201)], [Some(200), Some(200)]] {
        let (mut world, triager) = project_two(blame);
        let (number, _) = question(&mut world, &triager, 200, CALL);
        assert_eq!(task(&world, number).executor(), tasks::Executor::Person(tasks::PersonAddress::Person(1)));
        world.close();
    }
}

#[test]
fn the_repair_choice_is_single_use_and_its_goal_takes_no_ordinary_slot() {
    const RECONFIRMED: u32 = 6;
    const REASSIGNED: u32 = 7;
    const EXPIRED: skein_forge::api::Commit = [0xab; 32];
    let landing = forge::BlamedLanding {
        members: Box::new([]),
        commit: EXPIRED,
        goals: Box::new([forge::BlamedGoal { goal: 91, milestone: Some(81), person: Some(1) }]),
    };
    let extra = [RECONFIRMED, REASSIGNED]
        .into_iter()
        .map(|number| {
            let mut row = repairs::finding(number);
            row.signature.as_mut().expect("tier signature").source = b"slow".as_slice().into();
            row.blame = Some(forge::FindingBlame {
                strength: forge::BlameStrength::Owned,
                landings: Box::new([landing.clone()]),
                moved: None,
            });
            row
        })
        .collect();
    let (mut world, triager) = repairs::with_question_findings(extra);
    let answer = finding_call(&mut world, &triager, 180, r#"{"act":"repair","numbers":[1],"words":"First repair"}"#);
    let Ok(forge::FindingDone::Repaired(first)) = reply(&answer).result else { panic!("{answer:?}") };
    let members = [4, 5, RECONFIRMED, REASSIGNED];
    let mut group: serde_json::Value = serde_json::from_str(CALL).expect("escalation fixture");
    group["numbers"] = serde_json::json!(members);
    let (number, _) = question(&mut world, &triager, 181, &group.to_string());
    for number in members {
        let holding = repairs::row(&world, number).holding.as_ref().expect("escalated finding is settled");
        assert_eq!((holding.holder, &holding.state, holding.due), (None, &forge::HoldingState::Settled, None));
    }
    for (at, input) in [
        r#"{"act":"route","number":4,"goal":1}"#,
        r#"{"act":"backlog","number":4}"#,
        r#"{"act":"drop","number":4,"reason":"Not useful"}"#,
        r#"{"act":"blame","number":4,"why":"Wrong landing"}"#,
        r#"{"act":"repair","numbers":[5],"words":"Fix test five"}"#,
        CALL,
    ]
    .into_iter()
    .enumerate()
    {
        let answer = finding_call(&mut world, &triager, 182 + u64::try_from(at).unwrap(), input);
        let text = temper_engine_smith::answer(&answer);
        assert!(text.error());
        assert_eq!(
            text.text(),
            format!("finding 1/{} is in escalation {number}, still open", if at == 4 { 5 } else { 4 }).as_bytes()
        );
    }
    report(&mut world, number, b"A repair goal", 94);
    assert!(escalation(&world, number).expect("answered escalation").answered);
    for number in members {
        let holding = repairs::row(&world, number).holding.as_ref().expect("finding returned to its holder");
        assert_eq!((holding.holder, holding.generation), (Some(triager.task), 2));
    }
    let words = "Repair test four after the parser change\n\nThe owner chose to repair the parser.\nKeep the existing accepted inputs.";
    let mut input = serde_json::json!({"act": "repair", "numbers": [4, RECONFIRMED], "words": words});
    let answer = finding_call(&mut world, &triager, 190, &input.to_string());
    assert_eq!(
        reply(&answer).result,
        Err(forge::FindingRefusal::Words(b"ask before repairing finding 1/4 again".as_slice().into()))
    );
    assert_unauthorized(&mut world, &triager, 191, number, 3);
    assert_unauthorized(&mut world, &triager, 192, number + 1, 4);
    assert_eq!(repairs::row(&world, 4).state, forge::FindingState::New);
    assert!(escalation(&world, number).expect("approval remains after refusals").answered);

    reconfirm_answered_blame(&mut world, &triager, number, RECONFIRMED, REASSIGNED, landing);

    input["answered"] = number.into();
    let answer = finding_call(&mut world, &triager, 198, &input.to_string());
    let goal = repairs::made(&answer);
    assert!(task(&world, goal).spec.words.starts_with(format!("{words}\n\nRepository: ").as_bytes()));
    for (member, attempts) in [(4, 3), (RECONFIRMED, 1)] {
        let row = repairs::row(&world, member);
        assert_eq!((row.state, row.goal, row.escalation), (forge::FindingState::Routed, Some(goal), None));
        let repair = row.repair.as_ref().expect("approved repair");
        assert!(repair.answered);
        assert_eq!(repair.attempts, attempts);
    }
    assert!(escalation(&world, number).is_none());
    assert_eq!(repairs::row(&world, 5).escalation, None);
    assert_unauthorized(&mut world, &triager, 199, number, 5);
    let answer = finding_call(&mut world, &triager, 200, r#"{"act":"repair","numbers":[5],"words":"Fix test five"}"#);
    assert_eq!(
        reply(&answer).result,
        Err(forge::FindingRefusal::Words(
            format!("project 1 has its 1 repairs live: task {first}").into_bytes().into()
        ))
    );
    // Let the tier's baseline finish before the restart oracle compares the settled rows.
    tiers::baseline(&mut world);
    world.close();
}

fn reconfirm_answered_blame(
    world: &mut World,
    triager: &engine::Assignment,
    number: u64,
    confirmed: u32,
    reassigned: u32,
    landing: forge::BlamedLanding,
) {
    for (name, why) in [(193, "No landing explains this"), (194, "A second check found no culprit")] {
        let input = serde_json::json!({"act": "blame", "number": 4, "why": why});
        let answer = finding_call(world, triager, name, &input.to_string());
        assert_eq!(reply(&answer).result, Ok(forge::FindingDone::Blamed));
        let blame = repairs::row(world, 4).blame.as_ref().expect("recorded move to no landing");
        assert_eq!(blame.strength, forge::BlameStrength::Moved);
        assert!(blame.landings.is_empty());
        assert_eq!(
            blame.moved.as_ref(),
            Some(&forge::BlameMove { by: forge::Filer::Task(triager.task), why: why.as_bytes().into() })
        );
    }
    assert_eq!(repairs::row(world, 4).escalation, Some(number));

    let moved_off = serde_json::json!({"act": "blame", "number": reassigned, "why": "Unrelated to the landing"});
    let answer = finding_call(world, triager, 195, &moved_off.to_string());
    assert_eq!(reply(&answer).result, Ok(forge::FindingDone::Blamed));
    assert_eq!(repairs::row(world, reassigned).escalation, None);
    assert_unauthorized(world, triager, 196, number, reassigned);

    let why = "The retained goal matches the test history";
    let hex = String::from_utf8(forge::commit_text(&landing.commit).into_vec()).expect("commit text");
    let confirm = serde_json::json!({"act": "blame", "number": confirmed, "commit": hex, "why": why});
    let answer = finding_call(world, triager, 197, &confirm.to_string());
    assert_eq!(reply(&answer).result, Ok(forge::FindingDone::Blamed));
    let row = repairs::row(world, confirmed);
    assert_eq!(
        row.blame,
        Some(forge::FindingBlame {
            strength: forge::BlameStrength::Moved,
            landings: Box::new([landing]),
            moved: Some(forge::BlameMove { by: forge::Filer::Task(triager.task), why: why.as_bytes().into() }),
        })
    );
    assert_eq!(row.escalation, Some(number));
    let approval = escalation(world, number).expect("same approval");
    assert!(approval.answered);
    assert_eq!(&*approval.findings, &[4, 5, confirmed]);
}

fn assert_unauthorized(world: &mut World, triager: &engine::Assignment, call: u64, task: u64, finding: u32) {
    let words = format!(r#"{{"act":"repair","numbers":[{finding}],"words":"Try a repair","answered":{task}}}"#);
    let answer = finding_call(world, triager, call, &words);
    assert_eq!(
        reply(&answer).result,
        Err(forge::FindingRefusal::Words(
            format!("escalation {task} authorizes no repair of finding 1/{finding}").into_bytes().into()
        ))
    );
}

pub(super) fn areas(triager: s::AreaOwner) -> s::Value {
    s::Value::ProjectAreas(s::ProjectAreas {
        areas: Box::new([
            s::Area { name: b"tests".as_slice().into(), words: b"Test failures".as_slice().into(), owner: triager },
            s::Area {
                name: b"owners".as_slice().into(),
                words: b"Project owners".as_slice().into(),
                owner: s::AreaOwner::Role(0),
            },
        ]),
    })
}

#[test]
fn hand_and_area_save_remove_links_then_a_party_escalates_from_the_client_wire() {
    let (mut world, triager) = project_two([None, None]);
    repairs::save_in(&mut world, 2, 14, &areas(s::AreaOwner::Task(triager.task)), 94);
    let answer =
        finding_call(&mut world, &triager, 180, r#"{"act":"hand","number":5,"area":"tests","why":"Its tests"}"#);
    assert!(matches!(reply(&answer).result, Ok(forge::FindingDone::Handed(_))), "{answer:?}");
    let (number, _) = question(&mut world, &triager, 181, CALL);
    let answer =
        finding_call(&mut world, &triager, 182, r#"{"act":"hand","number":4,"area":"owners","why":"Owners decide"}"#);
    assert!(matches!(reply(&answer).result, Ok(forge::FindingDone::Handed(forge::Holder::Role(0)))), "{answer:?}");
    assert_eq!(&*escalation(&world, number).unwrap().findings, &[5]);
    assert_eq!(repairs::row(&world, 4).escalation, None);
    repairs::save_in(&mut world, 2, 14, &areas(s::AreaOwner::Role(0)), 95);
    assert!(escalation(&world, number).unwrap().findings.is_empty());
    assert_eq!(repairs::row(&world, 5).escalation, None);
    let act = w::Escalate {
        more: skein_lib::List::from_boxed(Box::new([5])),
        question: b"Two tests broke in temper. Repair them?".as_slice().into(),
        context: b"Both fail since S7 landed.".as_slice().into(),
        choices: skein_lib::List::from_boxed(Box::new([
            b"A repair goal".as_slice().into(),
            b"Backlog them".as_slice().into(),
        ])),
        noun: b"reds".as_slice().into(),
        phrase: b"in temper".as_slice().into(),
        repair: Some(0),
        because: w::EscalateBecause::Decision,
    };
    let record = wire::requesting(&w::Requesting {
        request: w::Request::TriageFinding(w::TriageFinding { project: 2, number: 4, act: w::Triage::Escalate(act) }),
    });
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        jig_protocol_engine_clients::ToApplication::Request {
            reply_to: ReplyTo::new(Token::new(96)),
            sign_in: world.signed_in.expect("owner"),
            key: [96; 16],
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            scope: jig_domain_contract::requests::ApplicationScope::Project(2),
            record,
            digest: [96; 32],
            carried: None,
        },
        &forges::Forges::with_capacity(0),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .expect("decode the party's escalation");
    world.send(event);
    world.until(Until::Ready);
    let outcome = world.finding_triages.last().expect("the party's triage outcome");
    let forge::TriageFindingAnswer::Escalated(owners) = *outcome else { panic!("{outcome:?}") };
    let bytes = family::answer(
        Some(engine::ApplicationAnswer::TriageFinding(outcome.clone())),
        &w::CEILINGS,
        &jig_client_protocol_wire::CEILINGS,
    )
    .expect("encode the committed triage outcome");
    assert_eq!(
        w::Answer::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&bytes))
            .expect("decode the party's answer")
            .outcome,
        w::Outcome::Triaged(w::Triaged { goal: None, escalation: Some(owners) }),
    );
    let row = task(&world, owners);
    assert_eq!(row.executor(), tasks::Executor::Person(tasks::PersonAddress::Role(0)));
    assert_eq!(row.requester, tasks::Party::Person(1));
    assert_eq!(row.numbers.budget, 0);
    assert_eq!(row.contract, tasks::Contract::Report { words: 4096 });
    assert_eq!(&*row.spec.words, SPEC.as_bytes());
    assert_eq!(escalation(&world, owners).expect("stored escalation").by, forge::Filer::Party(1));
    for finding in [4, 5] {
        assert_eq!(repairs::row(&world, finding).escalation, Some(owners));
    }
    world.close();
}

#[test]
fn the_wrong_report_and_cancelling_both_remove_repair_authorization() {
    let (mut world, triager) = repairs::with_questions();
    for (at, cancelled) in [false, true].into_iter().enumerate() {
        let name = 180 + u64::try_from(at).unwrap() * 2;
        let (number, _) = question(&mut world, &triager, name, CALL);
        let key = 94 + u8::try_from(at).unwrap();
        if cancelled {
            act(
                &mut world,
                key,
                1,
                jig_domain_contract::ops::Op::Cancel {
                    task: number,
                    reason: b"Withdraw the question".as_slice().into(),
                    grace: None,
                },
            );
        } else {
            report(&mut world, number, b"Backlog them", key);
        }
        assert!(escalation(&world, number).is_none());
        for member in [4, 5] {
            assert_eq!(repairs::row(&world, member).escalation, None);
        }
        assert_unauthorized(&mut world, &triager, name + 1, number, 4);
    }
    world.close();
}

#[test]
fn a_refused_question_changes_no_findings_or_delegates() {
    let (mut world, triager) = project_two([None, None]);
    let too_much_context = CALL.replace("Both fail since S7 landed.", &"x".repeat(4096));
    let answer = finding_call(&mut world, &triager, 180, &too_much_context);
    assert_eq!(temper_engine_smith::answer(&answer).text(), b"Refused: spec");
    assert!(task(&world, triager.task).delegates.is_empty());
    repairs::save_in(&mut world, 2, 14, &areas(s::AreaOwner::Role(0)), 94);
    let answer =
        finding_call(&mut world, &triager, 181, r#"{"act":"hand","number":5,"area":"tests","why":"Their tests"}"#);
    assert!(matches!(reply(&answer).result, Ok(forge::FindingDone::Handed(_))), "{answer:?}");
    let before = [4, 5].map(|number| repairs::row(&world, number).clone());
    let answer = finding_call(&mut world, &triager, 182, CALL);
    assert_eq!(temper_engine_smith::answer(&answer).text(), b"finding 2/5 is not yours: its owner is role 0");
    assert!(task(&world, triager.task).delegates.is_empty());
    assert_eq!([4, 5].map(|number| repairs::row(&world, number).clone()), before);
    assert!(!world.store.rows.keys().any(|key| matches!(key, Key::Forge(forge::Key::Escalation { .. }))));
    world.close();
}
