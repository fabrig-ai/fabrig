//! The host tools manifest's dependency keys.

pub(crate) fn smith_dependency(source: &str) -> Option<&str> {
    source.lines().find(|line| line.trim().starts_with("smith-"))
}

pub(crate) fn other_jig_dependency(source: &str) -> Option<&str> {
    const OWNERS: &[&str] = &[
        "jig-domain-core-vocabulary",
        "jig-domain-tasks",
        "jig-domain-notes",
        "jig-domain-authority",
        "jig-domain-people",
    ];
    source.lines().find(|line| {
        let Some((name, _)) = line.split_once('=') else { return false };
        let key = name.trim();
        let name = key.strip_suffix(".workspace").unwrap_or(key);
        name.starts_with("jig-") && !OWNERS.contains(&name)
    })
}

#[test]
fn tools_fixture_refuses_smith_and_nonowner_jig_keys() {
    let smith = "smith-charter.workspace = true";
    let other = "jig-domain-host.workspace = true";
    let allowed = "jig-domain-tasks.workspace = true\nskein-lib.workspace = true";
    for (dependencies, smith_line, other_line) in
        [(smith, Some(smith), None), (other, None, Some(other)), (allowed, None, None)]
    {
        let source = format!("[package]\nname = \"jig-protocol-tools\"\n[dependencies]\n{dependencies}\n");
        assert_eq!(smith_dependency(&source), smith_line);
        assert_eq!(other_jig_dependency(&source), other_line);
    }
}
