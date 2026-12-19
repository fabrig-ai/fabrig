//! A hold names the nearest write of temper's on the branch: its action, commit, sender and where it stands.
use crate::hold_account::last_write;
use crate::writes::Operation;
use crate::{Sender, WriteState, Written};

const FROM: skein_forge::api::Commit = [0x12; 32];
const TO: skein_forge::api::Commit = [0x34; 32];

fn written(operation: Operation, sender: Sender, state: WriteState) -> Written {
    Written { delivery: None, copy: None, order: 1, operation, sender, state }
}

#[test]
fn a_write_is_named_by_its_action_commit_sender_and_state() {
    let attempt = Sender::Attempt { task: 412, attempt: 2 };
    let entry = Sender::Entry { task: 7, entry: 9 };
    for (operation, sender, state, words) in [
        (
            Operation::Push { before: Some(FROM), after: TO },
            attempt,
            WriteState::Confirmed,
            "push of 343434343434 by task 412 attempt 2, confirmed",
        ),
        (
            Operation::Create { after: TO },
            attempt,
            WriteState::Admitted,
            "create branch of 343434343434 by task 412 attempt 2, admitted",
        ),
        (Operation::Delete { before: None }, entry, WriteState::Sent, "delete branch by task 7 entry 9, sent"),
        (
            Operation::Open { pull: Some(5), base: b"main".as_slice().into(), head: TO },
            entry,
            WriteState::Confirmed,
            "open pull of 343434343434 by task 7 entry 9, confirmed",
        ),
        (
            Operation::Merge { pull: 5, head: TO },
            entry,
            WriteState::Refused,
            "merge of 343434343434 by task 7 entry 9, refused",
        ),
        (
            Operation::Close { pull: 5 },
            Sender::Previous,
            WriteState::Uncertain,
            "close pull by the previous build, uncertain",
        ),
        (
            Operation::Update { pull: 5, before: FROM, base: TO, after: None },
            entry,
            WriteState::Sent,
            "update by task 7 entry 9, sent",
        ),
    ] {
        let mut text = skein_lib::List::with_capacity(256);
        last_write(&mut text, &written(operation.clone(), sender, state));
        assert_eq!(text.as_slice(), format!("; temper's last write on it: {words}").as_bytes(), "{operation:?}");
    }
}
