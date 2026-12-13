//! The shell starts from the re-exported document readers.

use crate::config::{Configuration, decode, from_value, parse};
use smith_agent_service as service;

const README: &str = include_str!("../../README.md");

fn json_blocks(text: &str) -> Vec<&str> {
    let mut blocks = Vec::new();
    let mut remaining = text;
    while let Some((_, contents)) = remaining.split_once("```json\n") {
        let (block, rest) = contents.split_once("\n```").expect("JSON fence has a closing fence");
        blocks.push(block);
        remaining = rest;
    }
    blocks
}

#[test]
fn the_readme_configuration_decodes() {
    let blocks = json_blocks(README);
    assert!(!blocks.is_empty(), "the README shows a configuration");
    for block in blocks {
        decode(block.as_bytes()).expect("the README's configuration decodes");
    }
}

fn shaped_document() -> serde_json::Value {
    serde_json::json!({
        "profile":{"name":"standard","declared":{"memory":2_147_483_648_u64,"tool_payload":256,"read_window":256}},
        "endpoints":[{"name":"local","number":0,"dialect":3,"provider":"openai",
            "address":"127.0.0.1:8080","transport":"plaintext","connect":10000,"handshake":10000,
            "limits": {"window":65536,"output":512,"reasoning_item":64,"head":60000,"idle":30000}}],
        "environment":[]
    })
}

fn parse_value(value: &serde_json::Value) -> Result<Configuration, String> {
    parse(&serde_json::to_vec(value).expect("configuration JSON"))
}

fn program_document() -> serde_json::Value {
    let mut document = shaped_document();
    document["programs"] = serde_json::json!({"claude_code": {
        "path": "/usr/local/bin/claude", "directory": "/home/u/.local/state/smith/programs"
    }});
    document
}

#[test]
fn named_endpoint_resolves_and_its_tls_trust_builds_before_start() {
    let scratch = skein_scratch::Scratch::new("smith-agent-trust");
    let trust = scratch.path().join("root.der");
    std::fs::write(&trust, skein_tls_kit::pki::ROOT).expect("DER fixture");
    let mut document = shaped_document();
    let endpoint = &mut document["endpoints"][0];
    endpoint["transport"] = "tls".into();
    endpoint["server_name"] = "example.test".into();
    endpoint["trust_der"] = serde_json::json!(trust);
    let configuration = from_value(document).expect("resolved endpoint");
    service::Service::new(configuration.service, 1).expect("LLM and channel endpoints");
}

#[test]
fn plaintext_endpoints_admit_loopback_addresses() {
    for address in ["127.0.0.1:8080", "[::1]:8080"] {
        let mut document = shaped_document();
        document["endpoints"][0]["address"] = address.into();
        let configuration = parse_value(&document).expect("loopback plaintext configuration");
        service::Service::new(configuration.service, 1).expect("loopback plaintext service");
    }
}

#[test]
fn a_declared_memory_of_one_byte_starts() {
    let mut document = shaped_document();
    document["profile"]["declared"]["memory"] = 1.into();
    let configuration = from_value(document).expect("one declared byte is accepted");
    assert_eq!(configuration.memory, 1);
    assert_eq!(configuration.service.limits.memory, 1);
    crate::Agent::new(configuration, super::resources(), Box::new(std::io::sink()))
        .expect("one declared byte starts through prepare");
}

#[test]
fn an_unbound_program_root_is_closed_by_the_shell() {
    use skein_io::kernel::{Complete, Done, Fd, Op};
    use skein_lib::{Secret, Time, Wall};
    use skein_shell::Host;

    let configuration = from_value(program_document()).expect("unbound declaration");
    let mut agent = crate::Agent::new(
        configuration,
        crate::Resources {
            programs: Some(crate::ProgramResources {
                relay: "/smith-agent".into(),
                entropy: Secret::new(Box::new([7; 32])),
                directory: Some(Fd::new(3)),
            }),
            ..super::resources()
        },
        Box::new(std::io::sink()),
    )
    .expect("unbound declaration starts with shell resources");
    let close = agent.submissions().pop().expect("unused root closes immediately");
    assert_eq!(close.kind, Op::Close { fd: Fd::new(3) });
    assert!(agent.submissions().is_empty());
    agent.completions().push(Complete { op: close.op, kind: close.kind, result: Ok(Done::Nothing) });
    agent.iterate(Time::ZERO, Wall::EPOCH);
    assert!(!agent.submissions().iter().any(|submit| matches!(submit.kind, Op::Close { fd } if fd == Fd::new(3))));
}

#[test]
fn kernel_operations_count_the_most_resources_prepare_can_adopt() {
    use skein_io::kernel::Fd;
    use skein_lib::Secret;
    use skein_shell::Host;
    use smith_protocol_program::backend::RunFiles;

    for bound in [false, true] {
        let mut document = program_document();
        if bound {
            document["endpoints"][0]["program"] = "claude_code".into();
        }
        let configuration = from_value(document.clone()).expect("configured program");
        let directories = configuration.service.limits.domain.run.directories;
        let maximum = crate::config::kernel_operations(&configuration).expect("bounded operations");
        let program = |directory| crate::ProgramResources {
            relay: "/fixture/relay".into(),
            entropy: Secret::new(Box::new([7; 32])),
            directory,
        };
        let agent = crate::Agent::with_host_places(
            configuration,
            crate::Resources {
                roots: Some(
                    (0..directories)
                        .map(|root| {
                            Fd::new(10_i32.checked_add(i32::try_from(root).expect("fixture fd")).expect("fixture fd"))
                        })
                        .collect(),
                ),
                error: Some(Fd::new(3)),
                programs: Some(program(Some(Fd::new(4)))),
                ..super::resources()
            },
            false,
            RunFiles::Host { root: Fd::new(5), path: b"/fixture/run-files".as_slice().into() },
            Box::new(std::io::sink()),
        )
        .expect("agent with every inherited face");
        assert_eq!(agent.operations(), maximum, "bound program: {bound}");

        let configuration = from_value(document).expect("configured program");
        let agent = crate::Agent::new(
            configuration,
            crate::Resources { programs: Some(program(None)), ..super::resources() },
            Box::new(std::io::sink()),
        )
        .expect("only the program's required relay and entropy");
        // Bound roots are already charged to program_operations; an unbound root is another extra.
        assert_eq!(maximum.checked_sub(agent.operations()), directories.checked_add(if bound { 2 } else { 3 }));
    }

    let configuration = from_value(shaped_document()).expect("native only");
    let directories = configuration.service.limits.domain.run.directories;
    let maximum = crate::config::kernel_operations(&configuration).expect("bounded operations");
    let agent = crate::Agent::new(configuration, super::resources(), Box::new(std::io::sink())).expect("no extras");
    assert_eq!(maximum.checked_sub(agent.operations()), directories.checked_add(2), "no program root");
}

#[test]
fn an_unsafe_program_directory_logs_its_startup_refusal_once() {
    use crate::program::{Refusal, Unsafe};
    use skein_lib::Secret;
    use std::path::Path;

    let mut document = program_document();
    let directory = Path::new("/fixture/not-a-directory");
    document["programs"]["claude_code"]["directory"] = directory.to_str().expect("fixture path").into();
    let configuration = parse_value(&document).expect("configuration");
    let mut diagnostic = Vec::new();
    let why = crate::agent_shell::open_program_with(
        configuration.program.as_ref().expect("configured program"),
        &mut diagnostic,
        || Ok(("/fixture/relay".into(), Secret::new(Box::new([7; 32])))),
        |path| {
            assert_eq!(path, directory);
            Err(Refusal::Unsafe { path: path.to_owned(), found: Unsafe::NotADirectory })
        },
        |_| panic!("refused directory is not opened"),
    )
    .err()
    .expect("unsafe directory refused");
    assert!(why.contains("not a directory"), "the directory refusal identifies its cause: {why}");
    assert_eq!(String::from_utf8(diagnostic).expect("diagnostic text"), format!("smith: {why}\n"));
}
