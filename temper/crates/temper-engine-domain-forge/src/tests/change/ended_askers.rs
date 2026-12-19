//! A question left open by an asker that has ended no longer holds back its change's stall.
use super::waits::started;
use super::*;
use fixtures::CHANGE;
use skein_forge::api::{Answer, Op, Read};
use skein_lib::Duration;
use temper_engine_domain_forge_change::{self as change, Delegate, State, Status};

const ASKER: u64 = CHANGE + 1;

fn asked() -> change::Questions {
    change::Questions {
        open: Box::new([change::Open {
            asker: ASKER,
            number: 1,
            line: b"Which branch?".as_slice().into(),
            words: b"Which branch?".as_slice().into(),
            person: None,
            stands: change::Stands::Asked,
        }]),
        ..change::Questions::default()
    }
}

/// The decision a producing change's step reaches once its gather is read, when the delegate, an asker with a
/// stored question, is `live` or ended.
fn waiting_with_a_stored_question(live: bool, since: Wall) -> Option<Wall> {
    let mut d = started();
    let mut row = fixtures::opening_row();
    row.change.state = State::Producing { requested: true };
    row.change.since = since;
    row.effect = change::EffectResult::None;
    row.pending = None;
    row.delegate = Some((ASKER, Delegate::Produce));
    row.title = Box::new([]);
    row.questions = asked();
    outputs(&mut d, Event::Change { row });
    let mut step = fixtures::change_step();
    let Event::StepChange { heard, .. } = &mut step else { panic!("a change step") };
    heard.delegate_live = live;
    let mut out = outputs(&mut d, step);
    for _ in 0..12_u32 {
        for request in &out {
            if let Request::ChangeDecision { decision: change::Decision::Wait { until }, .. } = request {
                return *until;
            }
        }
        let (call, op) = fixtures::next_call(&mut d);
        let result = match op {
            Op::Read(Read::Branch { .. }) => Ok(Answer::Commit(fixtures::HEAD)),
            Op::Read(_) | Op::Write(_) => Err(skein_forge::api::Error::Missing),
        };
        out = fixtures::answer(&mut d, call, result);
    }
    panic!("the step reached no wait")
}

fn ends(ended_at: Wall) -> Event {
    Event::DelegateResult {
        task: CHANGE,
        child: ASKER,
        ended_at: Some(ended_at),
        status: Status::Passed,
        review_verdict: false,
        no_change: false,
        flake: false,
        no_test: false,
        failed: false,
        lost: false,
        cancelled: false,
        words: Box::new([]),
    }
}

#[test]
fn a_stored_question_of_an_ended_asker_no_longer_exempts_the_stall() {
    let since = Wall::from_nanos(env().wall.as_nanos().saturating_sub(5_000_000_000_u64));
    assert_eq!(waiting_with_a_stored_question(true, since), None, "a live asker's question waits without a bound");
    let bound = Wall::from_nanos(since.as_nanos().saturating_add(LIMITS.change_policy.stall.as_nanos()));
    assert_eq!(
        waiting_with_a_stored_question(false, since),
        Some(bound),
        "an ended asker's question leaves the change stalling from where it stood"
    );
}

#[test]
fn a_change_stalls_from_the_end_of_the_asker_it_waited_on() {
    let ended_at = Wall::from_nanos(env().wall.as_nanos().saturating_sub(Duration::from_secs(5).as_nanos()));
    let mut d = started();
    let mut row = fixtures::opening_row();
    row.change.state = State::Producing { requested: true };
    row.effect = change::EffectResult::None;
    row.pending = None;
    row.delegate = Some((ASKER, Delegate::Produce));
    row.questions = asked();
    outputs(&mut d, Event::Change { row });
    outputs(&mut d, ends(ended_at));
    assert_eq!(d.change(CHANGE).expect("change").change.since, ended_at);
}
