//! What the world's goal closer tests held about the words the closer passes up, as rows.
use super::*;

const CLOSER: u64 = 5;
const GOAL: u64 = 1;
const LANDING: u64 = 2;
const STRANGER: u64 = 4;
const ASKED: u64 = 10;
const BOUND: u32 = 60;
const LAND: Running = Running { step: Step::Land, change: LANDING };
const NOTICE: &[u8] =
    b"Task 9 ended; your answer to its question 4 goes no further: Two reds remain: known reds, or change the golden test's policy?";

fn relayed(from: u64, form: Form, words: &[u8], bound: u32) -> List<Message> {
    let mut state = Relay::new();
    take(&mut state, &[LAND], CLOSER, GOAL, LANDING, ASKED, &Form::Question, b"Which rule?");
    take(&mut state, &[LAND], CLOSER, GOAL, from, ASKED + 1, &form, words);
    let room = Room { left: 4, batch: 4 };
    // The question passes up first; what the closer says beside it follows in the same step.
    let next = relay(&state, crate::Subject::Goal(GOAL), false, room, bound, Wall::EPOCH, false);
    let mut beside = List::uncapped();
    for message in next.messages {
        if message.form != Form::Question {
            beside.push(message).expect("uncapped list");
        }
    }
    beside
}

#[test]
fn words_a_change_sends_up_name_it_and_are_cut_at_the_message_bound() {
    let prefixed = bytes::concat(&[b"Change 2: ", NOTICE]);
    let bound = usize::try_from(BOUND).unwrap();
    let cut = bytes::concat(&[&prefixed[..bound - "…".len()], "…".as_bytes()]);
    // The sender, the words, the room, what reaches the goal.
    for (from, words, room, expected) in [
        (LANDING, b"The asker ended.".as_slice(), 512, b"Change 2: The asker ended.".as_slice()),
        (LANDING, NOTICE, 512, &prefixed[..]),
        (LANDING, NOTICE, BOUND, &cut[..]),
    ] {
        let messages = relayed(from, Form::Words, words, room);
        let [message] = messages.as_slice() else { panic!("one message: {messages:?}") };
        assert_eq!((message.target, &message.form, message.words.as_ref()), (GOAL, &Form::Words, expected));
        assert!(message.words.len() <= usize::try_from(room).unwrap());
    }
    // A stranger's words reach no one but the stranger.
    let messages = relayed(STRANGER, Form::Words, b"Hello", 512);
    let [reply] = messages.as_slice() else { panic!("one reply: {messages:?}") };
    assert_eq!((reply.target, &reply.form), (STRANGER, &Form::Words));
}
