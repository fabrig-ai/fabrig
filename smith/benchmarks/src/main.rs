//! Offline checks, frozen arm builds and prepared attempts under shared supervision.

#![forbid(unsafe_code)]

use smith_bench::{Fault, FaultKind};

use std::path::{Path, PathBuf};
use std::process::ExitCode;

// Resolve the crate only for commands that need it (smith/docs/design/benchmarks/README.md, 5.1).
fn benchmark_directory() -> Result<PathBuf, Fault> {
    let directory = std::env::var_os("CARGO_MANIFEST_DIR").filter(|directory| !directory.is_empty());
    directory.map(PathBuf::from).ok_or_else(|| {
        Fault::new(
            FaultKind::Input,
            "CARGO_MANIFEST_DIR is unset: run smith-bench with cargo run -p smith-bench, which sets it",
        )
    })
}

fn repository(benchmark: &Path) -> &Path {
    benchmark.parent().unwrap_or(benchmark)
}

fn default_repository() -> Result<PathBuf, Fault> {
    Ok(repository(&benchmark_directory()?).to_path_buf())
}

fn main() -> ExitCode {
    skein_fail_stop::install();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match dispatch(&arguments) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn dispatch(arguments: &[String]) -> Result<ExitCode, Fault> {
    Ok(match arguments {
        [command, request, flag, tree] if command == "attempt" && flag == "--repository" => {
            attempt_command(Path::new(request), Path::new(tree))
        }
        [command, request] if command == "attempt" => attempt_command(Path::new(request), &default_repository()?),
        [command, rest @ ..] if matches!(command.as_str(), "probe" | "calibrate" | "fix" | "suite") => {
            ExitCode::from(smith_bench::probe::command(&default_repository()?, command, rest)?.code())
        }
        [command, commit, flag, tree] if command == "build" && flag == "--repository" => {
            build_command(Path::new(tree), commit)
        }
        [command, commit] if command == "build" => build_command(&default_repository()?, commit),
        [command] if command == "check" => check_all(&default_repository()?),
        [command, directory] if command == "check" => check(Path::new(directory), &default_repository()?),
        [command, summary, flag, commit] if command == "parity" && flag == "--commit" => {
            parity_command(Path::new(summary), commit)
        }
        [command, summary] if command == "change" => {
            ExitCode::from(smith_bench::parity::change::command(&default_repository()?, Path::new(summary)))
        }
        [command, names @ ..] if command == "validate" => {
            let benchmark = benchmark_directory()?;
            validate_command(&benchmark.join("tasks"), repository(&benchmark), names)
        }
        [command, results, suite, tier, design, seed, options @ ..] if command == "summarise" => report_output(
            summarize_command(&benchmark_directory()?, Path::new(results), suite, tier, design, seed, options),
        ),
        [command, summary, name] if command == "baseline" => {
            report_output(baseline_command(&benchmark_directory()?, Path::new(summary), name, None))
        }
        [command, summary, name, flag, agent, configuration, model, effort]
            if command == "baseline" && flag == "--group" =>
        {
            report_output(baseline_command(
                &benchmark_directory()?,
                Path::new(summary),
                name,
                Some((agent, configuration, model, effort)),
            ))
        }
        [command, flag, suite, tasks_flag, directory, packages @ ..]
            if command == "guards" && flag == "--suite" && tasks_flag == "--tasks" && !packages.is_empty() =>
        {
            guards(&benchmark_directory()?, Path::new(suite), Some(Path::new(directory)), packages)?
        }
        [command, flag, suite, packages @ ..] if command == "guards" && flag == "--suite" && !packages.is_empty() => {
            guards(&benchmark_directory()?, Path::new(suite), None, packages)?
        }
        _ => {
            eprintln!(concat!(
                "usage: smith-bench check [TASKS_DIRECTORY]\n",
                "       smith-bench validate [TASK]...\n",
                "       smith-bench guards --suite SUITE [--tasks TASKS_DIRECTORY] PACKAGE...\n",
                "       smith-bench summarise RESULTS SUITE TIER DESIGN SEED [BASELINE] [--baseline-run SUMMARY] [--landed SUMMARY]...\n",
                "       smith-bench parity SUMMARY --commit SHA\n",
                "       smith-bench change SUMMARY\n",
                "       smith-bench baseline SUMMARY NAME [--group AGENT CONFIGURATION_SHA256 MODEL EFFORT]\n",
                "       smith-bench build COMMIT [--repository REPOSITORY]\n",
                "       smith-bench attempt PREPARED_REQUEST [--repository REPOSITORY]\n",
                "       smith-bench probe PROBE [--agent smith|codex|smith-claude-code] [--attempts N] [--commit COMMIT | --arm DIRECTORY] [--shared-temporary DIRECTORY]\n",
                "       smith-bench calibrate PROBE [--attempts N] [--passes N] [--control COMMIT] [--commit COMMIT | --arm DIRECTORY]\n",
                "       smith-bench fix PROBE --parent COMMIT [--commit COMMIT]\n",
                "       smith-bench suite NAME [--attempts N] [--seed N] [--commit COMMIT | --arm DIRECTORY] [--include TASK]... [--parent COMMIT | --parent-arm DIRECTORY]"
            ));
            ExitCode::from(2)
        }
    })
}

fn build_command(repository: &Path, commit: &str) -> ExitCode {
    report_output(smith_bench::arm::build(repository, commit).map(|built| {
        println!("built {} sha256 {}", built.arm.commit, built.arm.sha256);
        built.directory
    }))
}

fn parity_command(file: &Path, commit: &str) -> ExitCode {
    let result = smith_bench::read_summary(file)
        .map_err(Fault::from)
        .and_then(|summary| smith_bench::parity::verify(&summary, commit).map(|parity| (summary, parity)));
    match result {
        Ok((summary, parity)) => {
            for criterion in parity.criteria {
                let lower_bound = summary.attempts.iter().any(|row| {
                    let repository = row.task == "repository/shell-cwd";
                    row.agent == "codex"
                        && match criterion.name.as_str() {
                            "FT" | "RT" => {
                                repository == (criterion.name == "RT")
                                    && matches!(row.task_wall_ms, smith_bench::Measure::LowerBound { .. })
                            }
                            "FC" | "RC" => {
                                repository == (criterion.name == "RC")
                                    && matches!(row.priced_usd, smith_bench::Measure::LowerBound { .. })
                            }
                            _ => false,
                        }
                });
                println!(
                    "{} statistic={} interval=[{}, {}] margin={} holds={} codex_lower_bound={}",
                    criterion.name,
                    criterion.statistic,
                    criterion.interval.0,
                    criterion.interval.1,
                    criterion.margin,
                    criterion.holds,
                    lower_bound
                );
            }
            ExitCode::from(parity.verdict.code())
        }
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::from(2)
        }
    }
}

fn committed_output(directory: &Path, name: &str) -> Result<PathBuf, Fault> {
    if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')) {
        return Err(Fault::new(FaultKind::Input, "committed output name must use letters, digits, '-' or '_'"));
    }
    std::fs::create_dir_all(directory)?;
    Ok(directory.join(format!("{name}.json")))
}

fn report_output(result: Result<PathBuf, Fault>) -> ExitCode {
    match result {
        Ok(path) => {
            println!("{}", path.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn summarize_command(
    benchmark: &Path,
    results: &Path,
    suite: &str,
    tier: &str,
    design: &str,
    seed: &str,
    options: &[String],
) -> Result<PathBuf, Fault> {
    let design = match design {
        "single" => smith_bench::Design::Single,
        "interleaved" => smith_bench::Design::Interleaved,
        _ => return Err(Fault::new(FaultKind::Input, "design must be single or interleaved")),
    };
    let seed = seed.parse::<u64>().map_err(|error| Fault::new(FaultKind::Input, error.to_string()))?;
    let results = smith_bench::read_results(results)?;
    let (reference, flags) = options
        .split_first()
        .filter(|(first, _)| !first.starts_with("--"))
        .map_or((None, options), |(first, rest)| (Some(Path::new(first)), rest));
    let (inputs, rest) =
        smith_bench::parity::change::Inputs::parse(flags).map_err(|detail| Fault::new(FaultKind::Input, detail))?;
    if !rest.is_empty() || (suite != "parity-change" && !inputs.is_empty()) {
        return Err(Fault::new(FaultKind::Input, "named run inputs require a parity-change summary"));
    }
    let reference = reference.map(smith_bench::read_baseline).transpose()?;
    let reference_arm = if design == smith_bench::Design::Interleaved {
        let file = benchmark.join("suites").join(format!("{suite}.toml"));
        smith_bench::read_suite(&file)?.reference_arm().map(str::to_owned)
    } else {
        None
    };
    let mut summary =
        smith_bench::summarise(&results, suite, tier, design, seed, reference.as_ref(), reference_arm.as_deref())?;
    if suite == "parity-change" {
        smith_bench::parity::change::attach(repository(benchmark), &mut summary, &inputs)?;
    }
    let output = committed_output(&benchmark.join("summaries"), &summary.run)?;
    smith_bench::write_summary(&output, &summary)?;
    Ok(output)
}

fn baseline_command(
    benchmark: &Path,
    summary: &Path,
    name: &str,
    group: Option<(&str, &str, &str, &str)>,
) -> Result<PathBuf, Fault> {
    let summary = smith_bench::read_summary(summary)?;
    let reference = match group {
        None => smith_bench::baseline(&summary)?,
        Some((agent, configuration, model, effort)) => {
            let agent = serde_json::from_value(serde_json::Value::String(agent.into()))?;
            smith_bench::baseline_group(&summary, agent, configuration, model, effort)?
        }
    };
    let output = committed_output(&benchmark.join("baselines"), name)?;
    smith_bench::write_summary(&output, &reference)?;
    Ok(output)
}

fn check_all(repository: &Path) -> ExitCode {
    match smith_bench::check_benchmark_tree(repository) {
        Ok(counts) => {
            println!(
                "checked {} tasks, {} suites, {} configuration pins, {} summaries, {} baselines",
                counts.tasks, counts.suites, counts.configurations, counts.summaries, counts.baselines
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn guards(benchmark: &Path, file: &Path, tasks: Option<&Path>, packages: &[String]) -> Result<ExitCode, Fault> {
    let smith = smith_bench::Packages::read(repository(benchmark))?;
    let selection = guarded_tasks(benchmark, &smith, file, tasks, packages)?;
    for name in selection.selected {
        println!("{name}");
    }
    for (name, reason) in selection.omitted {
        println!("omitted {name}: {reason}");
    }
    println!("estimated {} seconds, {} tokens", selection.estimated_seconds, selection.estimated_tokens);
    Ok(ExitCode::SUCCESS)
}

fn guarded_tasks(
    root: &Path,
    smith: &smith_bench::Packages,
    file: &Path,
    tasks_directory: Option<&Path>,
    packages: &[String],
) -> Result<smith_bench::GuardSelection, smith_bench::Refusal> {
    let suite = smith_bench::read_suite(file)?;
    let default_tasks = root.join("tasks");
    let tasks = smith_bench::catalogue(tasks_directory.unwrap_or(&default_tasks), smith)?;
    let agents = root.join("agents");
    let models = smith_bench::read_model_tiers(&agents.join("models.toml"))?;
    smith_bench::validate_suite(file, &suite, &tasks, &agents, &models)?;
    let summaries_directory = root.join("summaries");
    let mut summaries = Vec::new();
    if summaries_directory.exists() {
        for entry in std::fs::read_dir(&summaries_directory)
            .map_err(|error| smith_bench::Refusal::new(&summaries_directory, "summaries", error.to_string()))?
        {
            let entry = entry
                .map_err(|error| smith_bench::Refusal::new(&summaries_directory, "summaries", error.to_string()))?;
            if entry.path().extension().is_some_and(|extension| extension == "json") {
                summaries.push(smith_bench::read_summary(&entry.path())?);
            }
        }
    }
    let costs = smith_bench::committed_costs(&suite, &tasks, &summaries, &agents, &models)
        .map_err(|error| smith_bench::Refusal::new(file, "summaries", error.detail))?;
    Ok(smith_bench::choose_guards_with_costs(&suite, &tasks, packages, &costs))
}

fn check(directory: &Path, smith: &Path) -> ExitCode {
    match smith_bench::Packages::read(smith).and_then(|packages| smith_bench::check_tree(directory, &packages)) {
        Ok(count) => {
            println!("checked {count} tasks");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn attempt_command(request: &Path, smith: &Path) -> ExitCode {
    match smith_bench::Packages::read(smith)
        .map_err(smith_bench::Fault::from)
        .and_then(|packages| smith_bench::run::attempt_file(request, &packages))
    {
        Ok(recorded) => {
            println!("{}", recorded.directory.join("result.json").display());
            ExitCode::from(smith_bench::judge(&recorded.result).code())
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn validate_command(tasks: &Path, smith: &Path, names: &[String]) -> ExitCode {
    let packages = match smith_bench::Packages::read(smith) {
        Ok(packages) => packages,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    if names == ["probes/credentials"] {
        return match smith_bench::validate::credentials(tasks, &packages) {
            Ok(()) => {
                println!("probes/credentials: offline pair controls passed; no provider used");
                ExitCode::SUCCESS
            }
            Err(reason) => {
                eprintln!("{reason}");
                ExitCode::from(2)
            }
        };
    }
    match smith_bench::validate::validate(tasks, &packages, names) {
        Ok(results) => {
            for result in &results {
                println!("{} seed={} reference={}", result.task, grade_end(&result.seed), grade_end(&result.reference));
            }
            ExitCode::from(u8::from(!results.iter().all(smith_bench::validate::Validation::passed)))
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn grade_end(end: &smith_bench::grade::GradeEnd) -> String {
    match end {
        smith_bench::grade::GradeEnd::Passed => "passed".into(),
        smith_bench::grade::GradeEnd::Failed => "failed".into(),
        smith_bench::grade::GradeEnd::Fault { reason } => format!("fault:{reason}"),
    }
}
