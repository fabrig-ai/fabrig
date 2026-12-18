//! Refusal names against the LLM contract (smith/docs/design/protocol/llm.md, 6).

#![cfg(test)]

use skein_llm::{Invalid, Unsupported};
use smith_protocol_llm::Refusal;

/// The refusal names' table, beside the crate.
#[expect(clippy::disallowed_macros, reason = "the test embeds its package's refusal names as expected output")]
const REFUSALS: &str = include_str!("../refusals.txt");

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "deterministic document parsing uses ordinary Rust"
)]
fn refusal_names_match_their_table_and_are_disjoint_from_skein() {
    let causes = [
        Refusal::ChoiceNotServed,
        Refusal::ToolName,
        Refusal::HostSchema,
        Refusal::NotObject,
        Refusal::DeliverContract,
        Refusal::FailedWrite,
        Refusal::Feedback,
        Refusal::ResultReplay,
        Refusal::ReadLine,
        Refusal::Guard,
        Refusal::Observation,
        Refusal::FixedSchema,
        Refusal::CompletionResult,
        Refusal::UnknownEndpoint,
        Refusal::Owner,
        Refusal::Grant,
    ];
    let skein = [
        Invalid::Model.name(),
        Invalid::NoMessages.name(),
        Invalid::EmptyMessage.name(),
        Invalid::Output.name(),
        Invalid::ToolSchema.name(),
        Invalid::Identifier.name(),
        Invalid::Role.name(),
        Invalid::Outcome.name(),
        Invalid::Choice.name(),
        Invalid::Text.name(),
        Invalid::Arguments.name(),
        Invalid::Replay.name(),
        Invalid::Reasoning.name(),
        Invalid::Credential.name(),
        Invalid::Endpoint.name(),
        Invalid::Header.name(),
        Invalid::Head.name(),
        Invalid::Limits.name(),
        Invalid::Document.name(),
        Unsupported::ReplayProvider.name(),
        Unsupported::ReplayBlock.name(),
        Unsupported::ReplayForm.name(),
        Unsupported::OutputCap.name(),
        Unsupported::Effort.name(),
    ];
    let table = REFUSALS.split("| Name | Refused when |").nth(1).expect("refusal table");
    let names: Vec<&[u8]> = table
        .lines()
        .filter_map(|line| line.trim().strip_prefix("| `"))
        .map(|line| line.split('`').next().expect("table name").as_bytes())
        .collect();
    assert_eq!(causes.len(), names.len());
    for (index, cause) in causes.into_iter().enumerate() {
        let name = cause.name();
        assert_eq!(Some(&name), names.get(index), "refusal table row {index}");
        assert_ne!(name, b"");
        assert!(name.len() <= usize::try_from(skein_llm::CAUSE_BYTES).expect("cause bound fits usize"));
        assert!(name.iter().all(|byte| byte.is_ascii_lowercase() || *byte == b'-'));
        assert!(!skein.contains(&name));
        assert!(!names.get(..index).expect("preceding rows").contains(&name));
    }
}
