//! The two Whiteboard tours through the web host (temper/docs/design/playground.md, 9).
use super::{BOUND, BRIEF, OWNER, QUESTION, REPOSITORY, engine, go, see, task};
use jig_domain_core::{
    tasks::{Active, Party, Phase},
    test_access,
};
use skein_fake_forge_domain::{api, commit_count};
use skein_fake_person::{Face, Find, Found, Person, Step, Target, TreeFace};
use skein_lib::{Duration, Time};
use skein_ui::{Act, NodeId, Role, State};
use temper_client_domain::{
    Action, Address, Event,
    address::{Filter, InboxDetail, NeedKey, TaskNeed},
    pages::{self, needs},
};
use temper_client_view_words::look::PLAYGROUND_RING;
use temper_client_walk_world::web::{Page, Walked};
use temper_engine_domain::Domain;
use temper_engine_domain_forge::{CopyOffer, CopyOfferState, MilestoneOutcome};
use temper_engine_domain_forge_change::Status;
use temper_playground::story;

const PAIR: Tour = Tour {
    title: "Pair on a change",
    request: b"Snap shapes to a grid while dragging",
    way: b"change",
    offer: b"Snap dragged shapes to the grid",
    steps: &["Ask for it", "Accept the offer", "Watch it go", "Landed"],
};
const COMMENTS: Tour = Tour {
    title: "Run a milestone",
    request: b"Add comments to boards",
    way: b"milestone",
    offer: b"Comments on boards",
    steps: &[
        "Ask for it",
        "Accept the offer",
        "Work starts",
        "Side by side",
        "A red",
        "Repaired",
        "A question",
        "Landed",
    ],
};
const GOALS: [&[u8]; 4] = [
    b"Keep comment threads in the board's document",
    b"Pin comments on the canvas",
    b"Mention people by email and webhook",
    b"Resolve comments and keep their history",
];
const PINS_CHANGE: &[u8] = b"Draw comment pins";
const COMMENTS_QUESTION: &[u8] = b"Resolved comments: hide them for everyone, or only for whoever resolved them?";
const RESOLVE: &[u8] = b"Hide them for everyone";
const COMMENTS_BRIEF: &[u8] = b"Comments on boards is complete: all four goals landed on main.";
const GUIDE_TAG: &[u8] = "Playground · scripted model, in-memory forge".as_bytes();
const PROJECT: u32 = 1; // First project in this fresh deployment.

const NEEDS_FILTER: Filter = Filter { project: Some(PROJECT), ..Filter::ALL };
const NEEDS: Address = Address::Inbox { filter: NEEDS_FILTER };
const HOME: Address = Address::Home { project: PROJECT };
// The two arrival changes can each hold the main queue during three serial CI
// jobs of up to 60 s on their updated head, alongside a seven-minute tour.
const COMMENTS_WALK: Duration = Duration::from_secs(2 * 3 * 60 + 7 * 60);

struct Tour {
    title: &'static str,
    request: &'static [u8],
    way: &'static [u8],
    offer: &'static [u8],
    steps: &'static [&'static str],
}

fn find(page: &mut Page<()>, find: &Find) -> NodeId {
    page.wait(find, Some(&Act::Press), BOUND)
        .unwrap_or_else(|why| panic!("{find:?} at {}: {why:?}", String::from_utf8_lossy(&page.address())))
}

fn press(page: &mut Page<()>, name: &[u8]) {
    let node = find(page, &Find::exactly_named(Role::Button, name));
    page.act(node, Act::Press).expect("ordinary button press");
}

pub fn dismiss_arrival(page: &mut Page<()>) {
    press(page, b"Close playground guide");
    assert_eq!(
        TreeFace::new(page.tree()).find(&Find::exactly_named(Role::Dialog, b"This is the playground")),
        Found::Absent
    );
}

pub fn reopen_arrival(page: &mut Page<()>) {
    go(page, Address::Home { project: PROJECT });
    press(page, GUIDE_TAG);
}

fn guide(page: &mut Page<()>, tour: &Tour, number: usize) {
    guide_until(page, tour, number, page.now().saturating_add(BOUND));
}

fn guide_until(page: &mut Page<()>, tour: &Tour, number: usize, deadline: Time) {
    let tag = format!("Playground · {}, {number} of {}", tour.title, tour.steps.len());
    let wanted = Find::exactly_named(Role::Button, tag.as_bytes());
    page.until(deadline, |page| Ok(matches!(TreeFace::new(page.tree()).find(&wanted), Found::Node(_)).then_some(())))
        .unwrap_or_else(|why| {
            let shown = page
                .tree()
                .nodes()
                .iter()
                .filter_map(|row| row.name.as_deref())
                .find(|words| words.starts_with("Playground · ".as_bytes()))
                .map(String::from_utf8_lossy);
            panic!("expected {tag}, got {shown:?} at {} ns: {why:?}", page.now().as_nanos())
        });
    let dialog = page
        .wait(&Find::exactly_named(Role::Dialog, tour.title.as_bytes()), None, BOUND)
        .expect("a reached step opens its tour dialog");
    let nodes = page.tree().nodes();
    let at = nodes.iter().position(|row| row.id == dialog).expect("dialog node");
    let within = &nodes[at..at + skein_lib::usize_of(nodes[at].size)];
    let current = within
        .iter()
        .position(|row| row.role == Role::Item && row.states.as_slice().contains(&State::Current))
        .expect("the guide marks a current step");
    let item = &within[current..current + skein_lib::usize_of(within[current].size)];
    assert!(
        item.iter().any(|row| row.role == (Role::Heading { level: 3 })
            && row.name.as_deref() == Some(tour.steps[number - 1].as_bytes())),
        "{tag}: the current heading is {}",
        tour.steps[number - 1]
    );
}

fn copy_offer(domain: &Domain, chat: u64, tour: &Tour) -> CopyOffer {
    let row = domain.forge().copy(chat).expect("the tour's chat has its own planning copy");
    let mut offers = row
        .offer
        .iter()
        .chain(row.offers.iter().map(|row| &row.offer))
        .filter(|offer| offer.way.as_deref() == Some(tour.way) && offer.title.as_ref() == tour.offer);
    let offer = offers.next().expect("the tour's offered way and title");
    assert!(offers.next().is_none(), "one offer for this tour on this chat");
    offer.clone()
}

fn start(page: &mut Page<()>, tour: &Tour) -> u64 {
    press(page, format!("Start {}", tour.title).as_bytes());
    page.wait_for_playground_ways(BOUND).expect("the service has read the laid project's ways");
    let send = find(page, &Find::exactly_named(Role::Button, b"Send"));
    assert!(
        matches!(
            page.host().event_of(send, Act::Press),
            Some(Event::Act { action: Action::Pages(pages::Act::StartChat) })
        ),
        "the ordinary new-chat Send is ready"
    );
    let composer = page.tree().nodes().iter().find(|row| row.role == Role::TextArea).expect("ordinary composer");
    assert_eq!(composer.value.as_ref().map(|value| value.text.as_ref()), Some(tour.request));
    let tasks = &test_access::core(engine(page.world()).test_engine()).tasks;
    assert!(
        !tasks
            .view_tasks()
            .iter()
            .any(|row| tasks.task(row.number).is_some_and(|task| task.spec.words.as_ref() == tour.request)),
        "Start only prefills; no tour chat exists before Send"
    );
    page.act(send, Act::Press).expect("send the prefilled request");
    guide(page, tour, 1);
    let chat = task(engine(page.world()), tour.request);
    press(page, b"Got it");
    see(page, tour.request);
    guide(page, tour, 2);
    let offer = copy_offer(engine(page.world()), chat, tour);
    assert_eq!(offer.state, CopyOfferState::Standing);
    assert_eq!(offer.goals.len(), if tour.way == b"milestone" { GOALS.len() } else { 0 });
    press(page, b"Got it");
    let region = || Box::new([Target::ExactRole { role: Role::Region, name: b"Offers".as_slice().into() }]);
    page.wait(&Find::text(tour.offer).within(region()), None, BOUND).expect("named offer on the chat");
    let accept = find(page, &Find::exactly_named(Role::Button, b"Accept").within(region()));
    assert!(
        matches!(page.host().event_of(accept, Act::Press), Some(Event::Act { action: Action::Pages(pages::Act::AcceptOffer { offer: shown }) }) if shown == offer.number)
    );
    page.act(accept, Act::Press).expect("accept the tour's offer");
    guide(page, tour, 3);
    let accepted = copy_offer(engine(page.world()), chat, tour);
    assert_eq!(accepted.number, offer.number);
    accepted.state.started().expect("accepted work's task number")
}

#[expect(clippy::disallowed_types, reason = "report native monotonic time separately from the world clock")]
fn timed(page: &mut Page<()>, tour: &Tour, walk: impl FnOnce(&mut Page<()>, u64)) {
    let native = std::time::Instant::now();
    let simulated = page.now();
    let work = start(page, tour);
    walk(page, work);
    eprintln!(
        "{}: {} ns simulated / {:?} native",
        tour.title,
        page.now().saturating_since(simulated).as_nanos(),
        native.elapsed()
    );
}

pub fn pair(page: &mut Page<()>) {
    timed(page, &PAIR, |page, change| {
        press(page, b"Got it");
        guide(page, &PAIR, 4);
        let domain = engine(page.world());
        let home = domain.project_home(PROJECT).expect("project home");
        let main =
            domain.forge().landing_log(home.provider).and_then(|log| log.recent_main.as_ref()).expect("main landings");
        assert_eq!(main.branch, home.landing);
        let landing = main.changes.iter().find(|row| row.task == change).expect("the accepted change landed on main");
        let transport = story::parameters(page.world()).forge;
        let forge = transport.forge.borrow();
        let commit = commit_count(&landing.commit).expect("fake commit id");
        let landed = forge.domain.object(commit).expect("the landed commit in the forge");
        let drag = landed.tree.get(b"client/src/shapes/drag.ts".as_slice()).expect("edited drag source");
        assert!(
            skein_lib::bytes::find(drag, b"=> snap(pointer - offset);").is_some(),
            "main has the reviewer's corner-snapping repair"
        );
    });
}

fn running(domain: &Domain, id: u64) -> bool {
    let tasks = &test_access::core(domain.test_engine()).tasks;
    tasks.task(id).is_some_and(|row| matches!(row.phase, Phase::Active(Active::Running { .. })))
}

pub fn milestone(page: &mut Page<()>) {
    let deadline = page.now().saturating_add(COMMENTS_WALK);
    timed(page, &COMMENTS, |page, milestone| comments(page, milestone, deadline));
}

fn open_dashboard(page: &mut Page<()>) {
    let dashboard = Find::exactly_named(Role::Button, b"Dashboard");
    let button = page
        .until(page.now().saturating_add(BOUND), |page| {
            // Home draws its status headline only after the first status delivery.
            // Before that delivery the mode switch cannot select Dashboard.
            let tree = page.tree();
            if !tree.nodes().iter().any(|row| row.role == (Role::Heading { level: 1 })) {
                return Ok(None);
            }
            let mut face = TreeFace::new(tree);
            match face.find(&dashboard) {
                Found::Node(node) if face.allows(node, &Act::Press) => Ok(Some(node)),
                _ => Ok(None),
            }
        })
        .expect("Home's first status and its Dashboard switch");
    page.act(button, Act::Press).expect("choose Dashboard");
}

fn expand_milestone(page: &mut Page<()>, milestone: u64) {
    let toggle = page
        .until(page.now().saturating_add(BOUND), |page| {
            Ok(page.tree().nodes().iter().filter(|row| row.role == Role::Button).find_map(|row| {
                match page.host().event_of(row.id, Act::Press) {
                    Some(Event::Act {
                        action: Action::Pages(pages::Act::ToggleWorkRow { project: PROJECT, task }),
                    }) if task == milestone => Some(row.id),
                    _ => None,
                }
            }))
        })
        .expect("Dashboard has a disclosure for the accepted milestone");
    page.act(toggle, Act::Press).expect("expand that milestone on Dashboard");
}

fn comments(page: &mut Page<()>, milestone: u64, deadline: Time) {
    let goals = GOALS.map(|title| task(engine(page.world()), title));
    let [_, pins, mentions, resolve] = goals;
    let domain = engine(page.world());
    let tasks = &test_access::core(domain.test_engine()).tasks;
    for id in goals {
        assert_eq!(tasks.task(id).expect("admitted goal").requester, Party::Task(milestone));
    }
    let repository = domain.project_home(PROJECT).expect("project home").provider;
    press(page, b"Got it");
    go(page, HOME);
    open_dashboard(page);
    expand_milestone(page, milestone);
    page.until(page.now().saturating_add(BOUND), |page| {
        let domain = engine(page.world());
        Ok((running(domain, pins) && running(domain, mentions)).then_some(()))
    })
    .expect("these pins and mentions goals overlap in Running");
    guide(page, &COMMENTS, 4);
    press(page, b"Got it");
    see(page, GOALS[1]);
    see(page, GOALS[2]);
    pins_repair(page, pins);
    pins_home(page, pins, deadline);
    go(page, NEEDS);
    let chat = task(engine(page.world()), COMMENTS.request);
    page.wait(&Find::text(COMMENTS_QUESTION), None, BOUND).unwrap_or_else(|why| {
        let domain = engine(page.world());
        let tasks = &test_access::core(domain.test_engine()).tasks;
        let parties = [resolve, milestone, chat]
            .map(|id| (id, tasks.task(id).map(|row| (&row.phase, row.requester, &row.questions, &row.question_lines))));
        panic!(
            "Needs you never showed the question from T{resolve} at {} ns: {why:?}; {parties:?}",
            page.now().as_nanos()
        );
    });
    guide(page, &COMMENTS, 7);
    press(page, b"Got it");
    see(page, QUESTION);
    answer_comments(page, chat, resolve);
    page.until(deadline, |page| {
        let forge = engine(page.world()).forge();
        Ok(forge.milestone(milestone).is_some_and(|row| row.ended.is_some()).then_some(()))
    }).unwrap_or_else(|why| {
        let domain = engine(page.world());
        let tasks = &test_access::core(domain.test_engine()).tasks;
        let phases = goals.map(|task| (task, tasks.task(task).map(|row| &row.phase)));
        panic!("comments milestone T{milestone} did not end after its Needs you answer: {why:?}; goal phases {phases:?}; main queue {:?}", main_queue(domain));
    });
    guide_until(page, &COMMENTS, 8, deadline);
    let domain = engine(page.world());
    let ended =
        domain.forge().milestone(milestone).and_then(|row| row.ended.as_ref()).expect("completed milestone record");
    assert_eq!((ended.outcome, ended.done, ended.failed, ended.closed), (MilestoneOutcome::Complete, 4, 0, 0));
    let main = domain.forge().landing_log(repository).expect("Whiteboard landings");
    for id in goals {
        assert!(
            main.landings
                .iter()
                .any(|row| row.branch.as_ref() == b"main" && row.changes.iter().any(|change| change.goal == Some(id))),
            "goal T{id} has a home landing"
        );
    }
    let transport = story::parameters(page.world()).forge;
    let forge = transport.forge.borrow();
    let api::Answer::Commit(head) = forge
        .domain
        .inspect(&forge.config, REPOSITORY, &api::Read::Branch { branch: b"main".as_slice().into() })
        .expect("main head")
    else {
        panic!("branch commit")
    };
    let landed = forge.domain.object(head).expect("main's object");
    let pins_source = landed.tree.get(b"client/src/canvas/pins.ts".as_slice()).expect("pins source on main");
    let resolved = landed.tree.get(b"client/src/ui/threads.ts".as_slice()).expect("resolved history on main");
    assert!(
        skein_lib::bytes::find(pins_source, b"=> (shape + offset) * zoom;").is_some(),
        "the pins repair is on main"
    );
    assert!(
        skein_lib::bytes::find(resolved, b"policy: string = 'everyone'").is_some(),
        "the selected answer reached main"
    );
}

fn answer_comments(page: &mut Page<()>, chat: u64, resolve: u64) {
    use jig_client::contract::ObjectKey;
    let tasks = &test_access::core(engine(page.world()).test_engine()).tasks;
    let [credit] = tasks.task(resolve).expect("asking goal").questions.as_ref() else {
        panic!("one comments question")
    };
    assert_eq!((credit.answerer, credit.asked), (Party::Person(OWNER), Party::Task(chat)));
    let object = ObjectKey::Question { task: chat, message: credit.number };
    let detail = Address::InboxDetail {
        filter: NEEDS_FILTER,
        detail: InboxDetail::Need(NeedKey::Task { task: chat, at: Some(TaskNeed::Question(credit.number)) }),
    };
    let open = page
        .until(page.now().saturating_add(BOUND), |page| {
            let nodes = page.tree().nodes();
            for (index, row) in nodes.iter().enumerate() {
                if !row.styles.as_slice().contains(&PLAYGROUND_RING) {
                    continue;
                }
                if matches!(
                    page.host().event_of(row.id, Act::Press),
                    Some(Event::Act { action: Action::Pages(pages::Act::Go { address }) }) if address == detail
                ) {
                    return Ok(Some(Some(row.id)));
                }
                for choice in &nodes[index..index + skein_lib::usize_of(row.size)] {
                    if has_comments_choice(page, choice.id, object) {
                        return Ok(Some(None));
                    }
                }
            }
            Ok(None)
        })
        .expect("the guide rings the bound comments question on Needs you");
    if let Some(node) = open {
        page.act(node, Act::Press).expect("open the comments question");
    }
    let choice = find(page, &Find::exactly_named(Role::Button, RESOLVE));
    assert!(has_comments_choice(page, choice, object), "answer the exact Needs you question");
    page.act(choice, Act::Press).expect("answer the comments question from Needs you");
}

fn has_comments_choice(page: &Page<()>, node: NodeId, question: jig_client::contract::ObjectKey) -> bool {
    matches!(page.host().event_of(node, Act::Press), Some(Event::Act {
        action: Action::Pages(pages::Act::Needs(needs::Act::Choose { object, words }))
    }) if object == question && words.as_ref() == RESOLVE)
}

fn pins_repair(page: &mut Page<()>, pins: u64) {
    let (change, failed) = page
        .until(page.now().saturating_add(BOUND), |page| {
            let forge = engine(page.world()).forge();
            Ok(forge.changes().find_map(|(&id, row)| {
                if row.goal != Some(pins) || row.title.as_ref() != PINS_CHANGE {
                    return None;
                }
                assert_ne!(row.base.as_ref(), b"main", "the child change targets the goal's branch");
                forge.change_ci(id).filter(|ci| ci.status == Status::Failed).map(|ci| (id, ci.head))
            }))
        })
        .unwrap_or_else(|why| {
            let forge = engine(page.world()).forge();
            let changes: Vec<_> = forge
                .changes()
                .filter(|(_, row)| row.goal == Some(pins))
                .map(|(&id, row)| (id, String::from_utf8_lossy(&row.title), &row.change.state, forge.change_ci(id)))
                .collect();
            panic!("pins goal T{pins} never showed a failed check on its own change: {why:?}; {changes:?}");
        });
    guide(page, &COMMENTS, 5);
    press(page, b"Got it");
    go(page, Address::Task { task: change });
    page.until(page.now().saturating_add(BOUND), |page| {
        Ok(page.tree().nodes().iter().any(|row| row.styles.as_slice().contains(&PLAYGROUND_RING)).then_some(()))
    })
    .unwrap_or_else(|why| panic!("the red guide step must ring its check on pins change T{change}: {why:?}"));
    page.until(page.now().saturating_add(BOUND), |page| {
        let read = engine(page.world()).forge().change_ci(change);
        Ok(read.filter(|ci| ci.status == Status::Passed && ci.head != failed))
    })
    .unwrap_or_else(|why| panic!("pins change T{change} never passed at a repaired head: {why:?}"));
    guide(page, &COMMENTS, 6);
    press(page, b"Got it");
}

fn pins_home(page: &mut Page<()>, pins: u64, deadline: Time) {
    // The dependency wakes on the goal's home landing, not on its child's green check.
    let repository = engine(page.world()).project_home(PROJECT).expect("project home").provider;
    let closer = page
        .until(page.now().saturating_add(BOUND), |page| {
            Ok(engine(page.world()).forge().changes().find_map(|(&id, row)| {
                (row.goal == Some(pins) && row.title.as_ref() == GOALS[1] && row.base.as_ref() == b"main").then_some(id)
            }))
        })
        .expect("the pins goal sends its own change to main");
    page.until(deadline, |page| {
        let forge = engine(page.world()).forge();
        let landed = forge.landing_log(repository).and_then(|row| row.recent_main.as_ref())
            .is_some_and(|main| main.changes.iter().any(|row| row.task == closer));
        Ok(landed.then_some(()))
    }).unwrap_or_else(|why| {
        let forge = engine(page.world()).forge();
        let train = forge.train_holder(repository, b"main").and_then(|id| forge.landing(id).map(|row| {
            (id, &row.landing.phase, &row.read_hold, &row.gate_hold, &row.waiting)
        }));
        panic!("pins goal T{pins} still waiting for its home change T{closer} at {} ns: {why:?}; main train {train:?}; main queue {:?}",
            page.now().as_nanos(), main_queue(engine(page.world())));
    });
}

fn main_queue(domain: &Domain) -> Vec<(u64, String, bool, &temper_engine_domain_forge_change::State)> {
    let home = domain.project_home(PROJECT).expect("project home");
    domain
        .forge()
        .changes()
        .filter(|(_, row)| {
            row.repository == home.provider
                && row.base == home.landing
                && !matches!(row.change.state, temper_engine_domain_forge_change::State::Landed { .. })
        })
        .map(|(&id, row)| {
            (id, String::from_utf8_lossy(&row.title).into_owned(), row.change.owns_turn, &row.change.state)
        })
        .collect()
}

pub fn read_complete(page: &mut Page<()>) {
    press(page, b"Look around");
    go(page, NEEDS);
    see(page, QUESTION);
    assert_eq!(TreeFace::new(page.tree()).find(&Find::exactly_named(Role::Button, RESOLVE)), Found::Absent);
    go(page, Address::Home { project: PROJECT });
    let current = page
        .until(page.now().saturating_add(BOUND), |page| {
            let mut face = TreeFace::new(page.tree());
            if matches!(face.find(&Find::text(COMMENTS_BRIEF)), Found::Node(_)) {
                return Ok(Some(true));
            }
            Ok(matches!(face.find(&Find::text(BRIEF)), Found::Node(_)).then_some(false))
        })
        .expect("Home shows its saved brief");
    if !current {
        press(page, b"Dashboard");
        // Refresh opens a brief dated after the person's Dashboard read.
        let mut reader = Person::new(Box::new([Step::Pause { span: Duration::from_secs(1) }]));
        assert_eq!(page.walk(&mut reader, BOUND), Walked::Done);
        press(page, b"Brief");
        press(page, b"Refresh");
        see(page, COMMENTS_BRIEF);
    }
    let saved = engine(page.world())
        .forge()
        .person_brief(OWNER, PROJECT)
        .and_then(|row| row.brief.as_ref())
        .expect("the completed brief is kept");
    assert!(saved.points.iter().any(|point| point.as_ref() == COMMENTS_BRIEF));
}
