//! A follow that names a way of its target project starts its changes in that way as the target has it now: the
//! target's newest charter and model, not those it had when the follow was offered.
//! A port of `follow_changes/following_ways.rs`'s `a_project_follow_way_gives_its_producer_the_held_charter_and_model`.
//!
//! The port drops the way's recipe revision and the producer's model name: the kit's scripted agents take neither.
//! It keeps what the target's person sees: the producer of the follow's change was told the newest charter's
//! words, not the first's, and the change lands in the target's main.
use temper_engine_kit::{Duration, FollowStart, Who, deploy_following};

const PORT: &[u8] = b"headline = 'Port'
start = 'port'
[tasks.port]
executor = 'change'
producer = 'write'
[tasks.write]
executor = { agent = 'port', model = 'scripted' }
contract = 'change'
";

fn charter(words: &str) -> Vec<u8> {
    [b"+++\nsettings = 'implementer'\n+++\n".as_slice(), words.as_bytes()].concat()
}

#[test]
fn a_follow_starts_at_the_targets_newest_way() {
    let mut d = deploy_following();
    let files = |words: &str| {
        [
            (".temper/ways.toml", b"offer = ['port']\n".to_vec()),
            (".temper/ways/port.toml", PORT.to_vec()),
            (".temper/charters/port.md", charter(words)),
        ]
    };
    for words in ["Port the way the target used to.", "Port using this project's conventions."] {
        let files = files(words);
        let files: Vec<(&str, &[u8])> = files.iter().map(|(path, bytes)| (*path, bytes.as_slice())).collect();
        d.add_target_way(&files);
    }
    let owner = d.owner();
    d.offer_follow(owner, FollowStart::Code, Some("port"));
    d.script_as("port", "implementer");
    d.push(b"main", "src/handoff.c", "int x;\n");
    d.run_until_quiet();
    d.pass(Duration::from_secs(600));
    let told: Vec<String> =
        d.instructed(Who::Charter("port")).iter().map(|words| String::from_utf8_lossy(words).into_owned()).collect();
    assert!(told.iter().any(|words| words.contains("Port using this project's conventions.")), "{told:?}");
    assert!(told.iter().all(|words| !words.contains("used to")), "the producer never heard the first charter");
    assert_eq!(d.pulls_in(temper_engine_kit::TARGET).iter().filter(|pull| pull.merged.is_some()).count(), 1);
    d.close();
}
