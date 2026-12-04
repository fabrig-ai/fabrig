//! The forge's milestone row (temper/docs/design/domain/milestones.md, 8).
use super::{d, w};
use jig_protocol_store::{codec::tasks, tasks_v13 as task_record};
use skein_codec::{Reason, Record};
use skein_lib::Reader;

pub(super) fn encode(row: &d::MilestoneRow) -> w::MilestoneRow {
    crate::generated::store::milestone_row_to_record(row)
}

pub(super) fn decode(row: w::MilestoneRow) -> d::MilestoneRow {
    crate::generated::store::milestone_row_to_domain(row)
}

pub fn offered_start_to_record(value: &d::OfferedStart) -> Result<w::OfferedStart, w::Problem> {
    let bad = w::paths::OFFERED_START_RECIPES.problem(Reason::Bound);
    let recipes = tasks::recipes_to_record(&value.recipes).or(Err(bad))?;
    Ok(w::OfferedStart {
        repository: value.repository,
        commit: value.commit,
        words: value.words.clone(),
        start: value.start.clone(),
        recipes: recipes.encode(&task_record::CEILINGS).or(Err(bad))?,
    })
}

pub fn offered_start_to_domain(value: w::OfferedStart) -> Result<d::OfferedStart, w::Problem> {
    let bad = w::paths::OFFERED_START_RECIPES.problem(Reason::Malformed);
    let mut read = Reader::new(&value.recipes);
    let record = task_record::Recipes::decode(&task_record::CEILINGS, &mut read).or(Err(bad))?;
    if !read.is_empty() {
        return Err(bad);
    }
    let recipes = tasks::recipes_to_domain(record).or(Err(bad))?;
    recipes.named(&value.start).ok_or(bad)?;
    Ok(d::OfferedStart {
        repository: value.repository,
        commit: value.commit,
        words: value.words,
        start: value.start,
        recipes,
    })
}
