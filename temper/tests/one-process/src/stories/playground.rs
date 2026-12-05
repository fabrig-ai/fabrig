//! The native visitor's walk (temper/docs/design/playground.md, 2, 5.2 and 9).
use super::{press, see};
use skein_fake_forge_domain::api;
use skein_fake_person::{Find, Step, Target};
use skein_lib::Duration;
use skein_ui::Role;
use temper_client_domain::Address;

const REPOSITORY: &[u8] = b"playground/widget";

#[derive(Debug)]
pub struct Outcome {
    pub main: u64,
    pub csv: bool,
    pub green: bool,
    pub answered: u32,
}

fn scripts() -> &'static serde_json::Value {
    static SCRIPTS: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    SCRIPTS.get_or_init(|| serde_json::from_slice(temper_playground::stories::A.llm).expect("story A's scripts"))
}

pub(crate) fn codec() -> jig_protocol_store::codec::View {
    static CODEC: std::sync::OnceLock<jig_protocol_store::codec::View> = std::sync::OnceLock::new();
    *CODEC.get_or_init(|| {
        let deployment = temper_playground::stories::A.configuration();
        let engine = temper_playground::documents::settings::configuration(&deployment);
        jig_protocol_store::codec::limits(&engine.limits.core).expect("story A's stored records")
    })
}

pub(crate) fn person() -> (Vec<Step<Address>>, Vec<u32>) {
    person_for(None)
}

/// The store sampler needs one completed copy chat, not a landing.
pub(crate) fn one_reply() -> (Vec<Step<Address>>, Vec<u32>) {
    person_for(Some("Add a dark theme to widget"))
}

pub(crate) fn enter() -> Vec<Step<Address>> {
    vec![
        Step::Go { address: Address::Welcome { step: temper_client_domain::Step::Welcome } },
        see(Find::named(Role::Button, b"Try the playground")),
        press(Role::Button, b"Try the playground"),
        // The running playground opens its guide at the project's Home.
        see(Find::exactly_named(Role::Dialog, b"This is the playground")),
        press(Role::Button, b"Close playground guide"),
        see(Find::exactly_named(Role::Heading { level: 1 }, b"Demo is ready.")),
        see(Find::text(REPOSITORY)),
    ]
}

pub(crate) fn csv(steps: &mut Vec<Step<Address>>) {
    suggestion(steps, 0, "Add CSV export to widget", &scripts()["asked"][0]);
}

pub(crate) fn accept(steps: &mut Vec<Step<Address>>, title: &[u8], within: Duration) {
    let offers = || Box::new([Target::Role { role: Role::Region, name: b"Offers".as_slice().into() }]);
    steps.push(Step::See { find: Find::text(title).within(offers()), within });
    steps.push(Step::Press { find: Find::exactly_named(Role::Button, b"Accept").within(offers()) });
}

fn suggestion(steps: &mut Vec<Step<Address>>, index: usize, cue: &str, script: &serde_json::Value) {
    let cue = cue.as_bytes();
    steps.push(see(Find::named(Role::Button, cue)));
    steps.push(press(Role::Button, cue));
    let reply = if index == 0 {
        accept(steps, "Change · Export widget's table as CSV".as_bytes(), crate::fixtures::PERSON_WAIT);
        &scripts()["cued"][2]["turns"][3]["lines"][0]["text"]
    } else {
        &script["turns"][0]["lines"][0]["text"]
    };
    steps.push(Step::See {
        find: Find::text(reply.as_str().expect("scripted reply").as_bytes()),
        within: skein_lib::Duration::from_secs(60),
    });
}

fn person_for(only: Option<&str>) -> (Vec<Step<Address>>, Vec<u32>) {
    let scripts = scripts();
    let mut replies = Vec::new();
    let mut steps = enter();
    steps.push(Step::Go { address: Address::NewChat });
    steps.push(see(Find::exactly_named(Role::Heading { level: 1 }, b"New chat")));
    for (index, script) in scripts["asked"].as_array().expect("three suggested requests").iter().enumerate() {
        let cue = script["cue"].as_str().expect("suggestion");
        if only.is_some_and(|wanted| wanted != cue) {
            continue;
        }
        if !replies.is_empty() {
            steps.push(Step::Go { address: Address::NewChat });
        }
        suggestion(&mut steps, index, cue, script);
        replies.push(u32::try_from(steps.len() - 1).expect("reply step"));
    }
    (steps, replies)
}

pub(crate) fn failed(now: skein_lib::Time, step: u32, why: &skein_fake_person::Why, tree: &skein_ui::Tree) {
    if !super::playground() {
        return;
    }
    eprintln!("story A at {} ns: person step {step}: {why:?}", now.as_nanos());
    for node in tree.nodes() {
        if let Some(name) = &node.name {
            eprintln!("story A page {:?}: {}", node.role, String::from_utf8_lossy(name));
        }
    }
    crate::world::playground_records();
}

pub(crate) fn outcome(transport: &temper_fake_git_hosted::Typed) -> Outcome {
    let forge = transport.forge.borrow();
    let api::Answer::Commit(main) = forge
        .domain
        .inspect(&forge.config, REPOSITORY, &api::Read::Branch { branch: b"main".as_slice().into() })
        .expect("widget's main")
    else {
        panic!("branch commit")
    };
    let object = forge.domain.object(main).expect("main's object");
    let scripts = scripts();
    let edited = scripts["cued"][0]["turns"][1]["lines"][0]["arguments"]["edits"][0]["new"].as_str().expect("CSV edit");
    let csv = object
        .tree
        .get(b"src/main.rs".as_slice())
        .is_some_and(|content| skein_lib::bytes::find(content, edited.as_bytes()).is_some());
    let api::Answer::Checks(checks) =
        forge.domain.inspect(&forge.config, REPOSITORY, &api::Read::Checks { commit: main }).expect("main's CI")
    else {
        panic!("checks")
    };
    let green = !checks.is_empty() && checks.iter().all(|check| check.status.state == api::Check::Passed);
    Outcome { main, csv, green, answered: crate::world::playground_answers() }
}
