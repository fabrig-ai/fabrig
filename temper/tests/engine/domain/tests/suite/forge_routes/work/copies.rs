//! Stock `chat start --way pair` at the engine's party and worker boundaries.
use super::*;
use temper_protocol_worker_wire::v1 as wire;

const CHANNEL: Token = Token::new(7);
const REPO_PATH: &[u8] = b"org/repo";

fn host_stock(world: &mut World) {
    let model = stock::box_model();
    let mut bounds = jig_test_profile::fixtures::bounds();
    bounds.turns = 800;
    bounds.time = skein_lib::Duration::from_secs(28_800);
    bounds.endpoints = Box::new([jig_domain_link::EndpointBound {
        endpoint: model.endpoint,
        window: model.window,
        output: model.output,
    }]);
    world.send(protocol::hello_with(CHANNEL, 0, 2, bounds, Box::new([])));
}

fn copy(world: &World, task: u64) -> &forge_top::CopyRecord {
    let Some(Record::Forge { row }) = world.store.rows.get(&engine::Key::Forge(forge_top::Key::Copy(task))) else {
        panic!("copy {task} not kept")
    };
    let forge_top::Stored::Copy(copy) = row.as_ref() else { panic!("copy row") };
    copy
}

fn first_turn(world: &mut World, task: u64) -> engine::Assignment {
    for _ in 0..BOUND {
        if let Some(run) = world.assigned.iter().find(|run| run.task == task) {
            return run.clone();
        }
        world.tick();
    }
    let forge_rows: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|row| match row {
            Record::Forge { row }
                if matches!(row.as_ref(), forge_top::Stored::Copy(_) | forge_top::Stored::Hold(_)) =>
            {
                Some(row)
            }
            _ => None,
        })
        .collect();
    panic!(
        "pair did not start: {:?}, writes={:?}, copy and holds={forge_rows:?}",
        live_task(world, task).phase,
        world.writes
    )
}

fn say(world: &mut World, task: u64, key: u8) -> engine::Assignment {
    let run = assigned_chat(world, key, people::Ask::Say { project: PROJECT, task, words: b"Go on".as_slice().into() });
    assert_eq!(run.task, task);
    run
}

fn reply(world: &mut World, run: &engine::Assignment, parts: engine::Parts) {
    let read = run.messages.last().map(|word| word.number);
    world.send(protocol::turn(CHANNEL, run.task, run.attempt, 1, 0, read, b"Here is the work"));
    world.until(Until::Ready);
    let mut event = world.protocol.answer(CHANNEL, run.task, run.attempt, 0, tasks::End::Parked, parts);
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        panic!("worker answer")
    };
    answer.turns = 1;
    answer.read = read.map(Token::new);
    world.send(event);
    world.until(Until::Ready);
    assert!(matches!(live_task(world, run.task).phase, tasks::Phase::Active(tasks::Active::Idle)));
}

fn saved(world: &mut World, run: &engine::Assignment, branch: &[u8], text: &[u8]) -> u64 {
    let commit = world.run_push_edit(run, branch, b"pair.txt", text, 1);
    let tag = run.workspace.repositories[0].tag;
    let commit_id = translate::commit(commit);
    let saved = wire::Saved {
        repositories: skein_lib::List::from_boxed(Box::new([wire::SavedRepository {
            tag,
            from_saved: false,
            landing: wire::Landing::Landed(wire::Commit { commit: commit_id }),
        }])),
    };
    let left = wire::Left {
        landed: skein_lib::List::from_boxed(Box::new([wire::Landed { tag, commit: commit_id, checked: false }])),
        replayed: skein_lib::List::uncapped(),
    };
    reply(world, run, temper_engine_service_vocabulary::translate::parts(Some(left), Some(saved), None));
    assert_eq!(copy(world, run.task).copy_head, commit_id);
    assert!(matches!(copy(world, run.task).saved, Some(forge_top::CopySave {
        outcome: forge_top::CopyLanding::Landed { commit }, ..
    }) if commit == commit_id));
    commit
}

fn deliver_saved(world: &mut World, run: &engine::Assignment, commit: u64) -> wire::Landing {
    let item = &run.workspace.repositories[0];
    let checkout = item.copy.as_ref().expect("copy checkout");
    let head = translate::commit(commit);
    // The worker's checked path stops before making an admission ask for the
    // commit already offered (temper/docs/design/domain/worker/checkouts-push.md, 3).
    if checkout.offer_head == head {
        reply(world, run, engine::Parts::none());
        return wire::Landing::Unchanged;
    }
    if checkout.copy_head != head {
        world.run_push(run, item.push.as_deref().expect("copy destination"), commit, 1);
    }
    let branch = checkout.offer.as_ref();
    let expected = world.fake.branch(REPO_PATH, branch).expect("existing offer ref");
    let facts = wire::OfferFacts {
        title: b"Pair's edit".as_slice().into(),
        body: b"Checked changes".as_slice().into(),
        finish: wire::FinishHook::Same,
    };
    assert_eq!(
        world.ask_admission(
            (CHANNEL, run.task, run.attempt),
            wire::Admit {
                tag: item.tag,
                branch: branch.into(),
                expected: Some(translate::commit(expected)),
                commit: head,
                offer: Some(facts),
                rewind: false,
            }
        ),
        Some(wire::Answer::Admitted)
    );
    assert_eq!(
        world.external_at(
            REPO_PATH,
            1,
            raw::Op::Git(raw::Git::Push { branch: branch.into(), commit, expected: Some(expected) })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    let left = wire::Left {
        landed: skein_lib::List::from_boxed(Box::new([wire::Landed { tag: item.tag, commit: head, checked: true }])),
        replayed: skein_lib::List::uncapped(),
    };
    reply(world, run, temper_engine_service_vocabulary::translate::parts(Some(left), None, None));
    wire::Landing::Landed(wire::Commit { commit: head })
}

#[test]
fn stock_pair_saves_then_offers_saved_commits_and_leaves_repeats_unchanged() {
    let mut world = world();
    host_stock(&mut world);
    assert_eq!(ways(&mut world).state, WorkWaysState::Stock);
    let mut request = call(Command::Chat, Some(b"pair"));
    request.values.budget = None; // The stock model needs a full run reserve, not the work fixture's 100 units.
    let (task, _, _) = started(start(&mut world, 181, request), b"pair");
    let run = first_turn(&mut world, task);
    let [item] = run.workspace.repositories.as_ref() else { panic!("one home") };
    let base = world.fake.branch(REPO_PATH, b"main").expect("home base");
    let base_id = translate::commit(base);
    let copy_branch = format!("temper/{task}/p{task}").into_bytes();
    let offer_branch = format!("temper/{task}/o{task}").into_bytes();
    assert_eq!(world.fake.branch(REPO_PATH, &copy_branch), Some(base));
    assert_eq!(world.fake.branch(REPO_PATH, &offer_branch), Some(base));
    assert_eq!(item.start, engine::ForgeStart::Commit(base_id));
    assert_eq!(item.pin, Some(base_id));
    assert_eq!(item.push.as_deref(), Some(copy_branch.as_slice()));
    assert_eq!(item.save, item.push);
    assert!(run.run.policy.resume);
    let first = saved(&mut world, &run, &copy_branch, b"first edit");

    let run = say(&mut world, task, 182);
    assert_eq!(run.workspace.repositories[0].start, engine::ForgeStart::Commit(translate::commit(first)));
    assert_eq!(
        deliver_saved(&mut world, &run, first),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(first) })
    );
    assert_eq!(copy(&world, task).offer.as_ref().expect("standing offer").number, 1);
    assert_eq!(world.fake.branch(REPO_PATH, &offer_branch), Some(first));

    let run = say(&mut world, task, 183);
    let second = saved(&mut world, &run, &copy_branch, b"second edit");
    assert_eq!(world.fake.branch(REPO_PATH, &offer_branch), Some(first));
    assert_eq!(copy(&world, task).saves_after, 1);

    let run = say(&mut world, task, 184);
    assert_eq!(
        deliver_saved(&mut world, &run, second),
        wire::Landing::Landed(wire::Commit { commit: translate::commit(second) })
    );
    let offered = copy(&world, task).offer.clone().expect("standing offer");
    assert_eq!(
        (offered.number, offered.commit, offered.state),
        (2, translate::commit(second), forge_top::CopyOfferState::Standing)
    );
    assert_eq!(world.fake.branch(REPO_PATH, &copy_branch), Some(second));
    assert_eq!(world.fake.branch(REPO_PATH, &offer_branch), Some(second));
    assert_eq!(copy(&world, task).saves_after, 0);

    let run = say(&mut world, task, 185);
    assert_eq!(deliver_saved(&mut world, &run, second), wire::Landing::Unchanged);
    assert_eq!(copy(&world, task).offer.as_ref(), Some(&offered));
    assert_eq!(copy(&world, task).next_offer, 3);
    world.close();
}

#[test]
fn ordinary_chat_keeps_its_original_workspace() {
    let mut world = World::configured(true, true);
    world.adopt();
    world.send(protocol::hello(CHANNEL, Box::new([])));
    let ask = adoption_chat(&world);
    let run = assigned_chat(&mut world, 190, ask);
    let [item] = run.workspace.repositories.as_ref() else { panic!("one home") };
    assert_eq!(item.start, engine::ForgeStart::Base(b"main".as_slice().into()));
    assert_eq!(item.push.as_deref(), Some(format!("temper/{}/r{}", run.task, run.task).as_bytes()));
    assert_eq!(item.save.as_deref(), Some(format!("temper/{}/s{}", run.task, run.task).as_bytes()));
    assert!(item.copy.is_none() && item.pin.is_none());
    park_chat(&mut world, &run);
    world.close();
}
