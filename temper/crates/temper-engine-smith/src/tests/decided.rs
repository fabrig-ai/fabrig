//! The decision tool's bounds and words.
use super::{Problem, decided, engine};
use temper_engine_domain_forge as forge;

fn input(question: &str, options: &[&str], took: u64, why: &str, kind: &str) -> Box<[u8]> {
    format!(r#"{{"question":"{question}","options":{options:?},"took":{took},"why":"{why}","kind":"{kind}"}}"#)
        .into_bytes()
        .into_boxed_slice()
}

fn with_fields(fields: &str) -> Box<[u8]> {
    format!(r#"{{"question":"Q","options":["A","B"],"took":0,"why":"W","kind":"tests",{fields}}}"#)
        .into_bytes()
        .into_boxed_slice()
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the decoder test converts the kit's ASCII kind names into JSON strings")]
fn decided_decodes() {
    for expected in temper_protocol_reaches::Kind::ALL {
        let kind = core::str::from_utf8(expected.name()).expect("kind name");
        let call = decided(b"decided", &input("Which?", &["A", "B"], 1, "Fits", kind)).expect("decision decodes");
        assert_eq!(
            call.tool,
            engine::Tool::Decided(forge::DecidedCall {
                question: Box::from(b"Which?".as_slice()),
                options: Box::new([Box::from(b"A".as_slice()), Box::from(b"B".as_slice())]),
                took: 1,
                why: Box::from(b"Fits".as_slice()),
                kind: expected,
                paths: Box::new([]),
                under: 0,
                answers: None,
            })
        );
    }
    assert_eq!(
        decided(b"decided", &input("Q", &["A", "B"], 0, "W", "unknown")),
        Err(Problem::Range(
            b"kind: wording, retry, implementation, tests, dependency, departure, money, irreversible, rules, other or findings"
        ))
    );
    let original = r#"{"question":"Q","options":["A","B"],"took":0,"why":"W","kind":"retry"}"#;
    for (field, member) in [
        (b"question".as_slice(), "\"question\":\"Q\","),
        (b"options", "\"options\":[\"A\",\"B\"],"),
        (b"took", "\"took\":0,"),
        (b"why", "\"why\":\"W\","),
        (b"kind", ",\"kind\":\"retry\""),
    ] {
        assert_eq!(decided(b"decided", original.replace(member, "").as_bytes()), Err(Problem::Missing(field)));
    }
    let mut schema = None;
    for spec in &crate::calls::SPECS {
        if spec.name == b"decided" {
            schema = Some(spec.schema);
        }
    }
    let schema = schema.expect("decided is declared");
    let schema = crate::json::parse(schema).expect("schema JSON");
    assert_eq!(schema.required(b"additionalProperties").unwrap(), &crate::json::Value::Boolean(false));
    let properties = schema.required(b"properties").unwrap();
    let kinds = properties.required(b"kind").unwrap().required(b"enum").unwrap().array(b"enum").unwrap();
    assert_eq!(kinds.len(), temper_protocol_reaches::Kind::ALL.len());
    for (value, kind) in kinds.iter().zip(temper_protocol_reaches::Kind::ALL) {
        assert_eq!(value.text(b"kind").unwrap().as_ref(), kind.name());
    }
    let paths = properties.required(b"paths").unwrap();
    assert_eq!(paths.required(b"maxItems").unwrap().number(b"maxItems").unwrap(), 16);
    assert_eq!(paths.required(b"items").unwrap().required(b"type").unwrap().text(b"type").unwrap().as_ref(), b"string");
    let under = properties.required(b"under").unwrap();
    assert_eq!(under.required(b"minimum").unwrap().number(b"minimum").unwrap(), 1);
    assert_eq!(under.required(b"maximum").unwrap().number(b"maximum").unwrap(), 20);
    for under in [1, 20] {
        let fields = format!(r#""paths":{:?},"under":{under}"#, vec!["x".repeat(256); 16]);
        let decoded = decided(b"decided", &with_fields(&fields)).expect("at path and item bounds");
        let engine::Tool::Decided(call) = decoded.tool else { panic!("decided") };
        assert_eq!(call.paths.len(), 16);
        assert_eq!(call.paths[0].as_ref(), "x".repeat(256).as_bytes());
        assert_eq!(u64::from(call.under), under);
    }
}

#[test]
fn decided_refuses_past_its_bounds() {
    let question = "q".repeat(forge::DECIDED_QUESTION_BYTES);
    let option = "o".repeat(forge::DECIDED_OPTION_BYTES);
    let why = "w".repeat(forge::DECIDED_WHY_BYTES);
    for options in [vec![option.as_str(); 2], vec![option.as_str(); 6]] {
        decided(b"decided", &input(&question, &options, 0, &why, "retry")).expect("at all byte and count bounds");
    }
    for (question, options, why, expected) in [
        (format!("{question}q"), vec![option.as_str(); 2], why.clone(), b"question: at most 400 bytes".as_slice()),
        (question.clone(), vec![option.as_str(); 1], why.clone(), b"options: two to six options"),
        (question.clone(), vec![option.as_str(); 7], why.clone(), b"options: two to six options"),
        (question.clone(), vec![option.as_str(); 2], format!("{why}w"), b"why: at most 400 bytes"),
    ] {
        assert_eq!(decided(b"decided", &input(&question, &options, 0, &why, "retry")), Err(Problem::Range(expected)));
    }
    assert_eq!(
        decided(b"decided", &input("Q", &[&format!("{option}o"), "B"], 0, "W", "retry")),
        Err(Problem::Range(b"options: each at most 120 bytes"))
    );
    // Two-byte UTF-8 characters count as bytes.
    assert_eq!(
        decided(b"decided", &input(&"é".repeat(201), &["A", "B"], 0, "W", "retry")),
        Err(Problem::Range(b"question: at most 400 bytes"))
    );
    for (fields, reason) in [
        (r#""paths":[""]"#.into(), b"paths: a path is empty".as_slice()),
        (format!(r#""paths":["{}"]"#, "é".repeat(129)), b"paths: each at most 256 bytes"),
        (r#""paths":["/src/core.rs"]"#.into(), b"paths: repository-relative paths, no leading /"),
        (format!(r#""paths":{:?}"#, vec!["a"; 17]), b"paths: at most 16 paths"),
        (r#""under":0"#.into(), b"under: item number 1 to 20"),
        (r#""under":21"#.into(), b"under: item number 1 to 20"),
        (format!(r#""under":{}"#, u64::MAX), b"under: item number 1 to 20"),
    ] {
        assert_eq!(decided(b"decided", &with_fields(&fields)), Err(Problem::Range(reason)));
    }
}

#[test]
fn decided_refuses_a_took_outside_its_options() {
    for took in [2, 6, 256, u64::MAX] {
        assert_eq!(
            decided(b"decided", &input("Q", &["A", "B"], took, "W", "retry")),
            Err(Problem::Range(b"took: index into options, starting at zero"))
        );
    }
}

#[test]
fn its_answers_read_as_the_design_says() {
    use temper_protocol_reaches::{Class, Dial, Kind, Reach, Reason};
    for (took, reach, reason) in [
        (Some(Box::from(b"A".as_slice())), None, ""),
        (None, None, "no person is asked through you"),
        (None, Some((Kind::Money, Class::Wait, Reason::Kind, Dial::HandsOff)), "money always waits for your person"),
        (
            None,
            Some((Kind::Implementation, Class::MustAsk, Reason::Kind, Dial::HandsOff)),
            "implementation asks your person, whatever their dial",
        ),
        (
            None,
            Some((Kind::Implementation, Class::Ask, Reason::Kind, Dial::AsSet)),
            "implementation asks your person unless their dial is hands-off",
        ),
        (
            None,
            Some((
                Kind::Wording,
                Class::MustAsk,
                Reason::Set {
                    number: 2,
                    name: skein_lib::Name::new(b"schemas", skein_lib::Grammar::LowercaseDigitsHyphen),
                },
                Dial::HandsOff,
            )),
            "changes to schemas ask your person, whatever their dial",
        ),
        (
            None,
            Some((Kind::Wording, Class::Ask, Reason::Set { number: 1, name: None }, Dial::AsSet)),
            "changes to path set 1 ask your person unless their dial is hands-off",
        ),
        (
            None,
            Some((Kind::Wording, Class::Decide, Reason::Kind, Dial::HandsOn)),
            "wording asks your person: their dial is hands-on",
        ),
        (None, Some((Kind::Wording, Class::MustAsk, Reason::Always, Dial::HandsOff)), "your words say Asks: always"),
        (
            None,
            Some((Kind::Wording, Class::Decide, Reason::Kind, Dial::AsSet)),
            "your person's decided list is full for today",
        ),
        (
            None,
            Some((Kind::Implementation, Class::Ask, Reason::Kind, Dial::HandsOff)),
            "your person's decided list is full for today",
        ),
    ] {
        let reach = match reach {
            Some((kind, class, reason, dial)) => {
                Some(Reach { kind, class, reason, under: 0, sets: 0, matched: 0, dial, words: None })
            }
            None => None,
        };
        for how in [engine::AskHow::Message, engine::AskHow::Person(17), engine::AskHow::None] {
            let words = if took.is_some() {
                "Decided: carry on with A.".into()
            } else {
                match how {
                    engine::AskHow::Message => {
                        format!("Ask: {reason}. Ask your requester with message, as a question.")
                    }
                    engine::AskHow::Person(person) => {
                        format!("Ask: {reason}. Ask person {person} with delegate, a person task addressed to them.")
                    }
                    engine::AskHow::None => format!(
                        "Not decided: {reason}. Nothing you hold asks anyone: decide within your brief, or leave the choice and your recommendation in your result."
                    ),
                }
            };
            let answer = crate::answer_for_decided(
                &engine::CallAnswer::Decided { took: took.clone(), reach, feedback: None },
                how,
            );
            assert_eq!(answer.text(), words.as_bytes());
            assert!(!answer.error());
        }
    }
}

#[test]
fn answers_names_a_positive_integer() {
    for question in [1, u64::MAX] {
        let call = decided(b"decided", &with_fields(&format!(r#""answers":{question}"#))).unwrap();
        let engine::Tool::Decided(call) = call.tool else { panic!("decision call") };
        assert_eq!(call.answers, Some(question));
    }
    assert_eq!(
        decided(b"decided", &with_fields(r#""answers":0"#)),
        Err(Problem::Range(b"answers: question number at least 1"))
    );
    for not_an_integer in ["true", "1.5", "null", "-1", "\"12\""] {
        decided(b"decided", &with_fields(&format!(r#""answers":{not_an_integer}"#))).unwrap_err();
    }
}

#[test]
fn the_copy_chats_message_offer_adds_only_decided_with_answers() {
    let message = jig_domain_tasks::Tools(2);
    let timeout = skein_lib::Duration::from_secs(1);
    let ordinary = crate::calls::tools_for(timeout, message, message, crate::calls::WorkTools::None, false);
    let copy = crate::calls::copy_chat_tools(timeout, message, message, crate::calls::WorkTools::None, false);
    let extra = super::declaration_named(&copy, b"decided").expect("copy chat's decided");
    assert_eq!(copy.len(), ordinary.len() + 1);
    for tool in &ordinary {
        assert!(copy.contains(tool));
    }
    assert!(requires_answers(extra));
    for (charter, authority) in [(message, jig_domain_tasks::Tools(0)), (jig_domain_tasks::Tools(0), message)] {
        assert!(
            super::declaration_named(
                &crate::calls::copy_chat_tools(timeout, charter, authority, crate::calls::WorkTools::None, false),
                b"decided",
            )
            .is_none()
        );
    }
}

#[test]
fn the_stock_copy_chat_offers_steering_without_the_full_decided() {
    // Read, message, control and propose.
    const CHAT_FAMILIES: u64 = 534;
    let families = jig_domain_core::ToolFamilies::JIG;
    let mut assignment = super::copy_assignment();
    assignment.charter = temper_engine_domain::room::COPY_CHAT_CHARTER;
    assignment.run.policy.tools = jig_domain_tasks::Tools(CHAT_FAMILIES);
    for (authority, propose) in [(CHAT_FAMILIES, true), (CHAT_FAMILIES & !families.propose.0, false)] {
        assignment.run.authority.tools = jig_domain_tasks::Tools(authority);
        let charter = crate::tests::fixture_charter(&assignment);
        let tools = &charter.grants.host_tools;
        for name in [b"message".as_slice(), b"introduce", b"amend", b"release", b"measure", b"cancel", b"read_task"] {
            assert!(super::declaration_named(tools, name).is_some(), "missing {name:?}");
        }
        assert_eq!(super::declaration_named(tools, b"propose").is_some(), propose);
        let mut decision_seen = false;
        for tool in tools {
            if tool.name.as_ref() == b"decided" {
                assert!(!decision_seen, "only one form of decided is offered");
                assert!(requires_answers(tool), "a copy chat cannot decide without a work question");
                decision_seen = true;
            }
        }
        assert!(decision_seen, "a copy chat can use decided to answer a work question");
    }
}

fn requires_answers(tool: &smith_domain_run::HostTool) -> bool {
    let schema = crate::json::parse(&tool.schema).unwrap();
    for member in schema.required(b"required").unwrap().array(b"required").unwrap() {
        if member.text(b"required").unwrap().as_ref() == b"answers" {
            return true;
        }
    }
    false
}

#[test]
fn a_copy_chats_judgement_of_a_question_is_worded_for_its_answer_or_its_refusal() {
    use forge::DecidedFeedback as Feedback;
    // (the option the chat took, the feedback, its words, whether it is an error)
    let rows: [(Option<&[u8]>, Feedback, &str, bool); 7] = [
        (None, Feedback::NotCopy, "answers: only a chat answers its work's questions", true),
        (None, Feedback::NotOpen(4), "answers: question 4 is not open in your inbox", true),
        (None, Feedback::NotWork(4), "answers: question 4 is not from your work", true),
        (None, Feedback::AlreadyJudged(4), "answers: question 4 was judged by your call already", true),
        (
            Some(b"Small"),
            Feedback::Answered { asker: 12, question: 4 },
            "Decided: your answer Small went to task 12's question 4.",
            false,
        ),
        (Some(b"Small"), Feedback::Meanwhile(4), "Decided, but question 4 was answered meanwhile.", false),
        (Some(b"Small"), Feedback::NotSent(4), "Decided, but question 4 could not be answered.", true),
    ];
    for (choice, feedback, words, error) in rows {
        let mut took = None;
        if let Some(choice) = choice {
            took = Some(Box::from(choice));
        }
        let answer = crate::answer_for_decided(
            &engine::CallAnswer::Decided { took, reach: None, feedback: Some(feedback.clone()) },
            engine::AskHow::None,
        );
        assert_eq!(answer.text(), words.as_bytes(), "{feedback:?}");
        assert_eq!(answer.error(), error, "{feedback:?}");
    }
}
