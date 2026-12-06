use crate::jig::{
    argv::Usage,
    subject::{self, Subject},
};
use jig_client::contract::Phase;

const PHASES: &[(&str, Phase, bool)] = &[
    ("waiting", Phase::Waiting, true),
    ("idle", Phase::Idle, true),
    ("due", Phase::Due, true),
    ("preparing", Phase::Preparing, true),
    ("claimed", Phase::Claimed, true),
    ("running", Phase::Running, true),
    ("backing-off", Phase::BackingOff, true),
    ("active", Phase::Active, true),
    ("closing", Phase::Closing, true),
    ("held", Phase::Held, true),
    ("done", Phase::Done, false),
    ("failed", Phase::Failed, false),
    ("cancelled", Phase::Cancelled, false),
    ("ended", Phase::Ended, false),
];
#[test]
fn each_phase_word_names_one_of_jigs_phases_and_back() {
    for (word, phase, live) in PHASES {
        assert_eq!(subject::phase(word.as_bytes()), Some(*phase), "{word}");
        assert_eq!(subject::phase_word(*phase), word.as_bytes(), "{word}");
        let mut condition = skein_lib::Writer::new(word.len().checked_add(b"phase:".len()).unwrap());
        condition.put(b"phase:").unwrap();
        condition.put(word.as_bytes()).unwrap();
        assert_eq!(subject::condition(&Subject::Task(41), &condition.finish()).is_ok(), *live, "{word}");
    }
    assert_eq!(subject::phase(b"unknown"), None);
}
/// `task show` prints a phase capitalised: that spelling parses as the lower-case word.
#[test]
fn the_printed_spelling_parses_as_the_lower_case_one() {
    for (word, phase, _) in PHASES {
        let mut buffer = [0_u8; 16];
        for (at, byte) in word.bytes().enumerate() {
            buffer[at] = byte;
        }
        let spelling = &mut buffer[..word.len()];
        spelling[..1].make_ascii_uppercase();
        assert_eq!(subject::phase(spelling), Some(*phase), "{word}");
        spelling.make_ascii_uppercase();
        assert_eq!(subject::phase(spelling), Some(*phase), "{word}");
    }
    for word in ["BackingOff", "backingoff", "backing_off", "BACKING-OFF"] {
        assert_eq!(subject::phase(word.as_bytes()), Some(Phase::BackingOff), "{word}");
    }
    for word in ["", "unknown", "runnin", "Backing off", "backing--off"] {
        assert_eq!(subject::phase(word.as_bytes()), None, "{word}");
    }
    assert_eq!(subject::condition(&Subject::Task(41), b"phase:Done"), Err(Usage::TerminalPhase { phase: Phase::Done }),);
}
