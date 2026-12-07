//! The stock box's first arrival, then Start over and leave (setup/testing.md, 4).
use super::super::{Ended, Scratch, boxed, ctl};
use ctl::{Call, Step, json};
use skein_io::kernel::Exit;
use std::path::{Path, PathBuf};

pub(super) const LAID: &str = "temper: the playground is laid; starting again";
// Use the same signed-in directory as check_empty's native reload and ctl reads.
const CLIENT: &str = "private";
const START: &[&str] = &["playground", "start"];
const END: &[&str] = &["playground", "end"];
const FORGES: &[&str] = &["forge", "list", "--json"];
const LIVE: &[&str] = &["task", "list", "--project", "whiteboard", "--json"];
// The owner's endings include the unlisted land handed over from a chat,
// but not same-titled reviews delegated by a change.
const ENDED: &[&str] = &["task", "list", "--project", "whiteboard", "--mine", "--ended", "--json"];
const NEEDS: &[&str] = &["inbox", "--project", "whiteboard", "--json"];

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

fn call(args: &[&str]) -> Call {
    Call::new(args).in_directory(CLIENT)
}

fn steps(data: &Path) -> Vec<Step> {
    let first = data.to_owned();
    let second = data.to_owned();
    let mut steps = vec![
        Step::Run(Call::sign_in().in_directory(CLIENT)),
        Step::Run(call(FORGES)),
        Step::Then(Box::new(move |calls| {
            assert_eq!(json(&calls[1])["forges"], serde_json::json!([]));
            assert!(!first.join("box/groups/1").exists() && !first.join("playground-1").exists());
            assert!(!boxed::box_log(&first).contains("Playground: starting"));
            // See the arrival's in-flight work, not a race with its first landings.
            // The laid restart reads this operator hold (landing-settings.md, 1.3).
            crate::write_private(&first.join("landing-held"), b"");
            call(START)
        })),
        Step::Run(call(FORGES)),
    ];
    steps.extend(live_pages());
    steps.extend([
        Step::Run(call(ENDED)),
        Step::Run(call(NEEDS)),
        Step::Then(Box::new(move |calls| {
            check_start(&second, calls, 2);
            let [live @ .., ended, needs] = &calls[4..] else { panic!("arrival reads") };
            let ended = json(ended);
            assert!(ended["read_on"].is_null(), "the four owner endings fit in one page");
            let branch = check_arrival(&live_rows(live), ended_rows(&ended), needs);
            call(&["task", "list", "--project", "whiteboard", "--parent", &branch.to_string(), "--ended", "--json"])
        })),
        Step::Then(Box::new(move |calls| {
            check_ended(
                ended_rows(&json(calls.last().expect("ended milestone children"))),
                &["Keep boards in the browser's storage", "Queue edits while offline", "Reconnect with backoff"],
            );
            call(END) // Start over is EndPlayground followed by a new start.
        })),
        Step::Then(Box::new({
            let data = data.to_owned();
            move |calls| {
                reset(calls.last().expect("first reset"));
                assert!(!data.join("playground-1").exists(), "Start over retires the first image");
                call(START)
            }
        })),
        Step::Run(call(FORGES)),
        Step::Then(Box::new({
            let data = data.to_owned();
            move |calls| {
                let (place, number) = check_start(&data, calls, calls.len() - 2);
                assert!(number > 1, "Start over makes a new forge");
                assert!(place.is_dir());
                call(END)
            }
        })),
        Step::ThenIf(Box::new({
            let data = data.to_owned();
            move |calls| {
                let [.., listed, ended] = calls else { panic!("the second forge list and reset") };
                reset(ended);
                let number = forge(listed);
                for name in
                    [format!("playground-{number}"), format!("box/groups/{number}"), format!("box/started/{number}")]
                {
                    assert!(!data.join(&name).exists(), "reset removes {name}");
                }
                None
            }
        })),
    ]);
    steps
}

// The seed has 25 pieces, three chats and the Triager, spread across
// bounded ctl pages. Follow the cursors rather than assuming a first page.
const MAX_TASK_PAGES: usize = 8;

fn live_pages() -> impl Iterator<Item = Step> {
    std::iter::once(Step::Run(call(LIVE))).chain((1..MAX_TASK_PAGES).map(|_| {
        Step::ThenIf(Box::new(|calls| {
            let page = json(calls.last().expect("task list page"));
            let next = page["read_on"].as_str()?;
            let cursor = next
                .split_ascii_whitespace()
                .skip_while(|word| *word != "--after")
                .nth(1)
                .expect("task list continuation cursor");
            let mut next = LIVE.to_vec();
            next.extend(["--after", cursor.trim_matches('\'')]);
            Some(call(&next))
        }))
    }))
}

fn live_rows(calls: &[Ended]) -> Vec<serde_json::Value> {
    assert!(!calls.is_empty(), "the live list was read");
    let mut rows = Vec::new();
    for (index, call) in calls.iter().enumerate() {
        assert_eq!(call.exit, Some(Exit::Code(0)), "live task list page {}", index + 1);
        let page = json(call);
        assert_eq!(page["read_on"].is_null(), index == calls.len() - 1, "all live pages were read");
        let values = if index == 0 { &page["tasks"]["rows"] } else { &page["live"] };
        rows.extend_from_slice(values.as_array().expect("live task rows"));
    }
    rows
}

fn reset(answer: &Ended) {
    assert_eq!(answer.exit, Some(Exit::Code(0)), "{}", crate::without_secrets(&answer.stderr));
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

fn check_arrival(live: &[serde_json::Value], ended: &[serde_json::Value], inbox: &Ended) -> u64 {
    let titles = ["Add Japanese translations", "Fix cursor jitter at high zoom", "Offline mode"];
    // The laid translations chat has the same title as the work it offered.
    let work = || live.iter().filter(|row| row["flags"]["conversation"] == false);
    for title in titles {
        assert_eq!(work().filter(|row| row["chip"]["title"]["bytes"] == title).count(), 1, "{title} is in flight");
    }
    check_ended(
        ended,
        &["Bump dependencies", "Export a board as SVG", "Show who's viewing a board", "Undo across reconnects"],
    );
    // The conflict question is held by the chat; the owner gets its person-task card.
    let inbox = json(inbox);
    let needs = &inbox["needs"];
    assert_eq!(needs["cut"], false, "the project's needs fit in one page");
    let rows = needs["rows"].as_array().expect("waiting needs");
    let [card] = rows.as_slice() else { panic!("one question card waits on the owner, got {} needs", rows.len()) };
    assert_eq!(card["object"], "person_task");
    assert_eq!(card["task"]["live"]["title"]["bytes"], "Which policy should we use for conflicting offline moves?");
    work().find(|row| row["chip"]["title"]["bytes"] == "Offline mode").expect("milestone")["chip"]["task"]
        .as_u64()
        .expect("milestone task")
}

fn ended_rows(page: &serde_json::Value) -> &[serde_json::Value] {
    page["ended"]["rows"]["rows"].as_array().expect("ended task rows")
}

fn check_ended(rows: &[serde_json::Value], titles: &[&str]) {
    for title in titles {
        assert_eq!(
            rows.iter().filter(|row| row["chip"]["title"]["bytes"] == *title).count(),
            1,
            "{title} landed; ended titles: {:?}",
            rows.iter().map(|row| row["chip"]["title"]["bytes"].as_str()).collect::<Vec<_>>(),
        );
    }
}
