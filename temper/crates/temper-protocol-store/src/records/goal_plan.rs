//! The goal's bounded snapshot (temper/docs/design/protocol/store.md, 2).
use super::{FITS, Undecodable, w};
use skein_codec::{Record, piece};
use skein_lib::{List, Reader, Writer, len_u64};
use temper_engine_domain_forge_vocabulary as d;

pub(super) fn encode(row: &d::GoalPlan) -> w::GoalPlan {
    let state = match &row.state {
        d::GoalPlanState::Reading => w::GoalPlanState::Reading,
        d::GoalPlanState::Kept { files, left } => {
            let mut pieces = List::with_capacity(d::GOAL_PLAN_FILES);
            let mut size = 0_usize;
            for file in files {
                let record = crate::generated::store::goal_plan_file_to_record(file);
                let bytes = record.encode(&w::CEILINGS).expect(FITS);
                size = size.checked_add(bytes.len()).expect(FITS).checked_add(4).expect(FITS);
                pieces.push(bytes).expect(FITS);
            }
            let mut writer = Writer::new(size);
            for bytes in pieces.into_boxed() {
                piece::write(&mut writer, &bytes).expect(FITS);
            }
            w::GoalPlanState::Kept(w::KeptGoalPlan { files: writer.finish(), left: *left })
        }
    };
    w::GoalPlan {
        goal: row.goal,
        repository: crate::generated::store::repository_to_record(&row.repository),
        commit: row.commit,
        state,
    }
}

pub(super) fn decode(row: w::GoalPlan) -> Result<d::GoalPlan, Undecodable> {
    let state = match row.state {
        w::GoalPlanState::Reading => d::GoalPlanState::Reading,
        w::GoalPlanState::Kept(kept) => {
            let count = piece::count(&kept.files).or(Err(Undecodable::Malformed))?;
            if count > d::GOAL_PLAN_FILES {
                return Err(Undecodable::Malformed);
            }
            let mut contents = Reader::new(&kept.files);
            let mut files = List::with_capacity(count);
            let mut total = 0_u64;
            for _ in 0..count {
                let bytes = piece::counted(&mut contents);
                let mut reader = Reader::new(&bytes);
                let file = w::GoalPlanFile::decode(&w::CEILINGS, &mut reader).or(Err(Undecodable::Malformed))?;
                total = total.saturating_add(len_u64(file.bytes.len()));
                if !reader.is_empty() || total > u64::from(d::GOAL_PLAN_TOTAL_BYTES) {
                    return Err(Undecodable::Malformed);
                }
                files.push(crate::generated::store::goal_plan_file_to_domain(file)).expect("counted files");
            }
            d::GoalPlanState::Kept { files: files.into_boxed(), left: kept.left }
        }
    };
    Ok(d::GoalPlan {
        goal: row.goal,
        repository: crate::generated::store::repository_to_domain(row.repository),
        commit: row.commit,
        state,
    })
}
