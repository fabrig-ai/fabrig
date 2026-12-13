use crate::parts::{
    doing,
    doing_tests::{BUILD, FIRST_WORD, FLOOR, NEXT_GATE, NEXT_WORD, change_with_words},
};
use forge::change_way::WAY_GATE_FIRST;
use skein_lib::{Rng, Wall};
use temper_client_protocol_wire::v1::ChangeStep;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change::{self as change, State};

#[test]
fn a_way_word_never_replaces_a_temper_step() {
    const SEEDS: u64 = 8;
    let (limits, config) = (
        temper_engine_step_kit::start::limits().forge,
        forge::Config { push: None, namespace: b"root".as_slice().into(), writers: Box::new([]) },
    );
    let forge = forge::Domain::new(&limits, 7, config, &[], &[], false).unwrap();
    let initial = change_with_words(State::Ended, None);
    let (_, mut hot) = initial.clone().split();
    for seed in 0..SEEDS {
        let mut rng = Rng::new(seed);
        let head = [u8::try_from(rng.below(256)).unwrap(); 32];
        let base = [u8::try_from(rng.below(256)).unwrap(); 32];
        let requested = rng.below(2) != 0;
        let ready_since = Wall::from_nanos(rng.below(100));
        let states = [
            State::Taking { requested },
            State::Producing { requested },
            State::Opening { requested },
            State::Recreating { head },
            State::Reopening { requested, retarget: !requested },
            State::Checking { head },
            State::Gating { head, asked: Box::new([FLOOR]) },
            State::Ready { head, ready_since },
            State::Preparing { from: head, main: base, ready_since },
            State::CancellingGates { head },
            State::Queued { head, ready_since },
            State::First { head, ready_since },
            State::Updating { from: head, base, ready_since },
            State::WaitingProducer { base },
            State::Resolving { requested, base },
            State::Repairing { requested, why: change::Repair::Ci },
            State::WaitingCopy { head, holder: 9, why: change::Repair::Ci },
            State::Landing { head },
            State::Landed { merge: head, since: ready_since },
            State::NoChange { words: Box::new([]) },
            State::Ended,
            State::Red { merge: head, since: ready_since },
            State::Cleared { merge: head },
            State::Uncleared { merge: head },
            State::Judging {
                head,
                ready_since,
                asked: Box::new([]),
                target: change::Judgement {
                    landing: 1,
                    round: 1,
                    pull: 4,
                    branch: b"test".as_slice().into(),
                    base: b"main".as_slice().into(),
                    prefix: head,
                    rule_paths: None,
                },
            },
        ];
        for state in states {
            for held in [false, true] {
                hot.change.state = if held {
                    State::Held {
                        was: Box::new(state.clone()),
                        hold: change::Hold::new(change::Cause::Repairs, ready_since),
                    }
                } else {
                    state.clone()
                };
                for (number, gate_word) in [
                    (None, None),
                    (Some(WAY_GATE_FIRST), Some(FIRST_WORD)),
                    (Some(FLOOR), Some(FIRST_WORD)),
                    (Some(NEXT_GATE), Some(NEXT_WORD)),
                ] {
                    hot.delegate = None;
                    if let Some(number) = number {
                        hot.delegate = Some((41, change::Delegate::Gate { number, head }));
                    }
                    let step = forge::parts::display_step(&hot.change.state);
                    let expected = match &step {
                        Some(ChangeStep::Building) => Some(BUILD),
                        Some(ChangeStep::Reviewing) => gate_word,
                        Some(ChangeStep::Repairing | ChangeStep::Resolving) | None => None,
                    };
                    assert_eq!(
                        doing::display(&forge, &initial, Some(&hot)),
                        (step, expected),
                        "seed {seed}, {state:?}, held {held}, gate {number:?}"
                    );
                }
            }
        }
    }
}
