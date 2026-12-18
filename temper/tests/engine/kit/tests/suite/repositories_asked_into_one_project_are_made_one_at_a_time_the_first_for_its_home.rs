//! A copy and an empty repository asked into one project of a managed forge are rows for that project, the first
//! for its home and the second beside it: the second waits while the first is made, then both are made and adopted
//! into the project.
use temper_engine_kit::{MakeAnswer, MakingState, deploy};

#[test]
fn repositories_asked_into_one_project_are_made_one_at_a_time_the_first_for_its_home() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, Some(("work", "hello", "docker")));
    let alpha = d.forgejo_public_repository("upstream", "alpha", &[]);
    let project = d.project_named("widgets");
    let first = d.ask_repository_into(forge, project, "work", "alpha", Some(&alpha), true);
    let second = d.ask_repository_into(forge, project, "work", "beta", None, false);
    d.run_until("the first row is begun", |d| {
        d.making_for(forge).iter().any(|row| row.full == "work/alpha" && row.state != MakingState::Waiting)
    });
    let rows = d.making_for(forge);
    let row = |full: &str| rows.iter().find(|row| row.full == full).unwrap_or_else(|| panic!("no row {full}"));
    assert_eq!(row("work/alpha").copy.as_deref(), Some(alpha.as_str()));
    assert_eq!(row("work/alpha").into, Some((project, true)), "the first is for the project's home");
    assert_eq!(row("work/beta").copy, None, "the second is empty");
    assert_eq!(row("work/beta").into, Some((project, false)), "the second is beside it");
    assert_eq!(row("work/beta").state, MakingState::Waiting, "the second waits while the first is made");
    d.run_until_quiet();
    assert_eq!((d.answered_into(first), d.answered_into(second)), (MakeAnswer::Kept, MakeAnswer::Kept));
    assert_eq!(d.making_for(forge), []);
    assert_eq!(
        (d.adopted_into(forge, "work/alpha"), d.adopted_into(forge, "work/beta")),
        (vec![project], vec![project])
    );
}
