//! Original history revisions, snapshots and lifecycle facts.
use super::w;
use crate::generated::client as mapped;
use jig_domain_core_vocabulary::documents as d;
pub fn line(models: &[crate::Model], value: &d::HistoryLine, limits: &w::Limits) -> Result<w::HistoryLine, w::Problem> {
    mapped::history_line_to_record(value, &(models, limits))
}
