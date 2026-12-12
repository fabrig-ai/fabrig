//! Answering kept host-tool contracts (protocol/wires.md, 7).

use alloc::boxed::Box;
use skein_lib::List;
use smith_domain_run as run;
use temper_engine_domain as engine;

use crate::{Decoded, Problem, answers::Text};

#[expect(clippy::disallowed_macros, reason = "protocol/wires.md, 7 embeds every kept contract for versioned answering")]
pub(crate) const KEPT: &[&str] = &[
    include_str!("../contract/host-tools-v1.txt"),
    include_str!("../contract/host-tools-v2.txt"),
    include_str!("../contract/host-tools-v3.txt"),
    include_str!("../contract/host-tools-v4.txt"),
    include_str!("../contract/host-tools-v5.txt"),
    include_str!("../contract/host-tools-v6.txt"),
    include_str!("../contract/host-tools-v7.txt"),
    include_str!("../contract/host-tools-v8.txt"),
    include_str!("../contract/host-tools-v9.txt"),
    include_str!("../contract/host-tools-v10.txt"),
    include_str!("../contract/host-tools-v11.txt"),
    include_str!("../contract/host-tools-v12.txt"),
    include_str!("../contract/host-tools-v13.txt"),
    include_str!("../contract/host-tools-v14.txt"),
    include_str!("../contract/host-tools-v15.txt"),
    include_str!("../contract/host-tools-v16.txt"),
    include_str!("../contract/host-tools-v17.txt"),
    include_str!("../contract/host-tools-v18.txt"),
    include_str!("../contract/host-tools-v19.txt"),
    include_str!("../contract/host-tools-v20.txt"),
    include_str!("../contract/host-tools-v21.txt"),
    include_str!("../contract/host-tools-v22.txt"),
    include_str!("../contract/host-tools-v23.txt"),
    include_str!("../contract/host-tools-v24.txt"),
    include_str!("../contract/host-tools-v25.txt"),
    include_str!("../contract/host-tools-v26.txt"),
    include_str!("../contract/host-tools-v27.txt"),
    include_str!("../contract/host-tools-v28.txt"),
    include_str!("../contract/host-tools-v29.txt"),
    include_str!("../contract/host-tools-v30.txt"),
    include_str!("../contract/host-tools-v31.txt"),
    include_str!("../contract/host-tools-v32.txt"),
];
const ADAPTERS: &[Adapter] = &[
    // v30 stops declaring questions; the same decoder still reads the old member.
    Adapter { version: 29, tool: b"start", map: identity },
    // Older runs can use the new field after the notes refusal names it.
    Adapter { version: 6, tool: b"note", map: identity },
    Adapter { version: 7, tool: b"note", map: identity },
    Adapter { version: 8, tool: b"note", map: identity },
    Adapter { version: 9, tool: b"note", map: identity },
    Adapter { version: 10, tool: b"note", map: identity },
    Adapter { version: 11, tool: b"note", map: identity },
    Adapter { version: 12, tool: b"note", map: identity },
    Adapter { version: 13, tool: b"note", map: identity },
    Adapter { version: 14, tool: b"note", map: identity },
    Adapter { version: 15, tool: b"note", map: identity },
    Adapter { version: 16, tool: b"note", map: identity },
    Adapter { version: 17, tool: b"note", map: identity },
    Adapter { version: 18, tool: b"note", map: identity },
    Adapter { version: 19, tool: b"note", map: identity },
    Adapter { version: 20, tool: b"note", map: identity },
    Adapter { version: 21, tool: b"note", map: identity },
    Adapter { version: 22, tool: b"note", map: identity },
    Adapter { version: 23, tool: b"note", map: identity },
    Adapter { version: 24, tool: b"note", map: identity },
    Adapter { version: 10, tool: b"note", map: identity },
    Adapter { version: 6, tool: b"note", map: identity },
    Adapter { version: 7, tool: b"note", map: identity },
    Adapter { version: 8, tool: b"note", map: identity },
    Adapter { version: 9, tool: b"note", map: identity },
    Adapter { version: 6, tool: b"finding", map: identity },
    Adapter { version: 7, tool: b"finding", map: identity },
    Adapter { version: 8, tool: b"finding", map: identity },
    Adapter { version: 9, tool: b"finding", map: identity },
    Adapter { version: 10, tool: b"finding", map: identity },
    Adapter { version: 11, tool: b"finding", map: identity },
    Adapter { version: 12, tool: b"finding", map: identity },
    Adapter { version: 13, tool: b"finding", map: identity },
    Adapter { version: 14, tool: b"finding", map: identity },
    Adapter { version: 15, tool: b"finding", map: identity },
    Adapter { version: 16, tool: b"finding", map: identity },
    // v19 adds the deferral act; existing finding calls need no rewrite.
    Adapter { version: 17, tool: b"finding", map: identity },
    Adapter { version: 18, tool: b"finding", map: identity },
    // Older repairs already omit the optional way. Deferral inputs keep `at` so jig can refuse it at admission.
    Adapter { version: 19, tool: b"finding", map: kept_deferral },
    Adapter { version: 20, tool: b"finding", map: kept_deferral },
    Adapter { version: 21, tool: b"finding", map: kept_deferral },
    Adapter { version: 22, tool: b"finding", map: kept_deferral },
    // v31 adds return without changing what earlier calls take.
    Adapter { version: 29, tool: b"finding", map: identity },
    Adapter { version: 30, tool: b"finding", map: identity },
    // The follow declaration is shorter without changing what it takes.
    Adapter { version: 6, tool: b"follow", map: identity },
    Adapter { version: 7, tool: b"follow", map: identity },
    Adapter { version: 8, tool: b"follow", map: identity },
    Adapter { version: 9, tool: b"follow", map: identity },
    Adapter { version: 10, tool: b"follow", map: identity },
    Adapter { version: 11, tool: b"follow", map: identity },
    Adapter { version: 12, tool: b"follow", map: identity },
    Adapter { version: 13, tool: b"follow", map: identity },
    Adapter { version: 14, tool: b"follow", map: identity },
    Adapter { version: 15, tool: b"follow", map: identity },
    Adapter { version: 16, tool: b"follow", map: identity },
    Adapter { version: 17, tool: b"follow", map: identity },
    Adapter { version: 18, tool: b"follow", map: identity },
    Adapter { version: 19, tool: b"follow", map: identity },
    Adapter { version: 20, tool: b"follow", map: identity },
    Adapter { version: 21, tool: b"follow", map: identity },
    Adapter { version: 22, tool: b"follow", map: identity },
    Adapter { version: 6, tool: b"read_forge", map: identity },
    Adapter { version: 6, tool: b"read_issues", map: identity },
    Adapter { version: 6, tool: b"read_ci", map: identity },
    Adapter { version: 7, tool: b"read_forge", map: identity },
    Adapter { version: 7, tool: b"read_issues", map: identity },
    Adapter { version: 7, tool: b"read_ci", map: identity },
    Adapter { version: 8, tool: b"read_forge", map: identity },
    Adapter { version: 8, tool: b"read_issues", map: identity },
    Adapter { version: 8, tool: b"read_ci", map: identity },
    Adapter { version: 9, tool: b"read_forge", map: identity },
    Adapter { version: 9, tool: b"read_issues", map: identity },
    Adapter { version: 9, tool: b"read_ci", map: identity },
    // Named tests add a what without changing any existing call.
    Adapter { version: 10, tool: b"read_ci", map: identity },
    Adapter { version: 11, tool: b"read_ci", map: identity },
    Adapter { version: 12, tool: b"read_ci", map: identity },
    Adapter { version: 13, tool: b"read_ci", map: identity },
    Adapter { version: 14, tool: b"read_ci", map: identity },
    Adapter { version: 15, tool: b"read_ci", map: identity },
    Adapter { version: 16, tool: b"read_ci", map: identity },
    Adapter { version: 17, tool: b"read_ci", map: identity },
    Adapter { version: 18, tool: b"read_ci", map: identity },
    Adapter { version: 19, tool: b"read_ci", map: identity },
    Adapter { version: 20, tool: b"read_ci", map: identity },
    Adapter { version: 21, tool: b"read_ci", map: identity },
    Adapter { version: 22, tool: b"read_ci", map: identity },
    Adapter { version: 23, tool: b"read_ci", map: identity },
    Adapter { version: 24, tool: b"read_ci", map: identity },
    Adapter { version: 25, tool: b"read_ci", map: identity },
    Adapter { version: 26, tool: b"read_ci", map: identity },
    Adapter { version: 27, tool: b"read_ci", map: identity },
    Adapter { version: 28, tool: b"read_ci", map: identity },
    Adapter { version: 29, tool: b"read_ci", map: identity },
    Adapter { version: 30, tool: b"read_ci", map: identity },
    Adapter { version: 31, tool: b"read_ci", map: identity },
    Adapter { version: 1, tool: b"finding", map: identity },
    Adapter { version: 1, tool: b"follow", map: identity },
    Adapter { version: 1, tool: b"goal", map: identity },
    Adapter { version: 1, tool: b"red", map: identity },
    Adapter { version: 1, tool: b"read_task", map: identity },
    Adapter { version: 1, tool: b"remember", map: identity },
    Adapter { version: 2, tool: b"finding", map: identity },
    Adapter { version: 2, tool: b"follow", map: identity },
    Adapter { version: 2, tool: b"goal", map: identity },
    Adapter { version: 2, tool: b"red", map: identity },
    Adapter { version: 2, tool: b"read_task", map: identity },
    Adapter { version: 2, tool: b"remember", map: identity },
    Adapter { version: 3, tool: b"finding", map: identity },
    Adapter { version: 3, tool: b"follow", map: identity },
    Adapter { version: 3, tool: b"goal", map: identity },
    Adapter { version: 3, tool: b"red", map: identity },
    Adapter { version: 3, tool: b"read_task", map: identity },
    Adapter { version: 3, tool: b"remember", map: identity },
    Adapter { version: 1, tool: b"read_items", map: identity },
    Adapter { version: 1, tool: b"read_item", map: identity },
    Adapter { version: 1, tool: b"read_pull", map: identity },
    Adapter { version: 1, tool: b"read_pull_for", map: identity },
    Adapter { version: 1, tool: b"read_reviews", map: identity },
    Adapter { version: 1, tool: b"read_statuses", map: identity },
    Adapter { version: 1, tool: b"read_remarks", map: identity },
    Adapter { version: 1, tool: b"read_branch", map: identity },
    Adapter { version: 1, tool: b"read_branches", map: identity },
    Adapter { version: 1, tool: b"read_pull_files", map: identity },
    Adapter { version: 1, tool: b"read_compare", map: identity },
    Adapter { version: 1, tool: b"read_checks", map: identity },
    Adapter { version: 1, tool: b"read_file", map: identity },
    Adapter { version: 1, tool: b"read_job", map: identity },
    Adapter { version: 1, tool: b"read_protection", map: identity },
    Adapter { version: 1, tool: b"read_settings", map: identity },
    Adapter { version: 1, tool: b"read_collaborators", map: identity },
    Adapter { version: 1, tool: b"read_permission", map: identity },
    Adapter { version: 2, tool: b"read_items", map: identity },
    Adapter { version: 2, tool: b"read_item", map: identity },
    Adapter { version: 2, tool: b"read_pull", map: identity },
    Adapter { version: 2, tool: b"read_pull_for", map: identity },
    Adapter { version: 2, tool: b"read_reviews", map: identity },
    Adapter { version: 2, tool: b"read_statuses", map: identity },
    Adapter { version: 2, tool: b"read_remarks", map: identity },
    Adapter { version: 2, tool: b"read_branch", map: identity },
    Adapter { version: 2, tool: b"read_branches", map: identity },
    Adapter { version: 2, tool: b"read_pull_files", map: identity },
    Adapter { version: 2, tool: b"read_compare", map: identity },
    Adapter { version: 2, tool: b"read_checks", map: identity },
    Adapter { version: 2, tool: b"read_file", map: identity },
    Adapter { version: 2, tool: b"read_job", map: identity },
    Adapter { version: 2, tool: b"read_protection", map: identity },
    Adapter { version: 2, tool: b"read_settings", map: identity },
    Adapter { version: 2, tool: b"read_collaborators", map: identity },
    Adapter { version: 2, tool: b"read_permission", map: identity },
    Adapter { version: 3, tool: b"read_items", map: identity },
    Adapter { version: 3, tool: b"read_item", map: identity },
    Adapter { version: 3, tool: b"read_pull", map: identity },
    Adapter { version: 3, tool: b"read_pull_for", map: identity },
    Adapter { version: 3, tool: b"read_reviews", map: identity },
    Adapter { version: 3, tool: b"read_statuses", map: identity },
    Adapter { version: 3, tool: b"read_remarks", map: identity },
    Adapter { version: 3, tool: b"read_branch", map: identity },
    Adapter { version: 3, tool: b"read_branches", map: identity },
    Adapter { version: 3, tool: b"read_pull_files", map: identity },
    Adapter { version: 3, tool: b"read_compare", map: identity },
    Adapter { version: 3, tool: b"read_checks", map: identity },
    Adapter { version: 3, tool: b"read_file", map: identity },
    Adapter { version: 3, tool: b"read_job", map: identity },
    Adapter { version: 3, tool: b"read_protection", map: identity },
    Adapter { version: 3, tool: b"read_settings", map: identity },
    Adapter { version: 3, tool: b"read_collaborators", map: identity },
    Adapter { version: 3, tool: b"read_permission", map: identity },
    Adapter { version: 1, tool: b"amend", map: identity },
    Adapter { version: 1, tool: b"decided", map: identity },
    Adapter { version: 1, tool: b"delegate", map: identity },
    Adapter { version: 1, tool: b"introduce", map: identity },
    Adapter { version: 1, tool: b"message", map: legacy_message },
    Adapter { version: 1, tool: b"note", map: identity },
    Adapter { version: 1, tool: b"propose", map: identity },
    Adapter { version: 1, tool: b"propose_settings", map: identity },
    Adapter { version: 1, tool: b"read_docs", map: identity },
    Adapter { version: 1, tool: b"settings", map: identity },
    Adapter { version: 1, tool: b"subscribe", map: identity },
    Adapter { version: 2, tool: b"amend", map: identity },
    Adapter { version: 2, tool: b"decided", map: identity },
    Adapter { version: 2, tool: b"delegate", map: identity },
    Adapter { version: 2, tool: b"introduce", map: identity },
    Adapter { version: 2, tool: b"message", map: legacy_message },
    Adapter { version: 2, tool: b"note", map: identity },
    Adapter { version: 2, tool: b"propose", map: identity },
    Adapter { version: 2, tool: b"propose_settings", map: identity },
    Adapter { version: 2, tool: b"read_docs", map: identity },
    Adapter { version: 2, tool: b"settings", map: identity },
    Adapter { version: 2, tool: b"subscribe", map: identity },
    Adapter { version: 3, tool: b"amend", map: identity },
    Adapter { version: 3, tool: b"decided", map: identity },
    Adapter { version: 3, tool: b"delegate", map: identity },
    Adapter { version: 3, tool: b"introduce", map: identity },
    Adapter { version: 3, tool: b"message", map: legacy_message },
    Adapter { version: 3, tool: b"note", map: identity },
    Adapter { version: 3, tool: b"propose", map: identity },
    Adapter { version: 3, tool: b"propose_settings", map: identity },
    Adapter { version: 3, tool: b"read_docs", map: identity },
    Adapter { version: 3, tool: b"settings", map: identity },
    Adapter { version: 3, tool: b"subscribe", map: identity },
    Adapter { version: 4, tool: b"finding", map: identity },
    Adapter { version: 4, tool: b"follow", map: identity },
    Adapter { version: 4, tool: b"goal", map: identity },
    Adapter { version: 4, tool: b"red", map: identity },
    Adapter { version: 4, tool: b"read_task", map: identity },
    Adapter { version: 4, tool: b"remember", map: identity },
    Adapter { version: 4, tool: b"read_items", map: identity },
    Adapter { version: 4, tool: b"read_item", map: identity },
    Adapter { version: 4, tool: b"read_pull", map: identity },
    Adapter { version: 4, tool: b"read_pull_for", map: identity },
    Adapter { version: 4, tool: b"read_reviews", map: identity },
    Adapter { version: 4, tool: b"read_statuses", map: identity },
    Adapter { version: 4, tool: b"read_remarks", map: identity },
    Adapter { version: 4, tool: b"read_branch", map: identity },
    Adapter { version: 4, tool: b"read_branches", map: identity },
    Adapter { version: 4, tool: b"read_pull_files", map: identity },
    Adapter { version: 4, tool: b"read_compare", map: identity },
    Adapter { version: 4, tool: b"read_checks", map: identity },
    Adapter { version: 4, tool: b"read_file", map: identity },
    Adapter { version: 4, tool: b"read_job", map: identity },
    Adapter { version: 4, tool: b"read_protection", map: identity },
    Adapter { version: 4, tool: b"read_settings", map: identity },
    Adapter { version: 4, tool: b"read_collaborators", map: identity },
    Adapter { version: 4, tool: b"read_permission", map: identity },
    Adapter { version: 4, tool: b"amend", map: identity },
    Adapter { version: 4, tool: b"decided", map: identity },
    Adapter { version: 4, tool: b"delegate", map: identity },
    Adapter { version: 4, tool: b"introduce", map: identity },
    Adapter { version: 4, tool: b"message", map: legacy_message },
    Adapter { version: 4, tool: b"note", map: identity },
    Adapter { version: 4, tool: b"propose", map: identity },
    Adapter { version: 4, tool: b"propose_settings", map: identity },
    Adapter { version: 4, tool: b"read_docs", map: identity },
    Adapter { version: 4, tool: b"settings", map: identity },
    Adapter { version: 4, tool: b"subscribe", map: identity },
    Adapter { version: 5, tool: b"amend", map: identity },
    Adapter { version: 5, tool: b"cancel", map: identity },
    Adapter { version: 5, tool: b"change", map: identity },
    Adapter { version: 5, tool: b"decide", map: identity },
    Adapter { version: 5, tool: b"decide_escalation", map: identity },
    Adapter { version: 5, tool: b"decided", map: identity },
    Adapter { version: 5, tool: b"delegate", map: identity },
    Adapter { version: 5, tool: b"document", map: identity },
    Adapter { version: 5, tool: b"effect_forge", map: identity },
    Adapter { version: 5, tool: b"finding", map: identity },
    Adapter { version: 5, tool: b"follow", map: identity },
    Adapter { version: 5, tool: b"goal", map: identity },
    Adapter { version: 5, tool: b"introduce", map: identity },
    Adapter { version: 5, tool: b"message", map: legacy_message },
    Adapter { version: 5, tool: b"note", map: identity },
    Adapter { version: 5, tool: b"propose", map: identity },
    Adapter { version: 5, tool: b"propose_settings", map: identity },
    Adapter { version: 5, tool: b"read_branch", map: identity },
    Adapter { version: 5, tool: b"read_branches", map: identity },
    Adapter { version: 5, tool: b"read_checks", map: identity },
    Adapter { version: 5, tool: b"read_collaborators", map: identity },
    Adapter { version: 5, tool: b"read_compare", map: identity },
    Adapter { version: 5, tool: b"read_docs", map: identity },
    Adapter { version: 5, tool: b"read_file", map: identity },
    Adapter { version: 5, tool: b"read_item", map: identity },
    Adapter { version: 5, tool: b"read_items", map: identity },
    Adapter { version: 5, tool: b"read_job", map: identity },
    Adapter { version: 5, tool: b"read_permission", map: identity },
    Adapter { version: 5, tool: b"read_protection", map: identity },
    Adapter { version: 5, tool: b"read_pull", map: identity },
    Adapter { version: 5, tool: b"read_pull_files", map: identity },
    Adapter { version: 5, tool: b"read_pull_for", map: identity },
    Adapter { version: 5, tool: b"read_remarks", map: identity },
    Adapter { version: 5, tool: b"read_reviews", map: identity },
    Adapter { version: 5, tool: b"read_settings", map: identity },
    Adapter { version: 5, tool: b"read_statuses", map: identity },
    Adapter { version: 5, tool: b"read_task", map: identity },
    Adapter { version: 5, tool: b"recall", map: identity },
    Adapter { version: 5, tool: b"red", map: identity },
    Adapter { version: 5, tool: b"release", map: identity },
    Adapter { version: 5, tool: b"remember", map: identity },
    Adapter { version: 5, tool: b"see", map: identity },
    Adapter { version: 5, tool: b"settings", map: identity },
    Adapter { version: 5, tool: b"subscribe", map: identity },
    Adapter { version: 5, tool: b"subscribe_forge", map: identity },
    Adapter { version: 5, tool: b"unsubscribe", map: identity },
    Adapter { version: 5, tool: b"withdraw", map: identity },
    Adapter { version: 6, tool: b"settings", map: identity },
    Adapter { version: 6, tool: b"propose_settings", map: identity },
    Adapter { version: 7, tool: b"settings", map: identity },
    Adapter { version: 7, tool: b"propose_settings", map: identity },
    Adapter { version: 8, tool: b"settings", map: identity },
    Adapter { version: 8, tool: b"propose_settings", map: identity },
    // These versions did not offer a recipe; their inputs are still valid without one.
    Adapter { version: 1, tool: b"change", map: identity },
    Adapter { version: 2, tool: b"change", map: identity },
    Adapter { version: 3, tool: b"change", map: identity },
    Adapter { version: 4, tool: b"change", map: identity },
    Adapter { version: 6, tool: b"change", map: identity },
    Adapter { version: 6, tool: b"goal", map: identity },
    Adapter { version: 7, tool: b"change", map: identity },
    Adapter { version: 7, tool: b"goal", map: identity },
    Adapter { version: 8, tool: b"change", map: identity },
    Adapter { version: 8, tool: b"goal", map: identity },
    Adapter { version: 9, tool: b"change", map: identity },
    Adapter { version: 9, tool: b"goal", map: identity },
    Adapter { version: 10, tool: b"change", map: identity },
    Adapter { version: 10, tool: b"goal", map: identity },
    Adapter { version: 11, tool: b"change", map: identity },
    Adapter { version: 11, tool: b"goal", map: identity },
    Adapter { version: 12, tool: b"change", map: identity },
    Adapter { version: 12, tool: b"goal", map: identity },
    Adapter { version: 13, tool: b"change", map: identity },
    Adapter { version: 13, tool: b"goal", map: identity },
    // v15 adds optional standing-role start values.
    Adapter { version: 14, tool: b"change", map: identity },
    Adapter { version: 14, tool: b"goal", map: identity },
    // v14 explains which classes `under` names; the old input maps unchanged.
    Adapter { version: 6, tool: b"decided", map: identity },
    Adapter { version: 7, tool: b"decided", map: identity },
    Adapter { version: 8, tool: b"decided", map: identity },
    Adapter { version: 9, tool: b"decided", map: identity },
    Adapter { version: 10, tool: b"decided", map: identity },
    Adapter { version: 11, tool: b"decided", map: identity },
    Adapter { version: 12, tool: b"decided", map: identity },
    Adapter { version: 13, tool: b"decided", map: identity },
    Adapter { version: 14, tool: b"decided", map: identity },
    Adapter { version: 15, tool: b"decided", map: identity },
    Adapter { version: 16, tool: b"decided", map: identity },
    Adapter { version: 17, tool: b"decided", map: identity },
    // v18–v23 describe `under` differently but accept the same input as v24.
    Adapter { version: 18, tool: b"decided", map: identity },
    Adapter { version: 19, tool: b"decided", map: identity },
    Adapter { version: 20, tool: b"decided", map: identity },
    Adapter { version: 21, tool: b"decided", map: identity },
    Adapter { version: 22, tool: b"decided", map: identity },
    Adapter { version: 23, tool: b"decided", map: identity },
    Adapter { version: 6, tool: b"message", map: legacy_message },
    Adapter { version: 7, tool: b"message", map: legacy_message },
    Adapter { version: 8, tool: b"message", map: legacy_message },
    Adapter { version: 9, tool: b"message", map: legacy_message },
    Adapter { version: 10, tool: b"message", map: legacy_message },
    Adapter { version: 11, tool: b"message", map: legacy_message },
    Adapter { version: 12, tool: b"message", map: legacy_message },
    Adapter { version: 13, tool: b"message", map: legacy_message },
    Adapter { version: 14, tool: b"message", map: legacy_message },
    Adapter { version: 15, tool: b"message", map: legacy_message },
    Adapter { version: 16, tool: b"message", map: question_message },
    Adapter { version: 17, tool: b"message", map: question_message },
    Adapter { version: 18, tool: b"message", map: question_message },
    Adapter { version: 19, tool: b"message", map: question_message },
    // v29 narrows until; old calls still reach admission with their instant.
    Adapter { version: 20, tool: b"message", map: kept_deferral },
    Adapter { version: 21, tool: b"message", map: kept_deferral },
    Adapter { version: 22, tool: b"message", map: kept_deferral },
    Adapter { version: 23, tool: b"message", map: kept_deferral },
    Adapter { version: 24, tool: b"message", map: kept_deferral },
    Adapter { version: 25, tool: b"message", map: kept_deferral },
    Adapter { version: 26, tool: b"message", map: kept_deferral },
    Adapter { version: 27, tool: b"message", map: kept_deferral },
    Adapter { version: 28, tool: b"message", map: kept_deferral },
    Adapter { version: 23, tool: b"finding", map: kept_deferral },
    Adapter { version: 24, tool: b"finding", map: kept_deferral },
    Adapter { version: 25, tool: b"finding", map: kept_deferral },
    Adapter { version: 26, tool: b"finding", map: kept_deferral },
    Adapter { version: 27, tool: b"finding", map: kept_deferral },
    Adapter { version: 28, tool: b"finding", map: kept_deferral },
    // v29 adds an optional wake mark. Old inputs default to unmarked or unchanged.
    Adapter { version: 22, tool: b"start", map: identity },
    Adapter { version: 23, tool: b"start", map: identity },
    Adapter { version: 24, tool: b"start", map: identity },
    Adapter { version: 25, tool: b"start", map: identity },
    Adapter { version: 26, tool: b"start", map: identity },
    Adapter { version: 27, tool: b"start", map: identity },
    Adapter { version: 28, tool: b"start", map: identity },
    Adapter { version: 6, tool: b"delegate", map: identity },
    Adapter { version: 7, tool: b"delegate", map: identity },
    Adapter { version: 8, tool: b"delegate", map: identity },
    Adapter { version: 9, tool: b"delegate", map: identity },
    Adapter { version: 10, tool: b"delegate", map: identity },
    Adapter { version: 11, tool: b"delegate", map: identity },
    Adapter { version: 12, tool: b"delegate", map: identity },
    Adapter { version: 13, tool: b"delegate", map: identity },
    Adapter { version: 14, tool: b"delegate", map: identity },
    Adapter { version: 15, tool: b"delegate", map: identity },
    Adapter { version: 16, tool: b"delegate", map: identity },
    Adapter { version: 17, tool: b"delegate", map: identity },
    Adapter { version: 18, tool: b"delegate", map: identity },
    Adapter { version: 19, tool: b"delegate", map: identity },
    Adapter { version: 20, tool: b"delegate", map: identity },
    Adapter { version: 21, tool: b"delegate", map: identity },
    Adapter { version: 22, tool: b"delegate", map: identity },
    Adapter { version: 23, tool: b"delegate", map: identity },
    Adapter { version: 24, tool: b"delegate", map: identity },
    Adapter { version: 25, tool: b"delegate", map: identity },
    Adapter { version: 26, tool: b"delegate", map: identity },
    Adapter { version: 27, tool: b"delegate", map: identity },
    Adapter { version: 28, tool: b"delegate", map: identity },
    Adapter { version: 6, tool: b"amend", map: identity },
    Adapter { version: 7, tool: b"amend", map: identity },
    Adapter { version: 8, tool: b"amend", map: identity },
    Adapter { version: 9, tool: b"amend", map: identity },
    Adapter { version: 10, tool: b"amend", map: identity },
    Adapter { version: 11, tool: b"amend", map: identity },
    Adapter { version: 12, tool: b"amend", map: identity },
    Adapter { version: 13, tool: b"amend", map: identity },
    Adapter { version: 14, tool: b"amend", map: identity },
    Adapter { version: 15, tool: b"amend", map: identity },
    Adapter { version: 16, tool: b"amend", map: identity },
    Adapter { version: 17, tool: b"amend", map: identity },
    Adapter { version: 18, tool: b"amend", map: identity },
    Adapter { version: 19, tool: b"amend", map: identity },
    Adapter { version: 20, tool: b"amend", map: identity },
    Adapter { version: 21, tool: b"amend", map: identity },
    Adapter { version: 22, tool: b"amend", map: identity },
    Adapter { version: 23, tool: b"amend", map: identity },
    Adapter { version: 24, tool: b"amend", map: identity },
    Adapter { version: 25, tool: b"amend", map: identity },
    Adapter { version: 26, tool: b"amend", map: identity },
    Adapter { version: 27, tool: b"amend", map: identity },
    Adapter { version: 28, tool: b"amend", map: identity },
];
const CONTRACT: Contract =
    Contract { floor: crate::wire::FLOOR, current: crate::wire::VERSION, kept: KEPT, adapters: ADAPTERS };

/// Decode a call by the contract its run's charter named, then by current code.
pub fn call_for_contract(
    version: u16,
    name: run::CallName,
    tool: &[u8],
    input: &run::HostInput,
    models: &[engine::Model],
    catalogue: &[jig_domain_core::settings::CatalogueModel],
    repositories: &[engine::RepositoryIdentity],
) -> Result<Decoded, Problem> {
    CONTRACT.call(version, name, tool, input, models, catalogue, repositories)
}

struct Contract {
    floor: u16,
    current: u16,
    kept: &'static [&'static str],
    adapters: &'static [Adapter],
}

// Section 7's adapter table names pure mapping functions, with no captured state.
struct Adapter {
    version: u16,
    tool: &'static [u8],
    map: fn(&[u8], &run::HostInput) -> Result<Mapped, Problem>,
}

struct Mapped {
    tool: Box<[u8]>,
    input: run::HostInput,
    kept_until: bool,
}

#[expect(clippy::unnecessary_wraps, reason = "adapters share a fallible mapping signature")]
fn identity(tool: &[u8], input: &run::HostInput) -> Result<Mapped, Problem> {
    Ok(Mapped { tool: tool.into(), input: input.clone(), kept_until: false })
}

fn kept_deferral(tool: &[u8], input: &run::HostInput) -> Result<Mapped, Problem> {
    Ok(Mapped { kept_until: true, ..identity(tool, input)? })
}

// Contracts before v16 did not offer the defer form.
fn legacy_message(tool: &[u8], input: &run::HostInput) -> Result<Mapped, Problem> {
    let value = crate::json::parse(input.bytes())?;
    if let Some(crate::json::Value::String(form)) = value.field(b"form")?
        && form.as_ref() == b"defer"
    {
        return Err(Problem::Range(b"form"));
    }
    identity(tool, input)
}

// v16–v19 defer only by question number and asker.
fn question_message(tool: &[u8], input: &run::HostInput) -> Result<Mapped, Problem> {
    let value = crate::json::parse(input.bytes())?;
    if value.field(b"holding")?.is_some() {
        return Err(Problem::Range(b"holding"));
    }
    kept_deferral(tool, input)
}

impl Contract {
    fn text(&self, version: u16) -> &str {
        let position = version.checked_sub(1).expect("contract versions start at 1");
        self.kept.get(usize::from(position)).expect("each contract version has its kept text")
    }

    #[expect(clippy::manual_find, reason = "step code searches the finite adapter table without closures")]
    fn adapter(&self, version: u16, tool: &[u8]) -> Option<&Adapter> {
        for adapter in self.adapters {
            if adapter.version == version && adapter.tool == tool {
                return Some(adapter);
            }
        }
        None
    }

    fn unchanged(&self, version: u16, tool: &[u8]) -> bool {
        let old = tool_lines(self.text(version), tool);
        !old.is_empty() && old == tool_lines(self.text(self.current), tool)
    }

    #[expect(clippy::too_many_arguments, reason = "dispatch preserves the configured current decoder's context")]
    fn call(
        &self,
        version: u16,
        name: run::CallName,
        tool: &[u8],
        input: &run::HostInput,
        models: &[engine::Model],
        catalogue: &[jig_domain_core::settings::CatalogueModel],
        repositories: &[engine::RepositoryIdentity],
    ) -> Result<Decoded, Problem> {
        if version < self.floor || version > self.current {
            let mut text = Text::new();
            text.add(b"this run's host tools are version ")?;
            text.number(u64::from(version))?;
            text.add(b"; this engine answers ")?;
            text.number(u64::from(self.floor))?;
            text.add(b"..")?;
            text.number(u64::from(self.current))?;
            return Ok(Decoded::Answered(text.finish(true)?));
        }
        if version == self.current || self.unchanged(version, tool) {
            return crate::call_in(name, tool, input, models, catalogue, repositories);
        }
        let adapter = self.adapter(version, tool).ok_or(Problem::UnknownTool)?;
        let mapped = (adapter.map)(tool, input)?;
        if mapped.kept_until {
            return crate::calls::kept_deferral_call(name, &mapped.tool, &mapped.input);
        }
        crate::call_in(name, &mapped.tool, &mapped.input, models, catalogue, repositories)
    }

    #[cfg(test)]
    fn check(&self) -> Result<(), Box<[u8]>> {
        for version in self.floor..self.current {
            for line in self.text(version).lines() {
                let tool = declaration_name(line);
                if !self.unchanged(version, &tool) && self.adapter(version, &tool).is_none() {
                    let mut text = Text::new();
                    text.add(b"host tool ").expect("fixed diagnostic");
                    text.add(&tool).expect("kept tool name");
                    text.add(b" in version ").expect("fixed diagnostic");
                    text.number(u64::from(version)).expect("version digits");
                    text.add(b" needs an adapter, or the floor raised by a breaking move").expect("fixed diagnostic");
                    return Err(text.finish(true).expect("bounded diagnostic").into_parts().0);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
fn declaration_name(line: &str) -> Box<[u8]> {
    crate::json::parse(line.as_bytes())
        .expect("kept contract declaration is JSON")
        .required(b"name")
        .expect("declaration has a name")
        .text(b"name")
        .expect("declaration name is text")
}

fn tool_lines(text: &str, tool: &[u8]) -> Box<[Box<[u8]>]> {
    use skein_json::writer::{Encoder, Limits};

    let limits = Limits { depth: 1, length: u32::MAX };
    let mut measure = Encoder::measure(&limits);
    measure.string(tool);
    let mut out = Encoder::write(measure.measured().expect("tool name fits u32"), &limits);
    out.string(tool);
    let quoted = out.finish();
    let mut lines = List::with_capacity(u32::try_from(text.lines().count()).expect("kept declarations fit u32"));
    for line in text.lines() {
        // wire::declaration writes the name first. Compare its encoded string, not the schema's JSON.
        if let Some(rest) = line.as_bytes().strip_prefix(br#"{"name":"#)
            && let Some(rest) = rest.strip_prefix(quoted.as_ref())
            && rest.starts_with(b",\"effect\":")
        {
            lines.push(line.as_bytes().into()).expect("one slot per kept declaration");
        }
    }
    lines.into_boxed()
}

#[cfg(test)]
#[path = "tests/contract.rs"]
mod tests;
