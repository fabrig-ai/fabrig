//! A task cannot be made to wait for one in another project: the amendment is refused, as for a task its project
//! does not know.
//!
//! A port of `added_deps.rs`'s `a_dependency_in_another_project_is_out_of_reach`. The owner's refusal says the task
//! is unknown to the project and lists none; a task amender's, naming it, is the jig tasks world's
//! `a_party_cannot_add_a_dependency_in_another_project`.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_dependency_in_another_project_is_out_of_reach() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    let installation = d.install(app, account, &[kit]);
    let forge = d.paste_app(app);
    d.accept(forge, installation);
    d.adopt(forge, "acme/kit");
    let project = d.adopted_project("acme/kit");
    let outside = d.work(&CHANGE, Ask::words("Outside").file("outside.md", "words").project(project));
    let inside = d.work(&CHANGE, Ask::words("Inside").file("inside.md", "words"));
    d.next(Who::Task(outside), Act::Wait);
    d.next(Who::Task(inside), Act::Wait);
    d.run_until_quiet();
    let refused = d.try_depend(inside, &[outside]).expect_err("out of reach");
    assert!(refused.contains("Unknown"), "the project does not know the task: {refused}");
    assert!(d.task(inside).hold.is_none(), "the task goes on, waiting for nothing");
}
