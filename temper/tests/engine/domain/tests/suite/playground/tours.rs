//! The running playground's keyed tours and their ordinary receipts (client/forge/family.md, 7.1).
mod laid_work;
mod progress;
use super::*;
use forge::playground_story::TourStart;
use jig_domain_contract::ops::{Act, Actor, Op};
use jig_protocol_engine_clients as kit;
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_forge::api;
use skein_lib::{List, Queue};
use temper_client_domain_forge::forge as client;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_service_vocabulary::{family, forges::Forges};

const PAIR: &[u8] = b"pair";
const ASK: &[u8] = b"Snap shapes to a grid while dragging";
const WATCH: Token = Token::new(200);
const READ: ReplyTo = ReplyTo::new(Token::new(201));
const DEPLOYMENT: family::Deployment =
    family::Deployment { welcome: true, owned: true, program_login: None, push: None };

fn fixture() -> Demo {
    let source = temper_fake::whiteboard::load().expect("Whiteboard story");
    let mut demo = demo(source.story().clone());
    demo.cues = Box::new([b"the tourless fixture's cue".as_slice().into()]);
    demo
}

fn translated(d: &Driver, demo: &Demo, input: kit::ToApplication) -> engine::Event {
    family::to_root(
        &jig_protocol_config::Directories::working(),
        input,
        &Forges::with_capacity(0),
        Some(demo),
        &DEPLOYMENT,
        d.root.playground(),
        &w::CEILINGS,
    )
    .expect("the tour family is routed to its engine owner")
}

fn send(d: &mut Driver, input: engine::PartyInput) {
    d.send(engine::Event::Party(input));
    d.settle();
}

fn apply(
    d: &mut Driver,
    demo: &Demo,
    sign_in: u64,
    project: u32,
    key: u8,
    reply: u8,
    request: w::Request,
) -> engine::ApplicationAnswer {
    let reply = Token::new(u64::from(reply));
    d.send(translated(
        d,
        demo,
        kit::ToApplication::Request {
            reply_to: ReplyTo::new(reply),
            sign_in,
            key: [key; 16],
            digest: [key; 32],
            scope: people::ApplicationScope::Project(project),
            carried: None,
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            record: wire::requesting(&w::Requesting { request }),
        },
    ));
    d.settle();
    let mut answered = d.delivered.iter().filter_map(|delivery| match delivery {
        Delivery::Application { to, outcome } if *to == ReplyTo::new(reply) => Some(outcome.as_ref()),
        _ => None,
    });
    let result = answered.next().flatten().unwrap_or_else(|| panic!("typed answer to {reply:?}: {:?}", d.delivered));
    assert!(answered.next().is_none(), "one terminal for that reply");
    result.clone()
}

fn arm(project: u32, name: &[u8]) -> w::Request {
    w::Request::StartTour(w::StartTour { project, name: name.into() })
}

fn chat(project: u32, words: &[u8], after: Box<[u64]>) -> w::Request {
    w::Request::StartChat(w::StartChat {
        project,
        words: words.into(),
        budget: None,
        deadline: None,
        llm: None,
        after: List::from_boxed(after),
    })
}

fn chat_task(answer: engine::ApplicationAnswer) -> u64 {
    match answer {
        engine::ApplicationAnswer::Work(forge::WorkOutcome::Started { task, .. }) => task,
        other => panic!("the ordinary chat started: {other:?}"),
    }
}

fn accept_offer(
    d: &mut Driver,
    demo: &Demo,
    sign_in: u64,
    key: u8,
    project: u32,
    chat: u64,
    offer: u32,
) -> (u64, Box<[u64]>) {
    let answer = apply(
        d,
        demo,
        sign_in,
        project,
        key,
        key,
        w::Request::AcceptOffer(w::AcceptOffer { project, task: chat, offer, budget: w::OpenBudget::AsAllowed }),
    );
    let engine::ApplicationAnswer::Adopt(forge::ApplicationOutcome::OfferStarted { task, goals, .. }) = answer else {
        panic!("the ordinary accept did not succeed: {answer:?}");
    };
    (task, goals)
}

/// Push a scripted worker's files at its admitted head, then forward the deliveries.
pub(super) fn push_files(
    d: &mut Driver,
    run: &engine::Assignment,
    title: &[u8],
    edits: &[(&[u8], &[u8])],
) -> api::Commit {
    let checkout = &run.workspace.repositories[0];
    let branch = checkout.push.as_ref().expect("patch writer");
    let repository = [checkout.owner.as_ref(), b"/", &checkout.name].concat();
    let stand = d.forge.as_mut().expect("Whiteboard forge");
    let (fake, env) = stand.laying();
    let expected = fake.branch(&repository, branch);
    let base = match &checkout.start {
        engine::ForgeStart::Commit(commit) => fake::commit_count(commit),
        engine::ForgeStart::Base(branch) | engine::ForgeStart::Branch(branch) => fake.branch(&repository, branch),
        other => panic!("the producer starts at one forge head: {other:?}"),
    }
    .expect("checkout base");
    let tree = &fake.object(base).expect("base tree").tree;
    let files = tree
        .iter()
        .filter(|(path, _)| !edits.iter().any(|(edit, _)| path.as_ref() == *edit))
        .map(|(path, content)| raw::File { path: path.clone(), content: content.clone() })
        .chain(edits.iter().map(|(path, content)| raw::File { path: (*path).into(), content: (*content).into() }))
        .collect();
    let head = fake::commit_tree(fake, &env.limits, Some(base), None, files, title).expect("worker commit");
    push(d, (history::CHANNEL, run.task, run.attempt), checkout, expected, head);
    fake::commit_bytes(head)
}

pub(super) fn push(
    d: &mut Driver,
    attempt: (Token, u64, u64),
    checkout: &engine::ForgeRepository,
    expected: Option<u64>,
    head: u64,
) {
    let branch = checkout.push.as_ref().expect("writer branch");
    admit_patch(d, attempt, checkout, expected.map(fake::commit_bytes), fake::commit_bytes(head));
    let (forge, env) = d.forge.as_mut().expect("Whiteboard forge").laying();
    let reply = Token::new(220);
    let git = if expected.is_some() {
        raw::Git::Push { branch: branch.clone(), commit: head, expected }
    } else {
        raw::Git::PushNew { branch: branch.clone(), commit: head }
    };
    let mut out = Queue::uncapped();
    fake::step(
        forge,
        env,
        fake::Event::Call {
            reply_to: ReplyTo::new(reply),
            user: 1,
            repository: [&*checkout.owner, b"/", &checkout.name].concat().into(),
            op: raw::Op::Git(git),
        },
        &mut out,
    );
    fake::fire(forge, env, &mut out);
    let answer = out.iter().find_map(|out| match out {
        fake::Request::Reply { to, result } if *to == ReplyTo::new(reply) => Some(result),
        _ => None,
    });
    assert!(
        matches!(answer, Some(Ok(raw::Answer::Pushed(raw::Pushed::Pushed) | raw::Answer::PushNew { existing: None }))),
        "admitted push: {answer:?}"
    );
    forge.reclaim();
    let stand = d.forge.as_ref().expect("Whiteboard forge");
    let hints: Vec<_> = out.iter().filter_map(|hook| stand.hint(hook)).collect();
    for hint in hints {
        d.send(hint);
    }
}

fn admit_patch(
    d: &mut Driver,
    attempt: (Token, u64, u64),
    repo: &engine::ForgeRepository,
    expected: Option<skein_forge::api::Commit>,
    commit: skein_forge::api::Commit,
) {
    use temper_protocol_worker_wire::v1 as worker;

    let (number, event) = d.protocol.admit(
        attempt,
        worker::Admit {
            merge_base: None,
            finish_hook: false,
            documents: None,
            documents_parent: None,
            claims: None,
            offer: None,
            rewind: false,
            tag: repo.tag,
            branch: repo.push.clone().expect("patch writer"),
            expected,
            commit,
        },
    );
    d.send(event);
    d.settle();
    let admitted = temper_protocol_worker_wire::answer(&worker::Answer::Admitted);
    assert!(d.delivered.iter().any(|out| matches!(
        out,
        Delivery::Link {
            down: jig_domain_link::LinkDown::Asked { number: answered, answer: jig_domain_link::AskAnswer::Bytes(bytes), .. },
            ..
        } if *answered == number && *bytes == admitted
    )), "worker's push was admitted");
}

fn read(d: &mut Driver, demo: &Demo, sign_in: u64) -> Option<client::Playground> {
    let before = d.delivered.len();
    d.send(translated(
        d,
        demo,
        kit::ToApplication::Read {
            reply: READ,
            sign_in,
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            record: wire::reading(&w::Reading { read: w::Read::Playground }),
            scope: people::ApplicationScope::Deployment,
            window: core::documents::Window { rows: 0, after: None },
        },
    ));
    d.settle();
    let row = d.delivered[before..].iter().find_map(|value| match value {
        Delivery::ForgeRead { reply, answer: engine::ForgeReadAnswer::Playground { row, tours } } if *reply == READ => {
            Some((row, tours))
        }
        _ => None,
    });
    let (row, tours) = row.expect("root playground answer");
    let bytes = family::playground_answer(row.as_ref()?, demo, tours, &w::CEILINGS).expect("playground wire record");
    Some(client::family::playground(&bytes, &w::CEILINGS).expect("generated client projection"))
}

fn watch(d: &mut Driver, sign_in: u64) {
    send(
        d,
        engine::PartyInput::Watch {
            sign_in,
            watcher: WATCH,
            subject: core::documents::Watched::Application {
                scope: people::ApplicationScope::Deployment,
                connector: d.restart_configuration().core.connectors[0],
                subject: Token::new(0),
            },
            window: core::documents::Window { rows: 1, after: None },
        },
    );
}

fn watched(d: &Driver) -> Vec<(forge::Forges, u32)> {
    d.delivered
        .iter()
        .filter_map(|delivery| match delivery {
            Delivery::Forges { watcher, forges, playground_revision } if *watcher == WATCH => {
                let bytes = family::forges(forges.clone(), true, *playground_revision, &w::CEILINGS)
                    .expect("wire forges document");
                let wire = wire::decode_forges(&bytes, &w::CEILINGS).expect("wire forges document");
                assert!(wire.forges.iter().any(|row| row.mode == w::Mode::Fake), "same present fake row");
                Some((forges.clone(), wire.playground_revision))
            }
            _ => None,
        })
        .collect()
}

fn next_document(d: &mut Driver) {
    send(d, engine::PartyInput::Delivered { watcher: WATCH });
    d.delivered.clear();
}

fn guest(d: &mut Driver) -> (u64, u64) {
    let reply = Token::new(202);
    send(
        d,
        engine::PartyInput::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(reply),
            identity: people::Identity {
                key: forge::user_key(1, 8),
                login: b"guest".as_slice().into(),
                name: b"Guest".as_slice().into(),
            },
        },
    );
    d.delivered
        .iter()
        .find_map(|delivery| match delivery {
            Delivery::WebReply { to, reply: people::Reply::SignedIn { person, sign_in, .. } }
                if *to == ReplyTo::new(reply) =>
            {
                Some((*person, *sign_in))
            }
            _ => None,
        })
        .expect("guest signed in")
}

fn add_member(d: &mut Driver, sign_in: u64, project: u32, guest: u64) {
    send(
        d,
        engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party { reply: ReplyTo::new(Token::new(203)), sign_in, key: [91; 16] },
                jig_domain_contract::requests::ApplicationScope::Project(project),
                Op::SetRoles {
                    holdings: Box::new([
                        people::Holding { person: 1, role: people::Role::Owner },
                        people::Holding { person: guest, role: people::Role::Member },
                    ]),
                },
            )),
            carrying: None,
            kinds: Box::new([]),
            models: Box::new([]),
        },
    );
}

fn other_home(d: &mut Driver, sign_in: u64) -> u32 {
    let made = Token::new(204);
    let policy = *d.restart_configuration().core.defaults.policies.first().expect("stock policy").0;
    send(
        d,
        engine::PartyInput::Act {
            act: Box::new(Act::one(
                Actor::Party { reply: ReplyTo::new(made), sign_in, key: [89; 16] },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                Op::MakeProject { name: "Other-project".into(), policy, maker: None },
            )),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        },
    );
    let answer = d.delivered.iter().find_map(|value| match value {
        Delivery::WebReply { to, reply } if *to == ReplyTo::new(made) => Some(reply),
        _ => None,
    });
    let Some(people::Reply::Outcome(people::Outcome::ProjectMade { project })) = answer else {
        panic!("ordinary project: {answer:?}");
    };
    let project = *project;
    let adopt = Token::new(205);
    send(
        d,
        engine::PartyInput::Application {
            reply_to: ReplyTo::new(adopt),
            sign_in,
            key: [90; 16],
            digest: [90; 32],
            scope: people::ApplicationScope::Project(project),
            request: engine::Application::Forge(forge::Ask::Adopt(forge::Adoption {
                project,
                ..fixtures::adoption(1)
            })),
            carried: None,
        },
    );
    assert!(d.delivered.iter().any(|value| matches!(value,
        Delivery::Application { to, outcome: Some(engine::ApplicationAnswer::Adopt(forge::ApplicationOutcome::Adopted(_))) }
        if *to == ReplyTo::new(adopt)
    )), "the ordinary project's home was adopted: {:?}", d.delivered);
    project
}

#[test]
fn a_tour_reaches_only_on_its_persons_first_successful_matching_chat() {
    use engine::ApplicationAnswer::StartTour;
    let demo = fixture();
    let (mut d, sign_in) = history::history_driver(&demo);
    let (owner, repository, _) = demo.story.repository();
    d.forge = Some(ForgeStand::with(&[(owner, repository, 1), (b"org", b"repo", 3)]));
    start(&mut d, sign_in);
    let project = row(&d).expect("playground").project.expect("project");
    let other = other_home(&mut d, sign_in);
    let (guest, guest_session) = guest(&mut d);
    d.delivered.clear();
    watch(&mut d, sign_in);
    let first = watched(&d);
    assert_eq!(first.len(), 1, "watch: {:?}", d.delivered);
    next_document(&mut d);

    let initial = read(&mut d, &demo, guest_session).expect("the read is not a project grant");
    assert!(initial.cues.is_empty());
    assert_eq!(initial.tours.iter().map(|tour| tour.name.as_ref()).collect::<Vec<_>>(), [PAIR, b"milestone"]);
    assert_eq!(initial.tours[0].request.as_ref(), ASK);
    assert_eq!(initial.tours[0].steps[1].when, client::TourWhen::Offer);
    assert_eq!(initial.tours[0].steps[1].points_at, Some(client::TourPoint::Offer));
    assert!(initial.tours.iter().all(|tour| !tour.started && tour.reached.is_none()));
    assert!(initial.tours.iter().all(|tour| tour.chat.is_none() && tour.work.is_none()));
    let waiting = initial.tours[0].steps[1].panel.as_ref().expect("browser offer copy");
    assert_eq!(
        waiting.waiting.as_deref(),
        Some(b"The agent is reading the drag and grid code, to offer a change.".as_slice())
    );
    assert_eq!(waiting.waiting_look[0].at, client::TourPlace::Chat);
    assert_eq!(waiting.waiting_look[1].at, client::TourPlace::Terminal);
    let failed = &initial.tours[1].steps[4];
    assert_eq!(failed.title.as_ref(), b"A red");
    assert_eq!(failed.panel.as_ref().unwrap().title.as_deref(), Some(b"A check fails".as_slice()));

    assert_eq!(apply(&mut d, &demo, guest_session, project, 92, 92, arm(project, PAIR)), StartTour(TourStart::Refused));
    assert_eq!(apply(&mut d, &demo, sign_in, other, 93, 93, arm(other, PAIR)), StartTour(TourStart::Refused));
    assert_eq!(
        apply(&mut d, &demo, sign_in, project, 94, 94, arm(project, b"unavailable")),
        StartTour(TourStart::Refused)
    );
    assert_eq!(watched(&d), []);
    assert_eq!(apply(&mut d, &demo, sign_in, project, 95, 95, arm(project, PAIR)), StartTour(TourStart::Started));
    let armed = watched(&d);
    assert_eq!(armed, [(first[0].0.clone(), first[0].1 + 1)], "only the invalidation changed");
    next_document(&mut d);
    assert_eq!(apply(&mut d, &demo, sign_in, project, 95, 96, arm(project, PAIR)), StartTour(TourStart::Started));
    assert_eq!(apply(&mut d, &demo, sign_in, project, 97, 97, arm(project, PAIR)), StartTour(TourStart::Refused));
    let armed_read = read(&mut d, &demo, guest_session).expect("armed playground");
    assert!(armed_read.tours[0].started && armed_read.tours[0].reached.is_none());
    assert!(d.root.test_playground_tour_chat(PAIR).is_none(), "arming does not start a chat");

    add_member(&mut d, sign_in, project, guest);
    chat_task(apply(&mut d, &demo, guest_session, project, 98, 98, chat(project, ASK, Box::new([]))));
    chat_task(apply(&mut d, &demo, sign_in, other, 103, 103, chat(other, ASK, Box::new([]))));
    chat_task(apply(
        &mut d,
        &demo,
        sign_in,
        project,
        99,
        99,
        chat(project, b"Snap shapes to a grid while dragging ", Box::new([])),
    ));
    let refused = apply(&mut d, &demo, sign_in, project, 100, 100, chat(project, ASK, Box::new([u64::MAX])));
    assert!(!matches!(refused, engine::ApplicationAnswer::Work(forge::WorkOutcome::Started { .. })), "{refused:?}");
    assert_eq!(d.root.test_playground_tour_chat(PAIR), None, "no other chat claimed the arm");
    assert_eq!(read(&mut d, &demo, sign_in).expect("running playground"), armed_read);
    assert!(watched(&d).is_empty(), "replay, other chats and refused starts do not publish progress");

    let since = Some(d.env.wall.as_nanos());
    let task = chat_task(apply(&mut d, &demo, sign_in, project, 101, 101, chat(project, ASK, Box::new([]))));
    let reached = watched(&d);
    assert_eq!(reached, [(armed[0].0.clone(), armed[0].1 + 1)], "one new watch revision on the same row");
    let result = read(&mut d, &demo, sign_in).expect("running playground");
    assert_eq!(
        result.tours[0].reached,
        Some(client::TourReached { step: 1, revision: reached[0].1, focus: None, since })
    );
    assert_eq!(result.tours[0].chat, Some(task));
    assert_eq!(result.tours[0].work, None);
    assert_eq!(result.tours[1], initial.tours[1]);
    assert_eq!(d.root.test_playground_tour_chat(PAIR), Some(task));
    next_document(&mut d);
    let repeated = chat_task(apply(&mut d, &demo, sign_in, project, 102, 102, chat(project, ASK, Box::new([]))));
    assert_ne!(repeated, task);
    assert_eq!(d.root.test_playground_tour_chat(PAIR), Some(task));
    assert!(watched(&d).is_empty(), "the later successful chat cannot rebind");

    let revision = d.root.playground_revision();
    application(&mut d, sign_in, 82, forge::Ask::EndPlayground, false);
    d.settle();
    let resetting = read(&mut d, &demo, sign_in).expect("reset has not removed the fake forge yet");
    assert_eq!(resetting.state, client::PlaygroundState::Resetting);
    assert!(resetting.tours.iter().all(|tour| !tour.started && tour.reached.is_none()));
    assert!(resetting.tours.iter().all(|tour| tour.chat.is_none() && tour.work.is_none()));
    assert_eq!(d.root.playground_revision(), revision + 1);
    finish_forge_removal(&mut d);
    assert_eq!(read(&mut d, &demo, sign_in), None);
    assert_eq!(d.root.test_playground_tour_chat(PAIR), None);
    assert_eq!(apply(&mut d, &demo, sign_in, project, 104, 104, arm(project, PAIR)), StartTour(TourStart::Refused));
}
