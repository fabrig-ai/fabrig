//! Live named outcomes from a landed commit's whole runs (temper/docs/design/domain/after-landing.md, 9).
use super::*;
use skein_forge::api::{Answer, Commit, Error, Read};
use temper_engine_domain_world::host_tool::forge_host_tool;
use temper_protocol_temper_dir::CI_TOML;

const READ_CI: &[u8] = b"read_ci";
const ASK: u32 = 96;
const NOT_LOGGED: Commit = [0x93; 32];
const IDS: &[&str] = &["suite.P", "suite.F", "suite.S", "suite.U"];
const NOT_OBSERVED: &str = "not observed: suite.P\nnot observed: suite.F\nnot observed: suite.S\nnot observed: suite.U";
const COMPACT: &[u8] = br"<testsuite><testcase classname='suite' name='F'><failure/></testcase></testsuite>";
const FULL: &[u8] = br"<testsuite>
    <testcase classname='suite' name='P'/>
    <testcase classname='suite' name='F'><failure/></testcase>
    <testcase classname='suite' name='S'><skipped/></testcase>
</testsuite>";
const CUT: &[u8] = br"<testsuite><testcase classname='suite' name='P'/><testcase classname='suite' name='F'><failure/>";
const WITH_RESULTS: &[u8] = b"[[tiers]]\nname = 'slow'\nworkflow = 'slow.yml'\nignored = ['docs']\nartifact = 'report'\nformat = 'junit'\nresults = 'results'\n";
const LINES: &[u8] = b"[[tiers]]\nname = 'slow'\nworkflow = 'slow.yml'\nartifact = 'report'\nformat = 'lines'\n";

fn chat_for(ci: &[u8], answer_bound: Option<u32>) -> (World, engine::Assignment) {
    let mut world = tier_runs::world(false, Tier::default());
    if let Some(bound) = answer_bound {
        world.env.limits.call_answer_bytes = bound;
    }
    attempts::offset_run_ids(&mut world);
    results_chat(world, ci)
}

fn results_chat(world: World, ci: &[u8]) -> (World, engine::Assignment) {
    let hello = protocol::hello_slots(Token::new(7), 2, Box::new([]));
    start_chat_with_files(world, hello, &[(CI_TOML, ci)])
}

fn hex(commit: Commit) -> String {
    String::from_utf8(forge_top::commit_text(&commit).into_vec()).expect("commit in hex")
}

fn ask(world: &mut World, chat: &engine::Assignment, completion: u32, at: Commit, ids: &[&str]) -> (String, bool) {
    let input = format!(
        r#"{{"what":"tests","commit":"{}","tests":{}}}"#,
        hex(at),
        serde_json::to_string(ids).expect("test ids in JSON")
    );
    let (body, error) = forge_host_tool(world, chat, completion, READ_CI, input.as_bytes());
    (String::from_utf8(body.into_vec()).expect("UTF-8 tool answer"), error)
}

fn artifact(world: &World, run: &raw::Run, name: &str) -> Read {
    Read::Artifact { run: run.id, name: name.as_bytes().into(), max_bytes: world.env.limits.forge.client.answer_bytes }
}

fn file(run: &raw::Run, bytes: &[u8], truncated: bool) -> Answer {
    Answer::File {
        head: translate::commit(run.commit),
        path: b"report.xml".as_slice().into(),
        bytes: bytes.into(),
        truncated,
    }
}

fn heading(run: &raw::Run, source: &str) -> String {
    let commit = hex(translate::commit(run.commit));
    let link = tier_runs::run_url(run);
    format!(
        "slow run 2, its whole run: forge run {} {link}, run id {}, at {commit}, artifact {source}:",
        run.number, run.id
    )
}

fn artifact_reads(world: &World) -> Vec<Read> {
    world
        .forge_reads
        .as_ref()
        .expect("recorded forge reads")
        .iter()
        .map(|(_, read)| read)
        .filter(|read| matches!(read, Read::Artifact { .. }))
        .cloned()
        .collect()
}

#[test]
fn named_outcomes_read_the_whole_run_of_a_still_red_landing() {
    let (world, chat) = chat_for(WITH_RESULTS, None);
    let (mut world, [_, blamed, _], _) = red_range_in(world, &chat, None);
    let commit = merge(&world, blamed);
    let whole = &tier_runs::workflow_runs(&world, b"slow.yml")[1]; // Baseline, whole, rerun, probe.
    let read = artifact(&world, whole, "results");
    let header = heading(whole, "results");
    let gone = format!(
        "slow: no observed result: the forge no longer has artifact results of forge run {}, or never had it.",
        whole.number
    );
    for (at, (answer, expected, ids)) in [
        (Ok(file(whole, FULL, false)), format!("{header}\npassed: suite.P\nfailed: suite.F\nskipped: suite.S\nnot observed: suite.U"), &["suite.P", "suite.F", "suite.P", "suite.S", "suite.U"][..]),
        (Ok(file(whole, CUT, true)), format!("{header}\npassed: suite.P\nnot observed: suite.F\nnot observed: suite.S\nnot observed: suite.U\nIts artifact was cut at the read's bound: a test past the cut is not observed."), IDS),
        (Err(Error::Missing), format!("{gone}\n{NOT_OBSERVED}"), IDS),
        (Ok(file(whole, b"not a JUnit report", false)), format!("slow: no observed result: artifact results is no JUnit report temper reads.\n{NOT_OBSERVED}"), IDS),
        (Err(Error::Forbidden), format!("slow: no observed result: artifact results could not be read: forbidden.\n{NOT_OBSERVED}"), IDS),
    ].into_iter().enumerate() {
        world.forge_reads = Some(Vec::new());
        world.scripted_forge_reads = vec![(read.clone(), answer)];
        let completion = ASK + u32::try_from(at).expect("bounded test rows");
        assert_eq!(ask(&mut world, &chat, completion, commit, ids), (expected, false));
        assert_eq!(artifact_reads(&world).as_slice(), std::slice::from_ref(&read));
    }
    assert!(matches!(change_state(&world, blamed), State::Red { .. }));
}

const TRIAGE_PROJECT: u32 = 1; // The forge world's seeded project.
const TRIAGE_CHARTER: u32 = 4; // The scripted reviewer charter, used here for a separate project task.
const TRIAGE_REQUEST: u8 = 94;
const RUNNER_SETUP_FAULT: u32 = 1000; // The fake's permille rate for faulting every setup.
const WHOLE_LOG: &str = "failure: suite.F\nwhole run: remaining tests finished\n";
const RERUN_LOG: &str = "failure: suite.F\nfailed-test rerun: reproduced in isolation\n";

fn start_triager(world: &mut World) -> engine::Assignment {
    sign_in(world);
    let mut intent = world.chat(TRIAGE_PROJECT, b"Triage the red tier verdict with read_ci.");
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        intent.ops.iter_mut().next()
    else {
        panic!("triager task")
    };
    batch[0].executor = people::TaskExecutor::Agent { charter: TRIAGE_CHARTER };
    let authority = &mut batch[0].authority;
    // Keep only the project's ordinary forge read, never a repair's delegated authority.
    authority.tools = jig_domain_core::ToolFamilies::JIG.read.0;
    authority.grants = authority.grants.iter().filter(|grant| grant.kind == 1).cloned().collect();
    authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    assigned_chat(world, TRIAGE_REQUEST, intent)
}

fn log_failure(world: &mut World, job: &raw::Job, log: &str) {
    fake::set_job_log(&mut world.fake, b"org/repo", job.id, raw::WORKFLOW_STEP, log.as_bytes())
        .expect("forge keeps the failed step's log");
}

#[test]
fn a_triager_finds_the_reruns_first_failure_and_the_named_passes_with_read_ci_alone() {
    let mut world = tier_runs::world(false, Tier::default()).with_read_only_charter(TRIAGE_CHARTER);
    attempts::offset_run_ids(&mut world);
    let (mut world, coordinator) = results_chat(world, WITH_RESULTS);
    baseline(&mut world);
    let change = produce(&mut world, &coordinator, 93, b"failures", b"suite.F\n");
    verifying(&mut world, change);
    let landing = merge(&world, change);
    let tip = u64::from_be_bytes(landing[8..16].try_into().expect("fake commit id"));

    // Fault the whole part's first attempt, then let its retry and the selected rerun run the tests.
    world.fake_env.limits.setup_faults = RUNNER_SETUP_FAULT;
    until(&mut world, RUN_TICKS, "the whole run's runner fault", |world| {
        tier_runs::runs(world).last().is_some_and(|run| run.commit == tip && run.state == raw::RunState::Completed)
    });
    world.fake_env.limits.setup_faults = 0;
    until(&mut world, RUN_TICKS * 3, "the tier judged the landing red", |world| {
        tier(world).record.sequence == 2 && tier(world).posting.is_none()
    });
    let runs = tier_runs::runs(&world);
    let [_, whole, rerun] = runs.as_slice() else { panic!("baseline, whole and failed-test rerun") };
    let whole_job = attempts::completed_job(&world, whole).job;
    let rerun_job = attempts::completed_job(&world, rerun).job;
    log_failure(&mut world, &whole_job, WHOLE_LOG);
    log_failure(&mut world, &rerun_job, RERUN_LOG);
    let results = artifact(&world, whole, "results");
    world.scripted_forge_reads.push((results.clone(), Ok(file(whole, FULL, false))));
    let triager = start_triager(&mut world);
    assert!(!triager.run.policy.shell && !triager.run.policy.agents);

    let words = read_landing_checks(&mut world, &triager, landing);
    let digits = hex(landing);
    let whole_url = tier_runs::run_url(whole);
    let verdict = format!("temper/verdict/slow: failed slow run 2 found this landing red: suite.F. {whole_url}");
    let local = words.lines().skip_while(|line| *line != verdict).collect::<Vec<_>>();
    let [_, no_job, first, first_pin, second, second_pin, rerun_row, rerun_pin] = local.as_slice() else {
        panic!("red row then three pinned attempts: {words}")
    };
    assert_eq!(*no_job, "No job attempt resolved from this check's link.");
    for (run, job, part, attempt, row, pin) in [
        (whole, &whole_job, "judged run", 1, first, first_pin),
        (whole, &whole_job, "judged run", 2, second, second_pin),
        (rerun, &rerun_job, "failed-test rerun", 1, rerun_row, rerun_pin),
    ] {
        assert_ne!(run.number, run.id);
        assert_eq!(
            *row,
            format!(
                "temper/tier/slow/test: failed slow run 2 {part}, forge run {}, attempt {attempt}: failed. {}",
                run.number,
                tier_runs::run_url(run)
            )
        );
        assert_eq!(*pin, format!("read_ci what=job commit {digits} run {} job {} attempt {attempt}", run.id, job.id));
    }

    let (log, error) = follow_job_line(&mut world, &triager, rerun_pin);
    assert!(!error, "{log}");
    assert_eq!(log, format!("Job {} run {}, failed step 1 Run test:\n{RERUN_LOG}", rerun_job.id, rerun.id));

    world.forge_reads = Some(Vec::new());
    let header = heading(whole, "results");
    let expected = format!("{header}\npassed: suite.P\nfailed: suite.F\nskipped: suite.S\nnot observed: suite.U");
    assert_eq!(ask(&mut world, &triager, ASK, landing, IDS), (expected, false));
    assert_eq!(artifact_reads(&world), [results]);
    assert!(matches!(change_state(&world, change), State::Red { .. }));
    world.close();
}

#[test]
fn compact_junit_fallback_observes_only_its_listed_failure() {
    let (mut world, chat, [_, blamed, _]) = red_range();
    let commit = merge(&world, blamed);
    let whole = &tier_runs::workflow_runs(&world, b"slow.yml")[1];
    let read = artifact(&world, whole, "report");
    world.forge_reads = Some(Vec::new());
    world.scripted_forge_reads.push((read.clone(), Ok(file(whole, COMPACT, false))));
    let expected = format!(
        "{}\nnot observed: suite.P\nfailed: suite.F\nnot observed: suite.S\nnot observed: suite.U",
        heading(whole, "report")
    );
    assert_eq!(ask(&mut world, &chat, ASK, commit, IDS), (expected, false));
    assert_eq!(artifact_reads(&world), [read]);
}

#[test]
fn a_landing_with_no_source_does_not_read_an_artifact() {
    let (mut world, chat) = chat_for(LINES, None);
    let change = produce(&mut world, &chat, 93, b"file", b"all tests pass");
    verifying(&mut world, change);
    let commit = merge(&world, change);
    world.forge_reads = Some(Vec::new());
    assert_eq!(
        ask(&mut world, &chat, ASK, commit, IDS),
        (format!("slow: no observed result: it has not judged this landing yet.\n{NOT_OBSERVED}"), false)
    );
    assert_eq!(
        ask(&mut world, &chat, ASK + 1, NOT_LOGGED, IDS),
        (format!("The landing log holds no landing at {}: no tier's outcome is kept for it.", hex(NOT_LOGGED)), false)
    );
    cleared(&mut world, change);
    sign_in(&mut world);
    assert_eq!(
        ask(&mut world, &chat, ASK + 2, commit, IDS),
        (format!("slow: no observed result: it names no JUnit results.\n{NOT_OBSERVED}"), false)
    );
    let head =
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", CI_TOML, b"# No tiers configured.\n", 1)
            .expect("landing branch with changed CI settings");
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(b"main".as_slice().into()),
            key: None,
        },
    })));
    until(&mut world, LANDING_TICKS, "changed CI settings heard", |world| {
        world
            .root
            .forge()
            .repository_revision(forge_world::REPO)
            .is_some_and(|revision| revision.commit == Some(translate::commit(head)))
    });
    assert_eq!(
        ask(&mut world, &chat, ASK + 3, commit, IDS),
        (format!("slow: no observed result: it is no longer configured.\n{NOT_OBSERVED}"), false)
    );
    assert_eq!(artifact_reads(&world), [] as [Read; 0]);
}

#[test]
fn named_outcomes_bound_whole_lines_and_count_the_omitted_suffix() {
    const CALL_BYTES: u32 = 512;
    const ID_BYTES: usize = 120; // A heading, three IDs and the omitted count fit in 512 bytes, four IDs do not.
    let ids = ["p", "f", "s", "u"].map(|id| id.repeat(ID_BYTES));
    let (mut world, chat) = chat_for(WITH_RESULTS, Some(CALL_BYTES));
    let change = produce(&mut world, &chat, 93, b"file", b"verifying");
    let commit = merge(&world, change);
    let expected = format!(
        "slow: no observed result: it has not judged this landing yet.\nnot observed: {}\nnot observed: {}\nnot observed: {}\n1 more lines not shown.",
        ids[0], ids[1], ids[2]
    );
    assert_eq!(ask(&mut world, &chat, ASK, commit, &ids.each_ref().map(String::as_str)), (expected, false));
}

#[test]
fn named_outcomes_are_refused_under_the_same_authority_as_checks() {
    let mut world = World::configured(true, true);
    world.adopt();
    world.send(protocol::hello_slots(Token::new(7), 1, Box::new([])));
    let mut intent = adoption_chat(&world);
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        intent.ops.iter_mut().next()
    else {
        panic!("chat")
    };
    batch[0].authority.grants = Box::new([people::Grant {
        connector: 0,
        kind: 1,
        pattern: people::Pattern {
            segments: [b"forge".as_slice(), b"forge.example", b"org", b"repo", b"branch"].map(Box::from).into(),
            last: people::Last::Exact(b"main".as_slice().into()),
        },
    }]);
    let chat = assigned_chat(&mut world, 92, intent);
    world.forge_reads = Some(Vec::new());
    let input = format!(r#"{{"what":"checks","commit":"{}"}}"#, hex(NOT_LOGGED));
    let (body, error) = forge_host_tool(&mut world, &chat, ASK, READ_CI, input.as_bytes());
    assert!(error);
    assert_eq!(
        ask(&mut world, &chat, ASK + 1, NOT_LOGGED, IDS),
        (String::from_utf8(body.into_vec()).expect("UTF-8 tool answer"), true)
    );
    assert_eq!(world.forge_reads.as_ref().expect("recorded forge reads").as_slice(), []);
}

#[test]
fn a_refused_artifact_read_does_not_hold_the_next_tier() {
    const TWO: &[u8] = b"[[tiers]]\nname = 'slow'\nworkflow = 'slow.yml'\nartifact = 'report'\nformat = 'junit'\nresults = 'first'\n[[tiers]]\nname = 'second'\nworkflow = 'goal.yml'\nartifact = 'report'\nformat = 'junit'\nresults = 'second'\n";
    let (mut world, chat) = results_chat(tier_runs::world(false, Tier { goals: true, ..Tier::default() }), TWO);
    let change = produce(&mut world, &chat, 93, b"file", b"all tests pass");
    let commit = merge(&world, change);
    cleared(&mut world, change);
    sign_in(&mut world);
    let first = &tier_runs::workflow_runs(&world, b"slow.yml")[1];
    let second = &tier_runs::workflow_runs(&world, b"goal.yml")[1];
    let first_read = artifact(&world, first, "first");
    let second_read = artifact(&world, second, "second");
    world.forge_reads = Some(Vec::new());
    world.scripted_forge_reads =
        vec![(first_read.clone(), Err(Error::Missing)), (second_read.clone(), Ok(file(second, FULL, false)))];
    let first_heading = format!(
        "slow: no observed result: the forge no longer has artifact first of forge run {}, or never had it.",
        first.number
    );
    let second_heading = heading(second, "second").replacen("slow run", "second run", 1);
    assert_eq!(
        ask(&mut world, &chat, ASK, commit, &["suite.P"]),
        (format!("{first_heading}\nnot observed: suite.P\n{second_heading}\npassed: suite.P"), false)
    );
    assert_eq!(artifact_reads(&world), [first_read, second_read]);
}

#[test]
fn named_outcomes_refuse_test_ids_past_the_configured_byte_limit() {
    let (mut world, chat) = chat_for(WITH_RESULTS, None);
    let limit = skein_lib::usize_of(world.env.limits.forge.tiers.test_id_bytes);
    let id = "a".repeat(limit);
    let too_long = format!("{id}a");
    assert_eq!(
        ask(&mut world, &chat, ASK, NOT_LOGGED, &[&id]),
        (format!("The landing log holds no landing at {}: no tier's outcome is kept for it.", hex(NOT_LOGGED)), false)
    );
    assert_eq!(
        ask(&mut world, &chat, ASK + 1, NOT_LOGGED, &[&too_long]),
        (format!("Invalid host call: tests is out of range; each id is at most {limit} bytes."), true)
    );
}
