//! Scratch-tree tests for the authored benchmark guard rule (tools/repository-step/design.md, 3).

use fabrig_boundary::smith::authored_guard_breaches;
use fabrig_boundary::snapshot::Snapshot;
use skein_scratch::Scratch;
use std::fs;

const TASK: &str = "smith/benchmarks/tasks/probes/tools/task.toml";
const OTHER_TASK: &str = "smith/benchmarks/tasks/fixtures/tools/task.toml";
const DESIGN: &str = "smith/docs/design/domain/tools.md";

fn scratch(files: &[(&str, &str)]) -> Scratch {
    let tree = Scratch::new("boundary-smith");
    for (name, text) in files {
        let path = tree.path().join(name);
        fs::create_dir_all(path.parent().expect("fixture directory")).expect("create fixture directory");
        fs::write(path, text).expect("write fixture file");
    }
    tree
}

#[test]
fn a_guard_can_name_a_numbered_heading() {
    let tree = scratch(&[
        (
            TASK,
            r#"guards = ["domain/tools.md, section 5.3", "domain/tools.md, section 6", "domain/tools.md, section 7"]"#,
        ),
        (DESIGN, "###### 5.3. Tool limits\n## 6 Tool output\n# 7\n"),
    ]);
    assert_eq!(authored_guard_breaches(&Snapshot::walked(tree.path()).expect("list fixture")), Vec::<String>::new());
}

#[test]
fn every_absent_file_is_reported_with_its_guard() {
    let tree = scratch(&[
        (TASK, r#"guards = ["domain/run.md, section 1", "domain/tools.md, section 5.3"]"#),
        (OTHER_TASK, r#"guards = ["shell/settings.md, section 1"]"#),
    ]);
    assert_eq!(
        authored_guard_breaches(&Snapshot::walked(tree.path()).expect("list fixture")),
        [
            format!("{OTHER_TASK}: guards[0]: \"shell/settings.md, section 1\": design file does not exist"),
            format!("{TASK}: guards[0]: \"domain/run.md, section 1\": design file does not exist"),
            format!("{TASK}: guards[1]: \"domain/tools.md, section 5.3\": design file does not exist"),
        ]
    );
}

#[test]
fn a_section_absent_from_its_file_is_refused() {
    let tree = scratch(&[(TASK, r#"guards = ["domain/tools.md, section 5.3"]"#), (DESIGN, "## 2. Tools\n")]);
    assert_eq!(
        authored_guard_breaches(&Snapshot::walked(tree.path()).expect("list fixture")),
        [format!("{TASK}: guards[0]: \"domain/tools.md, section 5.3\": guarded section does not exist")]
    );
}

#[test]
fn a_guard_without_a_section_separator_is_refused() {
    let tree = scratch(&[(TASK, r#"guards = ["domain/tools.md 5.3"]"#)]);
    assert_eq!(
        authored_guard_breaches(&Snapshot::walked(tree.path()).expect("list fixture")),
        [format!("{TASK}: guards[0]: \"domain/tools.md 5.3\": expected '<design file>, section <number>'")]
    );
}

#[test]
fn a_section_number_cannot_match_a_longer_numbers_prefix() {
    let tree = scratch(&[(TASK, r#"guards = ["domain/tools.md, section 5.3"]"#), (DESIGN, "### 5.31. Tool limits\n")]);
    assert_eq!(
        authored_guard_breaches(&Snapshot::walked(tree.path()).expect("list fixture")),
        [format!("{TASK}: guards[0]: \"domain/tools.md, section 5.3\": guarded section does not exist")]
    );
}

#[test]
fn a_manifest_without_guards_passes() {
    let tree = scratch(&[(TASK, "id = \"tools\"\n")]);
    assert_eq!(authored_guard_breaches(&Snapshot::walked(tree.path()).expect("list fixture")), Vec::<String>::new());
}
