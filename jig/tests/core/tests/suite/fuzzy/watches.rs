use jig_core_world::watches::{latest, open, world};
use jig_domain_core::{
    self as core,
    documents::{Document, Watched},
};
use jig_test_domain as root;
use skein_lib::{Rng, Token};
use skein_world::{sweep::cases, this_test};
use std::convert::Infallible;

#[test]
fn seeded_parties_take_frame_chat_tree_and_inbox_deliveries_at_their_own_pace() {
    cases(
        this_test!("seeded_parties_take_frame_chat_tree_and_inbox_deliveries_at_their_own_pace"),
        711..=734,
        |seed| {
            let mut rng = Rng::new(seed);
            let mut world = world(seed, true);
            let assignment = world.assigned.as_ref().expect("assignment");
            let (task, attempt) = (assignment.task, assignment.attempt);
            open(&mut world, 5, Watched::Run { task });
            open(&mut world, 6, Watched::Query { query: jig_test_profile::fixtures::own_tasks() });
            world.store_delay = u32::try_from(rng.below(6)).expect("small delay");
            let mut burst = Vec::new();
            for turn in 1..=3 {
                burst.push(jig_core_world::peers::piece(
                    Token::new(7),
                    task,
                    attempt,
                    jig_domain_link::Piece {
                        retry: 0,
                        kind: jig_domain_link::LiveKind::Text,
                        turn,
                        offset: 0,
                        bytes: b"provisional".as_slice().into(),
                    },
                ));
                burst.push(root::Event::Engine(core::engine::In::Party(core::engine::party::In::StreamDelivered {
                    watcher: Token::new(5),
                })));
                burst.push(root::Event::Turn {
                    opens_window: false,
                    refused: Box::new([]),
                    channel: Token::new(7),
                    task,
                    attempt,
                    turn,
                    cumulative: u64::from(turn),
                    read: None,
                    transcript: b"committed turn".as_slice().into(),
                });
            }
            world.send_all(burst);
            world.park_for_message(3);
            let Document::Run(run) = latest(&world, 5) else { panic!("run page") };
            assert!(run.attempt.is_none());
            assert!(run.writing.is_none());
            world.watches.as_ref().expect("watches").finish();
            Ok::<(), Infallible>(())
        },
    )
    .unwrap_or_else(|case| panic!("{case}"));
}
