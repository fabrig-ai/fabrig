//! A chat that asks temper is told which people hold a role in its project, and no others; only the settings
//! inventory tells it so.
//!
//! A port of `configuring.rs`'s `an_inventory_names_its_own_projects_people`, as to who is named. The text that lists
//! them is `temper-engine-smith`'s (`inventory_people_forms_share_repository_pagination`), and that a read of one
//! setting or of the revisions carries none of it its `an_inventory_context_belongs_to_the_inventory_alone`.
use temper_engine_kit::{Ask, CHAT, Facts, Member, Role, deploy};

#[test]
fn an_asking_chat_reads_who_is_in_its_project() {
    let mut d = deploy();
    let ada = d.sign_in_person("ada");
    d.give_role(ada, Role::Member);
    let _grace = d.sign_in_person("grace");
    let chat = d.work(&CHAT, Ask::words("Who is here"));
    let told = d.see(chat, "settings");
    let people: Vec<_> = told.people.iter().map(|person| (person.login.as_str(), person.role, person.you)).collect();
    assert!(people.contains(&("owner", Role::Owner, true)), "the chat's own person is told: {people:?}");
    assert!(told.people.contains(&Member { party: ada.party, login: "ada".into(), role: Role::Member, you: false }));
    assert!(!people.iter().any(|(login, ..)| *login == "grace"), "a person with no role is not: {people:?}");
    assert_eq!(told.people.iter().filter(|person| person.you).count(), 1);
    for line in ["revisions", "revision 1"] {
        assert_eq!(d.see(chat, line), Facts::default(), "{line} tells no project's people");
    }
}
