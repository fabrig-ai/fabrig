//! The typed screenplay acts through the ordinary on-box admissions (playground.md, 2).
use super::*;
use forge::playground_story::Act;
use jig_domain_tasks as tasks;
use temper_engine_domain_world::{forge_routes::World, starting, stock};

pub(super) fn history_driver(demo: &Demo) -> (Driver, u64) {
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let stock = starting::stock_defaults();
    let world = World::configured_stock_limits(&stock, &stock::box_model(), &limits);
    let mut config = world.restart_configuration();
    let mut limits = world.env.limits;
    limits.people.act_grants = 1;
    drop(world);
    config.forges = Box::new([]);
    config.under_box = true;
    config.machine = Some(forge::Machine { github: place(), github_git_program: None });
    config.kinds_stock = temper_engine_service_stock::stock::with_welcome(config.kinds_stock, true);
    config.core.kinds = temper_engine_service_stock::stock::kinds(&limits, config.core.connectors[0]);
    let mut owner = config.core.owners[0].clone();
    owner.project = people::DEPLOYMENT;
    config.core.owners = Box::new([owner]);
    config.core.seed_projects = Box::new([]);
    config.core.grants = Box::new([people::ActGrant {
        connector: config.core.connectors[0],
        may: Box::new([people::ActKind::RemoveProject, people::ActKind::RemoveAccount]),
    }]);
    let account = walking::config(71).core;
    config.core.settings.llm_providers = account.settings.llm_providers;
    config.core.defaults.providers = account.defaults.providers;
    config.playground = playground_config(Some(demo), Duration::from_secs(10));
    let peer = seeded_peer(&demo.story);
    let mut bootstrap_config = temper_engine_domain_world::oracle::config::copy(&config);
    bootstrap_config.core.kinds = Box::new([]);
    let mut bootstrap = Driver::cold(Store::with_limits(&limits), bootstrap_config, &limits);
    bootstrap.period_sent = true;
    bootstrap.pump();
    assert!(!bootstrap.stopped, "bootstrap: {:?}", bootstrap.root.start_stop());
    let mut d = Driver::cold(bootstrap.take_store(), config, &limits);
    d.forge = Some(peer);
    d.pump();
    assert!(!d.stopped, "open: {:?}", d.root.start_stop());
    d.sign_in();
    d.settle();
    let sign_in = d.session();
    d.delivered.clear();
    (d, sign_in)
}

pub(crate) fn started(d: &Driver, number: u8) -> Vec<&forge::StartAnswer> {
    d.delivered
        .iter()
        .filter_map(|delivery| match delivery {
            Delivery::Application { to, outcome: Some(engine::ApplicationAnswer::StartPlayground(answer)) }
                if *to == ReplyTo::new(Token::new(u64::from(number))) =>
            {
                Some(answer)
            }
            _ => None,
        })
        .collect()
}

fn task_rows(d: &Driver, project: u32) -> Vec<&tasks::TaskRecord> {
    d.store
        .rows
        .values()
        .filter_map(|record| match record {
            engine::Record::Core(core::Record::Tasks(tasks::Stored::Live(task))) if task.project == project => {
                Some(task.as_ref())
            }
            _ => None,
        })
        .collect()
}

fn from_words<'a>(d: &'a Driver, project: u32, prefix: &[u8]) -> &'a tasks::TaskRecord {
    task_rows(d, project)
        .into_iter()
        .find(|row| row.spec.words.starts_with(prefix))
        .unwrap_or_else(|| panic!("missing {prefix:?}: {:?}; answers: {:?}", task_rows(d, project), started(d, 81)))
}

fn chat(name: &[u8], words: &[u8], ask_temper: bool) -> Act {
    Act::Chat { name: name.into(), words: words.into(), ask_temper }
}

fn history(wait_for_arrival: bool) -> Demo {
    Demo {
        wait_for_arrival,
        ..demo(Story {
            prelude: Box::new([
                chat(b"copy", b"Draft the milestone", false),
                chat(b"ask", b"Explain these ways", true),
                Act::Accept {
                    name: b"milestone".as_slice().into(),
                    chat: b"copy".as_slice().into(),
                    way: b"milestone".as_slice().into(),
                    goals: Box::new([b"first".as_slice().into(), b"second".as_slice().into()]),
                },
                Act::Work {
                    name: b"after".as_slice().into(),
                    way: b"goal".as_slice().into(),
                    words: b"Follow the milestone's second goal".as_slice().into(),
                    after: Box::new([b"second".as_slice().into()]),
                },
                Act::Triager {
                    name: b"triager".as_slice().into(),
                    words: b"Triage the project's findings".as_slice().into(),
                },
            ]),
            arrival: Arrival { brief: true, ..Arrival::default() },
            ..Story::widget()
        })
    }
}

#[test]
fn playground_history_admits_both_chats_then_binds_the_standing_offers_receipts() {
    let (mut d, sign_in) = history_driver(&history(true));
    start(&mut d, sign_in);
    let project = row(&d).expect("playground row").project.expect("created project");
    let ask = from_words(&d, project, b"Explain these ways");
    let ask_task = ask.number;
    let copy = from_words(&d, project, b"Draft the milestone");
    assert!(ask.flags.conversation && copy.flags.conversation);
    assert_eq!(ask.executor(), tasks::Executor::Agent { charter: 11 });
    assert!(copy.recipe.is_some(), "copy chat uses the repository recipe");
    assert!(copy.number < ask.number);
    assert_eq!(ask.requester, tasks::Party::Person(1));
    assert_eq!(copy.requester, ask.requester);
    let chat = copy.number;
    assert_eq!(task_rows(&d, project).len(), 2);
    assert_eq!(row(&d).expect("playground row").state, forge::PlaygroundState::Starting);
    assert_eq!(started(&d, 81), [] as [&forge::StartAnswer; 0]);
    assert!(d.root.test_playground_receipt(b"copy").is_none());
    assert_eq!(d.root.forge().dismissals(1).as_ref(), [forge::PersonFact::Ways { project }]);

    make_offer(&mut d, chat, b"Prepare the draft.", 2);
    let work = d.root.test_playground_receipt(b"milestone").expect("milestone receipt");
    let first = from_words(&d, project, b"First goal");
    let second = from_words(&d, project, b"Second goal");
    assert_eq!(d.task(work).expect("accepted work").delegates.as_ref(), [first.number, second.number]);
    assert_eq!(d.root.test_playground_receipt(b"first"), Some(first.number));
    assert_eq!(d.root.test_playground_receipt(b"second"), Some(second.number));
    assert_eq!(d.root.test_playground_receipt(b"ask"), Some(ask_task));
    assert_eq!(d.root.test_playground_receipt(b"copy"), Some(chat));
    let dependent = from_words(&d, project, b"Follow the milestone's second goal");
    assert_eq!(dependent.dependencies.as_ref(), [second.number]);
    assert_eq!(dependent.requester, tasks::Party::Person(1));
    assert_eq!(d.root.test_playground_receipt(b"after"), Some(dependent.number));
    let triager = from_words(&d, project, b"Triage the project's findings");
    assert_eq!(triager.flags.ended_by, tasks::EndedBy::Standing);
    assert_eq!(triager.executor(), tasks::Executor::Agent { charter: 14 });
    assert_eq!(triager.requester, tasks::Party::Person(1));
    let grant = temper_protocol_ways::read_grant(&triager.spec.words).expect("valid grant").expect("kept grant");
    assert_eq!(grant.ways.len(), 1);
    assert_eq!(grant.ways[0].as_ref(), b"change");
    assert_eq!(d.root.test_playground_receipt(b"triager"), Some(triager.number));
    assert_eq!(d.root.forge().project_triager(project), Some(&forge::settings::AreaOwner::Task(triager.number)));
    assert_eq!(started(&d, 81), [] as [&forge::StartAnswer; 0], "the nonempty marks still await observation");
    assert!(
        !d.delivered.iter().any(|out| matches!(out, Delivery::WebReply { .. })),
        "no spurious reply for an internal act"
    );
    end(&mut d, sign_in);
}

pub(super) const CHANNEL: Token = Token::new(7);

pub(super) fn connect_worker(d: &mut Driver, slots: u32) {
    use temper_engine_domain_world::protocol;
    let model = stock::box_model();
    let mut bounds = jig_test_profile::fixtures::bounds();
    bounds.turns = 800;
    bounds.time = Duration::from_secs(28_800);
    bounds.message_bytes = d.env.limits.tasks.result_bytes.max(d.env.limits.tasks.message_bytes);
    bounds.inbox = d.env.limits.tasks.run_inbox;
    bounds.endpoints = Box::new([jig_domain_link::EndpointBound {
        endpoint: model.endpoint,
        window: model.window,
        output: model.output,
    }]);
    d.send(engine::Event::Credential { number: 1, generation: 1, valid: Duration::from_secs(60) });
    d.send(protocol::hello_with(CHANNEL, 0, slots, bounds, Box::new([])));
    d.settle();
}

pub(super) fn make_offer(d: &mut Driver, chat: u64, first_words: &[u8], slots: u32) {
    use skein_forge::api::{Answer, Read};
    use temper_protocol_worker_wire::v1::{self as w, Record};
    connect_worker(d, slots);
    let run = d
        .delivered
        .iter()
        .find_map(|value| match value {
            Delivery::Assigned { assignment, .. } if assignment.task == chat => Some(assignment.clone()),
            _ => None,
        })
        .expect("copy assigned under the fixture's git credential grant");
    let item = &run.workspace.repositories[0];
    let branch = &item.copy.as_ref().expect("copy offer ref").offer;
    let Answer::Commit(head) =
        d.forge.as_mut().expect("fake forge").read(item.provider, Read::Branch { branch: branch.clone() })
    else {
        panic!("the offer ref starts at the base")
    };
    let goals = [
        w::Goal {
            name: b"one".as_slice().into(),
            title: b"First goal".as_slice().into(),
            after: skein_lib::List::with_capacity(0),
            budget: Some(20),
            words: first_words.into(),
            line: 3,
            budget_line: Some(4),
        },
        w::Goal {
            name: b"two".as_slice().into(),
            title: b"Second goal".as_slice().into(),
            after: skein_lib::List::with_capacity(0),
            budget: Some(20),
            words: b"Finish the draft.".as_slice().into(),
            line: 8,
            budget_line: Some(9),
        },
    ];
    let (number, event) = d.protocol.admit(
        (CHANNEL, chat, run.attempt),
        w::Admit {
            documents_parent: None,
            documents: None,
            tag: item.tag,
            branch: branch.clone(),
            expected: Some(head),
            commit: head,
            offer: Some(w::OfferFacts {
                way: Some(b"milestone".as_slice().into()),
                title: b"The offered milestone".as_slice().into(),
                body: b"Two goals".as_slice().into(),
                hook: None,
                finish: w::FinishHook::None,
                goals: w::DeliveryGoals::Read(w::Goals { goals: skein_lib::List::from_boxed(Box::new(goals)) }),
            }),
            rewind: false,
        },
    );
    d.send(event);
    d.settle();
    let answer = d.delivered.iter().find_map(|output| {
        if let Delivery::Link { down: jig_domain_link::LinkDown::Asked { number: answered, answer, .. }, .. } = output
            && *answered == number
        {
            match answer {
                jig_domain_link::AskAnswer::Bytes(bytes) => {
                    Some(w::Answer::decode(&w::CEILINGS, &mut skein_lib::Reader::new(bytes)).expect("offer answer"))
                }
                jig_domain_link::AskAnswer::Refused => None,
            }
        } else {
            None
        }
    });
    assert!(matches!(answer, Some(w::Answer::Offered(w::Offered { standing: false, .. }))), "{answer:?}");
    assert!(d.root.forge().copy(chat).and_then(|copy| copy.offer(1)).is_none());
    assert_eq!(started(d, 81), [] as [&forge::StartAnswer; 0], "an admitted push is not a standing offer");

    // The worker confirms the offer at its unchanged base; readback makes it standing.
    let left = w::Left {
        landed: skein_lib::List::from_boxed(Box::new([w::Landed { tag: item.tag, commit: head, checked: true }])),
        replayed: skein_lib::List::with_capacity(0),
    };
    let parts = temper_engine_service_vocabulary::translate::parts(Some(left), None, None);
    d.answer(CHANNEL, chat, run.attempt, 1, tasks::End::Parked, parts);
    d.settle();
}

pub(crate) fn small_history(wait_for_arrival: bool, marked: bool, prelude: Box<[Act]>) -> (Driver, u64) {
    let demo = Demo {
        wait_for_arrival,
        ..demo(Story { prelude, arrival: Arrival { brief: marked, ..Arrival::default() }, ..Story::widget() })
    };
    driver_with(true, true, &demo, seeded_peer(&demo.story))
}

#[test]
fn a_refused_act_names_itself_and_another_start_cannot_replay_partial_history() {
    let (mut d, sign_in) = small_history(
        true,
        false,
        Box::new([Act::Work {
            name: b"build-the-widget".as_slice().into(),
            way: b"not-a-way".as_slice().into(),
            words: b"The widget".as_slice().into(),
            after: Box::new([]),
        }]),
    );
    start(&mut d, sign_in);
    assert_eq!(
        started(&d, 81),
        [&forge::StartAnswer::Failed(forge::StartFailure::Prelude { act: b"build-the-widget".as_slice().into() })]
    );
    assert!(!d.delivered.iter().any(|out| matches!(out, Delivery::WebReply { .. })));
    application(&mut d, sign_in, 83, forge::Ask::StartPlayground, true);
    d.settle();
    assert_eq!(started(&d, 83), [&forge::StartAnswer::NotOffered]);
    assert_eq!(row(&d).expect("playground row").state, forge::PlaygroundState::Starting);
    assert!(d.root.forge().playground_request().is_none());
    end(&mut d, sign_in);
}

#[test]
fn the_deadline_separates_connection_from_unfinished_history() {
    for (connected, reason) in [(false, forge::StartFailure::NotConnected), (true, forge::StartFailure::History)] {
        let (mut d, sign_in) = small_history(true, true, Box::new([]));
        if connected {
            start(&mut d, sign_in);
        } else {
            application(&mut d, sign_in, 81, forge::Ask::StartPlayground, true);
            d.settle();
        }
        assert_eq!(started(&d, 81), [] as [&forge::StartAnswer; 0]);
        let attempt = d.root.forge().playground_request();
        d.fire_at(Duration::from_secs(10));
        d.settle();
        assert_eq!(started(&d, 81), [&forge::StartAnswer::Failed(reason)]);
        if let Some(attempt) = attempt {
            d.root.test_playground_arrived(attempt);
            d.settle();
            assert_eq!(started(&d, 81).len(), 1);
        }
        assert_eq!(row(&d).expect("playground row").state, forge::PlaygroundState::Starting);
        assert!(d.root.forge().playground_request().is_none());
        end(&mut d, sign_in);
    }
}

#[test]
fn the_empty_mark_set_completes_after_the_acts_without_an_observer() {
    let words = b"A copy chat for the no-marks fixture";
    let (mut d, sign_in) = history_driver(&Demo {
        wait_for_arrival: true,
        ..demo(Story { prelude: Box::new([chat(b"copy", words, false)]), ..Story::widget() })
    });
    start(&mut d, sign_in);
    let row = row(&d).expect("playground row");
    assert_eq!(row.state, forge::PlaygroundState::Running);
    from_words(&d, row.project.expect("created project"), words);
    assert!(d.root.test_playground_receipt(b"copy").is_none());
    assert!(d.root.forge().playground_request().is_none());
    assert_eq!(started(&d, 81), [&forge::StartAnswer::Running]);
    end(&mut d, sign_in);
}

#[test]
fn an_early_answer_is_single_shot_while_the_history_goes_on() {
    let mut demo = history(false);
    // One ordinary chat and a held mark are enough to isolate the answer boundary.
    demo.story.prelude = Box::new([chat(b"ask", b"Explain these ways", true)]);
    let (mut d, sign_in) = history_driver(&demo);
    start(&mut d, sign_in);
    let attempt = d.root.forge().playground_request().expect("live attempt");
    assert_eq!(started(&d, 81), [&forge::StartAnswer::Running]);
    assert!(d.root.test_playground_receipt(b"ask").is_some());
    application(&mut d, sign_in, 83, forge::Ask::StartPlayground, true);
    d.settle();
    assert_eq!(d.root.forge().playground_request(), Some(attempt));
    assert_eq!(started(&d, 83), [&forge::StartAnswer::Running]);
    d.root.test_playground_arrived(Token::new(u64::MAX));
    d.settle();
    assert_eq!(d.root.forge().playground_request(), Some(attempt));
    for _ in 0..2 {
        d.root.test_playground_arrived(attempt);
        // Step the pending completion through its normal forge event.
        d.send(engine::Event::Forge(Box::new(forge::Event::Settle)));
        d.settle();
        assert_eq!(started(&d, 81), [&forge::StartAnswer::Running]);
        assert!(d.root.forge().playground_request().is_none());
    }
    application(&mut d, sign_in, 81, forge::Ask::StartPlayground, true);
    d.settle();
    assert_eq!(started(&d, 81), [&forge::StartAnswer::Running; 2], "the original start key replays its saved answer");
    end(&mut d, sign_in);
}

#[test]
fn a_reset_drops_the_late_observation() {
    let (mut d, sign_in) = small_history(true, true, Box::new([]));
    start(&mut d, sign_in);
    let attempt = d.root.forge().playground_request().expect("live attempt");
    application(&mut d, sign_in, 82, forge::Ask::EndPlayground, false);
    d.settle();
    assert!(matches!(row(&d).expect("resetting row").state, forge::PlaygroundState::Resetting(_)));
    assert!(d.root.forge().playground_request().is_none());
    d.root.test_playground_arrived(attempt);
    d.send(engine::Event::Forge(Box::new(forge::Event::Settle)));
    d.settle();
    assert_eq!(started(&d, 81), [&forge::StartAnswer::NotOffered]);
    finish_forge_removal(&mut d);
    assert!(row(&d).is_none());
}
