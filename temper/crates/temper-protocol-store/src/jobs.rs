//! Temper's jobs at open (jig/docs/design/protocol/store/jobs.md, 3).
use alloc::boxed::Box;
use jig_protocol_store::{JobAnswer, JobPage, JobRefusal};

mod away_dial;
mod deleted;
mod history_wall;
mod landed_drafts;
pub(crate) mod test_ids;
pub use deleted::{Present, read_present};

/// Dispatch an application's job at open.
pub fn page(job: &str, page: &JobPage, present: &Present, bounds: &crate::Bounds) -> Result<JobAnswer, JobRefusal> {
    match job {
        "deleted-repository-forge-rows" => deleted::page(page, present, bounds),
        "landed-drafts" => landed_drafts::page(page),
        "history-wall" => history_wall::page(page, bounds),
        "away-dial" => away_dial::page(page),
        "test-ids-landing" | "test-ids-receipt" | "test-ids-tier" | "test-ids-verification" => {
            test_ids::page(job, page)
        }
        _ => Err(refusal(None, "no such temper job")),
    }
}

fn refusal(key: Option<Box<[u8]>>, why: &str) -> JobRefusal {
    JobRefusal { key, why: Box::from(why) }
}
