use super::fixtures;
use jig_domain_core as core;
use jig_domain_host as host;
use jig_domain_link::{Form, Grant, JobKind, SourceName};
use jig_domain_tasks as tasks;
use jig_protocol_engine_workers::GrantValue;
use skein_lib::Time;
use skein_lib::Token;
use smith_charter::Record;
use temper_engine_domain as root;

mod parts;

#[test]
fn each_repositorys_grant_carries_its_identitys_value() {
    let values = fixtures::values_with_identity(1, b"forge-token-1234");
    let filled = values.grants(&[fixtures::application_grant(1, 1)], Time::ZERO);
    let [Some(GrantValue::Application { secret })] = filled.as_ref() else { panic!("one application value") };
    let identity = fixtures::decoded_identity(secret);
    let temper_protocol_worker_wire::v1::Kind::Forgejo(token) = &identity.kind else { panic!("Forgejo identity") };
    assert_eq!(token.token.expose(), b"forge-token-1234");
    assert_eq!(identity.login.as_ref(), b"temper");
    assert_eq!(identity.name.as_ref(), b"temper");
    assert_eq!(identity.email.as_ref(), b"temper@forge.example");
}
#[test]
fn a_missing_identity_or_generation_keeps_its_grant_slot_empty() {
    let values = fixtures::values_with_identity(1, b"forge-token-1234");
    let grants =
        [fixtures::application_grant(1, 2), fixtures::application_grant(2, 1), fixtures::application_grant(1, 1)];
    let filled = values.grants(&grants, Time::ZERO);
    assert_eq!(filled.len(), 3);
    for (index, present) in [(0, false), (1, false), (2, true)] {
        assert_eq!(filled[index].is_some(), present, "grant {index}");
    }
}
#[test]
fn application_grants_answer_either_retained_generation() {
    let mut values = fixtures::values_with_identity(1, b"first");
    let next = fixtures::values_with_identity(1, b"second");
    let (_, value) = next.identities.newest(1).unwrap();
    assert_eq!(values.identities.put(1, value.clone()), 2);
    let filled = values.grants(
        &[
            fixtures::application_grant(1, 1),
            fixtures::application_grant(1, 2),
            fixtures::application_grant(1, 0),
            fixtures::application_grant(1, 3),
        ],
        Time::ZERO,
    );
    for (index, token) in [(0, b"first".as_slice()), (1, b"second".as_slice())] {
        let Some(GrantValue::Application { secret }) = &filled[index] else { panic!("retained generation") };
        let identity = fixtures::decoded_identity(secret);
        let temper_protocol_worker_wire::v1::Kind::Forgejo(value) = &identity.kind else { panic!("Forgejo") };
        assert_eq!(value.token.expose(), token);
    }
    assert!(filled[2].is_none());
    assert!(filled[3].is_none());
}
#[test]
fn identities_are_announced_after_the_durable_start_wires() {
    let mut service = fixtures::started();
    service.engine.as_mut().expect("engine").store.hold_mark = true;
    let engine = service.engine.as_ref().expect("engine");
    assert_eq!(
        engine.domain.next_deadline(&engine.env),
        Some(engine.env.now.saturating_add(temper_engine_domain_forge::WAIT_REPORT))
    );
    for _ in 0_u32..256 {
        fixtures::turn(&mut service);
    }
    let engine = service.engine.as_mut().expect("engine");
    assert_eq!(engine.domain.start_phase(), Some(core::start::Phase::Wires));
    assert!(engine.values.identities.numbers().is_empty(), "identities wait for the durable wires");
    assert!(engine.workers.forges.is_empty(), "runtime forges wait for the durable wires");
    assert!(!engine.forge_records.pending.is_empty(), "restored forges await the mark");
    let mark = engine.store.held_mark.take().expect("held startup wires");
    assert!(!engine.store.host.mark_durable());
    engine.store.hold_mark = false;
    engine.store.down(mark).expect("fixture store request admitted");
    assert!(!service.engine.as_ref().expect("engine").forge_records.done(), "secrets follow the mark");
    fixtures::restart(&mut service);
    let engine = service.engine.as_ref().expect("engine");
    assert_eq!(engine.values.identities.numbers().as_slice(), &[1]);
    assert!(engine.forge_records.pending.is_empty());
    assert!(engine.domain.ready());
    assert!(service.engine.as_ref().expect("engine").store.host.mark_durable());
}

#[test]
fn an_accounts_grant_uses_the_lent_generation_until_it_expires() {
    let mut values = fixtures::values_with_identity(1, b"forge-token-1234");
    values
        .accounts
        .granted(
            1,
            2,
            jig_protocol_accounts::table::Value {
                token: skein_lib::Secret::new(b"account-token".as_slice().into()),
                scheme: jig_protocol_accounts::table::Scheme::Bearer,
            },
            Time::from_nanos(9),
        )
        .unwrap();
    let mut grant = fixtures::application_grant(1, 2);
    grant.form = Form::Credential(jig_domain_link::Scheme::Bearer);
    for (now, generation, expected) in [(8, 2, true), (9, 2, false), (8, 1, false)] {
        grant.generation = generation;
        let filled = values.grants(&[grant], Time::from_nanos(now));
        assert_eq!(filled[0].is_some(), expected, "{now} {generation}");
        if let Some(value) = &filled[0] {
            let GrantValue::Credential { scheme: jig_protocol_engine_workers::Scheme::Bearer, token } = value else {
                panic!("a bearer grant")
            };
            assert_eq!(token.expose(), b"account-token", "{now} {generation}");
        }
    }
}

fn assignment_with_identity() -> temper_engine_domain::Assignment {
    let mut assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    assignment.grants = Box::new([Grant {
        form: Form::Application,
        account: 1,
        generation: 1,
        valid: skein_lib::Duration::from_secs(30),
    }]);
    assignment.transcript = Box::new([b"turn".as_slice().into()]);
    assignment
}

const CHECKOUT_FORGE: u16 = 2;
const CHECKOUT_PROGRAM: &[u8] = b"/tools/checkout-git";
const SHOP_REMOTE: &[u8] = b"https://checkout.example/git/acme/shop.git";
const NOTES_REMOTE: &[u8] = b"https://checkout.example/git/acme/notes.git";
const DOCUMENTS_REF: &[u8] = b"refs/temper/documents/7";

const WORKER_ENDPOINT: u32 = 41;
const RESPONSES: u32 = 3;
const MODEL_WINDOW: u32 = 1_048_576;
const DISPLAY_TOKENS: u32 = 475_000;

#[test]
fn an_assignment_carries_its_items_encoded_charter_and_identity_value() {
    use temper_worker_service::worker_route;

    let (settings, mut assignment) = routed_assignment();
    let encoding = fixtures::encoding(&settings);
    let forges = checkout_forges(&mut assignment);

    // Jig supplies the unchanged charter fields; the expected name and display count are fixture literals.
    let mut expected = root::charter::build(&assignment);
    expected.llm.endpoint = smith_domain_run::charter::Endpoint(WORKER_ENDPOINT);
    expected.llm.dialect = RESPONSES;
    let name = jig_protocol_charter::EndpointName {
        number: WORKER_ENDPOINT,
        dialect: RESPONSES,
        name: b"openai".as_slice().into(),
    };
    let mut expected =
        decoded_charter(&jig_protocol_charter::encode(expected, &[name], &smith_charter::CEILINGS).unwrap());
    expected.main.context_reference = Some(DISPLAY_TOKENS);
    let charter_bytes = expected.encode(&smith_charter::CEILINGS).unwrap();
    let items_bytes = bound_items().encode(&encoding.limits).unwrap();

    let values = fixtures::values_with_identity(1, b"forge-token-1234");
    let event = crate::assignment::down(
        assignment,
        &forges,
        &encoding,
        fixtures::assignment_limits(&settings),
        &values,
        Token::new(8),
        Time::ZERO,
    )
    .unwrap();
    let jig_protocol_engine_workers::Event::Down {
        channel,
        down: host::LinkDown::Assign { assignment },
        parts,
        values,
    } = event
    else {
        panic!("assignment event")
    };
    assert_eq!(channel, Token::new(8));
    let run = &assignment.assignment;
    assert_eq!((run.run, run.attempt), (Token::new(7), Token::new(2)));
    assert_eq!(run.identity, [118, 213, 170, 119, 186, 221, 240, 223, 121, 163, 222, 185, 198, 157, 28, 125]);
    assert!(run.save);
    let workspace = run.workspace.as_ref().expect("assigned workspace");
    assert_eq!(workspace.workstream, 7);
    let [part] = parts.as_ref() else { panic!("one workspace part") };
    assert_eq!(workspace.items, part.token);
    assert_eq!(run.charter, charter_bytes, "Smith charter bytes");
    assert_eq!(part.bytes, items_bytes, "Items part bytes");

    let items = worker_route::items(&assignment, &parts, &encoding.limits).expect("worker reads Items");
    assert!(items.confined);
    let [shop] = items.repositories.as_ref() else { panic!("one checkout") };
    let documents = items.documents.expect("documents checkout");
    assert_eq!(documents.name.as_ref(), b"documents");
    for (address, remote) in [(&shop.address, SHOP_REMOTE), (&documents.address, NOTES_REMOTE)] {
        let address = address.as_resolved().expect("worker gets a resolved checkout");
        assert_eq!((address.remote.as_ref(), address.git.as_deref()), (remote, Some(CHECKOUT_PROGRAM)));
    }

    assert_worker_model(assignment);

    let [Some(GrantValue::Application { secret }), None] = values.as_ref() else { panic!("only the fake forge value") };
    let value = fixtures::decoded_identity(secret);
    let temper_protocol_worker_wire::v1::Kind::Forgejo(token) = &value.kind else { panic!("Forgejo identity") };
    assert_eq!(token.token.expose(), b"forge-token-1234");
}

fn routed_assignment() -> (crate::settings::Engine, root::Assignment) {
    use jig_domain_link::Scheme;

    const ENGINE_ENDPOINT: u32 = 17;
    const MODEL_ACCOUNT: u32 = 2;

    let mut settings = fixtures::engine();
    settings.jig.llm.endpoints = Box::new([settings.jig.llm.endpoints[0].clone(), responses_endpoint(ENGINE_ENDPOINT)]);
    let mut assignment = assignment_with_identity();
    assignment.confined = true;
    assignment.run.policy.instructions = b"Inspect the bound assignment.".as_slice().into();
    let model = &mut assignment.run.policy.model;
    model.endpoint = ENGINE_ENDPOINT;
    model.dialect = RESPONSES;
    model.name = b"gpt-6.1-terra".as_slice().into();
    model.window = MODEL_WINDOW;
    assignment.run.policy.alternatives = Box::new([]);
    assignment.run.sources = Box::new([Some(MODEL_ACCOUNT)]);
    assignment.run.accounts[0].account = MODEL_ACCOUNT;
    assignment.run.accounts[0].source = MODEL_ACCOUNT;
    let [identity] = assignment.grants.as_ref() else { panic!("fixture identity grant") };
    assignment.grants =
        Box::new([*identity, Grant { account: MODEL_ACCOUNT, form: Form::Credential(Scheme::Bearer), ..*identity }]);
    assignment.model_routes =
        crate::settings::charter_bindings(&settings.jig).context_routes.select(&assignment.run, &assignment.grants);
    (settings, assignment)
}

fn responses_endpoint(number: u32) -> jig_protocol_config::Endpoint {
    for provider in crate::stock::providers() {
        for mut endpoint in provider.endpoints {
            if endpoint.name.as_ref() == b"openai" {
                endpoint.number = number;
                return endpoint;
            }
        }
    }
    panic!("stock Responses route");
}

fn checkout_forges(assignment: &mut root::Assignment) -> crate::forges::Forges {
    let default_forge = fixtures::forges().into_iter().next().unwrap();
    let mut checkout = default_forge.clone();
    checkout.number = CHECKOUT_FORGE;
    checkout.git = b"https://checkout.example/git".as_slice().into();
    checkout.git_program = Some(CHECKOUT_PROGRAM.into());
    let [shop] = assignment.workspace.repositories.as_mut() else { panic!("fixture repository") };
    shop.provider.forge = CHECKOUT_FORGE;
    shop.tag = temper_engine_domain_forge::tag(CHECKOUT_FORGE, 7);
    assignment.workspace.documents = Some(Box::new(root::DocumentsItem {
        tag: temper_engine_domain_forge::tag(CHECKOUT_FORGE, 9),
        name: b"documents".as_slice().into(),
        provider: skein_forge::api::Repository { forge: CHECKOUT_FORGE, repository: 9 },
        owner: b"acme".as_slice().into(),
        repository: b"notes".as_slice().into(),
        identity: 1,
        reference: DOCUMENTS_REF.into(),
        start: Some([5; 32]),
        writable: false,
        destination: None,
    }));
    fixtures::forge_table(&[default_forge, checkout])
}

fn assert_worker_model(assignment: host::Assignment) {
    use skein_lib::List;

    let mut agent = fixtures::agent();
    agent.endpoints =
        smith_protocol_channel::Endpoints::new(List::from_boxed(Box::new([smith_protocol_channel::Endpoint {
            number: WORKER_ENDPOINT,
            dialect: RESPONSES,
            name: b"openai".as_slice().into(),
        }])));
    agent.bounds.endpoints[0].endpoint = WORKER_ENDPOINT;
    agent.bounds.endpoints[0].window = MODEL_WINDOW;
    let host::Assignment { assignment: run, tell_parts, parts, answered, messages, .. } = assignment;
    let start = host::Start {
        tell_parts,
        parts,
        live: run.live,
        workspace: None,
        charter: run.charter,
        activation: run.attempt.raw(),
        identity: run.identity,
        // The assignment fixture's turn is only a placeholder for resumption.
        turns: Box::new([]),
        answered,
        messages,
        grants: run.grants,
    };
    let start =
        temper_worker_service::worker_route::decode(run.run, start, &agent).expect("worker reads Smith charter");
    let charter = start.charter.value();
    assert!(charter.resume);
    assert_eq!((charter.llm.endpoint.0, charter.llm.dialect), (WORKER_ENDPOINT, RESPONSES));
    assert_eq!(charter.llm.context_reference, Some(DISPLAY_TOKENS));
}

fn bound_items() -> temper_protocol_worker_wire::v1::Items {
    use temper_protocol_worker_wire::v1 as wire;

    wire::Items {
        confined: true,
        rerun: None,
        hook_timeout_max_seconds: 3_600,
        repositories: skein_lib::List::from_boxed(Box::new([wire::Repository {
            name: b"shop".as_slice().into(),
            remote: SHOP_REMOTE.into(),
            git: Some(CHECKOUT_PROGRAM.into()),
            tag: temper_engine_domain_forge::tag(CHECKOUT_FORGE, 7),
            start: wire::Start::Base(wire::Branch { branch: b"main".as_slice().into() }),
            access: wire::Access::Writable(wire::Writable {
                push: b"temper/task-7".as_slice().into(),
                expected: None,
                landing: None,
                delivered: None,
                pin: None,
                offer: None,
            }),
            identity: 1,
            account: None,
            save: Some(b"temper/7/s7".as_slice().into()),
            admit: true,
            copy: false,
        }])),
        documents: Some(wire::DocumentsItem {
            name: b"documents".as_slice().into(),
            remote: NOTES_REMOTE.into(),
            git: Some(CHECKOUT_PROGRAM.into()),
            tag: temper_engine_domain_forge::tag(CHECKOUT_FORGE, 9),
            identity: 1,
            account: None,
            reference: DOCUMENTS_REF.into(),
            start: Some([5; 32]),
            writable: false,
            destination: None,
        }),
        files: None,
        read_goals: false,
        read_offer_wake: false,
        offer_answers: false,
        check_offer_way: false,
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "ordinary tests assemble byte fixtures and inspect text")]
fn a_fresh_start_whose_tail_reaches_the_turns_headers_still_encodes() {
    let settings = fixtures::engine();
    let encoding = fixtures::encoding(&settings);
    let mut assignment = assignment_with_identity();
    assignment.run.policy.resume = false;
    // jig's tail copies the retained turns' encoded bytes, headers among them.
    let mut tail = b"\x00\x00\x01\x2aearlier words of a turn that came before this one, ".to_vec();
    tail.extend_from_slice(&[0xff, 0xfe, 0x00, 0x00, 0x00, 0x05]);
    tail.extend_from_slice(b"The README's last line is in.");
    let mut sections = assignment.sections.into_vec();
    sections.push(temper_engine_domain::BriefSection {
        kind: temper_engine_domain::BriefKind::Core(jig_domain_brief::Core::TranscriptTail),
        body: temper_engine_domain::BriefBody::Text(tail.into()),
    });
    assignment.sections = sections.into_boxed_slice();
    let values = fixtures::values_with_identity(1, b"forge-token-1234");
    let event = crate::assignment::down(
        assignment,
        &fixtures::forge_table(&fixtures::forges()),
        &encoding,
        fixtures::assignment_limits(&settings),
        &values,
        Token::new(8),
        Time::ZERO,
    )
    .unwrap();
    let jig_protocol_engine_workers::Event::Down { down: jig_domain_host::LinkDown::Assign { assignment }, .. } = event
    else {
        panic!("assignment event")
    };
    let charter = &assignment.assignment.charter;
    assert!(!decoded_charter(charter).resume);
    assert!(skein_lib::bytes::find(charter, b"[earlier bytes not text, cut]\nThe README's last line is in.").is_some());
}
#[test]
fn an_assignments_brief_and_messages_replace_non_utf8_bytes() {
    let settings = fixtures::engine();
    let encoding = fixtures::encoding(&settings);
    let mut assignment = assignment_with_identity();
    assignment.sections = Box::new([root::BriefSection {
        kind: root::BriefKind::Forge(root::ForgeBriefKind::Pull),
        body: root::BriefBody::Text(b"head\xff\xfetail".as_slice().into()),
    }]);
    assignment.messages = Box::new([word(3, tasks::Party::Person(8), b"words\xc3")]);
    let event = crate::assignment::down(
        assignment,
        &fixtures::forge_table(&fixtures::forges()),
        &encoding,
        fixtures::assignment_limits(&settings),
        &fixtures::values_with_identity(1, b"forge-token-1234"),
        Token::new(8),
        Time::ZERO,
    )
    .expect("repository and message bytes become text before encoding");
    let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::Assign { assignment }, .. } = event else {
        panic!("assignment event")
    };
    let charter = decoded_charter(&assignment.assignment.charter);
    let section = charter.brief.get(0).unwrap();
    assert_eq!(section.title.as_ref(), b"Pull request");
    assert_eq!(section.body.as_ref(), b"head??tail");
    assert_eq!(assignment.messages[0].words.as_ref(), b"words?");
}

#[test]
fn an_assignments_section_titles_replace_non_utf8_bytes() {
    let settings = fixtures::engine();
    let encoding = fixtures::encoding(&settings);
    let mut assignment = assignment_with_identity();
    assignment.sections = Box::new([root::BriefSection {
        kind: root::BriefKind::Forge(root::ForgeBriefKind::Document(b"doc\xff".as_slice().into())),
        body: root::BriefBody::Text(b"text".as_slice().into()),
    }]);
    let event = crate::assignment::down(
        assignment,
        &fixtures::forge_table(&fixtures::forges()),
        &encoding,
        fixtures::assignment_limits(&settings),
        &fixtures::values_with_identity(1, b"forge-token-1234"),
        Token::new(8),
        Time::ZERO,
    )
    .expect("section titles become text before encoding");
    let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::Assign { assignment }, .. } = event else {
        panic!("assignment event")
    };
    let charter = decoded_charter(&assignment.assignment.charter);
    let section = charter.brief.get(0).unwrap();
    assert_eq!(section.title.as_ref(), b"Document doc?");
    assert_eq!(section.body.as_ref(), b"text");
}

#[test]
fn an_assignments_answered_tools_become_text_but_their_bodies_stay_bytes() {
    let settings = fixtures::engine();
    let encoding = fixtures::encoding(&settings);
    let mut assignment = assignment_with_identity();
    assignment.settled = Box::new([
        core::Settled {
            key: core::CallKey { task: assignment.task, attempt: 1, completion: 2, position: 1 },
            call: core::SettledCall {
                serial: 6,
                tool: b"note\xff".as_slice().into(),
                answer: core::SettledAnswer::Host { error: false, body: b"body\xfe".as_slice().into() },
            },
        },
        core::Settled {
            key: core::CallKey { task: assignment.task, attempt: 1, completion: 2, position: 2 },
            call: core::SettledCall {
                serial: 7,
                tool: b"deliver\xc3".as_slice().into(),
                answer: core::SettledAnswer::Delivery {
                    outcome: core::DeliveryOutcome::Delivered,
                    evidence: b"evidence\xff".as_slice().into(),
                },
            },
        },
    ]);
    let event = crate::assignment::down(
        assignment,
        &fixtures::forge_table(&fixtures::forges()),
        &encoding,
        fixtures::assignment_limits(&settings),
        &fixtures::values_with_identity(1, b"forge-token-1234"),
        Token::new(8),
        Time::ZERO,
    )
    .unwrap();
    let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::Assign { assignment }, .. } = event else {
        panic!("assignment event")
    };
    assert_eq!(assignment.answered[0].tool.as_ref(), b"note?");
    assert_eq!(assignment.answered[1].tool.as_ref(), b"deliver?");
    assert_eq!(
        assignment.answered[0].answer,
        host::SettledAnswer::Host { error: false, body: b"body\xfe".as_slice().into() }
    );
    assert_eq!(
        assignment.answered[1].answer,
        host::SettledAnswer::Delivery {
            outcome: host::DeliveryOutcome::Delivered,
            evidence: b"evidence\xff".as_slice().into(),
        }
    );
}

#[test]
#[expect(clippy::disallowed_methods, reason = "ordinary tests assemble byte fixtures and inspect text")]
fn a_tail_keeps_its_text_marked_and_never_grows() {
    use crate::assignment::text_tail;
    const MARKER: &[u8] = b"[earlier bytes not text, cut]\n";
    // A text tail, its newlines and tabs among it, is unchanged.
    assert_eq!(text_tail(b"I appended the line.\n\tDone.").as_ref(), b"I appended the line.\n\tDone.");
    // A tail with no text after its last header is the marker alone, never its bytes.
    assert_eq!(text_tail(&[0xff; 40]).as_ref(), MARKER);
    assert_eq!(text_tail(&[0x00; 40]).as_ref(), MARKER);
    // The marker's room is cut from the text's start, at a character's edge.
    let mut long = b"\x00\x05".to_vec();
    long.extend_from_slice("it’s done: the README’s line’s in, all of it".as_bytes());
    let text = text_tail(&long);
    assert!(text.starts_with(MARKER), "{text:?}");
    assert!(::core::str::from_utf8(&text).is_ok(), "{text:?}");
    assert!(text.ends_with(b"all of it"));
    assert!(text.len() <= long.len());
    // A tail too short for the marker keeps its text alone.
    assert_eq!(text_tail(b"\x00\x05done").as_ref(), b"done");
}
#[test]
fn an_assignment_that_cannot_encode_its_items_is_refused() {
    let settings = fixtures::engine();
    let encoding = fixtures::encoding(&settings);
    let assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    let values = fixtures::values_with_identity(1, b"forge-token-1234");
    let reason = crate::assignment::down(
        assignment,
        &fixtures::forge_table(&[]),
        &encoding,
        fixtures::assignment_limits(&settings),
        &values,
        Token::new(8),
        Time::ZERO,
    )
    .unwrap_err();
    assert_eq!(reason.field, "Repository.remote");
    assert_eq!(reason.reason, Some(skein_codec::Reason::Bound));
}
#[test]
fn a_bad_or_missing_answer_part_discards_all_of_its_parts() {
    use jig_domain_host as host;
    use skein_lib::Token;
    let limits = fixtures::wire_limits();
    let resource =
        temper_protocol_worker_wire::v1::Preparation::Refused(temper_protocol_worker_wire::v1::Tag { tag: 7 });
    let up = fixtures::answer(host::Ending::Failed {
        failure: host::Failure::Unprepared(host::Preparation::Permanent { resource: Some(Token::new(2)) }),
        detail: Box::new([]),
        work: host::Work { left: Some(Token::new(1)), saved: None },
        model: None,
    });
    for bytes in [b"".as_slice(), &[0, 0, 0, 0, 3], &[0, 0, 0, 1]] {
        let parts = [
            jig_protocol_worker_wire::Part { token: Token::new(1), bytes: bytes.into() },
            jig_protocol_worker_wire::Part {
                token: Token::new(2),
                bytes: temper_protocol_worker_wire::preparation(&resource),
            },
        ];
        assert_eq!(crate::workers::parts(&up, &parts, &limits), None, "{bytes:?}");
    }
    assert_eq!(crate::workers::parts(&up, &[], &limits), None, "missing part");
}
#[test]
fn a_named_preparation_part_reaches_the_roots_parts() {
    use jig_domain_host as host;
    use skein_lib::Token;
    let limits = fixtures::wire_limits();
    let resource =
        temper_protocol_worker_wire::v1::Preparation::Refused(temper_protocol_worker_wire::v1::Tag { tag: 7 });
    let up = fixtures::answer(host::Ending::Failed {
        failure: host::Failure::Unprepared(host::Preparation::Permanent { resource: Some(Token::new(2)) }),
        detail: Box::new([]),
        work: host::Work { left: None, saved: None },
        model: None,
    });
    let parts = [jig_protocol_worker_wire::Part {
        token: Token::new(2),
        bytes: temper_protocol_worker_wire::preparation(&resource),
    }];
    assert_eq!(
        crate::workers::parts(&up, &parts, &limits).unwrap().preparation,
        Some(temper_engine_domain::Preparation::Refused { tag: 7 })
    );
}

#[test]
fn an_assignment_preserves_its_ordered_messages_and_answered_calls() {
    let settings = fixtures::engine();
    let encoding = fixtures::encoding(&settings);
    let mut assignment = assignment_with_identity();
    assignment.messages = Box::new([
        word(3, tasks::Party::Person(8), b"first"),
        word(5, tasks::Party::Deployment { project: 1 }, b"second"),
    ]);
    assignment.settled = Box::new([core::Settled {
        key: core::CallKey { task: assignment.task, attempt: 1, completion: 2, position: 1 },
        call: core::SettledCall {
            serial: 6,
            tool: b"note".as_slice().into(),
            answer: core::SettledAnswer::Host { error: false, body: b"done".as_slice().into() },
        },
    }]);
    let values = fixtures::values_with_identity(1, b"forge-token-1234");
    let event = crate::assignment::down(
        assignment,
        &fixtures::forge_table(&fixtures::forges()),
        &encoding,
        fixtures::assignment_limits(&settings),
        &values,
        Token::new(8),
        Time::ZERO,
    )
    .unwrap();
    let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::Assign { assignment }, .. } = event else {
        panic!("assignment")
    };
    assert_eq!(assignment.messages.len(), 2);
    for (index, number, sender, words) in
        [(0, 3, b"8".as_slice(), b"first".as_slice()), (1, 5, b"deployment".as_slice(), b"second".as_slice())]
    {
        assert_eq!(assignment.messages[index].name, Token::new(number), "message {index}");
        assert_eq!(assignment.messages[index].sender.as_ref(), sender, "message {index}");
        assert_eq!(assignment.messages[index].words.as_ref(), words, "message {index}");
    }
    assert_eq!(
        assignment.answered.as_ref(),
        &[host::AnsweredCall {
            name: jig_protocol_charter::call_name(&jig_protocol_charter::CallKey {
                activation: 1,
                completion: 2,
                position: 1,
            }),
            tool: b"note".as_slice().into(),
            answer: host::SettledAnswer::Host { error: false, body: b"done".as_slice().into() }
        }]
    );
    assert_eq!(assignment.turns.as_ref(), &[Box::from(b"turn".as_slice())]);
}

fn word(number: u64, from: jig_domain_tasks::Party, words: &[u8]) -> jig_domain_tasks::Word {
    jig_domain_tasks::Word {
        forced: false,
        number,
        from,
        words: words.into(),
        kind: jig_domain_tasks::MessageKind::Words,
        at: skein_lib::Wall::EPOCH,
        hits: 0,
        eligible: true,
        each: false,
        passed: None,
    }
}

fn decoded_charter(bytes: &[u8]) -> smith_charter::Charter {
    smith_charter::Charter::decode(&smith_charter::CEILINGS, &mut skein_lib::Reader::new(bytes)).unwrap()
}

#[test]
fn a_part_that_does_not_decode_gives_no_parts_and_is_counted() {
    let mut workers = fixtures::workers();
    let mut events = skein_lib::Queue::uncapped();
    for (bytes, expected) in [(b"".as_slice(), 1), (&[0, 0, 0, 1], 2)] {
        let up = fixtures::answer(host::Ending::Ended {
            outcome: Box::new([]),
            work: host::Work { left: Some(Token::new(1)), saved: None },
        });
        workers.received(
            Token::new(8),
            up,
            &[jig_protocol_worker_wire::Part { token: Token::new(1), bytes: bytes.into() }],
            &mut events,
        );
        let Some(temper_engine_domain::Event::Worker(temper_engine_domain::WorkerInput::Link {
            channel,
            link: temper_engine_domain::Link::Up { parts, up },
        })) = events.pop()
        else {
            panic!("answer reaches root")
        };
        assert_eq!(channel, Token::new(8), "{bytes:?}");
        assert_eq!(parts, temper_engine_domain::Parts::none(), "{bytes:?}");
        assert_eq!(
            up,
            fixtures::answer(host::Ending::Ended {
                outcome: Box::new([]),
                work: host::Work { left: Some(Token::new(1)), saved: None },
            }),
            "{bytes:?}"
        );
        assert_eq!(workers.bad_parts, expected, "{bytes:?}");
    }
}
#[test]
fn the_workers_listener_and_accepted_socket_have_their_own_prefixes() {
    let mut workers = fixtures::workers();
    let owner = Token::new(crate::tokens::WORKER_LISTENERS);
    let mut events = skein_lib::Queue::uncapped();
    let Some(skein_io::Request::Listen { owner: requested, addr: addr @ skein_io::Addr::InProcess(_) }) =
        workers.host.io.pop()
    else {
        panic!("configured in-process listener")
    };
    assert_eq!(requested, owner);
    assert!(workers.up(Time::ZERO, skein_io::Event::Listening { owner, listener: Token::new(3), addr }, &mut events));
    assert!(workers.host.opened());
    assert!(workers.up(
        Time::ZERO,
        skein_io::Event::Accepted { owner, socket: Token::new(4), peer: addr },
        &mut events
    ));
    let Some(skein_io::Request::Bind { socket, owner: connection }) = workers.host.io.pop() else {
        panic!("accepted socket bound")
    };
    assert_eq!(socket, Token::new(4));
    assert_eq!(connection, Token::new(crate::tokens::WORKER_CONNECTIONS + 1));
}
#[test]
fn a_listener_that_opens_during_closing_is_closed_immediately() {
    let mut workers = fixtures::workers();
    let _listen = workers.host.io.pop().unwrap();
    let mut events = skein_lib::Queue::uncapped();
    workers.close(Time::ZERO, &mut events);
    assert!(workers.up(
        Time::ZERO,
        skein_io::Event::Listening {
            owner: Token::new(crate::tokens::WORKER_LISTENERS),
            listener: Token::new(3),
            addr: skein_io::Addr::InProcess(skein_io::Name::new(b"workers").unwrap())
        },
        &mut events
    ));
    let Some(skein_io::Request::Close { entity }) = workers.host.io.pop() else { panic!("late listener close") };
    assert_eq!(entity, Token::new(3));
    assert!(!workers.host.closed());
    assert!(workers.up(
        Time::ZERO,
        skein_io::Event::Closed { owner: Token::new(crate::tokens::WORKER_LISTENERS) },
        &mut events
    ));
    assert!(workers.host.closed());
}
#[test]
fn an_assignment_that_cannot_encode_is_answered_invalid_through_the_link() {
    let mut workers = fixtures::workers();
    let mut events = skein_lib::Queue::uncapped();
    let mut assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    assignment.workspace.repositories[0].provider.forge = 99;
    workers.assignment(
        Time::ZERO,
        Token::new(8),
        assignment,
        fixtures::assignment_limits(&fixtures::engine()),
        &fixtures::values_with_identity(1, b"forge-token-1234"),
        &mut events,
    );
    let Some(temper_engine_domain::Event::Worker(temper_engine_domain::WorkerInput::Link {
        channel,
        link: temper_engine_domain::Link::Up { up: host::LinkUp::Answer { run, attempt, answer }, parts },
    })) = events.pop()
    else {
        panic!("invalid assignment answer")
    };
    assert_eq!(channel, Token::new(8));
    assert_eq!((run, attempt), (Token::new(7), Token::new(2)));
    assert_eq!(parts, temper_engine_domain::Parts::none());
    assert_eq!(
        answer.ending,
        host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start {
            cause: host::StartCause::Other,
            why: b"assignment cannot encode: Repository.remote too large".as_slice().into(),
        }))
    );
}

#[test]
fn a_first_goal_over_its_room_is_answered_with_its_fixed_ownership() {
    let settings = fixtures::engine();
    let mut assignment = fixtures::assignment_with_settings(fixtures::repository(7, b"acme", b"shop"), &settings);
    assignment.charter = 5;
    assignment.run.policy.tools = tasks::Tools(0);
    assignment.run.policy.instructions = skein_lib::bytes::zeroed(65_536);
    let mut charter = temper_engine_smith::charter(&assignment);
    assert_eq!(charter.grants.host_tools.len(), 1);
    assert_eq!(charter.grants.host_tools[0].name.as_ref(), b"read_docs");
    charter.brief.sections = Box::new([]);
    let owned = charter.owned_bytes().unwrap();
    let mut workers = fixtures::workers();
    let limits = fixtures::assignment_limits(&settings);
    assert_eq!(limits.charter_bytes, 65_536);
    assert!(owned > limits.charter_bytes, "synthetic fixed ownership {owned} must exceed its allowance");
    let expected = jig_protocol_engine_workers::Unencoded {
        field: "charter.fixed_owned",
        reason: None,
        figure: Some(owned),
        bound: Some(65_536),
        ceiling: Some(67_108_864),
    }
    .words(b"assignment");
    let mut events = skein_lib::Queue::uncapped();
    workers.assignment(
        Time::ZERO,
        Token::new(8),
        assignment,
        limits,
        &fixtures::values_with_identity(1, b"forge-token-1234"),
        &mut events,
    );
    let Some(root::Event::Worker(root::WorkerInput::Link {
        channel,
        link: root::Link::Up { up: host::LinkUp::Answer { run, attempt, answer }, parts },
    })) = events.pop()
    else {
        panic!("invalid start answer")
    };
    assert_eq!(channel, Token::new(8));
    assert_eq!((run, attempt), (Token::new(7), Token::new(2)));
    assert_eq!(parts, root::Parts::none());
    assert_eq!((answer.turns, answer.spent, answer.read), (0, 0, None));
    assert!(answer.refused.is_empty());
    assert_eq!(
        answer.ending,
        host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start {
            cause: host::StartCause::Other,
            why: expected,
        }))
    );
    assert!(events.is_empty());
}

#[test]
fn the_roots_facts_are_drained_and_counted_after_each_step() {
    use temper_engine_domain as root;
    let (mut service, run) = fixtures::claimed_chat();
    let after_report = service.engine.as_ref().expect("engine").facts.checked_add(1).expect("one more fact");
    let preparation = root::Preparation::Missing { tag: 3, missing: root::Missing::Branch };
    let up = host::LinkUp::Answer {
        run: Token::new(run.task),
        attempt: Token::new(run.attempt),
        answer: host::RunAnswer {
            bound: None,
            cut: Box::new([]),
            read: None,
            refused: Box::new([]),
            turns: 0,
            spent: 1,
            ending: host::Ending::Failed {
                failure: host::Failure::Unprepared(host::Preparation::Permanent { resource: None }),
                detail: Box::new([]),
                work: host::Work { left: None, saved: None },
                model: None,
            },
        },
    };
    step_worker(
        &mut service,
        root::Event::Worker(root::WorkerInput::Link {
            channel: Token::new(7),
            link: root::Link::Up { up, parts: root::Parts { preparation: Some(preparation), ..root::Parts::none() } },
        }),
    );
    fixtures::settle_root(&mut service, &mut skein_lib::Queue::uncapped());
    assert_eq!(service.engine.as_ref().expect("engine").facts, after_report);
    assert_eq!(service.engine.as_mut().expect("engine").domain.pop_fact(), None);
    assert_eq!(service.engine.as_ref().expect("engine").domain.facts_lost(), 0);
    service.engine.as_mut().expect("engine").step(root::Event::Resume);
    assert_eq!(service.engine.as_ref().expect("engine").facts, after_report);
}

#[test]
fn a_restored_assignment_uses_the_stored_deployment_identity_not_the_new_seed() {
    let previous = fixtures::restored_key().engine.unwrap();
    let stored_id = previous.domain.deployment().id;
    let mut seeds = fixtures::seeds();
    seeds.deployment = [9; 16];
    assert_ne!(seeds.deployment, stored_id);
    let settings = fixtures::start_settings(fixtures::engine(), &[(1, 100)]);
    let mut service = crate::Service::engine(settings, &seeds, None, fixtures::forge_runtime()).unwrap();
    service.engine.as_mut().unwrap().store = previous.store;
    fixtures::restart(&mut service);

    let channel = Token::new(7);
    fixtures::sign_in_worker(&mut service, channel);
    let run = fixtures::claim_chat(&mut service);
    let expected = jig_protocol_charter::run_identity(&stored_id, run.task, run.conversation);
    assert_eq!(run.identity, expected, "the restored engine names the run");
    let engine = service.engine.as_ref().unwrap();
    let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::Assign { assignment }, .. } = engine
        .workers
        .encoded_assignment(engine.env.now, channel, run, engine.env.limits.assignment, &engine.values)
        .unwrap()
    else {
        panic!("assignment encodes")
    };
    assert_eq!(assignment.assignment.identity, expected, "the wire identity uses the restored deployment id");
}

#[test]
fn a_worker_assignment_uses_the_services_configured_forges() {
    use temper_engine_domain as root;
    let mut service = fixtures::started();
    let mut assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    assignment.workspace.repositories[0].provider.forge = 99;
    crate::route::request(
        service.engine.as_mut().expect("engine"),
        root::Request::Worker(root::WorkerRequest::Deliver(root::Delivery::Assigned {
            channel: Token::new(8),
            assignment: Box::new(assignment),
        })),
    );
    let Some(root::Event::Worker(root::WorkerInput::Link { channel, link: root::Link::Ended { ended, parts } })) =
        service.engine.as_mut().expect("engine").events.pop()
    else {
        panic!("worker assignment refused through its root input")
    };
    let core::engine::host::Ended { run, attempt, answer, .. } = *ended;
    let core::engine::host::Answer::Run(answer) = answer else { panic!("run start refusal") };
    assert_eq!(channel, Token::new(8));
    assert_eq!((run, attempt), (Token::new(7), Token::new(2)));
    assert_eq!(
        answer.ending,
        host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start {
            cause: host::StartCause::Other,
            why: b"assignment cannot encode: Repository.remote too large".as_slice().into(),
        }))
    );
    assert_eq!(parts, root::Parts::none());
    assert_eq!(service.end(), None);
}

#[test]
fn engine_values_preserve_slots_and_refuse_a_different_declared_form() {
    use jig_protocol_accounts::table::{Scheme, Value};
    let forms = [Form::Credential(jig_domain_link::Scheme::Bearer), Form::Credential(jig_domain_link::Scheme::Key)];
    for (scheme, actual) in [(Scheme::Bearer, forms[0]), (Scheme::Key, forms[1])] {
        let mut values = fixtures::values_with_identity(1, b"forge-token");
        values
            .accounts
            .granted(
                2,
                3,
                Value { scheme, token: skein_lib::Secret::new(b"llm-token".as_slice().into()) },
                Time::from_nanos(9),
            )
            .unwrap();
        let grants =
            forms.map(|form| Grant { form, account: 2, generation: 3, valid: skein_lib::Duration::from_secs(5) });
        let filled = values.grants(&grants, Time::from_nanos(8));
        for (grant, value) in grants.iter().zip(filled.iter()) {
            assert_eq!(value.is_some(), grant.form == actual);
        }
        for value in values.grants(&grants, Time::from_nanos(9)) {
            assert!(value.is_none());
        }
    }
}

#[test]
fn a_program_grant_carries_its_name_without_a_credential_table_entry() {
    let values = crate::values::Values::new(0, 0);
    let name = SourceName::new(b"claude").unwrap();
    let grant =
        Grant { form: Form::Program(name), account: 1, generation: 2, valid: skein_lib::Duration::from_secs(60) };
    let filled = values.grants(&[grant], Time::ZERO);
    let [Some(GrantValue::Program { name: held })] = filled.as_ref() else { panic!("one named program value") };
    assert_eq!(*held, name);
}

#[test]
fn a_program_grants_charter_keeps_its_source_account() {
    let settings = fixtures::engine();
    let encoding = fixtures::encoding(&settings);
    let mut assignment = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
    assignment.run.sources = Box::new([Some(17)]);
    assignment.grants = Box::new([Grant {
        form: Form::Program(SourceName::new(b"alice").unwrap()),
        account: 17,
        generation: 2,
        valid: skein_lib::Duration::from_secs(60),
    }]);
    let empty = crate::values::Values::new(0, 0);
    let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::Assign { assignment: sent }, values, .. } =
        crate::assignment::down(
            assignment,
            &fixtures::forge_table(&fixtures::forges()),
            &encoding,
            fixtures::assignment_limits(&settings),
            &empty,
            Token::new(8),
            Time::ZERO,
        )
        .unwrap()
    else {
        panic!("assignment down")
    };
    let [grant] = sent.assignment.grants.as_ref() else { panic!("one program grant") };
    assert_eq!(grant.form, Form::Program(SourceName::new(b"alice").unwrap()));
    let [Some(GrantValue::Program { name })] = values.as_ref() else { panic!("one name without a table entry") };
    assert_eq!(name.as_bytes(), b"alice");
    let charter = decoded_charter(&sent.assignment.charter);
    assert_eq!((&charter.main.account), &Some(17));
    assert_eq!(charter.main.endpoint.as_ref(), b"fake");
}

#[test]
fn a_first_attempt_saves_writable_documents_without_enabling_repository_saves() {
    let settings = fixtures::engine();
    let encoding = fixtures::encoding(&settings);
    let values = fixtures::values_with_identity(1, b"forge-token");
    for (resume, documents) in [(false, None), (false, Some(false)), (false, Some(true)), (true, None)] {
        let mut run = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
        run.run.policy.resume = resume;
        if let Some(writable) = documents {
            let item = &run.workspace.repositories[0];
            run.workspace.documents = Some(Box::new(temper_engine_domain::DocumentsItem {
                destination: None,
                tag: item.tag,
                provider: item.provider,
                identity: item.identity,
                owner: item.owner.clone(),
                repository: item.name.clone(),
                name: b"documents".as_slice().into(),
                reference: b"refs/temper/temper/7/d7".as_slice().into(),
                start: Some([6; 32]),
                writable,
            }));
        }
        let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::Assign { assignment }, parts, .. } =
            crate::assignment::down(
                run,
                &fixtures::forge_table(&fixtures::forges()),
                &encoding,
                fixtures::assignment_limits(&settings),
                &values,
                Token::new(8),
                Time::ZERO,
            )
            .unwrap()
        else {
            panic!("assignment")
        };
        let items = temper_protocol_worker_wire::v1::Items::decode(
            &encoding.limits,
            &mut skein_lib::Reader::new(&parts[0].bytes),
        )
        .unwrap();
        assert_eq!(assignment.assignment.save, resume || documents == Some(true));
        assert_eq!(
            match &items.documents {
                Some(item) => Some(item.writable),
                None => None,
            },
            documents
        );
        if let Some(documents) = &items.documents {
            let home = items.repositories.get(0).unwrap();
            assert_eq!(
                (&documents.remote, &documents.git, documents.identity, documents.account),
                (&home.remote, &home.git, home.identity, home.account)
            );
        }
        assert_eq!(items.repositories.get(0).unwrap().save.is_some(), resume);
        assert!(!decoded_charter(&assignment.assignment.charter).resume, "the first attempt has no transcript yet");
    }
}

fn step_worker(service: &mut crate::Service, event: temper_engine_domain::Event) {
    let engine = service.engine.as_mut().expect("engine");
    let event = engine.worker_arrival(event);
    engine.step(event);
}

fn refused_read_call(service: &mut crate::Service, run: &temper_engine_domain::Assignment) {
    use temper_engine_domain as root;
    let name = jig_protocol_charter::call_name(&jig_protocol_charter::CallKey {
        activation: run.attempt,
        completion: 0,
        position: 1,
    });
    step_worker(
        service,
        root::Event::Worker(root::WorkerInput::Link {
            channel: Token::new(7),
            link: root::Link::Up {
                up: host::LinkUp::Call {
                    contract: 1,
                    run: Token::new(run.task),
                    attempt: Token::new(run.attempt),
                    call: name,
                    tool: b"read_branch".as_slice().into(),
                    writes: false,
                    input: br#"{"repository":"acme/shop","branch":"main"}"#.as_slice().into(),
                    deadline: skein_lib::Duration::from_secs(10),
                },
                parts: root::Parts::none(),
            },
        }),
    );
}

fn advance_refusal(service: &mut crate::Service) {
    use temper_engine_domain as root;
    let engine = service.engine.as_mut().unwrap();
    for _ in 0_u32..32 {
        if let Some(event) = engine.events.pop() {
            engine.step(event);
        }
        root::release(&mut engine.domain, &engine.env, &mut engine.requests);
        for _ in 0..engine.requests.len() {
            let request = engine.requests.pop().unwrap();
            crate::route::request(engine, request);
        }
        engine.store.iterate();
        crate::engine::answer(engine);
        engine.domain.reclaim();
        for note in &engine.notes {
            if let crate::Note::CallAdmissionRefused { .. } = note {
                return;
            }
        }
    }
}

#[test]
fn call_admission_refusals_reach_operator_notes_through_the_service() {
    let (mut service, run) = fixtures::claimed_chat();
    refused_read_call(&mut service, &run);
    advance_refusal(&mut service);
    let mut found = false;
    while let Some(note) = service.notes().pop() {
        if let crate::Note::CallAdmissionRefused { task, attempt, tool, layer, reason } = note {
            assert_eq!((task, attempt), (run.task, run.attempt));
            assert_eq!(tool.as_ref(), b"read_branch");
            assert_eq!((layer, reason), ("call-proof", "completion is zero"));
            found = true;
        }
    }
    assert!(found, "the shell receives the refusing layer and its reason");
}

#[test]
fn refusal_notes_resume_after_the_operator_sink_drains() {
    let (mut service, run) = fixtures::claimed_chat();
    let before = service.engine.as_ref().expect("engine").facts;
    while service.notes().room() > 0 {
        service.notes().push(crate::Note::ForgeLacking { number: 1, names: Box::new([]) });
    }
    refused_read_call(&mut service, &run);
    advance_refusal(&mut service);
    assert_eq!(service.engine.as_ref().unwrap().facts, before, "a full note sink leaves the fact queued");
    while service.notes().pop().is_some() {}
    let engine = service.engine.as_mut().unwrap();
    assert!(engine.work_pending(Time::ZERO));
    crate::engine::clock(engine, Time::ZERO, skein_lib::Wall::EPOCH);
    assert_eq!(engine.facts.checked_sub(before), Some(1));
    assert_eq!(engine.domain.facts_lost(), 0);
    let Some(crate::Note::CallAdmissionRefused { task, attempt, .. }) = service.notes().pop() else {
        panic!("queued refusal reaches the operator");
    };
    assert_eq!((task, attempt), (run.task, run.attempt));
}

/// Jobs receive the run path's repository records.
#[test]
fn a_jobs_forge_workspace_becomes_worker_items() {
    let mut repository = fixtures::repository(7, b"acme", b"shop");
    repository.start =
        temper_engine_domain::ForgeStart::Merge { branch: b"temper/change".as_slice().into(), base: [4; 32] };
    repository.push = Some(b"temper/change".as_slice().into());
    let items = job_items(repository, JobKind(3));
    assert!(!items.confined);
    assert_eq!(items.repositories.len(), 1);
    let item = items.repositories.get(0).unwrap();
    assert_eq!(item.remote.as_ref(), b"https://forge.example/acme/shop.git");
    assert_eq!(item.name.as_ref(), b"shop");
    assert_eq!(item.identity, 1);
    let temper_protocol_worker_wire::v1::Start::Merge(start) = &item.start else { panic!("merge start") };
    assert_eq!(start.branch.as_ref(), b"temper/change");
    assert_eq!(start.base, [4; 32]);
    let temper_protocol_worker_wire::v1::Access::Writable(access) = &item.access else { panic!("writable") };
    assert_eq!(access.push.as_ref(), b"temper/change");
    assert!(item.save.is_none());
}

#[test]
fn a_finish_update_carries_the_jobs_lease_without_push_admission() {
    use temper_protocol_worker_wire::v1::{Access, Start};
    let mut repository = fixtures::repository(7, b"acme", b"shop");
    repository.start = temper_engine_domain::ForgeStart::Commit([4; 32]);
    repository.expected = Some([5; 32]);
    repository.pin = Some([6; 32]);
    repository.save = None;
    repository.landing = None;
    repository.push = Some(b"temper/change".as_slice().into());
    for (kind, admit) in [(temper_engine_domain_forge::FINISH_KIND, false), (3, true)] {
        let items = job_items(repository.clone(), JobKind(kind));
        let item = items.repositories.get(0).expect("one repository");
        let Start::Commit(start) = &item.start else { panic!("offered commit start") };
        let Access::Writable(access) = &item.access else { panic!("leased writer") };
        assert_eq!(start.commit, [4; 32]);
        assert_eq!(access.expected, Some([5; 32]));
        assert_eq!(access.pin, Some([6; 32]));
        assert_eq!(access.push.as_ref(), b"temper/change");
        assert_eq!(item.admit, admit);
    }
}

fn job_items(
    repository: temper_engine_domain::ForgeRepository,
    kind: JobKind,
) -> temper_protocol_worker_wire::v1::Items {
    let mut service = fixtures::started();
    let engine = service.engine.as_mut().expect("engine");
    engine.workers.forges = fixtures::forge_table(&fixtures::forges());
    engine.workers.encoding = fixtures::encoding(&fixtures::engine());
    let workspace = temper_engine_domain::ForgeWorkspace {
        repositories: Box::new([repository]),
        ..temper_engine_domain::ForgeWorkspace::default()
    };
    let mut job = job_assignment(true);
    job.kind = kind;
    let event = crate::route::job_assignment(engine, Token::new(8), job, Some(&workspace)).expect("job encodes");
    let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::AssignJob { job }, parts, .. } = event else {
        panic!("job assignment")
    };
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].token, job.workspace.unwrap().items);
    temper_protocol_worker_wire::v1::Items::decode(
        &engine.workers.encoding.limits,
        &mut skein_lib::Reader::new(&parts[0].bytes),
    )
    .expect("worker items")
}
#[test]
fn a_prepare_jobs_items_allow_only_its_ordered_prefix_branches() {
    let mut repository = fixtures::repository(7, b"acme", b"shop");
    repository.start = temper_engine_domain::ForgeStart::Commit([4; 32]);
    repository.prefixes = Box::new([
        b"temper/61/l61".as_slice().into(),
        b"temper/61/l61-2".as_slice().into(),
        b"temper/61/l61-3".as_slice().into(),
    ]);
    let expected = repository.prefixes.clone();
    let items = job_items(repository, JobKind(3));
    let item = items.repositories.get(0).expect("train repository");
    let temper_protocol_worker_wire::v1::Access::Prefixes(prefixes) = &item.access else {
        panic!("only prefix creations are writable")
    };
    assert_eq!(prefixes.branches.as_slice(), expected.as_ref());
    assert!(item.save.is_none());
}

/// A job without repositories has no items part.
#[test]
fn a_job_without_a_forge_workspace_sends_no_part() {
    let mut service = fixtures::started();
    let engine = service.engine.as_mut().expect("engine");
    let event = crate::route::job_assignment(engine, Token::new(8), job_assignment(false), None).expect("job encodes");
    let jig_protocol_engine_workers::Event::Down { down: host::LinkDown::AssignJob { job }, parts, .. } = event else {
        panic!("job assignment")
    };
    assert!(job.workspace.is_none());
    assert!(parts.is_empty());
}

fn job_assignment(workspace: bool) -> host::JobAssignment {
    host::JobAssignment {
        run: Token::new(7),
        attempt: Token::new(2),
        kind: JobKind(3),
        spec: b"merge spec".as_slice().into(),
        deadline: skein_lib::Duration::from_secs(600),
        workspace: if workspace { Some(host::Workspace { workstream: 4, items: Token::new(9) }) } else { None },
        grants: Box::new([]),
    }
}

fn diagnostic_answer(
    run: &temper_engine_domain::Assignment,
    ending: host::Ending,
    spent: u64,
) -> temper_engine_domain::Event {
    use temper_engine_domain as root;
    root::Event::Worker(root::WorkerInput::Link {
        channel: Token::new(7),
        link: root::Link::Up {
            up: host::LinkUp::Answer {
                run: Token::new(run.task),
                attempt: Token::new(run.attempt),
                answer: host::RunAnswer {
                    bound: None,
                    cut: Box::new([]),
                    read: None,
                    refused: Box::new([]),
                    turns: 0,
                    spent,
                    ending,
                },
            },
            parts: root::Parts::none(),
        },
    })
}

/// A failed answer reaches the operator once.
#[test]
fn failed_answer_detail_reaches_operator_once() {
    for full in [false, true] {
        check_answer_diagnostic(
            host::Ending::Failed {
                failure: host::Failure::Run(host::RunFailure::Model),
                detail: b"program claude exit 1: bad stream".as_slice().into(),
                work: host::Work { left: None, saved: None },
                model: None,
            },
            47,
            full,
        );
    }
}

/// Refusal evidence survives pressure, once.
#[test]
fn refused_answer_reason_reaches_operator_once() {
    for reason in [
        host::Refusal::Invalid(host::Invalid::Charter),
        host::Refusal::Invalid(host::Invalid::Start {
            cause: host::StartCause::Other,
            why: b"assignment cannot encode: charter.fixed_owned 82,884, bound 65,536, wire ceiling 67,108,864"
                .as_slice()
                .into(),
        }),
        host::Refusal::Invalid(host::Invalid::Start {
            cause: host::StartCause::Other,
            why: b"assignment of 1300000 bytes past the link's room of 1048576 bytes".as_slice().into(),
        }),
    ] {
        for full in [false, true] {
            check_answer_diagnostic(host::Ending::Refused(reason.clone()), 0, full);
        }
    }
}

/// Restore a job and its procedure parent, then claim it on the fixture channel.
fn claimed_job() -> (crate::Service, host::JobAssignment) {
    use temper_engine_domain::{Record, Write};
    let settings = fixtures::engine_with_jobs();
    let merge = crate::limits::merge_bound();
    let mut store = fixtures::completed_store_for(fixtures::engine_with_jobs());
    let mut task = fixtures::task_record(1);
    task.part = tasks::ExecutorPart::new(tasks::Executor::Job { kind: merge.kind.0 });
    task.flags = tasks::Flags::PLAIN;
    task.spec.words = Box::new([]);
    task.spec.parameters = Box::new([]);
    task.spec.inputs = Box::new([]);
    task.spec.asks = false;
    let mut parent = fixtures::task_record(2);
    parent.part = tasks::ExecutorPart::new(tasks::Executor::Procedure { connector: 1, code: 2 });
    parent.numbers.budget = 0;
    parent.authority.budget.spend = 0;
    parent.funder = task.funder;
    parent.delegates = Box::new([task.number]);
    parent.references = Box::new([task.number]);
    task.requester = tasks::Party::Task(parent.number);
    task.root = parent.number;
    task.depth = 1;
    let Some(Record::Core(core::Record::Core(core::CoreRecord::Deployment(mut header)))) =
        fixtures::load(&mut store, root::Range::Core(root::CoreRange::Deployment)).into_iter().next()
    else {
        panic!("completed deployment header")
    };
    header.tasks = 2;
    header.commits = header.commits.checked_add(1).unwrap();
    task.contract = tasks::Contract::Job { bytes: 32 };
    task.spec.job = Some(Box::new(tasks::JobSpec {
        bytes: Box::new([]),
        deadline: skein_lib::Duration::from_secs(10),
        worker: None,
    }));
    fixtures::commit(
        &mut store,
        header.commits,
        Box::new([
            Write::Save(Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(task))))),
            Write::Save(Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(parent))))),
            Write::Save(Record::Core(core::Record::Core(core::CoreRecord::Deployment(header)))),
        ]),
    );
    let Some(jig_protocol_store::Event::Committed { .. }) = store.host.above.pop() else {
        panic!("fixture commit");
    };
    let mut restored = fixtures::start_configured(settings, &[(1, 100)], Some(store), false, false);
    fixtures::restart(&mut restored);
    let jig_protocol_engine_workers::host::Output::Hello { mut hello, channel, .. } = hello_for_loss_notes(0) else {
        unreachable!()
    };
    hello.jobs = Box::new([merge]);
    restored.engine.as_mut().unwrap().step(temper_engine_domain::Event::Worker(
        temper_engine_domain::WorkerInput::Link {
            channel,
            link: temper_engine_domain::Link::Hello { worker: 0, hello },
        },
    ));
    let mut delivered = skein_lib::Queue::uncapped();
    fixtures::settle_root(&mut restored, &mut delivered);
    let mut assigned = None;
    while let Some(delivery) = delivered.pop() {
        if let temper_engine_domain::Delivery::AssignedJob { channel, job, .. } = delivery {
            assert_eq!(channel, Token::new(7), "the covering worker receives the job");
            assigned = Some(job);
        }
    }
    (restored, assigned.expect("the restored job is assigned after the covering hello"))
}

#[test]
fn job_answer_evidence_reaches_operator_once() {
    use temper_engine_domain::{JobDiagnostic, JobDiagnosticEnding};
    for (ending, diagnostic) in [
        (
            host::JobEnding::Failed {
                failure: host::JobFailure::Unprepared(host::Preparation::Transient),
                detail: b"fetch base: Broken".as_slice().into(),
                work: host::Work { left: None, saved: None },
            },
            JobDiagnosticEnding::Failed {
                failure: host::JobFailure::Unprepared(host::Preparation::Transient),
                detail: b"fetch base: Broken".as_slice().into(),
            },
        ),
        (
            host::JobEnding::Refused(host::JobRefusal::Invalid(host::JobInvalid::Start {
                why: b"job spec".as_slice().into(),
            })),
            JobDiagnosticEnding::Refused(host::JobRefusal::Invalid(host::JobInvalid::Start {
                why: b"job spec".as_slice().into(),
            })),
        ),
    ] {
        for full in [false, true] {
            let (mut service, job) = claimed_job();
            let task = job.run.raw();
            let attempt = job.attempt.raw();
            while service.notes().pop().is_some() {}
            let expected = crate::Note::JobAnswered(JobDiagnostic {
                task,
                run: task,
                attempt,
                kind: 3,
                ending: match &diagnostic {
                    JobDiagnosticEnding::Failed { failure, detail } => {
                        JobDiagnosticEnding::Failed { failure: *failure, detail: detail.clone() }
                    }
                    JobDiagnosticEnding::Refused(reason) => JobDiagnosticEnding::Refused(reason.clone()),
                },
            });
            for delivery in 0_u32..2 {
                if full {
                    while service.notes().room() > 0 {
                        service.notes().push(crate::Note::ForgeLacking { number: 1, names: Box::new([]) });
                    }
                }
                step_worker(
                    &mut service,
                    temper_engine_domain::Event::Worker(temper_engine_domain::WorkerInput::Link {
                        channel: Token::new(7),
                        link: temper_engine_domain::Link::Up {
                            up: host::LinkUp::JobAnswer {
                                run: Token::new(task),
                                attempt: Token::new(attempt),
                                answer: ending.clone(),
                            },
                            parts: temper_engine_domain::Parts::none(),
                        },
                    }),
                );
                advance_refusal(&mut service);
                if full {
                    while let Some(note) = service.notes().pop() {
                        assert_eq!(note, crate::Note::ForgeLacking { number: 1, names: Box::new([]) });
                    }
                }
                let engine = service.engine.as_mut().unwrap();
                crate::engine::clock(engine, engine.env.now, engine.env.wall);
                fixtures::settle_root(&mut service, &mut skein_lib::Queue::uncapped());
                let mut found = 0;
                while let Some(note) = service.notes().pop() {
                    if let crate::Note::JobAnswered(_) = note {
                        assert_eq!(note, expected);
                        found += 1;
                    }
                }
                assert_eq!(found, u32::from(delivery == 0), "once per accepted job answer");
            }
        }
    }
}

fn expected_run_note(run: &temper_engine_domain::Assignment, ending: &host::Ending) -> crate::Note {
    use temper_engine_domain::{RunDiagnostic, RunRefusalDiagnostic};
    match ending {
        host::Ending::Failed { failure, detail, .. } => crate::Note::RunFailed(RunDiagnostic {
            task: run.task,
            run: run.task,
            attempt: run.attempt,
            failure: *failure,
            detail: detail.clone(),
        }),
        host::Ending::Refused(reason) => crate::Note::RunRefused(RunRefusalDiagnostic {
            task: run.task,
            run: run.task,
            attempt: run.attempt,
            reason: reason.clone(),
        }),
        host::Ending::Ended { .. } | host::Ending::Parked { .. } => panic!("diagnostic ending"),
    }
}

fn check_answer_diagnostic(ending: host::Ending, spent: u64, full: bool) {
    let (mut service, run) = fixtures::claimed_chat();
    let expected = expected_run_note(&run, &ending);
    while service.notes().pop().is_some() {}
    for delivery in 0_u32..2 {
        if full {
            while service.notes().room() > 0 {
                service.notes().push(crate::Note::ForgeLacking { number: 1, names: Box::new([]) });
            }
        }
        let event = diagnostic_answer(&run, ending.clone(), spent);
        step_worker(&mut service, event);
        if full {
            advance_refusal(&mut service);
            while let Some(note) = service.notes().pop() {
                assert_eq!(note, crate::Note::ForgeLacking { number: 1, names: Box::new([]) });
            }
            let engine = service.engine.as_mut().unwrap();
            crate::engine::clock(engine, engine.env.now, engine.env.wall);
        }
        fixtures::settle_root(&mut service, &mut skein_lib::Queue::uncapped());
        let mut found = 0_u32;
        while let Some(note) = service.notes().pop() {
            if let crate::Note::RunFailed(_) | crate::Note::RunRefused(_) = note {
                assert_eq!(note, expected);
                found = found.saturating_add(1);
            }
        }
        assert_eq!(found, u32::from(delivery == 0), "one diagnostic per answer; full={full}; {ending:?}");
    }
}

#[test]
fn opening_layouts_and_each_refusals_text_reach_shell_notes() {
    use jig_protocol_engine_workers::host::Output;
    let mut service = fixtures::started();
    let workers = &mut service.engine.as_mut().unwrap().workers;
    let worker: Box<[u8]> = b"worker-a".as_slice().into();
    let converted = skein_lib::List::from_boxed(Box::new([Box::from("smith-charter")]));
    let mut events = skein_lib::Queue::uncapped();
    let job = jig_domain_link::JobBound {
        kind: JobKind(4),
        spec: 16_384,
        result: 512,
        deadline: skein_lib::Duration::from_secs(600),
    };
    let statement = jig_protocol_engine_workers::Statement {
        wires: skein_lib::List::from_boxed(Box::new([
            jig_protocol_engine_workers::Stated {
                name: "example-wire".into(),
                layout: [4; 32],
                text: b"extra".as_slice().into(),
            },
            jig_protocol_engine_workers::Stated {
                name: "smith-charter".into(),
                layout: [5; 32],
                text: b"peer text".as_slice().into(),
            },
        ])),
        output: 4096,
        terms: skein_lib::List::from_boxed(Box::new([skein_channel::Term { kind: 12, largest: 34 }])),
        jobs: skein_lib::List::from_boxed(Box::new([job])),
    };
    workers.route(Output::Opened { worker: worker.clone(), converted: converted.clone(), statement }, &mut events);
    assert_eq!(workers.notes.pop(), Some(crate::Note::WorkerOpened { worker: worker.clone(), converted }));
    let Some(root::Event::Worker(root::WorkerInput::Opened { worker: name, statement })) = events.pop() else {
        panic!("accepted opening reaches the root");
    };
    assert_eq!(name.as_ref(), "worker-a");
    assert_eq!(
        statement,
        root::WorkerStatement {
            wires: Box::new([
                root::OpenedWire { name: "example-wire".into(), layout: [4; 32], text: b"extra".as_slice().into() },
                root::OpenedWire {
                    name: "smith-charter".into(),
                    layout: [5; 32],
                    text: b"peer text".as_slice().into()
                },
            ]),
            output: 4096,
            terms: Box::new([root::OpenedTerm { kind: 12, largest: 34 }]),
            jobs: Box::new([job]),
        }
    );
    let text: Box<[u8]> = b"wire example-wire: the worker states none".as_slice().into();
    for _ in 0_u8..2 {
        workers.route(Output::Refused { worker: Some(worker.clone()), reason: 257, text: text.clone() }, &mut events);
        assert_eq!(
            workers.notes.pop(),
            Some(crate::Note::WorkerOpeningRefused { worker: Some(worker.clone()), reason: 257, text: text.clone() })
        );
    }
    assert!(events.is_empty(), "operator notes reach no domain");
    assert!(workers.notes.is_empty());
}

#[test]
fn worker_opening_ends_are_suppressed_by_name_and_reason_until_hello() {
    use jig_protocol_engine_workers::{Loss, host::Output};
    for (worker, position) in
        [(Some(b"worker-a".as_slice()), Some(0)), (Some(b"worker-b".as_slice()), Some(1)), (None, None)]
    {
        let mut service = fixtures::started();
        let workers = &mut service.engine.as_mut().unwrap().workers;
        let worker = match worker {
            Some(name) => Some(Box::from(name)),
            None => None,
        };
        let mut events = skein_lib::Queue::uncapped();
        workers.down(Time::ZERO, jig_protocol_engine_workers::Event::Workers(fixtures::opening_workers()), &mut events);
        let why = Loss::Refused { reason: 256 };
        for _ in 0_u8..2 {
            workers.route(Output::Ended { worker: worker.clone(), channel: None, why }, &mut events);
        }
        assert_eq!(workers.notes.pop(), Some(crate::Note::WorkerOpeningEnded { worker: worker.clone(), why }));
        assert!(workers.notes.is_empty(), "the same opening refusal prints once");
        let other = u32::from(position == Some(0));
        workers.route(hello_for_loss_notes(other), &mut events);
        workers.route(Output::Ended { worker: worker.clone(), channel: None, why }, &mut events);
        assert!(workers.notes.is_empty(), "another worker's hello does not reset this name");
        if let Some(position) = position {
            workers.route(hello_for_loss_notes(position), &mut events);
            workers.route(Output::Ended { worker: worker.clone(), channel: None, why }, &mut events);
            assert_eq!(workers.notes.pop(), Some(crate::Note::WorkerOpeningEnded { worker: worker.clone(), why }));
        }
        let changed = Loss::Refused { reason: 257 };
        workers.route(Output::Ended { worker: worker.clone(), channel: None, why: changed }, &mut events);
        assert_eq!(workers.notes.pop(), Some(crate::Note::WorkerOpeningEnded { worker: worker.clone(), why: changed }));
        // A channel that said hello prints on every end, including the same cause.
        for channel in [Token::new(7), Token::new(8)] {
            workers.route(Output::Ended { worker: worker.clone(), channel: Some(channel), why }, &mut events);
            assert_eq!(workers.notes.pop(), Some(crate::Note::WorkerLost { worker: worker.clone(), channel, why }));
        }
        assert!(workers.notes.is_empty());
    }
}

/// Every unsent record has one operator note.
#[test]
fn each_unsent_record_reaches_the_operator_once() {
    use jig_protocol_engine_workers::{Bound, Unsent, host::Output};
    use jig_protocol_worker_wire::{
        Kind,
        layouts::{Cause, Unconverted},
    };
    let mut service = fixtures::started();
    let workers = &mut service.engine.as_mut().unwrap().workers;
    let mut events = skein_lib::Queue::uncapped();
    let worker: Box<[u8]> = b"worker-a".as_slice().into();
    let channel = Token::new(7);
    let problem = Unconverted {
        wire: "temper-worker-wire".into(),
        declaration: "Identity".into(),
        part: "email".into(),
        cause: Cause::Field,
    };
    for (kind, bound, mismatch) in [
        (Kind::Assignment, Bound::Room(1_048_576), false),
        (Kind::Assignment, Bound::Translation(problem.clone()), false),
        (Kind::Grant, Bound::Translation(problem), true),
    ] {
        let unsent = Unsent { kind, bytes: 1_300_000, bound };
        workers.route(Output::Unsent { worker: worker.clone(), channel, unsent: unsent.clone() }, &mut events);
        assert_eq!(workers.notes.len(), 1, "one unsent record produces one operator note");
        assert_eq!(workers.notes.pop(), Some(crate::Note::WorkerUnsent { worker: worker.clone(), channel, unsent }));
        if mismatch {
            let Some(root::Event::Worker(root::WorkerInput::Link { channel: found, link: root::Link::Mismatch })) =
                events.pop()
            else {
                panic!("running refusal mismatches the channel")
            };
            assert_eq!(found, channel);
        }
        assert_eq!(events.len(), 0, "only a running record's layout refusal mismatches the channel");
    }
}

fn hello_for_loss_notes(worker: u32) -> jig_protocol_engine_workers::host::Output {
    jig_protocol_engine_workers::host::Output::Hello {
        worker,
        channel: Token::new(7),
        hello: jig_domain_link::Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            jobs: Box::new([]),
            slots: 1,
            stop_bound: skein_lib::Duration::from_millis(100),
            workstreams: Box::new([]),
            hosting: Box::new([]),
            bounds: fixtures::worker_agent().bounds,
        },
    }
}

#[test]
fn a_warm_hello_maps_only_adopted_git_remotes_from_one_complete_record() {
    use temper_protocol_worker_wire::v1::{Base, Bases, CEILINGS, Record};
    let mut service = fixtures::ready();
    super::reds::seed_reds(&mut service, 77);
    let engine = service.engine.as_mut().unwrap();
    engine.workers.forges.get_mut(1).unwrap().git = b"https://git.example/mirror".as_slice().into();
    let mut bases = skein_lib::List::with_capacity(4);
    for (remote, head) in [
        (b"https://git.example/mirror/demo/widget.git".as_slice(), [8; 32]),
        (b"https://forge.example/demo/widget.git", [9; 32]),
        (b"https://git.example/mirror/demo/orphan.git", [10; 32]),
        (b"https://git.example/mirror/demo/widget.git", [7; 32]),
    ] {
        bases.push(Base { remote: remote.into(), head }).unwrap();
    }
    let valid = Bases { bases }.encode(&CEILINGS).unwrap();
    let tailed = skein_lib::bytes::concat(&[&valid, b"\0"]);
    let repository = skein_forge::api::Repository { forge: 1, repository: 41 };
    for (bytes, limit, expected) in [
        (valid.as_ref(), 256, [(repository, [8; 32])].as_slice()),
        (tailed.as_ref(), 256, [].as_slice()),
        (&valid[..valid.len() - 1], 256, [].as_slice()),
        (valid.as_ref(), 3, [].as_slice()),
        (b"".as_slice(), 256, [].as_slice()),
    ] {
        engine.workers.encoding.limits.bases_bases = limit;
        let jig_protocol_engine_workers::host::Output::Hello { worker, channel, mut hello } = hello_for_loss_notes(0)
        else {
            unreachable!();
        };
        hello.application = bytes.into();
        let event = root::Event::Worker(root::WorkerInput::Link { channel, link: root::Link::Hello { worker, hello } });
        let root::Event::Worker(root::WorkerInput::Link {
            channel: offered,
            link: root::Link::HelloWithBases { worker: position, hello, bases },
        }) = engine.worker_hello(event)
        else {
            panic!("the service hands a mapped hello to the root");
        };
        assert_eq!((offered, position), (channel, worker));
        assert_eq!(bases.as_ref(), expected);
        assert!(hello.application.is_empty(), "raw remote strings do not reach the root");
    }
}

#[test]
fn worker_loss_notes_wait_for_the_operator_sink_without_blocking_the_link() {
    use jig_protocol_engine_workers::{Loss, host::Output};
    let mut service = fixtures::started();
    let engine = service.engine.as_mut().unwrap();
    for _ in 0..engine.notes.capacity() {
        engine.notes.push(crate::Note::ForgeLacking { number: 1, names: Box::new([]) });
    }
    let worker = Some(b"worker-a".as_slice().into());
    let channel = Token::new(7);
    engine.workers.route(
        Output::Ended { worker: worker.clone(), channel: Some(channel), why: Loss::Silence },
        &mut engine.events,
    );
    engine.workers.route(Output::Ended { worker: None, channel: None, why: Loss::NoRoom }, &mut engine.events);
    engine.drain_worker_notes();
    assert_eq!(engine.workers.notes.len(), 2, "a full diagnostic sink retains both lines");
    while engine.notes.pop().is_some() {}
    crate::engine::clock(engine, Time::ZERO, skein_lib::Wall::EPOCH);
    assert_eq!(engine.notes.pop(), Some(crate::Note::WorkerLost { worker, channel, why: Loss::Silence }));
    assert_eq!(engine.notes.pop(), Some(crate::Note::WorkerOpeningEnded { worker: None, why: Loss::NoRoom }));
    assert!(engine.workers.notes.is_empty());
    assert!(engine.notes.is_empty());
}

#[test]
fn each_unsent_pause_reaches_a_shell_note_not_the_domain() {
    use jig_domain_link::PauseMode;
    use jig_protocol_engine_workers::host::Output;
    let mut service = fixtures::started();
    let workers = &mut service.engine.as_mut().unwrap().workers;
    let worker: Box<[u8]> = b"w2".as_slice().into();
    let mut events = skein_lib::Queue::uncapped();
    for mode in [PauseMode::Resume, PauseMode::Pause, PauseMode::Drain] {
        workers.route(Output::Unpaused { worker: worker.clone(), version: 18, mode }, &mut events);
        assert_eq!(
            workers.notes.pop(),
            Some(crate::Note::WorkerUnpaused { worker: worker.clone(), version: 18, mode })
        );
        assert!(workers.notes.is_empty(), "one note per ask");
        assert!(events.is_empty(), "the outcome is a log note, not a domain input");
    }
}

#[test]
fn each_workers_restart_outcome_reaches_a_shell_note() {
    use jig_protocol_engine_workers::host::Output;
    let mut service = fixtures::started();
    let workers = &mut service.engine.as_mut().unwrap().workers;
    let worker: Box<[u8]> = b"worker-a".as_slice().into();
    let mut events = skein_lib::Queue::uncapped();
    for (version, wait) in [(15, Some(skein_lib::Duration::from_millis(1_200_000))), (14, None)] {
        workers.route(Output::Told { worker: worker.clone(), version, wait }, &mut events);
        assert_eq!(workers.notes.pop(), Some(crate::Note::WorkerTold { worker: worker.clone(), version, wait }));
        assert!(events.is_empty(), "the outcome is a log note, not a domain input");
    }
}
