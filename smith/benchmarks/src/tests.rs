mod comparison;

use std::path::PathBuf;

use crate::check_task;

const DOCUMENT: &str = include_str!("../tests/recorded/empty-seed-probe.toml");

fn person_document(name: &str, suffix: &str) -> Result<crate::Task, crate::Refusal> {
    let scratch = skein_scratch::Scratch::new("bench-tests");
    let root = scratch.path().to_path_buf().join(format!("smith-bench-person-{name}-{}", std::process::id()));
    std::fs::create_dir_all(root.join("seed")).expect("empty seed");
    let file = root.join("task.toml");
    std::fs::write(&file, format!("{DOCUMENT}{suffix}")).expect("task document");
    check_task(&file, &smith_bench_fixtures::common::design(&skein_scratch::paths::package()))
}

#[test]
fn a_person_line_names_its_tool_cue_and_ends_in_a_newline() {
    let task =
        person_document("cue", "[[person]]\nwhen = { tool-call = { tool = 'wait' } }\ntext = \"next line\\n\"\n")
            .expect("person cue");
    assert_eq!(
        task.person,
        [crate::agent::Cue {
            when: crate::agent::Trigger::ToolCall { tool: "wait".into() },
            text: "next line\n".into()
        }]
    );
}

#[test]
fn a_start_trigger_or_a_two_line_person_text_is_refused() {
    for (name, document) in [
        ("start", "[[person]]\nwhen = 'start'\ntext = \"next line\\n\"\n"),
        ("two-lines", "[[person]]\nwhen = 'answer'\ntext = \"first\\nsecond\\n\"\n"),
    ] {
        assert!(person_document(name, document).expect_err("bad cue").key.starts_with("person"));
    }
}

#[test]
fn a_person_line_over_4088_bytes_is_refused() {
    let suffix = format!("[[person]]\nwhen = 'answer'\ntext = \"{}\\n\"\n", "x".repeat(4088));
    assert!(person_document("long", &suffix).expect_err("long line").reason.contains("4,088"));
}

#[test]
fn a_person_line_without_its_final_newline_is_refused() {
    let suffix = "[[person]]\nwhen = 'answer'\ntext = 'line'\n";
    assert!(person_document("unfinished", suffix).expect_err("unfinished line").reason.contains("ending in a newline"));
}

#[test]
fn more_than_63_later_person_lines_are_refused() {
    let suffix = "[[person]]\nwhen = 'answer'\ntext = \"line\\n\"\n".repeat(64);
    assert!(person_document("many", &suffix).expect_err("many lines").reason.contains("63"));
}

#[test]
fn a_person_cue_for_an_unoffered_tool_is_refused() {
    let suffix = "[[person]]\nwhen = { tool-call = { tool = 'other' } }\ntext = \"line\\n\"\n";
    assert!(person_document("tool", suffix).expect_err("unknown tool").reason.contains("does not offer"));
}

#[test]
fn a_variant_replaces_person_lines_and_effort() {
    let task = person_document(
        "variant",
        r#"
effort = "low"
input_end = "after-answer"
[[person]]
when = { tool-call = { tool = "wait" } }
text = "base\n"
[[variant]]
name = "later"
effort = "medium"
input_end = "after-last-cue"
[[variant.person]]
when = "answer"
text = "replacement\n"
"#,
    )
    .expect("variant cue");
    let variant = task.with_variant("later").expect("variant");
    assert_eq!(
        variant.person,
        [crate::agent::Cue { when: crate::agent::Trigger::Answer, text: "replacement\n".into() }]
    );
    assert_eq!(variant.effort.as_deref(), Some("medium"));
    assert_eq!(variant.input_end, Some(crate::agent::Close::AfterLastCue));
}

fn sample_suite() -> crate::Suite {
    crate::read_suite(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/recorded/suites/sample.toml"))
        .expect("recorded suite")
}

fn sample_catalogue() -> Vec<crate::CatalogueTask> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let manifest = root.join("tests/recorded/tasks/valid/task.toml");
    let task = check_task(&manifest, &smith_bench_fixtures::common::design(&root)).expect("recorded task");
    crate::testing::task::sample_catalogue(manifest, task)
}

fn codex_usage(input: u64) -> crate::Usage {
    crate::Usage::Codex { input, cached_input: 20, cache_write: None, output: 10, reasoning: None }
}

fn ledger() -> crate::TokenLedger {
    let mut ledger = crate::TokenLedger::default();
    ledger.declare("root", crate::ScopeKind::Root, crate::Convention::Codex, "root usage not observed").expect("root");
    ledger
}

fn token_conventions_preserve_cache_and_reasoning_boundaries() {
    use crate::{Measure, Usage};

    let codex = codex_usage(100).normalise().expect("Codex mapping");
    assert_eq!(codex.fresh, Measure::Observed { value: 80 });
    assert_eq!(codex.cache_read, Measure::Observed { value: 20 });
    assert_eq!(codex.output, Measure::Observed { value: 10 });
    assert!(matches!(codex.cache_write, Measure::Unavailable { .. }));
    assert!(matches!(codex.reasoning, Measure::Unavailable { .. }));
    let reported = Usage::Codex { input: 100, cached_input: 20, cache_write: Some(5), output: 10, reasoning: Some(4) }
        .normalise()
        .expect("reported optional subsets");
    assert_eq!(reported.fresh, Measure::Observed { value: 80 });
    assert_eq!(reported.cache_write, Measure::Observed { value: 5 });
    assert_eq!(reported.output, Measure::Observed { value: 10 });
    assert_eq!(reported.reasoning, Measure::Observed { value: 4 });
    assert!(
        Usage::Codex { input: 100, cached_input: 20, cache_write: Some(81), output: 10, reasoning: None }
            .normalise()
            .is_err()
    );
    assert!(
        Usage::Codex { input: 100, cached_input: 20, cache_write: None, output: 10, reasoning: Some(11) }
            .normalise()
            .is_err()
    );
    let claude =
        Usage::ClaudeCode { input: 30, cache_read: 70, cache_write: 5, output: 9 }.normalise().expect("Claude mapping");
    assert_eq!(claude.fresh, Measure::Observed { value: 35 });
    assert_eq!(claude.cache_read, Measure::Observed { value: 70 });
    assert_eq!(claude.cache_write, Measure::Observed { value: 5 });
    assert!(matches!(claude.reasoning, Measure::Unavailable { .. }));
    let smith = Usage::SmithEvents {
        input: Some(30),
        cache_read: Some(70),
        cache_write: Some(5),
        output: Some(9),
        reasoning: Some(4),
    }
    .normalise()
    .expect("events mapping");
    assert_eq!(smith.fresh, Measure::Observed { value: 35 });
    assert_eq!(smith.reasoning, Measure::Observed { value: 4 });
    let partial =
        Usage::SmithEvents { input: Some(30), cache_read: None, cache_write: None, output: None, reasoning: None }
            .normalise()
            .expect("nulls preserved");
    assert!(matches!(partial.fresh, Measure::LowerBound { value: 30, .. }));
    assert!(matches!(partial.output, Measure::Unavailable { .. }));
}

fn impossible_and_overflowing_token_records_are_errors() {
    assert!(
        crate::Usage::Codex { input: 1, cached_input: 2, cache_write: None, output: 0, reasoning: None }
            .normalise()
            .is_err()
    );
    assert!(
        crate::Usage::ClaudeCode { input: u64::MAX, cache_read: 0, cache_write: 1, output: 0 }.normalise().is_err()
    );
    let mut ledger = ledger();
    ledger.record("root", "one", codex_usage(u64::MAX)).expect("first response");
    ledger.record("root", "two", codex_usage(100)).expect("second response");
    assert!(ledger.records().expect_err("sum must not wrap").detail.contains("overflow"));
}

fn usage_counts_once_per_response_even_when_repeated_in_another_scope() {
    let mut ledger = ledger();
    ledger
        .declare(
            "child",
            crate::ScopeKind::Child { parent: "root".into() },
            crate::Convention::Codex,
            "child has no own usage",
        )
        .expect("child");
    assert!(ledger.record("root", "response-a", codex_usage(100)).expect("first response"));
    assert!(!ledger.record("root", "response-a", codex_usage(100)).expect("repeat"));
    assert!(!ledger.record("child", "response-a", codex_usage(100)).expect("inherited repeat"));
    assert!(ledger.record("child", "response-b", codex_usage(50)).expect("own child response"));
    assert!(
        ledger
            .record("root", "response-a", codex_usage(101))
            .expect_err("conflicting duplicate")
            .detail
            .contains("conflicting")
    );
    let records = ledger.records().expect("scoped tokens");
    assert_eq!(records.len(), 3);
    assert_eq!(records.last().expect("total").usage.fresh, crate::Measure::Observed { value: 110 });
    assert_eq!(records.last().expect("total").usage.output, crate::Measure::Observed { value: 20 });
}

fn token_totals_name_missing_children_and_never_substitute_for_a_missing_root() {
    let mut ledger = ledger();
    ledger
        .declare(
            "unlinked-child",
            crate::ScopeKind::Child { parent: "root".into() },
            crate::Convention::Codex,
            "rollout does not link child usage",
        )
        .expect("missing child");
    ledger.record("root", "root-response", codex_usage(100)).expect("root usage");
    let records = ledger.records().expect("partial total");
    match &records.last().expect("total").usage.fresh {
        crate::Measure::LowerBound { value, missing } => {
            assert_eq!(*value, 80);
            assert!(missing.iter().any(|reason| reason.contains("unlinked-child")));
        }
        other @ (crate::Measure::Observed { .. } | crate::Measure::Unavailable { .. }) => {
            panic!("missing child must remain a lower bound: {other:?}");
        }
    }
    let mut missing_root = crate::TokenLedger::default();
    missing_root
        .declare("root", crate::ScopeKind::Root, crate::Convention::Codex, "root unavailable")
        .expect("missing root");
    missing_root
        .declare("child", crate::ScopeKind::Child { parent: "root".into() }, crate::Convention::Codex, "not read")
        .expect("child");
    missing_root.record("child", "child-response", codex_usage(100)).expect("child usage");
    assert!(
        matches!(&missing_root.records().expect("total").last().expect("total").usage.fresh, crate::Measure::Unavailable { reason } if reason.contains("root"))
    );
}

fn observed_totals_include_children_compactions_and_helpers_in_their_own_scopes() {
    use crate::{Convention, Measure, ScopeKind, TokenLedger, Usage};

    let mut ledger = TokenLedger::default();
    let scopes = [
        ("root", ScopeKind::Root),
        ("child", ScopeKind::Child { parent: "root".into() }),
        ("compact", ScopeKind::Compaction { parent: "root".into() }),
        ("helper", ScopeKind::Helper { parent: "root".into(), model: "helper-model".into() }),
    ];
    for (id, role) in scopes {
        ledger.declare(id, role, Convention::SmithEvents, "not observed").expect("scope");
        ledger
            .record(
                id,
                &format!("response-{id}"),
                Usage::SmithEvents {
                    input: Some(2),
                    cache_read: Some(3),
                    cache_write: Some(4),
                    output: Some(5),
                    reasoning: Some(0),
                },
            )
            .expect("own response");
    }
    let records = ledger.records().expect("complete total");
    assert_eq!(records.len(), 5);
    let total = &records.last().expect("total").usage;
    assert_eq!(total.fresh, Measure::Observed { value: 24 });
    assert_eq!(total.cache_read, Measure::Observed { value: 12 });
    assert_eq!(total.cache_write, Measure::Observed { value: 16 });
    assert_eq!(total.output, Measure::Observed { value: 20 });
    assert_eq!(total.reasoning, Measure::Observed { value: 0 });
}

fn a_null_usage_field_keeps_its_response_gap_when_later_responses_report_it() {
    use crate::{Convention, Measure, ScopeKind, TokenLedger, Usage};

    let mut ledger = TokenLedger::default();
    ledger.declare("root", ScopeKind::Root, Convention::SmithEvents, "not observed").expect("root");
    for (id, output) in [("missing-response", None), ("reported-response", Some(10))] {
        ledger
            .record(
                "root",
                id,
                Usage::SmithEvents {
                    input: Some(2),
                    cache_read: Some(3),
                    cache_write: Some(4),
                    output,
                    reasoning: None,
                },
            )
            .expect("partial response");
    }
    let records = ledger.records().expect("partial total");
    assert!(
        matches!(&records.last().expect("total").usage.output, Measure::LowerBound { value: 10, missing } if missing.iter().any(|reason| reason.contains("missing-response")))
    );
}

fn measurements_require_reasons_and_the_ledger_requires_a_root_and_one_convention() {
    use crate::{Convention, Measure, ScopeKind, TokenLedger};

    for text in [r#"{"state":"unavailable","reason":""}"#, r#"{"state":"lower-bound","value":1,"missing":[]}"#] {
        assert!(serde_json::from_str::<Measure<u64>>(text).is_err());
    }
    assert!(TokenLedger::default().records().is_err());
    let mut ledger = ledger();
    assert!(ledger.declare("second-root", ScopeKind::Root, Convention::Codex, "not observed").is_err());
    ledger
        .declare("child", ScopeKind::Child { parent: "root".into() }, Convention::SmithEvents, "not observed")
        .expect("scope");
    assert!(ledger.records().expect_err("mixed conventions").detail.contains("mix"));
}

fn result_readers_refuse_versions_unknown_shapes_and_trailing_documents() {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/recorded/results/attempt.json");
    let text = std::fs::read_to_string(&file).expect("recorded result");
    let mut document: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    document["version"] = 2.into();
    assert_eq!(crate::parse_result(&file, &document.to_string()).expect_err("another version").key, "version");
    document["version"] = crate::RESULT_VERSION.into();
    document["counts"]["extra"] = 1.into();
    assert!(crate::parse_result(&file, &document.to_string()).is_err());
    assert!(crate::parse_result(&file, &format!("{text}{{}}")).is_err());
    let mut result = crate::read_result(&file).expect("recorded result");
    result.spend.usd = crate::Measure::Observed { value: f64::INFINITY };
    assert!(crate::render_result(&result).is_err());
}

fn smith_exit_codes_reconcile_answers_deadlines_and_own_budgets() {
    use crate::{BudgetLimit, End, Exit, FailureReason, Forced, classify_smith_exit};

    assert_eq!(classify_smith_exit(Exit::Code(0), true, Forced::No, None).end, End::Completed);
    assert!(matches!(
        classify_smith_exit(Exit::Code(1), false, Forced::No, None).end,
        End::Failed { reason: FailureReason::Agent, .. }
    ));
    for code in [2, 3] {
        let end = classify_smith_exit(Exit::Code(code), false, Forced::No, None).end;
        assert!(matches!(end, End::Refused { .. }));
        assert!(!end.counts_in_rate());
    }
    for which in [BudgetLimit::Turns, BudgetLimit::Time, BudgetLimit::Spend] {
        let end = classify_smith_exit(Exit::Code(4), false, Forced::No, Some(which)).end;
        assert_eq!(end, End::Budget { which });
        assert!(!end.counts_in_rate());
    }
    assert!(matches!(
        classify_smith_exit(Exit::Code(5), false, Forced::No, None).end,
        End::Failed { reason: FailureReason::InputNeeded, .. }
    ));
    assert!(matches!(
        classify_smith_exit(Exit::Code(130), false, Forced::No, None).end,
        End::Failed { reason: FailureReason::Cancelled, .. }
    ));
    for exit in [Exit::Code(130), Exit::Signal(9)] {
        assert_eq!(classify_smith_exit(exit, false, Forced::Killed, None).end, End::Timeout);
        let accepted = classify_smith_exit(exit, true, Forced::Killed, None);
        assert_eq!(accepted.end, End::Completed);
        assert_eq!(accepted.warnings.len(), 1);
    }
    for (code, accepted) in [(4, false), (0, false), (77, false), (1, true)] {
        assert!(matches!(
            classify_smith_exit(Exit::Code(code), accepted, Forced::No, None).end,
            End::HarnessError { .. }
        ));
    }
}

fn recorded_result() -> crate::AttemptResult {
    crate::read_result(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/recorded/results/attempt.json"))
        .expect("recorded result")
}

fn the_probe_rerun_rule_reports_regressions_and_quarantines_disagreement() {
    use crate::{ProbeVerdict, probe_verdict};
    assert_eq!(probe_verdict(true, None), ProbeVerdict::Passed);
    assert_eq!(probe_verdict(false, None), ProbeVerdict::Rerun);
    assert_eq!(probe_verdict(false, Some(false)), ProbeVerdict::Regression);
    assert_eq!(probe_verdict(false, Some(true)), ProbeVerdict::Quarantined);
    assert_eq!(probe_verdict(true, Some(false)), ProbeVerdict::Quarantined);
}

fn seeded_blocks_and_audit_samples_reproduce_and_keep_every_disagreement() {
    let blocks = crate::interleave(4, 5, 123);
    assert_eq!(blocks, crate::interleave(4, 5, 123));
    for mut block in blocks {
        block.sort_unstable();
        assert_eq!(block, [0, 1, 2, 3]);
    }
    let sample = crate::audit_sample(20, 3, &[0, 19], 45).expect("sample");
    assert_eq!(sample, crate::audit_sample(20, 3, &[0, 19], 45).expect("replay"));
    assert!(sample.contains(&0) && sample.contains(&19));
    assert_eq!(crate::audit_sample(20, 0, &[2, 8], 45).expect("mandatory only"), [2, 8]);
    assert!(crate::audit_sample(2, 3, &[2], 1).is_err());
}

fn bootstrap_intervals_and_effects_reproduce_from_the_seed() {
    let left = [10.0, 11.0, 12.0, 13.0, 14.0];
    let right = [20.0, 21.0, 22.0, 23.0, 24.0];
    let comparison = crate::bootstrap_ratio(&left, &right, 99, 1000).expect("comparison");
    assert_eq!(comparison, crate::bootstrap_ratio(&left, &right, 99, 1000).expect("replay"));
    assert!(comparison.interval_95.lower > 1.0 && comparison.detected);
    let equal = crate::bootstrap_ratio(&[10.0; 5], &[10.0; 5], 99, 1000).expect("equal arms");
    assert!(!equal.detected);
    assert!((equal.ratio - 1.0).abs() < f64::EPSILON);
    assert!(crate::bootstrap_ratio(&[1.0; 3], &[2.0; 3], 99, 1000).is_err());
    assert!(crate::bootstrap_ratio(&[0.0; 5], &[2.0; 5], 99, 1000).is_err());
    let effect = crate::minimum_detectable_effect(0.1, 5).expect("MDE");
    assert!((effect - 0.177_087_548_969_429_24).abs() < 1e-12);
    assert!(crate::coefficient_of_variation(&[f64::MAX; 5]).expect("scaled CV") < f64::EPSILON);
}

fn exact_pass_intervals_hold_at_empty_and_extreme_counts() {
    assert!(crate::pass_interval(0, 0).is_err());
    assert!(crate::pass_interval(2, 1).is_err());
    let single = crate::pass_interval(1, 1).expect("one pass");
    assert!((single.lower - 0.025).abs() < 1e-12);
    assert!((single.upper - 1.0).abs() < f64::EPSILON);
    let all = crate::pass_interval(10, 10).expect("ten passes");
    assert!((all.lower - 0.691_502_892_181_239_2).abs() < 1e-10);
    let middle = crate::pass_interval(5, 10).expect("balanced");
    assert!((middle.lower - 0.187_086_028_447_398_5).abs() < 1e-10);
    assert!((middle.upper - 0.812_913_971_552_601_5).abs() < 1e-10);
    let zero = crate::pass_interval(0, 10).expect("no passes");
    assert!((zero.upper + all.lower - 1.0).abs() < 1e-10);
}

fn summaries_include_failed_attempt_metrics_and_report_budget_and_setup_apart() {
    let template = recorded_result();
    let ends = [
        crate::End::Completed,
        crate::End::Completed,
        crate::End::Timeout,
        crate::End::Budget { which: crate::BudgetLimit::Time },
        crate::End::Refused { setup: "missing login".into() },
    ];
    let results: Vec<_> = ends
        .into_iter()
        .zip([10, 20, 100, 50, 30])
        .enumerate()
        .map(|(index, (end, wall))| {
            let mut result = template.clone();
            result.identity.attempt = format!("attempt-{index}");
            result.outcome.end = end;
            result.timing.task_wall_ms = crate::Measure::Observed { value: wall };
            result
        })
        .collect();
    let summary = crate::summarise(&results, "sample", "small", crate::Design::Single, 1, None, None).expect("summary");
    let group = &summary.groups[0];
    assert_eq!(group.attempts.len(), 5);
    assert_eq!(group.passes.passed, 2);
    assert_eq!(group.passes.failed, 1);
    assert_eq!((group.passes.budget, group.passes.setup), (1, 1));
    let metric = &group.metrics["task_wall_ms"];
    assert_eq!(metric.observed, 5);
    assert_eq!(metric.median, crate::Measure::Observed { value: 30.0 });
    assert_eq!(group.metrics["cpu_ms/pidfd-walk"].observed, 0);
    assert_eq!(group.metrics["cpu_ms/pidfd-walk"].missing.len(), 5);
    assert_eq!(summary.comparisons.len(), 0);
}

fn summaries_audit_disagreements_and_keep_unknown_grades_out_of_observed_rates() {
    let mut results: Vec<_> = (0..10)
        .map(|index| {
            let mut result = recorded_result();
            result.identity.attempt = format!("attempt-{index:02}");
            result
        })
        .collect();
    results[8].outcome.grade = Some(crate::Measure::Observed { value: false });
    results[9].outcome.grade = Some(crate::Measure::unavailable("grader crashed"));
    for result in &mut results[8..] {
        result.outcome.deciding.push("grade".into());
        result.outcome.checks.push(crate::CheckVerdict {
            check: "grade".into(),
            passed: result.outcome.grade.clone().expect("fixture grader"),
            evidence: Vec::new(),
        });
    }
    let summary = crate::summarise(&results, "sample", "small", crate::Design::Single, 3, None, None).expect("summary");
    assert!(summary.audits.contains(&"attempt-08".into()));
    assert_eq!(
        (summary.groups[0].passes.passed, summary.groups[0].passes.failed, summary.groups[0].passes.unavailable),
        (8, 1, 1)
    );
    assert!(matches!(summary.groups[0].passes.interval_95, crate::Measure::Unavailable { .. }));
    let mut changed = results.clone();
    changed[0].identity.task_version += 1;
    assert!(crate::summarise(&changed, "sample", "small", crate::Design::Single, 3, None, None).is_err());
    let mut duplicate = results.clone();
    duplicate.push(results[0].clone());
    assert!(crate::summarise(&duplicate, "sample", "small", crate::Design::Single, 3, None, None).is_err());
}

fn baselines_raise_drift_notices_and_refuse_mixed_configurations() {
    let results: Vec<_> = (0..5)
        .map(|index| {
            let mut result = recorded_result();
            result.identity.attempt = format!("attempt-{index}");
            result
        })
        .collect();
    let summary = crate::summarise(&results, "sample", "small", crate::Design::Single, 3, None, None).expect("summary");
    let baseline = crate::baseline(&summary).expect("one configuration");
    let changed: Vec<_> = results
        .into_iter()
        .map(|mut result| {
            result.timing.task_wall_ms = crate::Measure::Observed { value: 60 };
            result
        })
        .collect();
    let drift =
        crate::summarise(&changed, "sample", "small", crate::Design::Single, 3, Some(&baseline), None).expect("drift");
    assert!(
        drift
            .drift_notices
            .iter()
            .any(|notice| notice.contains("task_wall_ms") && notice.contains("compare in one session"))
    );
    let mut mixed = summary.clone();
    let mut other = summary.groups[0].clone();
    other.arm = "other".into();
    mixed.groups.push(other);
    assert!(crate::baseline(&mixed).is_err());
}

fn matching_committed_medians_replace_estimates_and_stale_pins_do_not() {
    use sha2::{Digest, Sha256};
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let agents = root.join("agents");
    let models = crate::read_model_tiers(&agents.join("models.toml")).expect("tiers");
    let tasks = sample_catalogue();
    let suite = sample_suite();
    let mut result = recorded_result();
    let pin = crate::read_configuration(&agents.join("codex/standard.pin.toml")).expect("pin");
    result.identity.configuration_sha256 = pin.sha256;
    result.identity.prompt_sha256 = format!("{:x}", Sha256::digest(tasks[0].task.prompt.as_bytes()));
    let summary =
        crate::summarise(&[result], "sample", "small", crate::Design::Single, 1, None, None).expect("summary");
    let costs =
        crate::committed_costs(&suite, &tasks, std::slice::from_ref(&summary), &agents, &models).expect("costs");
    assert_eq!((costs["probes/recorded"].seconds, costs["probes/recorded"].tokens), (1, 110));
    let chosen = crate::choose_guards_with_costs(&suite, &tasks, &["benchmarks/README.md, section 5.2".into()], &costs);
    assert_eq!(chosen.selected, ["probes/recorded"]);
    assert_eq!((chosen.estimated_seconds, chosen.estimated_tokens), (2, 220));
    let mut stale = summary;
    stale.groups[0].configuration_sha256 = "old-pin".into();
    assert!(crate::committed_costs(&suite, &tasks, &[stale], &agents, &models).expect("stale ignored").is_empty());
}

fn summaries_compare_complete_interleaved_arms_and_keep_single_runs_apart() {
    let mut results = Vec::new();
    for arm in ["a-reference", "b-candidate"] {
        for index in 0..5 {
            let mut result = recorded_result();
            result.identity.attempt = format!("{arm}-{index}");
            result.identity.arm = arm.into();
            result.timing.task_wall_ms = crate::Measure::Observed { value: if arm == "a-reference" { 30 } else { 60 } };
            results.push(result);
        }
    }
    let comparison = crate::summarise(&results, "sample", "small", crate::Design::Interleaved, 17, None, None)
        .expect("interleaved summary");
    let wall =
        comparison.comparisons.iter().find(|comparison| comparison.metric == "task_wall_ms").expect("wall comparison");
    assert!(
        matches!(&wall.result, crate::Measure::Observed { value } if value.detected && (value.ratio - 2.0).abs() < f64::EPSILON)
    );
    assert_eq!(
        crate::summarise(&results, "sample", "small", crate::Design::Single, 17, None, None)
            .expect("single summary")
            .comparisons
            .len(),
        0
    );
    results[0].timing.task_wall_ms = crate::Measure::unavailable("missing task end");
    let partial = crate::summarise(&results, "sample", "small", crate::Design::Interleaved, 17, None, None)
        .expect("partial summary");
    assert!(matches!(
        partial
            .comparisons
            .iter()
            .find(|comparison| comparison.metric == "task_wall_ms")
            .expect("wall comparison")
            .result,
        crate::Measure::Unavailable { .. }
    ));
}

#[test]
fn token_ledger_and_result_shape_contracts() {
    token_conventions_preserve_cache_and_reasoning_boundaries();
    impossible_and_overflowing_token_records_are_errors();
    usage_counts_once_per_response_even_when_repeated_in_another_scope();
    token_totals_name_missing_children_and_never_substitute_for_a_missing_root();
    observed_totals_include_children_compactions_and_helpers_in_their_own_scopes();
    a_null_usage_field_keeps_its_response_gap_when_later_responses_report_it();
    measurements_require_reasons_and_the_ledger_requires_a_root_and_one_convention();
    result_readers_refuse_versions_unknown_shapes_and_trailing_documents();
    smith_exit_codes_reconcile_answers_deadlines_and_own_budgets();
    seeded_statistics_and_probe_verdict_contracts();
    summary_baseline_and_comparison_contracts();
}

fn seeded_statistics_and_probe_verdict_contracts() {
    the_probe_rerun_rule_reports_regressions_and_quarantines_disagreement();
    task_waivers_keep_raw_passive_failures_and_unavailable_judgments();
    seeded_blocks_and_audit_samples_reproduce_and_keep_every_disagreement();
    bootstrap_intervals_and_effects_reproduce_from_the_seed();
    exact_pass_intervals_hold_at_empty_and_extreme_counts();
}

fn summary_baseline_and_comparison_contracts() {
    summaries_include_failed_attempt_metrics_and_report_budget_and_setup_apart();
    summaries_audit_disagreements_and_keep_unknown_grades_out_of_observed_rates();
    baselines_raise_drift_notices_and_refuse_mixed_configurations();
    matching_committed_medians_replace_estimates_and_stale_pins_do_not();
    summaries_compare_complete_interleaved_arms_and_keep_single_runs_apart();
    comparison::cross_agent_token_fields_pair_across_conventions_and_name_both();
    comparison::cross_agent_spend_is_priced_from_one_table();
    comparison::a_model_missing_from_the_price_table_leaves_priced_spend_unavailable();
    comparison::teardown_resources_and_tool_calls_are_never_compared_across_agents();
    comparison::tool_calls_by_name_are_summarised_per_arm();
    delegation_medians_join_the_arm_summary();
}

fn task_waivers_keep_raw_passive_failures_and_unavailable_judgments() {
    use crate::{CheckVerdict, End, Forced, Measure, Passive};
    let mut result = recorded_result();
    result.outcome.end = End::Completed;
    result.outcome.forced = Forced::No;
    result.health.passive_checks = vec![
        CheckVerdict {
            check: Passive::NoLimitFailure.name().into(),
            passed: Measure::Observed { value: false },
            evidence: vec!["limit record".into()],
        },
        CheckVerdict {
            check: Passive::Paired.name().into(),
            passed: Measure::unavailable("unknown loss"),
            evidence: Vec::new(),
        },
        CheckVerdict {
            check: Passive::Teardown.name().into(),
            passed: Measure::Observed { value: false },
            evidence: vec!["forced".into()],
        },
    ];
    let original = result.health.clone();
    let checks = crate::passive::judge(&result.health, &[Passive::NoLimitFailure], &result.outcome);
    assert_eq!(checks.len(), 2);
    assert!(matches!(checks[0].passed, Measure::Unavailable { .. }));
    assert_eq!(checks[1].passed, Measure::Observed { value: false });
    assert_eq!(result.health, original, "waivers preserve raw evidence");
    result.outcome.forced = Forced::Terminated;
    let checks = crate::passive::judge(&result.health, &[], &result.outcome);
    assert_eq!(checks.len(), 2, "accepted force keeps a warning, not a teardown failure");
    assert_eq!(checks[0].passed, Measure::Observed { value: false });
    result.outcome.end = End::Timeout;
    assert_eq!(crate::passive::judge(&result.health, &[], &result.outcome).len(), 3);
}

fn delegation_medians_join_the_arm_summary() {
    let mut results = Vec::new();
    for index in 0..5 {
        let mut result = recorded_result();
        result.identity.attempt = format!("attempt-{index}");
        result.delegation = crate::Delegation {
            turns: crate::Measure::Observed { value: 10 + index },
            children: crate::Measure::Observed {
                value: vec![crate::Child {
                    conversation: 1,
                    requested: None,
                    share: crate::Share { turns: 3, time_ms: 1000, spend: 10 },
                    clamped: Vec::new(),
                    stop: crate::ChildStop::Budget,
                    turns: 3,
                    time_ms: 100,
                }],
            },
            parent_blocked_ms: crate::Measure::Observed { value: 100 + index },
        };
        results.push(result);
    }
    let summary =
        crate::summarise(&results, "sample", "small", crate::Design::Single, 17, None, None).expect("summary");
    for (name, expected) in [("turns", 12.0), ("children", 1.0), ("children_budget", 1.0), ("parent_blocked_ms", 102.0)]
    {
        assert_eq!(
            summary.groups[0].metrics[&format!("delegation/{name}")].median,
            crate::Measure::Observed { value: expected }
        );
    }
}

#[test]
fn committed_costs_require_only_the_agents_selected_for_that_task() {
    use sha2::{Digest, Sha256};
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let agents = root.join("agents");
    let models = crate::read_model_tiers(&agents.join("models.toml")).expect("tiers");
    let tasks = sample_catalogue();
    let mut suite = sample_suite();
    suite.agents[0].tasks = vec!["probes/recorded".into()];
    let mut excluded = suite.agents[0].clone();
    excluded.agent = crate::Agent::Smith;
    excluded.config = "standard".into();
    excluded.tasks = vec!["probes/recorded/short".into()];
    suite.agents.push(excluded);
    let mut result = recorded_result();
    result.identity.configuration_sha256 =
        crate::read_configuration(&agents.join("codex/standard.pin.toml")).expect("pin").sha256;
    result.identity.prompt_sha256 = format!("{:x}", Sha256::digest(tasks[0].task.prompt.as_bytes()));
    let summary =
        crate::summarise(&[result], "sample", "small", crate::Design::Single, 1, None, None).expect("summary");
    let costs = crate::committed_costs(&suite, &tasks, std::slice::from_ref(&summary), &agents, &models)
        .expect("selected pin costs");
    assert_eq!(costs["probes/recorded"].tokens, 110);
    suite.agents[0].tasks = vec!["probes/recorded/short".into()];
    assert!(crate::committed_costs(&suite, &tasks, &[summary], &agents, &models).expect("excluded group").is_empty());
}
