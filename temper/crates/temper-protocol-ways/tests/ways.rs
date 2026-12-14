//! Way file values, stock defaults and role grants (temper/docs/design/protocol/way-file.md, 2–5, and temper/docs/design/protocol/ways-toml.md, 1, and temper/docs/design/protocol/way-reader.md, 1, and temper/docs/design/protocol/way-file.md, 8 and 10).
#![cfg(test)]
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "test fixtures build and compare way and grant values with ordinary Rust"
)]
use jig_domain_contract::ops::Reasons;
use temper_protocol_reaches::{Class, Kind, Subject};
use temper_protocol_ways::{
    AgentCharter, Approval, CatchUp, Combine, ContractKind, Edge, Executor, Fault, Freshness, Grant, GrantValue,
    GrantValue::{Approvals, Ci, Deadline, Llm, Priority, Producer, UpToDate},
    GrantedValue, Holding, Into, Landing, Producer as ChangeProducer, Recipe, Share, Wake, read_grant, read_way,
    read_ways_toml, stock_defaults, stock_ways, stock_ways_toml, write_grant,
};

#[path = "gallery/mod.rs"]
mod gallery;

#[test]
fn hears_lines_round_trip_each_forge_topic() {
    use temper_protocol_ways::{HeardKind, read_hears, write_hears};

    let lines = b"Hears: landings acme/vsr main src/ include/\n\
                  Hears: ci acme/vsr 0100000000000000000000000000000000000000000000000000000000000000\n\
                  Hears: pull acme/vsr 0019\n\
                  Hears: participation acme/vsr 20\n";
    let read = read_hears(lines);
    assert!(read.fault.is_none());
    assert_eq!(write_hears(&read.topics).as_ref(), lines);
    let mut head = [0; 32];
    head[0] = 1;
    let expected = [
        HeardKind::Landings { branch: b"main".as_slice().into() },
        HeardKind::Ci { head },
        HeardKind::Pull { number: 19 },
        HeardKind::Participation { number: 20 },
    ];
    assert_eq!(read.topics.len(), expected.len());
    let wanted_paths = [Box::from(b"src/".as_slice()), Box::from(b"include/".as_slice())];
    for (index, (line, expected)) in read.topics.into_vec().into_iter().zip(expected).enumerate() {
        assert_eq!(line.repository(), b"acme/vsr");
        let (topic, paths) = line.into_topic();
        assert_eq!(topic, expected);
        assert_eq!(paths.as_ref(), if index == 0 { wanted_paths.as_slice() } else { &[] });
    }
}

#[test]
fn malformed_and_excess_hears_lines_name_no_topic() {
    use temper_protocol_ways::read_hears;

    for bad in [
        "Hears: falls acme/vsr main",
        "Hears: landings acme/vsr",
        "Hears: landings acme/vsr own//main",
        "Hears: ci acme/vsr 0b",
        "Hears: pull acme/vsr 19 extra",
        "Hears: pull acme/vsr 18446744073709551616",
        "Hears: participation acme 20",
        "Hears:  participation acme/vsr 20",
        "Hears:participation acme/vsr 20",
    ] {
        let words = format!("Owner words\n {bad}\n{bad}\nHears: pull acme/vsr 7");
        let read = read_hears(words.as_bytes());
        assert_eq!(read.fault.expect(bad).line, 3, "{bad}");
        assert_eq!(read.topics.len(), 1, "{bad}: only the valid line is a topic");
    }
    let lines = "Hears: landings acme/vsr main\n".repeat(5);
    let read = read_hears(lines.as_bytes());
    assert_eq!(read.fault.expect("fifth line").line, 5);
    assert_eq!(read.topics.len(), 4);
}

const BASE: &str = "headline = 'Fast'\nstart = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\n";

fn task<'a>(tasks: &'a [Recipe], name: &[u8]) -> &'a Recipe {
    tasks.iter().find(|recipe| recipe.name.as_ref() == name).expect("a recipe of this fixture")
}

fn agent(name: &[u8]) -> Executor {
    Executor::Agent { charter: AgentCharter::Named(name.into()), settings: None, llm: None }
}

fn bare(name: &[u8], executor: Executor) -> Recipe {
    Recipe {
        name: name.into(),
        executor,
        contract: None,
        labels: None,
        holds: None,
        conversation: None,
        delegates: None,
        wakes: None,
        budget: None,
        deadline: None,
        priority: None,
        tracked: None,
        doing: None,
        lens: None,
        advisory: None,
        freshness: None,
        max_verdicts: None,
        gathers: None,
        into: None,
        producer: None,
        gates: None,
        landing: Landing { ci: None, up_to_date: None, approvals: None },
        share: None,
        catch_up: None,
    }
}

const MILESTONE_FIRST: &str =
    "headline = 'One big landing'\nstart = 'milestone'\n[tasks.milestone]\nexecutor = 'gathering'\ngathers = 'goal'\n";
const PARENT_GOAL: &str = "[tasks.goal]\nexecutor = { agent = 'goal' }\nholds = ['branch']\ninto = 'parent'\n";
const PARENT_CHANGE: &str = "[tasks.goal]\nexecutor = 'change'\ninto = 'parent'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";

#[test]
fn gathering_branch_preserves_landing_members_and_omissions() {
    let mut written = bare(b"milestone", Executor::Gathering);
    written.holds = Some(Holding::Branch);
    written.gathers = Some(b"goal".as_slice().into());
    let mut explicit = written.clone();
    explicit.into = Some(Into::Base);
    explicit.gates = Some(Box::new([]));
    explicit.catch_up = Some(CatchUp::AfterEachLanding);
    explicit.landing = Landing {
        ci: Some(true),
        up_to_date: Some(true),
        approvals: Some(Box::new([Approval { role: 0, people: 1, freshness: Freshness::Clean }])),
    };
    explicit.share = Some(Share { alone: false, with: None, at_most: None, combine: Some(Combine::Merge) });
    let members = "lands = 'whole'\ninto = 'base'\ngates = []\ncatch_up = 'after-each-landing'\nlanding = { ci = true, up_to_date = true, approvals = [{ role = 'owner', people = 1, freshness = 'clean' }] }\nshare = { combine = 'merge' }\n";
    let when_needed = Recipe { catch_up: Some(CatchUp::WhenNeeded), ..written.clone() };
    for (members, child, expected) in [
        (members, PARENT_GOAL, explicit),
        ("", PARENT_GOAL, written),
        ("catch_up = 'when-needed'\n", PARENT_CHANGE, when_needed),
    ] {
        let source = format!("{MILESTONE_FIRST}holds = ['branch']\n{members}{child}");
        let way = read_way(b"milestone", source.as_bytes()).expect("a gathering landing into base with a goal into it");
        assert_eq!(task(&way.tasks, b"milestone"), &expected);
    }
}

#[test]
fn agent_branch_preserves_either_catch_up_policy_or_omission() {
    for (member, expected) in [
        ("catch_up = 'after-each-landing'\n", Some(CatchUp::AfterEachLanding)),
        ("catch_up = 'when-needed'\n", Some(CatchUp::WhenNeeded)),
        ("", None),
    ] {
        let source = format!("{BASE}{member}holds = ['branch']\n");
        let way = read_way(b"fast", source.as_bytes()).expect("a branch holder's catch-up policy");
        assert_eq!(task(&way.tasks, b"build").catch_up, expected);
    }
}

const ALL_MEMBERS: &[u8] = br"headline = 'All members'
line = 'An example of each executor.'
start = 'lead'
[tasks.lead]
executor = { agent = { instructions = ['implementer', 'reviewer'], parts = [{ file = 'reviewer', on = ['first', 'question_answered'] }] }, settings = 'reviewer' }
contract = 'report'
holds = ['branch']
conversation = false
delegates = { change = { at_most = 0 }, approve = {} }
wakes = ['words', 'results', 'questions', 'news', 'timers']
budget = 1.05
deadline = 60
priority = 4294967295
tracked = true
lands = 'whole'
into = 'base'
gates = []
landing = { up_to_date = false }
[tasks.change]
executor = 'change'
into = 'parent'
producer = 'build'
landing = { ci = true, approvals = [{ role = 'owner', people = 1 }, { role = 3, people = 16, freshness = 'exact' }] }
[tasks.build]
executor = { agent = 'implementer' }
contract = 'change'
holds = []
wakes = []
budget = 130
[tasks.approve]
executor = 'person'
contract = 'verdict'
labels = ['yes', 'no']
tracked = false
[tasks.collect]
executor = 'gathering'
gathers = 'lead'
";

#[test]
fn recipes_preserve_written_members_and_omissions() {
    let way = read_way(b"fast", ALL_MEMBERS).expect("every W4 member reads");
    assert_eq!(way.name.as_ref(), b"fast");
    assert_eq!(way.headline.as_ref(), b"All members");
    assert_eq!(way.line.as_deref(), Some(b"An example of each executor.".as_slice()));
    assert_eq!(way.start.as_ref(), b"lead");
    assert_eq!(way.reaches, None);
    let lead = task(&way.tasks, b"lead");
    let Executor::Agent { charter: AgentCharter::Composed { instructions, parts }, settings, .. } = &lead.executor
    else {
        panic!("the composed executor must not become a named executor");
    };
    assert_eq!(instructions.as_ref(), [Box::from(b"implementer".as_slice()), Box::from(b"reviewer".as_slice())]);
    assert_eq!(parts[0].file.as_ref(), b"reviewer");
    assert_eq!(parts[0].on.as_ref(), [Reasons::FIRST, Reasons::QUESTION_ANSWERED]);
    assert_eq!(settings.as_deref(), Some(b"reviewer".as_slice()));
    assert_eq!(
        (lead.contract, lead.holds, lead.conversation),
        (Some(ContractKind::Report), Some(Holding::Branch), Some(false))
    );
    assert_eq!(
        lead.delegates.as_deref().unwrap(),
        [
            Edge { recipe: b"change".as_slice().into(), at_most: Some(0) },
            Edge { recipe: b"approve".as_slice().into(), at_most: None }
        ]
    );
    assert_eq!(lead.wakes.as_deref().unwrap(), [Wake::Words, Wake::Results, Wake::Questions, Wake::News, Wake::Timers]);
    assert_eq!(
        (lead.budget, lead.deadline, lead.priority, lead.tracked),
        (Some(105), Some(60), Some(u32::MAX), Some(true))
    );
    assert_eq!((lead.into, lead.gates.as_deref()), (Some(Into::Base), Some([].as_slice())));
    assert_eq!(lead.landing, Landing { ci: None, up_to_date: Some(false), approvals: None });
    let mut change = bare(b"change", Executor::Change);
    change.into = Some(Into::Parent);
    change.producer = Some(ChangeProducer::Recipe(b"build".as_slice().into()));
    change.landing = Landing {
        ci: Some(true),
        up_to_date: None,
        approvals: Some(Box::new([
            Approval { role: 0, people: 1, freshness: Freshness::Clean },
            Approval { role: 3, people: 16, freshness: Freshness::Exact },
        ])),
    };
    assert_eq!(*task(&way.tasks, b"change"), change);
    let mut build = bare(b"build", agent(b"implementer"));
    build.contract = Some(ContractKind::Change);
    build.holds = Some(Holding::None);
    build.wakes = Some(Box::new([]));
    build.budget = Some(13_000);
    assert_eq!(*task(&way.tasks, b"build"), build);
    let mut approve = bare(b"approve", Executor::Person);
    approve.contract = Some(ContractKind::Verdict);
    approve.labels = Some(Box::new([b"yes".as_slice().into(), b"no".as_slice().into()]));
    approve.tracked = Some(false);
    assert_eq!(*task(&way.tasks, b"approve"), approve);
    let mut collect = bare(b"collect", Executor::Gathering);
    collect.gathers = Some(b"lead".as_slice().into());
    assert_eq!(*task(&way.tasks, b"collect"), collect);
    let way = read_way(b"fast", BASE.as_bytes()).expect("an agent can omit every optional member");
    assert_eq!(way.tasks.as_ref(), [bare(b"build", agent(b"implementer"))]);
    assert_eq!(way.line, None);
    let text = format!(
        "line = '{}'\n{}budget = 184467440737095516.15\ndeadline = 31536000\npriority = 0\ntracked = true\n",
        "z".repeat(480),
        BASE.replace("'Fast'", &format!("'{}'", "é".repeat(60)))
    );
    let limit = read_way(b"fast", text.as_bytes()).expect("inclusive figure and text bounds");
    let recipe = task(&limit.tasks, b"build");
    assert_eq!((recipe.budget, recipe.deadline, recipe.priority), (Some(u64::MAX), Some(31_536_000), Some(0)));
    assert_eq!(limit.headline.len(), 120);
    assert_eq!(limit.line.as_deref(), Some(format!("{}…", "z".repeat(157)).as_bytes()));
}

#[test]
fn a_way_line_reads_whole_or_cuts_at_a_character_boundary() {
    for (written, expected) in [
        ("x".repeat(160), "x".repeat(160)),
        ("x".repeat(161), format!("{}…", "x".repeat(157))),
        ("x".repeat(300), format!("{}…", "x".repeat(157))),
        ("é".repeat(81), format!("{}…", "é".repeat(78))),
    ] {
        let source = format!("line = '{written}'\n{BASE}");
        let way = read_way(b"fast", source.as_bytes()).expect("a line reads without tree judgement");
        assert_eq!(way.line.as_deref(), Some(expected.as_bytes()), "{} written bytes", written.len());
    }
}

#[test]
fn a_way_line_must_not_be_empty_or_hold_a_control_character() {
    for value in ["''".to_owned(), format!(r#""{}\u0085""#, "x".repeat(160))] {
        let source = format!("line = {value}\n{BASE}");
        let faults = read_way(b"fast", source.as_bytes()).expect_err("an invalid line does not read");
        let [fault] = faults.as_ref() else { panic!("expected one fault: {faults:?}") };
        assert_eq!(fault.path.as_ref(), b".temper/ways/fast.toml");
        assert_eq!(fault.line, 1);
        assert_eq!(fault.why.as_ref(), b"`line`: 1 to 160 bytes of text with no control character");
    }
}

#[test]
fn doing_reads_whole_or_stays_omitted_on_running_recipes() {
    const CHANGE: &str = "headline = 'Translate'\nstart = 'translate'\n[tasks.translate]\nexecutor = 'change'\nproducer = 'write'\ngates = ['review']\n";
    const PRODUCER: &str = "[tasks.write]\nexecutor = { agent = 'translator' }\ncontract = 'change'\n";
    const REVIEW: &str = "[tasks.review]\nexecutor = { agent = 'reviewer' }\ncontract = 'verdict'\n";
    const PERSON: &str = "headline = 'Ask'\nstart = 'ask'\n[tasks.ask]\nexecutor = 'person'\n";
    const OFFER: &str = "offer = ['translate']\n";
    for (member, expected) in [
        ("", None),
        ("doing = 'abcdefghijklmn'\n", Some("abcdefghijklmn")),
        // Seven two-byte characters, including non-ASCII uppercase.
        ("doing = 'Ééééééé'\n", Some("Ééééééé")),
    ] {
        let agent = read_way(b"fast", format!("{BASE}{member}").as_bytes()).expect("an agent recipe reads");
        let person = read_way(b"ask", format!("{PERSON}{member}").as_bytes()).expect("a person's recipe reads");
        let change = read_way(b"translate", format!("{CHANGE}{PRODUCER}{member}{REVIEW}{member}").as_bytes())
            .expect("a change's producer and gate recipes read");
        let defaults = read_ways_toml(format!("{OFFER}{REVIEW}{member}").as_bytes()).expect("a default gate reads");
        for (recipes, name) in [
            (agent.tasks.as_ref(), b"build".as_slice()),
            (person.tasks.as_ref(), b"ask"),
            (change.tasks.as_ref(), b"write"),
            (change.tasks.as_ref(), b"review"),
            (defaults.tasks.as_ref(), b"review"),
        ] {
            assert_eq!(task(recipes, name).doing.as_deref(), expected.map(str::as_bytes), "{name:?}");
        }
    }
}

#[test]
fn way_and_default_gates_preserve_written_members_and_omissions() {
    const WAY: &str = "headline = 'Fast'\nstart = 'land'\n[tasks.land]\nexecutor = 'change'\nproducer = 'build'\ngates = ['safety']\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
    const DEFAULTS: &str = "offer = ['fast']\n[defaults.gates]\nbase = ['safety']\n[[defaults.sets]]\nname = 'docs'\npatterns = ['docs/**']\n[[defaults.rules]]\nsets = ['docs']\nci = true\n";
    const SAFETY: &str = "[tasks.safety]\nexecutor = { agent = 'reviewer' }\ncontract = 'verdict'\n";
    const LENS_CHARACTERS: usize = 60; // 120 bytes of two-byte UTF-8 characters.
    let longest = "é".repeat(LENS_CHARACTERS);
    let gate_at_limit = format!("lens = '{longest}'\nadvisory = false\nfreshness = 'clean'\n");
    for (members, rule, expected_lens, expected_advisory, expected_freshness, expected_unless_only) in [
        (
            "lens = 'data safety'\nadvisory = true\nfreshness = 'exact'\n",
            "unless_only = true\n",
            Some("data safety"),
            Some(true),
            Some(Freshness::Exact),
            Some(true),
        ),
        ("", "", None, None, None, None),
        (
            gate_at_limit.as_str(),
            "unless_only = false\n",
            Some(longest.as_str()),
            Some(false),
            Some(Freshness::Clean),
            Some(false),
        ),
    ] {
        let way = read_way(b"fast", format!("{WAY}{SAFETY}{members}").as_bytes()).unwrap();
        let defaults = read_ways_toml(format!("{DEFAULTS}{rule}{SAFETY}{members}").as_bytes()).unwrap();
        for gate in [task(&way.tasks, b"safety"), task(&defaults.tasks, b"safety")] {
            assert_eq!(gate.lens.as_deref(), expected_lens.map(str::as_bytes));
            assert_eq!(gate.advisory, expected_advisory);
            assert_eq!(gate.freshness, expected_freshness);
        }
        assert_eq!(defaults.defaults.rules[0].unless_only, expected_unless_only);
    }
}

const NESTED_REVIEW: &str = "headline = 'Release'
start = 'goal'
[tasks.goal]
executor = { agent = 'guide' }
holds = ['branch']
delegates = { fix = {} }
[tasks.fix]
executor = 'change'
into = 'parent'
producer = 'build'
gates = ['review']
[tasks.build]
executor = { agent = 'implementer' }
contract = 'change'
[tasks.review]
executor = { agent = 'reviewer' }
contract = 'verdict'
";
const HANDED_REVIEW: &str = "headline = 'Land'
start = 'land'
takes = ['diff']
[tasks.land]
executor = 'change'
into = 'base'
producer = 'handed'
gates = ['review']
[tasks.review]
executor = { agent = 'reviewer' }
contract = 'verdict'
max_verdicts = 1
";

#[test]
fn named_review_limit_reads_positive_whole_u32_or_absence() {
    for (member, expected) in [("", None), ("max_verdicts = 1", Some(1)), ("max_verdicts = 4294967295", Some(u32::MAX))]
    {
        let file = format!("{NESTED_REVIEW}{member}\n");
        let way = read_way(b"release", file.as_bytes()).unwrap();
        assert_eq!(task(&way.tasks, b"review").max_verdicts, expected);
    }
}

#[test]
fn named_review_limit_rejects_non_whole_and_out_of_range_values() {
    for value in ["0", "-1", "4294967296", "'1'", "1.5", "true"] {
        let file = format!("{NESTED_REVIEW}max_verdicts = {value}\n");
        let faults = read_way(b"release", file.as_bytes()).unwrap_err();
        let [fault] = faults.as_ref() else { panic!("{value}: {faults:?}") };
        assert_eq!(fault.why.as_ref(), b"`max_verdicts`: a whole number from 1 to 4,294,967,295", "{value}");
    }
}

#[test]
fn named_review_limit_requires_only_blocking_change_review_uses() {
    let nested = format!("{NESTED_REVIEW}max_verdicts = 1\n");
    for (case, file) in [
        ("unnamed", nested.replace("gates = ['review']", "gates = []")),
        ("advisory", format!("{nested}advisory = true\n")),
        ("wrong contract", nested.replace("contract = 'verdict'", "contract = 'report'")),
        ("also a whole-branch review", nested.replace("holds = ['branch']", "holds = ['branch']\ngates = ['review']")),
        (
            "whole-branch review only",
            nested
                .replace("gates = ['review']", "gates = []")
                .replace("holds = ['branch']", "holds = ['branch']\ngates = ['review']"),
        ),
        ("also the start", nested.replace("start = 'goal'", "start = 'review'")),
        ("handed", HANDED_REVIEW.to_owned()),
    ] {
        let faults = read_way(b"release", file.as_bytes()).expect_err(case);
        assert!(faults.iter().any(|fault| fault.why.starts_with(b"`max_verdicts`:")), "{case}: {faults:?}");
    }
    let defaults = b"offer = ['release']\n[defaults.gates]\nbase = ['review']\n[tasks.review]\nexecutor = { agent = 'reviewer' }\ncontract = 'verdict'\nmax_verdicts = 1\n";
    let faults = read_ways_toml(defaults).unwrap_err();
    assert!(faults.iter().any(|fault| fault.why.starts_with(b"`max_verdicts`:")), "{faults:?}");
}

#[test]
fn priority_is_read_for_changes_and_tracked_recipes() {
    for (name, text, expected) in [
        (
            b"fast".as_slice(),
            [BASE, "priority = 0\n"].concat(),
            Fault {
                path: b".temper/ways/fast.toml".as_slice().into(),
                line: 5,
                why: b"`priority`: only tracked work has a priority; `build` isn't tracked".as_slice().into(),
            },
        ),
        (
            b"fast".as_slice(),
            "headline = 'Fast'\nstart = 'review'\n[tasks.review]\nexecutor = 'person'\ntracked = false\npriority = 9\n"
                .to_owned(),
            Fault {
                path: b".temper/ways/fast.toml".as_slice().into(),
                line: 6,
                why: b"`priority`: only tracked work has a priority; `review` isn't tracked".as_slice().into(),
            },
        ),
    ] {
        assert_eq!(read_way(name, text.as_bytes()).unwrap_err().as_ref(), [expected]);
    }
    let way = read_way(
        b"fast",
        b"headline = 'Fast'\nstart = 'review'\n[tasks.review]\nexecutor = 'person'\npriority = 0\ntracked = true\n[tasks.build]\nexecutor = { agent = 'implementer' }\npriority = 9\nholds = ['branch']\n[tasks.collect]\nexecutor = 'gathering'\npriority = 4294967295\ngathers = 'build'\n[tasks.change]\nexecutor = 'change'\nproducer = 'write'\npriority = 4294967295\n[tasks.write]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n",
    )
    .unwrap();
    for (name, priority, tracked) in [
        (b"review".as_slice(), 0, Some(true)),
        (b"build", 9, None),
        (b"collect", u32::MAX, None),
        (b"change", u32::MAX, None),
    ] {
        let row = task(&way.tasks, name);
        assert_eq!((row.priority, row.tracked), (Some(priority), tracked));
    }
}

#[test]
fn share_and_change_priority_read_as_written_or_omitted() {
    let built = |name| {
        let entry = temper_protocol_ways::gallery().iter().find(|entry| entry.name == name).unwrap();
        read_way(name, entry.files[0].text).unwrap()
    };
    let source = str::from_utf8(ALL_MEMBERS).unwrap();
    let batch = source.replace(
        "into = 'base'\n",
        "into = 'base'\nshare = { with = ['night-batch'], at_most = 4, combine = 'squash' }\n",
    );
    let night = read_way(b"night-batch", batch.as_bytes()).expect("the project's night-batch reads");
    assert_eq!(
        task(&night.tasks, b"lead").share,
        Some(Share {
            alone: false,
            with: Some(Box::new([b"night-batch".as_slice().into()])),
            at_most: Some(4),
            combine: Some(Combine::Squash),
        }),
    );
    let child = task(&night.tasks, b"change");
    assert_eq!((child.priority, &child.share), (None, &None));
    let hotfix = built(b"hotfix");
    let change = task(&hotfix.tasks, b"change");
    assert_eq!((change.priority, &change.share), (Some(0), &None));

    let alone = source.replace("into = 'parent'\n", "into = 'parent'\nshare = { alone = true }\n");
    let way = read_way(b"fast", alone.as_bytes()).unwrap();
    assert_eq!(
        task(&way.tasks, b"change").share,
        Some(Share { alone: true, with: None, at_most: None, combine: None }),
    );
    assert_eq!(task(&way.tasks, b"lead").share, None);
}

#[test]
fn stock_compositions_hold_their_own_landing_and_attention() {
    const OFFER: [&[u8]; 4] = [b"land", b"change", b"goal", b"milestone"];
    let [land, change, goal, mile] = stock_ways() else { panic!("the stock offers precisely four ways") };
    assert_eq!([land.name, change.name, goal.name, mile.name], OFFER);
    assert!(stock_ways_toml().offer.iter().map(AsRef::as_ref).eq(OFFER));
    let landing_exit = read_way(land.name, land.text).expect("stock landing exit reads");
    let change_way = read_way(change.name, change.text).unwrap();
    let goal_way = read_way(goal.name, goal.text).unwrap();
    let mile = read_way(mile.name, mile.text).unwrap();
    let mut land = bare(b"land", Executor::Change);
    land.into = Some(Into::Base);
    land.producer = Some(ChangeProducer::Handed);
    land.gates = Some(Box::new([]));
    land.landing = Landing { ci: Some(true), up_to_date: Some(true), approvals: None };
    assert_eq!(landing_exit.start.as_ref(), b"land");
    assert_eq!(landing_exit.tasks.as_ref(), core::slice::from_ref(&land));
    let reaches = landing_exit.reaches.expect("Land names its own attention classes");
    assert!(reaches.sets.is_empty());
    assert_eq!(reaches.items.len(), 7);
    assert!(reaches.items.iter().all(|item| item.class == Class::MustAsk && item.words.is_empty()));
    assert_eq!(change_way.start.as_ref(), b"change");
    assert_eq!(change_way.headline.as_ref(), b"Change");
    assert_eq!(goal_way.start.as_ref(), b"goal");
    assert_eq!(mile.start.as_ref(), b"milestone");
    let checked = Landing { ci: Some(true), up_to_date: Some(true), approvals: None };
    let mut build = bare(b"build", agent(b"implementer"));
    build.contract = Some(ContractKind::Change);
    build.doing = Some(b"implementing".as_slice().into());
    let mut review = bare(b"review", agent(b"reviewer"));
    review.contract = Some(ContractKind::Verdict);
    review.doing = Some(b"in review".as_slice().into());
    let mut change = bare(b"change", Executor::Change);
    change.into = Some(Into::Base);
    change.producer = Some(ChangeProducer::Recipe(b"build".as_slice().into()));
    change.gates = Some(Box::new([b"review".as_slice().into()]));
    change.landing = checked.clone();
    let capped_review = Recipe { max_verdicts: Some(1), ..review.clone() };
    assert_eq!(change_way.tasks.as_ref(), [change.clone(), build.clone(), capped_review]);
    let mut gathering = bare(b"milestone", Executor::Gathering);
    gathering.gathers = Some(b"goal".as_slice().into());
    let mut goal = bare(b"goal", agent(b"goal"));
    goal.contract = Some(ContractKind::Report);
    goal.holds = Some(Holding::Branch);
    goal.into = Some(Into::Base);
    goal.landing = checked;
    goal.gates = Some(Box::new([]));
    goal.delegates = Some(Box::new([Edge { recipe: b"change".as_slice().into(), at_most: None }]));
    change.into = Some(Into::Parent);
    change.gates = None;
    change.landing = Landing { ci: Some(false), up_to_date: Some(false), approvals: None };
    assert_eq!(goal_way.tasks.as_ref(), [goal.clone(), change.clone(), build.clone()]);
    assert_eq!(mile.tasks.as_ref(), [gathering, goal, change, build]);
    let (defaults, gates) = stock_defaults();
    assert_eq!(gates.as_ref(), [review]);
    assert_eq!(
        defaults.landing_base,
        Landing { ci: Some(true), up_to_date: Some(true), approvals: Some(Box::new([])) }
    );
    assert_eq!(
        defaults.landing_held,
        Landing { ci: Some(false), up_to_date: Some(false), approvals: Some(Box::new([])) }
    );
    assert_eq!(defaults.gates_base.unwrap().as_ref(), [Box::from(b"review".as_slice())]);
    assert_eq!(defaults.gates_held.as_deref(), Some([].as_slice()));
    assert!(defaults.sets.is_empty() && defaults.rules.is_empty());
    assert_eq!(change_way.reaches, defaults.reaches);
    assert_eq!(goal_way.reaches, defaults.reaches);
    assert_eq!(mile.reaches, defaults.reaches);
    let reaches = defaults.reaches.unwrap();
    assert!(reaches.sets.is_empty());
    assert_eq!(reaches.items.len(), 10);
    for (item, (kind, class)) in reaches.items.iter().zip([
        (Kind::Wording, Class::Decide),
        (Kind::Retry, Class::Decide),
        (Kind::Implementation, Class::Ask),
        (Kind::Tests, Class::Decide),
        (Kind::Dependency, Class::Ask),
        (Kind::Departure, Class::Ask),
        (Kind::Findings, Class::Ask),
        (Kind::Findings, Class::Decide),
        (Kind::Implementation, Class::MustAsk),
        (Kind::Departure, Class::MustAsk),
    ]) {
        assert_eq!((item.subject, item.class), (Subject::Kind(kind), class));
    }
    assert!(reaches.items[..7].iter().all(|item| item.words.is_empty()));
    assert_eq!(reaches.items[7].words.as_ref(), b"routine repairs after landing");
    assert_eq!(reaches.items[8].words.as_ref(), b"a product choice: what a person sees, reads or can do");
    assert_eq!(reaches.items[9].words.as_ref(), b"a departure that changes what a person sees, reads or can do");
}

const EXAMPLE_WORDS: &[u8] =
    b"Keep CI green.\n\nWays: hand-it-over, milestone\nMay set: llm\nMay tighten: ci, approvals\n";
const EXAMPLE_LINES: &[u8] = b"Ways: hand-it-over, milestone\nMay set: llm\nMay tighten: ci, approvals\n";
const SIXTEEN_WAYS: &str = "a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p";
const EIGHT_VALUES: &str = "ci, up_to_date, approvals, llm, producer, questions, priority, deadline";
const NAME_BYTES: usize = 32; // protocol/temper-dir.md, 4
const LONG_NAME: &str = "abcdefghijklmnopqrstuvwxyz0123-4";

fn grant(ways: &[&str], set: &[GrantValue], tighten: &[GrantValue]) -> Grant {
    let values = set
        .iter()
        .map(|&value| GrantedValue { value, tighten: false })
        .chain(tighten.iter().map(|&value| GrantedValue { value, tighten: true }))
        .collect();
    Grant { ways: ways.iter().map(|way| way.as_bytes().into()).collect(), values }
}

fn example_grant() -> Grant {
    grant(&["hand-it-over", "milestone"], &[Llm], &[Ci, Approvals])
}

#[test]
fn malformed_grants_report_their_line_and_reason() {
    let too_many_ways = format!("Ways: {SIXTEEN_WAYS}, q\n");
    let too_many_values = format!("Ways: a\nMay set: {EIGHT_VALUES}, ci\n");
    let name_too_long = format!("{LONG_NAME}a");
    let long_way = format!("Ways: {name_too_long}\n");
    let long_way_why =
        format!("`{name_too_long}` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter");
    for (words, line, why) in [
        (
            "Do reviews.\nWays: Review\n",
            2,
            "`Review` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter",
        ),
        (&long_way, 1, &long_way_why),
        ("Ways: , a", 1, "`` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter"),
        ("Prose\nWays: a, a\n", 2, "`Ways:` names `a` twice"),
        (&too_many_ways, 1, "`Ways:`: 1 to 16 ways"),
        ("Ways:", 1, "`Ways:`: 1 to 16 ways"),
        ("Ways: a\nMay set: model\n", 2, "`May set:` names unknown value `model`"),
        (
            "Ways: a\n\nKeep CI green.\n\nOnly tighter.\nMay tighten: llm\n",
            6,
            "`May tighten:` names `llm`, which only `May set:` gives",
        ),
        ("Ways: a\nMay tighten: questions\n", 2, "`May tighten:` names `questions`, which only `May set:` gives"),
        ("Ways: a\nMay set: questions, questions\n", 2, "`May set:` names `questions` twice"),
        ("Ways: a\nMay set: ci, ci\n", 2, "`May set:` names `ci` twice"),
        ("Ways: a\nMay set: ci\nMay tighten: ci\n", 3, "`May tighten:` names `ci`, which `May set:` already names"),
        ("May tighten: ci\n\nMay set: ci\nWays: a\n", 3, "`May set:` names `ci`, which `May tighten:` already names"),
        ("Ways: a\n\nWays: b\n", 3, "`Ways:` is written twice"),
        ("Ways: a\nMay set: ci\nMay set: llm\n", 3, "`May set:` is written twice"),
        ("Ways: a\nMay tighten: ci\nMay tighten: approvals\n", 3, "`May tighten:` is written twice"),
        ("Do reviews.\nMay set: ci\n", 2, "`May set:` needs a `Ways:` line"),
        ("May tighten: ci\n", 1, "`May tighten:` needs a `Ways:` line"),
        (&too_many_values, 2, "`May set:`: 1 to 8 values"),
        ("Ways: a\nMay set: \n", 2, "`May set:`: 1 to 8 values"),
        ("Ways: a\nMay tighten: \n", 2, "`May tighten:`: 1 to 8 values"),
    ] {
        let expected: Box<[Fault]> = Box::new([Fault { path: Box::default(), line, why: why.as_bytes().into() }]);
        assert_eq!(read_grant(words.as_bytes()), Err(expected), "{words:?}");
    }
}

#[test]
fn grant_lines_in_prose_read_in_their_contract_order() {
    let largest = format!("Ways: {SIXTEEN_WAYS}\nMay set: {EIGHT_VALUES}\n");
    let longest = format!("Ways: {LONG_NAME}");
    for (words, expected) in [
        (EXAMPLE_WORDS, example_grant()),
        (b"Ways:  a ,b", grant(&["a", "b"], &[], &[])),
        (
            b"Own reviews.\nMay tighten: approvals, up_to_date\n\nWays: a\nMay set: producer, ci\nKeep the queue clear.",
            grant(&["a"], &[Producer, Ci], &[Approvals, UpToDate]),
        ),
        (
            largest.as_bytes(),
            grant(
                &["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p"],
                &[Ci, UpToDate, Approvals, Llm, Producer, Priority, Deadline],
                &[],
            ),
        ),
        (longest.as_bytes(), grant(&[LONG_NAME], &[], &[])),
    ] {
        assert_eq!(read_grant(words), Ok(Some(expected)), "{words:?}");
    }
}

#[test]
fn obsolete_question_grants_warn_without_giving_a_value() {
    use temper_protocol_ways::{ReadGrant, read_grant_with_warnings};

    let questions = Fault {
        path: Box::default(),
        line: 3,
        why: b"`questions`: questions always go up; read and ignored".as_slice().into(),
    };
    for (words, warnings) in [
        (b"Own the work\nWays: change\nMay set: llm, questions\n".as_slice(), Box::<[Fault]>::from([questions])),
        (b"Own the work\nWays: change\nMay set: llm\n", Box::default()),
    ] {
        let expected = ReadGrant { grant: Some(grant(&["change"], &[Llm], &[])), warnings };
        assert_eq!(read_grant_with_warnings(words), Ok(expected));
    }
}

#[test]
fn unmarked_lines_do_not_grant_any_ways() {
    for words in [
        "",
        "Ways of working\nKeep CI green.",
        "  Ways: a\n  May set: ci\n",
        "Keep `Ways: a` in the example.\nways: a\n",
    ] {
        assert_eq!(read_grant(words.as_bytes()), Ok(None), "{words:?}");
    }
}

#[test]
fn writer_emits_only_the_grants_canonical_lines() {
    for (grant, lines) in [
        (example_grant(), EXAMPLE_LINES),
        (grant(&["a"], &[Llm], &[]), b"Ways: a\nMay set: llm\n"),
        (grant(&["a"], &[], &[Ci]), b"Ways: a\nMay tighten: ci\n"),
        (grant(&["a"], &[], &[]), b"Ways: a\n"),
    ] {
        assert_eq!(write_grant(&grant).as_ref(), lines);
    }
}

#[test]
fn gives_distinguishes_free_tighten_only_and_absent_values() {
    let grant = example_grant();
    for (value, expected) in [(Llm, Some(false)), (Ci, Some(true)), (Priority, None)] {
        assert_eq!(grant.gives(value), expected, "{value:?}");
    }
}

#[expect(clippy::disallowed_types, reason = "fixtures build grant values and arbitrary prose in Vecs")]
mod fuzzy {
    use super::*;
    use skein_lib::Rng;

    const SEEDS: u64 = 256;
    const MAX_WAYS: usize = 16; // protocol/way-reader.md, 1.2
    const PROSE_BYTES: u64 = 1_024;
    const SUFFIX_BYTES: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789-";

    #[test]
    fn grants_appended_to_arbitrary_words_round_trip_twice() {
        for seed in 0..SEEDS {
            let mut rng = Rng::new(seed);
            let grant = random_grant(&mut rng);
            let mut words = prose(&mut rng);
            words.extend_from_slice(&write_grant(&grant));
            let expected = Ok(Some(grant));
            assert_eq!(read_grant(&words), expected, "seed {seed}");
            assert_eq!(read_grant(&words), expected, "seed {seed} replay");
        }
    }

    fn random_grant(rng: &mut Rng) -> Grant {
        let count = index(rng, 1, MAX_WAYS);
        let mut ways = Vec::with_capacity(count);
        for _ in 0..count {
            let way = random_way(rng);
            if !ways.contains(&way) {
                ways.push(way);
            }
        }
        let mut values = [Ci, UpToDate, Approvals, Llm, Producer, Priority, Deadline];
        let last = values.len().saturating_sub(1);
        for at in 0..last {
            let next = index(rng, at, last);
            values.swap(at, next);
        }
        let mut set = Vec::new();
        let mut tighten = Vec::new();
        for value in values {
            let modes = match value {
                Ci | UpToDate | Approvals => 3,
                Llm | Producer | Priority | Deadline => 2,
            };
            match rng.below(modes) {
                0 => (),
                1 => set.push(GrantedValue { value, tighten: false }),
                _ => tighten.push(GrantedValue { value, tighten: true }),
            }
        }
        set.extend(tighten);
        Grant { ways: ways.into_boxed_slice(), values: set.into_boxed_slice() }
    }

    fn random_way(rng: &mut Rng) -> Box<[u8]> {
        let len = index(rng, 1, NAME_BYTES);
        let mut way = Vec::with_capacity(len);
        let initial = u8::try_from(rng.between(u64::from(b'a'), u64::from(b'z'))).expect("a lowercase ASCII byte");
        way.push(initial);
        for _ in 1..len {
            let last = SUFFIX_BYTES.len().saturating_sub(1);
            let next = index(rng, 0, last);
            way.push(*SUFFIX_BYTES.get(next).expect("an index within the name alphabet"));
        }
        way.into_boxed_slice()
    }

    fn index(rng: &mut Rng, first: usize, last: usize) -> usize {
        let first = u64::try_from(first).expect("first index fits u64");
        let last = u64::try_from(last).expect("last index fits u64");
        usize::try_from(rng.between(first, last)).expect("an index between two usizes")
    }

    fn prose(rng: &mut Rng) -> Vec<u8> {
        // Start each prose line with a non-marker byte, leaving the rest arbitrary.
        let mut words = vec![b'>'];
        for _ in 0..rng.between(0, PROSE_BYTES) {
            let byte = u8::try_from(rng.below(256)).expect("a byte from its full range");
            words.push(byte);
            if byte == b'\n' {
                words.push(b'>');
            }
        }
        words.extend_from_slice(b"\n\n");
        words
    }
}

const ROUTE_DEFAULTS: &str = "offer = ['land']\n[defaults]\ngates = { base = [] }\n";

fn landing_route(member: &str) -> Box<str> {
    let land = stock_ways().iter().find(|way| way.name == b"land").expect("stock landing way");
    let text = str::from_utf8(land.text).unwrap();
    text.replace("[tasks.land]\n", &format!("[tasks.land]\n{member}")).into_boxed_str()
}

#[test]
fn legacy_up_leaves_both_way_file_values_unchanged() {
    const LEGACY: &str = "questions = 'up'\n";
    assert_eq!(
        read_ways_toml(format!("{ROUTE_DEFAULTS}{LEGACY}").as_bytes()).expect("legacy defaults read"),
        read_ways_toml(ROUTE_DEFAULTS.as_bytes()).expect("defaults read without questions")
    );
    assert_eq!(
        read_way(b"land", landing_route(LEGACY).as_bytes()).expect("legacy way reads"),
        read_way(b"land", landing_route("").as_bytes()).expect("way reads without questions")
    );
}

#[test]
fn other_routes_are_refused_in_both_way_files() {
    const WHY: &[u8] = b"`questions`: questions always go up";
    for value in ["'none'", "'down'", "true"] {
        let member = format!("questions = {value}\n");
        assert_eq!(
            read_ways_toml(format!("{ROUTE_DEFAULTS}{member}").as_bytes()).unwrap_err().as_ref(),
            [Fault { path: b".temper/ways.toml".as_slice().into(), line: 4, why: WHY.into() }],
            "{value}"
        );
        assert_eq!(
            read_way(b"land", landing_route(&member).as_bytes()).unwrap_err().as_ref(),
            [Fault { path: b".temper/ways/land.toml".as_slice().into(), line: 9, why: WHY.into() }],
            "{value}"
        );
    }
}
