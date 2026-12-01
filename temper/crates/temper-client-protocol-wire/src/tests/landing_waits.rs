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
fn the_previous_project_landing_wire_reads_default_copy_bounds() {
    let mut before = Buffer::with_capacity(u32::try_from(CLIENT_SCHEMA.len()).expect("counted schema"));
    for line in CLIENT_SCHEMA.lines() {
        if line.starts_with("record ProjectLanding {") {
            let (fields, _) = line.split_once(" copy_idle_ask_seconds:").expect("copy bounds are a defaulted tail");
            before.put(fields.as_bytes()).expect("old landing fields");
            before.put(b" }\n").expect("old record end");
        } else {
            before.put(line.as_bytes()).expect("same record");
            before.put(b"\n").expect("same record end");
        }
    }
    let old = schema::parse(before.as_slice()).expect("old landing wire");
    let current = schema::parse(CLIENT_SCHEMA.as_bytes()).unwrap();
    let mut value = project_landing();
    let bytes = value.encode(&w::CEILINGS).unwrap();
    let read = from_previous(b"ProjectLanding", &old, &current, &bytes);
    value.copy_idle_ask_seconds = 259_200;
    value.live_copies_per_person = 16;
    let decoded = w::ProjectLanding::decode(&w::CEILINGS, &mut skein_lib::Reader::new(read.as_slice())).unwrap();
    assert_eq!(decoded, value);
}

#[test]
fn project_landing_wire_reads_past_retired_settings_and_writes_none_for_them() {
    let mut previous = Buffer::with_capacity(u32::try_from(CLIENT_SCHEMA.len()).unwrap());
    for line in CLIENT_SCHEMA.lines() {
        if line.starts_with("record ProjectLanding {") {
            let fields = line
                .replace("dropped merge_job: option bytes 4096 = none", "merge_job: option bytes 4096")
                .replace("dropped close_job: option bytes 4096 = none", "close_job: option bytes 4096")
                .replace("dropped check_timeout_ms: option u64 = none", "check_timeout_ms: option u64");
            previous.put(fields.as_bytes()).unwrap();
        } else {
            previous.put(line.as_bytes()).unwrap();
        }
        previous.put(b"\n").unwrap();
    }
    let old = schema::parse(previous.as_slice()).expect("previous landing wire");
    let current = schema::parse(CLIENT_SCHEMA.as_bytes()).expect("current wire");
    let old_root = old.root(b"ProjectLanding", None).unwrap();
    let current_root = current.root(b"ProjectLanding", None).unwrap();
    let writing = Plan::between(Mode::Read, &current, current_root, &[], &old, old_root, &[]).unwrap();
    let reading = Plan::between(Mode::Read, &old, old_root, &[], &current, current_root, &[]).unwrap();
    let value = project_landing();
    let current_bytes = value.encode(&w::CEILINGS).unwrap();
    let mut work = Workspace::new();
    let mut written = Buffer::with_capacity(256);
    assert!(work.fit(&writing));
    writing.convert(&current_bytes, &mut written, &mut work).unwrap();
    assert_eq!(written.as_slice(), previous_project_landing_bytes(&current_bytes, &[0]).as_slice());

    assert!(work.fit(&reading));
    for merge_job in [b"\x00".as_slice(), b"\x01\x00\x00\x00\x0d.temper/merge"] {
        let old_bytes = previous_project_landing_bytes(&current_bytes, merge_job);
        let mut read = Buffer::with_capacity(256);
        reading
            .convert(old_bytes.as_slice(), &mut read, &mut work)
            .expect("Read skips the old command even when present");
        let decoded = w::ProjectLanding::decode(&w::CEILINGS, &mut skein_lib::Reader::new(read.as_slice())).unwrap();
        assert_eq!(decoded, value);
    }
}

fn previous_project_landing_bytes(bytes: &[u8], merge_job: &[u8]) -> Buffer {
    // by, batch and both combine tags precede the two command options.
    let (leading, rest) = bytes.split_at_checked(5).expect("landing prefix");
    let (attempts, trailing) = rest.split_at_checked(1).expect("landing attempts");
    let mut old = Buffer::with_capacity(256);
    for part in [leading, merge_job, &[0], attempts, &[0], trailing] {
        // close_job and check_timeout_ms are both none.
        old.put(part).unwrap();
    }
    old
}

fn project_landing() -> w::ProjectLanding {
    w::ProjectLanding {
        by: w::SettingsLandingWay::Turn,
        batch: 1,
        combine_main: w::SettingsCombine::Merge,
        combine_other: w::SettingsCombine::Squash,
        landing_attempts: 3,
        gate_retries: 2,
        gate_timeout_ms: 3_600_000,
        tier_retries: 2,
        verification_bound_ms: 7_200_000,
        wait: w::SettingsLandingWait::Cleared,
        repairs: None,
        flakes: None,
        hook_timeout_max_seconds: 3_600,
        temper_dir_sign_off: false,
        copy_idle_ask_seconds: 3_600,
        live_copies_per_person: 1_024,
    }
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
