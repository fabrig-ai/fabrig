//! The native person's stories (temper/docs/design/playground.md, 5.2 and 9).

use skein_fake_person::{Find, Step, Target};
use skein_lib::Duration;
use skein_ui::Role;
use temper_client_domain::Address;

// The scripted CSV reply follows the change's CI, review and landing.
const WAIT: Duration = Duration::from_secs(60);

/// The three suggested requests, each reply read, and the CSV change seen landed in its chat.
#[must_use]
pub fn a_arrival() -> Box<[Step<Address>]> {
    Box::new([
        Step::Go { address: Address::Welcome { step: temper_client_domain::Step::Welcome } },
        see(Find::named(Role::Button, b"Try the playground")),
        press(Role::Button, b"Try the playground"),
        see(Find::exactly_named(Role::Dialog, b"This is the playground")),
        see(Find::text(b"Demo is ready.")),
    ])
}

/// Story A's work, after the home repository has been read.
#[must_use]
pub fn a() -> Vec<Step<Address>> {
    let scripts: serde_json::Value =
        serde_json::from_slice(temper_playground::stories::A.llm).expect("story A's scripts");
    let mut steps = vec![
        press(Role::Button, b"Close playground guide"),
        press(Role::Button, b"New chat"),
        press(Role::Link, b"Chat in the browser instead"),
        see(Find::named(Role::Button, b"Add CSV export to widget")),
        see(Find::text(b"playground/widget")),
    ];
    for (index, script) in scripts["asked"].as_array().expect("three suggested requests").iter().enumerate() {
        if index > 0 {
            steps.push(new_chat());
            steps.push(see(Find::named(Role::Button, script["cue"].as_str().expect("suggestion").as_bytes())));
        }
        steps.push(press(Role::Button, script["cue"].as_str().expect("suggestion").as_bytes()));
        let reply = if index == 0 {
            let offer = || Box::new([Target::Role { role: Role::Region, name: b"Offers".as_slice().into() }]);
            steps.push(see(Find::text("Change · Export widget's table as CSV".as_bytes()).within(offer())));
            let accept = Find::exactly_named(Role::Button, b"Accept").within(offer());
            steps.push(see(accept.clone()));
            steps.push(Step::Press { find: accept });
            &scripts["cued"][2]["turns"][3]["lines"][0]["text"]
        } else {
            &script["turns"][0]["lines"][0]["text"]
        };
        steps.push(see(Find::text(reply.as_str().expect("scripted reply").as_bytes())));
        if index == 0 {
            steps.push(see(Find::exactly_named(Role::Status, b"Landed")));
        }
    }
    steps
}

fn new_chat() -> Step<Address> {
    Step::Go { address: Address::NewChat }
}

fn see(find: Find) -> Step<Address> {
    Step::See { find, within: WAIT }
}

fn press(role: Role, name: &[u8]) -> Step<Address> {
    Step::Press { find: Find::named(role, name) }
}
