//! The change's parameter text, bounded amendment words and hook job specs.
use crate::change_llm;
use jig_domain_tasks as tasks;
use skein_lib::List;
use temper_engine_domain_forge::{
    self as forge,
    change_words::producer_amendment_words,
    routing::{append, catch_up_commit},
};

const SHA1: [u8; 32] = [
    0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef,
    0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const SHA256: [u8; 32] = [0xab; 32];
const COMMITS: &[([u8; 32], &[u8])] = &[
    (SHA1, b"abcdef0123456789abcdef0123456789abcdef01"),
    (SHA256, b"abababababababababababababababababababababababababababababababab"),
];

fn choice(model: u8, effort: Option<u8>) -> tasks::LlmChoice {
    tasks::LlmChoice {
        later: None,
        account: None,
        main: tasks::ModelEffort { model, effort, speed: None },
        subagents: Box::new([]),
    }
}

fn choice_at_speed(model: u8, effort: Option<u8>, speed: &[u8]) -> tasks::LlmChoice {
    let mut llm = choice(model, effort);
    llm.main.speed = Some(skein_lib::Name::from_checked(speed).expect("speed fixture fits"));
    llm
}

#[test]
fn change_llm_text_round_trips_each_role_and_optional_effort() {
    for (text, producer, llm) in [
        (b";;".as_slice(), None, crate::ChangeLlm::default()),
        (b"6;;", Some(6), crate::ChangeLlm::default()),
        (b";3;", None, crate::ChangeLlm { producer: Some(choice(3, None)), review: None }),
        (b";;3.0", None, crate::ChangeLlm { producer: None, review: Some(choice(3, Some(0))) }),
        (
            b"6;3.1 0.0 2;3.0",
            Some(6),
            crate::ChangeLlm {
                producer: Some(tasks::LlmChoice {
                    subagents: Box::new([
                        tasks::ModelEffort { model: 0, effort: Some(0), speed: None },
                        tasks::ModelEffort { model: 2, effort: None, speed: None },
                    ]),
                    ..choice(3, Some(1))
                }),
                review: Some(choice(3, Some(0))),
            },
        ),
        (
            b"6;3.1@ultrafast 0.0 2;3.0@standard",
            Some(6),
            crate::ChangeLlm {
                producer: Some(tasks::LlmChoice {
                    subagents: Box::new([
                        tasks::ModelEffort { model: 0, effort: Some(0), speed: None },
                        tasks::ModelEffort { model: 2, effort: None, speed: None },
                    ]),
                    ..choice_at_speed(3, Some(1), b"ultrafast")
                }),
                review: Some(choice_at_speed(3, Some(0), b"standard")),
            },
        ),
        (
            b"4294967295;255.255;0",
            Some(u32::MAX),
            crate::ChangeLlm { producer: Some(choice(u8::MAX, Some(u8::MAX))), review: Some(choice(0, None)) },
        ),
    ] {
        assert_eq!(change_llm::spell(producer, &llm).as_ref(), text);
        assert_eq!(change_llm::read(text), Some((producer, llm)));
    }
}

#[test]
fn change_llm_text_refuses_malformed_parts_and_too_many_entries() {
    for text in [
        b"".as_slice(),
        b";",
        b";;;",
        b"6;3",
        b"0;;",
        b"4294967296;;",
        b"-1;;",
        b"+1;;",
        b"x;;",
        b";256;",
        b";1.256;",
        b";1.;",
        b";.1;",
        b";1.2.3;",
        b";1@;",
        b";1@abcdefghijklmnopqrstuvwxyz0123456;",
        b";1@Fast;",
        b";1@fast@standard;",
        b";;1@fast.speed",
        b";1@\xff;",
        b"; 1;",
        b";1 ;",
        b";1  2;",
        b";1\t2;",
        b";x;",
        b";;1  ",
        b";;\xff",
        b" 6;;",
    ] {
        assert_eq!(change_llm::read(text), None, "{text:?}");
    }
    let mut text = List::with_capacity(140);
    append(&mut text, b";0");
    for _ in 0..tasks::MODELS {
        append(&mut text, b" 1");
    }
    text.push(b';').unwrap();
    let accepted = change_llm::read(text.as_slice()).expect("main plus MODELS sub-agents");
    assert_eq!(change_llm::spell(accepted.0, &accepted.1).as_ref(), text.as_slice());
    text.truncate(text.len().checked_sub(1).expect("semicolon"));
    append(&mut text, b" 2;");
    assert_eq!(change_llm::read(text.as_slice()), None);
}

#[test]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "unit fixtures format expected protocol bytes and resolution text"
)]
fn a_merge_jobs_spec_is_its_command_and_its_two_commits() {
    use temper_protocol_worker_wire::v1::{self, Record};
    for (head, head_text) in COMMITS {
        for (base, base_text) in COMMITS {
            let bytes = forge::jobs::merge(b"fabrig", Some(b".temper/merge"), head, base, 4096).expect("merge spec");
            let decoded = v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).unwrap();
            assert_eq!(decoded.command.as_ref(), b"fabrig/.temper/hooks/merge");
            assert!(decoded.find && !decoded.refusal);
            assert_eq!(decoded.fallback.as_ref(), b"fabrig/.temper/merge");
            let expected = alloc::format!(
                "{{\"version\":1,\"head\":\"{}\",\"base\":\"{}\"}}",
                core::str::from_utf8(head_text).unwrap(),
                core::str::from_utf8(base_text).unwrap(),
            );
            assert_eq!(decoded.request.as_ref(), expected.as_bytes());
            let bound = u32::try_from(bytes.len()).unwrap();
            assert_eq!(forge::jobs::merge(b"fabrig", Some(b".temper/merge"), head, base, bound), Some(bytes));
            assert_eq!(forge::jobs::merge(b"fabrig", Some(b".temper/merge"), head, base, bound - 1), None);
        }
    }
}

/// temper/docs/design/domain/worker/jobs.md: preserve the close request whole.
#[test]
fn a_close_jobs_spec_is_its_command_and_its_request() {
    use temper_protocol_worker_wire::v1::{self, Record};
    let request = br#"{"version":1,"goal":7,"changes":[{"task":9,"landed":true}]}"#;
    let bytes = forge::jobs::close(b"fabrig", Some(b".temper/close"), request, 16384).expect("close spec");
    let decoded = v1::JobSpec::decode(&v1::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("job spec");
    assert_eq!(decoded.command.as_ref(), b"fabrig/.temper/hooks/close");
    assert!(decoded.find && decoded.refusal);
    assert_eq!(decoded.fallback.as_ref(), b"fabrig/.temper/close");
    assert_eq!(decoded.request.as_ref(), request);
    let bound = u32::try_from(bytes.len()).expect("bounded spec");
    assert_eq!(forge::jobs::close(b"fabrig", Some(b".temper/close"), request, bound), Some(bytes));
    assert_eq!(
        forge::jobs::close(b"fabrig", Some(b".temper/close"), request, bound.checked_sub(1).expect("nonempty spec")),
        None
    );
}

/// temper/docs/design/domain/forge/change/README.md, 1: parameter 16 carries canonical commit text.
#[test]
fn catch_up_parameter_requires_a_lowercase_commit_and_pads_sha_one() {
    let mut sha_one = [0_u8; 32];
    sha_one.get_mut(..20).expect("SHA-1 prefix").fill(0xaa);
    assert_eq!(catch_up_commit(&[b'a'; 40]), Some(sha_one));
    assert_eq!(catch_up_commit(&[b'a'; 64]), Some([0xaa; 32]));
    for text in [b"".as_slice(), &[b'a'; 39], &[b'a'; 41], &[b'a'; 63], &[b'a'; 65], &[b'A'; 40], &[b'g'; 64]] {
        assert_eq!(catch_up_commit(text), None);
    }
}

/// temper/docs/design/domain/forge/change/questions.md, 1: the amendment reason fits the message bound.
#[test]
fn a_producer_amendment_cuts_a_long_reason_at_its_end() {
    let prefix = b"Task 41, your change, was amended to spec revision 3. Your spec now holds its amended words; work to them from here on. Its reason: ";
    let short = producer_amendment_words(41, 3, b"Widen to the CLI", 512);
    assert_eq!(short.as_ref(), b"Task 41, your change, was amended to spec revision 3. Your spec now holds its amended words; work to them from here on. Its reason: Widen to the CLI");
    let reason = "\u{00e9}".repeat(256);
    let long = producer_amendment_words(41, 3, reason.as_bytes(), 512);
    assert!(long.len() <= 512);
    assert!(long.starts_with(prefix));
    assert!(long.ends_with("…".as_bytes()));
    let mut expected = List::uncapped();
    append(&mut expected, prefix);
    append(&mut expected, "\u{00e9}".repeat(188).as_bytes());
    append(&mut expected, "…".as_bytes());
    assert_eq!(long.as_ref(), expected.as_slice(), "the cut keeps UTF-8 whole");
}
