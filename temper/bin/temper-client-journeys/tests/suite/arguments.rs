//! The shipped print command's report and destination (temper/docs/design/client/web/journeys.md, 6).
use skein_scratch::{Scratch, paths};
use std::{fs, process::Command};
use temper_client_shell_web::journey;

#[test]
fn print_reports_redaction_then_destination_then_caution() {
    let scratch = Scratch::new("journeys-print-output");
    let init = Command::new("git")
        .args(["init", "--quiet"])
        .env_clear()
        .current_dir(scratch.path())
        .output()
        .expect("git init");
    assert!(init.status.success(), "{}", String::from_utf8_lossy(&init.stderr));
    let overlay = "temper/docs/design/client/web/journeys/overlay.css";
    let source = scratch.path().join(overlay);
    fs::create_dir_all(source.parent().expect("journeys root")).expect("journeys root");
    fs::write(&source, "body { color: red; }\n").expect("checkout overlay");
    let cwd = scratch.path().join("nested");
    fs::create_dir(&cwd).expect("working directory");
    let file = scratch.path().join("journey.recording");
    let out = scratch.path().join("out");
    let secret = ["private", "-link"].concat().into_bytes();
    let recording = temper_client_journeys_kit::fixture_with_marks_and_secret(Some(secret.into()));
    fs::write(&file, &recording).expect("recording");
    let given = "private-text";
    let redacted = journey::redact(&recording, &[given.as_bytes().into()]).expect("redacted fixture");
    let output = Command::new(paths::binary("temper-client-journeys"))
        .args(["print", "--redact", given])
        .arg(&file)
        .arg(&out)
        .env_clear()
        .current_dir(&cwd)
        .output()
        .expect("print");
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stderr.len(), 0);
    assert_eq!(
        String::from_utf8(output.stdout).expect("stdout"),
        format!(
            "link: 1; stored: 0; typed: 0; given: 1; places replaced: {}\nprinted journey into {}\nThese aren't all a secret could be: any other private text stands unless --redact names it, so read the pages before you commit them.\n",
            redacted.places,
            out.display()
        )
    );
    assert!(out.join("temper/docs/design/client/web/journeys/journey/01.html").is_file());
    assert_eq!(fs::read(file).expect("original remains"), recording.as_ref());
    assert_eq!(fs::read(out.join(overlay)).expect("printed overlay"), b"body { color: red; }\n");
}

#[test]
fn journey_walk_and_print_refuse_a_working_directory_outside_a_checkout() {
    let scratch = Scratch::new("journeys-no-checkout");
    let why = format!("{} is not in a Git checkout", scratch.path().display());
    for (arguments, code, stderr) in [
        (
            &["journey", "walk", "welcome", "--bin", ".", "--bundle", ".", "--scratch", "."][..],
            1,
            format!("failed: {why}\n"),
        ),
        (
            &["print", "missing.recording", "out"][..],
            2,
            format!(
                "temper-client-journeys print: {why}\nusage:\n  temper-client-journeys print [--redact TEXT]... FILE OUT\n"
            ),
        ),
    ] {
        let output = Command::new(paths::binary("temper-client-journeys"))
            .args(arguments)
            .env_clear()
            .env("GIT_CEILING_DIRECTORIES", scratch.path().parent().expect("scratch parent"))
            .current_dir(scratch.path())
            .output()
            .expect("run binary");
        assert_eq!(output.status.code(), Some(code), "{arguments:?}");
        assert_eq!(output.stdout, b"", "{arguments:?}");
        assert_eq!(output.stderr, stderr.as_bytes(), "{arguments:?}");
    }
    assert_eq!(fs::read_dir(scratch.path()).expect("scratch").count(), 0);
}
