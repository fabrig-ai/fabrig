//! The words a refused forge subscription carries, and the bound each names.
use super::*;

const NOT_ADOPTED: &[u8] = b"repository is not adopted; select an adopted owner/name";
const ELSEWHERE: skein_forge::api::Repository = skein_forge::api::Repository { forge: 2, repository: 1 };

fn landings(repository: skein_forge::api::Repository, branch: &[u8]) -> Topic {
    Topic::Landings { repository, branch: branch.into() }
}

fn subscriber(task: u64, number: u64, topic: Topic, paths: &[&[u8]]) -> Subscriber {
    let mut kept = skein_lib::List::with_capacity(u32::try_from(paths.len()).expect("few paths"));
    for path in paths {
        kept.push(Box::from(*path)).expect("room for the paths");
    }
    Subscriber { named: false, task, number, topic, own_change: None, goal_tasks: None, paths: kept.into_boxed() }
}

/// An adopted repository and one subscription of task 7 to the landings of `main`.
fn held(limits: &Limits) -> Domain {
    let mut d = domain_with_limits(limits);
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restore { record: Stored::Subscription(subscriber(7, 1, landings(REPO, b"main"), &[])) });
    d
}

type Row = (&'static str, Subscriber, fn(&mut Limits), Option<(&'static [u8], Option<u32>)>);

#[test]
fn a_refused_subscription_names_its_failed_check_and_the_bound_it_met() {
    let long = [b'x'; 129];
    let unadopted = |forge, repository| landings(skein_forge::api::Repository { forge, repository }, b"main");
    let rows: [Row; 14] = [
        ("an unadopted forge", subscriber(7, 2, landings(ELSEWHERE, b"main"), &[]), |_| {}, Some((NOT_ADOPTED, None))),
        ("an unadopted repository", subscriber(7, 2, unadopted(1, 1), &[]), |_| {}, Some((NOT_ADOPTED, None))),
        ("no repository at all", subscriber(7, 2, unadopted(0, 0), &[]), |_| {}, Some((NOT_ADOPTED, None))),
        (
            "the forge's rooms are full",
            subscriber(7, 2, landings(REPO, b"next"), &[]),
            |limits| limits.subscriptions = 1,
            Some((b"forge subscription room exhausted: subscriptions", Some(1))),
        ),
        (
            "a path past the paths of a subscription",
            subscriber(7, 2, landings(REPO, b"next"), &[b"file"]),
            |limits| limits.paths_per_subscription = 0,
            Some((b"paths exceeds paths_per_subscription", Some(0))),
        ),
        (
            "a path past the name bound",
            subscriber(7, 2, landings(REPO, b"next"), &[&long]),
            |_| {},
            Some((b"path exceeds name_bytes", Some(128))),
        ),
        (
            "a branch past the name bound",
            subscriber(7, 2, landings(REPO, &long), &[]),
            |_| {},
            Some((b"branch exceeds name_bytes", Some(128))),
        ),
        (
            "an empty branch segment",
            subscriber(7, 2, landings(REPO, b"bad//branch"), &[]),
            |_| {},
            Some((b"malformed branch: use nonempty slash-separated branch segments", None)),
        ),
        (
            "the topic held already under another number",
            subscriber(7, 2, landings(REPO, b"main"), &[]),
            |_| {},
            Some((b"duplicate topic; keep the existing subscription or unsubscribe it first", None)),
        ),
        ("the topic held already under the same number", subscriber(7, 1, landings(REPO, b"main"), &[]), |_| {}, None),
        ("another task's subscription to the topic", subscriber(8, 2, landings(REPO, b"main"), &[]), |_| {}, None),
        ("a new topic with room", subscriber(7, 2, landings(REPO, b"next"), &[b"file"]), |_| {}, None),
        (
            "a pull on an unadopted forge",
            subscriber(7, 2, Topic::Pull { repository: ELSEWHERE, number: 1 }, &[]),
            |_| {},
            Some((NOT_ADOPTED, None)),
        ),
        (
            "a ci head of an unadopted forge",
            subscriber(7, 2, Topic::Ci { repository: ELSEWHERE, head: [4; 32] }, &[]),
            |_| {},
            Some((NOT_ADOPTED, None)),
        ),
    ];
    for (case, subscription, bound, expected) in rows {
        let mut limits = env().limits;
        bound(&mut limits);
        let d = held(&limits);
        assert_eq!(d.subscription_problem(&limits, &subscription), expected, "{case}");
    }
}
