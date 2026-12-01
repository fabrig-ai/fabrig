//! The host tools manifest's dependency keys.

pub(crate) fn smith_dependency(source: &str) -> Option<&str> {
    source.lines().find(|line| line.trim().starts_with("smith-"))
}

pub(crate) fn other_jig_dependency(source: &str) -> Option<String> {
    crate::manifest::parse_manifest("jig-protocol-tools/Cargo.toml".into(), source)
        .dependencies
        .into_iter()
        .find(|name| name.starts_with("jig-") && name != "jig-domain-core-vocabulary")
}

#[test]
fn tools_fixture_refuses_smith_and_nonowner_jig_keys() {
    let smith = "smith-charter.workspace = true";
    let other = "jig-domain-host.workspace = true";
    let allowed = "jig-domain-core-vocabulary.workspace = true\nskein-lib.workspace = true";
    for (dependencies, smith_line, other_line) in
        [(smith, Some(smith), None), (other, None, Some("jig-domain-host")), (allowed, None, None)]
    {
        let source = format!("[package]\nname = \"jig-protocol-tools\"\n[dependencies]\n{dependencies}\n");
        assert_eq!(smith_dependency(&source), smith_line);
        assert_eq!(other_jig_dependency(&source).as_deref(), other_line);
    }
}
