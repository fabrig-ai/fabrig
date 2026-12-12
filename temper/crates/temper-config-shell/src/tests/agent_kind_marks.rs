use super::{WORKER_ENGINE, document, facts};
use crate::{Shape, parse, render};
use jig_domain_core_vocabulary::documents::summary::AGENT_KIND_MARKS;
use jig_protocol_config::{self as config, read::Object};
use serde_json::json;
use std::fmt::Write;

const TABLE: &str = "[agent_kind_marks]\n";
const OVERRIDE: &str = "[agent_kind_marks]\ngoal = 5\n";
const ENGINE_WORKERS: &str = "workers = \"127.0.0.1:7200\"\n";

#[test]
fn kind_marks_round_trip_as_the_engine_member() {
    for (shape, prefix) in [(Shape::Standalone, ""), (Shape::EngineAlone, ENGINE_WORKERS)] {
        for (table, expected) in [("", None), (TABLE, Some(json!({}))), (OVERRIDE, Some(json!({"goal": 5})))] {
            let read = parse(format!("{prefix}{table}").as_bytes(), shape, &facts()).expect("kind marks file");
            let rendered = render(&read.file, shape);
            let again = parse(&rendered, shape, &facts()).expect("rendered kind marks file");
            assert_eq!(again.file, read.file);
            assert_eq!(again.document, read.document);
            assert_eq!(document(&read)["engine"].get("agent_kind_marks"), expected.as_ref());
        }
    }
}

#[test]
fn jig_accepts_the_marks_object_from_the_file() {
    let read = parse(OVERRIDE.as_bytes(), Shape::Standalone, &facts()).expect("standalone kind marks");
    let doc = config::document(&read.document, &config::DocumentLimits { bytes: 4096, tokens: 256, depth: 16 })
        .expect("start's JSON");
    let engine = Object::new(&doc, 0).expect("start object").member(&doc, b"engine").expect("engine member");
    let at =
        Object::new(&doc, engine).expect("engine object").member(&doc, b"agent_kind_marks").expect("kind marks member");
    let path = config::Path::root().member(b"engine").member(b"agent_kind_marks");
    let mut problems = config::Problems::empty();
    let marks = config::agent_kind_marks(&doc, at, &path, &mut problems).expect("Jig's marks");
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(marks.iter().map(|mark| (mark.name.as_ref(), mark.mark)).collect::<Vec<_>>(), [(b"goal".as_slice(), 5)]);
}

#[test]
fn a_worker_file_refuses_the_kind_marks_table() {
    let text = format!("{WORKER_ENGINE}{OVERRIDE}");
    let refusal = parse(text.as_bytes(), Shape::WorkerAlone, &facts()).expect_err("engine-side table");
    assert_eq!(
        refusal.problems,
        ["temper.toml:2: agent_kind_marks: a key of temper-box's or temper-engine's file, not temper-worker's"]
    );
}

#[test]
fn invalid_kind_marks_name_their_key_and_line() {
    for (entry, key, words) in [
        ("goal = 0", "goal", "an integer from 1 to 5"),
        ("goal = 6", "goal", "an integer from 1 to 5"),
        ("goal = 1.0", "goal", "an integer from 1 to 5"),
        ("\"not a name\" = 1", "not a name", "a charter name other than job"),
        ("job = 1", "job", "a charter name other than job"),
    ] {
        let text = format!("{TABLE}chat = 1\n{entry}\n");
        let refusal = parse(text.as_bytes(), Shape::Standalone, &facts()).expect_err("invalid kind mark entry");
        assert_eq!(refusal.problems, [format!("temper.toml:3: agent_kind_marks.{key}: {words}")]);
    }
}

#[test]
fn startup_mark_paths_point_at_the_written_entries() {
    let read = parse(OVERRIDE.as_bytes(), Shape::Standalone, &facts()).expect("standalone kind marks");
    assert_eq!(
        read.keys.render_member("engine.agent_kind_marks.goal", "invalid mark"),
        "temper.toml:2: agent_kind_marks.goal: invalid mark"
    );
}

fn marks_table(count: u32) -> String {
    let mut text = TABLE.to_owned();
    for index in 0..count {
        writeln!(text, "kind-{index} = 1").expect("string");
    }
    text
}

#[test]
fn a_kind_marks_table_accepts_its_full_bound() {
    let text = marks_table(AGENT_KIND_MARKS);
    let read = parse(text.as_bytes(), Shape::Standalone, &facts()).expect("kind marks at the bound");
    let bound = usize::try_from(AGENT_KIND_MARKS).expect("kind mark count fits usize");
    assert_eq!(read.file.agent_kind_marks.expect("present marks").len(), bound);
}

#[test]
fn a_kind_marks_table_refuses_one_past_its_bound() {
    let text = marks_table(AGENT_KIND_MARKS + 1);
    let refusal = parse(text.as_bytes(), Shape::Standalone, &facts()).expect_err("too many kind marks");
    assert_eq!(
        refusal.problems,
        [format!(
            "temper.toml:1: agent_kind_marks: a table of up to {AGENT_KIND_MARKS} agent kind names (not job) mapped to integers 1 to 5"
        )]
    );
}
