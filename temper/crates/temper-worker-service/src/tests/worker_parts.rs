use crate::worker_route;
use jig_domain_host as host;
use smith_channel::Record;
use smith_host_domain as agent;

#[test]
fn a_call_name_is_encoded_as_smiths_channel_record() {
    let config = fixtures::agent();
    let name = agent::CallName { activation: 7, completion: 2, position: 3 };
    let encoded = worker_route::encode(temper_worker_domain::Encodable::CallName(name), &config);
    let temper_worker_domain::Encoded::CallName(bytes) = encoded else { panic!("call name encoded") };
    let record = smith_channel::CallName::decode(&config.limits.bodies, &mut Reader::new(&bytes)).unwrap();
    assert_eq!((record.activation, record.completion, record.position), (7, 2, 3));
}

#[test]
fn a_process_exit_keeps_its_owner_and_status() {
    let owner = Token::new(9);
    assert_eq!(
        worker_route::process(ProcessEvent::Exited { agent: owner, exit: Some(skein_io::kernel::Exit::Code(3)) }),
        Some(temper_worker_domain::Event::Process(Box::new(agent::process::Event::Exited {
            owner,
            exit: Some(agent::Exit::Code(3)),
        }))),
    );
}

use smith_host_protocol::{ProcessEvent, Received};

const AGENT: Token = Token::new(71);
const RUN: Token = Token::new(43);
const TURN: u32 = 7;
const RETRY: u32 = 3;
// An offset wider than the core keeps must still cross this hand-out whole.
const OFFSET: u64 = 1_u64 << 32;

fn call() -> smith_channel::LiveCall {
    smith_channel::LiveCall { id: b"provider-call".as_slice().into(), tool: b"tool".as_slice().into() }
}

fn live(kind: smith_channel::LiveKind, call: Option<smith_channel::LiveCall>) -> ProcessEvent {
    ProcessEvent::Channel {
        agent: AGENT,
        event: Box::new(Received::Live {
            turn: TURN,
            retry: RETRY,
            kind,
            offset: OFFSET,
            bytes: b"piece".as_slice().into(),
            call,
        }),
    }
}

#[test]
fn each_live_kind_keeps_every_field() {
    for (kind, call, expected) in [
        (smith_channel::LiveKind::Text, None, host::LiveKind::Text),
        (smith_channel::LiveKind::Reasoning, None, host::LiveKind::Reasoning),
        (
            smith_channel::LiveKind::Input,
            Some(call()),
            host::LiveKind::Input { call: b"provider-call".as_slice().into(), tool: b"tool".as_slice().into() },
        ),
    ] {
        assert_eq!(
            worker_route::process(live(kind, call)),
            Some(temper_worker_domain::Event::Live {
                agent: AGENT,
                piece: host::Piece {
                    turn: TURN,
                    retry: RETRY,
                    kind: expected,
                    offset: OFFSET,
                    bytes: b"piece".as_slice().into()
                },
            })
        );
    }
}

#[test]
fn a_live_kind_disagreeing_with_its_call_is_dropped() {
    for (kind, call) in [
        (smith_channel::LiveKind::Text, Some(call())),
        (smith_channel::LiveKind::Reasoning, Some(call())),
        (smith_channel::LiveKind::Input, None),
    ] {
        assert_eq!(worker_route::process(live(kind, call)), None);
    }
}

#[test]
fn decoded_endpoint_names_follow_model_indices_not_endpoint_table_order() {
    let mut agent = fixtures::agent();
    let jig_protocol_worker_link::Request::Down { down: host::LinkDown::Assign { assignment }, .. } =
        fixtures::chat_assignment()
    else {
        panic!("assignment")
    };
    let mut source = start(assignment.assignment, host::LiveAsk::NONE);
    let mut charter =
        smith_protocol_channel::decode_charter(&source.charter, &agent.limits.charter, &agent.endpoints).unwrap();
    charter.llm.endpoint = smith_domain_run::charter::Endpoint(27);
    charter.llm.model = b"claude-opus-5-5".as_slice().into();
    let mut child = charter.llm.clone();
    child.endpoint = smith_domain_run::charter::Endpoint(91);
    child.model = b"child-model".as_slice().into();
    charter.models = Box::new([child]);
    let mut entries = skein_lib::List::with_capacity(2);
    entries
        .push(smith_protocol_channel::Endpoint {
            name: b"child".as_slice().into(),
            number: 91,
            dialect: charter.llm.dialect,
        })
        .unwrap();
    entries
        .push(smith_protocol_channel::Endpoint {
            name: b"anthropic".as_slice().into(),
            number: 27,
            dialect: charter.llm.dialect,
        })
        .unwrap();
    agent.endpoints = smith_protocol_channel::Endpoints::new(entries);
    source.charter = smith_protocol_channel::encode_charter(&charter, &agent.limits.charter, &agent.endpoints).unwrap();
    let temper_worker_domain::Event::Decoded { agent: owner, start: Ok(start), endpoints } =
        worker_route::decoded(AGENT, RUN, source, &agent)
    else {
        panic!("decoded start")
    };
    assert_eq!(owner, AGENT);
    assert_eq!(start.charter.value().model(1).unwrap().endpoint.0, 91);
    assert_eq!(endpoints.as_ref(), &[Box::<[u8]>::from(b"anthropic".as_slice()), Box::from(b"child".as_slice())]);
}

#[test]
fn the_start_passes_each_ask_and_omits_an_empty_one() {
    let agent = fixtures::agent();
    for text in [false, true] {
        for reasoning in [false, true] {
            for input in [false, true] {
                let jig_protocol_worker_link::Request::Down { down: host::LinkDown::Assign { assignment }, .. } =
                    fixtures::chat_assignment()
                else {
                    panic!("fixture assignment")
                };
                let source = start(assignment.assignment, host::LiveAsk { text, reasoning, input });
                assert_eq!(
                    worker_route::decode(RUN, source, &agent).expect("decoded fixture").live,
                    (text || reasoning || input).then_some(agent::channel::LiveAsk { text, reasoning, input })
                );
            }
        }
    }
}

fn start(assignment: host::RunAssignment, live: host::LiveAsk) -> host::Start {
    host::Start {
        tell_parts: false,
        parts: Box::default(),
        live,
        workspace: None,
        charter: assignment.charter,
        activation: 1,
        identity: assignment.identity,
        turns: Box::new([]),
        answered: Box::new([]),
        messages: Box::new([]),
        grants: Box::new([]),
    }
}

use super::fixtures;
use crate::identities::{IdentityTable, Unfit};
use crate::worker_route::translate;
use jig_protocol_worker_wire::Part;
use skein_lib::{Reader, Secret, Token};
use temper_protocol_worker_wire::{self as payload, v1};
use temper_worker_domain::wire;

#[test]
fn items_whose_bytes_do_not_decode_are_undecodable() {
    let assignment = fixtures::worker_assignment();
    let limits = fixtures::wire_limits();
    for (row, parts) in [
        ("missing", Box::<[Part]>::default()),
        (
            "malformed",
            Box::from([Part { token: Token::new(9), bytes: Box::from(payload::wire::VERSION.to_be_bytes()) }]),
        ),
        ("wrong token", Box::from([Part { token: Token::new(8), bytes: Box::from([255, 0]) }])),
    ] {
        assert_eq!(worker_route::items(&assignment, &parts, &limits), Err(wire::ItemsRefusal::Invalid), "{row}");
    }
}

#[test]
fn left_and_saved_go_up_under_the_tokens_the_answer_names() {
    let work = wire::Work {
        unhanded: Box::new([]),
        unhanded_more: 0,
        documents: None,
        replayed: Box::new([]),
        landed: Box::new([wire::Landed { tag: 3, commit: [7; 32], checked: false }]),
        saved: Some(Box::new([wire::SavedRepository { tag: 3, from_saved: true, landing: wire::Landing::Moved }])),
    };
    let answer = fixtures::answer(host::Ending::Parked {
        work: host::Work { left: Some(Token::new(11)), saved: Some(Token::new(12)) },
    });
    let host::LinkUp::Answer { answer, .. } = answer else { panic!("answer fixture") };
    let parts = worker_route::answer_parts(&answer, &work, None);
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].token, Token::new(11));
    let left = v1::Left::decode(&fixtures::wire_limits(), &mut Reader::new(&parts[0].bytes)).unwrap();
    let head = left.landed.get(0).unwrap();
    assert_eq!((head.tag, &head.commit, head.checked), (3, &[7; 32], false));
    assert_eq!(parts[1].token, Token::new(12));
    let saved = v1::Saved::decode(&fixtures::wire_limits(), &mut Reader::new(&parts[1].bytes)).unwrap();
    let row = saved.repositories.get(0).unwrap();
    assert_eq!((row.tag, row.from_saved, &row.landing), (3, true, &v1::Landing::Moved));
    let (_, saved) = translate::work(&wire::Work {
        unhanded: Box::new([]),
        unhanded_more: 0,
        documents: None,
        replayed: Box::new([]),
        landed: Box::new([]),
        saved: None,
    });
    assert_eq!(saved, None);
}

#[test]
fn a_permanent_preparation_goes_up_by_tag_and_a_transient_one_not() {
    let limits = fixtures::wire_limits();
    let work = wire::Work {
        unhanded: Box::new([]),
        unhanded_more: 0,
        documents: None,
        replayed: Box::new([]),
        landed: Box::new([]),
        saved: None,
    };
    for (row, why, expected) in preparation_rows() {
        let answer = fixtures::answer(host::Ending::Failed {
            failure: host::Failure::Unprepared(host::Preparation::Permanent { resource: Some(Token::new(13)) }),
            detail: Box::new([]),
            work: host::Work { left: None, saved: None },
            model: None,
        });
        let host::LinkUp::Answer { answer, .. } = answer else { panic!("answer fixture") };
        let parts = worker_route::answer_parts(&answer, &work, Some(&why));
        let decoded = match parts.first() {
            Some(part) => {
                assert_eq!(part.token, Token::new(13), "{row}");
                Some(v1::Preparation::decode(&limits, &mut Reader::new(&part.bytes)).unwrap())
            }
            None => None,
        };
        assert_eq!(decoded, expected, "{row}");
    }
}

#[test]
fn an_identity_breaking_a_field_rule_is_dropped() {
    let limits = fixtures::wire_limits();
    for (row, login, name, email, expected) in [
        ("valid", b"temper-bot".as_slice(), b"Temper Bot".as_slice(), b"bot@example.test".as_slice(), true),
        ("login colon", b"bot:bad", b"Bot", b"bot@test", false),
        ("login control", b"bot\t", b"Bot", b"bot@test", false),
        ("name empty", b"bot", b"", b"bot@test", false),
        ("name newline", b"bot", b"Bot\n", b"bot@test", false),
        ("name NUL", b"bot", b"Bot\0", b"bot@test", false),
        ("email empty", b"bot", b"Bot", b"", false),
        ("email bracket", b"bot", b"Bot", b"<bot@test>", false),
    ] {
        let record = v1::Identity {
            kind: v1::Kind::Forgejo(v1::Token { token: Secret::new(b"credential".as_slice().into()) }),
            login: login.into(),
            name: name.into(),
            email: email.into(),
        };
        let value = worker_route::identity(&payload::identity(&record), &limits);
        assert_eq!(value.is_some(), expected, "{row}");
        if expected {
            assert_eq!(value, Some(crate::identities::Value::Forgejo(fixtures::identity(b"credential"))), "{row}");
        }
    }
    assert_eq!(worker_route::identity(&Secret::new(Box::from([255, 0])), &limits), None, "malformed");
}

#[test]
fn a_late_older_generation_leaves_the_newest_in_place() {
    let mut table = IdentityTable::new(2);
    for (generation, token, newest) in [
        (2, b"tok-2".as_slice(), b"tok-2".as_slice()),
        (1, b"tok-1", b"tok-2"),
        (3, b"tok-3", b"tok-3"),
        (1, b"late-1", b"tok-3"),
        (3, b"again-3", b"again-3"),
    ] {
        table
            .granted(
                1,
                generation,
                Some(crate::identities::Value::Forgejo(fixtures::identity(token))),
                skein_lib::Time::from_nanos(u64::MAX),
            )
            .unwrap();
        assert_eq!(
            table.newest(1, fixtures::NOW),
            Some(&crate::identities::Value::Forgejo(fixtures::identity(newest))),
            "generation {generation}"
        );
    }
    assert_eq!(table.newest(2, fixtures::NOW), None);
    table.granted(u32::from(u16::MAX), 1, None, fixtures::NOW).unwrap();
    for number in [0, 3] {
        assert_eq!(
            table.granted(
                number,
                1,
                Some(crate::identities::Value::Forgejo(fixtures::identity(b"bad"))),
                skein_lib::Time::from_nanos(u64::MAX)
            ),
            Err(Unfit),
            "number {number}"
        );
    }
}

fn preparation_rows() -> [(&'static str, wire::Preparation, Option<v1::Preparation>); 5] {
    [
        (
            "missing repository",
            wire::Preparation::Missing { tag: 3, missing: wire::Missing::Repository },
            Some(v1::Preparation::Missing(v1::Missed { tag: 3, missing: v1::Missing::Repository })),
        ),
        (
            "missing branch",
            wire::Preparation::Missing { tag: 7, missing: wire::Missing::Branch },
            Some(v1::Preparation::Missing(v1::Missed { tag: 7, missing: v1::Missing::Branch })),
        ),
        (
            "missing commit",
            wire::Preparation::Missing { tag: 9, missing: wire::Missing::Commit },
            Some(v1::Preparation::Missing(v1::Missed { tag: 9, missing: v1::Missing::Commit })),
        ),
        ("refused", wire::Preparation::Refused { tag: 4 }, Some(v1::Preparation::Refused(v1::Tag { tag: 4 }))),
        ("transient", wire::Preparation::Transient, None),
    ]
}

#[test]
#[expect(clippy::disallowed_macros, reason = "formatting Debug is necessary to prove it omits command secrets")]
fn program_resource_debug_exposes_only_counts() {
    let resources = crate::program_sources::Resources::new(
        smith_protocol_program::Programs {
            claude: b"/private/program".as_slice().into(),
            directory: b"/private/logins".as_slice().into(),
        },
        Box::new([Box::from(b"API_KEY=private-value".as_slice())]),
        crate::settings::PROGRAM_PATH_BYTES,
        1000,
        Some(skein_io::kernel::Fd::new(8)),
        None,
    )
    .expect("explicit command resources fit");
    assert_eq!(format!("{resources:?}"), "Resources { programs: 1, environment_entries: 1 }");
}

#[test]
fn an_empty_github_identity_is_decoded_and_kept() {
    let limits = fixtures::wire_limits();
    let record = v1::Identity {
        kind: v1::Kind::Github(v1::Entries { entries: skein_lib::List::with_capacity(0) }),
        login: b"x-access-token".as_slice().into(),
        name: b"Temper".as_slice().into(),
        email: b"bot@example.test".as_slice().into(),
    };
    let secret = payload::identity(&record);
    assert!(payload::valid(&record));
    let expected = worker_route::identity(&secret, &limits).expect("valid GitHub value");
    let crate::identities::Value::GitHub { entries, .. } = &expected else { panic!("GitHub kind") };
    assert!(entries.is_empty());
    let mut worker = fixtures::worker();
    worker.link(
        fixtures::NOW,
        jig_protocol_worker_link::Request::Value {
            account: 1,
            generation: 1,
            expires: skein_lib::Time::from_nanos(u64::MAX),
            value: jig_protocol_worker_link::GrantValue::Application { secret },
        },
    );
    assert_eq!(worker.undecodable_values, 0);
    assert_eq!(worker.identities.newest(1, fixtures::NOW), Some(&expected));
}

#[test]
fn lazy_fetch_routing_selects_the_repository_owners_identity() {
    use temper_worker_domain_checkout::git;
    let at = git::Place { workspace: Token::new(1), repository: b"app".as_slice().into(), git: None };
    let commit = git::Commit::new([1; 32]);
    let value = crate::identities::Value::GitHub {
        login: b"x-access-token".as_slice().into(),
        name: b"Bot".as_slice().into(),
        email: b"bot@example.test".as_slice().into(),
        entries: skein_lib::List::from_boxed(Box::new([
            crate::identities::Entry { account: 10, token: Secret::new(b"other".as_slice().into()) },
            crate::identities::Entry { account: 22, token: Secret::new(b"owner".as_slice().into()) },
        ])),
    };
    for op in [
        git::Op::CheckOut {
            keep_ignored: false,
            copied_index: false,
            at: at.clone(),
            commit,
            clean: true,
            identity: 3,
            account: Some(22),
        },
        git::Op::Merge { at: at.clone(), theirs: commit, trees: None, identity: 3, account: Some(22) },
        git::Op::ProjectHead {
            at,
            tip: commit,
            source: commit,
            base: commit,
            title: b"Prepare landing".as_slice().into(),
            identity: 3,
            account: Some(22),
        },
    ] {
        assert_eq!(crate::worker_git::identity(&op), Some(3));
        let selected = crate::worker_git::pick(Some(&value), &op).expect("owner selected").expect("identity value");
        assert_eq!(selected.token.expose(), b"owner");
    }
}

#[test]
fn base_remote_operations_select_the_repository_owners_identity() {
    use temper_worker_domain_checkout::{bases, git};

    let at = bases::Place { base: Token::new(1), git: None };
    let head = git::Commit::new([1; 32]);
    let identity = 3;
    let account = Some(22);
    let value = crate::identities::Value::GitHub {
        login: b"x-access-token".as_slice().into(),
        name: b"Bot".as_slice().into(),
        email: b"bot@example.test".as_slice().into(),
        entries: skein_lib::List::from_boxed(Box::new([
            crate::identities::Entry { account: 10, token: Secret::new(b"other".as_slice().into()) },
            crate::identities::Entry { account: 22, token: Secret::new(b"owner".as_slice().into()) },
        ])),
    };
    for operation in [
        bases::Operation::Look { remote: b"repo".as_slice().into(), head, identity, account },
        bases::Operation::CheckOut { head, identity, account },
        bases::Operation::Contents { head, identity, account },
    ] {
        let op = git::Op::Base { at: at.clone(), operation: Box::new(operation) };
        assert_eq!(crate::worker_git::identity(&op), Some(identity), "{op:?}");
        let selected = crate::worker_git::pick(Some(&value), &op).expect("owner selected").expect("identity value");
        assert_eq!(selected.token.expose(), b"owner", "{op:?}");
    }
}

#[test]
fn one_forge_identity_table_refuses_a_second_forge() {
    let mut worker = IdentityTable::new(1);
    worker.granted(77, 1, None, fixtures::NOW).unwrap();
    assert!(worker.granted(78, 1, None, fixtures::NOW).is_err());
}

#[test]
fn items_of_another_version_name_the_wire_and_worker_version() {
    let assignment = fixtures::worker_assignment();
    let current = payload::wire::VERSION;
    let version = current.checked_add(1).unwrap();
    let parts = [Part { token: Token::new(9), bytes: Box::from(version.to_be_bytes()) }];
    assert_eq!(
        worker_route::items(&assignment, &parts, &fixtures::wire_limits()),
        Err(wire::ItemsRefusal::Version(host::Mismatch {
            wire: b"temper-worker-wire".as_slice().into(),
            version,
            worker_version: current,
        }))
    );
}

#[test]
fn charter_versions_are_not_malformed_charters() {
    let current = smith_charter::wire::VERSION;
    let previous = current.checked_sub(1).unwrap();
    let next = current.checked_add(1).unwrap();
    let agent = fixtures::agent();
    for (bytes, version) in [
        (Box::<[u8]>::from(current.to_be_bytes()), None),
        (Box::from([0]), None),
        (Box::from(previous.to_be_bytes()), Some(previous)),
        (Box::from(next.to_be_bytes()), Some(next)),
    ] {
        let jig_protocol_worker_link::Request::Down { down: host::LinkDown::Assign { assignment }, .. } =
            fixtures::chat_assignment()
        else {
            panic!("fixture")
        };
        let mut source = start(assignment.assignment, host::LiveAsk::NONE);
        source.charter = bytes;
        let expected = if let Some(version) = version {
            host::Undecoded::Version(host::Mismatch {
                wire: b"smith-charter".as_slice().into(),
                version,
                worker_version: current,
            })
        } else {
            host::Undecoded::Charter
        };
        assert_eq!(worker_route::decode(RUN, source, &agent).unwrap_err(), expected);
    }
}

#[test]
fn resumed_turn_versions_are_not_malformed_transcripts() {
    let current = smith_transcript::wire::VERSION;
    let previous = current.checked_sub(1).unwrap();
    let next = current.checked_add(1).unwrap();
    let agent = fixtures::agent();
    for (bytes, version) in [
        (Box::<[u8]>::from(current.to_be_bytes()), None),
        (Box::from([0]), None),
        (Box::from(previous.to_be_bytes()), Some(previous)),
        (Box::from(next.to_be_bytes()), Some(next)),
    ] {
        let jig_protocol_worker_link::Request::Down { down: host::LinkDown::Assign { assignment }, .. } =
            fixtures::chat_assignment()
        else {
            panic!("fixture")
        };
        let mut source = start(assignment.assignment, host::LiveAsk::NONE);
        // Inspect every resumed turn, not only the first prefix.
        source.turns = Box::new([Box::from(current.to_be_bytes()), bytes]);
        let expected = if let Some(version) = version {
            host::Undecoded::Version(host::Mismatch {
                wire: b"smith-transcript".as_slice().into(),
                version,
                worker_version: current,
            })
        } else {
            host::Undecoded::Transcript
        };
        assert_eq!(worker_route::decode(RUN, source, &agent).unwrap_err(), expected);
    }
}

#[test]
fn a_files_item_reaches_the_workers_assignment() {
    let assignment = fixtures::worker_assignment();
    let workspace = assignment.assignment.workspace.as_ref().expect("workspace fixture");
    let name = b"shot.png".as_slice();
    let mut waiting = skein_lib::List::with_capacity(1);
    waiting.push(v1::WaitingFile { number: 3, name: name.into(), size: 70_000, sha256: [7; 32] }).unwrap();
    let files = v1::FilesItem {
        received: b"received-2".as_slice().into(),
        to_hand: b"to-hand".as_slice().into(),
        waiting,
        hand: v1::HandBounds { file_bytes: 1_048_576, files: 4, bytes: 4_194_304 },
    };
    let items = v1::Items {
        confined: false,
        repositories: skein_lib::List::with_capacity(0),
        rerun: None,
        hook_timeout_max_seconds: 3600,
        documents: None,
        read_goals: false,
        read_offer_wake: false,
        offer_answers: false,
        check_offer_way: false,
        files: Some(files),
    };
    let part = Part { token: workspace.items, bytes: payload::items(&items) };
    let assigned = worker_route::items(&assignment, &[part], &fixtures::wire_limits()).unwrap();
    assert_eq!(
        assigned.files,
        Some(wire::FilesItem {
            received: b"received-2".as_slice().into(),
            to_hand: b"to-hand".as_slice().into(),
            waiting: Box::new([wire::WaitingFile { number: 3, name: name.into(), size: 70_000, sha256: [7; 32] }]),
            hand: wire::HandBounds { file_bytes: 1_048_576, files: 4, bytes: 4_194_304 },
        })
    );
}
