//! The playground world and ordinary worker receipts used by the continued stories.
use super::*;
use jig_domain_tasks as tasks;
use temper_engine_domain_world::{forge_routes::World, starting, stock};

const HISTORY_DEADLINE: Duration = Duration::from_secs(10); // This fixture's Start bound.

pub(super) fn history_driver(demo: &Demo) -> (Driver, u64) {
    playground_driver(demo, true, true, seeded_peer(&demo.story))
}

pub(super) fn playground_driver(demo: &Demo, granted: bool, under_box: bool, peer: ForgeStand) -> (Driver, u64) {
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let stock = starting::stock_defaults();
    let world = World::configured_stock_limits(&stock, &stock::box_model(), &limits);
    let mut config = world.restart_configuration();
    let mut limits = world.env.limits;
    limits.people.act_grants = 1;
    limits.loads.rows = super::whiteboard::RESTORE_PAGE_ROWS;
    drop(world);
    config.forges = Box::new([]);
    config.under_box = under_box;
    config.machine = Some(forge::Machine { github: place(), github_git_program: None });
    config.kinds_stock = temper_engine_service_stock::stock::with_welcome(config.kinds_stock, under_box);
    config.core.kinds = temper_engine_service_stock::stock::kinds(&limits, config.core.connectors[0]);
    let mut owner = config.core.owners[0].clone();
    owner.project = people::DEPLOYMENT;
    config.core.owners = Box::new([owner]);
    config.core.seed_projects = Box::new([]);
    if granted {
        config.core.grants = Box::new([people::ActGrant {
            connector: config.core.connectors[0],
            may: Box::new([people::ActKind::RemoveProject, people::ActKind::RemoveAccount]),
        }]);
    }
    let account = walking::config(71).core;
    config.core.settings.llm_providers = account.settings.llm_providers;
    config.core.defaults.providers = account.defaults.providers;
    config.playground = playground_config(Some(demo), HISTORY_DEADLINE);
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

pub(super) const CHANNEL: Token = Token::new(7);

pub(super) fn connect_worker(d: &mut Driver, slots: u32) {
    connect_worker_for(d, slots, Duration::from_secs(60));
}

pub(super) fn connect_worker_for(d: &mut Driver, slots: u32, valid: Duration) {
    connect_worker_with_jobs(d, slots, valid, Box::new([]));
}

pub(super) fn connect_worker_with_jobs(
    d: &mut Driver,
    slots: u32,
    valid: Duration,
    jobs: Box<[jig_domain_link::JobBound]>,
) {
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
    d.send(engine::Event::Credential { number: 1, generation: 1, valid });
    d.send(protocol::hello_with_jobs(CHANNEL, 0, slots, bounds, Box::new([]), jobs));
    d.settle();
}

pub(super) fn milestone_offer(
    d: &mut Driver,
    chat: u64,
    [(first, first_words), (second, second_words)]: [(&[u8], &[u8]); 2],
) {
    use temper_protocol_worker_wire::v1 as w;
    let goals = [
        w::Goal {
            name: b"one".as_slice().into(),
            title: first.into(),
            after: skein_lib::List::with_capacity(0),
            budget: Some(20),
            words: first_words.into(),
            line: 3,
            budget_line: Some(4),
        },
        w::Goal {
            name: b"two".as_slice().into(),
            title: second.into(),
            after: skein_lib::List::with_capacity(0),
            budget: Some(20),
            words: second_words.into(),
            line: 8,
            budget_line: Some(9),
        },
    ];
    commit_offer(
        d,
        chat,
        w::OfferFacts {
            wake: false,
            way: Some(b"milestone".as_slice().into()),
            title: b"The offered milestone".as_slice().into(),
            body: b"Two goals".as_slice().into(),
            hook: None,
            finish: w::FinishHook::None,
            goals: w::DeliveryGoals::Read(w::Goals { goals: skein_lib::List::from_boxed(Box::new(goals)) }),
        },
        None,
    );
}

pub(super) fn commit_offer(
    d: &mut Driver,
    chat: u64,
    facts: temper_protocol_worker_wire::v1::OfferFacts,
    check: Option<skein_forge::api::Check>,
) {
    use skein_forge::api::{Answer, Read};
    use temper_protocol_worker_wire::v1::{self as w, Record};
    let before = started(d, 81).len();
    let run = d
        .delivered
        .iter()
        .find_map(|value| match value {
            Delivery::Assigned { assignment, .. } if assignment.task == chat => Some(assignment.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            let runs: Vec<_> = d
                .delivered
                .iter()
                .filter_map(|out| match out {
                    Delivery::Assigned { assignment, .. } => Some(assignment.task),
                    _ => None,
                })
                .collect();
            panic!(
                "copy {chat} needs an assignment: phase {:?}, assigned {runs:?}",
                d.task(chat).map(|row| &row.phase)
            );
        });
    let item = &run.workspace.repositories[0];
    let branch = &item.copy.as_ref().expect("copy offer ref").offer;
    let Answer::Commit(base) =
        d.forge.as_mut().expect("fake forge").read(item.provider, Read::Branch { branch: branch.clone() })
    else {
        panic!("the offer ref starts at the base")
    };
    let mut head = base;
    if let Some(check) = check {
        let peer = d.forge.as_mut().expect("fake forge");
        head = peer.advance_file(item.provider.repository, branch, b"board", &facts.title);
        super::arrival::publish_ci(d, item.provider, head, check);
    }
    let (number, event) = d.protocol.admit(
        (CHANNEL, chat, run.attempt),
        w::Admit {
            merge_base: None,
            finish_hook: false,
            documents_parent: None,
            claims: None,
            documents: None,
            tag: item.tag,
            branch: branch.clone(),
            expected: Some(base),
            commit: head,
            offer: Some(facts),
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
    assert_eq!(started(d, 81).len(), before, "an admitted push is not a standing offer");

    // The worker confirms the offer at its unchanged base; readback makes it standing.
    let left = w::Left {
        landed: skein_lib::List::from_boxed(Box::new([w::Landed { tag: item.tag, commit: head, checked: true }])),
        replayed: skein_lib::List::with_capacity(0),
    };
    let parts = temper_engine_service_vocabulary::translate::parts(Some(left), None, None);
    d.answer(CHANNEL, chat, run.attempt, 1, tasks::End::Parked, parts);
    d.settle();
}
