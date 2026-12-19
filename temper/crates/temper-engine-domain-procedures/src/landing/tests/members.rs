use super::{forge, preparation::turn_landing, restore};
use crate::landing::{Work, start_landing_step};
use jig_domain_core_vocabulary::tasks;
use skein_lib::Queue;

const HELD_MEMBER: u64 = 7;
const PARTY: u64 = 5;

fn heard_with(phase: tasks::Phase, placed_person: Option<u64>) -> forge::LandingHeard {
    let (mut forge, env, row, jig) = turn_landing();
    let context = jig.run_context(row.landing.task).expect("landing context");
    assert_eq!(row.landing.members[0].change, HELD_MEMBER);
    restore(&mut forge, &env, forge::Stored::Landing(row));
    let mut member = context.clone();
    member.task = HELD_MEMBER;
    member.phase = phase;
    member.placed_person = placed_person;
    forge.keep_procedure_context(member);
    start_landing_step(&forge, &mut Queue::<Work>::uncapped(), &env, &context).expect("a landing step")
}

fn held(why: tasks::Hold) -> tasks::Phase {
    tasks::Phase::Held { was: tasks::Was::Active(tasks::Active::Idle), why, source: None }
}

#[test]
fn a_held_member_is_heard_with_the_party_that_stopped_it_and_an_ended_one_is_heard_ended() {
    let closing = |ending| tasks::Phase::Closing(tasks::Closing { stage: tasks::Stage::Delegates, ending });
    let ended = tasks::Ending::Failed { reason: b"gave up".as_slice().into() };
    let stopped = [forge::HeldMember { change: HELD_MEMBER, party: Some(PARTY) }];
    let procedure = [forge::HeldMember { change: HELD_MEMBER, party: None }];
    let ended_members: &[u64] = &[HELD_MEMBER];
    let no_end: &[u64] = &[];
    // (the member's phase, the person who placed its hold, the members heard held, the members heard ended)
    let cases = [
        (held(tasks::Hold::Stopped), Some(PARTY), stopped.as_slice(), no_end),
        (held(tasks::Hold::Procedure), None, procedure.as_slice(), &[]),
        (
            closing(tasks::Ending::Cancelled {
                by: tasks::Party::Deployment { project: 1 },
                at: skein_lib::Wall::EPOCH,
                reason: Box::new([]),
                result: None,
            }),
            None,
            &[],
            ended_members,
        ),
        (closing(ended.clone()), Some(PARTY), &[], ended_members),
        (tasks::Phase::Ended(ended), None, &[], ended_members),
        (tasks::Phase::Waiting, None, &[], &[]),
        (tasks::Phase::Active(tasks::Active::Idle), Some(PARTY), &[], &[]),
    ];
    for (phase, person, held_members, ended_members) in cases {
        let heard = heard_with(phase.clone(), person);
        assert_eq!(heard.held.as_ref(), held_members, "{phase:?} placed by {person:?}");
        assert_eq!(heard.ended.as_ref(), ended_members, "{phase:?} placed by {person:?}");
    }
}
