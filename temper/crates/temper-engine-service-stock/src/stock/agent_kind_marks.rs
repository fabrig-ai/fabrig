//! Temper's stock kind marks (temper/docs/design/protocol/configuration/engine.md, 9).
use alloc::boxed::Box;
use jig_domain_core_vocabulary::documents::summary::AgentKindMark;
use jig_protocol_config as config;

#[must_use]
#[expect(clippy::disallowed_macros, reason = "the stock marks are embedded in the binary")]
pub fn agent_kind_marks() -> Box<[AgentKindMark]> {
    let document = config::document(
        include_bytes!("agent_kind_marks.json"),
        &config::DocumentLimits { bytes: 1024, tokens: 64, depth: 2 },
    )
    .expect("the stock kind marks document is bounded JSON");
    let mut problems = config::Problems::empty();
    let marks = config::agent_kind_marks(&document, 0, &config::Path::root(), &mut problems)
        .expect("the stock kind marks read");
    assert!(problems.is_empty(), "the stock kind marks are checked");
    marks
}
