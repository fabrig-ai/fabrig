//! Where things stand (temper/docs/design/client/pages/home.md, 1.1).

use crate::pages::{
    attention::Attention,
    work::{self, Belongs, Item},
};
use core::cmp::Reverse;
use skein_lib::{List, Map, Set, Wall};

const LINES: u32 = 16;
const ENDED: u32 = 3;

#[derive(Debug, PartialEq, Eq)]
pub struct Stand {
    pub lines: List<Line>,
    pub more: u32,
    pub ended: List<Ended>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    pub item: Item,
    pub attention: Option<Attention>,
    pub landed: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Ended {
    pub item: Item,
    pub at: Wall,
}

/// Take Work's In flight order and count what reached main or ended after the last look.
#[must_use]
pub fn stand(facts: &work::Facts, placed: &work::Work, previous: Option<Wall>) -> Stand {
    let landed = match previous {
        Some(previous) => landed_since(&facts.landed_default, previous),
        None => Map::with_capacity(0),
    };
    let mut lines = List::with_capacity(LINES);
    for card in &placed.in_flight {
        if lines.room() == 0 {
            break;
        }
        let count = match card.item {
            Item::Milestone(task) | Item::Goal(task) | Item::Change(task) | Item::Chat(task) => {
                landed.get(&task).copied().unwrap_or(0)
            }
            Item::Draft(_) | Item::Landed(_) => 0,
        };
        lines.push(Line { item: card.item, attention: card.attention.clone(), landed: count }).expect("lines fit");
    }
    let ended = match previous {
        Some(previous) => ended_since(facts, previous),
        None => List::with_capacity(ENDED),
    };
    Stand { lines, more: placed.in_flight.len().saturating_sub(LINES), ended }
}

fn landed_since(landings: &List<work::Landing>, previous: Wall) -> Map<u64, u32> {
    let mut goals = Map::with_capacity(landings.len());
    let mut changes = Set::with_capacity(landings.len());
    let mut counts = Map::uncapped();
    for landing in landings {
        match landing.belongs {
            Belongs::Goal(goal) => {
                let key = (landing.at, landing.task);
                let first: Option<&&work::Landing> = goals.get(&goal);
                if match first {
                    Some(first) => key < (first.at, first.task),
                    None => true,
                } {
                    goals.insert(goal, landing).expect("no more goals than landings");
                }
            }
            Belongs::Chat(_) | Belongs::Nothing => {
                if landing.at > previous && changes.insert(landing.task).expect("one key per change") {
                    increment(&mut counts, landing.task);
                    if let Belongs::Chat(task) = landing.belongs {
                        increment(&mut counts, task);
                    }
                }
            }
        }
    }
    for (goal, first) in &goals {
        if first.at > previous {
            increment(&mut counts, *goal);
            if let Some(milestone) = &first.milestone {
                increment(&mut counts, milestone.task);
            }
        }
    }
    counts
}

fn increment(counts: &mut Map<u64, u32>, task: u64) {
    if let Some(count) = counts.get_mut(&task) {
        *count = count.checked_add(1).expect("landing counts fit");
    } else {
        counts.insert(task, 1).expect("counted tasks fit");
    }
}

fn ended_since(facts: &work::Facts, previous: Wall) -> List<Ended> {
    let mut candidates = Map::uncapped();
    let mut milestones = Set::with_capacity(facts.milestones.len());
    for milestone in &facts.milestones {
        milestones.insert(milestone.task).expect("one key per drawn milestone");
        if let Some(at) = milestone.ended_at
            && at > previous
        {
            candidates.insert((Reverse(at), milestone.task), Item::Milestone(milestone.task)).expect("ended rows fit");
        }
    }
    for goal in &facts.goals {
        let on_milestone = match goal.milestone {
            Some(task) => milestones.contains(&task),
            None => false,
        };
        if !on_milestone
            && let Some(at) = goal.ended_at
            && at > previous
        {
            candidates.insert((Reverse(at), goal.task), Item::Goal(goal.task)).expect("ended rows fit");
        }
    }
    for landing in &facts.landed_default {
        if landing.belongs == Belongs::Nothing && landing.at > previous {
            candidates.insert((Reverse(landing.at), landing.task), Item::Change(landing.task)).expect("ended rows fit");
        }
    }
    let mut ended = List::with_capacity(ENDED);
    let mut seen = Set::with_capacity(ENDED);
    for ((Reverse(at), task), item) in &candidates {
        if ended.room() == 0 {
            break;
        }
        if seen.insert(*task).expect("at most one task per ended row") {
            ended.push(Ended { item: *item, at: *at }).expect("ended window checked");
        }
    }
    ended
}
