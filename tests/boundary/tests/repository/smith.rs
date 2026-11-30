//! The repository step's smith design checks (tools/repository-step/design.md, 3).

use fabrig_boundary::smith;
use skein_llm::{Invalid, Unsupported};
use skein_scratch::paths::workspace;
use smith_local_domain::{Failure, Notice, Older, StoreFailure, StoreFamily};
use smith_local_protocol::notice_text;
use smith_protocol_llm::Refusal;
use std::fs;

#[test]
fn refusal_names_match_the_design_and_are_disjoint_from_skein() {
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
    let design =
        fs::read_to_string(workspace().join("smith/docs/design/protocol/llm.md")).expect("read smith refusal design");
    let table = design
        .split("| Name | Refused when |")
        .nth(1)
        .expect("refusal table")
        .split("Where it meets")
        .next()
        .expect("table end");
    let names: Vec<&[u8]> = table
        .lines()
        .filter_map(|line| line.trim().strip_prefix("| `"))
        .map(|line| line.split('`').next().expect("table name").as_bytes())
        .collect();
    assert_eq!(causes.len(), names.len());
    for (index, cause) in causes.into_iter().enumerate() {
        let name = cause.name();
        assert_eq!(Some(&name), names.get(index), "design table row {index}");
        assert_ne!(name, b"");
        assert!(name.len() <= usize::try_from(skein_llm::CAUSE_BYTES).expect("cause bound fits usize"));
        assert!(name.iter().all(|byte| byte.is_ascii_lowercase() || *byte == b'-'));
        assert!(!skein.contains(&name));
        assert!(!names.get(..index).expect("preceding rows").contains(&name));
    }
}

#[test]
fn older_store_words_match_all_three_shell_contract_blockquotes_verbatim() {
    const CHAT: &str = "<chat>";
    // Enough room for each blockquote and the terminal's newline.
    const NOTICE_BYTES: u32 = 2048;
    let documented = fs::read_to_string(workspace().join("smith/docs/design/shell/settings.md"))
        .expect("read smith shell settings design");
    let quotes: Vec<_> = documented
        .lines()
        .filter_map(|line| line.strip_prefix("> "))
        .filter(|line| line.starts_with("Chat "))
        .collect();
    let reasons = [Older::Unrecorded, Older::Layout(StoreFamily::Store), Older::Layout(StoreFamily::Transcript)];
    assert_eq!(quotes.len(), reasons.len());
    for (why, quoted) in reasons.into_iter().zip(quotes) {
        let notice = Notice::Failure(Failure::Store { turn: None, reason: StoreFailure::OlderBuild { why } });
        let text = notice_text(&notice, CHAT.as_bytes(), &[], NOTICE_BYTES);
        assert_eq!(std::str::from_utf8(&text).expect("UTF-8 operator words"), format!("{quoted}\n"), "{why:?}");
    }
}

#[test]
fn authored_guards_name_design_sections() {
    let errors = smith::authored_guard_breaches(&workspace());
    assert!(errors.is_empty(), "smith benchmark guards:\n{}", errors.join("\n"));
}
