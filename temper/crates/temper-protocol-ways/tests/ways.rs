//! Way file values and stock defaults (temper/docs/design/protocol/way-file.md, 2–8).
#![cfg(test)]
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "ordinary tests build TOML examples and compare their values"
)]
use jig_domain_tasks::Reasons;
use temper_protocol_reaches::{Class, Kind, Subject};
use temper_protocol_ways::{
    AgentCharter, Approval, ContractKind, Edge, Executor, Fault, Freshness, Into, Landing, Questions, Recipe, Wake,
    read_way, read_ways_toml, stock_defaults, stock_ways,
};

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
        holds_branch: None,
        conversation: None,
        delegates: None,
        wakes: None,
        budget: None,
        deadline: None,
        priority: None,
        tracked: None,
        lens: None,
        advisory: None,
        freshness: None,
        gathers: None,
        into: None,
        producer: None,
        gates: None,
        landing: Landing { ci: None, up_to_date: None, approvals: None },
        questions: None,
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
questions = 'none'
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
        (lead.contract, lead.holds_branch, lead.conversation),
        (Some(ContractKind::Report), Some(true), Some(false))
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
    change.producer = Some(b"build".as_slice().into());
    change.questions = Some(Questions::None);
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
    build.holds_branch = Some(false);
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
    assert_eq!(limit.line.as_deref().unwrap().len(), 480);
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

#[test]
fn priority_is_read_only_for_tracked_recipes() {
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
            "headline = 'Fast'\nstart = 'review'\n[tasks.review]\nexecutor = 'person'\ntracked = false\npriority = 9\n".to_owned(),
            Fault {
                path: b".temper/ways/fast.toml".as_slice().into(),
                line: 6,
                why: b"`priority`: only tracked work has a priority; `review` isn't tracked".as_slice().into(),
            },
        ),
        (
            b"hotfix".as_slice(),
            "headline = 'Hotfix'\nstart = 'ship'\n[tasks.ship]\nexecutor = 'change'\nproducer = 'build'\npriority = 2\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n".to_owned(),
            Fault {
                path: b".temper/ways/hotfix.toml".as_slice().into(),
                line: 6,
                why: b"`priority`: this temper-engine orders a change by its goal's priority".as_slice().into(),
            },
        ),
    ] {
        assert_eq!(read_way(name, text.as_bytes()).unwrap_err().as_ref(), [expected]);
    }
    let way = read_way(
        b"fast",
        b"headline = 'Fast'\nstart = 'review'\n[tasks.review]\nexecutor = 'person'\npriority = 0\ntracked = true\n[tasks.build]\nexecutor = { agent = 'implementer' }\npriority = 9\nholds = ['branch']\n[tasks.collect]\nexecutor = 'gathering'\npriority = 4294967295\ngathers = 'build'\n",
    )
    .unwrap();
    for (name, priority, tracked) in
        [(b"review".as_slice(), 0, Some(true)), (b"build", 9, None), (b"collect", u32::MAX, None)]
    {
        let row = task(&way.tasks, name);
        assert_eq!((row.priority, row.tracked), (Some(priority), tracked));
    }
}

#[test]
fn stock_compositions_hold_their_own_landing_and_attention() {
    let [hand, mile] = stock_ways() else { panic!("the stock offers precisely two ways") };
    assert_eq!((hand.name, mile.name), (b"hand-it-over".as_slice(), b"milestone".as_slice()));
    let hand = read_way(hand.name, hand.text).unwrap();
    let mile = read_way(mile.name, mile.text).unwrap();
    assert_eq!(hand.start.as_ref(), b"change");
    assert_eq!(mile.start.as_ref(), b"milestone");
    let checked = Landing { ci: Some(true), up_to_date: Some(true), approvals: None };
    let mut build = bare(b"build", agent(b"implementer"));
    build.contract = Some(ContractKind::Change);
    let mut review = bare(b"review", agent(b"reviewer"));
    review.contract = Some(ContractKind::Verdict);
    let mut change = bare(b"change", Executor::Change);
    change.into = Some(Into::Base);
    change.producer = Some(b"build".as_slice().into());
    change.gates = Some(Box::new([b"review".as_slice().into()]));
    change.landing = checked.clone();
    assert_eq!(hand.tasks.as_ref(), [change.clone(), build.clone(), review.clone()]);
    let mut gathering = bare(b"milestone", Executor::Gathering);
    gathering.gathers = Some(b"goal".as_slice().into());
    let mut goal = bare(b"goal", agent(b"goal"));
    goal.contract = Some(ContractKind::Report);
    goal.holds_branch = Some(true);
    goal.into = Some(Into::Base);
    goal.landing = checked;
    goal.gates = Some(Box::new([]));
    goal.delegates = Some(Box::new([Edge { recipe: b"change".as_slice().into(), at_most: None }]));
    change.into = Some(Into::Parent);
    change.gates = None;
    change.landing = Landing { ci: Some(false), up_to_date: Some(false), approvals: None };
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
    assert_eq!(defaults.questions, Some(Questions::Up));
    assert!(defaults.sets.is_empty() && defaults.rules.is_empty());
    assert_eq!(hand.reaches, defaults.reaches);
    assert_eq!(mile.reaches, defaults.reaches);
    let reaches = defaults.reaches.unwrap();
    assert!(reaches.sets.is_empty());
    assert_eq!(reaches.items.len(), 8);
    for (item, (kind, class)) in reaches.items.iter().zip([
        (Kind::Wording, Class::Decide),
        (Kind::Retry, Class::Decide),
        (Kind::Implementation, Class::Ask),
        (Kind::Tests, Class::Decide),
        (Kind::Dependency, Class::Ask),
        (Kind::Departure, Class::Ask),
        (Kind::Findings, Class::Ask),
        (Kind::Findings, Class::Decide),
    ]) {
        assert_eq!((item.subject, item.class), (Subject::Kind(kind), class));
    }
    assert!(reaches.items[..7].iter().all(|item| item.words.is_empty()));
    assert_eq!(reaches.items[7].words.as_ref(), b"a repair goal for a routine red after landing");
}
