//! Hearing a question at its current holding (jig/docs/design/domain/tasks/holdings.md, 4 and 9).
use super::*;

const CLAIMED_AT: Wall = Wall::from_nanos(5_000_000_000);
const FENCED_AT: Wall = Wall::from_nanos(6_000_000_000);
const AGAIN_AT: Wall = Wall::from_nanos(7_000_000_000);
const SECOND_ATTEMPT: u64 = 2;

fn held(world: &World, holder: u64) -> Option<&HoldingState> {
    if holder == REQUESTER {
        world.record(REQUESTER).question_lines[0].holding.as_ref()
    } else {
        world.record(ASKER).questions[0].offer.as_ref().expect("passed up").holding.as_ref()
    }
}

#[test]
fn a_fence_records_the_attempt_and_fence_wall_at_the_current_holder() {
    for holder in [REQUESTER, COVERING_TASK] {
        let mut world = asked();
        if holder == COVERING_TASK {
            world.make(PERSON_PARTY, vec![task(COVERING_TASK, &[])]);
            pass_up(&mut world);
        }
        world.env.wall = CLAIMED_AT;
        world.claim(holder, SECOND_ATTEMPT);
        assert_eq!(held(&world, holder).and_then(|state| state.heard), None, "no fence yet");
        world.env.wall = FENCED_AT;
        read_run_inbox(&mut world, holder, SECOND_ATTEMPT);
        let receipt = Some(Heard { attempt: 2, at: FENCED_AT });
        let state = held(&world, holder).expect("taken holding");
        assert_eq!(state.heard, receipt);
        assert_eq!(state.mark, Some(FENCED_AT));
        world.env.wall = AGAIN_AT;
        world.restart();
        let state = held(&world, holder).expect("kept holding");
        assert_eq!(state.heard, receipt);
        assert_eq!(state.mark, Some(FENCED_AT));
    }
}

#[test]
fn a_fence_does_not_credit_an_unoffered_or_refused_question() {
    const OTHER: u64 = QUESTION + 1;
    for refused in [false, true] {
        let mut world = asked();
        world.claim(REQUESTER, ATTEMPT);
        assert_eq!(message(&mut world, Party::Task(ASKER), REQUESTER, OTHER, MessageKind::Words), Reply::Done);
        assert_eq!(
            response(&mut world, |reply_to| Event::Turn {
                reply_to,
                task: REQUESTER,
                attempt: ATTEMPT,
                turn: 1,
                read: Some(OTHER),
                offered: Some(OTHER),
                refused: if refused { Box::new([QUESTION]) } else { Box::new([]) },
                outstanding: if refused { Box::new([QUESTION, OTHER]) } else { Box::new([OTHER]) },
                holding_offers: Box::new([]),
                cumulative: 0,
            }),
            Reply::Turn(Accepted::New)
        );
        assert_eq!(held(&world, REQUESTER).and_then(|state| state.heard), None, "refused: {refused}");
    }
}

#[test]
fn restore_dates_an_undated_seen_fact_once() {
    for holder in [REQUESTER, COVERING_TASK] {
        let mut world = if holder == REQUESTER {
            let mut world = asked();
            world.claim(REQUESTER, ATTEMPT);
            world
        } else {
            passed()
        };
        read_run_inbox(&mut world, holder, ATTEMPT);
        let owner = if holder == REQUESTER { REQUESTER } else { ASKER };
        let Some(Stored::Live(row)) = world.records.get_mut(&Key::Live(owner)) else { panic!("live owner") };
        let slot = if holder == REQUESTER {
            &mut row.question_lines[0].holding
        } else {
            &mut row.questions[0].offer.as_mut().expect("passed up").holding
        };
        *slot = Some(HoldingState { heard: Some(Heard::UNDATED), ..HoldingState::EMPTY });
        world.env.wall = FENCED_AT;
        world.restart();
        let kept = held(&world, holder).expect("restored holding").clone();
        assert_eq!(kept.heard, Some(Heard { attempt: 0, at: FENCED_AT }));
        assert_eq!(kept.mark, Some(FENCED_AT));
        world.env.wall = AGAIN_AT;
        world.restart();
        assert_eq!(held(&world, holder), Some(&kept));
    }
}
