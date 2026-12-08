//! The deployment list through real ctl and engine settings decisions.
use super::{ClientId, ClientWorld, PROJECT, call, ctl_accept, fixtures, people, restore_configuration};
use serde_json::{Value, json};
use temper_engine_domain_world::{direct::Driver, store::Store};

const OTHER_PROJECT: u32 = 42;
const SELECTOR: &str = "run-confinement";
const TWO_PROJECTS: [u32; 2] = [PROJECT, OTHER_PROJECT];

fn owner() -> (ClientWorld, ClientId) {
    let mut world = fixtures::kinds_world(fixtures::SEED);
    let front = world.front();
    let mut limits = front.engine.env.limits;
    limits.people.initial_owners = 2;
    limits.people.requests = 16;
    limits.people.projects = 3; // Deployment plus the two seeded projects.
    limits.authority.projects = 2;
    limits.settings.history = 4;
    let mut config = restore_configuration(&limits);
    let policy = config.core.seed_projects[0].policy.clone();
    let mut projects = config.core.seed_projects.into_vec();
    projects.push(jig_domain_core::SeedProject { number: OTHER_PROJECT, name: "Project-42".into(), policy });
    config.core.seed_projects = projects.into_boxed_slice();
    let owner = config.core.owners[0].clone();
    config.core.owners = Box::new([owner.clone(), people::InitialOwner { project: 0, ..owner }]);
    let forge = front.engine.forge.take();
    front.engine = Driver::cold(Store::with_limits(&limits), config, &limits);
    front.engine.forge = forge;
    front.engine.settle();
    let agent = fixtures::agent(&mut world);
    (world, agent)
}

fn shown(world: &mut ClientWorld, agent: ClientId) -> Value {
    let words = call(world, agent, &[b"settings", b"show", SELECTOR.as_bytes(), b"--json"]);
    serde_json::from_str(&words).expect("setting JSON")
}

fn change(world: &mut ClientWorld, agent: ClientId, verb: &[u8], against: u64, key: &[u8], items: &[Value]) -> String {
    let mut words = vec![b"settings".as_slice(), verb, b"settings.json"];
    if verb == b"propose" {
        words.push(b"Set the deployment policy");
    }
    let against = against.to_string();
    words.extend([b"--against", against.as_bytes(), b"--key", key]);
    let file = json!({"items":items}).to_string();
    let number = fixtures::give_with_file(world, agent, &words, file.as_bytes());
    let printed = fixtures::answered(world, agent, number);
    assert_eq!(printed.status, 0, "{printed:?}");
    String::from_utf8(printed.stdout.into_vec()).expect("settings result")
}

fn propose(world: &mut ClientWorld, agent: ClientId, against: u64, key: &[u8], item: Value) -> String {
    change(world, agent, b"propose", against, key, &[item])
        .strip_prefix("proposed: ")
        .expect("proposal")
        .split_once(", ")
        .expect("recipient")
        .0
        .to_owned()
}

fn reviewed(world: &mut ClientWorld, agent: ClientId, proposal: &str) -> Value {
    let json = call(world, agent, &[b"proposal", b"show", proposal.as_bytes(), b"--json"]);
    let review: Value = serde_json::from_str(&json).expect("proposal JSON");
    review["action"]["settings"]["application_items"][0].clone()
}

fn initial_card(world: &mut ClientWorld, agent: ClientId) -> Value {
    let read = shown(world, agent);
    let draft = json!({"setting":read["setting"],"set":[OTHER_PROJECT, PROJECT]});
    let proposal = propose(world, agent, read["revision"].as_u64().expect("current revision"), b"initial", draft);
    let item = reviewed(world, agent, &proposal);
    ctl_accept(world, agent, &proposal, b"accept-initial");
    item
}

#[test]
fn run_confinement_defaults_to_two_empty_json_lists() {
    let (mut world, agent) = owner();
    let read = shown(&mut world, agent);
    assert_eq!(read["setting"], json!({"kind":SELECTOR}));
    assert_eq!(read["value"], json!([]));
    assert_eq!(read["inactive"], json!([]));
}

#[test]
fn copying_an_inactive_list_does_not_change_its_revision() {
    let (mut world, agent) = owner();
    let card = initial_card(&mut world, agent);
    let project = PROJECT.to_string();
    call(&mut world, agent, &[b"project", b"delete", project.as_bytes(), b"--key", b"drop-project"]);
    let read = shown(&mut world, agent);
    let text = call(&mut world, agent, &[b"settings", b"show", SELECTOR.as_bytes()]);
    // Both the earlier card and the current value are reusable setting forms.
    // The card's order may differ, but after deletion the two sets still agree.
    assert_eq!(read["value"], json!(TWO_PROJECTS));
    assert_eq!(read["inactive"], json!([PROJECT]));
    assert!(text.contains("[1,42]\ninactive projects: 1\n"), "{text}");
    let copied = json!({"setting":card["setting"],"set":card["value"]});
    let other = json!({"setting":{"kind":"charter-words","number":4},"set":"takes the requested work"});
    let against = read["revision"].as_u64().expect("current revision");
    change(&mut world, agent, b"apply", against, b"apply-both", &[copied, other]);
    let revision = call(&mut world, agent, &[b"revision", b"show", (against + 1).to_string().as_bytes(), b"--json"]);
    assert!(revision.contains("takes the requested work"), "{revision}");
    assert!(!revision.contains(SELECTOR), "unchanged policy must not be a revision item: {revision}");
}

#[test]
fn a_whole_confinement_replacement_can_be_reviewed_and_restored() {
    let (mut world, agent) = owner();
    initial_card(&mut world, agent);
    let read = shown(&mut world, agent);
    let mut projects = read["value"].as_array().expect("whole policy list").clone();
    projects.retain(|number| number != &json!(PROJECT));
    let replacement = json!({"setting":read["setting"],"set":projects});
    let against = read["revision"].as_u64().expect("current revision");
    let proposal = propose(&mut world, agent, against, b"replace", replacement);
    let item = reviewed(&mut world, agent, &proposal);
    assert_eq!(item["now"]["value"]["value"]["application"], json!(TWO_PROJECTS));
    assert_eq!(item["value"], json!([OTHER_PROJECT]));
    ctl_accept(&mut world, agent, &proposal, b"accept-replacement");
    let read = shown(&mut world, agent);
    assert_eq!(read["value"], json!([OTHER_PROJECT]));
    let kept = read["revision"].as_u64().expect("replacement revision");
    let reset = json!({"setting":read["setting"],"edit":"reset"});
    change(&mut world, agent, b"apply", kept, b"reset", &[reset]);
    let kept = kept.to_string();
    let restored = call(
        &mut world,
        agent,
        &[b"revision", b"restore", kept.as_bytes(), b"Restore the replacement", b"--key", b"restore"],
    );
    let proposal = restored
        .strip_prefix("proposed restoring revision ")
        .expect("restore proposed")
        .split_once(" as proposal ")
        .expect("proposal name")
        .1
        .trim_end()
        .strip_suffix(" to role 0")
        .expect("owners");
    assert_eq!(reviewed(&mut world, agent, proposal)["value"], json!([OTHER_PROJECT]));
    ctl_accept(&mut world, agent, proposal, b"accept-restoration");
    assert_eq!(shown(&mut world, agent)["value"], json!([OTHER_PROJECT]));
}
