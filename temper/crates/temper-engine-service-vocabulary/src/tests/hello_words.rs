//! A refused worker hello in words (protocol/cluster.md, 3).
use crate::hello_words::text;
use jig_domain_core::fleet::{AgentShortfall as A, Figures, HelloRefusal as H, HelloRefused};

fn agent(why: A, figures: Option<Figures>) -> HelloRefused {
    HelloRefused { why: H::Agent { why }, figures }
}

fn cases() -> Box<[(Option<HelloRefused>, &'static [u8])]> {
    let figures = Some(Figures { offered: 32, required: 64 });
    let mut rows = skein_lib::List::with_capacity(27);
    for row in [
        (None, b"not admitted".as_slice()),
        (Some(agent(A::Model { charter: 3, model: 2 }, None)), b"charter 3, model 2: not in the agent's configuration under the same name"),
        (Some(agent(A::Window { charter: 3, model: 2 }, figures)), b"charter 3, model 2: needs a context window of 64 tokens; the agent offers 32 tokens"),
        (Some(agent(A::Output { charter: 3, model: 2 }, figures)), b"charter 3, model 2: needs 64 output tokens; the agent offers 32 tokens"),
        (Some(agent(A::Turns { charter: 3 }, figures)), b"charter 3: needs 64 turns; the agent's profile.policy.max_turns allows 32"),
        (Some(agent(A::Time { charter: 3 }, figures)), b"charter 3: needs 64 ms of run time; the agent's profile.policy.max_time allows 32 ms"),
        (Some(agent(A::Waiting { charter: 3 }, figures)), b"charter 3: needs 64 ms of waiting; the agent's profile.policy.max_waiting allows 32 ms"),
        (Some(agent(A::Checks { charter: 3 }, figures)), b"charter 3: needs checks within 64 ms; the agent's profile.policy.check_timeout is 32 ms; raise charter 3's reserve_time (temper help settings) or lower the timeout"),
        (Some(agent(A::Spend, figures)), b"needs a spend allowance of 64; the agent's profile.policy.max_spend allows 32"),
        (Some(agent(A::Message, figures)), b"needs 64-byte messages (tasks.message_bytes); the agent offers 32 (tool_payload less 2)"),
        (Some(agent(A::Inbox, figures)), b"needs an inbox of 64 (tasks.run_inbox); the agent's profile.policy.inbox allows 32"),
        (Some(agent(A::Unacknowledged, figures)), b"needs an unacknowledged-turn allowance of 64 (hub.turns); the agent's profile.policy.unacknowledged allows 32"),
        (Some(HelloRefused { why: H::JobKinds, figures: None }), b"its job kinds are not ascending and distinct"),
        (Some(HelloRefused { why: H::ReservedChannel, figures: None }), b"channel zero is the engine's own host"),
        (Some(HelloRefused { why: H::Workers { limit: 7 }, figures: None }), b"no room: fleet.workers is 7"),
        (Some(HelloRefused { why: H::Position { worker: 4 }, figures: None }), b"worker position 4 is not configured or is held by a live channel"),
        (Some(HelloRefused { why: H::StopBound { grace: skein_lib::Duration::from_millis(99) }, figures: None }), b"its stop bound is not shorter than the engine's grace of 99 ms"),
    ] {
        rows.push(row).expect("one row per refusal with figures");
    }
    for (why, words) in [
        (A::Window { charter: 3, model: 2 }, b"charter 3, model 2: not admitted".as_slice()),
        (A::Output { charter: 3, model: 2 }, b"charter 3, model 2: not admitted"),
        (A::Turns { charter: 3 }, b"charter 3: not admitted"),
        (A::Time { charter: 3 }, b"charter 3: not admitted"),
        (A::Waiting { charter: 3 }, b"charter 3: not admitted"),
        (A::Checks { charter: 3 }, b"charter 3: not admitted"),
        (A::Spend, b"not admitted"),
        (A::Message, b"not admitted"),
        (A::Inbox, b"not admitted"),
        (A::Unacknowledged, b"not admitted"),
    ] {
        rows.push((Some(agent(why, None)), words)).expect("one row per shortfall without figures");
    }
    rows.into_boxed()
}

#[test]
fn a_check_reserve_refusal_names_the_setting() {
    let hello = Some(agent(A::Checks { charter: 2 }, Some(Figures { required: 60_000, offered: 90_000 })));
    let words = b"charter 2: needs checks within 60000 ms; the agent's profile.policy.check_timeout is 90000 ms; raise charter 2's reserve_time (temper help settings) or lower the timeout";
    assert_eq!(text(hello).as_ref(), words);
    assert!(words.len() <= 256);
}

#[test]
fn each_refusal_says_its_words() {
    for (hello, expected) in cases() {
        assert_eq!(text(hello).as_ref(), expected, "{hello:?}");
    }
}

#[test]
fn no_refusal_passes_the_channels_bound() {
    for (mut hello, _) in cases() {
        if let Some(hello) = &mut hello {
            if let Some(figures) = &mut hello.figures {
                *figures = Figures { offered: u64::MAX, required: u64::MAX };
            }
            match &mut hello.why {
                H::Agent { why } => match why {
                    A::Model { charter, model } | A::Window { charter, model } | A::Output { charter, model } => {
                        *charter = u32::MAX;
                        *model = u32::MAX;
                    }
                    A::Turns { charter } | A::Time { charter } | A::Waiting { charter } | A::Checks { charter } => {
                        *charter = u32::MAX;
                    }
                    A::Spend | A::Message | A::Inbox | A::Unacknowledged => {}
                },
                H::Workers { limit } => *limit = u32::MAX,
                H::Position { worker } => *worker = u32::MAX,
                H::StopBound { grace } => *grace = skein_lib::Duration::from_nanos(u64::MAX),
                H::JobKinds | H::ReservedChannel => {}
            }
        }
        let words = text(hello);
        assert!(words.len() <= 256, "{hello:?}: {} bytes", words.len());
    }
}
