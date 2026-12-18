//! A person asks a connected managed forge for an empty repository: it is made with the starter workflow beside its
//! README, and adopted.
use temper_engine_kit::{MakeAnswer, deploy};

#[test]
fn an_empty_making_makes_the_repository_with_the_starter_workflow() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, Some(("work", "hello", "docker")));
    assert_eq!(d.make_repository(forge, "work", "fresh", None), MakeAnswer::Kept);
    assert_eq!(d.forgejo_added("work/fresh"), ["README.md", ".forgejo/workflows/ci.yml"]);
    let starter = d.forgejo_file("work/fresh", ".forgejo/workflows/ci.yml").expect("the starter on main");
    assert!(String::from_utf8_lossy(&starter).contains("runs-on: docker\n"), "the runner label is the forge's");
    assert_eq!(d.forgejo_grant("work/fresh", "temper"), temper_engine_kit::Permission::Write);
    assert!(d.making(forge).is_empty(), "the row ends once adopted: {:?}", d.making(forge));
    assert!(d.is_adopted(forge, "work/fresh"), "the made repository is adopted");
}
