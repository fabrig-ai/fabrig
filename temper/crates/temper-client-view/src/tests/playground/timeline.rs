//! The authored story, the ordinary playground read and the panel that reads it.
#![expect(clippy::disallowed_methods, reason = "the fixture inspects semantic descendants and their links")]
use super::{ARRIVAL, CLOSE, HOME, START_MILESTONE, START_PAIR, button, children, f, look, step, styled, subtree};
use jig_client::{Readout, Up, contract as c};
use skein_fake_person::{Face, Find, Found, Target, TreeFace};
use skein_lib::{Duration, Env, List, Queue, Time, Wall};
use skein_ui::{Act as Press, Role, State, Style};
use temper_client_domain::{Action, Address, Domain, Event, Place, PlaygroundAct, Request, address, pages::Act};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_domain_forge_vocabulary::{
    Playground, PlaygroundState,
    playground_story::{TourFocus, TourProgress, TourQuestion, TourReached},
};
use temper_engine_service_vocabulary::{family::playground_answer, settings::Demo};

const CHAT: u64 = 212;
const WORK: u64 = 213;
const GOAL: u64 = 217;
const QUESTION: u64 = 4;
const OFFER: u32 = 9;
const SINCE: u64 = 2_500_000_000;

struct Story {
    root: Domain,
    forges: skein_lib::Token,
    revision: u32,
    demo: Demo,
    progress: [TourProgress; 2],
}

impl Story {
    fn open(at: Address) -> Self {
        let (root, _, _, _, _, forges) = f::root_at_with_forges(
            at,
            &f::domain_limits(),
            b"Whiteboard",
            Some((f::PROJECT, true, w::PlaygroundState::Running)),
            None,
            Some(List::with_capacity(0)),
        );
        let story = temper_fake::whiteboard::load().expect("Whiteboard story").story().clone();
        let demo = Demo { story, provider: 17, key_file: Box::default(), cues: Box::default() };
        let mut world = Self { root, forges: forges.unwrap(), revision: 0, demo, progress: Default::default() };
        world.read();
        world
    }

    fn facts(&self) -> w::PlaygroundAnswer {
        let row =
            Playground { state: PlaygroundState::Running, forge: f::FORGE, project: Some(f::PROJECT), account: None };
        let facts = playground_answer(&row, &self.demo, &self.progress, &w::CEILINGS).unwrap();
        wire::decode_playground_answer(&facts, &w::CEILINGS).unwrap()
    }

    fn read(&mut self) {
        self.deliver(&self.facts());
    }

    fn deliver(&mut self, facts: &w::PlaygroundAnswer) {
        self.revision = self.revision.checked_add(1).unwrap();
        f::playground::refresh(&mut self.root, &f::domain_limits(), self.forges, self.revision, facts);
    }

    fn reach(&mut self, tour: usize, step: u8, focus: Option<TourFocus>, chat: Option<u64>, work: Option<u64>) {
        self.set_reached(tour, step, focus, chat, work);
        self.read();
    }

    fn set_reached(&mut self, tour: usize, step: u8, focus: Option<TourFocus>, chat: Option<u64>, work: Option<u64>) {
        self.progress[tour] = TourProgress {
            started: true,
            reached: Some(TourReached {
                step,
                focus,
                revision: self.revision.checked_add(1).unwrap(),
                since: Some(Wall::from_nanos(SINCE)),
            }),
            chat,
            work,
            answered_question: self.progress[tour].answered_question,
        };
    }

    fn go(&mut self, address: Address) {
        step(&mut self.root, Event::Went { place: Place::Address(address) });
    }

    fn press(&mut self, view: &mut crate::View, name: &[u8]) -> Queue<Request> {
        let action = button(view, name);
        step(&mut self.root, Event::Act { action })
    }
}

fn assert_current(view: &crate::View, n: usize, kind: Style, title: &[u8], count: &[u8]) {
    let tree = view.tree();
    let rows = children(styled(tree, look::PLAYGROUND_STEPS));
    assert!(styled(tree, look::PLAYGROUND_STEPS)[0].ordered.is_some());
    assert_eq!(f::nodes_text(styled(tree, look::PLAYGROUND_TOUR_COUNT)).as_ref(), count);
    for (i, row) in rows.iter().enumerate() {
        let style = match i.checked_add(1).unwrap().cmp(&n) {
            core::cmp::Ordering::Less => look::PLAYGROUND_DONE,
            core::cmp::Ordering::Equal => kind,
            core::cmp::Ordering::Greater => look::PLAYGROUND_AHEAD,
        };
        assert_eq!(row.styles.as_slice(), [style]);
        assert_eq!(row.states.as_slice().contains(&State::Current), i.checked_add(1).unwrap() == n);
    }
    let row = subtree(tree, rows[n.checked_sub(1).unwrap()]);
    assert!(row.iter().any(|node| node.role == (Role::Heading { level: 3 }) && node.name.as_deref() == Some(title)));
}

fn in_panel(view: &crate::View, role: Role, name: &[u8]) -> skein_ui::NodeId {
    styled(view.tree(), look::PLAYGROUND_PANEL)
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name))
        .expect("the named panel part")
        .id
}

fn link(view: &mut crate::View, name: &[u8], address: Address) {
    let node = in_panel(view, Role::Link, name);
    assert_eq!(crate::act(view, node, Press::Press), Some(Action::Pages(Act::Go { address })));
}

fn write_in(out: &Queue<Request>) -> Option<(skein_lib::Token, w::Request)> {
    use jig_client::{Ask, Down, UnlinkedRequest};
    let mut write = None;
    for request in out {
        if let Request::Unlinked {
            request: UnlinkedRequest::Down { down: Down::Send { attempt, request: Ask::Family { record, .. }, .. } },
        } = request
        {
            let parsed = wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap();
            assert!(write.replace((*attempt, parsed.request)).is_none());
        }
    }
    write
}

fn send_pair(story: &mut Story, view: &mut crate::View) {
    use jig_client::{Answered, Family, Up};
    let request = b"Snap shapes to a grid while dragging";
    let sent = story.press(view, b"Send it in a new chat");
    let (arm, sending) = write_in(&sent).expect("one keyed arm");
    assert_eq!(sending, w::Request::StartTour(w::StartTour { project: f::PROJECT, name: b"pair".as_slice().into() }));
    f::build(view, &story.root);
    let control = in_panel(view, Role::Button, b"Send it in a new chat");
    assert!(view.tree().disabled(control));
    let start = super::up(
        &mut story.root,
        Up::Answer {
            attempt: arm,
            envelope: skein_lib::RequestEnvelope::Final,
            why: None,
            answer: Some(Answered::Family(Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::answer(&w::Answer { outcome: w::Outcome::TourStarted }),
            })),
        },
    );
    let (start, w::Request::StartChat(chat)) = write_in(&start).expect("ordinary copy start") else {
        panic!("start a copy")
    };
    assert_eq!((chat.project, chat.words.as_ref()), (f::PROJECT, request.as_slice()));
    let opened = super::up(
        &mut story.root,
        Up::Answer {
            attempt: start,
            envelope: skein_lib::RequestEnvelope::Final,
            why: None,
            answer: Some(Answered::Family(Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: wire::answer(&w::Answer {
                    outcome: w::Outcome::Started(w::Started {
                        task: CHAT,
                        way: b"chat".as_slice().into(),
                        source: b"stock".as_slice().into(),
                        ignored: List::uncapped(),
                    }),
                }),
            })),
        },
    );
    assert!(opened.iter().any(|request| {
        if let Request::Show { address: Address::Chat { task }, .. } = request { *task == CHAT } else { false }
    }));
}

#[test]
fn pair_read_projects_send_wait_offer_live_and_landing() {
    let mut story = Story::open(HOME);
    let mut view = f::browser_page_view(&story.root);
    assert_eq!(skein_ui::outline::check(view.tree()), None);
    assert_current(&view, 1, look::PLAYGROUND_YOURS, b"Ask for it", b"1 of 4");
    in_panel(&view, Role::Quote, b"Snap shapes to a grid while dragging");
    assert_eq!(
        button(&mut view, b"Send it in a new chat"),
        Action::Playground(PlaygroundAct::TakeTourStep { name: b"pair".as_slice().into(), revision: None })
    );
    story.press(&mut view, START_PAIR);
    f::build(&mut view, &story.root);
    assert!(f::find(view.tree(), Role::Dialog, ARRIVAL).is_none());
    assert_eq!(story.root.pages().address(), &HOME);
    assert!(!story.root.playground_panel_tour().unwrap().started);
    let mut face = TreeFace::new(view.tree());
    let request = Find::text(b"Snap shapes to a grid while dragging");
    let Found::Node(_) = face.find(&request) else { panic!("the request is already in the timeline") };
    let in_conversation =
        request.within(Box::new([Target::ExactRole { role: Role::Log, name: b"Conversation".as_slice().into() }]));
    assert_eq!(face.find(&in_conversation), Found::Absent, "the preview is not a sent message");
    send_pair(&mut story, &mut view);

    story.reach(0, 1, None, Some(CHAT), None);
    story.go(Address::Chat { task: CHAT });
    f::build(&mut view, &story.root);
    assert_current(&view, 2, look::PLAYGROUND_WORKING, b"Accept the offer", b"2 of 4");
    in_panel(&view, Role::Paragraph, b"The agent is reading the drag and grid code, to offer a change.");
    assert!(f::find(view.tree(), Role::Button, b"Accept the offer").is_none());
    link(&mut view, b"Ask for it", Address::Chat { task: CHAT });
    assert_eq!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_HERE)).as_ref(), b"This chat");
    assert_eq!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_TERM)).as_ref(), b"temper: the Chats tab");

    story.reach(0, 2, Some(TourFocus::Offer { chat: CHAT, offer: OFFER }), Some(CHAT), None);
    story.go(HOME);
    f::build(&mut view, &story.root);
    assert_current(&view, 2, look::PLAYGROUND_YOURS, b"Accept the offer", b"2 of 4");
    assert_eq!(
        button(&mut view, b"Accept the offer"),
        Action::Playground(PlaygroundAct::TakeTourStep {
            name: b"pair".as_slice().into(),
            revision: Some(story.revision),
        })
    );

    story.reach(0, 3, Some(TourFocus::ChatWork { task: WORK }), Some(CHAT), Some(WORK));
    story.go(Address::Chat { task: CHAT });
    let clock = Wall::from_nanos(SINCE + 40_000_000_000);
    crate::build(&mut view, &story.root, clock, &mut Queue::uncapped());
    assert_current(&view, 3, look::PLAYGROUND_LIVE, b"Watch it go", b"3 of 4");
    assert_eq!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_ELAPSED)).as_ref(), b"40 s");
    assert_eq!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_HERE)).as_ref(), b"This chat");
    assert!(f::find(view.tree(), Role::Link, b"This chat").is_none());
    link(&mut view, b"Follow it on Home", HOME);
    assert_eq!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_TERM)).as_ref(), b"temper: the Status tab");
    let next = Wall::from_nanos(SINCE + 41_000_000_000);
    assert_eq!(view.next_change(), Some(next));
    assert!(view.needs_build(&story.root, next));
    crate::build(&mut view, &story.root, next, &mut Queue::uncapped());
    assert_eq!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_ELAPSED)).as_ref(), b"41 s");
    assert!(f::find(view.tree(), Role::Dialog, ARRIVAL).is_none());

    story.reach(0, 4, Some(TourFocus::ChatWork { task: WORK }), Some(CHAT), Some(WORK));
    story.go(HOME);
    f::build(&mut view, &story.root);
    assert_current(&view, 4, look::PLAYGROUND_FINISHED, b"Landed", b"Done");
    link(&mut view, b"Watch it go", Address::Work { task: WORK });
    link(&mut view, b"Open the change", Address::Work { task: WORK });
    assert!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_NEXT)).starts_with(b"Next"));
    story.press(&mut view, START_MILESTONE);
    f::build(&mut view, &story.root);
    assert_current(&view, 1, look::PLAYGROUND_YOURS, b"Ask for it", b"1 of 9");
    in_panel(&view, Role::Quote, b"Add comments to boards");
}

fn read_standing_question(story: &mut Story, list: Address) -> Queue<Request> {
    use crate::tests::documents;
    use jig_client::{Down, UnlinkedRequest, Watchable, contract as c};
    let opened = step(&mut story.root, Event::Went { place: Place::Address(list) });
    let watch = opened
        .iter()
        .find_map(|request| {
            if let Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Open { watch, subject: Watchable::Jig(c::Subject::Inbox { .. }), .. },
                    },
            } = request
            {
                Some(*watch)
            } else {
                None
            }
        })
        .expect("ordinary Needs watch");
    let row =
        documents::entry(c::ObjectKey::Question { task: GOAL, message: QUESTION }, f::PROJECT, 1, Wall::EPOCH, None);
    let inbox = documents::inbox(List::from_boxed(Box::new([row])), 1, c::Count { value: 0, limited: false }, 0, false);
    step(
        &mut story.root,
        Event::Client { event: jig_client::Event::Up { up: documents::inbox_delivery(watch, inbox) } },
    )
}

#[test]
fn milestone_shows_its_own_work_and_exact_question_then_next_pair() {
    let mut story = Story::open(HOME);
    let mut view = f::browser_page_view(&story.root);
    story.press(&mut view, START_MILESTONE);
    f::build(&mut view, &story.root);
    assert!(f::find(view.tree(), Role::Dialog, ARRIVAL).is_none());
    story.reach(1, 1, None, Some(CHAT), None);
    f::build(&mut view, &story.root);
    assert_current(&view, 2, look::PLAYGROUND_WORKING, b"Accept the offer", b"2 of 9");
    story.reach(1, 2, Some(TourFocus::Offer { chat: CHAT, offer: OFFER }), Some(CHAT), None);
    f::build(&mut view, &story.root);
    assert_current(&view, 2, look::PLAYGROUND_YOURS, b"Accept the offer", b"2 of 9");
    for (n, title, focus, count) in [
        (3, b"Work starts".as_slice(), TourFocus::Work { tasks: Box::new([WORK]) }, b"3 of 9"),
        (4, b"Side by side", TourFocus::Work { tasks: Box::new([WORK, GOAL]) }, b"4 of 9"),
        (5, b"A check fails", TourFocus::FailedCheck { task: GOAL }, b"5 of 9"),
        (6, b"Repaired", TourFocus::Work { tasks: Box::new([WORK]) }, b"6 of 9"),
    ] {
        story.reach(1, n, Some(focus), Some(CHAT), Some(WORK));
        f::build(&mut view, &story.root);
        assert_current(&view, usize::from(n), look::PLAYGROUND_LIVE, title, count);
        link(&mut view, "See the milestone’s goals".as_bytes(), Address::Work { task: WORK });
        assert_eq!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_HERE)).as_ref(), b"This page");
        assert_eq!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_ELAPSED)).as_ref(), b"0 s");
    }
    let quote = b"Resolved comments: hide them for everyone, or only for whoever resolved them?";
    story.reach(1, 7, None, None, None);
    f::build(&mut view, &story.root);
    let answer = in_panel(&view, Role::Button, b"Answer on Needs you");
    assert!(view.tree().disabled(answer));
    assert_eq!(crate::act(&mut view, answer, Press::Press), None);
    assert!(f::find(view.tree(), Role::Quote, quote).is_none());
    assert!(!styled(view.tree(), look::PLAYGROUND_PANEL).iter().any(|node| node.role == Role::Link));

    story.reach(1, 7, Some(TourFocus::Need { task: GOAL, message: QUESTION }), Some(CHAT), Some(WORK));
    f::build(&mut view, &story.root);
    assert_current(&view, 7, look::PLAYGROUND_YOURS, b"A question", b"7 of 9");
    in_panel(&view, Role::Quote, quote);
    assert_eq!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_TERM)).as_ref(), b"temper: the Needs you tab");
    let filter = address::Filter { project: Some(f::PROJECT), ..address::Filter::ALL };
    let list = Address::Inbox { filter };
    let to = Address::InboxDetail {
        filter,
        detail: address::InboxDetail::Need(address::NeedKey::Task {
            task: GOAL,
            at: Some(address::TaskNeed::Question(QUESTION)),
        }),
    };
    let out = story.press(&mut view, b"Answer on Needs you");
    let resolved = read_standing_question(&mut story, list.clone());
    for (out, to) in [(&out, &list), (&resolved, &to)] {
        let mut opened = false;
        for request in out {
            if let Request::Show { address, .. } = request {
                assert_eq!(address, to);
                assert!(!opened);
                opened = true;
            }
            if let Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { .. } },
            } = request
            {
                panic!("the panel opens the question; it never answers");
            }
        }
        assert!(opened);
    }
    story.go(to.clone());
    story.progress[1].answered_question = Some(TourQuestion { task: GOAL, message: QUESTION, card: None });
    story.reach(1, 8, Some(TourFocus::Work { tasks: Box::new([WORK]) }), Some(CHAT), Some(WORK));
    f::build(&mut view, &story.root);
    assert_current(&view, 8, look::PLAYGROUND_LIVE, b"Answered", b"8 of 9");
    let panel = styled(view.tree(), look::PLAYGROUND_PANEL);
    assert!(!panel.iter().any(|node| node.name.as_deref() == Some(b"Answer on Needs you")));
    assert!(f::find(view.tree(), Role::Quote, quote).is_none());
    assert_eq!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_ELAPSED)).as_ref(), b"0 s");
    assert_eq!(f::nodes_text(styled(view.tree(), look::PLAYGROUND_TERM)).as_ref(), b"temper: the Status tab");
    assert_eq!(story.root.pages().address(), &to);
    link(&mut view, b"A question", to.clone());
    link(&mut view, "See the milestone’s goals".as_bytes(), Address::Work { task: WORK });
    link(&mut view, b"Follow it on Home", HOME);

    story.reach(1, 9, None, Some(CHAT), Some(WORK));
    story.go(HOME);
    f::build(&mut view, &story.root);
    assert_current(&view, 9, look::PLAYGROUND_FINISHED, b"Landed", b"Done");
    link(&mut view, b"A question", to);
    link(&mut view, b"See the four landed goals", Address::Work { task: WORK });
    story.press(&mut view, START_PAIR);
    story.reach(0, 4, None, Some(CHAT + 1), Some(WORK + 1));
    f::build(&mut view, &story.root);
    assert_current(&view, 4, look::PLAYGROUND_FINISHED, b"Landed", b"Done");
    assert!(f::find(view.tree(), Role::List, b"Next").is_none());
}

#[test]
fn whiteboard_new_chat_has_just_the_timeline_while_widget_still_has_cues() {
    let mut story = Story::open(Address::NewChat);
    // Even a mixed read retaining an ordinary cue must not add another launcher.
    let mut facts = story.facts();
    facts.cues = List::from_boxed(Box::new([f::PLAYGROUND_CUE.into()]));
    story.deliver(&facts);
    let view = f::browser_page_view(&story.root);
    assert!(f::find(view.tree(), Role::List, b"Suggested requests").is_none());
    in_panel(&view, Role::Button, b"Send it in a new chat");
    assert!(view.tree().nodes().iter().any(|node| node.styles.as_slice().contains(&look::META_LINE)));
    let widget = f::playground_root(Address::NewChat, f::PROJECT, true);
    let mut view = f::browser_page_view(&widget);
    assert_eq!(button(&mut view, f::PLAYGROUND_CUE), Action::Pages(Act::Suggest { cue: 0 }));
    assert!(f::find(view.tree(), Role::Button, b"Send it in a new chat").is_none());

    // Both Home entries share the same browser frame; the terminal draws neither projection.
    story.go(HOME);
    let mut browser = f::browser_page_view(&story.root);
    for project_page in [address::ProjectPage::Home, address::ProjectPage::Dashboard] {
        step(
            &mut story.root,
            Event::Went { place: Place::Named { name: b"Whiteboard".as_slice().into(), page: project_page } },
        );
        f::build(&mut browser, &story.root);
        assert!(super::panel_node(browser.tree()).is_some());
        let terminal = f::page_view(&story.root);
        assert!(super::panel_node(terminal.tree()).is_none());
        assert!(f::find(terminal.tree(), Role::Button, CLOSE).is_none());
    }
}

#[test]
fn a_folded_playground_keeps_its_live_step_across_pages_and_unfolds_for_setup() {
    let mut story = Story::open(HOME);
    story.reach(0, 3, Some(TourFocus::ChatWork { task: WORK }), Some(CHAT), Some(WORK));
    let mut view = f::browser_page_view(&story.root);
    let fold = in_panel(&view, Role::Button, b"Fold the playground into the corner");
    assert_eq!(
        crate::shell_event(&view, fold, &Press::Press),
        Some(crate::ShellEvent::PlaygroundFold { folded: true })
    );
    view.playground_fold(true);
    for address in [HOME, Address::Chat { task: CHAT }] {
        story.go(address);
        f::build(&mut view, &story.root);
        assert_eq!(styled(view.tree(), look::PLAYGROUND_FOLDED)[0].role, Role::Complementary);
        let bar = styled(view.tree(), look::PLAYGROUND_DESKTOP);
        let button = bar.iter().find(|node| node.role == Role::Button).unwrap();
        assert_eq!(
            button.name.as_deref(),
            Some(b"Unfold the playground: Pair on a change, 3 of 4, Watch it go".as_slice())
        );
        assert!(bar.iter().any(|node| node.styles.as_slice().contains(&look::PLAYGROUND_MINI_LIVE)));
        assert_eq!(
            crate::shell_event(&view, button.id, &Press::Press),
            Some(crate::ShellEvent::PlaygroundFold { folded: false })
        );
    }
    story.reach(0, 4, Some(TourFocus::ChatWork { task: WORK }), Some(CHAT), Some(WORK));
    f::build(&mut view, &story.root);
    let bar = styled(view.tree(), look::PLAYGROUND_DESKTOP);
    assert!(
        bar.iter().any(|node| node.name.as_deref() == Some(b"Unfold the playground: Pair on a change, Done, Landed"))
    );
    assert!(!bar.iter().any(|node| node.styles.as_slice().contains(&look::PLAYGROUND_MINI)));
    story.press(&mut view, b"Exit playground");
    f::build(&mut view, &story.root);
    assert!(!view.playground_folded());
}

#[test]
fn a_folded_playground_can_retry_setup_after_an_end_limit() {
    const SETUP: &[u8] = b"Exit playground";
    const LEAVING: &[u8] = "Leaving the playground…".as_bytes();
    let mut story = Story::open(HOME);
    let mut view = f::browser_page_view(&story.root);
    story.press(&mut view, CLOSE);
    view.playground_fold(true);
    f::build(&mut view, &story.root);
    assert!(view.playground_folded());
    let rail = f::find(view.tree(), Role::Link, SETUP).expect("setup in the rail while the panel is folded");
    let action = crate::act(&mut view, rail, Press::Press).expect("the rail can leave the playground");
    let sent = step(&mut story.root, Event::Act { action });
    let (end, w::Request::EndPlayground) = write_in(&sent).expect("first setup request") else {
        panic!("setup requests the end of the playground")
    };
    f::build(&mut view, &story.root);
    assert!(!view.playground_folded());
    assert!(f::find(view.tree(), Role::Status, LEAVING).is_some());
    assert!(f::find(view.tree(), Role::Button, SETUP).is_none());
    assert!(f::find(view.tree(), Role::Link, SETUP).is_none());

    // A watch can still report Running while the request is in flight.
    story.read();
    f::build(&mut view, &story.root);
    assert!(f::find(view.tree(), Role::Status, LEAVING).is_some());
    let out = super::up(
        &mut story.root,
        Up::Answer {
            attempt: end,
            envelope: skein_lib::RequestEnvelope::Final,
            why: None,
            answer: Some(jig_client::Answered::Jig(c::Answer::Refused {
                refusal: c::Refusal::Limit { which: c::Limit::Requests },
                at: None,
            })),
        },
    );
    let read = f::playground::read_in(&out).expect("check whether the playground ended");
    f::build(&mut view, &story.root);
    assert!(f::find(view.tree(), Role::Status, LEAVING).is_some());
    let result = Readout::Family { family: wire::FORGE, record: Some(wire::playground_answer(&story.facts())) };
    super::up(&mut story.root, Up::ReadDone { read, result });
    f::build(&mut view, &story.root);
    assert!(f::find(view.tree(), Role::Status, LEAVING).is_none(), "confirmed Running ends the wait for setup");
    assert!(!view.playground_folded());
    assert_eq!(story.root.pages().address(), &HOME);
    assert!(f::find(view.tree(), Role::Link, SETUP).is_some());
    let retry = story.press(&mut view, SETUP);
    let (next, request) = write_in(&retry).expect("setup can send a new request");
    assert_ne!(next, end);
    assert_eq!(request, w::Request::EndPlayground);
}

#[test]
fn a_folded_playground_reaches_done_after_its_refresh_fails() {
    const PAIR: usize = 0;
    const WATCHING: u8 = 3;
    const LANDED: u8 = 4;
    const LIVE: &[u8] = b"Unfold the playground: Pair on a change, 3 of 4, Watch it go";
    const DONE: &[u8] = b"Unfold the playground: Pair on a change, Done, Landed";
    const FIRST_WAIT: Duration = Duration::from_secs(1);
    const SECOND_WAIT: Duration = Duration::from_secs(2);
    let mut story = Story::open(HOME);
    let focus = Some(TourFocus::ChatWork { task: WORK });
    story.reach(PAIR, WATCHING, focus.clone(), Some(CHAT), Some(WORK));
    let mut view = f::browser_page_view(&story.root);
    view.playground_fold(true);
    story.set_reached(PAIR, LANDED, focus, Some(CHAT), Some(WORK));
    let limits = f::domain_limits();
    let revision = story.revision.checked_add(1).unwrap();
    let mut read = f::playground::invalidate(&mut story.root, &limits, story.forges, revision);
    let mut now = Time::ZERO;
    for (failure, wait) in
        [(Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)), FIRST_WAIT), (Readout::Limit, SECOND_WAIT)]
    {
        let event = Event::Client { event: jig_client::Event::Up { up: Up::ReadDone { read, result: failure } } };
        let mut out = Queue::uncapped();
        let env = Env { now, wall: f::NOW, limits };
        temper_client_domain::step(&mut story.root, &env, event, &mut out);
        f::build(&mut view, &story.root);
        assert!(f::find(view.tree(), Role::Button, LIVE).is_some());
        temper_client_domain::fire(&mut story.root, &env, &mut out);
        assert_eq!(f::playground::read_in(&out), None, "no read before the deadline");
        now = now.saturating_add(wait);
        let env = Env { now, ..env };
        temper_client_domain::fire(&mut story.root, &env, &mut out);
        read = f::playground::read_in(&out).expect("the failed refresh is retried without another watch update");
    }
    let result = Readout::Family { family: wire::FORGE, record: Some(wire::playground_answer(&story.facts())) };
    let event = Event::Client { event: jig_client::Event::Up { up: Up::ReadDone { read, result } } };
    let mut out = Queue::uncapped();
    temper_client_domain::step(&mut story.root, &Env { now, wall: f::NOW, limits }, event, &mut out);
    assert_eq!(temper_client_domain::forge::playground::next_deadline(story.root.forge()), None);
    f::build(&mut view, &story.root);
    assert!(f::find(view.tree(), Role::Button, DONE).is_some());
}
