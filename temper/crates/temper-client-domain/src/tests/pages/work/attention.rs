use super::{Belongs, Fixture, Item, c, card, f, facts, goal, list, queued, w, wall, wire, work};
use crate::pages::attention::{Attention, Need, Waits};
use crate::tests::{approvals, documents};
use jig_client::Up;
use skein_lib::{List, Queue};
use temper_client_protocol_wire::v1::Record;

const HELD_GOAL: u64 = 1; // Owns the fixture's first queued change.
const CHAT: u64 = 3; // Owns the second, and also has a draft.
const APPROVAL: u64 = 13; // The fixture's independent queued change.
const QUIET_CHANGE: u64 = 14;
const WAITING_GOAL: u64 = 61;
const REPAIRING_MILESTONE: u64 = 71;
const RED_MILESTONE: u64 = 72;
const RED_GOAL: u64 = 73;
const ASKER: u64 = 91;
const UNPLACED: u64 = 92;
const QUESTION: u64 = 1;
const OTHER_QUESTION: u64 = 2;
const FIRST: u64 = 5;
const SECOND: u64 = 10;
const NOW: u64 = 40;

fn part(bytes: Box<[u8]>) -> c::RowPart {
    c::RowPart::Value(jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes })
}

fn held(task: u64, since: u64) -> w::Attention {
    use jig_client_protocol_wire::Record as _;
    let hold = jig_client_protocol_wire::HoldCategory::EffectFailed;
    let bytes = hold.encode(&jig_client_protocol_wire::CEILINGS).expect("jig hold category");
    w::Attention::Held(w::AttentionHeld { task, since: wall(since).as_nanos(), hold: bytes })
}

fn forge_held(since: u64) -> w::Attention {
    w::Attention::ForgeHeld(w::AttentionForgeHeld { since: wall(since).as_nanos(), hold: w::Hold::Repairs })
}

fn repairing() -> w::Attention {
    w::Attention::Repairing(w::AttentionRepairing { why: w::Reason::Ci })
}

fn reds(owed: u32) -> w::Attention {
    w::Attention::Reds(w::AttentionReds { owed })
}

fn goal_row(task: u64, attention: Option<w::Attention>) -> c::TaskLine {
    let mut line = super::super::goals::line(task, wall(NOW));
    let record = w::GoalPart {
        attention,
        report: None,
        milestone: None,
        own_branch: false,
        closing: w::GoalClosing::None,
        reds_owed: 0,
        live_tasks: None,
    };
    line.parts = list(&[part(record.encode(&w::CEILINGS).expect("goal part"))]);
    line
}

fn chat_row(attention: Option<w::Attention>) -> c::TaskLine {
    let mut line = super::super::chats::chat_line();
    line.chip.task = CHAT;
    let record = w::ChangePart { attention, goal_branch_landing: None, recipe: None, step: None, doing: None };
    line.parts = list(&[
        super::super::chats::document_part(Some(b"Draft")),
        part(record.encode(&w::CEILINGS).expect("change part")),
    ]);
    line
}

fn milestone_row(task: u64, goals: &[c::TaskLine], attention: Option<w::Attention>) -> c::TaskLine {
    let mut line = super::super::goals::line(task, wall(NOW));
    let goal_count = u32::try_from(goals.len()).expect("fixture goals");
    let mut rows = List::with_capacity(goal_count);
    for line in goals {
        rows.push(w::MilestoneGoal { line: temper_fixtures::milestones::line_bytes(line), headline: None }).unwrap();
    }
    let record = w::MilestonePart {
        whole: None,
        totals: w::MilestoneTotals {
            task,
            done: 0,
            failed: 0,
            closed: 0,
            live: goal_count,
            ended: None,
            last_landing: None,
            spent: 0,
            reds: 0,
        },
        goals: rows,
        more: 0,
        attention,
        live_goals: None,
        waiting_goals: None,
    };
    line.parts = list(&[part(record.encode(&w::CEILINGS).expect("milestone part"))]);
    line
}

fn waited(needs: u32, questions: bool, since: u64) -> Attention {
    Attention::Waits(Waits { needs, questions, since: wall(since) })
}

fn waiting(fixture: &mut Fixture, held_goal_waits: bool) {
    let routes: &[(u64, u64, u64, &[u64])] = &[
        (ASKER, QUESTION, FIRST, &[ASKER, WAITING_GOAL]),
        // The same card in two rows is still one need.
        (ASKER, QUESTION, FIRST + 1, &[WAITING_GOAL]),
        (ASKER, OTHER_QUESTION, SECOND, &[WAITING_GOAL]),
        // Reaches the milestone through a nested goal alone.
        (RED_GOAL, QUESTION, FIRST, &[RED_GOAL]),
        // Names both the milestone and its goal line, and counts only once.
        (RED_GOAL, OTHER_QUESTION, SECOND, &[RED_GOAL, RED_MILESTONE]),
        (HELD_GOAL, QUESTION, FIRST, &[HELD_GOAL]),
        (UNPLACED, QUESTION, FIRST, &[UNPLACED]),
    ];
    let mut rows = List::uncapped();
    let mut selection = List::uncapped();
    for &(task, message, since, tasks) in routes {
        if task == HELD_GOAL && !held_goal_waits {
            continue;
        }
        let object = c::ObjectKey::Question { task, message };
        let mut row = documents::entry(object, f::PROJECT, message, wall(since), None);
        row.card = Some(c::Card::LeftOff);
        selection.push(c::InboxSelection { cursor: row.cursor, goals: list(tasks) }).unwrap();
        rows.push(row).unwrap();
    }
    let count = rows.len();
    let mut inbox = documents::inbox(rows, count, c::Count { value: 0, limited: false }, 0, false);
    inbox.selection = Some(selection);
    fixture
        .up(Up::Watched { watch: fixture.needs, event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(inbox))) });
}

fn placed(fixture: &Fixture) -> work::Work {
    work::place(&work::facts(&fixture.root, f::PROJECT).expect("Work facts"), wall(NOW))
}

#[test]
fn work_joins_parts_and_each_routed_need_once() {
    let mut fixture = Fixture::at(true, crate::Address::Home { project: f::PROJECT });
    fixture.lists_answering_needs(false);
    fixture.panel();
    fixture.live(fixture.goals, &[goal_row(HELD_GOAL, Some(held(HELD_GOAL, SECOND))), goal_row(WAITING_GOAL, None)]);
    fixture.live(fixture.chats, &[chat_row(Some(forge_held(FIRST)))]);
    fixture.live(
        fixture.milestones.expect("milestones watch"),
        &[
            milestone_row(REPAIRING_MILESTONE, &[], Some(repairing())),
            milestone_row(RED_MILESTONE, &[goal_row(RED_GOAL, None)], Some(reds(1))),
        ],
    );
    waiting(&mut fixture, true);
    let mut approval = approvals::row(APPROVAL, f::PROJECT, None);
    approval.since = wall(SECOND).as_nanos();
    approvals::deliver(&mut fixture.root, fixture.approvals, &[approval], 0);

    let work = placed(&fixture);
    let mut joined = List::uncapped();
    for card in &work.in_flight {
        joined.push((card.item, card.attention.clone())).unwrap();
    }
    assert_eq!(
        joined.as_slice(),
        [
            (Item::Milestone(RED_MILESTONE), Some(waited(2, true, FIRST))),
            (Item::Goal(WAITING_GOAL), Some(waited(2, true, FIRST))),
            (Item::Goal(HELD_GOAL), Some(waited(1, true, FIRST))),
            (Item::Change(APPROVAL), Some(waited(1, false, SECOND))),
            (Item::Chat(CHAT), Some(Attention::Part(forge_held(FIRST)))),
            (Item::Milestone(REPAIRING_MILESTONE), Some(Attention::Part(repairing()))),
            (Item::Change(QUIET_CHANGE), None),
        ]
    );

    fill_way_roots(&mut fixture);
    // Home and Work use the same routed needs and WorkParts, excluding the conversation.
    let total = work.in_flight.len().checked_sub(1).expect("the legacy conversation is not a way root");
    tile_attention(&fixture, total, 4, 0);

    // Only the needs watch changes: the hold is still there when the need clears.
    waiting(&mut fixture, false);
    let work = placed(&fixture);
    let goals = matching_cards(&work, Item::Goal(HELD_GOAL));
    let goal = goals.get(0).expect("the held goal");
    assert_eq!(goal.attention, Some(Attention::Part(held(HELD_GOAL, SECOND))));
    tile_attention(&fixture, total, 3, 1);
    let flight = work::flight(&fixture.root, f::PROJECT).expect("Work flight");
    assert!(flight.usable);
    let mut held = None;
    for piece in &flight.pieces {
        assert_ne!(piece.task, CHAT);
        if piece.task == HELD_GOAL {
            held = Some(piece.state);
        }
    }
    assert_eq!(held, Some(work::WorkState::Stuck));
}

fn fill_way_roots(fixture: &mut Fixture) {
    let ways = documents::offered_ways(f::PROJECT, &[b"goal", b"gather", b"change"]);
    fixture.up(Up::FamilyDelivered {
        watch: fixture.ways.expect("ways"),
        record: jig_client::Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::ways_panel(&ways),
        },
        digest: [0; 32],
    });
    let mut rows = List::uncapped();
    for (task, way, attention, reds_owed) in [
        (HELD_GOAL, b"goal".as_slice(), Some(held(HELD_GOAL, SECOND)), 0),
        (WAITING_GOAL, b"goal", None, 0),
        (REPAIRING_MILESTONE, b"gather", Some(repairing()), 0),
        (RED_MILESTONE, b"gather", None, 1),
        (APPROVAL, b"change", None, 0),
        (QUIET_CHANGE, b"change", None, 0),
    ] {
        let mut row = goal_row(task, None);
        documents::way_root(&mut row, way);
        row.parts = list(&[part(
            w::WorkPart {
                attention,
                reds_owed,
                source_chat: None,
                closing: w::GoalClosing::None,
                live_tasks: None,
                waiting_tasks: 0,
            }
            .encode(&w::CEILINGS)
            .expect("Work part"),
        )]);
        rows.push(row).unwrap();
    }
    rows.push(chat_row(Some(forge_held(FIRST)))).unwrap();
    fixture.live(fixture.roots.expect("Work roots"), rows.as_slice());
}

fn tile_attention(fixture: &Fixture, total: u32, needs: u32, stuck: u32) {
    use crate::pages::home::dashboard::{WorkState, facts};
    let tile = facts(&fixture.root, f::PROJECT, None).work.unwrap().unwrap();
    assert_eq!(tile.count, total);
    let needs_row = tile.rows.get(0).expect("needs you first");
    assert_eq!((needs_row.state, needs_row.count), (WorkState::NeedsYou, needs));
    let next = tile.rows.get(1).expect("the next attention row");
    if stuck == 0 {
        assert_eq!((next.state, next.count), (WorkState::Repairing, 1));
        for row in &tile.rows {
            if row.state == WorkState::Stuck {
                assert_eq!(row.count, 0);
            }
        }
    } else {
        assert_eq!((next.state, next.count), (WorkState::Stuck, stuck));
    }
}

const ONE_QUESTION: u32 = 1;
const ORDINARY_GOAL: u64 = 62;

fn asking_fixture() -> (Fixture, c::InboxEntry, Box<c::Question>) {
    let mut fixture = Fixture::open(false);
    fixture.lists_answering_needs(false);
    let mut panel = fixture.panel();
    // The conversation that heard the question holds no changes.
    panel.queues.clear();
    panel.landed.clear();
    fixture.deliver_panel(&panel);
    let mut ordinary = goal_row(ORDINARY_GOAL, None);
    ordinary.last_activity = wall(NOW + 1);
    fixture.live(fixture.goals, &[ordinary, goal_row(WAITING_GOAL, None)]);
    let chat = chat_row(None);
    fixture.live(fixture.chats, core::slice::from_ref(&chat));
    let row = documents::entry(
        c::ObjectKey::Question { task: CHAT, message: QUESTION },
        f::PROJECT,
        QUESTION,
        wall(FIRST),
        None,
    );
    let c::ReadValue::Question(mut question) = f::acts::question() else { panic!("question fixture") };
    question.task = chat.chip;
    question.from = Some(c::Requester::Task(WAITING_GOAL));
    question.message = QUESTION;
    question.since = wall(FIRST);
    (fixture, row, question)
}

fn deliver_question(fixture: &mut Fixture, row: c::InboxEntry, goals: &[u64]) {
    let cursor = row.cursor;
    let mut inbox = documents::inbox(
        List::from_boxed(Box::new([row])),
        ONE_QUESTION,
        c::Count { value: 0, limited: false },
        0,
        false,
    );
    inbox.selection = Some(list(&[c::InboxSelection { cursor, goals: list(goals) }]));
    fixture
        .up(Up::Watched { watch: fixture.needs, event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(inbox))) });
}

#[test]
fn inline_questions_mark_the_asking_goal_once_on_work() {
    for goals in [&[CHAT][..], &[CHAT, WAITING_GOAL][..]] {
        let (mut fixture, mut row, question) = asking_fixture();
        row.card = Some(c::Card::Question(question));
        deliver_question(&mut fixture, row, goals);

        let expected =
            [(Item::Goal(WAITING_GOAL), Some(waited(ONE_QUESTION, true, FIRST))), (Item::Goal(ORDINARY_GOAL), None)];
        let work = placed(&fixture);
        let mut cards = List::with_capacity(work.in_flight.len());
        for card in work.in_flight.into_boxed() {
            cards.push((card.item, card.attention)).unwrap();
        }
        assert_eq!(cards.as_slice(), expected);
    }
}

fn assert_flight_order(fixture: &Fixture, expected: &[Item]) {
    let facts = work::facts(&fixture.root, f::PROJECT).expect("settled lists");
    assert_order(&facts, expected);
}

fn assert_order(facts: &work::Facts, expected: &[Item]) {
    let placed = work::place(facts, wall(NOW));
    let mut cards = List::with_capacity(placed.in_flight.len());
    for card in &placed.in_flight {
        cards.push(card.item).unwrap();
    }
    assert_eq!(cards.as_slice(), expected, "Work");
}

#[test]
fn in_flight_keeps_start_order_through_watch_updates() {
    const OLD: u64 = 10;
    const MILESTONE: u64 = 17;
    const CHILD: u64 = 18;
    const MIDDLE: u64 = 20;
    const RECENT: u64 = 30;
    const NEW: u64 = 40;
    const BUMPED: u64 = 39;
    let mut fixture = Fixture::open(true);
    fixture.lists();
    let milestone_watch = fixture.milestones.expect("milestones watch");
    let mut old = goal_row(OLD, None);
    let mut middle = goal_row(MIDDLE, None);
    let mut recent = goal_row(RECENT, None);
    old.last_activity = wall(OLD);
    middle.last_activity = wall(MIDDLE);
    recent.last_activity = wall(RECENT);
    fixture.live(fixture.goals, &[old.clone(), middle.clone(), recent.clone()]);
    let mut child = goal_row(CHILD, None);
    child.last_activity = wall(MILESTONE);
    let mut milestone = milestone_row(MILESTONE, core::slice::from_ref(&child), None);
    milestone.last_activity = wall(MILESTONE);
    fixture.live(milestone_watch, &[milestone]);
    let mut chat = chat_row(None);
    chat.last_activity = wall(CHAT);
    fixture.live(fixture.chats, &[chat.clone()]);
    let mut panel = fixture.panel();
    let queue = &mut panel.queues.get_mut(0).expect("changes queue").changes;
    queue.get_mut(0).expect("goal change").goal = Some(super::origin(OLD));
    for row in queue.iter_mut() {
        row.ready_since = wall(row.task).as_nanos();
    }
    fixture.deliver_panel(&panel);

    let started = [
        Item::Goal(RECENT),
        Item::Goal(MIDDLE),
        Item::Milestone(MILESTONE),
        Item::Change(QUIET_CHANGE),
        Item::Change(APPROVAL),
        Item::Goal(OLD),
        Item::Chat(CHAT),
    ];
    assert_flight_order(&fixture, &started);

    old.last_activity = wall(BUMPED);
    fixture.live(fixture.goals, &[old.clone(), middle.clone(), recent.clone()]);
    assert_flight_order(&fixture, &started);
    chat.last_activity = wall(BUMPED);
    fixture.live(fixture.chats, &[chat]);
    assert_flight_order(&fixture, &started);
    let queue = &mut panel.queues.get_mut(0).expect("changes queue").changes;
    queue.get_mut(2).expect("independent change").ready_since = wall(BUMPED).as_nanos();
    fixture.deliver_panel(&panel);
    assert_flight_order(&fixture, &started);
    child.last_activity = wall(BUMPED);
    let mut milestone = milestone_row(MILESTONE, &[child], None);
    milestone.last_activity = wall(MILESTONE);
    fixture.live(milestone_watch, &[milestone]);
    assert_flight_order(&fixture, &started);

    let held = goal_row(OLD, Some(held(OLD, FIRST)));
    fixture.live(fixture.goals, &[held, middle.clone(), recent.clone()]);
    let mut attention_first = started;
    attention_first.get_mut(..6).expect("through the held goal").rotate_right(1);
    assert_flight_order(&fixture, &attention_first);
    fixture.live(fixture.goals, &[old.clone(), middle.clone(), recent.clone()]);
    assert_flight_order(&fixture, &started);

    fixture.live(fixture.goals, &[old, middle, recent, goal_row(NEW, None)]);
    let mut newest_first = List::with_capacity(8);
    newest_first.push(Item::Goal(NEW)).unwrap();
    for item in started {
        newest_first.push(item).unwrap();
    }
    assert_flight_order(&fixture, newest_first.as_slice());
}

#[test]
fn in_flight_orders_by_attention_then_oldest_fact_then_newest_task() {
    const FIRST_HELD: u64 = 22;
    const FIRST_HELD_TIE: u64 = 23;
    const LATER_HELD: u64 = 24;
    const OLDER_FAILURE: u64 = 25;
    const NEWER_FAILURE: u64 = 26;
    const REDS: u64 = 27;
    const OLDER_START: u64 = 28;
    const NEWER_START: u64 = 29;
    const EARLIER_WAIT: u64 = 30;
    const LATER_WAIT: u64 = 31;
    const INDEPENDENT_REDS: u64 = 32;
    const ENDED_REDS: u64 = 33;
    const OWED: u32 = 1; // One uncleared finding on each named piece.
    let mut facts = facts(
        &[
            goal(FIRST_HELD, true),
            goal(FIRST_HELD_TIE, true),
            goal(LATER_HELD, true),
            goal(OLDER_FAILURE, true),
            goal(NEWER_FAILURE, true),
            goal(OLDER_START, true),
            goal(NEWER_START, true),
            goal(INDEPENDENT_REDS, true),
            goal(ENDED_REDS, false),
        ],
        &[queued(LATER_WAIT, 1, Belongs::Nothing), queued(EARLIER_WAIT, 2, Belongs::Nothing)],
        &[],
    );
    facts.milestones = list(&[
        work::Milestone { task: REPAIRING_MILESTONE, live: true, ended_at: None },
        work::Milestone { task: REDS, live: true, ended_at: None },
    ]);
    facts.part_attention = list(&[
        (FIRST_HELD, forge_held(FIRST)),
        (FIRST_HELD_TIE, held(FIRST_HELD_TIE, FIRST)),
        (LATER_HELD, held(LATER_HELD, SECOND)),
        (OLDER_FAILURE, w::Attention::Failed(w::AttentionFailed { at: Some(wall(FIRST).as_nanos()) })),
        (NEWER_FAILURE, w::Attention::Failed(w::AttentionFailed { at: Some(wall(SECOND).as_nanos()) })),
        (REPAIRING_MILESTONE, repairing()),
        (REDS, reds(1)),
    ]);
    for task in [FIRST_HELD, INDEPENDENT_REDS, ENDED_REDS] {
        facts.reds_owed.push((task, OWED)).unwrap();
    }
    facts.needs = list(&[
        Need { tasks: list(&[LATER_WAIT]), question: false, at: wall(SECOND) },
        Need { tasks: list(&[EARLIER_WAIT]), question: true, at: wall(FIRST) },
    ]);
    assert_order(
        &facts,
        &[
            Item::Change(EARLIER_WAIT),
            Item::Change(LATER_WAIT),
            Item::Goal(FIRST_HELD_TIE),
            Item::Goal(FIRST_HELD),
            Item::Goal(LATER_HELD),
            Item::Goal(OLDER_FAILURE),
            Item::Goal(NEWER_FAILURE),
            Item::Milestone(REPAIRING_MILESTONE),
            Item::Goal(INDEPENDENT_REDS),
            Item::Milestone(REDS),
            Item::Goal(NEWER_START),
            Item::Goal(OLDER_START),
        ],
    );
}

const LONE: u64 = 21;
const OTHER_LONE: u64 = 22;
const GOAL_CHANGE: u64 = 15;
const CHAT_CHANGE: u64 = 12;

fn attending(task: u64, since: u64, attention: w::Attention) -> w::ChangesAttending {
    w::ChangesAttending { task, title: b"Lone change".as_slice().into(), since: wall(since).as_nanos(), attention }
}

fn settled() -> (Fixture, w::ChangesPanel) {
    let mut fixture = Fixture::new();
    fixture.lists();
    let panel = fixture.panel();
    (fixture, panel)
}

fn matching_cards(work: &work::Work, item: Item) -> List<&work::Card> {
    let mut matching = List::with_capacity(work.in_flight.len());
    for card in &work.in_flight {
        if card.item == item {
            matching.push(card).unwrap();
        }
    }
    matching
}

#[test]
fn a_lone_held_change_places_one_card_attention_first() {
    let (mut fixture, mut panel) = settled();
    panel.attending = list(&[attending(LONE, FIRST, forge_held(FIRST))]);
    fixture.deliver_panel(&panel);
    let work = placed(&fixture);
    let mut expected = card(Item::Change(LONE), &[]);
    expected.attention = Some(Attention::Part(forge_held(FIRST)));
    assert_eq!(work.in_flight.get(0), Some(&expected));
    assert_eq!(matching_cards(&work, expected.item).as_slice(), &[&expected]);
}

#[test]
fn a_queued_attending_change_keeps_one_card_with_attention() {
    let (mut fixture, mut panel) = settled();
    panel.attending = list(&[attending(APPROVAL, FIRST, forge_held(FIRST))]);
    fixture.deliver_panel(&panel);
    let work = placed(&fixture);
    let mut expected = card(Item::Change(APPROVAL), &[]);
    expected.attention = Some(Attention::Part(forge_held(FIRST)));
    assert_eq!(matching_cards(&work, expected.item).as_slice(), &[&expected]);
}

#[test]
fn attending_changes_of_listed_goals_and_chats_add_no_card() {
    let (mut fixture, mut panel) = settled();
    let goal_change = panel.landed.get(0).unwrap().clone();
    let chat_change = w::ChangesLanded {
        work: None,
        task: CHAT_CHANGE,
        goal: None,
        chat: Some(w::ChangeFrom { task: CHAT, title: b"Chat".as_slice().into() }),
        ..goal_change.clone()
    };
    panel.landed = list(&[goal_change, chat_change]);
    panel.queues.clear(); // Only provenance, not queue placement, can group these rows.
    panel.attending =
        list(&[attending(GOAL_CHANGE, FIRST, forge_held(FIRST)), attending(CHAT_CHANGE, SECOND, forge_held(SECOND))]);
    fixture.deliver_panel(&panel);
    assert_eq!(placed(&fixture).in_flight.as_slice(), &[card(Item::Goal(HELD_GOAL), &[GOAL_CHANGE])]);
}

#[test]
fn repairing_lone_changes_stay_in_start_order_when_they_take_a_step() {
    let (mut fixture, mut panel) = settled();
    panel.attending = list(&[attending(LONE, FIRST, repairing()), attending(OTHER_LONE, SECOND, repairing())]);
    fixture.deliver_panel(&panel);
    let work = placed(&fixture);
    assert_eq!(work.in_flight.get(0).unwrap().item, Item::Change(OTHER_LONE));
    assert_eq!(work.in_flight.get(1).unwrap().item, Item::Change(LONE));

    panel.attending = list(&[attending(LONE, NOW, repairing()), attending(OTHER_LONE, SECOND, repairing())]);
    fixture.deliver_panel(&panel);
    assert_eq!(placed(&fixture).in_flight, work.in_flight);
}

#[test]
fn busy_parts_keep_each_cards_last_decoded_attention() {
    let mut fixture = Fixture::open(true);
    fixture.lists();
    fixture.panel();
    let milestone = fixture.milestones.expect("milestones watch");
    let rows = [
        (fixture.goals, goal_row(HELD_GOAL, Some(held(HELD_GOAL, SECOND)))),
        (fixture.chats, chat_row(Some(forge_held(FIRST)))),
        (milestone, milestone_row(REPAIRING_MILESTONE, &[], Some(repairing()))),
    ];
    for (watch, row) in &rows {
        fixture.live(*watch, core::slice::from_ref(row));
    }
    fixture.out = Queue::uncapped();
    let mut chat = card(Item::Chat(CHAT), &[12]);
    chat.attention = Some(Attention::Part(forge_held(FIRST)));
    let mut goal = card(Item::Goal(HELD_GOAL), &[11, 15]);
    goal.attention = Some(Attention::Part(held(HELD_GOAL, SECOND)));
    let mut milestone = card(Item::Milestone(REPAIRING_MILESTONE), &[]);
    milestone.attention = Some(Attention::Part(repairing()));
    let expected = [chat, goal, milestone, card(Item::Change(QUIET_CHANGE), &[]), card(Item::Change(APPROVAL), &[])];
    // Jig can keep an omitted part, but only the owner can tell whether a value decodes.
    for unavailable in [c::RowPart::Failed(c::PartFailure::Busy), part(Box::new([]))] {
        for (watch, row) in &rows {
            let mut row = row.clone();
            for slot in row.parts.iter_mut() {
                *slot = unavailable.clone();
            }
            fixture.live(*watch, &[row]);
        }
        assert_eq!(placed(&fixture).in_flight.as_slice(), expected);
        assert!(fixture.out.is_empty(), "no reads to fill in unavailable parts: {:?}", fixture.out);
    }
}

#[test]
fn decoded_attention_repairs_share_the_repairing_rank_without_age() {
    use crate::pages::attention::order;
    const GOAL: u64 = 74;
    let mut fixture = Fixture::open(false);
    fixture.lists();
    fixture.panel();
    let close_attention = temper_fixtures::client_documents::close_attention;
    for repair in [
        close_attention(true),
        close_attention(false),
        w::Attention::ForgeHeldRepairing(w::AttentionForgeHeld {
            since: wall(FIRST).as_nanos(),
            hold: w::Hold::Failed,
        }),
    ] {
        fixture.live(
            fixture.goals,
            &[
                goal_row(RED_GOAL, Some(reds(1))),
                goal_row(GOAL, Some(repair.clone())),
                goal_row(HELD_GOAL, Some(held(HELD_GOAL, FIRST))),
            ],
        );
        let work = placed(&fixture);
        let mut goals = List::with_capacity(3);
        for card in &work.in_flight {
            if let Item::Goal(task) = card.item {
                goals.push((task, card.attention.clone())).unwrap();
            }
        }
        assert_eq!(
            goals.as_slice(),
            [
                (HELD_GOAL, Some(Attention::Part(held(HELD_GOAL, FIRST)))),
                (GOAL, Some(Attention::Part(repair))),
                (RED_GOAL, Some(Attention::Part(reds(1)))),
            ]
        );
        let (_, attention) = goals.get(1).expect("repairing goal");
        assert_eq!(order(attention.as_ref()), order(Some(&Attention::Part(repairing()))));
    }
}
