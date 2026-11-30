use crate::read_support::world;
use jig_core_world::reads::ask;
use jig_core_world::reads::latest;
use jig_core_world::world::Cut;
use jig_domain_core::{self as core, reads};
use jig_test_domain as root;
use skein_lib::{ReplyTo, Rng, Token};
use skein_world::{sweep::cases, this_test};
use std::convert::Infallible;

const QUERY_READ: u64 = 4;

#[test]
fn seeded_reads_wait_for_prior_commits_and_keep_receipts_across_restart_cuts() {
    cases(this_test!("seeded_reads_wait_for_prior_commits_and_keep_receipts_across_restart_cuts"), 801..=812, |seed| {
        let mut rng = Rng::new(seed);
        let mut world = world(seed);
        let task = world.assigned.as_ref().expect("chat").task;
        world.store_delay = u32::try_from(rng.below(6)).expect("bounded delay");
        let number = world.store.applied + 1;
        world.store.fault(jig_core_world::Fault::Hold { commits: 1 });
        world.cut = Some(Cut::Submitted(number));
        world.send(root::Event::Engine(core::engine::In::Party(core::engine::party::In::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(30_001)),
                    sign_in: world.sign_in.expect("signed in"),
                    key: [1; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task,
                    words: b"before the cut".as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Words,
                },
            )),
            carrying: None,
            models: Box::new([]),
        })));
        ask(&mut world, 1, reads::Read::Task { task });
        assert_eq!(world.reads.as_ref().expect("party").receipts.len(), 0);
        if rng.below(2) == 0 {
            let number = world.store.release_held().expect("the deciding commit completion");
            world.send(root::Event::Committed { number, fill: 0 });
            assert_eq!(world.reads.as_ref().expect("party").receipts.len(), 1);
        }
        let observed = world.reads.as_ref().expect("party").receipts.len();
        world.restart(seed, false);
        assert_eq!(world.reads.as_ref().expect("party").receipts.len(), observed);
        ask(&mut world, 2, reads::Read::Task { task });
        assert!(matches!(latest(&world), reads::Answer::Document(_)));
        ask(&mut world, 3, reads::Read::Activity { task, before: None });
        let reads::Answer::Page(page) = latest(&world) else { panic!("durable owner page") };
        assert!(page.rows.len() <= 2);
        ask(
            &mut world,
            QUERY_READ,
            reads::Read::Tasks { query: jig_test_profile::fixtures::own_tasks(), live: None, ended: None },
        );
        assert_eq!(jig_core_world::fixtures::query_numbers(&world), [task]);
        assert_eq!(world.reads.as_ref().expect("party").receipts.len(), observed + 3);
        Ok::<(), Infallible>(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}
