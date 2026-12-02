#![cfg(test)]
extern crate alloc;

use alloc::collections::BTreeSet;
use jig_protocol_store_tasks::{SCHEMA, admitted_limits, tasks_v13};
use skein_codegen::{
    bounds_text,
    drift::{check_text, entries},
    generate, parse,
};
use tasks_v13::Record as _;

const AGAIN: &str = "run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p jig-protocol-store-tasks --test drift -E 'test(=generated_code_has_no_drift)'";

#[test]
#[expect(clippy::disallowed_methods, reason = "jig's round: reads SKEIN_CODEGEN_WRITE to refresh codec drift files")]
fn generated_code_has_no_drift() {
    let root = skein_scratch::paths::package();
    let write = std::env::var_os("SKEIN_CODEGEN_WRITE").is_some_and(|value| value == "1");
    let generated = root.join("src/generated");
    let path = generated.join("tasks.rs");
    let schema = parse(SCHEMA).expect("tasks schema");
    check_text(&path, &generate(&schema).records, write, AGAIN);
    // Report admitted rows at the schema ceilings, not independent list ceilings.
    let ceilings = admitted_limits(&tasks_v13::CEILINGS);
    let bounds = bounds_text(tasks_v13::DECLARATIONS, ceilings.values().as_slice());
    check_text(&root.join("bounds/tasks.bounds"), &bounds, write, AGAIN);
    assert_eq!(entries(&generated), BTreeSet::from([path]), "{}: generated files", generated.display());
}

#[test]
fn kept_answers_and_results_fit_the_bound_of_one_full_inbox() {
    use tasks_v13::{CEILINGS, Limits, TaskInterests};

    const COUNT: u32 = 4;
    let limits = Limits {
        task_interests_inbox: COUNT,
        task_interests_unrecorded_answers: COUNT,
        task_interests_unrecorded_results: COUNT,
        ..CEILINGS.at_most(16)
    };
    let words = Limits { task_interests_unrecorded_answers: 0, task_interests_unrecorded_results: 0, ..limits };
    let encoded = TaskInterests::encoded_bound(&words).unwrap();
    let decoded = TaskInterests::decoded_bound(&words).unwrap();
    let admitted = admitted_limits(&limits);
    assert_eq!(TaskInterests::encoded_bound(&admitted), Some(encoded), "one encoded inbox including list headers");
    assert_eq!(TaskInterests::decoded_bound(&admitted), Some(decoded), "one decoded inbox");

    for answers in 0..=COUNT {
        for results in 0..=(COUNT - answers) {
            let split = Limits {
                task_interests_inbox: COUNT - answers - results,
                task_interests_unrecorded_answers: answers,
                task_interests_unrecorded_results: results,
                ..limits
            };
            assert!(
                TaskInterests::encoded_bound(&split).unwrap() <= encoded,
                "{answers} answers and {results} results, encoded"
            );
            assert!(
                TaskInterests::decoded_bound(&split).unwrap() <= decoded,
                "{answers} answers and {results} results, decoded"
            );
        }
    }
}
