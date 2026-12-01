//! Profile figures and smith's override declarations (tools/repository-step/design.md, 3).
#![cfg(test)]

use std::fs;

use skein_scratch::paths;
use temper_engine_domain_forge_vocabulary::settings::agents::PROFILE_FIGURES;

#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test reads source text and collects both lists of figures for comparison"
)]
#[test]
fn profile_figure_names_follow_smiths_integer_overrides() {
    let root = paths::workspace();
    let document = fs::read_to_string(root.join("smith/crates/smith-agent-document/src/config/document.rs"))
        .expect("read smith's override declarations");
    let mut expected = Vec::new();
    for (group, record) in [("declared", "DeclaredOverrides"), ("policy", "PolicyOverrides")] {
        let body = document.split_once(&format!("struct {record} {{")).expect(record).1;
        let (body, _) = body.split_once('}').expect("end of override declaration");
        for line in body.lines() {
            if let Some(line) = line.trim().strip_prefix("pub(super) ") {
                let (name, ty) = line.split_once(": ").expect("override field and type");
                let maximum = match ty {
                    "Option<u32>," => u64::from(u32::MAX),
                    "Option<u64>," => u64::MAX,
                    _ => continue,
                };
                expected.push((format!("{group}.{name}"), maximum));
            }
        }
    }
    let mut actual: Vec<_> = PROFILE_FIGURES
        .iter()
        .map(|&(name, maximum)| (String::from_utf8(name.to_vec()).expect("UTF-8 profile name"), maximum))
        .collect();
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}
