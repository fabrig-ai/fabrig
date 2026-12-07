//! Reading's histories and anchoring steps (temper/docs/design/client/web/testing.md, 3 and 6, item 14).
use skein_fake_person_browser::Step;

/// Eight replies span three windows; the long story reads them by their place.
pub const LONG_MESSAGES: u32 = 8;
/// The long story's shorter screen for crossing the head and then the foot margin.
pub const LATER_HEIGHT: u32 = 600;
/// The second-last reply anchors the position story's read above it to the first.
pub const POSITION_MESSAGES: u32 = 3;
/// Two `PageUp` keys leave the log's foot and show Latest, while the chat opens whole.
pub const LATEST_MESSAGES: u32 = 6;
pub const SHORT_START: &str = "A short conversation";
pub const SHORT_END: &str = "The whole answer.";
pub const INCOMING: &str = "New words from the other reader.";
pub const SENT: &str = "Sent while far back in the conversation.";

pub const TASKS_TITLE: &str = "Inspect the committed transcript";
pub const TASKS_INITIAL: u32 = 3;
pub const TASKS_AWAY: u32 = 4;
pub const TASKS_TAIL: u32 = 5;

#[must_use]
pub fn tasks_input(turn: u32) -> String {
    format!("Please commit Tasks turn {turn}.")
}

#[must_use]
pub fn tasks_reply(turn: u32) -> String {
    format!("Committed Tasks turn {turn}.")
}

/// The whole paragraph; its bottom is the reply's end.
#[must_use]
pub fn tasks_reply_paragraph(turn: u32) -> String {
    // A reply spans several scrollport pages on desktop and phone, while several turns fit the reader's window.
    const LINES: usize = 80;
    format!("{}\n{}", tasks_reply(turn), "Keep this committed line.\n".repeat(LINES))
}

// The page's small-window setting holds its long_text: a thirty-second of a person's
// document_bytes, using the same window mechanism (temper/docs/design/client/web/testing.md, 3).
#[cfg(test)]
const READING_WINDOW_BYTES: usize = 32_768;
// One code line carries each reply's bytes: eight span just past three windows,
// with about two and a half replies held at once, apart from their paragraph height.
const LONG_CODE_WORDS: usize = 2_020;
// Three position replies fit one window, leaving room for its lines and their parts.
const POSITION_CODE_WORDS: usize = 1_520;

/// "Reading paragraph 01."
#[must_use]
pub fn long_words(number: u32) -> Box<[u8]> {
    format!("Reading paragraph {number:02}.").into_bytes().into_boxed_slice()
}

/// The first prose after a reply's code line identifies it even when its incoming
/// message lies on the preceding page of events.
#[must_use]
pub fn reply_opening(number: u32) -> String {
    format!("End of the large code line in reply {number}.")
}

/// "Position paragraph 01."
#[must_use]
pub fn position_words(number: u32) -> Box<[u8]> {
    format!("Position paragraph {number:02}.").into_bytes().into_boxed_slice()
}

/// Latest's numbered paragraph, with four repetitions of its reading words.
#[must_use]
pub fn latest_words(number: u32) -> Box<[u8]> {
    format!("Latest paragraph {number}. {}", "Keep these words available while reading back. ".repeat(4))
        .into_bytes()
        .into_boxed_slice()
}

fn position_replies() -> Vec<(String, String)> {
    // The last two replies have the height the story's PageUps cross. The
    // first is short enough for the read above the anchor to reach it.
    const POSITION_PARAGRAPHS: u32 = 30;
    const FIRST_PARAGRAPHS: u32 = 10;
    (1..=POSITION_MESSAGES)
        .map(|number| {
            let paragraphs = if number >= POSITION_MESSAGES - 1 { POSITION_PARAGRAPHS } else { FIRST_PARAGRAPHS };
            let reply = reading_reply(number, POSITION_CODE_WORDS, paragraphs);
            (
                String::from_utf8(position_words(number).into_vec()).expect("position words"),
                format!("{reply}\n\nEnd of reply {number}."),
            )
        })
        .collect()
}

fn long_replies() -> Vec<(String, String)> {
    // Full replies give PageUp and PageDown height to cross at both margins;
    // the shorter last reply makes opening read its predecessor.
    const WINDOW_PARAGRAPHS: u32 = 40;
    const LAST_PARAGRAPHS: u32 = 30;
    (1..=LONG_MESSAGES)
        .map(|number| {
            let paragraphs = if number < LONG_MESSAGES { WINDOW_PARAGRAPHS } else { LAST_PARAGRAPHS };
            let reply = reading_reply(number, LONG_CODE_WORDS, paragraphs);
            (
                String::from_utf8(long_words(number).into_vec()).expect("long words"),
                format!("{reply}\n\nEnd of reply {number}."),
            )
        })
        .collect()
}

fn reading_reply(number: u32, code_words: usize, paragraphs: u32) -> String {
    use std::fmt::Write as _;
    // A horizontally scrollable code line carries the window's bytes in one node.
    let mut reply = format!("```text\n{}\n```\n\n{}", "data ".repeat(code_words), reply_opening(number));
    for line in 1..=paragraphs {
        write!(reply, "\n\nNumbered line {line:02}. Keep this paragraph available while reading.").expect("reply text");
    }
    reply
}

/// The page at the height the private stylesheet turns anchoring off at.
#[must_use]
pub fn anchoring_off() -> Step {
    Step::Viewport { width: 1280, height: 801 }
}

/// The page back at the kit's height, with the browser's anchoring.
#[must_use]
pub fn anchoring_on() -> Step {
    Step::Viewport { width: 1280, height: 800 }
}

fn tasks_replies() -> Vec<(String, String)> {
    (1..=TASKS_TAIL)
        .map(|turn| {
            let input = if turn == 1 { TASKS_TITLE.into() } else { tasks_input(turn) };
            (input, tasks_reply_paragraph(turn))
        })
        .collect()
}

pub(crate) fn configure() -> serde_json::Value {
    let short = [
        (SHORT_START.into(), SHORT_END.into()),
        ("Latest paragraph".into(), "Keep these words available while reading back. ".repeat(4)),
        (INCOMING.into(), "scripted model".into()),
        (SENT.into(), "scripted model".into()),
    ];
    serde_json::json!({
        "cued": [copy_script(&short), copy_script(&position_replies()), copy_script(&long_replies()), copy_script(&tasks_replies())],
        "asked": [], "otherwise": ["scripted model"]
    })
}

fn copy_script(replies: &[(String, String)]) -> serde_json::Value {
    use serde_json::json;
    let ((title, _), later) = replies.split_first().expect("each chat has an opening reply");
    // A copy's first request is its task brief, not a user turn. The brief
    // also selects this script on later calls; route fresh messages to their
    // own answers rather than counting turns in the model's retained context.
    let mut inputs: Vec<_> = later.iter().enumerate().map(|(at, (cue, _))| json!({"cue":cue,"turn":at + 1})).collect();
    inputs.push(json!({"cue":"","turn":0}));
    let turns: Vec<_> =
        replies.iter().map(|(_, text)| json!({"lines":[{"text":text}],"finish":"stop","tokens":1})).collect();
    json!({"cue":format!("## Task\n\n{title}\n"), "turns":turns, "inputs":inputs})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo_deployment() -> serde_json::Value {
        serde_json::from_slice(&temper_config_shell::init_document(false)).expect("init start")
    }

    #[test]
    fn the_long_history_spans_three_windows_and_the_position_history_stays_inside_one() {
        let long_bytes: usize = long_replies().iter().map(|(_, reply)| reply.len()).sum();
        let position_bytes: usize = position_replies().iter().map(|(_, reply)| reply.len()).sum();
        assert!(long_bytes >= 3 * READING_WINDOW_BYTES, "the long history spans at least three windows: {long_bytes}");
        assert!(
            position_bytes < READING_WINDOW_BYTES,
            "the position history stays inside its window: {position_bytes}"
        );
    }

    /// A startup refusal would otherwise show only in the browser tier.
    #[test]
    fn the_fake_admits_every_historys_replies() {
        let value = demo_deployment();
        let scripts = configure();
        let document = crate::scripted::document("127.0.0.1:8370", std::path::Path::new("/test/state/model.key"));
        let mut joined = temper_fake::llm::ScriptJoin::empty();
        joined
            .push(
                &serde_json::to_vec(&document).expect("model document"),
                &serde_json::to_vec(&scripts).expect("reading scripts"),
            )
            .expect("the product's join admits the world's scripts");
        let llm: serde_json::Value = serde_json::from_slice(&joined.into_bytes()).expect("joined scripts");
        assert_eq!(llm["cued"], scripts["cued"], "every reading reply and input rule is kept whole");
        crate::configuration::shape(value);
        temper_fake::llm::Document::decode_with_scripts(
            &serde_json::to_vec(&document).expect("model document"),
            Some(&serde_json::to_vec(&llm).expect("joined reading scripts")),
        )
        .expect("the standalone fake admits every history's replies");
    }

    #[test]
    fn the_scripted_provider_fits_beside_the_stock_and_box_endpoints() {
        let stock = temper_agent_fixtures::providers::stock();
        let settings = crate::scripted::settings("127.0.0.1:8370");
        let items = settings["items"].as_array().expect("settings items");
        let provider = |number| {
            items
                .iter()
                .find(|item| item["setting"]["kind"] == "provider" && item["setting"]["number"] == number)
                .expect("provider setting")["set"]
                .clone()
        };
        let anthropic = provider(2);
        let browser = provider(4);
        let endpoints = stock["endpoints"].as_array().expect("stock endpoints");
        let retained_stock = endpoints.iter().filter(|endpoint| endpoint["provider"] != "anthropic").count();
        assert_eq!(
            retained_stock
                + anthropic["endpoints"].as_array().expect("Anthropic endpoints").len()
                + browser["endpoints"].as_array().expect("world endpoints").len()
                + 1,
            4,
            "the box's endpoint and the world's fit the standard agent profile"
        );
        let mut expected = temper_box_kit::provider_setup::items(&stock)
            .into_iter()
            .find(|item| item["setting"]["number"] == 2)
            .expect("stock Anthropic")["set"]
            .clone();
        expected.as_object_mut().expect("provider").remove("direct");
        expected["endpoints"].as_array_mut().expect("endpoints").retain(|endpoint| endpoint["number"] == 2);
        assert_eq!(anthropic, expected, "only Anthropic's unused direct route changes");
        let model = &items.iter().find(|item| item["setting"]["kind"] == "model").expect("model setting")["set"];
        assert_eq!(model["number"], 8);
        assert_eq!(model["model"]["provider"], 4);
        assert_eq!(model["model"]["endpoint"], browser["endpoints"][0]["number"]);
    }

    /// A copy brief selects one script; only a fresh message selects a later turn.
    #[test]
    fn each_request_cues_only_its_own_reply() {
        let configuration = configure();
        let scripts = configuration["cued"].as_array().expect("copy scripts");
        let script_for = |title: &[u8]| {
            let title = std::str::from_utf8(title).expect("copy title");
            let brief = format!("## Task\n\n{title}\n[Report: at most 1024 bytes]\n");
            let mut matching = scripts.iter().filter(|script| brief.contains(script["cue"].as_str().expect("cue")));
            let script = matching.next().expect("the brief selects a script");
            assert!(matching.next().is_none(), "{title} must select only its script");
            script
        };
        let reply = |script: &serde_json::Value, words: &[u8]| {
            let words = std::str::from_utf8(words).expect("request words");
            let inputs = script["inputs"].as_array().expect("input rules");
            let rule = inputs.iter().find(|rule| words.contains(rule["cue"].as_str().expect("cue"))).expect("a reply");
            let turn = usize::try_from(rule["turn"].as_u64().expect("turn index")).expect("bounded index");
            script["turns"][turn]["lines"][0]["text"].as_str().expect("reply text").to_owned()
        };
        let short = script_for(SHORT_START.as_bytes());
        assert_eq!(reply(short, b""), SHORT_END);
        for number in 1..=LATEST_MESSAGES {
            assert_eq!(
                reply(short, &latest_words(number)),
                "Keep these words available while reading back. ".repeat(4)
            );
        }
        assert_eq!(reply(short, INCOMING.as_bytes()), "scripted model");
        assert_eq!(reply(short, SENT.as_bytes()), "scripted model");
        for (words, messages) in
            [(position_words as fn(u32) -> Box<[u8]>, POSITION_MESSAGES), (long_words, LONG_MESSAGES)]
        {
            let script = script_for(&words(1));
            assert!(reply(script, b"").ends_with("End of reply 1."));
            for number in 2..=messages {
                assert!(reply(script, &words(number)).ends_with(&format!("End of reply {number}.")));
            }
        }
    }
}
