//! S7 is a symptom, not a claim about the deployment's lost child's cause.
//! temper/docs/design/domain/landing-liveness.md, 4; landing-preparing.md, 2.
use super::*;
use crate::forge_routes::landing::{
    produced_turn_change,
    restarts::start_prepare,
    wakes::{answer_stopped_prepare, cancel, stop},
};
use jig_domain_core::test_access;

// One durable cancellation and the landing's next decisions, without waiting
// for the prepare's 600-second deadline, must settle within 200 world ticks.
const SETTLE_TICKS: u32 = 200;
const PREPARE_TICKS: usize = 4 * 600;
const STOP_MEMBER: u8 = 98;
const CANCEL_PREPARE: u8 = 97;

fn waiting_prepare() -> (World, u64, u64, u64) {
    let (mut world, member) = produced_turn_change(None);
    world.manual_prepare_jobs();
    // Fence the prepare claim until the landing and its child are durable.
    world.send(engine::Event::Credential { number: 1, generation: 2, valid: skein_lib::Duration::ZERO });
    let landing = (0..PREPARE_TICKS)
        .find_map(|_| {
            world.tick();
            let row = landing_rows(&world).into_iter().find(|row| {
                row.landing.phase == forge::LandingPhase::Preparing
                    && row.landing.members.iter().all(|member| member.asked == Some(1))
            })?;
            assert_eq!(row.landing.preparation, 1);
            assert!(row.job.is_none(), "job history starts at the first claim");
            let task = task_row(&world, row.landing.task).expect("landing task");
            let [child] = task.delegates.as_ref() else { panic!("one prepare child") };
            let child = task_row(&world, *child).expect("prepare child stored with the mark");
            assert!(child.open_attempt().is_none_or(|attempt| attempt.claimed.is_none()));
            assert!(world.jobs.is_empty(), "no prepare assigned");
            Some(row.landing.task)
        })
        .expect("prepare marks saved");
    world.drain_cut();
    assert!(world.jobs.is_empty(), "the credential still fences assignment");
    assert!(world.store.pending.is_empty(), "marks committed");
    assert!(world.pending.is_empty(), "no outstanding forge submissions at the cut");
    let (child, _) = start_prepare(&mut world, landing);
    for _ in 0..SETTLE_TICKS {
        if world.store.pending.is_empty()
            && world.pending.is_empty()
            && world.events.is_empty()
            && task_row(&world, landing).expect("landing task").phase == tasks::Phase::Active(tasks::Active::Idle)
        {
            return (world, member, landing, child);
        }
        world.tick();
    }
    panic!("landing did not park");
}

#[test]
fn a_landing_without_its_prepare_task_moves() {
    let (mut world, member, landing, child) = waiting_prepare();
    stop(&mut world, STOP_MEMBER, member);
    assert!(matches!(
        test_access::core(world.root.test_engine()).tasks.task(member).expect("member").phase,
        tasks::Phase::Held { .. }
    ));
    assert!(matches!(
        test_access::core(world.root.test_engine()).tasks.task(child).expect("outstanding prepare").phase,
        tasks::Phase::Active(tasks::Active::Running { .. })
    ));
    cancel(&mut world, CANCEL_PREPARE, child);
    answer_stopped_prepare(&mut world, child);
    // Only the member has a person's hold. The landing has not ended at this cut.
    assert!(matches!(
        test_access::core(world.root.test_engine()).tasks.task(landing).expect("live landing at the cut").phase,
        tasks::Phase::Active(_)
    ));
    world.advance_ticks(SETTLE_TICKS);
    assert!(matches!(
        task_row(&world, child).expect("prepare ended").phase,
        tasks::Phase::Ended(tasks::Ending::Cancelled { .. })
    ));
    assert!(matches!(task_row(&world, member).expect("member stays held").phase, tasks::Phase::Held { .. }));
    let row = landing_rows(&world).into_iter().find(|row| row.landing.task == landing).expect("landing row");
    let ended = matches!(task_row(&world, landing).expect("landing task").phase, tasks::Phase::Ended(_));
    let held_with_words = matches!(&task_row(&world, landing).expect("landing task").phase,
        tasks::Phase::Held { source: Some(source), .. }
        if matches!(source.as_ref(), tasks::HoldSource::Account { words, .. } if !words.is_empty()));
    assert!(
        ended || held_with_words,
        "within {SETTLE_TICKS} ticks, a missing prepare and held member must end the landing or hold with words: {:?}",
        row.landing
    );
    world.close();
}
