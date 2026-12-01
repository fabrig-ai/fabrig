//! The setup page's inline stylesheet and the shared page rules (tools/repository-step/design.md, 3).
#![cfg(test)]

use std::fs;

#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test normalizes whitespace in both stylesheets before comparing their rules"
)]
#[test]
fn the_setup_style_holds_the_pages_sheets_rules() {
    let root = skein_scratch::paths::workspace();
    let sheet = fs::read_to_string(root.join("temper/crates/temper-client-shell-web/files/pages.css"))
        .expect("web shell's page stylesheet");
    let (_, rules) = sheet.split_once("*/").expect("page stylesheet's opening comment");
    let style: String = core::str::from_utf8(temper_engine_service_component::setup::INLINE_STYLE)
        .expect("inline stylesheet is UTF-8")
        .split_whitespace()
        .collect();
    for rule in rules.split_inclusive('}') {
        let rule = rule.trim();
        if rule.is_empty() || rule.starts_with("@font-face") {
            continue;
        }
        let normalized: String = rule.split_whitespace().collect();
        assert!(style.contains(&normalized), "missing stylesheet rule: {rule}");
    }
}
