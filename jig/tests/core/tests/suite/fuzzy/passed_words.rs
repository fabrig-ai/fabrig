use crate::parties::words::{done, seen};
use crate::passed_messages::{AGENT, GATHERING, configured, party_make, run_op_from, sent, world};
use jig_core_world::{
    fixtures::{CONNECTOR, inbox_objects, second_party},
    reads::Parties,
    world::World,
};
use jig_domain_contract::ops;
use jig_domain_core::{documents::InboxObject, reads::Group};
use jig_domain_link::{Hosting, Phase};
use jig_domain_people::Role;
use jig_domain_tasks::{Executor, MessageKind, ProcedureTakes};
use skein_lib::{Rng, Token};
use skein_world::{sweep::cases, this_test};

struct Chain {
    sign_in: u64,
    gathering: u64,
    addressed: u64,
    sender: u64,
    reads_words: bool,
    unread: Vec<u64>,
}

fn chain(world: &mut World, sign_in: u64, procedures: &[ProcedureTakes], key: u8) -> Chain {
    world.sign_in = Some(sign_in);
    let depth = u32::try_from(procedures.len()).expect("small chain");
    let gathering = party_make(world, None, GATHERING, depth + 1, key);
    let mut addressed = gathering;
    for (index, procedure) in procedures.iter().enumerate() {
        let index = u8::try_from(index).expect("small chain");
        addressed = party_make(
            world,
            Some(addressed),
            Executor::Procedure { connector: procedure.connector, code: procedure.code },
            depth - u32::from(index),
            key + 1 + index,
        );
    }
    let sender = party_make(world, Some(addressed), AGENT, 0, key + 3);
    let reads_words = procedures.iter().any(|procedure| procedure.words);
    Chain { sign_in, gathering, addressed, sender, reads_words, unread: Vec::new() }
}

const NEITHER: ProcedureTakes = ProcedureTakes { connector: CONNECTOR, code: 3, words: false, questions: false };
const BOTH: ProcedureTakes = ProcedureTakes { connector: CONNECTOR, code: 4, words: true, questions: true };
const SLOTS: u32 = 3; // The fixture's chat and the two senders.
const STEPS: u8 = 16;
const ROOM: u32 = STEPS as u32; // Even if every operation sends to the same inbox.

#[test]
fn random_calls_seens_and_restarts_leave_exactly_each_persons_unread_words() {
    cases(this_test!("random_calls_seens_and_restarts_leave_exactly_each_persons_unread_words"), 425..431, |seed| {
        let mut random = Rng::new(seed);
        let (config, mut limits) = configured(seed, &[NEITHER, BOTH], ROOM, None);
        limits.engine.fleet.slots = SLOTS;
        limits.engine.fleet.engine_slots = SLOTS;
        limits.engine.fleet.attempts = 8;
        limits.engine.call_records = ROOM; // Every step could leave a call in the senders' open turns.
        jig_core_world::peers::journal(&mut limits);
        let mut world = world(seed, config, &limits);
        world.reads = Some(Parties::new(world.store.applied));
        let first = world.sign_in.expect("first party signed in");
        let other = second_party(&mut world, b"other requester", Role::Owner);
        // Some seeds give both people words; others stop the longer chain at a task reader.
        let mut longer = [NEITHER, if random.below(2) == 0 { NEITHER } else { BOTH }];
        if random.below(2) == 0 {
            longer.reverse();
        }
        let mut chains = [chain(&mut world, first, &[NEITHER], 90), chain(&mut world, other, &longer, 94)];
        // Every assigned run stays with the worker while the engine restarts.
        let hosting: Box<[_]> = world
            .assignments
            .iter()
            .map(|&(task, attempt)| Hosting {
                run: Token::new(task),
                attempt: Token::new(attempt),
                phase: Phase::Active,
            })
            .collect();
        let mut latest = 0;
        for step in 0..STEPS {
            let index = usize::try_from(random.below(2)).expect("two chains");
            let lane = &mut chains[index];
            match random.below(4) {
                0 | 1 => {
                    run_op_from(
                        &mut world,
                        lane.sender,
                        u32::from(step),
                        ops::Op::Message {
                            task: lane.addressed,
                            kind: MessageKind::Words,
                            words: format!("words at {step}").into_bytes().into_boxed_slice(),
                        },
                    );
                    latest = sent(&world);
                    if !lane.reads_words {
                        lane.unread.push(latest);
                    }
                }
                2 => {
                    let through = random.below(latest + 1);
                    let mark = seen(&mut world, lane.sign_in, 170 + step, lane.gathering, through);
                    done(&world, mark);
                    lane.unread.retain(|&number| number > through);
                }
                _ => {
                    world.restart_with(configured(seed, &[NEITHER, BOTH], ROOM, None).0);
                    crate::run_helpers::hello_with_slots(&mut world, hosting.clone(), SLOTS);
                }
            }
            for lane in &chains {
                let actual = inbox_objects(&mut world, lane.sign_in, Group::Words);
                let expected: Vec<_> = lane.unread.iter().map(|&message| InboxObject::Words { message }).collect();
                assert_eq!(actual, expected, "seed {seed}, step {step}, sign-in {}", lane.sign_in);
            }
        }
        Ok::<(), String>(())
    })
    .expect("each inbox follows its seeded unread model");
}
