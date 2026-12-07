//! Public reading on the box's demo (temper/docs/design/client/web/testing.md, 3).
use crate::{Tier, bundle, configuration, forgery, scripted, temper};
use serde_json::{Value, json};
use skein_fake_person_browser::{Script, Step};
use std::{ffi::OsString, path::Path};

// jig's ToolFamilies::JIG.message, in the producer's charter settings.
pub(crate) const MESSAGE: u64 = 2;
const CSV_CHAT: &str = "Add CSV export to widget";
const CSV_COPY: &str = "## Task\n\nAdd CSV export to widget\n[Report: at most ";
const CSV_TITLE: &str = "Export widget's table as CSV";
const BOARD_TITLE: &str =
    "Export widget's table as CSV with visible columns, localized headings and a readable filename for monthly reports";
// The empty task window's {"rows":[],"more":false}, SHA-256's first 8 bytes
// (temper/docs/design/client/ctl/tools-waiting.md, 1).
const NO_LIVE_DELEGATES: &str = "832c124041f0d04e";

impl Tier {
    /// The CSV demo's live public goal with a long title for responsive layout.
    #[must_use]
    pub fn public_demo(name: &str) -> Self {
        let scratch = skein_scratch::Scratch::new(name);
        configuration::public_demo(scratch.path(), &temper(), &bundle());
        scripted::write(scratch.path(), &board_scripts());
        Self { scratch, forged: forgery::request() }
    }

    /// Run the board's model, letting its producer park as soon as it calls `wait`.
    #[must_use]
    pub fn public_board_model(&self) -> temper_box_kit::parent::Guard {
        // The stock producer holds its slot for 10 s before parking. The board
        // seeds a parked producer, not a measurement of the warm wait.
        self.scripted_model_with_parking(Some(2))
    }

    /// Make and publish Demo through ctl alone, keeping its printed page in `answer`.
    #[must_use]
    pub fn ctl_public_board(&self, answer: &Path) -> Script {
        let mut steps = self.ctl_chat(CSV_CHAT, &[]);
        // The copy chat T1 remains separate from the change T2, which the owner
        // tracks on the public board. T2's only live delegate is producer T3.
        steps.extend(self.ctl(&[
            "work",
            "start",
            "--project",
            "1",
            "--way",
            "change",
            "--as-allowed",
            "--model",
            "demo",
            "--key",
            "public-board-change",
            BOARD_TITLE,
        ]));
        // Tracking amends the spec. The fresh task has not had a spec amendment.
        steps.extend(self.ctl(&[
            "task",
            "amend",
            "2",
            "--rev",
            "0",
            "--priority",
            "1",
            "--key",
            "public-board-track",
            "Show the change on the board",
        ]));
        // Watch for its creation before asking the task watch to wait for idle.
        steps.extend(self.ctl(&["task", "list", "--project", "1", "--parent", "2", "--since", NO_LIVE_DELEGATES]));
        steps.extend(self.ctl(&["task", "show", "3", "--until", "phase:idle"]));
        // The browser harness does not expose command stdout to Play.
        steps.extend(through_shell(
            self.ctl(&["project", "amend", "Demo", "--visibility", "public", "--key", "public-board"]),
            "umask 077; answer=$1; shift; exec \"$@\" > \"$answer\"",
            answer,
        ));
        self.ctl_only(steps)
    }
}

fn through_shell(mut steps: [Step; 2], script: &str, answer: &Path) -> [Step; 2] {
    let Step::Run(command) = &mut steps[0] else { unreachable!("ctl starts with a command") };
    let mut args: Vec<OsString> = vec!["-c".into(), script.into(), "seed-public-board".into(), answer.into()];
    args.push(command.program.as_os_str().into());
    args.append(&mut command.args);
    command.args = args;
    command.program = "/bin/sh".into();
    steps
}

fn board_scripts() -> Value {
    let mut value: Value = serde_json::from_slice(temper_fake::demo::WIDGET_SCRIPTS).expect("embedded scripts");
    let chat = value["cued"]
        .as_array_mut()
        .expect("cued scripts")
        .iter_mut()
        .find(|script| script["cue"] == CSV_COPY)
        .expect("CSV chat");
    chat["turns"] = json!(["The public board is ready for its change."]);

    let original = format!("## Task\n\n{CSV_TITLE}");
    let producer = value["cued"]
        .as_array_mut()
        .expect("cued scripts")
        .iter_mut()
        .find(|script| script["cue"] == original)
        .expect("CSV producer");
    producer["cue"] = format!("## Task\n\n{BOARD_TITLE}").into();
    // A result-ended agent with nothing to await wakes as soon as it parks.
    // An unanswered question keeps the producer parked throughout the measurement.
    producer["turns"] = json!([
        {"lines":[{"call":"message","arguments":{"target":2,"form":"question","words":"Which columns should the report include?"}}],"finish":"tool_calls","tokens":10},
        {"lines":[{"call":"wait","arguments":{}}],"finish":"tool_calls","tokens":2}
    ]);
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use temper_fake::llm::{Document, ScriptJoin};

    #[test]
    fn the_public_boards_scripts_leave_its_delegate_waiting() {
        let scripts = board_scripts();
        let document = scripted::document("127.0.0.1:8370", Path::new("/test/state/model.key"));
        let document = serde_json::to_vec(&document).expect("model document");
        let mut joined = ScriptJoin::empty();
        joined
            .push(&document, &serde_json::to_vec(&scripts).expect("board scripts"))
            .expect("the product fake admits the public scripts together");
        let bytes = joined.into_bytes();
        Document::decode_with_scripts(&document, Some(&bytes)).expect("the standalone fake admits the joined scripts");
        let joined: Value = serde_json::from_slice(&bytes).expect("joined scripts");
        let chat = joined["cued"]
            .as_array()
            .expect("cued scripts")
            .iter()
            .find(|script| script["cue"] == CSV_COPY)
            .expect("admitted CSV chat");
        assert_eq!(chat["turns"], json!(["The public board is ready for its change."]));
        let cue = format!("## Task\n\n{BOARD_TITLE}");
        let producer = joined["cued"]
            .as_array()
            .expect("cued scripts")
            .iter()
            .find(|script| script["cue"] == cue)
            .expect("admitted cue for the renamed goal's producer");
        let [question, turn] = producer["turns"].as_array().expect("producer turns").as_slice() else {
            panic!("the delegate asks a question and then parks");
        };
        assert_eq!(MESSAGE, jig_domain_core::ToolFamilies::JIG.message.0);
        assert_eq!(question["finish"], "tool_calls");
        assert_eq!(
            question["lines"],
            json!([{"call":"message","arguments":{"target":2,"form":"question","words":"Which columns should the report include?"}}])
        );
        assert_eq!(turn["finish"], "tool_calls");
        assert_eq!(turn["lines"], json!([{"call":"wait","arguments":{}}]));
    }
}
