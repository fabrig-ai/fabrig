use jig_domain_fleet as fleet;
use jig_domain_link::{Form, Scheme};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;
use temper_engine_domain::{Key, Record, Write};
use temper_engine_domain_world::walking::{Settings, World, run_replayed};
use temper_engine_domain_world::walking_referee::{FINAL_SPEND, REPORT, WalkingReferee};

fn settled() -> World {
    let mut world = World::new(Settings::calm(65));
    world.run();
    world
}

fn ended(world: &World) -> &tasks::TaskRecord {
    world
        .store
        .rows
        .values()
        .find_map(|row| {
            if let Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(record))) = row {
                Some(record.as_ref())
            } else {
                None
            }
        })
        .expect("story ended its one task")
}

#[test]
fn chat_claim_two_charged_turns_and_result_survive_a_lost_commit_completion() {
    let mut world = World::new(Settings::calm(61));
    world.run();
    assert!(world.referee.done());
    assert_eq!(world.restarts, 1);
    assert!(world.pages > 8, "tiny one-row pages restore the real child records");
    assert!(world.store.pending.is_empty());
    world.close();
}

#[test]
fn walking_story_replays_exactly_with_store_and_page_latency() {
    let settings = Settings { commit_delay: 2, page_delay: 1, ..Settings::calm(62) };
    let mut first = run_replayed(settings);
    let mut replay = World::new(settings);
    replay.run();
    replay.close();
    assert_eq!(first.trace, replay.trace);
    assert_eq!(first.store.rows, replay.store.rows);
    first.close();
}

#[test]
fn saturated_observation_queues_change_no_walking_decision() {
    let mut observed = World::new(Settings::calm(63));
    observed.run();
    let mut saturated = World::new(Settings { facts: false, ..Settings::calm(63) });
    saturated.run();
    assert_eq!(observed.trace, saturated.trace);
    assert_eq!(observed.store.rows, saturated.store.rows);
    observed.close();
    saturated.close();
}

#[test]
fn walking_story_also_settles_without_a_restart() {
    let mut world = World::conversation(Settings { restart: false, ..Settings::calm(64) });
    world.run();
    assert_eq!(world.restarts, 0);
    assert!(world.referee.done());
    world.close();
}

#[test]
fn walking_referee_rejects_duplicate_transaction_keys_and_transcripts() {
    let mut world = settled();
    let task = ended(&world);
    let row = world
        .store
        .rows
        .get(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Turn {
            task: task.number,
            attempt: task.attempt,
            turn: 1,
        })))
        .expect("first turn")
        .clone();
    let mut charged = task.clone();
    charged.agent_mut().expect("agent task").turn = 1;
    charged.agent_mut().expect("agent fixture").run_spent = 3;
    charged.numbers.spent = 3;
    let charged = Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(charged))));
    let writes = [Write::Save(charged.clone()), Write::Save(row.clone()), Write::Save(row.clone())];
    assert_eq!(WalkingReferee::default().commit(&writes), Err("same key written twice in one decision"));
    let proof = Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(
        temper_engine_domain::RunProof {
            kept_part: 0,
            worker: None,
            conversation: task.attempt,
            endpoint: None,
            credentials: Box::new([]),
            accounts: Box::new([jig_domain_authority::AccountBinding { provider: 1, account: 1, source: 1 }]),
            placement: Some(skein_lib::Token::new(7)),
            account_failure: None,
            account_terminal: false,
            window: None,
            crossed: false,
            host: fleet::HostKind::Worker,
            task: task.number,
            attempt: task.attempt,
            offered: None,
            outstanding: Box::new([]),
            holding_offers: Box::new([]),
            turn: Some(temper_engine_domain::TurnProof { turn: 1, cumulative: 3, read: None }),
            terminal: None,
        },
    )));
    let writes = [Write::Save(charged), Write::Save(row), Write::Save(proof)];
    let mut referee = WalkingReferee::default();
    referee.commit(&writes).expect("first transcript");
    assert_eq!(referee.commit(&writes), Err("transcript committed twice"));
    world.close();
}

#[test]
fn walking_referee_rejects_split_turn_and_terminal_transactions() {
    let mut world = settled();
    let task = ended(&world);
    let turn = world
        .store
        .rows
        .get(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Turn {
            task: task.number,
            attempt: task.attempt,
            turn: 1,
        })))
        .expect("first transcript")
        .clone();
    assert_eq!(
        WalkingReferee::default().commit(&[Write::Save(turn)]),
        Err("transcript and accepted charge are not one transaction")
    );
    let terminal = world
        .store
        .rows
        .get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task.number))))
        .expect("terminal")
        .clone();
    assert_eq!(
        WalkingReferee::default().commit(&[Write::Save(terminal)]),
        Err("terminal and funding posting are not one transaction")
    );
    world.close();
}

#[test]
fn walking_referee_rejects_web_replies_without_their_atomic_records() {
    let mut world = settled();
    let task = ended(&world);
    let tasks::Party::Person(person) = task.requester else { panic!("person requester") };
    let sign_in = world.store.header().sign_ins;
    let mut rows = world.store.rows.clone();
    rows.remove(&Key::Core(jig_domain_core::Key::People(people::Key::Person(person))));
    assert_eq!(
        WalkingReferee::default().signed_in(&rows, person, sign_in),
        Err("sign-in reply before durable identity")
    );
    let mut referee = WalkingReferee::default();
    referee.signed_in(&world.store.rows, person, sign_in).expect("authenticated person");
    rows = world.store.rows.clone();
    rows.remove(&Key::Core(jig_domain_core::Key::People(people::Key::Answer(people::RequestKey {
        person,
        key: [5; 16],
    }))));
    assert_eq!(referee.started(&rows, task.number), Err("chat reply before keyed answer commit"));
    world.close();
}

#[test]
fn walking_referee_rejects_duplicate_sign_in_and_chat_replies() {
    let mut world = settled();
    let task = ended(&world);
    let tasks::Party::Person(person) = task.requester else { panic!("person requester") };
    assert_eq!(
        world.referee.clone().signed_in(&world.store.rows, person, world.store.header().sign_ins),
        Err("person received sign-in reply twice")
    );
    assert_eq!(
        world.referee.clone().started(&world.store.rows, task.number),
        Err("person received chat-start reply twice")
    );
    world.close();
}

#[test]
fn walking_referee_rejects_wrong_task_or_uncommitted_or_duplicate_assignment() {
    use jig_domain_brief as brief;
    use jig_domain_link::Grant;
    use skein_lib::Duration;
    use temper_engine_domain::Assignment;
    use temper_engine_domain::{BriefBody as Body, BriefKind as Kind, BriefSection as Section};
    let mut world = settled();
    let task = ended(&world);
    let mut assignment = Assignment {
        in_work: false,
        task: task.number,
        attempt: task.attempt,
        conversation: task.attempt,
        live: jig_domain_host::LiveAsk::NONE,
        charter: 1,
        run: Box::new(engine::RunCharter {
            carried_models: engine::CarriedModels::All,
            revision: 1,
            ended_by: jig_domain_tasks::EndedBy::Result,
            conversation: false,
            sources: Box::new([Some(1)]),
            accounts: Box::new([jig_domain_authority::AccountBinding { provider: 1, account: 1, source: 1 }]),
            placement: jig_domain_fleet::PlacementConstraint {
                channel: skein_lib::Token::new(7),
                kind: jig_domain_fleet::HostKind::Worker,
            },
            policy: temper_engine_domain_world::walking::charter().policy,
            contract: task.contract.clone(),
            authority: task.authority.clone(),
            budget: 100,
        }),
        sections: Box::new([Section {
            kind: Kind::Core(brief::Core::Task),
            body: Body::Text(
                format!(
                    "say hello\n[Report: at most 128 bytes]\n[This task: {}, in project {}]\n[Requested by person {}]\n",
                    task.number,
                    task.project,
                    match task.requester {
                        tasks::Party::Person(person) => person,
                        tasks::Party::Task(_) | tasks::Party::Deployment { .. } => panic!("person requester"),
                    }
                )
                .into_bytes()
                .into_boxed_slice(),
            ),
        }]),
        messages: Box::new([]),
        saved: Box::new([]),
        workstream: task.number,
        workspace: engine::ForgeWorkspace::default(),
        transcript: Box::new([]),
        parts: Box::new([]),
        answered: Box::new([]),
        settled: Box::new([]),
        grants: Box::new([Grant {
            form: Form::Credential(Scheme::Bearer),
            account: 1,
            generation: 1,
            valid: Duration::from_secs(3600),
        }]),
    };
    assignment.task = task.number + 1;
    assert_eq!(
        world.referee.clone().assigned(&world.store.rows, &assignment),
        Err("assignment names another person's task")
    );
    assignment.task = task.number;
    assert_eq!(
        world.referee.clone().assigned(&world.store.rows, &assignment),
        Err("assignment without committed claim phase")
    );
    let mut rows = world.store.rows.clone();
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(record)))) =
        rows.get_mut(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task.number))))
    else {
        panic!("task row")
    };
    record.phase = tasks::Phase::Active(tasks::Active::Claimed { attempt: task.attempt });
    assert_eq!(world.referee.clone().assigned(&rows, &assignment), Err("one claim assigned twice across restart"));
    world.close();
}

#[test]
fn walking_referee_rejects_turn_ack_before_transcript_and_charge() {
    let mut world = settled();
    let task = ended(&world);
    let mut rows = world.store.rows.clone();
    rows.remove(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Turn {
        task: task.number,
        attempt: task.attempt,
        turn: 1,
    })));
    assert_eq!(
        world.referee.clone().turn_ack(&rows, task.number, task.attempt, 1),
        Err("turn ACK before durable transcript")
    );
    rows = world.store.rows.clone();
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(record)))) =
        rows.get_mut(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task.number))))
    else {
        panic!("ended task")
    };
    record.numbers.spent = 0;
    assert_eq!(
        world.referee.clone().turn_ack(&rows, task.number, task.attempt, 1),
        Err("turn ACK before atomic charge")
    );
    world.close();
}

#[test]
fn walking_referee_rejects_answer_ack_before_final_charge() {
    let mut world = settled();
    let task = ended(&world);
    let mut rows = world.store.rows.clone();
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(record)))) =
        rows.get_mut(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task.number))))
    else {
        panic!("ended task")
    };
    record.numbers.spent = FINAL_SPEND - 1;
    assert_eq!(
        world.referee.clone().answer_ack(&rows, task.number, task.attempt),
        Err("answer ACK before exact terminal charge")
    );
    world.close();
}

#[test]
fn walking_referee_rejects_a_lost_or_duplicate_funding_posting_and_result() {
    let mut world = settled();
    let task = ended(&world);
    let tasks::Party::Person(person) = task.requester else { panic!("person requester") };
    for wrong in [0, FINAL_SPEND * 2] {
        let mut rows = world.store.rows.clone();
        let pool = tasks::Funder::Pool { project: 1, person, period: 1 };
        let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ledger(record)))) =
            rows.get_mut(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ledger(pool))))
        else {
            panic!("person pool")
        };
        record.numbers.spent_below = wrong;
        assert_eq!(
            world.referee.clone().result(&rows, person, task.number, REPORT),
            Err("final charge was lost, duplicated or posted to another source")
        );
    }
    assert_eq!(
        world.referee.clone().result(&world.store.rows, person, task.number, REPORT),
        Err("person received result twice")
    );
    world.close();
}

#[test]
fn walking_referee_rejects_missing_or_split_current_claim_turn_and_terminal_proofs() {
    let mut world = settled();
    let task = ended(&world);
    let mut live = task.clone();
    live.phase = tasks::Phase::Active(tasks::Active::Claimed { attempt: task.attempt });
    live.agent_mut().expect("agent task").turn = 0;
    live.agent_mut().expect("agent fixture").run_spent = 0;
    let initial = Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(
        temper_engine_domain::RunProof {
            kept_part: 0,
            worker: None,
            conversation: task.attempt,
            endpoint: None,
            credentials: Box::new([]),
            accounts: Box::new([jig_domain_authority::AccountBinding { provider: 1, account: 1, source: 1 }]),
            placement: Some(skein_lib::Token::new(7)),
            account_failure: None,
            account_terminal: false,
            window: None,
            crossed: false,
            host: fleet::HostKind::Worker,
            task: task.number,
            attempt: task.attempt,
            offered: None,
            outstanding: Box::new([]),
            holding_offers: Box::new([]),
            turn: None,
            terminal: None,
        },
    )));
    let claim = Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(live.clone())))));
    assert_eq!(
        WalkingReferee::default().commit(std::slice::from_ref(&claim)),
        Err("claim and reserved root proof are not one transaction")
    );
    WalkingReferee::default().commit(&[claim, Write::Save(initial)]).expect("claim proof shares transaction");
    live.phase = tasks::Phase::Active(tasks::Active::Running { attempt: task.attempt });
    live.agent_mut().expect("agent task").turn = 1;
    live.agent_mut().expect("agent fixture").run_spent = 3;
    live.numbers.spent = 3;
    let turn = world
        .store
        .rows
        .get(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Turn {
            task: task.number,
            attempt: task.attempt,
            turn: 1,
        })))
        .expect("turn")
        .clone();
    let charged = Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(live)))));
    assert_eq!(
        WalkingReferee::default().commit(&[charged, Write::Save(turn)]),
        Err("turn and root proof are not one transaction")
    );
    let ended = world
        .store
        .rows
        .get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task.number))))
        .expect("ended")
        .clone();
    let posted = world
        .store
        .rows
        .get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ledger(task.funder))))
        .expect("pool")
        .clone();
    let terminal = world
        .store
        .rows
        .get(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Terminal {
            task: task.number,
            attempt: task.attempt,
        })))
        .expect("typed terminal")
        .clone();
    assert_eq!(
        WalkingReferee::default().commit(&[
            Write::Save(ended.clone()),
            Write::Save(posted.clone()),
            Write::Save(terminal.clone())
        ]),
        Err("ended task and root terminal proof retirement are not one transaction")
    );
    assert_eq!(
        WalkingReferee::default().commit(&[
            Write::Save(ended.clone()),
            Write::Save(posted.clone()),
            Write::Erase(Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(task.number))))
        ]),
        Err("ended task and root terminal proof retirement are not one transaction")
    );
    WalkingReferee::default()
        .commit(&[
            Write::Save(ended),
            Write::Save(posted),
            Write::Save(terminal),
            Write::Erase(Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(task.number)))),
        ])
        .expect("terminal evidence and retirement share final transaction");
    world.close();
}

#[test]
fn final_transaction_survives_a_lost_completion_and_its_retained_answer_recovers() {
    let mut recovered = World::new(Settings::terminal(81));
    recovered.run();
    assert!(recovered.referee.done_after_cut() && recovered.referee.terminal_replay_done());
    assert_eq!(recovered.restarts, 1);
    assert!(recovered.pages > 8, "real child rows restore through one-row pages");
    assert!(recovered.store.pending.is_empty());
    let mut uninterrupted = World::new(Settings { restart: false, ..Settings::calm(81) });
    uninterrupted.run();
    let mut recovered_rows = recovered.store.rows.clone();
    let mut uninterrupted_rows = uninterrupted.store.rows.clone();
    recovered_rows.remove(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)));
    uninterrupted_rows.remove(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)));
    assert_eq!(recovered_rows, uninterrupted_rows, "same task, transcript, terminal and financial history");
    // Reading the result after the cut is the core's, and marks nothing read;
    // the restart adds only its own wires mark.
    assert_eq!(recovered.store.applied, uninterrupted.store.applied + 1, "recovery adds only its start mark");
    recovered.close();
    uninterrupted.close();
}

#[test]
fn terminal_restart_replays_complete_state_with_delayed_store_and_page_terminals() {
    let settings = Settings { commit_delay: 2, page_delay: 2, ..Settings::terminal(82) };
    let mut first = run_replayed(settings);
    let mut replay = World::new(settings);
    replay.run();
    replay.close();
    assert!(first.referee.terminal_replay_done());
    assert_eq!(first.trace, replay.trace);
    assert_eq!(first.store.rows, replay.store.rows);
    first.close();
}

#[test]
fn terminal_restart_is_unchanged_when_observation_queues_saturate() {
    let mut observed = World::new(Settings::terminal(83));
    observed.run();
    let mut saturated = World::new(Settings { facts: false, ..Settings::terminal(83) });
    saturated.run();
    assert_eq!(observed.trace, saturated.trace);
    assert_eq!(observed.store.rows, saturated.store.rows);
    assert!(saturated.referee.done_after_cut() && saturated.referee.terminal_replay_done());
    observed.close();
    saturated.close();
}

fn terminal_cut() -> World {
    let mut world = World::new(Settings::terminal(84));
    for _ in 0..600 {
        if world.restarts == 1 {
            world.referee.terminal_cut(&world.store.rows).expect("the selected cut precedes every outward terminal");
            return world;
        }
        world.iterate();
    }
    panic!("script never reached its durable terminal cut");
}

#[test]
fn independent_terminal_cut_referee_rejects_missing_or_altered_evidence() {
    let mut world = terminal_cut();
    let task = ended(&world);
    let key = Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Terminal {
        task: task.number,
        attempt: task.attempt,
    }));
    let mut rows = world.store.rows.clone();
    rows.remove(&key);
    assert_eq!(world.referee.terminal_cut(&rows), Err("durable terminal evidence missing"));
    rows = world.store.rows.clone();
    let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Terminal(terminal)))) =
        rows.get_mut(&key)
    else {
        panic!("terminal evidence")
    };
    terminal.cumulative += 1;
    assert_eq!(world.referee.terminal_cut(&rows), Err("durable terminal evidence differs from worker offer"));
    rows = world.store.rows.clone();
    rows.insert(
        Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(task.number))),
        Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(
            temper_engine_domain::RunProof {
                kept_part: 0,
                worker: None,
                conversation: task.attempt,
                endpoint: None,
                credentials: Box::new([]),
                accounts: Box::new([jig_domain_authority::AccountBinding { provider: 1, account: 1, source: 1 }]),
                placement: Some(skein_lib::Token::new(7)),
                account_failure: None,
                account_terminal: false,
                window: None,
                crossed: false,
                host: fleet::HostKind::Worker,
                task: task.number,
                attempt: task.attempt,
                offered: None,
                outstanding: Box::new([]),
                holding_offers: Box::new([]),
                turn: None,
                terminal: None,
            },
        ))),
    );
    assert_eq!(world.referee.terminal_cut(&rows), Err("ended task retained a live task or proof"));
    rows = world.store.rows.clone();
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ledger(pool)))) =
        rows.get_mut(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ledger(task.funder))))
    else {
        panic!("person pool")
    };
    pool.numbers.spent_below *= 2;
    assert_eq!(world.referee.terminal_cut(&rows), Err("final charge was lost, duplicated or posted to another source"));
    world.close();
}

#[test]
fn independent_referee_rejects_recommitted_terminal_and_unscripted_ack() {
    let mut world = terminal_cut();
    let task = ended(&world);
    let writes = [
        Write::Save(world.store.rows[&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task.number)))].clone()),
        Write::Save(world.store.rows[&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ledger(task.funder)))].clone()),
        Write::Save(
            world.store.rows[&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Terminal {
                task: task.number,
                attempt: task.attempt,
            }))]
                .clone(),
        ),
        Write::Erase(Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(task.number)))),
    ];
    let mut referee = WalkingReferee::default();
    referee.commit(&writes).expect("one actual final transaction");
    assert_eq!(referee.commit(&writes), Err("terminal committed twice"));
    let mut referee = world.referee.clone();
    assert_eq!(
        referee.replayed_answer_ack(&world.store.rows, task.number, task.attempt),
        Err("replay ACK is not the one explicit post-ACK resend")
    );
    referee.answer_ack(&world.store.rows, task.number, task.attempt).expect("one recovered answer ACK");
    assert_eq!(
        referee.terminal_cut(&world.store.rows),
        Err("cut is not after one terminal commit before ACK/result release")
    );
    referee
        .replayed_answer_ack(&world.store.rows, task.number, task.attempt)
        .expect("the explicit worker resend is ACKed");
    assert_eq!(
        referee.replayed_answer_ack(&world.store.rows, task.number, task.attempt),
        Err("replay ACK is not the one explicit post-ACK resend")
    );
    world.close();
}

#[test]
fn a_replay_differing_in_its_root_store_or_counters_fails_its_compare() {
    use core::fmt::Debug;
    use core::hash::Hash;
    use skein_lib::{Buffer, Secret};
    use temper_engine_domain_world::replay::{check_digest, check_text};

    fn difference<T: Hash + Debug>(first: &T, replay: &T, at: &str) -> String {
        let message = check_digest(first, replay, &at).expect_err("different states fail the digest comparison");
        assert!(message.contains(at), "{message}");
        assert!(message.contains(&format!("first: {first:?}")), "first state's text: {message}");
        assert!(message.contains(&format!("replay: {replay:?}")), "replay state's text: {message}");
        message
    }

    // Both hidden-byte fixtures hold two bytes and differ only in the second.
    const HIDDEN_BYTES: u32 = 2;

    #[derive(Hash, Debug)]
    enum Hidden {
        Secret(Secret),
        Buffer(Buffer),
    }
    fn buffer(bytes: &[u8]) -> Hidden {
        let mut buffer = Buffer::with_capacity(HIDDEN_BYTES);
        buffer.put(bytes).expect("two fixture bytes fit");
        Hidden::Buffer(buffer)
    }

    type Change = fn(&mut World);
    let changes: &[(&str, Change)] = &[
        ("pages", |world| world.pages += 1),
        ("store row", |world| {
            world.store.rows.remove(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Deployment)));
        }),
        ("root iteration", World::iterate),
    ];
    for (at, change) in changes {
        let first = World::new(Settings::calm(60));
        let mut replay = World::new(Settings::calm(60));
        assert_eq!(check_digest(&first, &replay, at), Ok(()));
        assert_eq!(check_text(&first, &replay, at), Ok(()));
        change(&mut replay);
        difference(&first, &replay, at);
        let message = check_text(&first, &replay, at).expect_err("different states fail the text comparison");
        assert!(message.contains(at), "{message}");
        assert!(message.contains(&format!("first: {first:?}")), "first state's text: {message}");
        assert!(message.contains(&format!("replay: {replay:?}")), "replay state's text: {message}");
    }

    // A shorter replay may match every byte it emits but must still fail.
    for (first, replay) in [(10, 1), (1, 10)] {
        assert_eq!(
            check_text(&first, &replay, &"prefix"),
            Err(format!("complete state at prefix\nfirst: {first}\nreplay: {replay}"))
        );
    }

    let hidden = [
        (Hidden::Secret(Secret::new(Box::new([1, 2]))), Hidden::Secret(Secret::new(Box::new([1, 3])))),
        (buffer(&[1, 2]), buffer(&[1, 3])),
    ];
    for (first, replay) in hidden {
        assert_eq!(check_text(&first, &replay, &"hidden bytes"), Ok(()));
        let message = difference(&first, &replay, "hidden bytes");
        assert!(message.contains("equal text: Hash covers state Debug omits"), "{message}");
    }
}
