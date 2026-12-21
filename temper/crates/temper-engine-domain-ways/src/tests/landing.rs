//! The landing terms recorded for a goal and its change.
use super::{Resolved, WorkValues, resolve_project_way, stock_way};
use crate::{RECIPE_CHANGE, work::change::change_text};
use jig_domain_core_vocabulary::tasks::Recipe;
use temper_protocol_temper_dir::{Approval, Freshness, Into, WayChange, read_change};
use temper_protocol_ways::{Combine, Share};

const GOAL: &[u8] = b"goal";
const CHANGE: &[u8] = b"change";
const MILESTONE: &[u8] = b"milestone";

fn recipe<'a>(work: &'a Resolved, name: &[u8]) -> &'a Recipe {
    work.recipes.named(name).expect("recipe from the milestone")
}

fn terms(recipe: &Recipe) -> WayChange {
    let text = change_text(&recipe.parameters, RECIPE_CHANGE).expect("recipe's landing terms");
    read_change(text).expect("the recorded terms read")
}

#[test]
fn a_works_approval_override_applies_only_to_base_landings() {
    const OWNER: Approval = Approval { role: 0, people: 1, freshness: Freshness::Clean };
    let values = WorkValues { approvals: Some(Box::new([OWNER])), ..WorkValues::EMPTY };
    let work = resolve_project_way(&stock_way(MILESTONE), &values);

    for (name, destination, approvals) in [(GOAL, Into::Base, &[OWNER][..]), (CHANGE, Into::Parent, &[][..])] {
        let recorded = terms(recipe(&work, name));
        assert_eq!((recorded.into, recorded.landing.approvals.as_ref()), (destination, approvals), "{name:?}");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the fixture looks up the branch holder by name")]
fn a_branch_holder_keeps_priority_off_its_landing_share() {
    const HOLDER_PRIORITY: u32 = 6;
    let mut milestone = stock_way(MILESTONE);
    let holder = milestone.tasks.iter_mut().find(|row| row.name.as_ref() == GOAL).expect("the goal recipe");
    holder.priority = Some(HOLDER_PRIORITY);
    let share = Share { alone: true, with: None, at_most: None, combine: Some(Combine::Squash) };
    holder.share = Some(share);
    let work = resolve_project_way(&milestone, &WorkValues::EMPTY);

    let holder = recipe(&work, GOAL);
    let landing = terms(holder);
    assert_eq!(holder.template.tracked, Some(HOLDER_PRIORITY));
    assert_eq!(landing.priority, None);
    let share = landing.share.expect("the goal's landing share");
    assert!(share.alone);
    assert_eq!(share.combine, Some(Combine::Squash));
    assert!(share.with.is_none() && share.at_most.is_none());
}
