//! Table tests of path comparisons and settings overlays.
mod derivation;
#[path = "tests/invariants.rs"]
mod invariants;
#[path = "tests/landing.rs"]
mod landing;
use super::*;
use alloc::boxed::Box;
use temper_engine_domain_forge_vocabulary::settings::{Held, LandingRule, RuleApproval, RuleGate};
use temper_engine_domain_forge_vocabulary::{GateLast, GatePattern, JudgeFreshness};

const PROJECT: u32 = 9;

#[expect(clippy::disallowed_methods, reason = "the fixture looks up a stock way by name")]
fn stock_way(name: &[u8]) -> temper_protocol_temper_dir::Way {
    use temper_protocol_temper_dir::{read_way, stock_ways};

    let file = stock_ways().iter().find(|file| file.name == name).expect("stock way");
    read_way(file.name, file.text).expect("stock way reads")
}

fn resolve_project_way(way: &temper_protocol_temper_dir::Way, values: &WorkValues) -> Resolved {
    use jig_domain_core_vocabulary::{settings::templates::Template, tasks::PersonAddress};
    use temper_protocol_temper_dir::read_ways_toml;

    const FORGE: u16 = 1;
    const TEXT_BYTES: u32 = 2048; // Room for the recorded recipes of the fixture's change and milestone.
    let ways = read_ways_toml(b"offer = ['change', 'milestone']\ndefault = 'change'\n").expect("project offer");
    let templates = jig_test_profile::fixtures::templates();
    let [chat, goal] = templates.as_ref() else { panic!("the chat and goal fixtures") };
    let milestone = Template { number: 8, ..goal.clone() };
    resolve(
        &Resolving {
            ways: Some(&ways),
            stock: false,
            name: way.name.clone(),
            source: b"home".as_slice().into(),
            revision: 1,
            values,
            charters: &[b"goal".as_slice(), b"implementer", b"reviewer"].map(Box::from),
            composed: &[],
            deployment: &[],
            shapes: &[chat.clone(), goal.clone(), milestone],
            text_bytes: TEXT_BYTES,
            requester: PersonAddress::Person(1),
            forge: FORGE,
        },
        way,
    )
    .expect("project way resolves")
}

fn rule(last: GateLast, ci: bool, up_to_date: bool) -> LandingRule {
    LandingRule {
        sets: Box::new([]),
        pattern: GatePattern { segments: Box::new([b"branch".as_slice().into()]), last },
        enforce: true,
        ci,
        up_to_date,
        pull_request: true,
        gates: Box::default(),
        approvals: Box::default(),
    }
}

fn approval_rule() -> LandingRule {
    let mut rule = rule(GateLast::Open(Box::default()), true, true);
    rule.approvals = Box::new([RuleApproval { role: 0, people: 1, freshness: JudgeFreshness::Clean }]);
    rule
}

fn review_rule() -> LandingRule {
    let mut rule = rule(GateLast::Open(Box::default()), true, true);
    rule.gates = Box::new([RuleGate { number: 1, blocking: true, freshness: JudgeFreshness::Clean }]);
    rule
}

fn held(scope: u32, number: u32, ci: bool) -> Held {
    Held { scope, number, rule: rule(GateLast::Open(Box::default()), ci, false) }
}

fn stop() -> Stop {
    Stop {
        actor: Actor::Person,
        step: Step::Ask,
        words: b"you ask".as_slice().into(),
        opens: Opens::Nothing,
        needed: false,
        over: Box::default(),
        card: Card {
            line: None,
            who: b"person".as_slice().into(),
            name: b"you".as_slice().into(),
            facts: Box::default(),
        },
    }
}

#[test]
fn same_compares_drawn_stops_and_ignores_cards() {
    let own = stop();
    let mut card = own.clone();
    card.card.name = b"another person".as_slice().into();
    let mut actor = own.clone();
    actor.actor = Actor::Agent;
    let mut step = own.clone();
    step.step = Step::Draft;
    let mut words = own.clone();
    words.words = b"draft".as_slice().into();
    let mut opens = own.clone();
    opens.opens = Opens::Charter(1);
    let mut needed = own.clone();
    needed.needed = true;
    let mut over = own.clone();
    over.over = b"tests".as_slice().into();
    for (other, expected) in [
        (own.clone(), true),
        (card, true),
        (actor, false),
        (step, false),
        (words, false),
        (opens, false),
        (needed, false),
        (over, false),
    ] {
        assert_eq!(own.same(&other), expected);
    }
}

fn path(stops: &[Stop]) -> Path {
    Path { gathered: None, repository: None, branch: b"main".as_slice().into(), stops: stops.into() }
}

#[test]
fn paths_compare_stops_in_order_and_number() {
    let ask = stop();
    let mut draft = ask.clone();
    draft.step = Step::Draft;
    let own = path(&[ask.clone(), draft.clone()]);
    let mut renamed = own.clone();
    renamed.repository = Some(b"other/repo".as_slice().into());
    renamed.branch = b"other".as_slice().into();
    for (other, expected) in
        [(renamed, true), (path(&[draft.clone(), ask.clone()]), false), (path(&[ask]), false), (path(&[]), false)]
    {
        assert_eq!(own.same(&other), expected);
    }
}

#[test]
fn sentence_stops_trims_and_cuts_at_a_word_end() {
    let reviewer = "Review the change at the named head: read its pull request, the files it changes and its checks, and judge them against what the change was asked to do.";
    let long = "x".repeat(VALUE.checked_sub(1).expect("value bound")) + "érest";
    let word = "x".repeat(200);
    for (input, bound, expected) in [
        (b"  First. Next. ".as_slice(), VALUE, b"First.".as_slice()),
        (b" First.\nNext", VALUE, b"First."),
        (b"  No stop\n ", VALUE, b"No stop"),
        (b"v1.2 stays", VALUE, b"v1.2 stays"),
        (b"", VALUE, b""),
        (reviewer.as_bytes(), ASKED.checked_sub("“”".len()).expect("quote room"), reviewer.as_bytes()),
        (reviewer.as_bytes(), 64, "Review the change at the named head: read its pull request,…".as_bytes()),
        (word.as_bytes(), ASKED, ("x".repeat(181) + "…").as_bytes()),
        (long.as_bytes(), VALUE, ("x".repeat(125) + "…").as_bytes()),
        (b"long", 2, b""),
    ] {
        assert_eq!(first_sentence(input, bound).as_ref(), expected);
    }
}

#[test]
fn role_who_keeps_when_and_cuts_what_it_does_to_the_room() {
    let when = "When you look at Home after landings or findings";
    let exact = "x".repeat(78);
    let over = "x".repeat(79);
    let multibyte = "x".repeat(74) + "é" + &"x".repeat(44);
    let words = "word ".repeat(17) + "é" + &"x".repeat(33);
    assert_eq!(multibyte.len(), 120);
    assert_eq!(words.len(), 120);
    for (when, does, expected) in [
        (
            "For each chat",
            "talks with you and asks for the changes",
            b"For each chat: talks with you and asks for the changes".as_slice().into(),
        ),
        ("For each change", "", b"For each change".as_slice().into()),
        (when, exact.as_str(), skein_lib::bytes::concat(&[when.as_bytes(), b": ", exact.as_bytes()])),
        (when, over.as_str(), skein_lib::bytes::concat(&[when.as_bytes(), b": ", ("x".repeat(75) + "…").as_bytes()])),
        (
            when,
            multibyte.as_str(),
            skein_lib::bytes::concat(&[when.as_bytes(), b": ", ("x".repeat(74) + "…").as_bytes()]),
        ),
        (
            when,
            words.as_str(),
            skein_lib::bytes::concat(&[when.as_bytes(), b": ", ("word ".repeat(14) + "word…").as_bytes()]),
        ),
    ] {
        let who = role_who(when.as_bytes(), does.as_bytes());
        assert_eq!(who.as_ref(), expected.as_ref());
        assert!(who.len() <= WHO);
        assert!(skein_lib::bytes::is_utf8(&who));
    }
}

#[test]
fn can_names_families_in_order_and_always_forbids_merging() {
    for (inspect, modify, shell, agents, settings, expected) in [
        (false, false, false, false, false, b"read the facts in its task; never merge".as_slice()),
        (
            false,
            false,
            false,
            false,
            true,
            b"read temper's records and the forge; propose settings; never change anything",
        ),
        (true, false, false, false, false, b"read the code and the forge; never merge"),
        (false, true, false, false, false, b"change and push its branch; never merge"),
        (false, false, true, false, false, b"run commands; never merge"),
        (false, false, false, true, false, b"start sub-agents; never merge"),
        (
            true,
            true,
            true,
            true,
            false,
            b"read the code and the forge; change and push its branch; run commands; start sub-agents; never merge",
        ),
    ] {
        assert_eq!(can(inspect, modify, shell, agents, settings).as_ref(), expected);
    }
}

#[test]
fn a_copy_changes_only_the_modifying_family_words() {
    for (inspect, modify, shell, agents, expected) in [
        (
            true,
            true,
            true,
            true,
            b"read the code and the forge; change its copy; run commands; start sub-agents; never merge".as_slice(),
        ),
        (false, true, false, false, b"change its copy; never merge"),
        (true, false, false, false, b"read the code and the forge; never merge"),
    ] {
        assert_eq!(chat_can(inspect, modify, shell, agents, false).as_ref(), expected);
    }
}

#[test]
fn subjects_keep_project_bits_apart_from_other_subjects() {
    const SUBJECT: u64 = subject(0);
    assert_eq!(SUBJECT, 0x4000_0040_0000_0000);
    for (project, expected) in [(0, SUBJECT), (1, 0x4000_0040_0000_0001), (u32::MAX, 0x4000_0040_ffff_ffff)] {
        assert_eq!(subject(project), expected);
    }
}

#[test]
fn derive_keeps_the_branch_and_repository() {
    for (repository, expected) in [
        (None, None),
        (
            Some(Repository {
                host: b"forge".as_slice().into(),
                owner: b"owner".as_slice().into(),
                name: b"name".as_slice().into(),
                ci: false,
                checks: Box::default(),
                workflows: Box::default(),
                gates: Box::default(),
                tiers: Box::default(),
            }),
            Some(Box::from(b"owner/name".as_slice())),
        ),
    ] {
        let inputs = Inputs {
            sets: Box::default(),
            branch: b"topic".as_slice().into(),
            repository,
            rules: Box::default(),
            start: Start::Chat,
            producer: 1,
            reviewer: 2,
            by: temper_engine_domain_forge_change::Way::Queue,
            roles: Box::default(),
            agents: Box::default(),
            models: Box::default(),
        };
        let path = derive(&inputs);
        assert_eq!(path.branch.as_ref(), b"topic");
        assert_eq!(path.repository, expected);
        assert_eq!(path.stops.last().expect("landing bar").actor, Actor::Bar);
    }
}
