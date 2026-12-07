//! The added wait and refusal fields default when a client reads the former landing layouts.
use crate::{CLIENT_SCHEMA, v1 as w};
use skein_codec::{
    layout::{Mode, Plan, Workspace},
    schema::{self, Schema},
};
use skein_lib::{Buffer, List};
use w::Record;

#[test]
fn the_landing_outage_reason_round_trips_as_the_fifth_tag() {
    let bytes = w::LandingWaitUnbounded::Outage.encode(&w::CEILINGS).expect("unit reason fits");
    assert_eq!(bytes.as_ref(), &[4]);
    assert_eq!(
        w::LandingWaitUnbounded::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&bytes)),
        Ok(w::LandingWaitUnbounded::Outage)
    );
}

#[test]
fn the_previous_landing_layouts_read_without_wait_timing_or_a_line_wait() {
    let mut previous = Buffer::with_capacity(u32::try_from(CLIENT_SCHEMA.len()).unwrap());
    for line in CLIENT_SCHEMA.lines() {
        let added = if line.starts_with("record LandingWait {") {
            line.split_once(" since:")
        } else if line.starts_with("record LandingLine {") {
            line.split_once(" waits:")
        } else if line.starts_with("versioned record LandingsPanel {") {
            line.split_once(" refused:")
        } else {
            None
        };
        if let Some((fields, _)) = added {
            previous.put(fields.as_bytes()).unwrap();
            previous.put(b" }\n").unwrap();
        } else {
            previous.put(line.as_bytes()).unwrap();
            previous.put(b"\n").unwrap();
        }
    }
    let old = schema::parse(previous.as_slice()).expect("previous wire");
    let current = schema::parse(CLIENT_SCHEMA.as_bytes()).expect("current wire");
    let wait = w::LandingWait {
        on: w::LandingWaitFor::Ready,
        change: Some(51),
        gate: None,
        run: None,
        landing: None,
        since: Some(2),
        bound: Some(w::LandingWaitBound::None(w::LandingWaitNone {
            reason: w::LandingWaitUnbounded::Behind(w::LandingWaitBehind { task: 51 }),
        })),
    };
    let mut panel = w::LandingPanel {
        waits: Some(wait.clone()),
        task: 61,
        project: 5,
        phase: w::LandingPhase::Waiting,
        hold: None,
        members: List::with_capacity(0),
        preparation: 1,
        stale_proofs: 0,
        turn: None,
        train: None,
        round: None,
    };
    let line = w::LandingLine {
        waits: Some(wait),
        step: Some(w::LandingStep::Waiting),
        last_event: Some(1),
        task: 61,
        phase: w::LandingPhase::Waiting,
        changes: List::from_boxed(Box::new([51])),
        repositories: List::with_capacity(0),
        landed: List::with_capacity(0),
        train: None,
    };
    let mut list = w::LandingsPanel {
        now: 3,
        turn_since: None,
        project: 5,
        turn: None,
        landings: List::from_boxed(Box::new([line])),
        refused: List::from_boxed(Box::new([w::RefusedTrain {
            train: w::Train {
                forge: 1,
                repository: 2,
                owner: Box::from(b"work".as_slice()),
                name: Box::from(b"repo".as_slice()),
                branch: Box::from(b"main".as_slice()),
            },
            since: 1,
            cause: w::RefusedTrainCause::Jig(w::RefusedTrainJig {
                make: 60,
                why: Box::from(b"Live".as_slice()),
                retry: 4,
            }),
            changes: List::from_boxed(Box::new([52])),
        }])),
        refused_more: 1,
    };

    let answer = from_previous(b"LandingPanel", &old, &current, &crate::landing_panel(&panel));
    let wait = panel.waits.as_mut().unwrap();
    wait.since = None;
    wait.bound = None;
    assert_eq!(crate::decode_landing_panel(answer.as_slice(), &w::CEILINGS), Some(panel));

    let answer = from_previous(b"LandingsPanel", &old, &current, &crate::landings_panel(&list));
    list.landings.get_mut(0).unwrap().waits = None;
    list.refused = List::with_capacity(0);
    list.refused_more = 0;
    assert_eq!(crate::decode_landings_panel(answer.as_slice(), &w::CEILINGS), Some(list));
}

#[test]
fn the_previous_project_settings_wire_reads_empty_records() {
    use skein_lib::{Reader, bytes::concat};

    let (_, after_landing) = CLIENT_SCHEMA.split_once("record ProjectLanding {").unwrap();
    let (fields, _) = after_landing.split_once('}').unwrap();
    let previous = CLIENT_SCHEMA
        .replacen(fields, &fields.replace("    dropped ", "    "), 1)
        .replacen("dropped route: QuestionsRoute = none", "route: QuestionsRoute", 1)
        .replacen(
            "dropped repositories: bytes 1114240 pieces RepositoryGates = 0x",
            "repositories: bytes 1114240 pieces RepositoryGates",
            1,
        );
    let old = schema::parse(previous.as_bytes()).expect("former wire");
    let current = schema::parse(CLIENT_SCHEMA.as_bytes()).expect("current wire");
    let landing = concat(&[
        &[1], // turn
        &4_u16.to_be_bytes(),
        &[0, 1, 3, 2], // merge main, squash other, 3 landing attempts, 2 gate retries
        &3_600_000_u64.to_be_bytes(),
        &[2], // tier retries
        &7_200_000_u64.to_be_bytes(),
        &[1, 0, 1, 0], // wait landed, no repairs, flakes never
        &3_600_u32.to_be_bytes(),
        &[0], // sign-off off
        &259_200_u32.to_be_bytes(),
        &16_u16.to_be_bytes(),
    ]);
    let repository = w::RepositoryGates { forge: 1, repository: 2, gates: Box::new([]), tiers: Box::new([]) };
    let repository = repository.encode(&w::CEILINGS).unwrap();
    let repository_len = u32::try_from(repository.len()).unwrap();
    let piece_len = repository_len.checked_add(4).unwrap();
    let gates = concat(&[&piece_len.to_be_bytes(), &repository_len.to_be_bytes(), &repository]);

    let bytes = convert_previous(b"ProjectLanding", &old, &current, &landing);
    assert_eq!(w::ProjectLanding::decode(&w::CEILINGS, &mut Reader::new(bytes.as_slice())), Ok(w::ProjectLanding {}));
    let bytes = convert_previous(b"ProjectGates", &old, &current, &gates);
    assert_eq!(w::ProjectGates::decode(&w::CEILINGS, &mut Reader::new(bytes.as_slice())), Ok(w::ProjectGates {}));
    let bytes = convert_previous(b"ProjectQuestions", &old, &current, &[1]); // up
    assert_eq!(
        w::ProjectQuestions::decode(&w::CEILINGS, &mut Reader::new(bytes.as_slice())),
        Ok(w::ProjectQuestions {})
    );
}

#[test]
fn retired_project_settings_round_trip_without_payload_bytes() {
    use skein_lib::Reader;

    let landing = w::ProjectLanding {};
    let gates = w::ProjectGates {};
    let questions = w::ProjectQuestions {};
    let landing_bytes = landing.encode(&w::CEILINGS).unwrap();
    let gates_bytes = gates.encode(&w::CEILINGS).unwrap();
    let questions_bytes = questions.encode(&w::CEILINGS).unwrap();
    for bytes in [&landing_bytes, &gates_bytes, &questions_bytes] {
        assert!(bytes.is_empty());
    }
    assert_eq!(w::ProjectLanding::decode(&w::CEILINGS, &mut Reader::new(&landing_bytes)), Ok(landing));
    assert_eq!(w::ProjectGates::decode(&w::CEILINGS, &mut Reader::new(&gates_bytes)), Ok(gates));
    assert_eq!(w::ProjectQuestions::decode(&w::CEILINGS, &mut Reader::new(&questions_bytes)), Ok(questions));
}

fn convert_previous(root: &[u8], old: &Schema, current: &Schema, bytes: &[u8]) -> Buffer {
    let old_root = old.root(root, None).unwrap();
    let current_root = current.root(root, None).unwrap();
    let reading = Plan::derive(old, old_root, &[], current, current_root, &[]).unwrap();
    let mut work = Workspace::new();
    assert!(work.fit(&reading));
    let mut answer = Buffer::with_capacity(u32::try_from(bytes.len()).unwrap());
    reading.convert(bytes, &mut answer, &mut work).unwrap();
    answer
}

fn from_previous(root: &[u8], old: &Schema, current: &Schema, bytes: &[u8]) -> Buffer {
    let old_root = old.root(root, None).unwrap();
    let current_root = current.root(root, None).unwrap();
    let writing = Plan::between(Mode::Read, current, current_root, &[], old, old_root, &[]).unwrap();
    let reading = Plan::between(Mode::Read, old, old_root, &[], current, current_root, &[]).unwrap();
    let mut work = Workspace::new();
    let mut previous = Buffer::with_capacity(256);
    assert!(work.fit(&writing));
    writing.convert(bytes, &mut previous, &mut work).unwrap();
    assert!(previous.as_slice().len() < bytes.len());
    assert!(work.fit(&reading));
    let mut answer = Buffer::with_capacity(256);
    reading.convert(previous.as_slice(), &mut answer, &mut work).unwrap();
    answer
}
