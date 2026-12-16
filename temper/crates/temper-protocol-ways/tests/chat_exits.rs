//! Chat recipes and offer inputs (temper/docs/design/protocol/way-file.md, 4.4, and temper/docs/design/protocol/ways-toml.md, 1.1, and temper/docs/design/protocol/way-file.md, 10).
#![cfg(test)]
#![expect(clippy::disallowed_macros, reason = "the fixtures compose TOML and label the faulty cases")]
use temper_protocol_ways::judgement::{File, Report, way, way_path};
use temper_protocol_ways::{
    AgentCharter, ContractKind, Executor, Exit, ExitKind, Holding, Take, Wake, exit_kind, exits, lands_first, read_way,
    read_ways_toml, stock_ways,
};

const HEAD: &str = "headline = 'Ship'\nstart = 'first'\n";
const HANDED: &str = "[tasks.first]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\n";
const AGENT: &str = "[tasks.first]\nexecutor = { agent = 'implementer' }\n";
const BRANCH: &str = "[tasks.first]\nexecutor = { agent = 'implementer' }\nholds = ['branch']\n";
const PERSON: &str = "[tasks.first]\nexecutor = 'person'\n";
const CHANGE: &str = "[tasks.first]\nexecutor = 'change'\nproducer = 'build'\ninto = 'base'\n\
    [tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
const GATHERING: &str = "[tasks.first]\nexecutor = 'gathering'\ngathers = 'goal'\n\
    [tasks.goal]\nexecutor = { agent = 'implementer' }\n";
const CHAT_HEAD: &str = "offer = ['way']\n[chat]\nexecutor = { agent = 'guide' }\n";

#[test]
fn exits_keep_offer_order_and_the_ways_words() {
    let [land, change, goal, mile] = stock_ways() else { panic!("one landing exit and three delegate exits") };
    let stock = [land, change, goal, mile].map(|file| read_way(file.name, file.text).expect("stock way reads"));
    let stock = exits(&stock);
    let [land, change, goal, mile] = stock.as_ref() else { panic!("the stock has four exits") };
    assert_eq!(
        land,
        &Exit {
            name: b"land".as_slice().into(),
            headline: b"Land".as_slice().into(),
            line: Some(b"The change you made together, checked by CI, lands in main.".as_slice().into()),
            kind: ExitKind::Landing,
            takes: Box::new([Take::Diff]),
        }
    );
    let words_and_documents = [Take::Words, Take::Documents];
    let diff_and_words_and_documents = [Take::Diff, Take::Words, Take::Documents];
    for (exit, name, headline, takes) in [
        (change, b"change".as_slice(), b"Change".as_slice(), words_and_documents.as_slice()),
        (goal, b"goal", b"Goal", &diff_and_words_and_documents),
        (mile, b"milestone", b"Milestone", &diff_and_words_and_documents),
    ] {
        assert_eq!(
            (exit.name.as_ref(), exit.headline.as_ref(), exit.kind, exit.takes.as_ref()),
            (name, headline, ExitKind::Delegate, takes)
        );
    }

    assert_eq!(goal.line.as_deref(), Some(b"Build one goal on its own branch and land it when done.".as_slice()));

    let own = read_way(b"ship", format!("{HEAD}takes = ['diff']\n{HANDED}").as_bytes()).expect("a renamed exit reads");
    assert_eq!(exit_kind(&own), Some(ExitKind::Landing));
    assert!(!lands_first(&own));
    assert!(!land.lands_first(), "a landing exit takes `diff` and lands as itself");
    let direct = read_way(b"build", format!("{HEAD}takes = []\n{AGENT}").as_bytes()).expect("empty takes reads");
    assert_eq!(exit_kind(&direct), None);
    let delegate = read_way(
        b"ask",
        format!("headline = 'Ask the agent'\nstart = 'first'\ntakes = ['words', 'documents']\n{AGENT}").as_bytes(),
    )
    .expect("a delegate exit reads");
    let land =
        read_way(b"land", format!("headline = 'Land it'\nstart = 'first'\ntakes = ['diff']\n{HANDED}").as_bytes())
            .expect("another diff way reads");
    assert_eq!(
        exits(&[own, direct, delegate, land]).as_ref(),
        [
            Exit {
                name: b"ship".as_slice().into(),
                headline: b"Ship".as_slice().into(),
                line: None,
                kind: ExitKind::Landing,
                takes: Box::new([Take::Diff])
            },
            Exit {
                name: b"ask".as_slice().into(),
                headline: b"Ask the agent".as_slice().into(),
                line: None,
                kind: ExitKind::Delegate,
                takes: Box::new([Take::Words, Take::Documents])
            },
            Exit {
                name: b"land".as_slice().into(),
                headline: b"Land it".as_slice().into(),
                line: None,
                kind: ExitKind::Landing,
                takes: Box::new([Take::Diff])
            },
        ]
    );
}

#[test]
fn takes_reads_delegate_inputs_on_each_eligible_start() {
    let cases: &[(&str, &str, &[Take])] = &[
        ("['words']", AGENT, &[Take::Words]),
        ("['branch']", BRANCH, &[Take::Branch]),
        ("['documents']", AGENT, &[Take::Documents]),
        ("['branch', 'words', 'documents']", BRANCH, &[Take::Branch, Take::Words, Take::Documents]),
        ("['words', 'documents']", CHANGE, &[Take::Words, Take::Documents]),
        ("['words', 'documents']", GATHERING, &[Take::Words, Take::Documents]),
    ];
    for &(takes, recipe, expected) in cases {
        let body = format!("{HEAD}takes = {takes}\n{recipe}");
        let way = read_way(b"fast", body.as_bytes()).expect("the inputs fit the start");
        assert_eq!(way.takes.as_ref(), expected, "{body}");
        assert_eq!(exit_kind(&way), Some(ExitKind::Delegate), "{body}");
        assert!(!lands_first(&way), "{body}");
        let offered = exits(core::slice::from_ref(&way));
        let [exit] = offered.as_ref() else { panic!("one exit: {body}") };
        assert!(!exit.lands_first(), "{body}");
    }
    let land_first: &[(&str, &[Take])] = &[
        ("['diff', 'words']", &[Take::Diff, Take::Words]),
        ("['diff', 'documents']", &[Take::Diff, Take::Documents]),
        ("['diff', 'words', 'documents']", &[Take::Diff, Take::Words, Take::Documents]),
    ];
    for recipe in [AGENT, CHANGE, GATHERING] {
        for &(takes, expected) in land_first {
            let body = format!("{HEAD}takes = {takes}\n{recipe}");
            let way = read_way(b"fast", body.as_bytes()).expect("diff with delegate inputs fits the start");
            assert_eq!(way.takes.as_ref(), expected, "{body}");
            assert_eq!(exit_kind(&way), Some(ExitKind::Delegate), "{body}");
            assert!(lands_first(&way), "{body}");
            let offered = exits(core::slice::from_ref(&way));
            let [exit] = offered.as_ref() else { panic!("one exit: {body}") };
            assert!(exit.lands_first(), "{body}");
        }
    }
}

#[test]
fn takes_reports_bad_inputs_combinations_and_placement_at_their_lines() {
    type Case<'a> = (&'a str, &'a str, &'a [(u32, &'a str)]);
    const PERSON_TAKES: &str =
        "`takes`: an accept can't start a person, so no chat offers this way; `first` is a person";
    let cases: &[Case<'_>] = &[
        ("'diff'", HANDED, &[(3, "`takes`: an array of distinct offer input names")]),
        ("[\n 42,\n]", HANDED, &[(4, "`takes`: an array of distinct offer input names")]),
        ("[\n 'diff',\n 'diff',\n]", HANDED, &[(5, "`takes` names `diff` twice")]),
        ("['issue']", AGENT, &[(3, "`takes`: unknown offer input `issue`")]),
        (
            "[\n 'diff',\n 'words',\n]",
            HANDED,
            &[(5, "`takes`: `diff` on a handed change takes nothing beside it, so `words` can't join it")],
        ),
        (
            "['branch', 'diff']",
            HANDED,
            &[
                (3, "`takes`: `diff` on a handed change takes nothing beside it, so `branch` can't join it"),
                (3, "`takes`: `branch` needs a start that holds a branch; `first` is a change"),
            ],
        ),
        (
            "['diff', 'documents']",
            HANDED,
            &[
                (3, "`takes`: `diff` on a handed change takes nothing beside it, so `documents` can't join it"),
                (
                    3,
                    "`takes`: `documents` needs a start that is an agent, a gathering or a change an agent produces; `first` is a handed change",
                ),
            ],
        ),
        (
            "[\n 'diff', 'words',\n 'branch',\n]",
            BRANCH,
            &[(5, "`takes`: `diff` lands before the work starts, so `branch` can't join it")],
        ),
        ("['diff']", AGENT, &[(3, "`takes`: `diff` alone needs a start that is a handed change; `first` is an agent")]),
        ("['branch']", AGENT, &[(3, "`takes`: `branch` needs a start that holds a branch; `first` is an agent")]),
        ("['words']", PERSON, &[(3, PERSON_TAKES)]),
        ("['diff', 'branch', 'documents']", PERSON, &[(3, PERSON_TAKES)]),
        ("[\n 'words',\n 'documents',\n]", PERSON, &[(3, PERSON_TAKES)]),
    ];
    for &(takes, recipe, expected) in cases {
        let body = format!("{HEAD}takes = {takes}\n{recipe}");
        let mut file = File::open(body.as_bytes(), true).expect("the fixture is valid TOML");
        let _way = way(&mut file, b"ship", true);
        let mut report = Report::bounded();
        file.report(&way_path(b"ship"), &mut report);
        let (faults, more) = report.into_parts();
        assert_eq!(more, 0, "{body}");
        assert_eq!(faults.len(), expected.len(), "{body}: {faults:?}");
        for (fault, &(at, why)) in faults.iter().zip(expected) {
            assert_eq!(fault.path.as_ref(), b".temper/ways/ship.toml");
            assert_eq!((fault.line, fault.why.as_ref()), (at, why.as_bytes()), "{body}");
        }
    }
}

#[test]
fn chat_reads_its_written_recipe_or_the_stock_recipe() {
    let project = read_ways_toml(format!("{CHAT_HEAD}holds = ['copy']\nconversation = true\nwakes = ['words', 'news']\nbudget = 1.25\ndeadline = 60\n").as_bytes()).expect("written chat reads").chat;
    let stock = read_ways_toml(b"offer = ['way']\n").expect("omitted chat takes the stock's").chat;
    for (recipe, agent, contract, wakes, budget, deadline) in [
        (project, b"guide".as_slice(), None, Some([Wake::Words, Wake::News].as_slice()), Some(125), Some(60)),
        (stock, b"chat".as_slice(), Some(ContractKind::Report), None, None, None),
    ] {
        assert_eq!(recipe.name.as_ref(), b"chat");
        assert_eq!(
            recipe.executor,
            Executor::Agent { charter: AgentCharter::Named(agent.into()), settings: None, llm: None }
        );
        assert_eq!((recipe.holds, recipe.conversation, recipe.contract), (Some(Holding::Copy), Some(true), contract));
        assert_eq!((recipe.wakes.as_deref(), recipe.budget, recipe.deadline), (wakes, budget, deadline));
        assert_eq!((recipe.tracked, recipe.delegates), (None, None));
    }
}

#[test]
fn chat_refuses_missing_or_misplaced_members_at_their_lines() {
    const HOLDS: &str = "holds = ['copy']\n";
    const CONVERSATION: &str = "conversation = true\n";
    let cases = [
        ("", CONVERSATION, "", 2, "missing key `holds`"),
        (HOLDS, "", "", 2, "missing key `conversation`"),
        ("holds = ['branch']\n", CONVERSATION, "", 4, "`holds`: the chat must have `holds = [\"copy\"]`"),
        ("holds = true\n", CONVERSATION, "", 4, "`holds`: the chat must have `holds = [\"copy\"]`"),
        (HOLDS, "conversation = false\n", "", 5, "`conversation`: the chat must have `conversation = true`"),
        (HOLDS, "conversation = 1\n", "", 5, "`conversation`: the chat must have `conversation = true`"),
        (HOLDS, CONVERSATION, "contract = 'verdict'\n", 6, "`contract`: the chat's contract is `report`"),
        (HOLDS, CONVERSATION, "contract = true\n", 6, "`contract`: the chat's contract is `report`"),
        (HOLDS, CONVERSATION, "delegates = {}\n", 6, "`delegates`: the chat starts nothing; its exits are offers"),
        (HOLDS, CONVERSATION, "tracked = true\n", 6, "`tracked`: the chat is untracked"),
        (HOLDS, CONVERSATION, "priority = 1\n", 6, "`priority`: the chat is untracked"),
        (HOLDS, CONVERSATION, "labels = ['yes']\n", 6, "`labels`: the chat's recipe has no such member"),
        (
            HOLDS,
            CONVERSATION,
            "offers = 'land'\n",
            6,
            "`offers`: a chat's exits are the ways `offer` names that have `takes`",
        ),
        (HOLDS, CONVERSATION, "start = 'chat'\n", 6, "unknown key `start`"),
    ];
    for (holds, conversation, extra, at, why) in cases {
        let body = format!("{CHAT_HEAD}{holds}{conversation}{extra}");
        let faults = read_ways_toml(body.as_bytes()).expect_err("the member is refused");
        assert_eq!(faults.len(), 1, "{body}: {faults:?}");
        assert_eq!(faults[0].path.as_ref(), b".temper/ways.toml");
        assert_eq!((faults[0].line, faults[0].why.as_ref()), (at, why.as_bytes()), "{body}");
    }
    for (body, at, why) in [
        ("offer = ['way']\nchat = false\n", 2, "`chat`: a chat recipe table"),
        ("offer = ['way']\n[chat]\nholds = ['copy']\nconversation = true\n", 2, "missing key `executor`"),
        (
            "offer = ['way']\n[chat]\nexecutor = 'person'\nholds = ['copy']\nconversation = true\n",
            3,
            "`executor`: an agent table for the chat",
        ),
    ] {
        let faults = read_ways_toml(body.as_bytes()).expect_err("the chat or its executor is refused");
        assert_eq!(faults.len(), 1, "{body}: {faults:?}");
        assert_eq!((faults[0].line, faults[0].why.as_ref()), (at, why.as_bytes()), "{body}");
    }
}
