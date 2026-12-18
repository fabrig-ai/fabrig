//! The picker lists every repository an accepted installation reaches, page after page, and none for one that
//! reaches nothing.
use temper_engine_kit::deploy;

#[test]
fn an_installation_reaching_many_repositories_lists_them_page_after_page() {
    let mut d = deploy();
    let acme = d.github_account("acme");
    let empty = d.github_account("empty");
    let app = d.github_app(acme, "acme-app");
    let names: Vec<String> = (1..=6).map(|number| format!("repo-{number}")).collect();
    let repositories: Vec<u32> = names.iter().map(|name| d.github_repository("acme", name)).collect();
    let many = d.install(app, acme, &repositories);
    let none = d.install(app, empty, &[]);
    let forge = d.paste_app(app);
    d.accept(forge, many);
    d.accept(forge, none);
    let listed = d.reachable(forge, many);
    assert_eq!(listed.len(), 6, "every repository is listed: {listed:?}");
    for name in &names {
        assert!(listed.iter().any(|listed| listed.as_ref() == name.as_bytes()), "{name} is listed");
    }
    assert!(d.reachable(forge, none).is_empty(), "an installation reaching nothing lists nothing");
}
