use super::*;
use core::fmt::Write as _;
use temper_protocol_temper_dir::{STOCK_LAND, exit_kind, exits, judge_files_with_omissions};

fn only_fault(tree: &Tree, wanted: (&str, u32, &str)) {
    let (reading, _) = tree.read(FILE_BYTES);
    let verdict = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, None);
    let (path, line, why) = wanted;
    assert_eq!(
        verdict.faults.as_ref(),
        [Fault { path: path.as_bytes().into(), line, why: why.as_bytes().into() }],
        "{path}:{line}: {why}"
    );
    assert_eq!(verdict.more, 0);
}

fn overlong_way() -> String {
    const OVERLONG: usize = 161; // temper/docs/design/protocol/way-file.md, 2: one byte past the bound.
    BASE.replace("[tasks.build]", &format!("line = '{}'\n[tasks.build]", "x".repeat(OVERLONG)))
}

#[test]
fn a_way_line_is_held_unless_the_file_is_unchanged() {
    let source = overlong_way();
    let edited = format!("{source}\n# just a comment");
    let (reading, _) = project(source.as_bytes()).read(FILE_BYTES);
    let (same, _) = project(source.as_bytes()).read(FILE_BYTES);
    let (other, _) = project(edited.as_bytes()).read(FILE_BYTES);
    let deployment = deployment();
    for laid_on in [None, Some(&other)] {
        let verdict = reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, laid_on);
        let [fault] = verdict.faults.as_ref() else { panic!("expected one fault: {verdict:?}") };
        assert_eq!(shown(fault), ".temper/ways/fast.toml:3: `line` is 161 bytes; at most 160");
        assert_eq!(verdict.more, 0);
    }
    for laid_on in [&same, &reading] {
        let verdict = reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(laid_on));
        assert!(verdict.faults.is_empty(), "{verdict:?}");
    }
    let files = reading.method_files();
    let files: Vec<_> = files.iter().map(|file| (file.path.as_ref(), file.bytes.as_ref())).collect();
    assert!(judge_files(&files, &deployment, &LANDING_BOUNDS, &[]).faults.is_empty());
}

const ASK_PATH: &str = ".temper/ways/ask.toml";
const PERSON_TAKES: [&str; 2] = ["['words']", "[\n 'words',\n 'documents',\n]"];

fn person_start(takes: &str, comment: &str) -> Reading {
    let source = format!(
        "format = 1\nheadline = 'Ask'\nstart = 'ask'\ntakes = {takes}\n[tasks.ask]\nexecutor = 'person'\n{comment}"
    );
    let project =
        tree(&[At::Listing(WAYS), At::File(OFFERS, b"offer = ['ask']\n"), At::File(ASK_PATH, source.as_bytes())]);
    project.read(FILE_BYTES).0
}

#[test]
fn a_written_person_start_cannot_take_an_offer() {
    let deployment = deployment();
    for takes in PERSON_TAKES {
        let reading = person_start(takes, "");
        let other = person_start(takes, "# Just a comment\n");
        for laid_on in [None, Some(&other)] {
            let verdict = reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, laid_on);
            let [fault] = verdict.faults.as_ref() else { panic!("expected one fault: {verdict:?}") };
            assert_eq!(
                shown(fault),
                ".temper/ways/ask.toml:4: `takes`: an accept can't start a person, so no chat offers this way; `ask` is a person"
            );
            assert_eq!(verdict.more, 0);
        }
    }
}

#[test]
fn an_unchanged_person_start_judges_without_a_fault() {
    let deployment = deployment();
    for takes in PERSON_TAKES {
        let reading = person_start(takes, "");
        let same = person_start(takes, "");
        let files = reading.method_files();
        let files: Vec<_> = files.iter().map(|file| (file.path.as_ref(), file.bytes.as_ref())).collect();
        for verdict in [
            reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&same)),
            judge_files(&files, &deployment, &LANDING_BOUNDS, &[]),
        ] {
            assert_eq!(
                verdict,
                Verdict { method: true, ci: false, faults: Box::new([]), more: 0, warnings: Box::new([]) }
            );
        }
    }
}

#[test]
fn an_unchanged_person_start_is_not_an_exit() {
    for takes in PERSON_TAKES {
        let reading = person_start(takes, "");
        let body = reading.method_file(ASK_PATH.as_bytes()).expect("the retained way file");
        let way = read_way(b"ask", body).expect("the retained way reads");
        assert_eq!(way.takes.as_ref(), []);
        assert_eq!(exit_kind(&way), None);
        assert!(exits(&[way]).is_empty());
    }
}

#[test]
fn a_batch_judgement_holds_only_edited_overlong_way_lines() {
    const UNTOUCHED: &[u8] = b".temper/ways/untouched.toml";
    let source = overlong_way();
    let edited = format!("{source}\n# Just a comment\n");
    let (reading, _) = project(source.as_bytes()).read(FILE_BYTES);
    let files = reading.method_files();
    let mut below: Vec<_> = files.iter().map(|file| (file.path.as_ref(), file.bytes.as_ref())).collect();
    below.push((UNTOUCHED, source.as_bytes()));
    let mut candidate = below.clone();
    for (path, body) in &mut candidate {
        if *path == WAY.as_bytes() {
            *body = edited.as_bytes();
        }
    }
    let (verdict, _) = judge_files_with_omissions(&candidate, &deployment(), &LANDING_BOUNDS, &[], &below);
    let [fault] = verdict.faults.as_ref() else { panic!("expected one fault: {verdict:?}") };
    assert_eq!(shown(fault), ".temper/ways/fast.toml:3: `line` is 161 bytes; at most 160");
}

#[test]
fn a_held_way_line_names_its_byte_count() {
    for (line, why) in
        [("x".repeat(171), "`line` is 171 bytes; at most 160"), ("é".repeat(501), "`line` is 1,002 bytes; at most 160")]
    {
        let source = BASE.replace("[tasks.build]", &format!("line = '{line}'\n[tasks.build]"));
        only_fault(&project(source.as_bytes()), (WAY, 3, why));
    }
}

#[test]
fn way_file_faults_pin_the_member_and_its_line() {
    // Append one faulty member to an otherwise complete agent recipe.
    let cases = [
        ("gathers = 'build'", "`gathers`: only a gathering gathers; `build` is an agent"),
        ("labels = ['approve']", "`labels`: only a person's verdict names labels; `build` is an agent"),
        ("lands = 'whole'", "`lands`: only a branch holder lands; `build` is an agent"),
        ("into = 'base'", "`into`: only a change or a branch holder has this member; `build` is an agent"),
        ("gates = []", "`gates`: only a change or a branch holder has this member; `build` is an agent"),
        ("landing = {}", "`landing`: only a change or a branch holder has this member; `build` is an agent"),
        ("producer = 'build'", "`producer`: only a change has this member; `build` is an agent"),
        ("questions = 'up'", "`questions`: only a change has this member; `build` is an agent"),
        ("holds = true", "`holds`: `[]` or `[\"branch\"]`"),
        ("doing = 'éééééééx'", DOING_FORM), // Seven two-byte characters and one ASCII byte.
        ("doing = ''", DOING_FORM),
        (r#"doing = "bad\u0085""#, DOING_FORM),
        ("doing = 'Bad'", DOING_FORM),
        ("doing = 3", "`doing`: a string"),
        ("budget = '1.25'", "`budget`: an amount with at most two decimals, as 130 or 1.25"),
        ("wakes = 'words'", "`wakes`: an array of distinct wake names: results, questions, news, words or timers"),
        ("holds = ['branch', 'branch']", "`holds`: `[]` or `[\"branch\"]`"),
        (
            "lens = 'diff'",
            "`lens`: only an agent with `contract = \"verdict\"` can set this member; `build` is an agent",
        ),
        (
            "advisory = true",
            "`advisory`: only an agent with `contract = \"verdict\"` can set this member; `build` is an agent",
        ),
        (
            "freshness = 'clean'",
            "`freshness`: only an agent with `contract = \"verdict\"` can set this member; `build` is an agent",
        ),
        ("share = { alone = true }", "`share`: only a change or a branch holder has this member; `build` is an agent"),
        ("catch_up = 'when-needed'", "`catch_up`: only a branch holder sets how it catches up; `build` is an agent"),
        ("bogus = true", "unknown key `bogus`"),
        ("conversation = 'yes'", "`conversation`: a boolean"),
        ("tracked = 4", "`tracked`: a boolean"),
        ("deadline = 59", "`deadline`: whole seconds from 60 to 31,536,000"),
        ("deadline = 31536001", "`deadline`: whole seconds from 60 to 31,536,000"),
        ("priority = 4294967296", "`priority`: a whole number from 0 to 4,294,967,295"),
        ("budget = -1", "`budget`: an amount with at most two decimals, as 130 or 1.25"),
        ("budget = 1.005", "`budget`: an amount with at most two decimals, as 130 or 1.25"),
        ("budget = 184467440737095517", "`budget`: an amount with at most two decimals, as 130 or 1.25"),
        ("wakes = ['words', 'words']", "`wakes` names `words` twice"),
        ("wakes = ['memo']", "`wakes`: an array of distinct wake names: results, questions, news, words or timers"),
        ("delegates = { build = { at_most = 4294967296 } }", "`at_most`: a whole number from 0 to 4,294,967,295"),
        ("delegates = { build = { atmost = 1 } }", "unknown key `atmost`"),
    ];
    let appended = cases.map(|(member, why)| (format!("{BASE}{member}\n"), 5, why));
    for (source, at, why) in appended.into_iter().chain(gate_faults()).chain(share_faults()) {
        only_fault(&project(source.as_bytes()), (WAY, at, why));
    }
    let mut nine = BASE.to_owned();
    for i in 0..8_u32 {
        writeln!(&mut nine, "[tasks.a-{i}]\nexecutor = 'person'").expect("write in memory");
    }
    for (source, line, why) in [
        (BASE.strip_prefix("headline = 'Fast'\n").expect("fixture headline").to_owned(), 0, "missing key `headline`"),
        (BASE.replace("start = 'build'\n", ""), 0, "missing key `start`"),
        ("headline = 'Fast'\nstart = 'build'\n".to_owned(), 0, "missing key `tasks`"),
        ("headline = 'Fast'\nstart = 'build'\ntasks = true\n".to_owned(), 3, "`tasks`: a table of 1 to 8 recipes"),
        ("headline = 'Fast'\nstart = 'build'\n[tasks.build]\n".to_owned(), 3, "missing key `executor`"),
        (BASE.replace("[tasks.build]", "[tasks.Build]"), 3, "`Build` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter"),
        (BASE.replace("headline = 'Fast'", "headline = ''"), 1, "`headline`: 1 to 120 bytes of text with no control character"),
        (BASE.replace("'Fast'", &format!("'{}'", "x".repeat(121))), 1, "`headline`: 1 to 120 bytes of text with no control character"),
        (BASE.replace("'Fast'", "\"bad\\u0085\""), 1, "`headline`: 1 to 120 bytes of text with no control character"),
        (BASE.replace("headline = 'Fast'", "headline = 9"), 1, "`headline`: 1 to 120 bytes of text with no control character"),
        (BASE.replace("start = 'build'", "start = 'absent'"), 2, "`start` names `absent`, which is no recipe of this way"),
        (BASE.replace("start = 'build'", "start = true"), 2, "`start`: a starting recipe name"),
        (format!("line = '{}'\n{BASE}", "x".repeat(161)), 1, "`line` is 161 bytes; at most 160"),
        (format!("wrong = false\n{BASE}"), 1, "unknown key `wrong`"),
        ("headline = 'Fast'\nstart = 'build'\n[tasks]\n".to_owned(), 3, "`tasks`: a table of 1 to 8 recipes"),
        (nine, 3, "`tasks`: a table of 1 to 8 recipes"),
        (BASE.replace("executor = { agent = 'implementer' }", "executor = 'robot'"), 4, "`executor`: `change`, `gathering`, `person` or an agent table"),
        (BASE.replace("executor = { agent = 'implementer' }", "executor = {}"), 4, "missing key `agent`"),
        (BASE.replace("executor = { agent = 'implementer' }", "executor = { agent = { instructions = [] } }"), 4, "`instructions`: an array of 1 to 8 charter file names"),
        (BASE.replace("executor = { agent = 'implementer' }", "executor = { agent = { instructions = ['implementer'], parts = [{ on = ['frist'], file = 'implementer' }] } }"), 4, "`on`: `frist` is no reason a part is selected by"),
        (BASE.replace("executor = { agent = 'implementer' }", "executor = { agent = { instructions = ['implementer'], parts = [{ on = ['first', 'first'], file = 'implementer' }] } }"), 4, "`on` names `first` twice"),
        (BASE.replace("executor = { agent = 'implementer' }", "executor = { agent = { instructions = ['implementer'], parts = [{ on = ['first'], file = 'implementer', by = 'person' }] } }"), 4, "unknown key `by`"),
        (format!("{BASE}[tasks.person]\nexecutor = 'person'\ncontract = 'change'\n"), 7, "`contract`: `report` or `verdict` for a person"),
        (format!("{BASE}[tasks.person]\nexecutor = 'person'\nlabels = ['yes', 'yes']\n"), 7, "`labels` names `yes` twice"),
        (format!("{BASE}[tasks.person]\nexecutor = 'person'\nwakes = ['news']\n"), 7, "`wakes`: only an agent has this member; `person` is a person"),
        (format!("{BASE}[tasks.person]\nexecutor = 'person'\nconversation = false\n"), 7, "`conversation`: only an agent has this member; `person` is a person"),
        (format!("{BASE}[tasks.person]\nexecutor = 'person'\ndelegates = {{ build = {{}} }}\n"), 7, "`delegates`: only an agent has this member; `person` is a person"),
        (format!("{BASE}[tasks.gather]\nexecutor = 'gathering'\ngathers = 'build'\ntracked = true\n"), 8, "`tracked`: only an agent or a person can set tracking; `gather` is a gathering"),
        (format!("{BASE}[tasks.gather]\nexecutor = 'gathering'\ngathers = 'build'\ncontract = 'report'\n"), 8, "`contract`: only an agent or a person names a contract; `gather` is a gathering"),
        (format!("{BASE}[tasks.gather]\nexecutor = 'gathering'\n"), 5, "missing key `gathers`"),
        (format!("{BASE}[tasks.change]\nexecutor = 'change'\n"), 5, "missing key `producer`"),
        (format!("{PRODUCER_FIRST}{PRODUCED_CHANGE}doing = 'working'\n"), 9, DOING_CHANGE),
        (format!("{BASE}[tasks.gather]\nexecutor = 'gathering'\ngathers = 'build'\ndoing = 'working'\n"), 8,
            "`doing`: only an agent or a person shows a word while it runs; `gather` is a gathering"),
    ] {
        only_fault(&project(source.as_bytes()), (WAY, line, why));
    }
}

fn share_faults() -> Vec<(String, u32, &'static str)> {
    const ALONE: &str = "`share`: `alone` lands on its own; `with` and `at_most` share a landing";
    const COUNT: &str = "`at_most`: a whole number from 1 to 65,535";
    const NAMES: &str = "`with`: an array of 1 to 16 distinct way names";
    let seventeen = (0..17_u32).map(|i| format!("'way-{i}'")).collect::<Vec<_>>().join(", ");
    let mut cases: Vec<_> = [
        ("{}".to_owned(), "`share`: a nonempty table"),
        ("true".to_owned(), "`share`: a share table"),
        ("{ alone = 'yes' }".to_owned(), "`alone`: a boolean"),
        ("{ alone = true, with = ['fast'] }".to_owned(), ALONE),
        ("{ alone = true, at_most = 2 }".to_owned(), ALONE),
        ("{ with = ['fast', 'fast'] }".to_owned(), "`with` names `fast` twice"),
        ("{ with = [] }".to_owned(), NAMES),
        (format!("{{ with = [{seventeen}] }}"), NAMES),
        (
            "{ with = ['Hotfix'] }".to_owned(),
            "`Hotfix` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter",
        ),
        ("{ at_most = 0 }".to_owned(), COUNT),
        ("{ at_most = 65536 }".to_owned(), COUNT),
        ("{ combine = 'rebase' }".to_owned(), "`combine`: `merge` or `squash`"),
        ("{ other = true }".to_owned(), "unknown key `other`"),
    ]
    .map(|(value, why)| (format!("{BASE}holds = ['branch']\nshare = {value}\n"), 6, why))
    .into();
    cases.extend([
        (
            format!("{BASE}[tasks.person]\nexecutor = 'person'\nshare = {{ alone = true }}\n"),
            7,
            "`share`: only a change or a branch holder has this member; `person` is a person",
        ),
        (
            format!("{BASE}[tasks.gather]\nexecutor = 'gathering'\ngathers = 'build'\nshare = {{ alone = true }}\n"),
            8,
            "`share`: only a change or a branch holder has this member; `gather` is a gathering",
        ),
        (
            "headline = 'Fast'\nstart = 'change'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\npriority = 4294967296\n".to_owned(),
            9,
            "`priority`: a whole number from 0 to 4,294,967,295",
        ),
    ]);
    cases
}

#[test]
fn share_links_follow_charter_links_and_use_the_tree() {
    let body = format!(
        "{BASE}holds = ['branch']\n[tasks.build.share]\nwith = [\n  'fast',\n  'nightly',\n  'unlisted',\n  'dusk',\n]\n[tasks.later]\nexecutor = {{ agent = 'absent' }}\n"
    );
    let mut tree = project(body.as_bytes());
    tree.file(OFFERS, b"offer = ['fast']\n");
    tree.file(".temper/ways/unlisted.toml", BASE.as_bytes());
    let (reading, _) = tree.read(FILE_BYTES);
    let verdict = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading));
    assert_eq!(
        verdict.faults.as_ref(),
        [
            Fault {
                path: WAY.as_bytes().into(),
                line: 14,
                why: b"`absent` has no file: .temper/charters/absent.md".as_slice().into()
            },
            Fault {
                path: WAY.as_bytes().into(),
                line: 9,
                why: b"`share.with` names `nightly`, which has no file: .temper/ways/nightly.toml".as_slice().into()
            },
            Fault {
                path: WAY.as_bytes().into(),
                line: 11,
                why: b"`share.with` names `dusk`, which has no file: .temper/ways/dusk.toml".as_slice().into()
            },
        ],
    );
    assert_eq!(verdict.more, 0);
}

#[test]
fn model_faults_pin_the_member_and_its_line() {
    let model = "`model`: a model's name is 1 to 128 bytes with no control character";
    let effort = "`effort`: an effort's name is 1 to 32 bytes with no control character";
    let speed = "`speed`: a speed's name is 1 to 32 bytes with no colon";
    let nine = (0..9_u8).map(|i| format!("{{ model = 'm{i}' }}")).collect::<Vec<_>>().join(", ");
    for (text, line, why) in [
        (format!("model = '{}'", "m".repeat(129)), 5, model),
        (format!("effort = '{}'", "e".repeat(33)), 5, effort),
        (format!("speed = '{}'", "s".repeat(33)), 5, speed),
        ("speed = 'too:fast'".to_owned(), 5, speed),
        (r#"model = "unsafe\u0085name""#.to_owned(), 5, model),
        ("model = true".to_owned(), 5, model),
        ("effort = true".to_owned(), 5, effort),
        ("speed = true".to_owned(), 5, speed),
        ("sub_agents = true".to_owned(), 5, "`sub_agents`: an array of at most 8 sub-agent tables"),
        ("later = true".to_owned(), 5, "`later`: a table of models for later runs"),
        (format!("sub_agents = [{nine}]"), 5, "`sub_agents`: an array of at most 8 sub-agent tables"),
        ("sub_agents = [{ model = 'm' },\n { model = 'm' }]".to_owned(), 6, "`sub_agents` names `m` twice"),
        ("sub_agents = [{ effort = 'high' }]".to_owned(), 5, "missing key `model`"),
        ("sub_agents = [{ model = 'm', typo = true }]".to_owned(), 5, "unknown key `typo`"),
        ("later = { typo = true }".to_owned(), 5, "unknown key `typo`"),
        ("later = { later = {} }".to_owned(), 5, "`later`: a later choice cannot name another `later`"),
    ] {
        let body =
            format!("headline = 'Fast'\nstart = 'build'\n[tasks.build.executor]\nagent = 'implementer'\n{text}\n");
        only_fault(&project(body.as_bytes()), (WAY, line, why));
    }
}

#[test]
fn procedures_and_default_gates_refuse_later() {
    let why = "`later`: a change's producer or gate takes one choice";
    let producer = CHANGE.replace("agent = 'implementer'", "agent = 'implementer', later = {}");
    only_fault(&project(producer.as_bytes()), (WAY, 7, why));
    let gate = CHANGE.replace("producer = 'build'", "producer = 'build'\ngates = ['review']");
    let gate = format!("{gate}{}", GATE.replace("agent = 'reviewer'", "agent = 'reviewer', later = {}"));
    only_fault(&project(gate.as_bytes()), (WAY, 11, why));
    let mut tree = project(BASE.as_bytes());
    tree.file(
        OFFERS,
        format!("{OFFER}{}", GATE.replace("agent = 'reviewer'", "agent = 'reviewer', later = {}")).as_bytes(),
    );
    only_fault(&tree, (OFFERS, 3, why));
}

const CHANGE: &str = "headline = 'Fast'\nstart = 'land'\n[tasks.land]\nexecutor = 'change'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
const GATE: &str = "[tasks.review]\nexecutor = { agent = 'reviewer' }\ncontract = 'verdict'\n";
const DEEP: &str = "headline = 'Deep'\nstart = 'a'\n[tasks.a]\nexecutor = 'gathering'\ngathers = 'b'\n[tasks.b]\nexecutor = { agent = 'implementer' }\ndelegates = { c = {} }\n[tasks.c]\nexecutor = { agent = 'implementer' }\ndelegates = { d = {} }\n[tasks.d]\nexecutor = { agent = 'implementer' }\n";

fn gate_faults() -> [(String, u32, &'static str); 11] {
    const LENS_CHARACTERS: usize = 60; // 120 UTF-8 bytes plus one ASCII byte in the overlong row.
    let with_gate = CHANGE.replace("producer = 'build'", "producer = 'build'\ngates = ['review']");
    let long_lens = format!("lens = '{}x'", "é".repeat(LENS_CHARACTERS));
    let lens_words = "`lens`: 1 to 120 bytes of text with no control character";
    [
        (
            format!("{CHANGE}lens = 'diff'\n"),
            9,
            "`lens`: only an agent with `contract = \"verdict\"` can set this member; `build` is an agent",
        ),
        (
            CHANGE.replace("producer = 'build'", "producer = 'build'\nadvisory = true"),
            6,
            "`advisory`: only an agent with `contract = \"verdict\"` can set this member; `land` is a change",
        ),
        (
            format!("{BASE}freshness = 'clean'\n"),
            5,
            "`freshness`: only an agent with `contract = \"verdict\"` can set this member; `build` is an agent",
        ),
        (
            format!("{CHANGE}{GATE}lens = 'diff'\n"),
            12,
            "`lens`: `review` is not named in a change's or branch's `gates`",
        ),
        (
            format!("{CHANGE}{GATE}advisory = false\n"),
            12,
            "`advisory`: `review` is not named in a change's or branch's `gates`",
        ),
        (
            format!("{CHANGE}{GATE}freshness = 'exact'\n"),
            12,
            "`freshness`: `review` is not named in a change's or branch's `gates`",
        ),
        (format!("{with_gate}{GATE}lens = ''\n"), 13, lens_words),
        (format!("{with_gate}{GATE}{long_lens}\n"), 13, lens_words),
        (format!("{with_gate}{GATE}lens = \"read\\u0085diff\"\n"), 13, lens_words),
        (format!("{with_gate}{GATE}advisory = 'yes'\n"), 13, "`advisory`: a boolean"),
        (format!("{with_gate}{GATE}freshness = 'stale'\n"), 13, "`freshness`: `exact` or `clean`"),
    ]
}

#[test]
fn agreement_and_depth_faults_pin_the_related_recipe() {
    let gate = CHANGE.replace("producer = 'build'", "producer = 'build'\ngates = ['review']");
    for (source, line, why) in [
        (
            format!("{BASE}holds = ['branch']\nconversation = true\n"),
            6,
            "`conversation`: a conversation cannot hold a branch",
        ),
        (format!("{BASE}holds = ['branch']\ntracked = false\n"), 6, "`tracked`: an agent holding a branch is tracked"),
        (format!("{BASE}contract = 'change'\n"), 5, "`contract`: a change result must be named as a change's producer"),
        (
            CHANGE.replace("contract = 'change'", "contract = 'verdict'"),
            5,
            "`producer` names `build`, not an agent with `contract = \"change\"`",
        ),
        (
            format!("{gate}{}", GATE.replace("'verdict'", "'report'")),
            6,
            "`gates` names `review`, not an agent with `contract = \"verdict\"` and no labels",
        ),
        (
            format!("{gate}{GATE}labels = ['approve']\n"),
            13,
            "`labels`: only a person's verdict names labels; `review` is an agent",
        ),
        (
            format!("{BASE}delegates = {{ missing = {{}} }}\n"),
            5,
            "`delegates` names `missing`, which is no recipe of this way",
        ),
        (
            format!("{BASE}[tasks.gather]\nexecutor = 'gathering'\ngathers = 'missing'\n"),
            7,
            "`gathers` names `missing`, which is no recipe of this way",
        ),
        (
            format!("{CHANGE}{GATE}delegates = {{ build = {{}} }}\n"),
            12,
            "`delegates` names `build`, a procedure's producer or gate",
        ),
        (
            format!("{gate}{GATE}[tasks.gather]\nexecutor = 'gathering'\ngathers = 'review'\n"),
            15,
            "`gathers` names `review`, a procedure's producer or gate",
        ),
        (
            CHANGE.replace("producer = 'build'", "producer = 'build'\ninto = 'parent'"),
            2,
            "`start`: a change into `parent` needs a starter holding a branch",
        ),
        (
            format!(
                "{}[tasks.lead]\nexecutor = {{ agent = 'implementer' }}\ndelegates = {{ land = {{}} }}\n",
                CHANGE
                    .replace("start = 'land'", "start = 'lead'")
                    .replace("producer = 'build'", "producer = 'build'\ninto = 'parent'")
            ),
            12,
            "`delegates` starts `land` into `parent`, but `lead` holds no branch",
        ),
        (
            format!("{DEEP}delegates = {{ e = {{}} }}\n[tasks.e]\nexecutor = 'person'\n"),
            2,
            "the task tree is deeper than 4 (a cycle is also too deep)",
        ),
        (
            format!("{BASE}delegates = {{ build = {{}} }}\n"),
            2,
            "the task tree is deeper than 4 (a cycle is also too deep)",
        ),
    ] {
        only_fault(&project(source.as_bytes()), (WAY, line, why));
    }
    let (reading, _) = project(DEEP.as_bytes()).read(FILE_BYTES);
    assert!(
        reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading)).faults.is_empty(),
        "level four is admitted"
    );
}

const GATHERING: &str =
    "headline = 'Fast'\nstart = 'gather'\n[tasks.gather]\nexecutor = 'gathering'\ngathers = 'build'\n";
const CHILD: &str = "[tasks.build]\nexecutor = { agent = 'implementer' }\nholds = ['branch']\n";
const INTO_PARENT: &str = "into = 'parent'\n";

#[test]
fn gathering_branch_and_catch_up_faults_pin_member_lines() {
    let gathering_branch = format!("{GATHERING}holds = ['branch']\n");
    let no_parent =
        "`gathers` names `build`, which does not land into the gathering's branch; it needs `into = \"parent\"`";
    for (source, line, why) in [
        (format!("{GATHERING}holds = ['copy']\n{CHILD}"), 6, "`holds`: `[]` or `[\"branch\"]` for a gathering"),
        (
            format!("{gathering_branch}{INTO_PARENT}{CHILD}{INTO_PARENT}"),
            7,
            "`into`: a gathering's branch lands into `base`",
        ),
        (format!("{gathering_branch}{CHILD}"), 5, no_parent),
        (format!("{gathering_branch}[tasks.build]\nexecutor = 'person'\n"), 5, no_parent),
        (
            format!("{GATHERING}holds = []\n{CHILD}{INTO_PARENT}"),
            5,
            "`gathers` starts `build` into `parent`, but `gather` holds no branch",
        ),
        (
            format!(
                "{BASE}delegates = {{ goal = {{}} }}\n{}{}",
                CHILD.replace("tasks.build", "tasks.goal"),
                INTO_PARENT
            ),
            5,
            "`delegates` starts `goal` into `parent`, but `build` holds no branch",
        ),
        (
            format!("{BASE}holds = ['branch']\n{INTO_PARENT}"),
            2,
            "`start`: a branch into `parent` needs a starter holding a branch",
        ),
        (
            format!("{BASE}holds = ['branch']\ncatch_up = 'always'\n"),
            6,
            "`catch_up`: `when-needed` or `after-each-landing`",
        ),
        (
            format!("{GATHERING}catch_up = 'when-needed'\n{CHILD}"),
            6,
            "`catch_up`: only a branch holder sets how it catches up; `gather` is a gathering",
        ),
        (
            CHANGE.replace("producer = 'build'", "producer = 'build'\ncatch_up = 'when-needed'"),
            6,
            "`catch_up`: only a branch holder sets how it catches up; `land` is a change",
        ),
        (
            format!("{BASE}[tasks.person]\nexecutor = 'person'\ncatch_up = 'when-needed'\n"),
            7,
            "`catch_up`: only a branch holder sets how it catches up; `person` is a person",
        ),
    ] {
        only_fault(&project(source.as_bytes()), (WAY, line, why));
    }
}

#[test]
fn retired_pair_members_and_misplaced_handed_changes_pin_faults_and_lines() {
    let landing = core::str::from_utf8(STOCK_LAND.text).expect("the stock text is UTF-8");
    for (source, line, why) in [
        (format!("{BASE}holds = ['copy']\n"), 5, "`holds`: a copy is the chat's alone, `[chat]` in ways.toml"),
        (
            format!("{BASE}offers = 'land'\n"),
            5,
            "`offers`: a chat's exits are the ways `offer` names that have `takes`",
        ),
        (
            landing.replace("takes = [\"diff\"]\n", ""),
            10,
            "`producer`: a handed change must be the start of a way taking `[\"diff\"]`",
        ),
        (landing.replace("into = \"base\"\n", ""), 10, "`into`: a handed change lands into `base`"),
        (landing.replace("into = \"base\"", "into = \"parent\""), 10, "`into`: a handed change lands into `base`"),
        (
            format!("{landing}\n[tasks.other]\nexecutor = 'change'\nproducer = 'handed'\ninto = 'base'\n"),
            19,
            "`producer`: a handed change must be the start of a way taking `[\"diff\"]`",
        ),
    ] {
        only_fault(&project(source.as_bytes()), (WAY, line, why));
    }
}

#[test]
fn way_landing_and_reaches_faults_pin_bounds_and_types() {
    for (text, why) in [
        ("into = 'branch'", "`into`: `parent` or `base`".to_owned()),
        ("questions = 'down'", "`questions`: questions always go up".to_owned()),
        ("landing = { ci = 1 }", "`ci`: a boolean".to_owned()),
        (
            "landing = { approvals = [{ role = 'lead', people = 1 }] }",
            "`role`: `owner` or a whole role number".to_owned(),
        ),
        (
            "landing = { approvals = [{ role = 'owner', people = 0 }] }",
            "`people`: a whole number from 1 to 16".to_owned(),
        ),
        ("landing = { approvals = [{ role = 9, people = 17 }] }", "`people`: a whole number from 1 to 16".to_owned()),
        (
            "landing = { approvals = [{ role = 'owner', people = 1 }, { role = 0, people = 1 }] }",
            "`role`: a role may be named only once".to_owned(),
        ),
        (
            "landing = { approvals = [{ role = 'owner', people = 1, freshness = 'never' }] }",
            "`freshness`: `exact` or `clean`".to_owned(),
        ),
        ("landing = { approvals = [{ role = 1, people = 1, extra = false }] }", "unknown key `extra`".to_owned()),
        (
            "landing = { approvals = [{ role = 1, people = 1 }, { role = 2, people = 1 }, { role = 3, people = 1 }, { role = 4, people = 1 }, { role = 5, people = 1 }] }",
            "`approvals`: an array of at most 4 approval tables".to_owned(),
        ),
    ] {
        let source = CHANGE.replace("producer = 'build'\n", &format!("producer = 'build'\n{text}\n"));
        only_fault(&project(source.as_bytes()), (WAY, 6, &why));
    }
    for (text, line, why) in [
        ("[reaches]\nother = 'decide'\n".to_owned(), 6, "unknown key `other`"),
        ("[reaches]\nfindings = 'wait'\n".to_owned(), 6, "`findings`: `decide`, `ask` or `must-ask`"),
        (
            "[reaches]\n[[reaches.narrow]]\nkind = 'money'\nwords = 'something'\nclass = 'ask'\n".to_owned(),
            7,
            "`kind`: one of wording, retry, implementation, tests, dependency, departure or findings",
        ),
        (
            format!(
                "[reaches]\n[[reaches.narrow]]\nkind = 'wording'\nwords = '{}'\nclass = 'must-ask'\n",
                "x".repeat(121)
            ),
            8,
            "`words`: 1 to 120 bytes of text with no control character",
        ),
        (
            "[reaches]\n[[reaches.narrow]]\nkind = 'wording'\nwords = 'one'\nclass = 'wait'\n".to_owned(),
            9,
            "`class`: `decide`, `ask` or `must-ask`",
        ),
        (
            format!("[reaches]\n{}", "[[reaches.narrow]]\nkind = 'findings'\nwords = 'a'\nclass = 'ask'\n".repeat(14)),
            6,
            "`narrow`: an array of at most 13 narrow items",
        ),
    ] {
        let source = format!("{BASE}{text}");
        only_fault(&project(source.as_bytes()), (WAY, line, why));
    }
}

const OFFER: &str = "offer = ['fast']\n";
const SET: &str = "[[defaults.sets]]\nname = 'docs'\npatterns = ['docs/**']\n";

#[test]
fn a_sets_class_fault_names_its_member_and_allowed_words() {
    for value in ["\"wait\"", "3"] {
        let mut tree = project(BASE.as_bytes());
        tree.file(OFFERS, format!("{OFFER}{SET}reaches = {value}\n").as_bytes());
        only_fault(&tree, (OFFERS, 5, "`reaches`: `decide`, `ask` or `must-ask`"));
    }
}

#[test]
fn project_defaults_faults_pin_the_member_or_reference() {
    for (text, line, why) in [
        ("[defaults]\nfuture = true\n".to_owned(), 3, "unknown key `future`"),
        (
            "[chat]\nexecutor = { agent = 'implementer' }\nholds = ['copy']\nconversation = true\ndoing = 'chatting'\n"
                .to_owned(),
            6,
            "`doing`: the chat's recipe has no such member",
        ),
        ("[defaults]\nlanding = []\n".to_owned(), 3, "`landing`: a table of `base` and `held`"),
        ("[defaults.landing]\nparent = {}\n".to_owned(), 3, "unknown key `parent`"),
        ("[defaults.gates]\nbase = true\n".to_owned(), 3, "`base`: an array of at most 8 distinct gate recipe names"),
        (
            "[defaults.gates]\nheld = ['missing']\n".to_owned(),
            3,
            "`held` names `missing`, which is no gate recipe in `[tasks]`",
        ),
        ("[defaults]\nreaches = []\n".to_owned(), 3, "`reaches`: a classes table"),
        ("[defaults]\nquestions = 'down'\n".to_owned(), 3, "`questions`: questions always go up"),
        ("[defaults]\ncombine = []\n".to_owned(), 3, "`combine`: a table of `main` and `other`"),
        ("[defaults]\ncombine = { main = 'rebase' }\n".to_owned(), 3, "`combine.main`: `merge` or `squash`"),
        ("[defaults.combine]\nother = true\n".to_owned(), 3, "`combine.other`: `merge` or `squash`"),
        ("[defaults.combine]\nheld = 'merge'\n".to_owned(), 3, "unknown key `held`"),
        (format!("{SET}{SET}"), 6, "`name`: path set `docs` is defined twice"),
        (SET.replace("docs/**", "docs/**z"), 4, "`patterns`: path patterns of 1 to 80 bytes"),
        (
            (0..7_u32).map(|i| SET.replace("'docs'", &format!("'docs-{i}'"))).collect(),
            2,
            "`sets`: an array of at most 6 path sets",
        ),
        ("[[defaults.rules]]\nci = true\n".to_owned(), 2, "missing key `sets`"),
        (
            "[[defaults.rules]]\nsets = ['docs']\nci = true\n".to_owned(),
            3,
            "`sets` names `docs`, which is no path set in `[[defaults.sets]]`",
        ),
        (
            format!("{SET}[[defaults.rules]]\nsets = ['docs']\nunless_only = true\n"),
            5,
            "`rules`: a rule needs at least one of `ci`, `up_to_date`, `gates` or `approvals`",
        ),
        (
            format!("{SET}[[defaults.rules]]\nsets = ['docs']\nci = true\nunless_only = 1\n"),
            8,
            "`unless_only`: a boolean",
        ),
        (
            format!("{SET}[[defaults.rules]]\nsets = ['docs']\ngates = ['missing']\n"),
            7,
            "`gates` names `missing`, which is no gate recipe in `[tasks]`",
        ),
        (
            format!("{SET}{}", "[[defaults.rules]]\nsets = ['docs']\nci = true\n".repeat(9)),
            5,
            "`rules`: an array of at most 8 path rules",
        ),
        (
            "[tasks.review]\nexecutor = 'person'\ncontract = 'verdict'\n".to_owned(),
            3,
            "`review`: a default gate must be an agent with `contract = \"verdict\"`",
        ),
        (
            "[tasks.review]\nexecutor = { agent = 'reviewer' }\ncontract = 'verdict'\nbudget = 2\n".to_owned(),
            5,
            "`budget`: a default gate recipe holds only `executor`, `contract`, `doing`, `lens`, `advisory` and `freshness`",
        ),
        (
            "[tasks.review]\nexecutor = { agent = { instructions = ['reviewer'] } }\ncontract = 'verdict'\n".to_owned(),
            3,
            "`tasks.review.executor.agent`: a default's gate names a charter; compose in a way's file",
        ),
    ] {
        let mut tree = project(BASE.as_bytes());
        tree.file(OFFERS, format!("{OFFER}{text}").as_bytes());
        only_fault(&tree, (OFFERS, line, why));
    }
}

#[test]
fn project_way_charters_and_defaults_check_the_tree_not_stock_words() {
    for (body, why) in [
        (
            BASE.replace("'implementer'", "'careful-implementer'"),
            "`careful-implementer` has no file: .temper/charters/careful-implementer.md",
        ),
        (
            BASE.replace(
                "agent = 'implementer'",
                "agent = { instructions = ['implementer'], parts = [{ on = ['first'], file = 'missing' }] }",
            ),
            "`missing` has no file: .temper/charters/missing.md",
        ),
        (
            BASE.replace("agent = 'implementer'", "agent = 'implementer', settings = 'missing'"),
            "`settings` names `missing`, which this deployment's settings don't offer",
        ),
    ] {
        only_fault(&project(body.as_bytes()), (WAY, 4, why));
    }
    // Even the existence of a deployment `implementer` cannot supply project instructions.
    let tree = tree(&[At::Listing(WAYS), At::File(WAY, BASE.as_bytes())]);
    only_fault(&tree, (WAY, 4, "`implementer` has no file: .temper/charters/implementer.md"));
}

#[test]
fn file_order_precedes_way_agreement_depth_and_charter_checks() {
    let source = BASE.replace("'implementer'", "'missing'");
    let source = format!(
        "{source}holds = ['branch']\ntracked = false\ndelegates = {{ build = {{}} }}\n[reaches]\nother = 'ask'\n"
    );
    let mut tree = project(source.as_bytes());
    tree.file(".temper/charters/bad.md", b"+++\nformat = 2\n+++\n");
    tree.file(OFFERS, b"offer = ['fast']\ndefault = 'fast'\n[defaults]\nquestions = false\n");
    let (reading, _) = tree.read(FILE_BYTES);
    assert_eq!(
        reading
            .judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading))
            .faults
            .iter()
            .map(shown)
            .collect::<Vec<_>>(),
        [
            ".temper/charters/bad.md:2: format 2; this temper-engine reads format 1: upgrade it, or write the file at format 1",
            ".temper/ways.toml:4: `questions`: questions always go up",
            ".temper/ways/fast.toml:9: unknown key `other`",
            ".temper/ways/fast.toml:6: `tracked`: an agent holding a branch is tracked",
            ".temper/ways/fast.toml:2: the task tree is deeper than 4 (a cycle is also too deep)",
            ".temper/ways/fast.toml:4: `missing` has no file: .temper/charters/missing.md",
        ]
    );
}

fn handed_ways(offers: &[u8]) -> Tree {
    const SHIP: &[u8] = br"headline = 'Ship after review'
start = 'ship'
takes = ['diff']
[tasks.ship]
executor = 'change'
producer = 'handed'
into = 'base'
gates = ['review']
[tasks.review]
executor = { agent = 'reviewer' }
contract = 'verdict'
";
    let mut tree = project(CHANGE.as_bytes());
    tree.file(".temper/ways/land.toml", STOCK_LAND.text);
    tree.file(".temper/ways/ship.toml", SHIP);
    tree.file(OFFERS, offers);
    tree
}

#[test]
fn a_project_can_offer_several_ways_that_take_diff() {
    let tree = handed_ways(b"offer = ['land', 'ship', 'fast']\ndefault = 'fast'\n");
    let (reading, _) = tree.read(FILE_BYTES);
    judge_ways(&reading);
}

const MILESTONE_PATH: &str = ".temper/ways/milestone.toml";
const LAND_FIRST_MILESTONE: &[u8] = br"format = 1
headline = 'Milestone'
start = 'milestone'
takes = ['diff', 'words', 'documents']
[tasks.milestone]
executor = 'gathering'
gathers = 'goal'
[tasks.goal]
executor = { agent = 'implementer' }
";

#[test]
fn a_way_that_lands_first_needs_an_offered_landing_exit() {
    let mut tree = project(BASE.as_bytes());
    tree.file(".temper/ways/goal.toml", BASE.as_bytes());
    tree.file(MILESTONE_PATH, LAND_FIRST_MILESTONE);
    // Without a project catalogue, the stock's `land` is offered.
    judge_ways(&tree.read(FILE_BYTES).0);

    tree.file(".temper/ways/land.toml", STOCK_LAND.text);
    tree.file(OFFERS, b"offer = ['goal', 'milestone']\n");
    let wanted = ".temper/ways/milestone.toml:4: `takes`: `diff` on a delegate exit lands through the project's landing exit, and `ways.toml` offers none";
    for offer in [b"offer = ['goal', 'milestone']\n".as_slice(), b"offer = ['goal']\n"] {
        tree.replace_file(OFFERS, offer);
        let (reading, _) = tree.read(FILE_BYTES);
        let verdict = reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading));
        let [fault] = verdict.faults.as_ref() else { panic!("expected one fault: {verdict:?}") };
        assert_eq!(shown(fault), wanted);
        assert_eq!(verdict.more, 0);
    }

    tree.replace_file(OFFERS, b"offer = ['goal', 'milestone', 'land']\n");
    judge_ways(&tree.read(FILE_BYTES).0);
}

#[test]
fn a_delegate_exit_taking_diff_can_be_the_default() {
    let mut tree = handed_ways(b"offer = ['land', 'milestone']\ndefault = 'milestone'\n");
    tree.file(MILESTONE_PATH, LAND_FIRST_MILESTONE);
    judge_ways(&tree.read(FILE_BYTES).0);
}

#[test]
fn a_landing_exit_is_not_a_default() {
    for name in ["land", "ship"] {
        let source = format!("offer = ['land', 'ship', 'fast']\ndefault = '{name}'\n");
        let why = format!("`default` names `{name}`, which needs code handed in");
        only_fault(&handed_ways(source.as_bytes()), (OFFERS, 2, &why));
    }
}

#[test]
fn chat_is_reserved_even_for_an_unoffered_way_file() {
    let mut tree = project(BASE.as_bytes());
    tree.file(OFFERS, b"offer = ['fast']\n");
    tree.file(".temper/ways/chat.toml", BASE.as_bytes());
    only_fault(
        &tree,
        (
            ".temper/ways/chat.toml",
            0,
            "`chat` names the chat's recipe, `[chat]` in ways.toml; give this way another name",
        ),
    );
}

#[test]
fn only_a_written_chat_recipe_requires_its_project_charter() {
    let mut tree = project(BASE.as_bytes());
    tree.file(OFFERS, b"offer = ['fast']\n");
    let (reading, _) = tree.read(FILE_BYTES);
    judge_ways(&reading);
    tree.replace_file(
        OFFERS,
        b"offer = ['fast']\n[chat]\nexecutor = { agent = 'chat' }\nholds = ['copy']\nconversation = true\n",
    );
    only_fault(&tree, (OFFERS, 3, "`chat` has no file: .temper/charters/chat.md"));
}
