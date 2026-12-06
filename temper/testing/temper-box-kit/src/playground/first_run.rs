//! The stock box's first arrival, then Start over and leave (setup/testing.md, 4).
use super::super::{Ended, Scratch, boxed, ctl};
use ctl::{Call, Step, json};
use skein_io::kernel::Exit;
use std::path::{Path, PathBuf};

pub(super) const LAID: &str = "temper: the playground is laid; starting again";
const START: &[&str] = &["playground", "start"];
const END: &[&str] = &["playground", "end"];
const FORGES: &[&str] = &["forge", "list", "--json"];
const LIVE: &[&str] = &["task", "list", "--project", "whiteboard", "--json"];
const ENDED: &[&str] = &["task", "list", "--project", "whiteboard", "--ended", "--json"];
const QUESTION: &[&str] = &["inbox", "--project", "whiteboard", "--kind", "questions", "--json"];

pub fn first_run(no_browser: bool) {
    let scratch = Scratch::new("first-run-laid-whiteboard");
    let directory = scratch.path();
    let paths = ["config", "data", "cache"].map(|name| directory.join(name));
    let [config, data, _] = &paths;
    let check = || super::check_empty(config, data, directory);
    let seen = boxed::run_ctl(
        directory,
        crate::forge_land::deployment_flags(&paths),
        directory,
        steps(data),
        boxed::BOX_DEADLINE,
        |_| check(),
    );
    assert_eq!(seen.exit, Some(Exit::Code(0)), "{}", crate::without_secrets(&seen.stderr));
    assert_eq!(seen.checked, Some(()), "the empty deployment was read while serve was running");
    assert_eq!(seen.left, Some(Vec::new()));
    crate::assert_one_printed_link("first run and two laid starts", &seen.stdout, &seen.stderr);
    let terminal = crate::without_secrets(&seen.stderr);
    assert!(!terminal.contains("restarting") && !terminal.contains(LAID), "{terminal}");
    let log = boxed::box_log(data);
    assert!(log.contains("First run: wrote the configuration, "));
    assert_eq!(log.contains("this temper has no browser"), no_browser);
    assert_eq!(log.matches("Starting serve\n").count(), 3, "first start and one planned restart per laying");
    let serve = serve_log(data);
    assert_eq!(serve.matches(LAID).count(), 2);
    for next in serve.split(LAID).skip(1) {
        assert!(next.contains("listening clients "), "the laid ending is followed by serve listening again");
    }
    scratch.remove();
}

fn serve_log(data: &Path) -> String {
    std::fs::read_to_string(data.join("box/logs/serve.log")).expect("serve's diagnostic log")
}

fn steps(data: &Path) -> Vec<Step> {
    let first = data.to_owned();
    let second = data.to_owned();
    vec![
        Step::Run(Call::sign_in()),
        Step::Run(Call::new(FORGES)),
        Step::Then(Box::new(move |calls| {
            assert_eq!(json(&calls[1])["forges"], serde_json::json!([]));
            assert!(!first.join("box/groups/1").exists() && !first.join("playground-1").exists());
            assert!(!boxed::box_log(&first).contains("Playground: starting"));
            Call::new(START)
        })),
        Step::Run(Call::new(FORGES)),
        Step::Run(Call::new(LIVE)),
        Step::Run(Call::new(ENDED)),
        Step::Run(Call::new(QUESTION)),
        Step::Then(Box::new(move |calls| {
            check_start(&second, calls, 2);
            let branch = check_arrival(&calls[4..7]);
            Call::new(&[
                "task",
                "list",
                "--project",
                "whiteboard",
                "--parent",
                &branch.to_string(),
                "--ended",
                "--json",
            ])
        })),
        Step::Then(Box::new(move |calls| {
            check_ended(
                &calls[7],
                &["Keep boards in the browser's storage", "Queue edits while offline", "Reconnect with backoff"],
            );
            Call::new(END) // Start over is EndPlayground followed by a new start.
        })),
        Step::Then(Box::new({
            let data = data.to_owned();
            move |calls| {
                reset(&calls[8]);
                assert!(!data.join("playground-1").exists(), "Start over retires the first image");
                Call::new(START)
            }
        })),
        Step::Run(Call::new(FORGES)),
        Step::Then(Box::new({
            let data = data.to_owned();
            move |calls| {
                let (place, number) = check_start(&data, calls, 9);
                assert!(number > 1, "Start over makes a new forge");
                assert!(place.is_dir());
                Call::new(END)
            }
        })),
        Step::ThenIf(Box::new({
            let data = data.to_owned();
            move |calls| {
                reset(&calls[11]);
                let number = forge(&calls[10]);
                for name in
                    [format!("playground-{number}"), format!("box/groups/{number}"), format!("box/started/{number}")]
                {
                    assert!(!data.join(&name).exists(), "reset removes {name}");
                }
                None
            }
        })),
    ]
}

fn reset(answer: &Ended) {
    assert_eq!(answer.exit, Some(Exit::Code(0)));
    assert_eq!(answer.stdout, b"reset\n");
}

fn forge(read: &Ended) -> u64 {
    let value = json(read);
    let [forge] = value["forges"].as_array().expect("forges").as_slice() else { panic!("one forge") };
    assert_eq!(forge["state"], "connected");
    assert_eq!(forge["login"], "temper");
    forge["number"].as_u64().expect("forge number")
}

fn check_start(data: &Path, calls: &[Ended], at: usize) -> (PathBuf, u64) {
    assert_eq!(calls[at].exit, Some(Exit::Code(0)));
    assert_eq!(calls[at].stdout, b"running\n");
    let number = forge(&calls[at + 1]);
    let place = data.join(format!("playground-{number}"));
    assert!(place.join("forge-image").is_file());
    assert!(data.join(format!("box/started/{number}")).is_file());
    // The fake admits the present image before it starts serving. A connected
    // row for this new forge follows the handover and the adopted repo's reconcile.
    assert!(!place.join("admin_token").exists(), "reconcile took over the fake's handover");
    (place, number)
}

fn check_arrival(calls: &[Ended]) -> u64 {
    let live = json(&calls[0]);
    let rows = live["tasks"]["rows"].as_array().expect("live task rows");
    let titles = ["Add Japanese translations", "Fix cursor jitter at high zoom", "Offline mode"];
    for title in titles {
        assert_eq!(rows.iter().filter(|row| row["chip"]["title"]["bytes"] == title).count(), 1, "{title} is in flight");
    }
    check_ended(
        &calls[1],
        &["Bump dependencies", "Export a board as SVG", "Show who's viewing a board", "Undo across reconnects"],
    );
    let needs = json(&calls[2]);
    let [question] = needs["inbox"]["rows"].as_array().expect("waiting questions").as_slice() else {
        panic!("one question waits on the owner")
    };
    assert!(question["object"]["question"]["message"].is_u64());
    rows.iter().find(|row| row["chip"]["title"]["bytes"] == "Offline mode").expect("milestone")["chip"]["task"]
        .as_u64()
        .expect("milestone task")
}

fn check_ended(read: &Ended, titles: &[&str]) {
    let value = json(read);
    let rows = value["ended"]["rows"]["rows"].as_array().expect("ended task rows");
    for title in titles {
        assert_eq!(rows.iter().filter(|row| row["chip"]["title"]["bytes"] == *title).count(), 1, "{title} landed");
    }
}
