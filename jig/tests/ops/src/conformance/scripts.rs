//! Scripted worker roles and their task-spec cues (domain/testing.md, 5.1).
use jig_client_test_domain::DIALECT;
use jig_domain_link::{Bounds, EndpointBound};
use skein_lib::{Duration, List, Writer};
use smith_charter::Record;
use smith_transcript::v8 as transcript;

fn verdict(code: &str, text: &str, fields: &[(&str, &str)]) -> Box<[u8]> {
    result(smith_charter::Form::Verdict, Some(code.as_bytes()), text.as_bytes(), fields)
}
/// The run's accepted result, in the record its outcome carries.
pub(super) fn result(
    form: smith_charter::Form,
    label: Option<&[u8]>,
    text: &[u8],
    fields: &[(&str, &str)],
) -> Box<[u8]> {
    let mut list = List::with_capacity(u32::try_from(fields.len()).expect("few fields"));
    for (name, value) in fields {
        list.push(smith_charter::Field { name: name.as_bytes().into(), text: value.as_bytes().into() })
            .expect("counted fields");
    }
    let value = smith_charter::RunResult {
        form,
        label: label.map(Box::from),
        text: text.into(),
        fields: list,
        items: List::with_capacity(0),
    };
    value.encode(&smith_charter::CEILINGS).expect("bounded result")
}

const NOISE_CODE: &str = "1";
const NOISE_TEXT: &str = "known harmless error; noise";
const INCIDENT_CODE: &str = "2";
const INCIDENT_TEXT: &str = "checkout errors";
const INCIDENT_FIELDS: &[(&str, &str)] =
    &[("alerts", "12"), ("environment", "production"), ("service", "checkout"), ("severity", "3")];

fn watch() -> String {
    delegate(
        "watch checkout",
        r#"{"kind":"procedure","connector":1,"code":1}"#,
        80,
        5,
        3,
        false,
        r#"{"name":1,"kind":"bytes","value":"production"},{"name":2,"kind":"bytes","value":"checkout"},{"name":3,"kind":"number","value":1}"#,
        r#", "wake":{"words":{"kind":"immediate"},"notices":{"kind":"immediate"},"news":{"kind":"batch","count":3,"age":1000000000},"results":"last_or_failure","questions":true,"answers":true,"timers":true}"#,
    )
}
fn remediate(client_backed: bool) -> String {
    delegate(
        "restart checkout",
        r#"{"kind":"procedure","connector":2,"code":2}"#,
        10,
        0,
        0,
        !client_backed,
        r#"{"name":1,"kind":"bytes","value":"production"},{"name":2,"kind":"bytes","value":"checkout"},{"name":3,"kind":"number","value":77},{"name":4,"kind":"number","value":7200}"#,
        "",
    )
}
fn provision() -> String {
    format!(
        r#"{{"executor":{{"kind":"procedure","connector":2,"code":{}}},"spec":{{"words":"staging for payments, a week","parameters":[{{"name":1,"kind":"bytes","value":"staging"}},{{"name":2,"kind":"bytes","value":"payments"}},{{"name":3,"kind":"number","value":604800}},{{"name":4,"kind":"number","value":40}},{{"name":5,"kind":"number","value":7200}}]}},"contract":{{"kind":"report","words":128}},"authority":{{"tools":1023,"grants":[{{"connector":2,"kind":4,"segments":["pool"],"terminal":"exact","last":"staging"}},{{"connector":2,"kind":4,"segments":["pool","staging","environment"],"terminal":"open","last":""}}],"delegation":{{"kinds":[],"tasks":0,"depth":0}},"budget":{{"spend":40}},"notes":0}}}}"#,
        jig_ops_domain_infrastructure::PROVISION_CODE,
    )
}

// E is the first delegate in this story. Its creation's purpose is its end.
const ENVIRONMENT_TASK: u64 = 2;
const ENVIRONMENT_END: u64 = 604_800;

fn tear_down() -> String {
    format!(
        r#"{{"executor":{{"kind":"procedure","connector":2,"code":{}}},"spec":{{"words":"tear down staging/payments","parameters":[{{"name":1,"kind":"bytes","value":"staging"}},{{"name":2,"kind":"bytes","value":"payments"}},{{"name":3,"kind":"number","value":{ENVIRONMENT_TASK}}},{{"name":4,"kind":"number","value":{ENVIRONMENT_END}}},{{"name":5,"kind":"number","value":7200}}]}},"contract":{{"kind":"report","words":128}},"authority":{{"tools":1023,"grants":[{{"connector":2,"kind":5,"segments":["pool","staging","environment"],"terminal":"open","last":""}}],"delegation":{{"kinds":[],"tasks":0,"depth":0}},"budget":{{"spend":0}},"notes":0}}}}"#,
        jig_ops_domain_infrastructure::TEAR_DOWN_CODE,
    )
}

#[expect(clippy::too_many_arguments, reason = "the fixture spells out the finite delegate envelope")]
pub fn delegate(
    words: &str,
    executor: &str,
    spend: u64,
    tasks: u32,
    depth: u32,
    production: bool,
    parameters: &str,
    wake: &str,
) -> String {
    let environment = if production { "production" } else { "staging" };
    format!(
        r#"{{"executor":{executor},"spec":{{"words":"{words}","parameters":[{parameters}]}},"contract":{{"kind":"report","words":128}},"authority":{{"tools":1023,"grants":[{{"connector":2,"kind":1,"segments":["env","{environment}","service"],"terminal":"open","last":""}},{{"connector":2,"kind":2,"segments":["env","{environment}","service"],"terminal":"open","last":""}},{{"connector":1,"kind":2,"segments":[],"terminal":"open","last":""}},{{"connector":1,"kind":3,"segments":[],"terminal":"open","last":""}},{{"connector":1,"kind":4,"segments":[],"terminal":"open","last":""}}],"delegation":{{"kinds":[{{"kind":"agent","number":1}},{{"kind":"procedure","number":1}},{{"kind":"procedure","number":2}}],"tasks":{tasks},"depth":{depth}}},"budget":{{"spend":{spend}}},"notes":0}}{wake}}}"#
    )
}
pub fn triage() -> Box<[u8]> {
    let delegate = delegate("triage checkout", r#"{"kind":"agent","charter":1}"#, 60, 0, 0, false, "", "");
    let envelope = delegate.replace(r#""contract":{"kind":"report","words":128}"#, r#""contract":{"kind":"verdict","choices":[{"code":1,"words":128},{"code":2,"words":128,"fields":[{"name":"alerts","max":192},{"name":"environment","max":64},{"name":"service","max":64},{"name":"severity","max":3}]}]}"#);
    format!(r#"{{"batch":[{envelope}]}}"#).into_bytes().into()
}

pub fn lead() -> Box<[u8]> {
    format!(
        r#"{{"batch":[{}]}}"#,
        delegate("@incident_lead", r#"{"kind":"agent","charter":1}"#, 40, 1, 1, false, "", "")
    )
    .into_bytes()
    .into()
}

/// Capabilities of the scripted agent, whose script applies no smaller limits.
#[must_use]
pub fn agent_bounds() -> Bounds {
    Bounds {
        program_endpoints: Box::new([]),
        endpoints: Box::new([EndpointBound { endpoint: 1, window: u32::MAX, output: u32::MAX }]),
        turns: u32::MAX,
        spend: u64::MAX,
        time: Duration::from_nanos(u64::MAX),
        waiting: Duration::from_nanos(u64::MAX),
        checks: Duration::from_nanos(1),
        message_bytes: u32::MAX,
        inbox: u32::MAX,
        unacknowledged: u32::MAX,
        reply_bytes: None,
    }
}

/// Assign the scenario's parts by their task-spec cues, including on resume.
#[expect(clippy::too_many_lines, reason = "the fixture spells out each named worker script")]
pub(super) fn worker_scripts(config: &super::Config) -> Vec<Box<[jig_fake_workers::Script]>> {
    use jig_fake_workers::{Call, Script};
    fn named(cue: &[u8], steps: Vec<Script>) -> Box<[Script]> {
        std::iter::once(Script::ForBrief { contains: cue.into() }).chain(steps).collect()
    }
    fn tool(name: &'static str, input: String) -> Script {
        Script::Call(Call::Tool { tool: name.as_bytes().into(), input: input.into_bytes().into() })
    }
    fn opaque(name: &'static str, input: String) -> Script {
        Script::Call(Call::Opaque {
            name: name.as_bytes().into(),
            tool: name.as_bytes().into(),
            input: input.into_bytes().into(),
            writes: false,
        })
    }
    fn done(outcome: Box<[u8]>) -> Script {
        Script::FinishOutcome { outcome }
    }
    let watch = format!(r#"{{"batch":[{}]}}"#, watch());
    let restart = remediate(config.client_backed);
    let (restart_tool, restart) = if config.client_backed {
        ("delegate", format!(r#"{{"batch":[{restart}]}}"#))
    } else {
        ("propose", format!(r#"{{"action":"batch","reason":"restart checkout in production","batch":[{restart}]}}"#))
    };
    let series = r#"{"environment":"production","service":"checkout","from":0,"through":7200,"max_bytes":256}"#;
    let logs =
        r#"{"environment":"production","service":"checkout","from":0,"through":7200,"max_bytes":256,"filter":""}"#;
    let mut scripts = vec![
        named(
            b"@watch_setup",
            vec![tool("delegate", watch.clone()), script_turn(1, "delegate", watch.as_bytes()), Script::Park],
        ),
        named(
            b"Alerts: 12",
            vec![
                opaque("read_logs", logs.into()),
                script_turn(1, "read_logs", logs.as_bytes()),
                done(verdict(INCIDENT_CODE, INCIDENT_TEXT, INCIDENT_FIELDS)),
            ],
        ),
        named(
            b"Alerts: ",
            vec![
                opaque("read_logs", logs.into()),
                script_turn(1, "read_logs", logs.as_bytes()),
                done(verdict(NOISE_CODE, NOISE_TEXT, &[])),
            ],
        ),
        named(
            b"@incident_lead",
            vec![
                opaque("read_series", series.into()),
                script_turn(1, "read_series", series.as_bytes()),
                tool(restart_tool, restart.clone()),
                script_turn(2, restart_tool, restart.as_bytes()),
                Script::WaitResult,
                // A terminal can only report a read that a turn has already kept.
                script_reply(3, b"checkout recovered after the accepted restart"),
                done(result(smith_charter::Form::Report, None, b"checkout recovered after the accepted restart", &[])),
            ],
        ),
    ];
    if config.story == super::Story::Environment {
        let ready = b"staging/payments is ready for the requested week";
        let provision = format!(
            r#"{{"action":"batch","reason":"staging for payments, a week; maximum cost 40","batch":[{}]}}"#,
            provision()
        );
        let close = format!(
            r#"{{"action":"batch","reason":"an environment and a live delegate","batch":[{},{}]}}"#,
            self::provision(),
            delegate("@keep_delegate", r#"{"kind":"agent","charter":1}"#, 2, 0, 0, false, "", "")
        );
        let teardown =
            format!(r#"{{"action":"batch","reason":"tear down the environment","batch":[{}]}}"#, tear_down());
        scripts.extend([
            named(
                b"@environment_chat",
                vec![
                    tool("propose", provision.clone()),
                    script_turn(1, "propose", provision.as_bytes()),
                    Script::WaitResult,
                    script_reply(2, ready),
                    done(result(smith_charter::Form::Report, None, ready, &[])),
                ],
            ),
            named(
                b"@environment_close",
                vec![
                    tool("propose", close.clone()),
                    script_turn(1, "propose", close.as_bytes()),
                    Script::WaitResult,
                    tool("propose", teardown.clone()),
                    script_turn(2, "propose", teardown.as_bytes()),
                    Script::Wait,
                ],
            ),
            named(b"@keep_delegate", vec![Script::Wait]),
        ]);
    }
    scripts
}

fn script_turn(place: u32, tool: &str, input: &[u8]) -> jig_fake_workers::Script {
    script_completion(
        place,
        transcript::Block::Call(transcript::Call {
            id: format!("call-{place}").into_bytes().into(),
            name: tool.as_bytes().into(),
            input: input.into(),
            replay: None,
        }),
    )
}

fn script_reply(place: u32, reply: &[u8]) -> jig_fake_workers::Script {
    script_completion(place, transcript::Block::Text(transcript::Text { text: reply.into(), replay: None }))
}

fn script_completion(place: u32, block: transcript::Block) -> jig_fake_workers::Script {
    let mut blocks = List::with_capacity(1);
    blocks.push(block).expect("one transcript block");
    let mut messages = List::with_capacity(1);
    messages.push(transcript::Message { role: transcript::Role::Assistant, blocks }).expect("one assistant message");
    let value = transcript::Turn {
        context_reference: None,
        system: None,
        model: b"model".as_slice().into(),
        effort: None,
        kind: transcript::TurnKind::Ordinary,
        opening: None,
        endpoint: b"fake".as_slice().into(),
        dialect: DIALECT,
        place,
        usage: transcript::Usage {
            input: Some(1),
            output: Some(1),
            cache_read: Some(0),
            cache_write: Some(0),
            reasoning: None,
        },
        spent: u64::from(place),
        jobs: 0,
        messages,
    };
    let mut writer = Writer::new(skein_lib::length::usize_of(
        value.measure(&smith_transcript::CEILINGS).expect("bounded transcript"),
    ));
    value.write(&smith_transcript::CEILINGS, &mut writer).expect("measured turn");
    jig_fake_workers::Script::Turn { body: writer.finish(), cost: 1, read: None }
}
