//! The owner of a project who holds no deployment role turns its status agent on, as its settings let them; a
//! person with no role in it is refused.
//! A port of the engine side of `status.rs`'s `config_status_agent_works_for_a_project_owner_without_a_deployment_role`.
//!
//! The port drops Config's reading of the switch and the answer it shows, which `temper-client-domain`'s
//! `how.rs` tests tell.
use temper_engine_kit::{Role, deploy_with};

#[test]
fn a_project_owner_without_a_deployment_role_turns_the_status_agent_on() {
    let mut d = deploy_with(|limits| limits.collaborator_roles = true);
    let owner = d.owner();
    let project_owner = d.sign_in_person("project-owner");
    let stranger = d.sign_in_person("stranger");
    d.set_roles(owner, &[(owner, Role::Maintainer)]).expect("the deployment owner steps down");
    d.own_project(project_owner);
    assert!(!d.status(project_owner).agent_on);
    d.enable_status_agent(stranger).expect_err("a person with no role in the project is refused");
    assert!(!d.status(project_owner).agent_on);
    d.enable_status_agent(project_owner).expect("the project's owner turns it on");
    assert!(d.status(project_owner).agent_on, "the engine kept the switch");
}
