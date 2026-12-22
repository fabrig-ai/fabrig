//! Live named outcomes from a landed commit's whole runs.
use super::*;
use skein_forge::api::{Answer, Commit, Read};
use temper_engine_domain_world::host_tool::forge_host_tool;
use temper_engine_domain_world::observed_run::ObservedRun;
use temper_protocol_temper_dir::CI_TOML;

const READ_CI: &[u8] = b"read_ci";
const ASK: u32 = 96;
const NOT_LOGGED: Commit = [0x93; 32];
const IDS: &[&str] = &["suite.P", "suite.F", "suite.S", "suite.U"];
const FULL: &[u8] = br"<testsuite>
    <testcase classname='suite' name='P'/>
    <testcase classname='suite' name='F'><failure/></testcase>
    <testcase classname='suite' name='S'><skipped/></testcase>
</testsuite>";
const WITH_RESULTS: &[u8] = b"[[tiers]]\nname = 'slow'\nworkflow = 'slow.yml'\nignored = ['docs']\nartifact = 'report'\nformat = 'junit'\nresults = 'results'\n";

fn results_chat(world: World, ci: &[u8]) -> (World, ObservedRun) {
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

const TRIAGE_PROJECT: u32 = 1; // The forge world's seeded project.
const TRIAGE_CHARTER: u32 = 4; // The scripted reviewer charter, used here for a separate project task.
const TRIAGE_REQUEST: u8 = 94;
const RUNNER_SETUP_FAULT: u32 = 1000; // The fake's permille rate for faulting every setup.
const WHOLE_LOG: &str = "failure: suite.F\nwhole run: remaining tests finished\n";
const RERUN_LOG: &str = "failure: suite.F\nfailed-test rerun: reproduced in isolation\n";

fn start_triager(world: &mut World) -> ObservedRun {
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
    let whole_url = tier_runs::run_url(whole);
    let verdict = words
        .lines()
        .find(|line| line.starts_with("temper/verdict/slow: failed") && line.contains("found this landing red"))
        .expect("logged red verdict");
    assert!(verdict.contains("suite.F") && verdict.contains(&whole_url), "{verdict}");
    assert_ne!(whole.number, whole.id);
    assert_ne!(rerun.number, rerun.id);
    let first = job_pin(&words, whole, whole_job.id, 1, "judged run", "failed");
    let second = job_pin(&words, whole, whole_job.id, 2, "judged run", "failed");
    let rerun_pin = job_pin(&words, rerun, rerun_job.id, 1, "failed-test rerun", "failed");
    assert!(words.find(verdict) < words.find(first) && words.find(first) < words.find(second));
    assert!(words.find(second) < words.find(rerun_pin));

    let (log, error) = follow_job_line(&mut world, &triager, rerun_pin);
    assert!(!error, "{log}");
    assert_eq!(log, format!("Job {} run {}, failed step 1 Run test:\n{RERUN_LOG}", rerun_job.id, rerun.id));

    world.forge_reads = Some(Vec::new());
    let (outcomes, error) = ask(&mut world, &triager, ASK, landing, IDS);
    assert!(!error, "{outcomes}");
    let heading = outcomes.lines().next().expect("named outcomes heading");
    assert!(heading.contains(&whole_url) && heading.contains("artifact results"), "{heading}");
    for outcome in ["passed: suite.P", "failed: suite.F", "skipped: suite.S", "not observed: suite.U"] {
        assert!(outcomes.lines().any(|line| line == outcome), "{outcomes}");
    }
    assert_eq!(artifact_reads(&world), [results]);
    assert!(matches!(change_state(&world, change), State::Red { .. }));
    world.close();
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
