use crate::copy_branch::{COPY, EFFECT_TICKS, HOLDER, OFFER, claim, finish_turn, held_world, offer_write, ref_name};
use skein_fake_forge_domain::api as raw;
use temper_engine_domain_forge as top;
use temper_engine_forge_world::{REPO, translate};

#[test]
fn mixed_copy_deliveries_and_saves_keep_one_monotonically_numbered_offer() {
    for seed in [1, 2, 3, 4, 31, 49] {
        let offers = mixed_copy_turns(seed);
        assert_eq!(offers, mixed_copy_turns(seed), "seed {seed} replays");
    }
}

fn mixed_copy_turns(seed: u64) -> Vec<(u32, Option<top::CopyOffer>)> {
    use skein_world::streams::{Stream, Streams};
    let mut world = held_world(seed);
    let mut rng = Streams::new(seed).rng(Stream::Workload, "copy turns");
    let mut trace = Vec::new();
    let mut number = 0;
    let mut last_offer = world.branch(OFFER);
    for attempt in 1_u64..=8 {
        claim(&mut world, attempt);
        let action = rng.below(4);
        // Each turn makes a distinct commit. A save can precede the offer,
        // follow it, or replace it. In one lane the offered lease never lands.
        world.push_attempt(&ref_name(COPY), (HOLDER, attempt), COPY, b"file", &attempt.to_be_bytes());
        let candidate = world.branch(COPY);
        if action != 0 {
            let write = offer_write(&mut world, attempt, candidate);
            if action != 1 {
                assert_eq!(world.external(write, 1), raw::Answer::Pushed(raw::Pushed::Pushed));
                last_offer = candidate;
                number += 1;
            }
        }
        if action == 3 {
            world.run_for(rng.below(EFFECT_TICKS) + 1);
            world.push_attempt(&ref_name(COPY), (HOLDER, attempt), COPY, b"later", &attempt.to_be_bytes());
        }
        let tip = translate::commit(world.branch(COPY));
        world.event(top::Event::CopyAnswered {
            task: HOLDER,
            attempt,
            work: Box::new(top::CopyWork {
                saved: Box::new([top::CopySaved {
                    tag: top::tag(REPO.forge, REPO.repository),
                    outcome: top::CopyLanding::Landed { commit: tip },
                }]),
                replayed: Box::new([]),
            }),
        });
        finish_turn(&mut world, attempt);
        let row = world.domain().copy(HOLDER).expect("retained copy");
        assert_eq!(row.next_offer, number + 1, "seed {seed}, attempt {attempt}");
        assert_eq!(row.copy_head, tip);
        assert_eq!(row.offer_head, translate::commit(last_offer));
        if number == 0 {
            assert!(row.offer.is_none());
        } else {
            let offer = row.offer.as_ref().expect("exactly one standing offer");
            assert_eq!(
                (offer.number, offer.commit, offer.state),
                (number, translate::commit(last_offer), top::CopyOfferState::Standing)
            );
        }
        trace.push((row.next_offer, row.offer.clone()));
    }
    trace
}
