//! The short path through main on fakes (temper/docs/design/testing/process-tier.md).
use crate::support;

#[test]
fn a_scratch_binary_answers_one_chat_and_drains() {
    let scratch = support::Scratch::new("main-wiring");
    support::lay_configuration(scratch.path(), &support::Forge::Unreached);
    // Use init's default fence, with the run-files parent on a separate root.
    let run_files = skein_scratch::Scratch::new("wiring-run-files");
    let shape = temper_config_shell::Shape::Standalone;
    let mut file = support::read_file(&scratch.path().join(temper_config_shell::FILE), shape);
    file.reach = temper_config_shell::Reach::confined();
    file.reach.scratch = Some(run_files.path().to_str().expect("fixture parent").into());
    support::write_private(&scratch.path().join(temper_config_shell::FILE), &temper_config_shell::render(&file, shape));
    support::stock_agent(scratch.path());
    let peer = support::fake_llm(Box::new([support::chat_script(support::ANSWER)]));
    let seen = support::run(
        scratch.path(),
        support::person::answered_chat(b"Hello", support::ANSWER),
        Some(peer),
        support::WITHIN,
    );
    assert_eq!((seen.signed_in, seen.finished), (1, true));
    let journal = String::from_utf8_lossy(&seen.stderr);
    if journal.lines().any(|line| line == "reach: runs are confined") {
        let roots: Vec<_> = std::fs::read_dir(run_files.path()).expect("scratch parent").collect();
        let [root] = roots.as_slice() else { panic!("one worker's layout: {roots:?}") };
        let root = root.as_ref().expect("private layout").path();
        assert!(
            journal.lines().any(|line| line.starts_with("run ") && line.contains(root.to_str().expect("run files"))),
            "{journal}"
        );
        // Reap detaches the run directory before the worker drains; the trash
        // sweep may finish at this start or the next.
        assert!(std::fs::read_dir(root.join("scratch")).expect("run parent").next().is_none());
    }
    scratch.remove();
}
