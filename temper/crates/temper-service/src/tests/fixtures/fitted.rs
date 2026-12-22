//! Synthetic assignments enter the sender with their charter already fitted.
use temper_engine_domain::{Assignment, BriefBody, BriefSection, FittedCharter, charter, charter_fit};

pub(crate) type BriefAssignment = (Assignment, Box<[BriefSection]>);
pub(crate) type FittedAssignment = (Assignment, Box<FittedCharter>);

pub(crate) fn fit_assignment(
    (assignment, sections): BriefAssignment,
    settings: &crate::settings::Engine,
) -> FittedAssignment {
    let bindings = crate::settings::charter_bindings(&settings.jig);
    let routes = bindings.context_routes.select(&assignment.run, &assignment.grants);
    let mut gathered_text_bytes = 0_u64;
    for section in &sections {
        if let BriefBody::Text(text) = &section.body {
            gathered_text_bytes = gathered_text_bytes.checked_add(skein_lib::len_u64(text.len())).unwrap();
        }
    }
    let charter = charter::from_assignment(&assignment, sections);
    let charter = charter_fit::fit(charter, &routes, &bindings, super::assignment_limits(settings).charter_bytes)
        .expect("the fixture charter fits");
    (assignment, Box::new(FittedCharter { charter, routes, gathered_text_bytes }))
}
