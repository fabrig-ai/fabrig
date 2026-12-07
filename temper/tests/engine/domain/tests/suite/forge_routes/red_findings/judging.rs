//! Routine repairs are judged in the act (temper/docs/design/domain/red-repairs.md, 4.1–4.2).
use super::{super::decided, *};
use forge_top as forge;
use skein_lib::Wall;
use temper_protocol_reaches::{Class, Kind};

pub(super) const PROJECT: u32 = 2;
pub(super) const FIRST: u32 = 4;
pub(super) const SECOND: u32 = 5;
pub(super) const TRIAGE_WORDS: &[u8] = b"Triage project two's findings";
const OWNER: u64 = 1;
const REPAIR: &str = r#"{"act":"repair","numbers":[4,5],"words":"Fix both failures"}"#;
const ASK: &[u8] = b"routine repairs ask in project 2: escalate findings 2/4, 2/5";
const DECIDE: &[u8] = b"routine repairs decide in project 2: repair findings 2/4, 2/5";
const QUESTION: &[u8] = b"Two tests broke in temper. Repair them?";

pub(super) fn world(words: &[u8], existing: Option<forge::Decided>) -> (World, engine::Assignment) {
    repairs::settled_project_two(words, vec![repairs::finding(FIRST), repairs::finding(SECOND)], existing)
}

pub(super) fn table(world: &mut World, project: u32, class: Class) {
    let class = match class {
        Class::Decide => "decide",
        Class::Ask => "ask",
        Class::MustAsk => "must-ask",
        Class::Wait => unreachable!("no wait in a written table"),
    };
    let text = format!("[defaults.reaches]\nfindings = '{class}'\n");
    decided::set_project_reaches(world, project, text.as_bytes(), true);
    // The classification is read from the new home; its new tier run is background work.
    settle_slow(world, 2);
}

fn hands_off(world: &mut World) {
    world.send(engine::Event::Forge(Box::new(forge::Event::SetDial {
        request: Token::new(301),
        token: Token::new(302),
        party: OWNER,
        project: PROJECT,
        position: forge::DialPosition::HandsOff,
    })));
    world.until(Until::Ready);
}

fn occupied() -> forge::Decided {
    forge::Decided {
        project: PROJECT,
        number: 1,
        party: OWNER,
        task: 99,
        at: Wall::EPOCH,
        question: b"Do the first work?".as_slice().into(),
        options: Box::new([]),
        took: None,
        why: Box::new([]),
        reach: decided::reach(Kind::Findings, Class::Ask, false),
        overturned: false,
        goal: None,
        answered: None,
    }
}

fn watch_decisions(world: &mut World, watch: Token) {
    use jig_domain_core::documents as d;
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher: watch,
        sign_in: world.signed_in.expect("owner"),
        subject: d::Watched::Application {
            scope: people::ApplicationScope::Project(PROJECT),
            connector: 0,
            subject: Token::new(forge::decided_subject(PROJECT)),
        },
        window: d::Window { rows: 8, after: None },
    }));
    world.until(Until::Ready);
    world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: watch }));
    world.until(Until::Ready);
    world.oracle_documents.clear();
}

#[test]
fn routine_repairs_decide_using_stock_or_the_persons_away() {
    const WATCH: Token = Token::new(903);
    const BEFORE_MULTIBYTE: usize = 399; // The 400-byte row limit cuts before the two-byte é.
    let prefix = "f".repeat(BEFORE_MULTIBYTE);
    for (away_on, under, class, words, why) in [
        (false, 8, Class::Decide, format!("{prefix}é\nMore detail."), prefix.as_str()),
        (true, 0, Class::Ask, "Fix both.\nMore detail.".into(), "Fix both."),
    ] {
        let input = serde_json::json!({"act":"repair","numbers":[FIRST,SECOND],"words":words});
        let (mut world, triager) = world(TRIAGE_WORDS, None);
        if away_on {
            table(&mut world, PROJECT, Class::Ask);
            hands_off(&mut world);
        }
        watch_decisions(&mut world, WATCH);
        let answer = escalations::finding_call(&mut world, &triager, 180, &input.to_string());
        let goal = repairs::made(&answer);
        let rows = decided::rows(&world);
        let [row] = rows.as_slice() else { panic!("one row for a named repair: {rows:?}") };
        assert_eq!(
            (row.project, row.party, row.task, row.goal, row.took),
            (PROJECT, OWNER, triager.task, Some(goal), Some(0))
        );
        assert_eq!(row.question.as_ref(), b"Start a repair for findings 2/4, 2/5?");
        assert_eq!(
            row.options.iter().map(AsRef::as_ref).collect::<Vec<_>>(),
            [b"Start the repair".as_slice(), b"Ask you"]
        );
        assert_eq!(row.why.as_ref(), why.as_bytes());
        assert_eq!(
            row.reach,
            temper_protocol_reaches::Reach {
                under,
                words: if under == 8 { skein_lib::Name::from_checked(b"routine repairs after landing") } else { None },
                ..decided::reach(Kind::Findings, class, away_on)
            }
        );
        assert!(row.reach.decided());
        assert!(world.oracle_documents.iter().any(|(watcher, doc)| *watcher == WATCH
            && matches!(doc, forge::Document::Decisions(view) if view.rows.iter().any(|row| row.goal == Some(goal)))));
        assert!(!world.store.rows.values().any(|record| matches!(record,
            Record::Forge { row } if matches!(row.as_ref(), forge::Stored::Call { answer: forge::CallPayload::Decided { .. }, .. }))));
        world.close();
    }
}

#[test]
fn repair_decisions_use_the_title_as_the_question() {
    const TITLE: &str = "Repair 10 tests that broke when handed-work tracking landed";
    const SORT: &str = "Fix both from their common cause.";
    const REPOSITORY: &str = "Repository: org/repo. Tier: tier-a.";
    const FALLBACK_TITLE: &str = "Repair 2 tests failing in tier-a";
    const FALLBACK_QUESTION: &str = "Start a repair for findings 2/4, 2/5?";
    const PAST_BOUND: usize = 61; // red-repairs.md, 4.4: one character past the title bound.
    const BEFORE_MULTIBYTE: usize = 399; // The 400-byte why limit cuts before the two-byte é.
    let too_long = "x".repeat(PAST_BOUND);
    let prefix = "f".repeat(BEFORE_MULTIBYTE);
    for (words, question, why, spec_prefix) in [
        (
            format!("{TITLE}\n\n{SORT}\nMore detail."),
            format!("{TITLE}?"),
            SORT,
            format!("{TITLE}\n\n{SORT}\nMore detail.\n\n{REPOSITORY}"),
        ),
        (
            format!("{too_long}\n\n{SORT}"),
            FALLBACK_QUESTION.to_owned(),
            too_long.as_str(),
            format!("{FALLBACK_TITLE}\n\n{too_long}\n\n{SORT}\n\n{REPOSITORY}"),
        ),
        (format!("{TITLE}\n\n"), format!("{TITLE}?"), "", format!("{TITLE}\n\n{REPOSITORY}")),
        (
            format!("Title\r\n\r\n{SORT}\r\nMore detail."),
            "Title?".to_owned(),
            SORT,
            format!("Title\n\n{SORT}\r\nMore detail.\n\n{REPOSITORY}"),
        ),
        (
            format!("Title\n\n{prefix}é\nMore detail."),
            "Title?".to_owned(),
            prefix.as_str(),
            format!("Title\n\n{prefix}é\nMore detail.\n\n{REPOSITORY}"),
        ),
    ] {
        let input = serde_json::json!({"act":"repair","numbers":[FIRST,SECOND],"words":words});
        let (mut world, triager) = world(TRIAGE_WORDS, None);
        let answer = escalations::finding_call(&mut world, &triager, 180, &input.to_string());
        let goal = repairs::made(&answer);
        let rows = decided::rows(&world);
        let [row] = rows.as_slice() else { panic!("one row for a named repair: {rows:?}") };
        assert_eq!(row.question.as_ref(), question.as_bytes());
        assert_eq!(row.why.as_ref(), why.as_bytes());
        assert_eq!((row.took, row.goal), (Some(0), Some(goal)));
        assert_eq!(
            row.options.iter().map(AsRef::as_ref).collect::<Vec<_>>(),
            [b"Start the repair".as_slice(), b"Ask you"]
        );
        assert!(task(&world, goal).spec.words.starts_with(spec_prefix.as_bytes()));
        world.close();
    }
}

#[test]
fn asked_repair_leaves_findings_goals_and_rows_untouched() {
    let cases = [
        (Some(Class::Ask), false, TRIAGE_WORDS, None, "asks you, unless your dial is hands-off (work on findings)"),
        (Some(Class::MustAsk), true, TRIAGE_WORDS, None, "asks you, whatever your dial (work on findings)"),
        (None, true, b"Triage the reds\nAsks: always", None, "asks you, whatever your dial (Asks: always)"),
        (
            None,
            false,
            TRIAGE_WORDS,
            Some(occupied()),
            "asks you, whatever your dial (no room for a Decided-for-you row)",
        ),
    ];
    for (classes, away_on, words, occupied, outlook) in cases {
        let (mut world, triager) = world(words, occupied);
        if let Some(class) = classes {
            table(&mut world, PROJECT, class);
        }
        if away_on {
            hands_off(&mut world);
        }
        super::outlook::check(&mut world, &triager, FIRST, outlook, "0 of 2", "0 of 2");
        let before = [repairs::row(&world, FIRST).clone(), repairs::row(&world, SECOND).clone()];
        let rows = decided::rows(&world);
        let answer = escalations::finding_call(&mut world, &triager, 180, REPAIR);
        refused(&answer, ASK);
        assert_eq!([repairs::row(&world, FIRST), repairs::row(&world, SECOND)], [&before[0], &before[1]]);
        assert_eq!(decided::rows(&world), rows);
        assert!(task(&world, triager.task).delegates.is_empty());
        world.close();
    }
}

fn refused(answer: &engine::CallAnswer, expected: &[u8]) {
    let answer = temper_engine_smith::answer(answer);
    assert!(answer.error());
    assert_eq!(answer.text(), expected);
}

#[test]
fn finding_admission_precedes_an_asking_class() {
    let mut backlog = repairs::finding(FIRST);
    backlog.state = forge::FindingState::Backlog;
    let mut spent = repairs::finding(SECOND);
    spent.repair = Some(super::outlook::prior(2, false));
    let held = 6;
    let (mut world, triager) =
        repairs::settled_project_two(TRIAGE_WORDS, vec![backlog, spent, repairs::finding(held)], None);
    table(&mut world, PROJECT, Class::Ask);
    let escalation = escalations::finding_call(
        &mut world,
        &triager,
        180,
        r#"{"act":"escalate","numbers":[6],"question":"Repair?","choices":["Yes","No"],"noun":"red","because":"decision"}"#,
    );
    let Ok(forge::FindingDone::Escalated(escalation)) = escalations::reply(&escalation).result else {
        panic!("open escalation")
    };
    for (at, (number, expected)) in [
        (FIRST, "finding 2/4 is backlog, not new".to_owned()),
        (SECOND, "ask before repairing finding 2/5 again".to_owned()),
        (held, format!("finding 2/{held} is in escalation {escalation}, still open")),
    ]
    .into_iter()
    .enumerate()
    {
        let input = format!(r#"{{"act":"repair","numbers":[{number}],"words":"Try a repair"}}"#);
        let answer = escalations::finding_call(&mut world, &triager, 181 + u64::try_from(at).unwrap(), &input);
        refused(&answer, expected.as_bytes());
    }
    assert_eq!(decided::rows(&world), Vec::<forge::Decided>::new());
    assert_eq!(&*task(&world, triager.task).delegates, &[escalation]);
    world.close();
}

#[test]
fn class_escalation_marks_an_asked_row_in_its_decision() {
    let (mut world, triager) = world(TRIAGE_WORDS, None);
    table(&mut world, PROJECT, Class::MustAsk);
    let input = escalations::CALL.replace("\"because\":\"decision\"", "\"because\":\"class\"");
    let call = repairs::call(&triager, &input);
    world.protocol.defer_render = true;
    let event = world.protocol.call(Token::new(7), triager.task, triager.attempt, 180, call);
    world.send(event);
    let mut atomic = false;
    for tick in 0..=LANDING_TICKS {
        if tick != 0 {
            world.tick();
        }
        for (_, writes) in &world.store.pending {
            if writes.iter().any(|write| matches!(write, engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Escalation(_)))) {
                assert_eq!(writes.iter().filter(|write| matches!(write, engine::Write::Save(Record::Forge { row }) if matches!(row.as_ref(), forge::Stored::Decided(_)))).count(), 1);
                atomic = true;
            }
        }
        if atomic && world.store.pending.is_empty() && !world.protocol.pending_renders.is_empty() {
            break;
        }
    }
    assert!(atomic, "the question and its asked row share a commit");
    let rows = decided::rows(&world);
    let [row] = rows.as_slice() else { panic!("one asked row: {rows:?}") };
    assert_eq!((row.project, row.party, row.task), (PROJECT, OWNER, triager.task));
    assert_eq!(row.question.as_ref(), QUESTION);
    assert!(row.options.is_empty() && row.why.is_empty());
    assert_eq!((row.goal, row.took), (None, None));
    assert_eq!(
        row.reach,
        temper_protocol_reaches::Reach { under: 0, ..decided::reach(Kind::Findings, Class::MustAsk, false) }
    );
    world.protocol.defer_render = false;
    world.protocol.pending_renders.clear();
    world.close();
}

#[test]
fn class_escalation_refuses_when_routine_repairs_can_decide() {
    let (mut world, triager) = world(TRIAGE_WORDS, None);
    let input = escalations::CALL.replace("\"because\":\"decision\"", "\"because\":\"class\"");
    let answer = escalations::finding_call(&mut world, &triager, 180, &input);
    refused(&answer, DECIDE);
    assert!(task(&world, triager.task).delegates.is_empty());
    assert_eq!(decided::rows(&world), Vec::<forge::Decided>::new());
    for number in [FIRST, SECOND] {
        assert_eq!(repairs::row(&world, number).escalation, None);
    }
    world.close();
}

#[test]
fn class_escalation_still_asks_when_its_row_has_no_room() {
    let (mut world, triager) = world(TRIAGE_WORDS, Some(occupied()));
    let rows = decided::rows(&world);
    let input = escalations::CALL.replace("\"because\":\"decision\"", "\"because\":\"class\"");
    let answer = escalations::finding_call(&mut world, &triager, 180, &input);
    let Ok(forge::FindingDone::Escalated(task)) = escalations::reply(&answer).result else {
        panic!("escalation refused: {}", String::from_utf8_lossy(temper_engine_smith::answer(&answer).text()));
    };
    assert_eq!(decided::rows(&world), rows);
    for number in [FIRST, SECOND] {
        assert_eq!(repairs::row(&world, number).escalation, Some(task));
    }
    world.close();
}
