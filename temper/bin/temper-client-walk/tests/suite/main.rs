//! The binary's table (temper/docs/design/testing/tools.md, 6).
use skein_scratch::{Scratch, paths};
use std::{
    fs,
    process::{Command, Stdio},
};
use temper_client_walk_tool::{TUI, WEB};
fn opening(text: &str) -> String {
    text.lines().take_while(|line| !line.is_empty()).collect::<Vec<_>>().join(" ")
}
fn help(text: &str) -> bool {
    opening(text) == "temper-client-walk: journeys walked in a world, their marks printed as pages."
        && !text.contains("print [") && !text.contains("  pages")
        && text.contains("-h, --help") && text.contains("--version")
        && text.split_whitespace().collect::<Vec<_>>().join(" ").ends_with("temper-client-walk COMMAND --help prints a command; read temper/docs/design/client/journey-walks-world.md, section 1, and temper/docs/design/client/journey-walks.md, section 5.")
}
fn version(text: &str) -> bool {
    let prefix = format!("temper-client-walk {} (", env!("CARGO_PKG_VERSION"));
    let Some(commit) = text.strip_prefix(&prefix).and_then(|text| text.strip_suffix(")\n")) else { return false };
    let hash = commit.strip_suffix("-dirty").unwrap_or(commit);
    commit == "unknown" || (hash.len() == 12 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
}
fn command_help(text: &str) -> bool {
    opening(text) == "internal: not part of temper-client-walk's public command line; it may change without notice."
}
fn print_help(text: &str) -> bool {
    command_help(text) && text.contains("print [--out DIR] [NAME]...") && text.contains("--out DIR")
}
fn pages_help(text: &str) -> bool {
    command_help(text) && text.contains("temper-client-walk pages")
}
fn empty(text: &str) -> bool {
    text.is_empty()
}
fn unknown(text: &str) -> bool {
    text.starts_with("temper-client-walk:") && text.contains("no-such-command")
}
type Check = fn(&str) -> bool;
type Row = (&'static [&'static str], i32, Check, Check);
const ROWS: &[Row] = &[
    (&["--help"], 0, help, empty),
    (&["-h"], 0, help, empty),
    (&["help"], 0, help, empty),
    (&["--version"], 0, version, empty),
    (&["print", "--help"], 0, print_help, empty),
    (&["pages", "--help"], 0, pages_help, empty),
    (&["no-such-command"], 2, empty, unknown),
];
#[test]
fn the_binary_answers_its_table_and_refuses_unknown_commands() {
    let scratch = skein_scratch::Scratch::new("walk-table");
    let mut page = None;
    for (arguments, code, stdout, stderr) in ROWS {
        let output = Command::new(skein_scratch::paths::binary("temper-client-walk"))
            .args(*arguments)
            .env_clear()
            .current_dir(scratch.path())
            .stdin(Stdio::null())
            .output()
            .expect("run binary");
        let out = String::from_utf8(output.stdout).expect("UTF-8 stdout");
        let err = String::from_utf8(output.stderr).expect("UTF-8 stderr");
        assert_eq!(output.status.code(), Some(*code), "{arguments:?}: {err}");
        assert!(stdout(&out), "{arguments:?}: stdout {out:?}");
        assert!(stderr(&err), "{arguments:?}: stderr {err:?}");
        if help(&out) {
            if let Some(previous) = &page {
                assert_eq!(&out, previous);
            } else {
                page = Some(out);
            }
        }
    }
    assert_eq!(fs::read_dir(scratch.path()).expect("scratch").count(), 0);
}

#[test]
fn print_and_pages_refuse_a_working_directory_outside_a_checkout() {
    let scratch = Scratch::new("walk-no-checkout");
    for (command, form) in [("print", "print [--out DIR] [NAME]..."), ("pages", "pages")] {
        let output = Command::new(paths::binary("temper-client-walk"))
            .arg(command)
            .env_clear()
            .env("GIT_CEILING_DIRECTORIES", scratch.path().parent().expect("scratch parent"))
            .current_dir(scratch.path())
            .output()
            .expect("run binary");
        assert_eq!(output.status.code(), Some(2), "{command}");
        assert_eq!(output.stdout, b"", "{command}");
        assert_eq!(
            String::from_utf8(output.stderr).expect("stderr"),
            format!(
                "temper-client-walk {command}: {} is not in a Git checkout\nusage:\n  temper-client-walk {command} {form}\n",
                scratch.path().display()
            ),
        );
    }
    assert_eq!(fs::read_dir(scratch.path()).expect("scratch").count(), 0);
}

#[test]
fn print_uses_the_checkout_above_its_working_directory() {
    let checkout = Scratch::new("walk-checkout");
    let root = checkout.path();
    let init = Command::new("git").args(["init", "--quiet"]).env_clear().current_dir(root).output().expect("git init");
    assert!(init.status.success(), "{}", String::from_utf8_lossy(&init.stderr));
    let journey = root.join(WEB).join("scratch-welcome");
    fs::create_dir_all(&journey).expect("web journey");
    fs::write(journey.join("walk"), "walk 2\nweb see \"Try the playground\"\nweb mark\n").expect("walk");
    fs::create_dir_all(root.join(TUI)).expect("TUI root");
    let shell = "temper/crates/temper-client-shell-web";
    fs::create_dir_all(root.join(shell).join("files")).expect("stylesheet tree");
    let assets = [
        ("temper.css", "body { background: url('files/paper.svg'); }\n"),
        ("task-pages.css", "p {}\n"),
        ("files/paper.svg", "<svg/>\n"),
    ];
    for (file, contents) in assets {
        fs::write(root.join(shell).join(file), contents).expect("asset");
    }
    let cwd = root.join("nested");
    fs::create_dir(&cwd).expect("working directory");
    let output = Command::new(paths::binary("temper-client-walk"))
        .args(["print", "--out", "printed"])
        .env_clear()
        .current_dir(&cwd)
        .output()
        .expect("print");
    let out = cwd.join("printed");
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, format!("printed scratch-welcome\nprinted into {}\n", out.display()).as_bytes());
    assert_eq!(output.stderr, b"");
    let page = out.join(WEB).join("scratch-welcome/01.html");
    assert!(fs::read_to_string(page).expect("page").contains("Try the playground"));
    for (file, contents) in assets {
        assert_eq!(fs::read(out.join(shell).join(file)).expect("copied asset"), contents.as_bytes());
    }
    assert!(!journey.join("01.html").exists(), "print leaves the source alone");
}
