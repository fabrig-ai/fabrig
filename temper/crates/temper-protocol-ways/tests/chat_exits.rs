//! Chat recipes and offer inputs (temper/docs/design/protocol/way-file.md, 4.4, 6.1 and 10).
#![cfg(test)]
#![expect(clippy::disallowed_macros, reason = "the fixtures compose TOML and label the faulty cases")]
use temper_protocol_ways::{
    AgentCharter, ContractKind, Executor, Exit, ExitKind, Holding, STOCK_LAND, Take, Wake, exit_kind, exits, read_way,
    read_ways_toml, stock_ways,
};

const HEAD: &str = "headline = 'Ship'\nstart = 'first'\n";
const HANDED: &str = "[tasks.first]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\n";
const AGENT: &str = "[tasks.first]\nexecutor = { agent = 'implementer' }\n";
const CHAT_HEAD: &str = "offer = ['way']\n[chat]\nexecutor = { agent = 'guide' }\n";

#[test]
fn exits_keep_offer_order_and_the_ways_words() {
    let [hand, mile, pair] = stock_ways() else { panic!("the stock list of direct starts is unchanged") };
    let stock = [&STOCK_LAND, hand, mile, pair].map(|file| read_way(file.name, file.text).expect("stock way reads"));
    assert_eq!(stock.each_ref().map(exit_kind), [Some(ExitKind::Landing), None, None, None]);
    assert_eq!(
        exits(&stock).as_ref(),
        [Exit {
            name: b"land".as_slice().into(),
            headline: b"Land what you and the agent made".as_slice().into(),
            line: Some(b"The change you made together, checked by CI, lands in main.".as_slice().into()),
            kind: ExitKind::Landing,
            takes: Box::new([Take::Diff]),
        }]
    );

    let own = read_way(b"ship", format!("{HEAD}takes = ['diff']\n{HANDED}").as_bytes()).expect("a renamed exit reads");
    assert_eq!(exit_kind(&own), Some(ExitKind::Landing));
    let direct = read_way(b"build", format!("{HEAD}takes = []\n{AGENT}").as_bytes()).expect("empty takes reads");
    assert_eq!(exit_kind(&direct), None);
    // Exercise the projection's order on future input values without admitting them in the TOML reader.
    let mut delegate = direct.clone();
    delegate.name = b"ask".as_slice().into();
    delegate.headline = b"Ask the agent".as_slice().into();
    delegate.takes = Box::new([Take::Words, Take::Documents]);
    assert_eq!(
        exits(&[own, direct, delegate]).as_ref(),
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
        ]
    );
}

#[test]
fn takes_reports_bad_inputs_combinations_and_placement_at_their_lines() {
    const BRANCH: &str = "[tasks.first]\nexecutor = { agent = 'implementer' }\nholds = ['branch']\n";
    const PERSON: &str = "[tasks.first]\nexecutor = 'person'\n";
    const WORDS: &str = "`takes`: this temper-engine takes no `words` from an offer";
    const BRANCH_LATER: &str = "`takes`: this temper-engine takes no `branch` from an offer";
    const DOCUMENTS: &str = "`takes`: this temper-engine takes no `documents` from an offer";
    type Case<'a> = (&'a str, &'a str, &'a [(u32, &'a str)]);
    let cases: &[Case<'_>] = &[
        ("'diff'", HANDED, &[(3, "`takes`: an array of distinct offer input names")]),
        ("[\n 42,\n]", HANDED, &[(4, "`takes`: an array of distinct offer input names")]),
        ("[\n 'diff',\n 'diff',\n]", HANDED, &[(5, "`takes` names `diff` twice")]),
        ("['issue']", AGENT, &[(3, "`takes`: unknown offer input `issue`")]),
        ("['words']", AGENT, &[(3, WORDS)]),
        ("['branch']", BRANCH, &[(3, BRANCH_LATER)]),
        ("['documents']", AGENT, &[(3, DOCUMENTS)]),
        (
            "[\n 'diff',\n 'words',\n]",
            HANDED,
            &[(5, "`takes`: `diff` takes nothing beside it, so `words` can't join it"), (5, WORDS)],
        ),
        (
            "['branch', 'diff']",
            HANDED,
            &[
                (3, "`takes`: `diff` takes nothing beside it, so `branch` can't join it"),
                (3, "`takes`: `branch` needs a start that holds a branch; `first` is a change"),
                (3, BRANCH_LATER),
            ],
        ),
        (
            "['diff', 'documents']",
            HANDED,
            &[
                (3, "`takes`: `diff` takes nothing beside it, so `documents` can't join it"),
                (3, "`takes`: `documents` needs a start that is an agent or a gathering; `first` is a change"),
                (3, DOCUMENTS),
            ],
        ),
        ("['diff']", AGENT, &[(3, "`takes`: `diff` needs a start that is a handed change; `first` is an agent")]),
        (
            "['branch']",
            AGENT,
            &[(3, "`takes`: `branch` needs a start that holds a branch; `first` is an agent"), (3, BRANCH_LATER)],
        ),
        (
            "['documents']",
            PERSON,
            &[
                (3, "`takes`: `documents` needs a start that is an agent or a gathering; `first` is a person"),
                (3, DOCUMENTS),
            ],
        ),
        ("['branch', 'words', 'documents']", BRANCH, &[(3, BRANCH_LATER), (3, WORDS), (3, DOCUMENTS)]),
    ];
    for &(takes, recipe, expected) in cases {
        let body = format!("{HEAD}takes = {takes}\n{recipe}");
        let faults = read_way(b"ship", body.as_bytes()).expect_err("the input is refused");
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
        assert_eq!((recipe.tracked, recipe.offers, recipe.delegates), (None, None, None));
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
            "`offers`: the chat's exits are the ways `offer` names that have `takes`",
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
