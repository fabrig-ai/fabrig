use crate::copy_branch::{COPY, EFFECT_TICKS, HOLDER, OFFER, claim, finish_turn, held_world, offer_admit, ref_name};
use skein_fake_forge_domain::api as raw;
use temper_engine_domain_forge as top;
use temper_engine_forge_world::{REPO, World, translate};

#[test]
fn mixed_deliveries_saves_and_revisions_keep_monotonic_offers_for_their_admitted_revisions() {
    for seed in [1, 2, 3, 4, 31, 49] {
        let offers = mixed_copy_turns(seed);
        assert_eq!(offers, mixed_copy_turns(seed), "seed {seed} replays");
    }
}

const PROJECT: u32 = 5;
// Each file fits the fake's 128-byte file limit.
const LAND: &[u8] =
    b"headline='Land'\nstart='land'\ntakes=['diff']\n[tasks.land]\nexecutor='change'\nproducer='handed'\ninto='base'\n";

fn revise(world: &mut World, ci: bool) -> top::OfferExit {
    let method = format!(
        "offer=['land']\n[defaults]\nquestions='none'\ngates={{base=[]}}\nlanding={{base={{ci={ci},up_to_date=false}}}}\n"
    );
    world.push_file(b"main", b".temper/ways.toml", method.as_bytes());
    let commit = translate::commit(world.branch(b"main"));
    for _ in 0..8 {
        world.run_for(EFFECT_TICKS);
        if let Some(row) = world.domain().temper_revision(PROJECT)
            && row.commit == Some(commit)
        {
            let recipe = format!(
                "into = \"base\"\nquestions = \"none\"\ngates = []\nrules = []\nhanded = true\n\n[landing]\nci = {ci}\nup_to_date = false\napprovals = []\n"
            );
            let prompt = if ci { b"Land this? It lands after CI.".as_slice() } else { b"Land this? It lands at once." };
            return top::OfferExit {
                landing: None,
                goals: Box::default(),
                way: b"land".as_slice().into(),
                revision: row.number,
                recipe: recipe.into_bytes().into_boxed_slice(),
                spend: None,
                prompt: prompt.into(),
                recipe_digest: None,
                offered_ways: Box::default(),
            };
        }
    }
    panic!("home has not read this revision: {:?}", world.domain().temper_revision(PROJECT));
}

fn mixed_copy_turns(seed: u64) -> Vec<(u32, Option<top::CopyOffer>)> {
    use skein_world::streams::{Stream, Streams};
    let mut world = held_world(World::with_comparison_room(seed));
    // Release the scripted root's adoption so the connector watches the home.
    world.event(top::Event::TakeAdoption { repository: REPO, request: skein_lib::Token::new(100) });
    let mut rng = Streams::new(seed).rng(Stream::Workload, "copy turns");
    world.push_file(b"main", b".temper/ways/land.toml", LAND);
    let mut ci = false;
    let mut current = revise(&mut world, ci);
    let mut last_revision = current.revision;
    let mut revisions = vec![current.clone()];
    let mut trace = Vec::new();
    let mut number = 0;
    let mut kept_number = 0;
    let mut last_offer = world.branch(OFFER);
    for attempt in 1_u64..=8 {
        claim(&mut world, attempt);
        let action = rng.below(4);
        let revision_order = rng.below(4);
        if revision_order == 0 {
            ci = !ci;
            current = revise(&mut world, ci);
            revisions.push(current.clone());
        }
        // Each turn makes a distinct commit. A save can precede the offer,
        // follow it, or replace it. In one lane the offered lease never lands.
        world.push_attempt(&ref_name(COPY), (HOLDER, attempt), COPY, b"file", &attempt.to_be_bytes());
        let candidate = world.branch(COPY);
        if revision_order == 1 {
            ci = !ci;
            current = revise(&mut world, ci);
            revisions.push(current.clone());
        }
        if action != 0 {
            let (answer, write) = offer_admit(&mut world, attempt, candidate, current.clone());
            number += 1;
            assert_eq!((answer.number, answer.standing), (number, false));
            if action != 1 {
                assert_eq!(world.external(write, 1), raw::Answer::Pushed(raw::Pushed::Pushed));
                last_offer = candidate;
                last_revision = current.revision;
                kept_number = answer.number;
            }
        }
        if revision_order == 2 {
            ci = !ci;
            current = revise(&mut world, ci);
            revisions.push(current.clone());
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
                unhanded: Box::new([]),
                unhanded_more: 0,
                saved: Box::new([top::CopySaved {
                    tag: top::tag(REPO.forge, REPO.repository),
                    outcome: top::CopyLanding::Landed { commit: tip },
                }]),
                replayed: Box::new([]),
            }),
        });
        finish_turn(&mut world, attempt);
        if revision_order == 3 {
            ci = !ci;
            current = revise(&mut world, ci);
            revisions.push(current.clone());
        }
        let row = world.domain().copy(HOLDER).expect("retained copy");
        assert_eq!(row.next_offer, number + 1, "seed {seed}, attempt {attempt}");
        assert_eq!(row.copy_head, tip);
        assert_eq!(row.offer_head, translate::commit(last_offer));
        if kept_number == 0 {
            assert!(row.offer.is_none());
        } else {
            let offer = row.offer.as_ref().expect("exactly one standing offer");
            assert_eq!(
                (offer.number, offer.commit, offer.state),
                (kept_number, translate::commit(last_offer), top::CopyOfferState::Standing)
            );
            assert_eq!(offer.revision, last_revision, "the admission's revision, not the current one");
            let exit = revisions.iter().find(|exit| exit.revision == offer.revision).expect("known revision");
            assert_eq!(
                (offer.way.as_ref(), &offer.recipe, &offer.prompt),
                (Some(&exit.way), &exit.recipe, &exit.prompt)
            );
        }
        trace.push((row.next_offer, row.offer.clone()));
    }
    unchanged_copy_turns(&mut world, &current, number, &mut trace);
    trace
}

fn unchanged_copy_turns(
    world: &mut World,
    current: &top::OfferExit,
    mut number: u32,
    trace: &mut Vec<(u32, Option<top::CopyOffer>)>,
) {
    let commit = world.branch(COPY);
    // All exits can deliver at one commit. A land with the existing tree may
    // match already; otherwise it brings the ref to the copy head first.
    for (attempt, way, digest) in [
        (9, b"land".as_slice(), None),
        (10, b"hand-it-over".as_slice(), Some([7; 32])),
        (11, b"milestone".as_slice(), Some([8; 32])),
        (12, b"land".as_slice(), None),
    ] {
        claim(world, attempt);
        let exit = top::OfferExit { way: way.into(), recipe_digest: digest, ..current.clone() };
        let previous = world.domain().copy(HOLDER).expect("retained copy").newest_for_way(way).cloned();
        let prior = previous.as_ref().filter(|offer| offer.commit == translate::commit(commit));
        let name = ref_name(OFFER);
        let before = world.domain().nearest_write(&name).map(|row| row.order);
        let (answer, write) = offer_admit(world, attempt, commit, exit);
        assert_eq!(answer.way.as_deref(), Some(way));
        if let Some(prior) = prior {
            assert_eq!((answer.number, answer.standing), (prior.number, true));
            assert_eq!(world.domain().nearest_write(&name).map(|row| row.order), before);
        } else {
            number += 1;
            assert_eq!((answer.number, answer.standing), (number, false));
            if way != b"land" {
                assert_eq!(world.branch(OFFER), commit, "the ref already holds this exit's commit");
            }
            assert_eq!(world.external(write, 1), raw::Answer::Pushed(raw::Pushed::Pushed));
        }
        finish_turn(world, attempt);
        let row = world.domain().copy(HOLDER).expect("retained copy");
        let offer = row.newest_for_way(way).expect("the offer settled");
        assert_eq!((offer.number, offer.commit), (answer.number, translate::commit(commit)));
        assert_eq!(row.next_offer, number + 1);
        for entry in &row.offers {
            assert_ne!(Some(entry.offer.number), row.offer.as_ref().map(|offer| offer.number));
            assert_eq!(row.offers.iter().filter(|other| other.offer.number == entry.offer.number).count(), 1);
        }
        trace.push((row.next_offer, Some(offer.clone())));
    }
}
