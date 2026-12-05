//! A coordinator adds a landing dependency to a live report delegate.
use super::{README, admit};
use crate::case::ways;
use serde_json::json;
use skein_fake_llm_domain::api::{Finish, Line, Script, Turn};
use temper_fixtures::landing_story::CODING_WORDS;

// Fresh deployment: coordinator T1, batch e1 T2 and a3 T3; e1's coding child follows.
pub const E1: u64 = 2;
pub const A3: u64 = 3;
pub const REPLY: &str = "Both delegates ended.";
pub const PERSON: &str = "@kept_director Add a landing wait";

#[must_use]
pub fn fixture() -> crate::forge::Fixture {
    crate::forge::Fixture {
        setup: || {
            let mut setup = (super::fixture().setup)();
            let mut recipes = vec![
                ("director", "executor = { agent = 'owner' }\ndelegates = { change = {}, report = {} }"),
                ("report", "executor = { agent = 'owner' }"),
            ];
            recipes.extend_from_slice(ways::BUILD);
            ways::put(&mut setup, &[("kept", "Add a landing dependency", &recipes)]);
            setup
        },
        configure: |value, agent, forge| {
            (super::fixture().configure)(value, agent, forge);
            for project in value["world_settings"]["policies"].as_array_mut().expect("projects") {
                project["policy"]["ceiling"]["tools"] = 7.into();
                project["policy"]["roles"][0]["authority"]["tools"] = 7.into();
            }
            for name in ["tasks.batch", "authority.batch"] {
                value.jig_over(name, 2);
            }
            // One local place keeps the report delegate ahead of its coding dependency.
            value["world_settings"]["local_places"] = 1.into();
            value["world_settings"]["maximum_run_spend"] = 10.into();
            value["world_settings"]["case"] = true.into();
            value["world_settings"]["report_words"] = 128.into();
            value.jig_over("documents.lines", 4);
            for project in value["world_settings"]["policies"].as_array_mut().expect("projects") {
                let mut kinds = project["policy"]["ceiling"]["delegation"]["kinds"].clone();
                kinds
                    .as_array_mut()
                    .expect("kinds")
                    .push(json!({"kind":"charter","number":crate::fixtures::COORDINATOR_CHARTER}));
                project["policy"]["ceiling"]["delegation"]["kinds"] = kinds.clone();
                project["policy"]["roles"][0]["authority"]["delegation"]["kinds"] = kinds;
            }
            crate::fixtures::own_policy(value);
            admit(value);
        },
        ..crate::forge::fixture()
    }
}

fn call(name: &[u8], value: &serde_json::Value) -> Turn {
    Turn {
        lines: Box::new([Line::Call {
            name: name.into(),
            arguments: serde_json::to_vec(value).expect("tool JSON").into_boxed_slice(),
        }]),
        finish: Finish::ToolCalls,
        tokens: 20,
    }
}

#[must_use]
pub fn scripts(_forge: std::net::SocketAddr) -> Box<[Script]> {
    let mut scripts = super::scripts(README).into_vec();
    scripts.insert(
        0,
        Script {
            pace: None,
            cue: PERSON.as_bytes().into(),
            turns: Box::new([
                call(
                    b"start",
                    &json!({"batch":[
                        {"recipe":"change","words":CODING_WORDS},
                        {"recipe":"report","words":"@kept_a3 Continue after landing"}
                    ]}),
                ),
                call(
                    b"amend",
                    &json!({"target":A3,"revision":0,"amendment":{
                "dependencies":[E1],"reason":"a3 must wait for e1 landing"}}),
                ),
                Turn {
                    lines: Box::new([
                        Line::Text { text: b"Started and amended; waiting.".as_slice().into() },
                        Line::Call { name: b"wait".as_slice().into(), arguments: b"{}".as_slice().into() },
                    ]),
                    finish: Finish::ToolCalls,
                    tokens: 20,
                },
                call(b"finish", &json!({"form":"report","text":REPLY,"fields":{}})),
            ]),
        },
    );
    scripts.push(Script {
        pace: None,
        cue: b"@kept_a3".as_slice().into(),
        turns: Box::new([call(
            b"finish",
            &json!({"form":"report","text":"After Met: the change landed; a3 is done.","fields":{}}),
        )]),
    });
    scripts.into_boxed_slice()
}
