//! A person asks a connected managed forge to copy a public repository: the copy holds the source's main and the
//! starter workflow, and is adopted as the home of a project of its own.
use temper_engine_kit::{MakeAnswer, deploy};

const STARTER: &str = ".forgejo/workflows/ci.yml";

#[test]
fn copying_a_public_repository_on_a_connected_managed_forge_makes_it() {
    let mut d = deploy();
    let root = d.forgejo_user("root", true);
    let token = d.forgejo_token(root, "admin");
    let forge = d.connect_managed(&token, Some(("work", "hello", "docker")));
    let source = d.forgejo_public_repository("upstream", "starter", &[("src/lib.rs", "pub fn lib() {}\n")]);
    assert_eq!(d.make_repository(forge, "work", "copied", Some(&source)), MakeAnswer::Kept);
    assert!(d.forgejo_has("work/copied"), "the repository exists in its organization");
    assert_eq!(d.forgejo_file("work/copied", "src/lib.rs"), Some(b"pub fn lib() {}\n".to_vec()), "the source's main");
    assert!(d.forgejo_file("work/copied", "README.md").is_some(), "the source's history");
    let starter = d.forgejo_file("work/copied", STARTER).expect("the starter on main");
    assert!(String::from_utf8_lossy(&starter).contains("runs-on: docker\n"), "the runner label is the forge's");
    assert_eq!(d.forgejo_grant("work/copied", "temper"), temper_engine_kit::Permission::Write);
    assert!(d.making(forge).is_empty(), "the row ends once the repository is adopted");
    assert!(d.is_adopted(forge, "work/copied"), "the made repository is adopted");
}
