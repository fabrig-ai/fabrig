//! Deliveries and accepts for independent exits (temper/docs/design/domain/copies/offers.md, 2 and 3.1).
use super::*;
use forge_top::{CopyOfferState as State, LandRefusal};

const LAND: &[u8] = b"land";
const HAND: &[u8] = b"hand-it-over";
const MILE: &[u8] = b"milestone";
const EXITS: [&[u8]; 3] = [LAND, HAND, MILE];
const PROMPTS: [&[u8]; 3] = [
    b"Land this? It lands after CI, once up to date.",
    b"Hand this over? It lands after CI, once up to date, after its review.",
    b"Start this milestone? Each goal lands after CI, once up to date.",
];

fn paths(run: &engine::Assignment) -> (Box<[u8]>, Box<[u8]>) {
    let item = &run.workspace.repositories[0];
    (item.push.clone().expect("copy branch"), item.copy.as_ref().expect("offer ref").offer.clone())
}

fn deliver_exit(world: &mut World, run: &engine::Assignment, way: &[u8], edit: &[u8]) -> u64 {
    let (branch, offer_ref) = paths(run);
    let commit = world.run_push_edit(run, &branch, b"chat.txt", edit, 1);
    assert_eq!(
        deliver_as(world, run, commit, offer_facts(wire::FinishHook::Same, Some(way), Some(HOOK))),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(commit) })
    );
    assert_eq!(world.fake.branch(REPO_PATH, &offer_ref), Some(commit));
    commit
}

#[test]
fn three_exits_keep_independent_offers_and_land_the_pinned_commit() {
    use super::super::super::work_documents::{edit, save};
    let (mut world, task) = start_watched_chat();
    let first = first_turn(&mut world, task);
    let (branch, offer_ref) = paths(&first);
    let land = deliver_exit(&mut world, &first, LAND, b"First patch");
    let second = say(&mut world, task, 191);
    let docs =
        save(&mut world, &second, None, b"draft.md", b"Checked draft\n", edit(b"draft.md", wire::DocumentEdit::Added));
    let hand = deliver_exit(&mut world, &second, HAND, b"First handover");
    let third = say(&mut world, task, 192);
    let milestone = deliver_exit(&mut world, &third, MILE, b"First milestone");
    for (index, commit) in [land, hand, milestone].into_iter().enumerate() {
        let row = copy(&world, task);
        let offer = row.newest_for_way(Some(EXITS[index])).expect("each exit still stands");
        assert_eq!(
            (offer.state, offer.commit, offer.prompt.as_ref()),
            (State::Standing, translate::commit(commit), PROMPTS[index])
        );
        assert_eq!(offer.recipe_digest.is_some(), index != 0);
    }
    let hand_before = copy(&world, task).offer(2).expect("first handover").clone();
    assert_eq!(hand_before.documents, Some(translate::commit(docs)));
    let fourth = say(&mut world, task, 193);
    let land = deliver_exit(&mut world, &fourth, LAND, b"Second patch");
    let save_turn = say(&mut world, task, 194);
    saved(&mut world, &save_turn, &branch, b"Unfinished edit");
    let fifth = say(&mut world, task, 195);
    let milestone = deliver_exit(&mut world, &fifth, MILE, b"Second milestone");
    let sixth = say(&mut world, task, 196);
    let hand = deliver_exit(&mut world, &sixth, HAND, b"Second handover");
    assert_eq!(world.fake.branch(REPO_PATH, &offer_ref), Some(hand));

    watch_copy(&mut world, task);
    let view = watched_copy(&mut world);
    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: COPY_WATCH }));
    let offers: Vec<_> = view.offer.iter().chain(view.offers.iter()).collect();
    assert_eq!(offers.len(), 3);
    for (number, way, commit, saves, prompt) in
        [(4, LAND, land, 1, PROMPTS[0]), (6, HAND, hand, 0, PROMPTS[1]), (5, MILE, milestone, 0, PROMPTS[2])]
    {
        let offer = offers.iter().find(|offer| offer.number == number).expect("offer on the wire");
        assert_eq!(
            (offer.way.as_deref(), offer.commit, offer.documents, offer.saves_after),
            (Some(way), translate::commit(commit), Some(translate::commit(docs)), saves)
        );
        assert_eq!((offer.title.as_ref(), offer.prompt.as_deref()), (DELIVERY_TITLE, Some(prompt)));
        assert!(world.fake.is_ancestor(commit, hand));
    }
    assert_eq!(copy(&world, task).offer(6).expect("second handover").recipe_digest, hand_before.recipe_digest);
    let row = copy(&world, task).clone();
    for (key, number, reason) in [
        (197, 1, LandRefusal::Superseded { newest: 4 }),
        (198, 2, LandRefusal::Superseded { newest: 6 }),
        (199, 3, LandRefusal::Superseded { newest: 5 }),
        (200, 5, LandRefusal::DelegateNotAccepted),
    ] {
        let request = accept_request(task, number);
        assert_eq!(
            application(&mut world, key, u64::from(key), Application::AcceptOffer(request)),
            ApplicationAnswer::Adopt(ApplicationOutcome::LandRefused { task, offer: number, reason })
        );
        let after = copy(&world, task);
        assert_eq!(after.next_offer, row.next_offer);
        assert_eq!(after.offer, row.offer);
        assert_eq!(after.offers, row.offers);
        assert_eq!(after.older_offers, row.older_offers);
        assert_eq!(after.change, None, "a refusal opened no change");
    }
    let request = accept_request(task, 4);
    let answer = application(&mut world, 201, 201, Application::AcceptOffer(request));
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = answer else {
        panic!("land beside the delegate offers: {answer:?}");
    };
    assert_eq!(copy(&world, task).change.expect("linked change").commit, Some(translate::commit(land)));
    let change_branch = format!("temper/{change}/c{change}");
    for _ in 0..BOUND {
        if world.fake.branch(REPO_PATH, change_branch.as_bytes()).is_some() {
            break;
        }
        world.tick();
    }
    assert_eq!(world.fake.branch(REPO_PATH, change_branch.as_bytes()), Some(land));
    assert_eq!(world.fake.branch(REPO_PATH, &offer_ref), Some(hand));
    assert_eq!(copy(&world, task).offer(5).expect("second milestone").state, State::Standing);
    assert_eq!(copy(&world, task).offer(6).expect("second handover").state, State::Standing);
    cancel_task(&mut world, change);
    world.close();
}

pub(crate) fn seeded_multiple_exits(seed: u64) -> [bool; 6] {
    let mut covered = [false; 6];
    let mut rng = skein_lib::Rng::new(seed);
    let (mut world, task) = start_watched_chat();
    let run = first_turn(&mut world, task);
    let (branch, _) = paths(&run);
    reply(&mut world, &run, engine::Parts::none());
    let mut delivered = Vec::new();
    for key in 161..177 {
        let pick = usize::try_from(rng.below(6)).expect("one of six actions");
        let row = copy(&world, task);
        if pick == 5 {
            if let Some(forge_top::CopyDue::Replay { from, onto }) = row.due {
                replay(&mut world, task, key, &branch, from, onto);
                covered[pick] = true;
            }
        } else if row.due.is_none() {
            match pick {
                0..=2 => {
                    let run = say(&mut world, task, key);
                    let text = format!("seed {seed}, delivery {key}");
                    let commit = deliver_exit(&mut world, &run, EXITS[pick], text.as_bytes());
                    delivered.push((copy(&world, task).next_offer - 1, EXITS[pick], commit));
                    covered[pick] = true;
                }
                3 => {
                    let run = say(&mut world, task, key);
                    saved(&mut world, &run, &branch, format!("seed {seed}, save {key}").as_bytes());
                    covered[pick] = true;
                }
                4 => {
                    if let Some(offer) = row.offer.as_ref().filter(|offer| offer.state == State::Standing) {
                        let request = accept_request(task, offer.number);
                        let commit = raw_commit(offer.commit);
                        let answer = application(&mut world, key, u64::from(key), Application::AcceptOffer(request));
                        let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = answer else {
                            panic!("accept of offer {request:?}: {answer:?}");
                        };
                        assert_eq!(
                            application(&mut world, key, u64::from(key) + 100, Application::AcceptOffer(request)),
                            answer
                        );
                        wait_landed(&mut world, CHANNEL, task, change, commit);
                        covered[pick] = true;
                    }
                }
                _ => unreachable!("six actions"),
            }
        }
        let row = copy(&world, task);
        let mut ways = std::collections::BTreeSet::new();
        for offer in row.offer.iter().chain(row.offers.iter().map(|entry| &entry.offer)) {
            if offer.state == State::Standing {
                let way = offer.way.as_deref().expect("a named exit");
                assert!(ways.insert(way), "one standing offer per way");
                let head = world.fake.branch(REPO_PATH, &branch).expect("the chat's copy");
                assert!(world.fake.is_ancestor(raw_commit(offer.commit), head));
                let expected =
                    delivered.iter().rev().find(|(_, exit, _)| *exit == way).expect("delivery for this exit");
                assert_eq!((offer.number, raw_commit(offer.commit)), (expected.0, expected.2));
            }
        }
        if let Some(change) = row.change {
            let (_, way, commit) =
                delivered.iter().find(|(number, _, _)| *number == change.offer).expect("the accepted delivery");
            assert_eq!((*way, change.commit), (LAND, Some(translate::commit(*commit))));
        }
    }
    world.close();
    covered
}

fn raw_commit(commit: skein_forge::api::Commit) -> u64 {
    skein_fake_forge_domain::commit_count(&commit).expect("fake commit")
}

fn replay(
    world: &mut World,
    task: u64,
    key: u8,
    branch: &[u8],
    from: skein_forge::api::Commit,
    onto: skein_forge::api::Commit,
) {
    let run = say(world, task, key);
    let item = &run.workspace.repositories[0];
    assert_eq!(item.start, engine::ForgeStart::Replay { branch: branch.into(), from, onto });
    assert_eq!(
        world.ask_admission(
            (CHANNEL, task, run.attempt),
            wire::Admit {
                documents: None,
                documents_parent: None,
                tag: item.tag,
                branch: branch.into(),
                expected: Some(copy(world, task).copy_head),
                commit: onto,
                offer: None,
                rewind: true,
            }
        ),
        Some(wire::Answer::Admitted)
    );
    fake::reset_branch(&mut world.fake, &world.fake_env, REPO_PATH, branch, raw_commit(onto), 1)
        .expect("the copy replay sets its new head");
    let left = wire::Left {
        landed: skein_lib::List::from_boxed(Box::new([wire::Landed { tag: item.tag, commit: onto, checked: false }])),
        replayed: skein_lib::List::uncapped(),
    };
    reply(world, &run, temper_engine_service_vocabulary::translate::parts(Some(left), None, None));
    for _ in 0..BOUND {
        if copy(world, task).due.is_none() {
            break;
        }
        world.tick();
    }
    assert_eq!((copy(world, task).base, copy(world, task).due), (onto, None));
}
