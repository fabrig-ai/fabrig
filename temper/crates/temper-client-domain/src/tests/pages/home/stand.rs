use crate::pages::{
    attention::{Attention, Waits},
    home::{self, Ended},
    work::{self, Belongs, Item},
};
use skein_lib::{List, Wall};

const MILESTONE: u64 = 41;
const EARLIER_GOAL: u64 = 42;
const FRESH_GOAL: u64 = 43;
const OWN_GOAL: u64 = 44;
const CHAT: u64 = 45;
const QUEUED: u64 = 46;
const ENDED_MILESTONE: u64 = 47;
const ENDED_GOAL: u64 = 48;
const NESTED_GOAL: u64 = 49;
const BEFORE_GOAL: u64 = 50;
const FIRST_CHANGE: u64 = 51;
const LATER_CHANGE: u64 = 52;
const FRESH_CHANGE: u64 = 53;
const CHAT_LANDING: u64 = 54;
const FIRST_LANDING: u64 = 55;
const SECOND_LANDING: u64 = 56;
const CUTOFF: Wall = Wall::from_nanos(100);
const EARLIER: Wall = Wall::from_nanos(50);
const LATER: Wall = Wall::from_nanos(110);
const NEWEST: Wall = Wall::from_nanos(120);
const NOW: Wall = Wall::from_nanos(130);

fn list<T: Clone>(rows: &[T]) -> List<T> {
    List::from_boxed(rows.into())
}

fn facts() -> work::Facts {
    work::Facts {
        known: work::Known { goals: true, needs: true, milestones: true, chats: true, changes: true, drafts: false },
        ..work::Facts::default()
    }
}

fn goal(task: u64, activity: Wall, milestone: Option<u64>, ended_at: Option<Wall>) -> work::Goal {
    work::Goal { task, live: ended_at.is_none(), activity, milestone, ended_at }
}

fn landing(task: u64, belongs: Belongs, at: Wall, milestone: Option<u64>) -> work::Landing {
    work::Landing {
        task,
        belongs,
        at,
        signed: None,
        commit: [0; 32],
        milestone: match milestone {
            Some(task) => Some(work::LandedMilestone { task, name: Box::from(*b"Milestone"), completed: None }),
            None => None,
        },
    }
}

#[test]
fn stand_takes_the_first_sixteen_of_works_order() {
    // Twenty cards for a window of sixteen (home.md, 1.1).
    const CARDS: u64 = 20;
    const LINES: u64 = 16;
    const MORE: u32 = 4;
    const FIRST: u64 = 100;
    const LAST: u64 = FIRST + CARDS - 1;
    let mut facts = facts();
    for task in FIRST..=LAST {
        facts.goals.push(goal(task, NOW, None, None)).unwrap();
    }
    facts.needs = list(&[crate::pages::attention::Need { tasks: list(&[LAST]), question: true, at: EARLIER }]);
    let placed = work::place(&facts, NOW);
    let stand = home::stand(&facts, &placed, None);
    let mut expected = List::uncapped();
    expected.push(Item::Goal(LAST)).unwrap();
    for task in FIRST..FIRST + LINES - 1 {
        expected.push(Item::Goal(task)).unwrap();
    }
    let mut items = List::uncapped();
    for line in &stand.lines {
        items.push(line.item).unwrap();
    }
    assert_eq!(items, expected);
    assert_eq!(stand.more, MORE);
    assert_eq!(
        stand.lines.get(0).unwrap().attention,
        Some(Attention::Waits(Waits { needs: 1, questions: true, since: EARLIER }))
    );
}

fn active_pieces() -> work::Facts {
    let mut facts = facts();
    facts.milestones = list(&[work::Milestone { task: MILESTONE, live: true, activity: NOW, ended_at: None }]);
    facts.goals = list(&[goal(OWN_GOAL, LATER, None, None)]);
    facts.chats = list(&[work::Chat { task: CHAT, activity: CUTOFF, draft: false }]);
    facts.changes = list(&[work::Change {
        task: QUEUED,
        at: work::Where::Queued { place: 1, since: NOW },
        belongs: Belongs::Chat(CHAT),
        signed: None,
    }]);
    facts.landed_default = list(&[
        // Deliberately not oldest-first. The later landing doesn't make the goal new.
        landing(LATER_CHANGE, Belongs::Goal(EARLIER_GOAL), NOW, Some(MILESTONE)),
        landing(FIRST_CHANGE, Belongs::Goal(EARLIER_GOAL), EARLIER, Some(MILESTONE)),
        landing(FRESH_CHANGE, Belongs::Goal(FRESH_GOAL), NEWEST, Some(MILESTONE)),
        landing(CHAT_LANDING, Belongs::Chat(CHAT), LATER, None),
        landing(FIRST_LANDING, Belongs::Goal(OWN_GOAL), LATER, None),
        landing(SECOND_LANDING, Belongs::Goal(OWN_GOAL), NEWEST, None),
    ]);
    facts
}

#[test]
fn stand_counts_goals_by_their_first_held_main_landing() {
    let facts = active_pieces();
    let placed = work::place(&facts, NOW);
    for (previous, count) in [(Some(CUTOFF), 1), (None, 0)] {
        let stand = home::stand(&facts, &placed, previous);
        let mut counts = List::uncapped();
        for line in &stand.lines {
            counts.push((line.item, line.landed)).unwrap();
        }
        assert_eq!(
            counts.as_slice(),
            [(Item::Milestone(MILESTONE), count), (Item::Goal(OWN_GOAL), count), (Item::Chat(CHAT), count),]
        );
    }
}

fn ended_pieces() -> work::Facts {
    let mut facts = facts();
    facts.milestones =
        list(&[work::Milestone { task: ENDED_MILESTONE, live: false, activity: LATER, ended_at: Some(LATER) }]);
    facts.goals = list(&[
        goal(ENDED_GOAL, NEWEST, None, Some(NEWEST)),
        goal(NESTED_GOAL, NOW, Some(ENDED_MILESTONE), Some(NOW)),
        goal(BEFORE_GOAL, EARLIER, None, Some(EARLIER)),
    ]);
    facts.landed_default = list(&[
        landing(FIRST_CHANGE, Belongs::Nothing, NOW, None),
        landing(CHAT_LANDING, Belongs::Chat(CHAT), NOW, None),
        landing(SECOND_LANDING, Belongs::Goal(OWN_GOAL), NOW, None),
    ]);
    facts
}

#[test]
fn stand_takes_three_newest_standalone_endings_since_previous() {
    let mut facts = ended_pieces();
    let placed = work::place(&facts, NOW);
    let expected = [
        Ended { item: Item::Change(FIRST_CHANGE), at: NOW },
        Ended { item: Item::Goal(ENDED_GOAL), at: NEWEST },
        Ended { item: Item::Milestone(ENDED_MILESTONE), at: LATER },
    ];
    // Without a cutoff, the old goal is eligible but still outside the window.
    for (previous, ended) in [(Some(Wall::EPOCH), expected.as_slice()), (Some(CUTOFF), &expected), (None, &[])] {
        assert_eq!(home::stand(&facts, &placed, previous).ended.as_slice(), ended);
    }
    // With room left, the old goal is still left off when previous is newer.
    facts.landed_default.clear();
    assert_eq!(home::stand(&facts, &placed, Some(CUTOFF)).ended.as_slice(), &expected[1..]);
}
