//! A refused forge subscription tells the agent its topic, why, and the bound or the subscription it met; its
//! repository is chosen by name, by numbers or by the project.
#![expect(clippy::disallowed_methods, reason = "the feedback is read back as UTF-8 text")]
use super::{Problem, answer, decided, engine};
use skein_forge::api::Repository;
use temper_engine_domain_forge::Topic;

const REPOSITORY: Repository = Repository { forge: 1, repository: 2 };

fn refused(topic: Topic, cause: &'static [u8], limit: Option<u32>, existing: Option<u64>) -> engine::CallAnswer {
    engine::CallAnswer::ForgeSubscriptionRefused { task: 3, topic: Box::new(topic), cause, limit, existing }
}

fn landings(repository: Repository) -> Topic {
    Topic::Landings { repository, branch: b"main".as_slice().into() }
}

#[test]
fn a_refused_forge_subscription_names_its_topic_its_cause_and_what_it_met() {
    const MAIN: &[u8] =
        b"Refused: task 3 forge subscription landings branch main repository {forge: 1, repository: 2}: ";
    const AT: &[u8] = b" repository {forge: 1, repository: 2}: ";
    let rows: [(engine::CallAnswer, &[&[u8]]); 6] = [
        (
            refused(landings(REPOSITORY), b"repository is not adopted; select an adopted owner/name", None, None),
            &[MAIN, b"repository is not adopted; select an adopted owner/name"],
        ),
        (
            refused(
                landings(REPOSITORY),
                b"duplicate topic; keep the existing subscription or unsubscribe it first",
                None,
                Some(4),
            ),
            &[
                MAIN,
                b"duplicate topic; keep the existing subscription or unsubscribe it first (existing subscription 4)",
            ],
        ),
        (
            refused(landings(REPOSITORY), b"paths exceeds paths_per_subscription", Some(0), None),
            &[MAIN, b"paths exceeds paths_per_subscription (limit 0)"],
        ),
        (
            refused(
                Topic::Pull { repository: REPOSITORY, number: 7 },
                b"resource room exhausted: resources_per_task",
                Some(1),
                None,
            ),
            &[
                b"Refused: task 3 forge subscription pull 7",
                AT,
                b"resource room exhausted: resources_per_task (limit 1)",
            ],
        ),
        (
            refused(Topic::Participation { repository: REPOSITORY, number: 8 }, b"unreadable", None, None),
            &[b"Refused: task 3 forge subscription participation 8", AT, b"unreadable"],
        ),
        (
            refused(Topic::Documents { goal: 9 }, b"cause", None, None),
            &[b"Refused: task 3 forge subscription documents of goal 9: cause"],
        ),
    ];
    for (value, parts) in rows {
        let rendered = answer(&value);
        assert!(rendered.error());
        assert_eq!(rendered.text(), skein_lib::bytes::concat(parts).as_ref());
    }
    let ci = answer(&refused(Topic::Ci { repository: REPOSITORY, head: [4; 32] }, b"cause", None, None));
    let words = core::str::from_utf8(ci.text()).expect("UTF-8 feedback");
    assert!(words.starts_with("Refused: task 3 forge subscription ci head "), "{words}");
    assert!(words.ends_with(" repository {forge: 1, repository: 2}: cause"), "{words}");
}

#[test]
fn a_subscription_selects_its_repository_by_name_by_numbers_or_by_the_project() {
    for (selector, expected) in
        [(r#","repository":"org/repo""#, Some(b"org/repo".as_slice())), (r#","repository":"""#, None), ("", None)]
    {
        let json = format!(r#"{{"topic":{{"kind":"landings","branch":"main"{selector}}}}}"#);
        let call = decided(b"subscribe_forge", json.as_bytes()).expect("a selected repository");
        let engine::Tool::SubscribeNamedForge { repository, topic, .. } = call.tool else {
            panic!("a named selection: {selector}")
        };
        assert_eq!(repository.as_deref(), expected, "{selector}");
        assert_eq!(topic, landings(Repository { forge: 0, repository: 0 }), "the root fills in {selector}");
    }
    let json = br#"{"topic":{"kind":"landings","branch":"main","repository":{"forge":1,"repository":2}}}"#;
    let call = decided(b"subscribe_forge", json).expect("numbered repository");
    let engine::Tool::SubscribeForge { topic, .. } = call.tool else { panic!("numbered selection") };
    assert_eq!(topic, landings(REPOSITORY));
}

#[test]
fn a_subscription_names_the_repository_part_that_is_missing_or_mistyped() {
    for (repository, expected) in [
        (r#"{"forge":1}"#, Problem::Missing(b"repository")),
        (r#"{"owner":"org","name":"repo"}"#, Problem::Missing(b"forge")),
        ("[]", Problem::Type(b"repository")),
        ("1", Problem::Type(b"repository")),
    ] {
        let json = format!(r#"{{"topic":{{"kind":"landings","repository":{repository},"branch":"main"}}}}"#);
        assert_eq!(decided(b"subscribe_forge", json.as_bytes()).unwrap_err(), expected, "{repository}");
    }
}

#[test]
fn a_subscription_with_no_repository_to_pick_lists_what_the_project_has() {
    let two = [b"org/repo".as_slice(), b"org/extra"];
    for (named, repositories, expected) in [
        (None, [].as_slice(), "this project has no repository to read"),
        (None, two.as_slice(), "name the repository: org/repo, org/extra"),
        (
            Some(b"org/missing".as_slice()),
            two.as_slice(),
            "no repository org/missing here; this project has: org/repo, org/extra",
        ),
    ] {
        let mut kept = skein_lib::List::with_capacity(2);
        for name in repositories {
            kept.push(Box::from(*name)).expect("two repositories");
        }
        let named = match named {
            Some(name) => Some(Box::from(name)),
            None => None,
        };
        let value =
            engine::CallAnswer::SubscriptionRepositoryRefused { task: 3, named, repositories: kept.into_boxed() };
        let rendered = answer(&value);
        assert!(rendered.error());
        assert_eq!(core::str::from_utf8(rendered.text()).expect("UTF-8 feedback"), expected);
    }
}
