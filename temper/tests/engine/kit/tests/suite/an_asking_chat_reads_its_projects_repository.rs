//! A chat that asks temper is told the repositories of its project: the forge's host, the name there and the
//! branch its work lands in.
//!
//! A port of `configuring.rs`'s `an_asking_chat_names_a_repository_as_the_inventory_does` and
//! `an_asking_chat_discovers_the_forge_host_for_charter_documents`, as to what the inventory names. That a forge
//! names a person of its own only where it is owned and given a login is `temper-engine-domain-forge`'s
//! (`a_forge_names_a_person_of_its_own_only_when_owned_and_given_a_login`).
use temper_engine_kit::{Ask, CHAT, Repository, deploy};

#[test]
fn an_asking_chat_reads_its_projects_repository() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Where does our code live"));
    let told = d.see(chat, "settings");
    let repository = Repository { host: "forge.example".into(), name: "org/repo".into(), landing: "main".into() };
    assert_eq!(told.repositories, [repository]);
    assert!(told.forge_people.is_empty(), "a forge that is not the box's own has no person of its own");
}
