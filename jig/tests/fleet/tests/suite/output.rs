use jig_domain_fleet::{Answer, Event, Request};
use jig_domain_link::{Part, PartKind};
use jig_fleet_world::{
    fixtures,
    turns::output::{ATTEMPT, CHANNEL, OTHER_CHANNEL, RUN, World, begin},
};
use skein_lib::Token;

const FIRST: u32 = 1;
const RESTORED: u32 = 7;
const UNKNOWN: Token = Token::new(99);

#[test]
fn live_jobs_and_runs_hand_output_to_the_parent() {
    for place in [World::adopt_job, |world: &mut World| world.adopt(0)] {
        let mut world = World::new();
        place(&mut world);
        let expected = begin(FIRST);
        let handed = world.send(CHANNEL, ATTEMPT, expected.clone());
        let [Request::Outputted { run: RUN, attempt: ATTEMPT, output }] = handed.as_slice() else {
            panic!("a live attempt hands output to the parent: {handed:?}");
        };
        assert_eq!(output, &expected);
    }
}

#[test]
fn only_the_hosting_channel_can_hand_output_up() {
    let mut world = World::new();
    world.adopt(0);
    world.other_channel();
    let requests = world.send(OTHER_CHANNEL, ATTEMPT, begin(FIRST));
    let [] = requests.as_slice() else { panic!("a foreign channel hands up nothing: {requests:?}") };
}

#[test]
fn a_part_filling_the_shared_room_makes_output_busy() {
    let mut world = World::new();
    world.adopt(0);
    world.step(Event::Part {
        channel: CHANNEL,
        run: RUN,
        attempt: ATTEMPT,
        part: Part {
            number: FIRST,
            turn: 1,
            thread: 0,
            call: 1,
            kind: PartKind::Answer,
            body: b"text".as_slice().into(),
        },
    });
    let busy = world.send(CHANNEL, ATTEMPT, begin(FIRST));
    assert!(
        matches!(
            busy.as_slice(),
            [Request::OutputBusy { channel: CHANNEL, run: RUN, attempt: ATTEMPT, output: FIRST }]
        ),
        "{busy:?}"
    );
}

#[test]
fn output_of_dead_or_unknown_attempts_is_acknowledged_not_handed() {
    let cases = [
        (None, UNKNOWN),
        (Some(Event::Cancel { run: RUN, attempt: ATTEMPT }), ATTEMPT),
        (
            Some(Event::Answer {
                channel: CHANNEL,
                run: RUN,
                attempt: ATTEMPT,
                answer: Answer::Ended,
                terminal: fixtures::terminal(Answer::Ended, ATTEMPT),
            }),
            ATTEMPT,
        ),
    ];
    for (before, attempt) in cases {
        let mut world = World::new();
        world.adopt(0);
        if let Some(before) = before {
            world.step(before);
        }
        assert_kept(&world.send(CHANNEL, attempt, begin(FIRST)), attempt, FIRST);
    }
}

#[test]
fn adopted_output_below_the_frontier_is_already_kept() {
    let mut world = World::new();
    world.adopt(RESTORED);
    assert_kept(&world.send(CHANNEL, ATTEMPT, begin(RESTORED)), ATTEMPT, RESTORED);
}

fn assert_kept(requests: &[Request], expected_attempt: Token, number: u32) {
    let [Request::AcknowledgeOutput { channel: CHANNEL, run: RUN, attempt, output }] = requests else {
        panic!("settlement without hand-off: {requests:?}");
    };
    assert_eq!((*attempt, *output), (expected_attempt, number));
}
