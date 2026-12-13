//! fabrig's project charters (temper/docs/design/protocol/temper-dir.md, 8.1).
use super::wake_pins::wake_text;
use alloc::collections::BTreeMap;
use jig_domain_core::{Charter, Limits, settings::Current};
use jig_domain_tasks::{REASON_NAMES, Reasons, Tools};
use jig_protocol_config as config;
use skein_scratch::paths;
use std::fs;
use temper_engine_domain::{
    deployment_charters_after,
    room::{HostPart, carried_charter},
};
use temper_protocol_temper_dir::{DeploymentCharters, judge_files, read_project_charter};

const DIRECTORY: &str = ".temper/charters";
const ALTERNATIVE: &[u8] = b"gpt-6.2-sol";

#[expect(clippy::disallowed_methods, reason = "the fixture looks up one stock catalogue entry")]
fn deployment() -> (Current, Limits) {
    let engine = crate::tests::stock::initial_engine();
    let core = config::core(engine, [1; 16], 7);
    let mut defaults = core.defaults;
    let alternative = defaults
        .models
        .iter()
        .find(|entry| !entry.withdrawn && entry.model.name.as_ref() == ALTERNATIVE)
        .expect("the fixture's goal alternative is in the stock catalogue");
    for charter in &mut defaults.charters {
        match charter.number {
            5 => {
                assert_ne!(charter.policy.model.name.as_ref(), ALTERNATIVE, "the goal must name two distinct models");
                charter.policy.tools = Tools(1023);
                charter.policy.agents = true;
                charter.policy.alternatives = Box::new([alternative.model.clone()]);
                charter.rest = false;
            }
            2 => {
                charter.policy.tools = Tools(514);
                charter.policy.alternatives = Box::new([]);
                charter.rest = false;
            }
            _ => {}
        }
    }
    let limits =
        Limits { run_bytes: crate::tests::stock::generated().own.root.journal.run_bytes, ..engine.limits.core };
    (Current::new(defaults, &limits, &core.kinds), limits)
}

#[expect(clippy::disallowed_macros, reason = "give repository paths to the project charter judge")]
fn charter_files() -> BTreeMap<Box<str>, Box<[u8]>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(paths::workspace().join(DIRECTORY)).expect("fabrig's project charters") {
        let entry = entry.expect("charter directory entry");
        assert!(
            entry.file_type().expect("charter file type").is_file(),
            "not a regular file: {}",
            entry.path().display()
        );
        let name = entry.file_name().into_string().expect("UTF-8 charter filename");
        files.insert(
            format!("{DIRECTORY}/{name}").into_boxed_str(),
            fs::read(entry.path()).expect("read project charter").into_boxed_slice(),
        );
    }
    files
}

#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::print_stderr,
    reason = "report the project charter judge's faults as text"
)]
fn fabrig_project_charters_leave_the_briefs_floor() {
    let files = charter_files();
    let inputs: Box<[_]> = files.iter().map(|(path, body)| (path.as_bytes(), body.as_ref())).collect();
    let (current, limits) = deployment();
    let engine = crate::tests::stock::initial_engine();
    let host = crate::settings::host_part(engine, Some(&super::agent().declaration()));
    let deployment = deployment_charters_after(&current, 4, &limits, &host, &[]);
    let figures = crate::limits::stock();
    let bounds = temper_engine_domain_forge::settings::Bounds::from_forge(&figures.forge);
    let verdict = judge_files(&inputs, &deployment, &bounds, &[]);
    for (path, body) in &files {
        report_room(path, body, &current, &limits, &deployment, &host);
    }
    for fault in &verdict.faults {
        let path = core::str::from_utf8(&fault.path).unwrap_or("<non-UTF-8 path>");
        let why = core::str::from_utf8(&fault.why).unwrap_or("<non-UTF-8 fault>");
        std::eprintln!("{path}:{}: {why}", fault.line);
    }
    assert!(verdict.method && verdict.faults.is_empty(), "fabrig's project charter files must pass .temper/'s check");
}

#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::print_stderr,
    clippy::use_debug,
    reason = "report the two wakes' byte figures, with the judge alone deciding acceptance"
)]
fn report_room(
    path: &str,
    body: &[u8],
    current: &Current,
    limits: &Limits,
    deployment: &DeploymentCharters,
    host: &HostPart,
) {
    let Some(name) = path.strip_prefix(".temper/charters/").and_then(|stem| stem.strip_suffix(".md")) else { return };
    let Ok(text) = core::str::from_utf8(body) else { return };
    let Ok(project) = read_project_charter(name.as_bytes(), text) else { return };
    let Some(room) = deployment.offered.iter().find(|room| room.name == project.settings) else { return };
    let engine = crate::tests::stock::initial_engine();
    let stock = engine.charters.iter().find(|charter| charter.name.as_deref() == Some(project.settings.as_ref()));
    let number = stock.expect("the fixture keeps stock's names").number;
    let mut charter = carried_charter(current, number, &[], limits).expect("offered charter's carried models");
    // This deployment fixture has no overlay words: the project replaces the stock words.
    charter.policy.instructions = project.instructions;
    charter.parts = project.parts;
    for wake in room.wakes {
        let cost = host.on_wake(&charter, wake.wake.reasons());
        let words = wake.wake.word_bytes(&charter.policy.instructions, &charter.parts);
        let margin = wake.bytes.map(|room| i128::from(room).saturating_sub(i128::from(words)));
        let measure = core::str::from_utf8(wake.measure.name()).expect("ASCII measure");
        let wake_name = core::str::from_utf8(wake.wake.name()).expect("ASCII wake name");
        std::eprintln!(
            "{path} (charter {number}), {wake_name}: owned {}, encoded {}; project words {words}, room {:?} ({measure}), margin {margin:?}",
            cost.owned,
            cost.encoded,
            wake.bytes
        );
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "compare a paragraph in both Markdown charters")]
fn both_chat_charters_explain_how_to_steer_milestone_goals() {
    let sentences = [
        "Your brief's plan lists each milestone you started with its goals under it.",
        "Steer those goals as your own delegates, one level down: use `message` to send words or defer a question \
         until a goal ends; use `amend` to change a goal's dependencies on other goals or its budget within the \
         milestone's; and use `release`, `measure`, `cancel` and `introduce` as needed.",
        "Steer only to keep the plan your person agreed to.",
        "Ask your person before changing what a goal builds or cancelling one.",
        "A goal's landing never wakes you: to act on one, defer a question until that goal ends.",
    ];
    let stock = core::str::from_utf8(crate::stock::COPY_CHAT_INSTRUCTIONS).unwrap();
    let fabrig = fs::read_to_string(paths::workspace().join(DIRECTORY).join("chat.md")).unwrap();
    for (name, instructions) in [("stock", stock), ("fabrig", fabrig.as_str())] {
        let paragraph = instructions.split("\n\n").find(|part| part.starts_with(sentences[0])).expect(name);
        assert_eq!(paragraph.split_whitespace().collect::<Box<[_]>>().join(" "), sentences.join(" "), "{name}");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test compares phrases in the project's UTF-8 Markdown")]
fn fabrig_design_rules_reach_their_wakes() {
    let results = Reasons::FIRST
        .union(Reasons::RESULT)
        .union(Reasons::NOTICE)
        .union(Reasons::NOTHING_AWAITED)
        .union(Reasons::ESCALATION)
        .union(Reasons::PROPOSAL)
        .union(Reasons::PERSON_STALLED)
        .union(Reasons::WORDS);
    let rules = [
        (
            "deliver each section's **Not yet** entry ending `[in flight: change N]` once the call starting it returns task number N",
            Reasons::ALL,
        ),
        ("its tests' place, a world or a file", Reasons::ALL),
        ("with a **Design departs** entry (`DESIGN.md`, section 2)", Reasons::ALL),
        ("as they will stand once the goal lands", Reasons::ALL),
        ("**A lean design, eventually.**", Reasons::FIRST),
        // DESIGN.md, section 1 prohibits editing drafts.
        ("**The project's design rules** hold for every design file you write", Reasons::FIRST),
        ("counts test kits' public types too", Reasons::FIRST),
        ("**Detail on demand:**", results),
    ];
    let text = fs::read_to_string(paths::workspace().join(DIRECTORY).join("goal.md")).expect("fabrig's goal charter");
    let project = read_project_charter(b"goal", &text).expect("read fabrig's goal charter");
    let (current, limits) = deployment();
    let mut charter: Charter = carried_charter(&current, 5, &[], &limits).expect("charter 5");
    assert_eq!(charter.name.as_deref(), Some(project.settings.as_ref()));
    charter.policy.instructions = project.instructions;
    charter.parts = project.parts;
    for name in REASON_NAMES {
        let wake = Reasons::named(name).expect("known wake");
        let text = wake_text(&charter, wake);
        let text = core::str::from_utf8(&text).expect("fabrig charter Markdown");
        for (phrase, wakes) in rules {
            if wakes.meets(wake) {
                assert!(
                    text.contains(phrase),
                    "fabrig charter 5 wake {} lacks {phrase:?}",
                    core::str::from_utf8(name).unwrap()
                );
            }
        }
    }
}
