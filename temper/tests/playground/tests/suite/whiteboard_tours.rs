//! The two Whiteboard tours through the web host (temper/docs/design/playground.md, 9).
use super::{
    Arrived, BOUND, BRIEF, OWNER, QUESTION, REPOSITORY, engine, find_task, go, open_arrival_card, press, see, task,
};
use jig_domain_core::{
    tasks::{Active, ExecutorPart, Party, PersonAddress, Phase},
    test_access,
};
use skein_fake_forge_domain::{api, commit_count};
use skein_fake_person::{Face, Find, Found, Target, TreeFace};
use skein_lib::{Duration, Time, Wall};
use skein_ui::{Act, NodeId, Role, State};
use std::{cell::RefCell, rc::Rc};
use temper_client_domain::{
    Action, Address, Event, PlaygroundAct,
    pages::{self, needs},
};
use temper_client_view_words::look;
use temper_client_walk_world::web::Page;
use temper_engine_domain::Domain;
use temper_engine_domain_forge::{CopyOffer, CopyOfferState, MilestoneOutcome};
use temper_engine_domain_forge_change::Status;
use temper_playground::story;

const PAIR: Tour = Tour {
    name: b"pair",
    title: "Pair on a change",
    request: b"Snap shapes to a grid while dragging",
    way: b"change",
    offer: b"Snap dragged shapes to the grid",
    steps: &["Ask for it", "Accept the offer", "Watch it go", "Landed"],
};
const COMMENTS: Tour = Tour {
    name: b"milestone",
    title: "Run a milestone",
    request: b"Add comments to boards",
    way: b"milestone",
    offer: b"Comments on boards",
    steps: &[
        "Ask for it",
        "Accept the offer",
        "Work starts",
        "Side by side",
        "A check fails",
        "Repaired",
        "A question",
        "Answered",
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
const GUIDE_HEAD: &[u8] = b"Playground: scripted model, in-memory forge. About the playground";
const GUIDE: &[u8] = b"This is the playground";
const SEND: &[u8] = b"Send it in a new chat";
const PROJECT: u32 = 1; // First project in this fresh deployment.

const HOME: Address = Address::Home { project: PROJECT };
// The walk's timeout includes the arrival changes, navigation and the
// milestone's completion report. The timing check stops at the last landing.
const COMMENTS_WALK: Duration = Duration::from_secs(2 * 3 * 60 + 7 * 60);
const COMMENTS_TARGET: Duration = Duration::from_secs(150);
const COMMENTS_TOLERANCE: Duration = Duration::from_secs(30);

struct Tour {
    name: &'static [u8],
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

pub fn dismiss_arrival(page: &mut Page<()>) {
    press(page, Role::Button, b"Close playground guide");
    assert_eq!(TreeFace::new(page.tree()).find(&Find::exactly_named(Role::Dialog, GUIDE)), Found::Absent);
}

pub fn reopen_arrival(page: &mut Page<()>) {
    go(page, HOME);
    press(page, Role::Button, GUIDE_HEAD);
}

fn within(find: Find, role: Role, name: &[u8]) -> Find {
    find.within(Box::new([Target::ExactRole { role, name: name.into() }]))
}

fn timeline(page: &mut Page<()>, tour: &Tour, number: usize, style: skein_ui::Style) {
    timeline_until(page, tour, number, style, page.now().saturating_add(BOUND));
}

fn timeline_until(page: &mut Page<()>, tour: &Tour, number: usize, style: skein_ui::Style, deadline: Time) {
    let count = if number == tour.steps.len() { "Done".into() } else { format!("{number} of {}", tour.steps.len()) };
    page.until(deadline, |page| {
        let nodes = page.tree().nodes();
        let region =
            nodes.iter().position(|row| row.role == Role::Region && row.name.as_deref() == Some(tour.title.as_bytes()));
        let Some(at) = region else { return Ok(None) };
        let area = &nodes[at..at + skein_lib::usize_of(nodes[at].size)];
        if !area.iter().any(|row| {
            row.styles.as_slice().contains(&look::PLAYGROUND_TOUR_COUNT)
                && row.text.as_slice().iter().any(|run| run.text.as_ref() == count.as_bytes())
        }) {
            return Ok(None);
        }
        let current =
            area.iter().position(|row| row.role == Role::Item && row.states.as_slice().contains(&State::Current));
        let Some(at) = current else { return Ok(None) };
        let item = &area[at..at + skein_lib::usize_of(area[at].size)];
        let shown = item[0].styles.as_slice().contains(&style)
            && item.iter().any(|row| {
                row.role == (Role::Heading { level: 3 })
                    && row.name.as_deref() == Some(tour.steps[number - 1].as_bytes())
            });
        if shown && style == look::PLAYGROUND_YOURS {
            assert!(
                item.get(1).is_some_and(|node| node.styles.as_slice().contains(&look::PLAYGROUND_NODE)),
                "the current person's move has its ringed marker"
            );
        }
        Ok(shown.then_some(()))
    })
    .unwrap_or_else(|why| {
        panic!("{}: {} ({count}) at {} ns: {why:?}", tour.title, tour.steps[number - 1], page.now().as_nanos())
    });
    assert_eq!(TreeFace::new(page.tree()).find(&Find::exactly_named(Role::Dialog, GUIDE)), Found::Absent);
}

fn take(page: &mut Page<()>, tour: &Tour, name: &[u8]) -> Wall {
    let node = find(page, &within(Find::exactly_named(Role::Button, name), Role::Region, tour.title.as_bytes()));
    assert!(matches!(page.host().event_of(node, Act::Press), Some(Event::Act {
        action: Action::Playground(PlaygroundAct::TakeTourStep { name: shown, revision }),
    }) if shown.as_ref() == tour.name && revision.is_some() == (name != SEND)));
    let at = page.world().wall();
    page.act(node, Act::Press).expect("take the shown tour step");
    at
}

fn destination(page: &mut Page<()>, tour: &Tour, label: &[u8], to: &Address) {
    let node = find(page, &within(Find::exactly_named(Role::Link, label), Role::Region, tour.title.as_bytes()));
    assert!(
        matches!(page.host().event_of(node, Act::Press), Some(Event::Act {
        action: Action::Pages(pages::Act::Go { address }),
    }) if &address == to),
        "the timeline links to the bound destination {to:?}"
    );
    page.act(node, Act::Press).expect("follow the timeline's navigation button");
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

#[derive(Clone, Copy)]
struct Started {
    work: u64,
    sent: Wall,
}

fn start(page: &mut Page<()>, tour: &Tour) -> Started {
    let selection = Find::exactly_named(Role::Button, format!("Start {}", tour.title).as_bytes());
    let scope = if matches!(TreeFace::new(page.tree()).find(&Find::exactly_named(Role::Dialog, GUIDE)), Found::Node(_))
    {
        within(selection, Role::Dialog, GUIDE)
    } else {
        within(selection, Role::List, b"Next")
    };
    let select = find(page, &scope);
    page.act(select, Act::Press).expect("select the unused tour");
    timeline(page, tour, 1, look::PLAYGROUND_YOURS);
    let draft = Find::exactly_named(Role::TextArea, b"What do you want done?");
    assert_eq!(TreeFace::new(page.tree()).find(&draft), Found::Absent, "selection opens no draft");
    let tasks = &test_access::core(engine(page.world()).test_engine()).tasks;
    assert!(
        !tasks
            .view_tasks()
            .iter()
            .any(|row| tasks.task(row.number).is_some_and(|task| task.spec.words.as_ref() == tour.request)),
        "selection sends nothing"
    );
    page.wait_for_playground_ways(BOUND).expect("the service has read the laid project's ways");
    let sent = take(page, tour, SEND);
    timeline(page, tour, 2, look::PLAYGROUND_WORKING);
    let chat = task(engine(page.world()), tour.request);
    page.wait(&within(Find::text(tour.request), Role::Log, b"Conversation"), None, BOUND)
        .expect("the timeline sends its exact request into the opened chat");
    timeline(page, tour, 2, look::PLAYGROUND_YOURS);
    let offer = copy_offer(engine(page.world()), chat, tour);
    assert_eq!(offer.state, CopyOfferState::Standing);
    assert_eq!(offer.goals.len(), if tour.way == b"milestone" { GOALS.len() } else { 0 });
    page.wait(&within(Find::text(tour.offer), Role::Region, b"Offers"), None, BOUND).expect("named offer on the chat");
    take(page, tour, b"Accept the offer");
    timeline(page, tour, 3, look::PLAYGROUND_LIVE);
    page.wait(&within(Find::text(tour.request), Role::Log, b"Conversation"), None, BOUND)
        .expect("acceptance stays on the offer’s chat");
    let accepted = copy_offer(engine(page.world()), chat, tour);
    assert_eq!(accepted.number, offer.number);
    Started { work: accepted.state.started().expect("accepted work's task number"), sent }
}

#[expect(clippy::disallowed_types, reason = "report native monotonic time separately from the world clock")]
fn timed(page: &mut Page<()>, tour: &Tour, walk: impl FnOnce(&mut Page<()>, Started)) -> u64 {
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
    work.work
}

pub fn pair(page: &mut Page<()>) {
    timed(page, &PAIR, |page, Started { work: change, .. }| {
        timeline(page, &PAIR, 4, look::PLAYGROUND_FINISHED);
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
        drop(forge);
        destination(page, &PAIR, b"Open the change", &Address::Work { task: change });
    });
}

fn running(domain: &Domain, id: u64) -> bool {
    let tasks = &test_access::core(domain.test_engine()).tasks;
    tasks.task(id).is_some_and(|row| matches!(row.phase, Phase::Active(Active::Running { .. })))
}

// Sample just before clock advances, when the engine has handled its ready work.
// Neither an in-flight check nor an idle goal waiting for it is a running task.
#[derive(Default)]
struct Pace {
    changes: Vec<(u64, bool)>,
    chat: Option<u64>,
    milestone: Option<u64>,
}

impl Pace {
    fn observe(&mut self, now: Wall, domain: &Domain) {
        if self.chat.is_none() {
            self.chat = find_task(domain, COMMENTS.request);
        }
        if self.milestone.is_none() {
            self.milestone = find_task(domain, COMMENTS.offer);
        }
        let tasks = &test_access::core(domain.test_engine()).tasks;
        let live = self.chat.is_some()
            && tasks.view_tasks().iter().any(|row| {
                if !running(domain, row.number) {
                    return false;
                }
                let mut task = row.number;
                loop {
                    if Some(task) == self.chat || Some(task) == self.milestone {
                        return true;
                    }
                    let Some(Party::Task(parent)) = tasks.task(task).map(|row| row.requester) else { return false };
                    task = parent;
                }
            });
        let at = now.as_nanos();
        if self.changes.last().is_none_or(|&(_, was)| was != live) {
            self.changes.push((at, live));
        }
    }

    fn summary(&self, sent: Wall, last: u64, waiting: Wall, answered: Wall) -> (u64, u64) {
        let start = sent.as_nanos();
        let end = start + last;
        let waiting = waiting.as_nanos();
        let answered = answered.as_nanos();
        let mut running = 0;
        let mut longest = 0;
        let mut idle = 0;
        let mut after = start;
        let mut was_live = false;
        for (at, live) in self.changes.iter().copied().chain([(end, false)]) {
            let to = at.clamp(start, end);
            let paused = to.min(answered).saturating_sub(after.max(waiting));
            let elapsed = to - after - paused;
            if was_live {
                running += elapsed;
                idle = 0;
            } else {
                idle += elapsed;
                longest = longest.max(idle);
            }
            after = to;
            was_live = live;
            if to == end {
                break;
            }
        }
        (running, longest)
    }
}

pub fn milestone(page: &mut Page<()>) -> u64 {
    let deadline = page.now().saturating_add(COMMENTS_WALK);
    let timing = Rc::new(RefCell::new(Pace::default()));
    let samples = Rc::clone(&timing);
    page.observe_wait(move |world| samples.borrow_mut().observe(world.wall(), engine(world)));
    let work = timed(page, &COMMENTS, |page, started| comments(page, started, deadline, &timing));
    page.clear_wait_observer();
    work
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

fn comments(page: &mut Page<()>, Started { work: milestone, sent }: Started, deadline: Time, timing: &RefCell<Pace>) {
    let goals = GOALS.map(|title| task(engine(page.world()), title));
    let [_, pins, mentions, resolve] = goals;
    let domain = engine(page.world());
    let tasks = &test_access::core(domain.test_engine()).tasks;
    for id in goals {
        assert_eq!(tasks.task(id).expect("admitted goal").requester, Party::Task(milestone));
    }
    let repository = domain.project_home(PROJECT).expect("project home").provider;
    destination(page, &COMMENTS, b"Open the milestone", &Address::Work { task: milestone });
    see(page, COMMENTS.offer);
    see(page, GOALS[0]);
    destination(page, &COMMENTS, b"Follow it on Home", &HOME);
    expand_milestone(page, milestone);
    page.until(page.now().saturating_add(BOUND), |page| {
        let domain = engine(page.world());
        Ok((running(domain, pins) && running(domain, mentions)).then_some(()))
    })
    .expect("these pins and mentions goals overlap in Running");
    timeline(page, &COMMENTS, 4, look::PLAYGROUND_LIVE);
    see(page, GOALS[1]);
    see(page, GOALS[2]);
    destination(page, &COMMENTS, b"Open the milestone", &Address::Work { task: milestone });
    pins_repair(page, pins, milestone);
    pins_home(page, pins, deadline);
    let chat = task(engine(page.world()), COMMENTS.request);
    timeline(page, &COMMENTS, 7, look::PLAYGROUND_YOURS);
    let waiting = page.world().wall();
    page.wait(&within(Find::text(COMMENTS_QUESTION), Role::Region, COMMENTS.title.as_bytes()), None, BOUND)
        .expect("the visible question is quoted on the timeline");
    let answered = answer_comments(page, chat, resolve, milestone);
    page.until(deadline, |page| {
        let forge = engine(page.world()).forge();
        Ok(forge.milestone(milestone).is_some_and(|row| row.ended.is_some()).then_some(()))
    }).unwrap_or_else(|why| {
        let domain = engine(page.world());
        let tasks = &test_access::core(domain.test_engine()).tasks;
        let phases = goals.map(|task| (task, tasks.task(task).map(|row| &row.phase)));
        panic!("comments milestone T{milestone} did not end after its Needs you answer: {why:?}; goal phases {phases:?}; main queue {:?}", main_queue(domain));
    });
    timeline_until(page, &COMMENTS, 9, look::PLAYGROUND_FINISHED, deadline);
    let domain = engine(page.world());
    let ended =
        domain.forge().milestone(milestone).and_then(|row| row.ended.as_ref()).expect("completed milestone record");
    assert_eq!((ended.outcome, ended.done, ended.failed, ended.closed), (MilestoneOutcome::Complete, 4, 0, 0));
    let main = domain.forge().landing_log(repository).expect("Whiteboard landings");
    let landed = goals.map(|id| {
        main.landings
            .iter()
            .filter(|row| row.branch.as_ref() == b"main" && row.changes.iter().any(|change| change.goal == Some(id)))
            .map(|row| row.at.as_nanos().checked_sub(sent.as_nanos()).expect("each landing follows Send"))
            .max()
            .unwrap_or_else(|| panic!("goal T{id} has no home landing"))
    });
    let last = landed.into_iter().max().expect("four goal landings");
    let answer_time = answered.as_nanos().checked_sub(waiting.as_nanos()).expect("answer follows the question");
    let elapsed = last.checked_sub(answer_time).expect("the final landing follows the answer");
    let (running, longest_idle) = timing.borrow().summary(sent, last, waiting, answered);
    eprintln!(
        "Milestone Send to last landing, excluding time to answer: {elapsed} ns; \
         running: {running} ns; longest idle: {longest_idle} ns; \
         per-goal landing offsets from Send: {landed:?} ns; answer wait: {answer_time} ns"
    );
    assert!(
        elapsed.abs_diff(COMMENTS_TARGET.as_nanos()) <= COMMENTS_TOLERANCE.as_nanos(),
        "milestone runs about 150 s from Send to the last landing, excluding time to answer: {elapsed} ns; \
         question at {} ns; landings since Send: {:?}",
        waiting.as_nanos().checked_sub(sent.as_nanos()).expect("question follows Send"),
        main.landings
            .iter()
            .filter_map(|row| row.at.as_nanos().checked_sub(sent.as_nanos()).map(|offset| (
                offset,
                String::from_utf8_lossy(&row.branch),
                row.changes.iter().map(|change| String::from_utf8_lossy(&change.title)).collect::<Vec<_>>(),
            )))
            .collect::<Vec<_>>()
    );
    assert!(running * 3 >= elapsed * 2, "running for {running} of {elapsed} ns, wanted at least two thirds");
    assert!(
        longest_idle <= Duration::from_secs(12).as_nanos(),
        "idle for {longest_idle} ns, wanted about 10 s at most"
    );
    assert_comments_on_main(page);
}

fn assert_comments_on_main(page: &Page<()>) {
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

fn answer_comments(page: &mut Page<()>, chat: u64, resolve: u64, milestone: u64) -> Wall {
    use jig_client::contract::ObjectKey;
    let tasks = &test_access::core(engine(page.world()).test_engine()).tasks;
    let [credit] = tasks.task(resolve).expect("asking goal").questions.as_ref() else {
        panic!("one comments question")
    };
    assert_eq!(credit.asked, Party::Task(chat));
    let question = credit.number;
    take(page, &COMMENTS, b"Answer on Needs you");
    see(page, b"This goal always asks you");
    for (name, expected) in [(GOALS[3], resolve), (COMMENTS.offer, milestone)] {
        let link = find(
            page,
            &Find::exactly_named(Role::Link, name)
                .within(Box::new([Target::Role { role: Role::Main, name: Box::default() }])),
        );
        assert!(
            matches!(page.host().event_of(link, Act::Press), Some(Event::Act {
            action: Action::Pages(pages::Act::Go { address: Address::Work { task } }),
        }) if task == expected),
            "the From fact leads to T{expected}'s Work page"
        );
    }
    let choice = find(page, &Find::exactly_named(Role::Button, RESOLVE));
    let Some(Event::Act { action: Action::Pages(pages::Act::Needs(needs::Act::Choose { object, words })) }) =
        page.host().event_of(choice, Act::Press)
    else {
        panic!("the ordinary Needs you choice")
    };
    assert_eq!(words.as_ref(), RESOLVE);
    let domain = engine(page.world());
    let tasks = &test_access::core(domain.test_engine()).tasks;
    let [credit] = tasks.task(resolve).expect("asking goal").questions.as_ref() else {
        panic!("one comments question")
    };
    assert_eq!((credit.number, credit.asked), (question, Party::Task(chat)));
    let cards = domain.forge().chat_cards(chat);
    let judgment = cards
        .iter()
        .find(|row| (row.asker, row.question) == (resolve, question))
        .expect("the chat's person task for the tour question");
    assert_eq!(object, ObjectKey::PersonTask(judgment.card));
    let nodes = page.tree().nodes();
    let at = nodes.iter().position(|row| row.styles.as_slice().contains(&look::NEED_BOX)).expect("Needs you detail");
    let detail = &nodes[at..at + skein_lib::usize_of(nodes[at].size)];
    assert!(detail.iter().any(|row| row.id == choice), "the focused card contains that person task's choice");
    let card = tasks.task(judgment.card).expect("the person's task");
    assert_eq!(card.requester, Party::Task(chat));
    let ExecutorPart::Person(person) = &card.part else { panic!("a person's Needs you card") };
    assert_eq!(person.address, PersonAddress::Person(OWNER));
    let at = page.world().wall();
    let card = judgment.card;
    page.act(choice, Act::Press).expect("answer the comments question from Needs you");
    timeline(page, &COMMENTS, 8, look::PLAYGROUND_LIVE);
    page.wait(
        &within(
            Find::text(b"Your answer is in. The goal goes on with it, and the milestone lands when it is done."),
            Role::Region,
            COMMENTS.title.as_bytes(),
        ),
        None,
        BOUND,
    )
    .expect("the timeline moves on from the question while work continues");
    let passed =
        find(page, &within(Find::exactly_named(Role::Link, b"A question"), Role::Region, COMMENTS.title.as_bytes()));
    assert!(
        matches!(page.host().event_of(passed, Act::Press), Some(Event::Act {
        action: Action::Pages(pages::Act::Go { address: Address::InboxDetail {
            detail: temper_client_domain::address::InboxDetail::Need(temper_client_domain::address::NeedKey::Task {
                task, at: Some(temper_client_domain::address::TaskNeed::PersonTask),
            }), ..
        } }),
    }) if task == card),
        "the passed question links back to the exact answered card"
    );
    at
}

fn pins_repair(page: &mut Page<()>, pins: u64, milestone: u64) {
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
    timeline(page, &COMMENTS, 5, look::PLAYGROUND_LIVE);
    go(page, Address::Task { task: change });
    see(page, PINS_CHANGE);
    page.until(page.now().saturating_add(BOUND), |page| {
        let read = engine(page.world()).forge().change_ci(change);
        Ok(read.filter(|ci| ci.status == Status::Passed && ci.head != failed))
    })
    .unwrap_or_else(|why| panic!("pins change T{change} never passed at a repaired head: {why:?}"));
    timeline(page, &COMMENTS, 6, look::PLAYGROUND_LIVE);
    destination(page, &COMMENTS, b"Open the milestone", &Address::Work { task: milestone });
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

pub fn read_fresh_panel(page: &mut Page<()>) {
    timeline(page, &PAIR, 1, look::PLAYGROUND_YOURS);
    find(page, &within(Find::exactly_named(Role::Button, SEND), Role::Region, PAIR.title.as_bytes()));
}

pub fn read_complete(page: &mut Page<()>, arrival: &Arrived, milestone: u64) {
    find(page, &Find::exactly_named(Role::Button, GUIDE_HEAD));
    assert_eq!(TreeFace::new(page.tree()).find(&Find::exactly_named(Role::List, b"Next")), Found::Absent);
    go(page, Address::NewChat);
    page.until(page.now().saturating_add(BOUND), |page| {
        Ok(page
            .tree()
            .nodes()
            .iter()
            .any(|node| {
                node.role == Role::Disclosure
                    && node.name.as_deref() == Some(b"Model")
                    && node.description.as_deref() == Some(b"Scripted model")
            })
            .then_some(()))
    })
    .expect("the composer still offers the scripted model after both tours");
    find(page, &Find::exactly_named(Role::Button, GUIDE_HEAD));
    assert_eq!(
        TreeFace::new(page.tree()).find(&Find::text(b"Agents need an LLM account to run.")),
        Found::Absent,
        "the scripted account still serves new chats after both tours"
    );
    open_arrival_card(page, arrival.project, arrival.card);
    see(page, QUESTION);
    assert_eq!(TreeFace::new(page.tree()).find(&Find::exactly_named(Role::Button, RESOLVE)), Found::Absent);
    go(page, Address::Home { project: PROJECT });
    find(page, &Find::exactly_named(Role::Link, b"Exit playground"));
    let landed = Target::Role { role: Role::Region, name: "Landed, last 24 h · ".as_bytes().into() };
    let link = find(page, &Find::exactly_named(Role::Link, COMMENTS.offer).within(Box::new([landed])));
    assert!(
        matches!(page.host().event_of(link, Act::Press), Some(Event::Act {
            action: Action::Pages(pages::Act::Go { address: Address::Work { task } }),
        }) if task == milestone),
        "Home's Dashboard links its landed row to the completed milestone"
    );
    let mut face = TreeFace::new(page.tree());
    for point in [BRIEF, COMMENTS_BRIEF] {
        assert_eq!(face.find(&Find::text(point)), Found::Absent);
    }
}
