//! Observed optional-workspace starts, native parked transcripts and mixed mounts.
//! All bodies come from the root's Turns; all file effects use the shared checkout.
//! Contract: domain/run-start.md, section 1, and domain/run-messages.md, section 1, and domain/run-delivery.md, section 1, and domain/run.md, section 12; domain/tools.md, sections 2–4.

use skein_fake_checkout::Checkout;
use skein_fake_llm_domain::api::{Line, Message, Part, Role, Script, Turn};
use skein_lib::{Duration, Token};
use skein_world::domain::Span;
use smith_domain::{Transcript, run};
use smith_protocol_llm_world::codec::{self as codec, Limits};
use smith_protocol_llm_world::{
    Boundary, Job, Settings, World,
    client_peer::{self},
};

const BEGIN: &[u8] = b"Begin the work your brief describes.";
const ID: &[u8] = b"call_0000000000000001";
const INPUT: &[u8] = br#"{"task":"one durable effect"}"#;
const ANSWER: &[u8] = b"opaque host answer: first decision";
const FIRST: &[u8] = b"Host answered; first activation parked.";
const RESUMED: &[u8] = b"History restored without another host effect.";
const LAST: &[u8] = b"Second activation parked.";

fn call(name: &[u8], arguments: &[u8]) -> Line {
    Line::Call { name: name.into(), arguments: arguments.into() }
}

fn calls(lines: Vec<Line>, tokens: u64) -> Turn {
    smith_protocol_llm_world::fixture::calls(lines.into(), tokens)
}

fn says(text: &[u8], tokens: u64) -> Turn {
    smith_protocol_llm_world::fixture::says(Box::new([Line::Text { text: text.into() }]), tokens)
}

fn native_script() -> Box<[Script]> {
    Box::new([Script {
        pace: None,
        cue: b"@hosttools".as_slice().into(),
        turns: Box::new([
            calls(vec![call(b"host_action", INPUT)], 17),
            calls(vec![Line::Text { text: FIRST.into() }, call(b"wait", b"{}")], 11),
            calls(vec![Line::Text { text: RESUMED.into() }, call(b"wait", b"{}")], 7),
            says(LAST, 5),
        ]),
    }])
}

fn text(bytes: &[u8]) -> Part {
    Part::Text { text: bytes.into() }
}

fn message(role: Role, parts: Vec<Part>) -> Message {
    Message { role, parts: parts.into() }
}

fn tool(id: &[u8], name: &[u8], arguments: &[u8]) -> Part {
    Part::ToolCall { id: id.into(), name: name.into(), arguments: arguments.into() }
}

fn result(id: &[u8], output: &[u8]) -> Part {
    Part::ToolOutput { id: id.into(), output: output.into(), is_error: false }
}

fn part_bytes(part: &Part) -> usize {
    match part {
        Part::Text { text } | Part::Opaque { bytes: text } => text.len(),
        Part::ToolCall { id, name, arguments } => id.len() + name.len() + arguments.len(),
        Part::ToolOutput { id, output, .. } => id.len() + output.len(),
    }
}

fn observe_usage(world: &World, prefixes: &[Vec<Message>], outputs: &[u64], cache_write: bool, reasoning: Option<u64>) {
    assert_eq!(world.prompts().len(), prefixes.len());
    assert_eq!(world.turns().len(), prefixes.len());
    for (index, ((query, turn), expected)) in world.prompts().iter().zip(world.turns()).zip(prefixes).enumerate() {
        assert_eq!(query.messages.as_ref(), expected, "whole native history at completion {index}");
        let fixed = query.system.len()
            + query
                .tools
                .iter()
                .map(|tool| tool.name.len() + tool.description.len() + tool.parameters.len())
                .sum::<usize>();
        let tokens = u64::try_from(
            (fixed + expected.iter().flat_map(|message| &message.parts).map(part_bytes).sum::<usize>()) / 4,
        )
        .expect("bounded fixture");
        let read = index.checked_sub(1).map_or(0, |previous| {
            u64::try_from(
                (fixed + prefixes[previous].iter().flat_map(|message| &message.parts).map(part_bytes).sum::<usize>())
                    / 4,
            )
            .expect("previously written prompt")
        });
        let fresh_tokens = tokens - read;
        let input = if cache_write { 0 } else { fresh_tokens };
        let write = if cache_write { Some(fresh_tokens) } else { None };
        assert_eq!(
            [
                turn.usage.input_tokens,
                turn.usage.output_tokens,
                turn.usage.cache_read_tokens,
                turn.usage.cache_write_tokens
            ],
            [Some(input), Some(outputs[index]), Some(read), write],
            "all four independently calculated SDK usage fields"
        );
        assert_eq!(turn.usage.reasoning_tokens, reasoning, "literal peer reasoning reporting");
    }
}

fn no_workspace(world: &World) {
    for query in world.prompts() {
        assert_eq!(
            query.tools.iter().map(|tool| tool.name.as_ref()).collect::<Vec<_>>(),
            [b"host_action".as_slice(), b"wait", b"finish", b"sub_agent"]
        );
        assert!(!contains(&query.system, b".temper/hooks"));
    }
}

#[test]
fn no_workspace_host_answer_wait_park_and_native_transcript_resume() {
    for dialect in smith_protocol_llm_world::fixture::Dialect::ALL {
        let mut bounds =
            smith_protocol_llm_fixtures::small(skein_llm_kit::limits(), smith_protocol_llm_world::codec::stated());
        bounds.client.http.request = 16384;
        bounds.client.request = 16384;
        let mut settings = Settings {
            job: Job::HostTools,
            waiting: Duration::from_secs(1),
            network: Span::millis(1, 1),
            ..smith_protocol_llm_world::fixture::settings(1001)
        };
        settings.limits.session.completion_bytes =
            codec::completion_bound(&bounds.client, settings.limits.decoded_call_bytes)
                .expect("observed Client completion reservation");
        settings.limits.session.completion_blocks = bounds.client.output_items;
        settings.limits.session.failure_bytes = bounds.client.detail_bytes;
        let configuration = dialect.configuration();
        let mut first = World::with_workspace_protocol(
            settings,
            None,
            None,
            Checkout::new(),
            configuration,
            bounds,
            native_script(),
        );
        first.run(100_000);
        let first_prefix = vec![message(Role::User, vec![text(BEGIN)])];
        let mut second_prefix = first_prefix.clone();
        second_prefix.extend([
            message(Role::Assistant, vec![tool(ID, b"host_action", INPUT)]),
            message(Role::User, vec![result(ID, ANSWER)]),
        ]);
        let mut third_prefix = second_prefix.clone();
        third_prefix.extend([
            message(Role::Assistant, vec![text(FIRST), tool(b"call_0000000000000002", b"wait", b"{}")]),
            message(Role::User, vec![result(b"call_0000000000000002", smith_agent_world::fixture::RESUME)]),
        ]);
        observe_usage(&first, &[first_prefix, second_prefix], &[17, 11], true, dialect.reasoning());
        no_workspace(&first);
        let observed = &first.turns()[0];
        let saved = Transcript {
            version: observed.version,
            endpoint: observed.endpoint,
            dialect: observed.dialect,
            turns: first.turns().into(),
        };
        assert_eq!(saved.turns.last().expect("persisted observed tail").sequence, 2);
        settings.resume = true;
        let configuration = dialect.configuration();
        let mut resumed = World::with_workspace_protocol(
            settings,
            Some(saved),
            None,
            Checkout::new(),
            configuration,
            bounds,
            native_script(),
        );
        resumed.run(100_000);
        observe_usage(&resumed, &[third_prefix], &[7], true, dialect.reasoning());
        no_workspace(&resumed);
    }
}

fn contains(bytes: &[u8], part: &[u8]) -> bool {
    skein_lib::bytes::find(bytes, part).is_some()
}

#[test]
fn utf8_read_feedback_can_be_copied_into_an_edit_in_both_wire_dialects() {
    for configuration in client_peer::configurations() {
        let mut disk = Checkout::new();
        disk.mkdir(b"work");
        disk.write(b"work/utf8.txt", "sections 4–6\n".as_bytes());
        disk.write(b"work/bad.txt", b"bad\xff\x00\r\xc2\x85\t\n");
        let root = Token::new(disk.root(b"work"));
        let workspace = run::Workspace {
            directories: Box::new([run::Directory {
                results: None,
                hooks: None,
                host: Box::from(b"/host".as_slice()),
                name: b"work".as_slice().into(),
                root,
                writable: true,
                git: false,
                conflicts: Box::new([]),
            }]),
        };
        let scripts = Box::new([Script {
            pace: None,
            cue: Box::new([]),
            turns: Box::new([
                calls(vec![call(b"read", br#"{"path":"utf8.txt"}"#), call(b"read", br#"{"path":"bad.txt"}"#)], 1),
                calls(
                    vec![call(
                        b"edit",
                        r#"{"path":"utf8.txt","edits":[{"old":"sections 4–6","new":"sections 4-6"}]}"#.as_bytes(),
                    )],
                    1,
                ),
                calls(
                    vec![call(
                        b"finish",
                        br#"{"form":"report","text":"Edited the copied text.","fields":{"source":"utf8.txt"}}"#,
                    )],
                    1,
                ),
            ]),
        }]);
        let mut bounds =
            smith_protocol_llm_fixtures::small(skein_llm_kit::limits(), smith_protocol_llm_world::codec::stated());
        // The native request includes the complete depth/glob schema inventory.
        bounds.client.http.request = 16384;
        bounds.client.request = 16384;
        let mut settings = Settings { job: Job::Reporting, ..smith_protocol_llm_world::fixture::settings(1013) };
        settings.limits.session.completion_bytes =
            codec::completion_bound(&bounds.client, settings.limits.decoded_call_bytes).expect("completion room");
        settings.limits.session.completion_blocks = bounds.client.output_items;
        settings.limits.session.failure_bytes = bounds.client.detail_bytes;
        let mut world =
            World::with_workspace_protocol(settings, None, Some(workspace), disk, configuration, bounds, scripts);
        world.run(10_000);
        assert!(matches!(world.answer(), run::Answer::Accepted { outcome: run::outcome::Declared::Report(_), .. }));
        assert_eq!(world.disk().content(b"work/utf8.txt"), Some(b"sections 4-6\n".as_slice()));
        assert_eq!(world.prompts().len(), 3);
        let feedback = world.prompts()[1]
            .messages
            .iter()
            .flat_map(|message| message.parts.iter())
            .filter_map(|part| match part {
                Part::ToolOutput { output, .. } => Some(output.as_ref()),
                Part::Opaque { .. } | Part::Text { .. } | Part::ToolCall { .. } => None,
            })
            .collect::<Vec<_>>();
        let copied = feedback
            .iter()
            .find_map(|output| {
                let text = std::str::from_utf8(output).expect("all result text is UTF-8");
                text.lines()
                    .next()
                    .and_then(|line| line.strip_prefix("1: sections "))
                    .map(|tail| format!("sections {tail}"))
            })
            .expect("observed native peer read result");
        assert_eq!(copied, "sections 4–6");
        assert!(
            feedback.iter().any(|output| contains(output, b"bad\\xff\\x00\\x0d\\xc2\\x85\t")),
            "invalid and control bytes are visible to the observed peer"
        );
        let edit = world.prompts()[2]
            .messages
            .iter()
            .flat_map(|message| message.parts.iter())
            .find_map(|part| match part {
                Part::ToolCall { name, arguments, .. } if name.as_ref() == b"edit" => Some(arguments),
                Part::Opaque { .. } | Part::Text { .. } | Part::ToolCall { .. } | Part::ToolOutput { .. } => None,
            })
            .expect("native peer's observed edit call");
        let expected = format!(r#"{{"path":"utf8.txt","edits":[{{"old":"{copied}","new":"sections 4-6"}}]}}"#);
        assert_eq!(edit.as_ref(), expected.as_bytes(), "old text equals what the read rendered");
        assert!(world.prompts()[2].messages.iter().flat_map(|message| &message.parts).any(|part|
            matches!(part, Part::ToolOutput { output, is_error: false, .. } if contains(output, b"replaced 1 occurrence(s)"))
        ), "one successful edit result was rendered to the native peer");
    }
}

#[test]
fn the_descriptions_state_each_effective_workspace_limit_on_both_native_wires() {
    for configuration in client_peer::configurations() {
        let mut disk = Checkout::new();
        disk.mkdir(b"work");
        let root = Token::new(disk.root(b"work"));
        let workspace = run::Workspace {
            directories: Box::new([run::Directory {
                results: None,
                hooks: None,
                host: Box::from(b"/host".as_slice()),
                name: b"work".as_slice().into(),
                root,
                writable: true,
                git: false,
                conflicts: Box::new([]),
            }]),
        };
        let mut settings = Settings { job: Job::Reporting, ..smith_protocol_llm_world::fixture::settings(1094) };
        let caps = &mut settings.limits.session.tools;
        caps.path_bytes = 37;
        caps.read_bytes = 73;
        caps.file_bytes = 513;
        caps.tool_payload = 257;
        caps.list_entries = 11;
        caps.search_hits = 13;
        caps.search_bytes = 127;
        caps.shell_head = 71;
        caps.shell_tail = 80;
        caps.shell_timeout = Duration::from_secs(12);
        caps.tool_deadline = Duration::from_secs(43);
        settings.limits.run.directory_name_bytes = 37;
        let mut client = skein_llm_kit::limits();
        client.request = 16384;
        client.http.request = 16384;
        let bounds = Limits {
            history_bytes: u64::from(skein_llm_kit::limits().request),
            ..smith_protocol_llm_fixtures::small(
                client,
                codec::Stated::from_tools(caps, client.input).expect("observed numeric quantities"),
            )
        };
        settings.limits.session.completion_bytes =
            codec::completion_bound(&client, settings.limits.decoded_call_bytes).expect("receiving");
        settings.limits.session.completion_blocks = client.output_items;
        settings.limits.session.failure_bytes = client.detail_bytes;
        let scripts = Box::new([Script {
            pace: None,
            cue: Box::new([]),
            turns: Box::new([calls(
                vec![call(
                    b"finish",
                    br#"{"form":"report","text":"Descriptions observed.","fields":{"source":"schema"}}"#,
                )],
                1,
            )]),
        }]);
        let mut world =
            World::with_workspace_protocol(settings, None, Some(workspace), disk, configuration, bounds, scripts);
        world.run(10_000);
        assert!(
            matches!(world.answer(), run::Answer::Accepted { .. }),
            "observed native descriptions terminal: {:?}",
            world.answer()
        );
        let offered = &world.prompts()[0].tools;
        for (name, parameters, detail) in [
            (b"read".as_slice(), 3, b"default 73 bytes; max 257 bytes".as_slice()),
            (b"list", 3, b"max 37 bytes"),
            (b"search", 3, b"Regular expression for rg"),
            (b"write", 2, b"max 257 bytes"),
            (b"edit", 5, b"max 257 bytes"),
            (b"shell", 4, b"43 seconds"),
            (b"job", 4, b"default 30 seconds; max 30 seconds"),
        ] {
            let tool = offered.iter().find(|tool| tool.name.as_ref() == name).expect("observed offered tool");
            let schema = std::str::from_utf8(&tool.parameters).expect("native schema text");
            assert_eq!(schema.matches("\"description\"").count(), parameters);
            assert!(contains(schema.as_bytes(), detail));
            assert!(!contains(&tool.description, b"runs alone"));
        }
        for name in [b"read".as_slice(), b"write", b"edit"] {
            let tool = offered.iter().find(|tool| tool.name.as_ref() == name).expect("whole-file declaration");
            assert!(contains(&tool.description, b"Whole-file limit 513 bytes"));
        }
        let list = offered.iter().find(|tool| tool.name.as_ref() == b"list").expect("native list declaration");
        assert!(contains(&list.description, b"11 entries"));
        let search = offered.iter().find(|tool| tool.name.as_ref() == b"search").expect("native search declaration");
        assert!(contains(&search.description, b"13 matches, 127 bytes"));
        let shell = offered.iter().find(|tool| tool.name.as_ref() == b"shell").expect("native shell declaration");
        assert!(contains(&shell.description, b"151 output bytes"));
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "the two dialects share the fixture and assertions in one story")]
fn namespace_descriptions_and_list_slash_reach_both_native_provider_dialects() {
    for several in [false, true] {
        for configuration in client_peer::configurations() {
            let mut disk = Checkout::new();
            disk.mkdir(b"work");
            disk.mkdir(b"docs");
            let working = Token::new(disk.root(b"work"));
            let sibling = Token::new(disk.root(b"docs"));
            let mut directories = vec![run::Directory {
                results: None,
                hooks: None,
                host: Box::from(b"/host".as_slice()),
                name: b"hidden-working-name".as_slice().into(),
                root: working,
                writable: true,
                git: false,
                conflicts: Box::new([]),
            }];
            if several {
                directories.push(run::Directory {
                    results: None,
                    hooks: None,
                    host: Box::from(b"/host".as_slice()),
                    name: b"docs".as_slice().into(),
                    root: sibling,
                    writable: false,
                    git: false,
                    conflicts: Box::new([]),
                });
            }
            let workspace = run::Workspace { directories: directories.into() };
            let mut settings = Settings { job: Job::Reporting, ..smith_protocol_llm_world::fixture::settings(1096) };
            let mut client = skein_llm_kit::limits();
            client.request = 16384;
            let bounds = Limits {
                history_bytes: u64::from(skein_llm_kit::limits().request),
                ..smith_protocol_llm_fixtures::small(
                    client,
                    codec::Stated::from_tools(&settings.limits.session.tools, client.input)
                        .expect("valid namespace fixture"),
                )
            };
            settings.limits.session.completion_bytes =
                codec::completion_bound(&client, settings.limits.decoded_call_bytes).expect("valid namespace fixture");
            settings.limits.session.completion_blocks = client.output_items;
            settings.limits.session.failure_bytes = client.detail_bytes;
            let scripts = Box::new([Script {
                pace: None,
                cue: Box::new([]),
                turns: Box::new([
                    calls(vec![call(b"list", br#"{"path":"/"}"#)], 1),
                    calls(
                        vec![call(
                            b"finish",
                            br#"{"form":"report","text":"Namespace observed.","fields":{"source":"authority"}}"#,
                        )],
                        1,
                    ),
                ]),
            }]);
            let mut world =
                World::with_workspace_protocol(settings, None, Some(workspace), disk, configuration, bounds, scripts);
            world.run(10_000);
            assert!(matches!(world.answer(), run::Answer::Accepted { .. }), "{:?}", world.answer());
            assert_eq!(world.prompts().len(), 2);
            let initial = &world.prompts()[0];
            if several {
                assert!(contains(&initial.system, b"Your working directory is `hidden-working-name`"));
            } else {
                assert!(contains(&initial.system, b"Use paths relative to the working directory: `src/lib.rs`."));
                assert!(!contains(&initial.system, b"hidden-working-name"));
            }
            for name in [b"read".as_slice(), b"list", b"search", b"write", b"edit"] {
                let tool =
                    initial.tools.iter().find(|tool| tool.name.as_ref() == name).expect("valid namespace fixture");
                let expected = if several {
                    b"Relative to the working directory or /name/...".as_slice()
                } else {
                    b"Relative to the working directory, e.g. src/lib.rs".as_slice()
                };
                assert!(contains(&tool.parameters, expected));
                if !several {
                    assert!(!contains(&tool.parameters, b"/name/..."));
                }
            }
            let outputs: Vec<_> = world.prompts()[1]
                .messages
                .iter()
                .flat_map(|message| &message.parts)
                .filter_map(|part| match part {
                    Part::ToolOutput { output, is_error: false, .. } => Some(output),
                    Part::Opaque { .. } | Part::Text { .. } | Part::ToolCall { .. } | Part::ToolOutput { .. } => None,
                })
                .collect();
            assert_eq!(outputs.len(), 1);
            assert!(contains(outputs[0], b"hidden-working-name\tdirectory"));
            assert_eq!(contains(outputs[0], b"docs\tdirectory"), several);
            assert!(
                !world.boundaries().iter().any(|(_, boundary)| matches!(boundary, Boundary::Io { .. })),
                "listing / asks no machine IO"
            );
        }
    }
}
