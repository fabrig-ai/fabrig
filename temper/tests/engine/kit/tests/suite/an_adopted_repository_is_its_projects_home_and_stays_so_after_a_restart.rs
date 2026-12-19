//! A person adopts a repository as the home of a new project: the project's page lists it as the home, and after
//! the deployment restarts the page lists it still.
use temper_engine_kit::{ApplicationOutcome, Listed, deploy};

#[test]
fn an_adopted_repository_is_its_projects_home_and_stays_so_after_a_restart() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let ann = d.forgejo_user("ann", false);
    let repository = u32::try_from(d.forgejo_repository(ann, "app")).expect("a repository number");
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, None);
    let project = d.project_named("ann-app");
    let outcome = d.adopt_forgejo_into(forge, project, "ann", "app", true);
    assert!(matches!(outcome, ApplicationOutcome::Adopted(_)), "adopted: {outcome:?}");
    let home = Listed { home: true, owned: true, forge, repository };
    assert_eq!(d.project_page_repositories(project), [home], "the repository is the project's one, and its home");
    d.restart();
    assert_eq!(d.project_page_repositories(project), [home], "the page lists it still after a restart");
}
