//! The replay samples time, not browser animation state.
use super::{Beat, Clock, DOTS, Fork, Hold, Landing, Mode, Replay, Show};

fn hold(hold: Hold) -> Beat {
    Beat { hold, gathering: false, fork: Fork::None, landing: Landing::None }
}

fn travellers(run: &Replay, segment: usize) -> Vec<(usize, f64, f64)> {
    run.lanes
        .iter()
        .enumerate()
        .flat_map(|(lane, spans)| {
            spans.iter().filter_map(move |span| {
                matches!(span.show, Show::Travel { segment: i, .. } if i == segment)
                    .then_some((lane, span.start, span.end))
            })
        })
        .collect()
}

fn last_arrival(travel: &[(usize, f64, f64)]) -> f64 {
    travel.iter().map(|(_, _, end)| *end).fold(0.0, f64::max)
}

#[test]
fn rail_replay_solo_holds_travels_eases_and_restarts_after_the_final_bar() {
    let run = Replay::new(&[hold(Hold::Judgement), hold(Hold::Code), hold(Hold::Bar), hold(Hold::End)], &[340.0; 3])
        .expect("a path");
    assert!(run.frame(1499.0).lit[0]);
    assert!(run.frame(1499.0).dots[0].is_none());
    let quarter_time = run.frame(1750.0).dots[0].expect("travelling at one quarter of the time");
    assert!((quarter_time.progress.fraction - 0.15625).abs() < 0.00001);
    assert_eq!(quarter_time.progress.segment, 0);
    assert!(run.frame(2501.0).lit[1]);
    assert!(run.frame(3399.0).dots[0].is_none());
    let moving = run.frame(4401.0).dots[0].expect("past the intermediate bar without a hold");
    assert_eq!(moving.progress.segment, 2);
    let ending = run.frame(7199.0);
    assert!(ending.lit[3]);
    assert!(ending.dots.iter().all(Option::is_none));
    assert!(ending.trail.is_some_and(|p| p.segment == 2 && p.fraction >= 1.0));
    let next = run.frame(7200.0);
    assert!(next.lit[0]);
    assert!(next.trail.is_none());
}

#[test]
fn rail_replay_three_builds_wait_at_the_first_merge_into_goal() {
    let beats = [
        Beat { fork: Fork::Builds, ..hold(Hold::Judgement) },
        hold(Hold::Code),
        Beat { landing: Landing::Builds { in_band: false }, ..hold(Hold::Code) },
        Beat { landing: Landing::Builds { in_band: false }, ..hold(Hold::Code) },
        hold(Hold::End),
    ];
    let run = Replay::new(&beats, &[340.0; 4]).expect("a goal");
    let builds = travellers(&run, 0);
    assert_eq!(builds.len(), 3);
    assert!(run.frame(1600.0).dots[0].is_some_and(|dot| dot.offset < 0.0));
    assert!(builds[0].2 < builds[1].2, "builds run at different paces");
    let coming = travellers(&run, 1);
    assert_eq!(coming.len(), 3, "a code stop is not a join");
    let latest = last_arrival(&coming);
    assert!(run.frame(latest - 1.0).lit[2], "faster builds wait at the merge");
    let after = travellers(&run, 2);
    assert_eq!(after.len(), 1);
    assert!(after[0].1 >= latest, "the first build cannot leave before the last arrives");
    assert!(after[0].1 > latest + 405.0, "the last build also gets its held stop");
    assert_eq!(travellers(&run, 3).len(), 1);
}

#[test]
fn rail_replay_three_goals_have_separate_build_joins_then_one_milestone_join() {
    let beats = [
        hold(Hold::Judgement),
        Beat { gathering: true, ..hold(Hold::Judgement) },
        Beat { fork: Fork::GatheredBuilds, ..hold(Hold::Judgement) },
        Beat { landing: Landing::Builds { in_band: true }, ..hold(Hold::Code) },
        Beat { landing: Landing::Goals, ..hold(Hold::Code) },
        hold(Hold::End),
    ];
    let run = Replay::new(&beats, &[1000.0; 5]).expect("a gathering");
    assert_eq!(travellers(&run, 0).len(), 1);
    assert_eq!(travellers(&run, 1).len(), 3);
    let builds = travellers(&run, 2);
    assert_eq!(builds.len(), DOTS);
    let goals = travellers(&run, 3);
    assert_eq!(goals.len(), 3);
    assert!((goals[0].1 - goals[1].1).abs() > 0.001, "each goal waits for its own pair");
    for (goal, pair) in goals.iter().zip(builds.as_chunks::<2>().0) {
        assert!(goal.1 > last_arrival(pair));
    }
    let after = travellers(&run, 4);
    assert_eq!(after.len(), 1);
    assert!(after[0].1 > last_arrival(&goals));
}

#[test]
fn rail_replay_no_matching_landing_keeps_all_unjoined_dots_to_the_final_bar() {
    for (mode, prefix) in [
        (Mode::Builds, vec![Beat { fork: Fork::Builds, ..hold(Hold::Judgement) }]),
        (
            Mode::GatheredBuilds,
            vec![
                Beat { gathering: true, ..hold(Hold::Judgement) },
                Beat { fork: Fork::GatheredBuilds, ..hold(Hold::Judgement) },
            ],
        ),
    ] {
        let mut beats = prefix;
        beats.extend([
            hold(Hold::Code),
            // The milestone cannot join unjoined builds. An ordinary goal
            // landing after the band also cannot stand in for their merge.
            Beat { landing: Landing::Goals, ..hold(Hold::Code) },
            Beat {
                landing: if matches!(mode, Mode::GatheredBuilds) {
                    Landing::Builds { in_band: false }
                } else {
                    Landing::None
                },
                ..hold(Hold::Code)
            },
            hold(Hold::End),
        ]);
        let run = Replay::new(&beats, &vec![340.0; beats.len() - 1]).expect("a path without its join");
        let last = travellers(&run, beats.len() - 2);
        assert_eq!(last.len(), mode.lanes().len());
        assert!(run.frame(last_arrival(&last) + 1799.0).lit[beats.len() - 1]);
        assert!(run.frame(run.duration).lit[0], "a single dot restarts");
    }
}

#[test]
fn rail_replay_clock_leaves_time_out_of_view_out_of_the_run() {
    let mut clock = Clock::default();
    assert!(clock.tick(100.0).abs() < f64::EPSILON);
    assert!((clock.tick(200.0) - 100.0).abs() < f64::EPSILON);
    clock.pause();
    assert!((clock.tick(1500.0) - 100.0).abs() < f64::EPSILON);
    assert!((clock.tick(1550.0) - 150.0).abs() < f64::EPSILON);
}
