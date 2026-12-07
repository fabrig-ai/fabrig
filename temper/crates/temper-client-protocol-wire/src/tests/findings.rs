//! Findings' bounds and records (temper/docs/design/client/forge/records.md).
use super::{filled, v1};
use crate::v1::Record;
use alloc::boxed::Box;
use skein_lib::{List, Reader, Writer};

fn file(title: Box<[u8]>) -> v1::FileFinding {
    v1::FileFinding {
        project: 3,
        kind: v1::FindingKind::Red,
        severity: v1::Severity::Medium,
        area: Some(b"tests".as_slice().into()),
        title,
        body: filled(4096),
        proof: None,
        proof_why: None,
    }
}

#[test]
fn finding_requests_subjects_and_reads_round_trip_with_bounded_words() {
    let limits = &v1::CEILINGS;
    let mut requests = List::uncapped();
    for request in [
        v1::Request::FileFinding(file(b"Flaky boot".as_slice().into())),
        v1::Request::FileFinding(v1::FileFinding { area: Some(filled(32)), ..file(filled(200)) }),
        v1::Request::HandFinding(v1::HandFinding { project: 3, number: 7, area: filled(32), why: filled(200) }),
    ] {
        requests.push(request).unwrap();
    }
    for act in [
        v1::Triage::Route(v1::FindingRoute { task: u64::MAX }),
        v1::Triage::Backlog,
        v1::Triage::Drop(v1::FindingDrop { reason: filled(400) }),
    ] {
        requests.push(v1::Request::TriageFinding(v1::TriageFinding { project: 3, number: 7, act })).unwrap();
    }
    for request in requests.into_boxed() {
        let record = v1::Requesting { request };
        assert_eq!(crate::decode_requesting(&crate::requesting(&record), limits), Some(record));
    }
    let empty = v1::Requesting { request: v1::Request::FileFinding(file(Box::default())) };
    assert!(crate::decode_requesting(&crate::requesting(&empty), limits).is_none());
    for request in [
        v1::Request::HandFinding(v1::HandFinding { project: 3, number: 7, area: filled(32), why: Box::default() }),
        v1::Request::TriageFinding(v1::TriageFinding {
            project: 3,
            number: 7,
            act: v1::Triage::Drop(v1::FindingDrop { reason: Box::default() }),
        }),
    ] {
        let record = v1::Requesting { request };
        assert!(crate::decode_requesting(&crate::requesting(&record), limits).is_none());
    }
    // FileFinding's project, kind, severity, no area, title length and bytes, empty body.
    let mut writer = Writer::new(216);
    writer.put(&3_u32.to_be_bytes()).unwrap();
    writer.put(&[2, 1, 0]).unwrap();
    writer.put(&201_u32.to_be_bytes()).unwrap();
    writer.put(&filled(201)).unwrap();
    writer.put(&0_u32.to_be_bytes()).unwrap();
    assert_eq!(
        v1::FileFinding::decode(limits, &mut Reader::new(&writer.finish())),
        Err(v1::Problem { path: v1::paths::FILE_FINDING_TITLE, reason: skein_codec::Reason::Bound })
    );
    for (parts, path) in [
        (file(filled(201)), v1::paths::FILE_FINDING_TITLE),
        (v1::FileFinding { area: Some(filled(33)), ..file(filled(200)) }, v1::paths::FILE_FINDING_AREA),
        (v1::FileFinding { body: filled(4097), ..file(filled(200)) }, v1::paths::FILE_FINDING_BODY),
    ] {
        assert_eq!(
            {
                let value = parts;
                match value.encode(limits) {
                    Ok(_) => Ok(value),
                    Err(problem) => Err(problem),
                }
            },
            Err(v1::Problem { path, reason: skein_codec::Reason::Bound })
        );
    }
    (v1::HandFinding { project: 3, number: 7, area: filled(33), why: filled(200) }).encode(limits).unwrap_err();
    (v1::HandFinding { project: 3, number: 7, area: filled(32), why: filled(201) }).encode(limits).unwrap_err();
    (v1::FindingDrop { reason: filled(401) }).encode(limits).unwrap_err();
    for state in [
        None,
        Some(v1::FindingState::New),
        Some(v1::FindingState::Routed),
        Some(v1::FindingState::Backlog),
        Some(v1::FindingState::Dropped),
        Some(v1::FindingState::Claimed),
    ] {
        for mine in [false, true] {
            let watching = v1::Watching {
                watch: v1::Watch::Findings(v1::FindingsSubject {
                    project: 3,
                    filter: v1::FindingsFilter::Triage(v1::FindingsTriage { state: state.clone(), mine }),
                }),
            };
            assert_eq!(crate::decode_watching(&crate::watching(&watching), limits), Some(watching));
        }
    }
    let reading = v1::Reading { read: v1::Read::Finding(v1::FindingRead { project: 3, number: 7 }) };
    assert_eq!(crate::decode_reading(&crate::reading(&reading), limits), Some(reading));
}

#[test]
fn repair_requests_round_trip_and_refuse_words_and_findings_past_the_bounds() {
    let limits = &v1::CEILINGS;
    for (count, way) in [(0, None), (15, Some(filled(32)))] {
        for length in [1, 4096] {
            let mut more = List::with_capacity(count);
            for _ in 0..count {
                more.push(u32::MAX).unwrap();
            }
            let record = v1::Requesting {
                request: v1::Request::TriageFinding(v1::TriageFinding {
                    project: 2,
                    number: 3,
                    act: v1::Triage::Repair(v1::FindingRepair {
                        more,
                        words: filled(length),
                        answered: Some(31),
                        way: way.clone(),
                    }),
                }),
            };
            assert_eq!(crate::decode_requesting(&crate::requesting(&record), limits), Some(record));
        }
    }
    let empty = v1::Requesting {
        request: v1::Request::TriageFinding(v1::TriageFinding {
            project: 2,
            number: 3,
            act: v1::Triage::Repair(v1::FindingRepair {
                more: List::uncapped(),
                words: Box::default(),
                answered: None,
                way: None,
            }),
        }),
    };
    assert!(crate::decode_requesting(&crate::requesting(&empty), limits).is_none());
    for (count, length, path) in
        [(16_u32, 1, v1::paths::FINDING_REPAIR_MORE), (0, 4097, v1::paths::FINDING_REPAIR_WORDS)]
    {
        let mut more = List::uncapped();
        for _ in 0..count {
            more.push(5).unwrap();
        }
        let value = v1::FindingRepair { more, words: filled(length), answered: Some(31), way: None };
        assert_eq!(value.encode(limits), Err(v1::Problem { path, reason: skein_codec::Reason::Bound }));
    }
    let long_way =
        v1::FindingRepair { more: List::uncapped(), words: filled(1), answered: None, way: Some(filled(33)) };
    assert_eq!(
        long_way.encode(limits),
        Err(v1::Problem { path: v1::paths::FINDING_REPAIR_WAY, reason: skein_codec::Reason::Bound })
    );
    // A count beyond the cap is refused before any of its entries are read.
    let mut writer = Writer::new(4);
    writer.put(&16_u32.to_be_bytes()).unwrap();
    assert_eq!(
        v1::FindingRepair::decode(limits, &mut Reader::new(&writer.finish())),
        Err(v1::Problem { path: v1::paths::FINDING_REPAIR_MORE, reason: skein_codec::Reason::Bound })
    );
}

#[test]
fn repair_from_the_previous_layout_defaults_to_no_answered_escalation_or_way() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    // The old layout has a count, its findings, and the repair words.
    let previous = skein_lib::bytes::concat(&[
        crate::CLIENT_SCHEMA.lines().next().unwrap().as_bytes(),
        b"\nrecord FindingRepair { more: list 15 u32 words: text 4096 }",
    ]);
    let old = schema::parse(&previous).unwrap();
    let now = schema::parse(crate::CLIENT_SCHEMA.as_bytes()).unwrap();
    let plan = Plan::between(
        Mode::Read,
        &old,
        old.root(b"FindingRepair", None).unwrap(),
        &[],
        &now,
        now.root(b"FindingRepair", None).unwrap(),
        &[],
    )
    .unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let mut bytes = skein_lib::Buffer::with_capacity(32);
    plan.convert(b"\0\0\0\x01\0\0\0\x05\0\0\0\x03fix", &mut bytes, &mut work).unwrap();
    assert_eq!(
        v1::FindingRepair::decode(&v1::CEILINGS, &mut Reader::new(bytes.as_slice())),
        Ok(v1::FindingRepair {
            more: List::from_boxed(Box::new([5])),
            words: b"fix".as_slice().into(),
            answered: None,
            way: None,
        }),
    );
}

// The maxima in temper/docs/design/domain/escalations.md, 2.
const MORE: u32 = 15;
const QUESTION: usize = 400;
const CONTEXT: usize = 4096;
const CHOICES: u32 = 6;
const CHOICE: usize = 120;
const NOUN: usize = 64;
const PHRASE: usize = 180;

fn escalation() -> v1::Escalate {
    let mut more = List::with_capacity(MORE);
    for number in 5..5 + MORE {
        more.push(number).unwrap();
    }
    let mut choices = List::with_capacity(CHOICES);
    for _ in 0..CHOICES {
        choices.push(filled(CHOICE)).unwrap();
    }
    v1::Escalate {
        more,
        question: filled(QUESTION),
        context: filled(CONTEXT),
        choices,
        noun: filled(NOUN),
        phrase: filled(PHRASE),
        repair: Some(5),
        because: v1::EscalateBecause::Decision,
    }
}
fn escalate(act: v1::Escalate) -> v1::Requesting {
    v1::Requesting {
        request: v1::Request::TriageFinding(v1::TriageFinding {
            project: 2,
            number: 4,
            act: v1::Triage::Escalate(act),
        }),
    }
}

#[test]
fn escalation_round_trips_at_its_minimum_and_maximum() {
    let minimum = v1::Escalate {
        more: List::uncapped(),
        question: filled(1),
        context: Box::new([]),
        choices: List::from_boxed(Box::new([filled(1), filled(1)])),
        noun: filled(1),
        phrase: Box::new([]),
        repair: None,
        because: v1::EscalateBecause::Class,
    };
    for act in [minimum, escalation()] {
        let request = escalate(act);
        assert_eq!(crate::decode_requesting(&crate::requesting(&request), &v1::CEILINGS), Some(request));
    }
}

#[test]
fn escalation_decode_checks_every_length_and_count_cap() {
    let bytes = crate::requesting(&escalate(escalation()));
    let caps = v1::CEILINGS;
    for limit in [
        v1::Limits { escalate_more: MORE - 1, ..caps },
        v1::Limits { escalate_question: u32::try_from(QUESTION - 1).unwrap(), ..caps },
        v1::Limits { escalate_context: u32::try_from(CONTEXT - 1).unwrap(), ..caps },
        v1::Limits { escalate_choices: CHOICES - 1, ..caps },
        v1::Limits { escalate_choices_item: u32::try_from(CHOICE - 1).unwrap(), ..caps },
        v1::Limits { escalate_noun: u32::try_from(NOUN - 1).unwrap(), ..caps },
        v1::Limits { escalate_phrase: u32::try_from(PHRASE - 1).unwrap(), ..caps },
    ] {
        assert!(crate::decode_requesting(&bytes, &limit).is_none(), "{limit:?}");
    }
}

#[test]
fn escalation_decode_refuses_malformed_members_within_codec_caps() {
    type Case = (&'static str, fn(&mut v1::Escalate));
    let cases: &[Case] = &[
        ("repeated finding", |act| act.more = List::from_boxed(Box::new([4]))),
        ("zero finding", |act| act.more = List::from_boxed(Box::new([0]))),
        ("empty question", |act| act.question = Box::new([])),
        ("multiline question", |act| act.question = b"a\nb".as_slice().into()),
        ("one choice", |act| {
            act.choices = List::from_boxed(Box::new([filled(1)]));
            act.repair = None;
        }),
        ("empty choice", |act| *act.choices.get_mut(0).unwrap() = Box::new([])),
        ("multiline choice", |act| *act.choices.get_mut(0).unwrap() = b"a\nb".as_slice().into()),
        ("reserved context line", |act| act.context = b"The context.\nChoice: not a choice".as_slice().into()),
        ("empty noun", |act| act.noun = Box::new([])),
        ("multiline noun", |act| act.noun = b"a\nb".as_slice().into()),
        ("multiline phrase", |act| act.phrase = b"a\nb".as_slice().into()),
        ("repair beyond choices", |act| act.repair = Some(6)),
    ];
    for (name, change) in cases {
        let mut act = escalation();
        change(&mut act);
        let bytes = crate::requesting(&escalate(act));
        assert!(crate::decode_requesting(&bytes, &v1::CEILINGS).is_none(), "{name}");
    }
}

#[test]
fn blame_requests_round_trip_both_commit_lengths_and_refuse_other_lengths_or_empty_why() {
    let limits = &v1::CEILINGS;
    for landing in [None, Some(filled(20)), Some(filled(32))] {
        for length in [1, 200] {
            let record = v1::Requesting {
                request: v1::Request::TriageFinding(v1::TriageFinding {
                    project: 2,
                    number: 3,
                    act: v1::Triage::Blame(v1::FindingBlameAct { landing: landing.clone(), why: filled(length) }),
                }),
            };
            assert_eq!(crate::decode_requesting(&crate::requesting(&record), limits), Some(record));
        }
    }
    for (landing, why) in [
        (Some(filled(21)), filled(1)),
        (Some(filled(19)), filled(1)),
        (Some(filled(31)), filled(1)),
        (Some(Box::default()), filled(1)),
        (None, Box::default()),
    ] {
        let record = v1::Requesting {
            request: v1::Request::TriageFinding(v1::TriageFinding {
                project: 2,
                number: 3,
                act: v1::Triage::Blame(v1::FindingBlameAct { landing, why }),
            }),
        };
        assert!(crate::decode_requesting(&crate::requesting(&record), limits).is_none());
    }
    for (landing, why, path) in [
        (None, filled(201), v1::paths::FINDING_BLAME_ACT_WHY),
        (Some(filled(33)), filled(1), v1::paths::FINDING_BLAME_ACT_LANDING),
    ] {
        assert_eq!(
            (v1::FindingBlameAct { landing, why }).encode(limits),
            Err(v1::Problem { path, reason: skein_codec::Reason::Bound })
        );
    }
}

#[test]
fn triaged_tasks_and_long_finding_refusals_round_trip() {
    let limits = &v1::CEILINGS;
    for outcome in [
        v1::Outcome::Triaged(v1::Triaged { goal: Some(u64::MAX), escalation: None }),
        v1::Outcome::Triaged(v1::Triaged { goal: None, escalation: Some(u64::MAX) }),
        v1::Outcome::Triaged(v1::Triaged { goal: None, escalation: None }),
        v1::Outcome::FindingRefused(v1::FindingRefused {
            reason: v1::FindingRefusal::Words(v1::FindingWords { field: filled(1024) }),
        }),
    ] {
        let record = v1::Answer { outcome };
        assert_eq!(v1::Answer::decode(limits, &mut Reader::new(&crate::answer(&record))), Ok(record));
    }
    assert_eq!(
        (v1::FindingWords { field: filled(1025) }).encode(limits),
        Err(v1::Problem { path: v1::paths::FINDING_WORDS_FIELD, reason: skein_codec::Reason::Bound })
    );
}

fn holder() -> v1::Holder {
    v1::Holder::Role(v1::HolderRole { number: u32::MAX })
}
fn row() -> v1::FindingRow {
    v1::FindingRow {
        goal: Some(820),
        reason: Some(filled(400)),
        cleared: Some(v1::FindingClearing { tier: b"slow".as_slice().into(), run: 19, at: 23 }),
        no_longer_run: None,
        delivery: None,
        tests: Some(u32::MAX),
        number: u32::MAX,
        kind: v1::FindingKind::Feedback,
        severity: v1::Severity::High,
        area: Some(filled(32)),
        state: v1::FindingState::Dropped,
        title: filled(200),
        holder: holder(),
        at: u64::MAX,
        why: Some(filled(200)),
        hander: Some(v1::Filer::Party(v1::HolderParty { number: u64::MAX })),
        proof: v1::FindingProof::Person,
        proof_why: None,
        claim: None,
        ask: None,
        proved: None,
    }
}
#[test]
fn the_wire_keeps_a_claimed_findings_integration_and_test() {
    const CLAIM: u32 = 1;
    const CHANGE: u64 = 74;
    const PULL: u64 = 9;
    const INTEGRATED: u64 = 1_786_000_000_000_000_000;
    const TEST: &[u8] = b"suite.findings::claimed";
    let row = v1::FindingRow {
        state: v1::FindingState::Claimed,
        kind: v1::FindingKind::Qa,
        cleared: None,
        claim: Some(v1::FindingClaimRow {
            number: CLAIM,
            change: CHANGE,
            pull: Some(PULL),
            integrated: Some(INTEGRATED),
            test: Some(TEST.into()),
        }),
        ..row()
    };
    let answer = v1::FindingAnswer {
        result: v1::FindingResult::Finding(Box::new(v1::FindingDetail {
            row,
            body: Box::default(),
            filer: v1::Filer::Party(v1::HolderParty { number: 1 }),
            blame: None,
            outlook: Box::default(),
            rate: None,
            trials: None,
        })),
    };
    assert_eq!(crate::decode_finding_answer(&crate::finding_answer(&answer), &v1::CEILINGS), Some(answer));
}

fn blame() -> v1::FindingBlame {
    let mut landings = List::with_capacity(2);
    for (commit, goal, milestone, person) in [([1; 32], 820, Some(812), Some(4)), ([2; 32], 821, None, None)] {
        let mut goals = List::with_capacity(1);
        goals.push(v1::BlamedGoal { goal, milestone, person }).unwrap();
        landings.push(v1::BlamedLanding { members: List::with_capacity(0), commit, goals }).unwrap();
    }
    v1::FindingBlame { strength: v1::BlameStrength::Owned, landings }
}

#[test]
fn goal_milestone_and_piece_findings_subjects_round_trip() {
    let limits = &v1::CEILINGS;
    for filter in [
        v1::FindingsFilter::Goal(v1::FindingsGoal { goal: 820 }),
        v1::FindingsFilter::Milestone(v1::FindingsMilestone { milestone: 812 }),
        v1::FindingsFilter::Piece(v1::FindingsPiece { task: 1130 }),
    ] {
        let subject = v1::FindingsSubject { project: 3, filter };
        let watching = v1::Watching { watch: v1::Watch::Findings(subject) };
        assert_eq!(crate::decode_watching(&crate::watching(&watching), limits), Some(watching));
    }
}
fn owner() -> v1::AreaOwner {
    v1::AreaOwner::Charter(v1::AreaCharter { number: u32::MAX })
}
#[test]
fn findings_documents_and_details_round_trip_at_their_caps() {
    const TIER_NAME_BYTES: usize = 64; // FindingRow's bound in client/forge/records.md.
    let limits = &v1::CEILINGS;
    let area = v1::AreaRow { name: filled(32), words: filled(480), owner: Some(owner()), holder: Some(holder()) };
    let mut rows = List::with_capacity(128);
    for _ in 0_u32..128 {
        rows.push(row()).unwrap();
    }
    let mut areas = List::with_capacity(16);
    for _ in 0_u32..16 {
        areas.push(area.clone()).unwrap();
    }
    let named = v1::AreaOwner::CharterNamed(v1::AreaCharterNamed { name: filled(32) });
    let mut roles = List::with_capacity(64);
    for task in 1..=64 {
        roles.push(v1::RoleFrom { name: filled(32), task, charter: filled(32), address: Some(filled(2048)) }).unwrap();
    }
    let document = v1::Findings {
        reds_owed: 147,
        project: 3,
        rows,
        areas,
        triager: Some(named),
        holder: holder(),
        cut: true,
        areas_from: Some(v1::FileRevision { number: 7, commit: filled(64) }),
        roles_from: Some(v1::HeldRoles { revision: v1::FileRevision { number: 7, commit: filled(64) }, roles }),
    };
    let bytes = crate::findings(&document);
    assert_eq!(crate::decode_findings(&bytes, limits), Some(document.clone()));
    let mut trailing = Writer::new(bytes.len().checked_add(1).unwrap());
    trailing.put(&bytes).unwrap();
    trailing.put(&[0]).unwrap();
    assert!(crate::decode_findings(&trailing.finish(), limits).is_none());
    let mut parts = document.clone();
    let mut rows = List::with_capacity(129);
    for _ in 0_u32..129 {
        rows.push(row()).unwrap();
    }
    parts.rows = rows;
    assert_eq!(
        parts.encode(limits).unwrap_err(),
        v1::Problem { path: v1::paths::FINDINGS_ROWS, reason: skein_codec::Reason::Bound }
    );
    let mut parts = document;
    let mut areas = List::with_capacity(17);
    for _ in 0_u32..17 {
        areas.push(area.clone()).unwrap();
    }
    parts.areas = areas;
    assert_eq!(
        parts.encode(limits).unwrap_err(),
        v1::Problem { path: v1::paths::FINDINGS_AREAS, reason: skein_codec::Reason::Bound }
    );
    for (name, words) in [(33, 480), (32, 481)] {
        (v1::AreaRow { name: filled(name), words: filled(words), owner: Some(owner()), holder: None })
            .encode(limits)
            .unwrap_err();
    }
    for (count, path) in [(129_u32, v1::paths::FINDINGS_ROWS), (17, v1::paths::FINDINGS_AREAS)] {
        let mut writer = Writer::new(if count == 17 { 14 } else { 10 });
        writer.put(&u16::try_from(crate::CLIENT_VERSION).unwrap().to_be_bytes()).unwrap();
        writer.put(&3_u32.to_be_bytes()).unwrap();
        if count == 17 {
            writer.put(&0_u32.to_be_bytes()).unwrap();
        }
        writer.put(&count.to_be_bytes()).unwrap();
        let problem = v1::Findings::decode(limits, &mut Reader::new(&writer.finish())).unwrap_err();
        assert_eq!(problem, v1::Problem { path, reason: skein_codec::Reason::Bound });
    }
    let retired = v1::FindingRow { cleared: None, no_longer_run: Some(filled(TIER_NAME_BYTES)), ..row() };
    for result in [
        v1::FindingResult::NoFinding,
        v1::FindingResult::Finding(Box::new(v1::FindingDetail {
            row: retired.clone(),
            body: filled(4096),
            filer: v1::Filer::Task(v1::HolderTask { number: u64::MAX }),
            blame: Some(blame()),
            outlook: Box::default(),
            rate: None,
            trials: None,
        })),
        v1::FindingResult::Finding(Box::new(v1::FindingDetail {
            row: row(),
            body: filled(4096),
            filer: v1::Filer::Task(v1::HolderTask { number: u64::MAX }),
            blame: Some(blame()),
            outlook: filled(1024),
            rate: None,
            trials: None,
        })),
    ] {
        let answer = v1::FindingAnswer { result };
        assert_eq!(crate::decode_finding_answer(&crate::finding_answer(&answer), limits), Some(answer));
    }
    let too_long = v1::FindingRow { no_longer_run: Some(filled(TIER_NAME_BYTES + 1)), ..retired };
    assert_eq!(
        too_long.encode(limits).unwrap_err(),
        v1::Problem { path: v1::paths::FINDING_ROW_NO_LONGER_RUN, reason: skein_codec::Reason::Bound }
    );
}

#[test]
fn finding_outcomes_and_refusals_round_trip_with_all_area_names() {
    let limits = &v1::CEILINGS;
    let mut areas = List::with_capacity(16);
    for _ in 0_u32..16 {
        areas.push(filled(32)).unwrap();
    }
    let mut outcomes = List::uncapped();
    for outcome in [
        v1::Outcome::Filed(v1::Filed { number: u32::MAX }),
        v1::Outcome::Handed,
        v1::Outcome::Triaged(v1::Triaged { goal: None, escalation: None }),
    ] {
        outcomes.push(outcome).unwrap();
    }
    for reason in [
        v1::FindingRefusal::NoArea(v1::FindingAreas { areas }),
        v1::FindingRefusal::Full(v1::FindingsFull { count: u32::MAX }),
        v1::FindingRefusal::NotYours(v1::FindingNotYours { holder: holder() }),
        v1::FindingRefusal::NoFinding,
        v1::FindingRefusal::NoGoal,
        v1::FindingRefusal::Ended,
        v1::FindingRefusal::Words(v1::FindingWords { field: b"title".as_slice().into() }),
    ] {
        outcomes.push(v1::Outcome::FindingRefused(v1::FindingRefused { reason })).unwrap();
    }
    for outcome in outcomes.into_boxed() {
        let answer = v1::Answer { outcome };
        assert_eq!(v1::Answer::decode(limits, &mut Reader::new(&crate::answer(&answer))), Ok(answer));
    }
    let mut areas = List::with_capacity(17);
    for _ in 0_u32..17 {
        areas.push(filled(32)).unwrap();
    }
    (v1::FindingAreas { areas }).encode(limits).unwrap_err();
    let mut areas = List::with_capacity(1);
    areas.push(filled(33)).unwrap();
    (v1::FindingAreas { areas }).encode(limits).unwrap_err();
}

#[test]
fn finding_row_delivery_round_trips() {
    use v1::{FindingDeferUntil as Until, FindingDelivery as Delivery, FindingHoldingState as State};
    let held =
        |state, raised| Some(Delivery::Held(v1::FindingHeld { task: 17817, generation: 2, since: 10, state, raised }));
    let deferred = |until| held(State::Deferred(v1::FindingDeferred { until, words: filled(200) }), false);
    for delivery in [
        None,
        Some(Delivery::Unknown),
        held(State::Delivered, false),
        held(State::Blocked, true),
        held(State::Heard(v1::FindingHeard { attempt: 3, at: 20 }), false),
        deferred(Until::Answer(v1::FindingAnswerCondition { question: 41 })),
        deferred(Until::Task(v1::FindingTaskCondition { task: 57 })),
        deferred(Until::At(v1::FindingTimeCondition { at: 30 })),
        held(State::Settled, false),
    ] {
        let row = v1::FindingRow { delivery, ..row() };
        let encoded = row.encode(&v1::CEILINGS).unwrap();
        assert_eq!(v1::FindingRow::decode(&v1::CEILINGS, &mut Reader::new(&encoded)), Ok(row));
    }
}

#[test]
fn finding_row_from_the_previous_layout_defaults_to_no_delivery() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };

    let current = crate::CLIENT_SCHEMA.as_bytes();
    let old_text = skein_lib::bytes::concat(&[
        crate::CLIENT_SCHEMA.lines().next().unwrap().as_bytes(),
        br"
record HolderTask { number: u64 }
record HolderParty { number: u64 }
record HolderRole { number: u32 }
enum FindingKind { qa, flake, red, review, feedback }
enum Severity { low, medium, high }
enum FindingState { new, routed, backlog, dropped }
enum Holder { task: HolderTask, party: HolderParty, role: HolderRole }
enum Filer { task: HolderTask, party: HolderParty }
record FindingClearing { tier: bytes 64 run: u64 at: u64 }
record FindingRow { number: u32 kind: FindingKind severity: Severity area: option text 32 state: FindingState title: text 200 holder: Holder at: u64 why: option text 200 hander: option Filer goal: option u64 reason: option text 400 cleared: option FindingClearing no_longer_run: option bytes 64 = none }
",
    ]);
    let old = schema::parse(&old_text).unwrap();
    let now = schema::parse(current).unwrap();
    let plan = Plan::between(
        Mode::Read,
        &old,
        old.root(b"FindingRow", None).unwrap(),
        &[],
        &now,
        now.root(b"FindingRow", None).unwrap(),
        &[],
    )
    .unwrap();

    // Prior bytes: number 7, red, high, no area, new, title "slow", task 8,
    // filed at 9, then no why, hander, goal, reason, clearing or retired tier.
    let saved = b"\x00\x00\x00\x07\x02\x02\x00\x00\x00\x00\x00\x04slow\x00\x00\x00\x00\x00\x00\x00\x00\x08\x00\x00\x00\x00\x00\x00\x00\x09\x00\x00\x00\x00\x00\x00";
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let mut bytes = skein_lib::Buffer::with_capacity(64);
    plan.convert(saved, &mut bytes, &mut work).unwrap();
    assert_eq!(
        v1::FindingRow::decode(&v1::CEILINGS, &mut Reader::new(bytes.as_slice())),
        Ok(v1::FindingRow {
            number: 7,
            kind: v1::FindingKind::Red,
            severity: v1::Severity::High,
            area: None,
            state: v1::FindingState::New,
            title: b"slow".as_slice().into(),
            holder: v1::Holder::Task(v1::HolderTask { number: 8 }),
            at: 9,
            why: None,
            hander: None,
            goal: None,
            reason: None,
            cleared: None,
            no_longer_run: None,
            delivery: None,
            tests: None,
            proof: v1::FindingProof::Test,
            proof_why: None,
            claim: None,
            ask: None,
            proved: None,
        })
    );
}
