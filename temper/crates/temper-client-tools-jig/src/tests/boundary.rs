use super::fixtures;
#[test]
fn no_file_under_jig_names_temper_or_an_item_outside_jig() {
    for (path, text) in &fixtures::sources() {
        // The waiting line names the application's help page (client/ctl/results.md, 1).
        let names = text.to_ascii_lowercase();
        let names = if path == &std::path::PathBuf::from("src/jig/render/document/llm.rs") {
            names
                .replace("see temper help settings for held revisions", "")
                .replace("temper/docs/design/client/ctl/results.md, 1", "")
        } else if path == &std::path::PathBuf::from("src/jig/render/document/result_words.rs") {
            // Result text cites the application's rendering contract.
            names.replacen("temper/docs/design/client/ctl/results.md, 1", "", 1)
        } else if path == &std::path::PathBuf::from("src/jig/render/document.rs") {
            // The task show way lines follow client/ctl/ways.md, 4.
            names.replacen("temper/docs/design/client/ctl/ways.md, 4", "", 1)
        } else if path == &std::path::PathBuf::from("src/jig/render/lists.rs") {
            // The waits read-on names the whole command (temper/docs/design/client/ctl/results.md, 1).
            names.replacen("b\"temper ctl \"", "", 1)
        } else if path == &std::path::PathBuf::from("src/jig/rows.rs") {
            // Help names local recovery and the worker's secret procedure (client/ctl/command-line.md, 1.1; client/ctl/workers.md, 1).
            names
                .replace("temper help server", "")
                .replace("temper ctl dir sign-out", "")
                .replace("temper does not know it", "")
                .replace("temper-box serve or\\nask with", "")
                .replace("temper ctl directory link --out file", "")
                .replace("temper ctl directory party reissue party --out file", "")
        } else {
            names
        };
        // Milestone identity is shared with the pages (client/pages/milestone.md, 1).
        // This module names only its chip predicate.
        let names = if [std::path::PathBuf::from("src/jig/runner/milestone.rs")].contains(path) {
            names
                .replace("temper_client_domain_forge::milestones::template", "")
                .replace("temper_client_domain_forge::milestones::is", "")
        } else {
            names
        };
        assert!(!names.contains("temper"), "{path:?} names temper");
        for (at, _) in text.match_indices("crate::") {
            assert!(text[at..].starts_with("crate::jig"), "{path:?} names an item outside jig");
        }
    }
}
