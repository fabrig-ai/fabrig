use super::*;
use temper_protocol_reaches::{Class, Kind, Subject};
use temper_protocol_temper_dir::{
    AgentCharter, Approval, Executor, Freshness, Landing, Take, read_way, read_ways_toml, stock_ways,
};

mod faults;
mod gallery;
mod models;
mod warnings;

const WAY: &str = ".temper/ways/fast.toml";
pub(super) const DOING_FORM: &str = "`doing`: 1 to 14 bytes of lowercase text with no control character";
pub(super) const DOING_CHANGE: &str =
    "`doing`: only an agent or a person shows a word while it runs; `change` is a change";
pub(super) const BASE: &str =
    "headline = 'Fast'\nstart = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\n";

pub(super) const PRODUCER_FIRST: &str =
    "headline = 'Fast'\nstart = 'change'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
pub(super) const PRODUCED_CHANGE: &str = "[tasks.change]\nexecutor = 'change'\nproducer = 'build'\n";

pub(super) fn project(body: &[u8]) -> Tree {
    let mut tree = tree(&[At::Listing(WAYS), At::Listing(CHARTERS)]);
    tree.file(WAY, body);
    tree.file(".temper/charters/implementer.md", b"Build.");
    tree.file(".temper/charters/reviewer.md", b"Review.");
    tree
}

fn agent(name: &[u8]) -> Executor {
    Executor::Agent { charter: AgentCharter::Named(name.into()), settings: None, llm: None }
}

fn frozen_root() -> std::path::PathBuf {
    skein_scratch::paths::package().join("formats/ways/1")
}

#[test]
fn frozen_ways_fixture_reads_and_judges_the_project_defaults() {
    let root = frozen_root();
    let mut tree = Tree::default();
    load_fixture(&mut tree, ROOT, &root);
    let (reading, _) = tree.read(FILE_BYTES);
    let warnings = [warnings::retired(OFFERS, 10)]; // The frozen ways.toml names questions on line 10.
    judge_ways_with_warnings(&reading, warnings.as_slice());
    let fixture = std::fs::read(root.join("ways.toml")).unwrap();
    let ways = read_ways_toml(&fixture).expect("the fixture reads standalone too");
    let names = [Box::from(b"hand-it-over".as_slice()), Box::from(b"milestone".as_slice())];
    assert_eq!(ways.offer.as_ref(), names.as_slice());
    assert_eq!(ways.chat.executor, agent(b"chat"));
    assert_eq!(ways.default, None);
    assert_eq!(
        ways.defaults.landing_base,
        Landing {
            ci: Some(true),
            up_to_date: Some(true),
            approvals: Some(Box::new([Approval { role: 0, people: 1, freshness: Freshness::Clean }]))
        }
    );
    assert_eq!(ways.defaults.landing_held, Landing { ci: Some(false), up_to_date: None, approvals: None });
    assert_eq!(ways.defaults.gates_held.as_deref(), Some([].as_slice()));
    assert_eq!(ways.defaults.gates_base.unwrap().as_ref(), [Box::from(b"review".as_slice())]);
    assert_eq!(ways.defaults.reaches.unwrap().class_of(Subject::Kind(Kind::Tests)), Class::MustAsk);
    let set = &ways.defaults.sets[0];
    assert_eq!(set.name.as_ref(), b"public");
    assert_eq!(set.patterns.as_ref(), [Box::from(b"src/public/**".as_slice())]);
    assert_eq!(set.reaches, None);
    let rule = &ways.defaults.rules[0];
    assert_eq!(rule.sets.as_ref(), core::slice::from_ref(&set.name));
    assert_eq!((rule.ci, rule.up_to_date, &rule.approvals), (Some(true), None, &None));
    assert_eq!(rule.gates.as_deref().unwrap(), [Box::from(b"review".as_slice())]);
    assert_eq!(ways.tasks[0].executor, agent(b"reviewer"));
    assert_eq!(ways.tasks[0].max_verdicts, None);
    for name in &ways.offer {
        // Format 1 names Hand it over; its stock counterpart is Change, with a different headline.
        let stock_name = if name.as_ref() == b"hand-it-over" { b"change".as_slice() } else { name.as_ref() };
        let stock = stock_ways().iter().find(|stock| stock.name == stock_name).expect("stock delegate way");
        let path = format!("ways/{}.toml", core::str::from_utf8(name).expect("a way name is text"));
        let bytes = std::fs::read(root.join(&path)).expect("frozen way");
        let frozen = read_way(name, &bytes).expect("frozen way reads");
        let mut built = read_way(name, stock.text).expect("stock way reads");
        let takes: &[Take] = if stock_name == b"change" {
            &[Take::Words, Take::Documents]
        } else {
            &[Take::Diff, Take::Words, Take::Documents]
        };
        assert_eq!(built.takes.as_ref(), takes);
        built.takes = Box::default();
        assert!(frozen.tasks.iter().all(|task| task.doing.is_none()));
        for task in &mut built.tasks {
            task.doing = None;
        }
        let built_repair = &mut built.reaches.as_mut().expect("stock reaches").items[7];
        let frozen_repair = &frozen.reaches.as_ref().expect("frozen reaches").items[7];
        assert_eq!(built_repair.words.as_ref(), b"routine repairs after landing");
        assert_eq!(frozen_repair.words.as_ref(), b"a repair goal for a routine red after landing");
        built_repair.words.clone_from(&frozen_repair.words);
        // The stock's two must-ask items came after format 1 (temper/docs/design/domain/forge/attention.md, 6).
        let reaches = built.reaches.as_mut().expect("stock reaches");
        assert_eq!(reaches.items.len(), 10);
        assert_eq!(reaches.items[8].words.as_ref(), b"a product choice: what a person sees, reads or can do");
        assert_eq!(reaches.items[9].words.as_ref(), b"a departure that changes what a person sees, reads or can do");
        reaches.items = Box::from(&reaches.items[..8]);
        if stock_name != name.as_ref() {
            assert_eq!(built.headline.as_ref(), b"Change");
            assert_eq!(frozen.headline.as_ref(), b"Hand it over");
            built.headline.clone_from(&frozen.headline);
            let review = built.tasks.iter_mut().find(|task| task.name.as_ref() == b"review").expect("stock review");
            let historical = frozen.tasks.iter().find(|task| task.name.as_ref() == b"review").expect("frozen review");
            assert_eq!(historical.max_verdicts, None);
            assert_eq!(review.max_verdicts, Some(1));
            review.max_verdicts = None;
        }
        assert_eq!(built, frozen);
        tree.replace_file(&format!("{ROOT}/{path}"), stock.text);
    }
    // The stock Milestone hands its diff to Land; the frozen tree above stays unchanged.
    let catalogue = core::str::from_utf8(&fixture).expect("UTF-8 ways.toml");
    let catalogue = catalogue.replacen("offer = [", "offer = [\"land\", ", 1);
    tree.replace_file(OFFERS, catalogue.as_bytes());
    tree.file(".temper/ways/land.toml", temper_protocol_ways::STOCK_LAND.text);
    let (built, _) = tree.read(FILE_BYTES);
    judge_ways_with_warnings(&built, warnings.as_slice());
}

#[test]
fn path_sets_read_their_optional_class_and_still_serve_landing_rules() {
    let source = br#"offer = ["fast"]

[[defaults.sets]]
name = "public"
patterns = ["src/public/**"]
reaches = "must-ask"

[[defaults.sets]]
name = "core"
patterns = ["src/core/**"]
reaches = "ask"

[[defaults.sets]]
name = "docs"
patterns = ["docs/**"]
reaches = "decide"

[[defaults.sets]]
name = "checks"
patterns = ["tests/**"]

[[defaults.rules]]
sets = ["public", "core", "docs", "checks"]
ci = true
"#;
    let mut tree = project(BASE.as_bytes());
    tree.file(OFFERS, source);
    let (reading, _) = tree.read(FILE_BYTES);
    judge_ways(&reading);
    let ways = read_ways_toml(source).expect("the project defaults read");
    let sets = ways.defaults.sets.iter().map(|set| (set.name.as_ref(), set.reaches)).collect::<Vec<_>>();
    assert_eq!(
        sets,
        [
            (b"public".as_slice(), Some(Class::MustAsk)),
            (b"core", Some(Class::Ask)),
            (b"docs", Some(Class::Decide)),
            (b"checks", None),
        ]
    );
    let [rule] = ways.defaults.rules.as_ref() else { panic!("one landing rule") };
    assert!(rule.sets.iter().map(AsRef::as_ref).eq(sets.iter().map(|(name, _)| *name)));
    assert_eq!(rule.ci, Some(true));
}

#[test]
fn the_former_class_word_reads_silently_and_work_records_write_must_ask() {
    use temper_protocol_ways::{read_classes, write_classes};

    let offers = br#"offer = ["fast"]
[[defaults.sets]]
name = "public"
patterns = ["src/public/**"]
reaches = "ask-away"
"#;
    let source = format!(
        "{BASE}{}",
        r#"[reaches]
findings = "ask-away"
[[reaches.narrow]]
kind = "findings"
words = "routine repairs"
class = "ask-away"
"#
    );
    let mut tree = project(source.as_bytes());
    tree.file(OFFERS, offers);
    let (reading, _) = tree.read(FILE_BYTES);
    assert_eq!(
        reading.judge(Home::Here, &stock_deployment(), &LANDING_BOUNDS, None),
        Verdict { method: true, ci: false, faults: Box::new([]), more: 0, warnings: Box::new([]) }
    );
    let ways = read_ways_toml(offers).expect("the former word reads on a path set");
    assert_eq!(ways.defaults.sets[0].reaches, Some(Class::MustAsk));
    let way = read_way(b"fast", source.as_bytes()).expect("the former word reads in a way");
    let classes = way.reaches.expect("the way's classes");
    let subject = Subject::Kind(Kind::Findings);
    assert_eq!(classes.class_of(subject), Class::MustAsk);
    let narrow = classes.items.iter().find(|item| !item.words.is_empty()).unwrap();
    assert_eq!((narrow.subject, narrow.class), (subject, Class::MustAsk));

    let text = write_classes(&classes);
    let written = core::str::from_utf8(&text).unwrap();
    assert!(written.lines().any(|line| line == r#"findings = "must-ask""#), "{written}");
    assert!(written.lines().any(|line| line == r#"class = "must-ask""#), "{written}");
    assert!(!written.contains("ask-away"), "{written}");
    assert_eq!(read_classes(&text).unwrap(), classes);
    assert_eq!(read_classes(written.replace("must-ask", "ask-away").as_bytes()).unwrap(), classes);
}

#[test]
fn project_combine_distinguishes_presence_and_defaults_each_omitted_method() {
    use temper_protocol_ways::{
        Combine::{Merge, Squash},
        ProjectCombine,
    };

    for (defaults, expected) in [
        (
            "[defaults]\ncombine = { main = 'squash', other = 'merge' }\n",
            Some(ProjectCombine { main: Squash, other: Merge }),
        ),
        ("[defaults.combine]\nmain = 'squash'\n", Some(ProjectCombine { main: Squash, other: Squash })),
        ("[defaults.combine]\nother = 'merge'\n", Some(ProjectCombine { main: Merge, other: Merge })),
        ("[defaults]\ncombine = {}\n", Some(ProjectCombine { main: Merge, other: Squash })),
        ("[defaults]\n", None),
    ] {
        let source = format!("offer = ['fast']\n{defaults}");
        assert_eq!(read_ways_toml(source.as_bytes()).expect("ways read").defaults.combine, expected, "{source}");
    }
}

#[test]
fn stock_ways_leave_project_combine_to_landing_settings() {
    assert_eq!(temper_protocol_ways::stock_defaults().0.combine, None);
}

#[test]
fn format_one_ways_can_add_the_stock_land() {
    const DIRECT: [&str; 2] = ["hand-it-over", "milestone"];
    let land = skein_scratch::paths::package().join("tests/ways/fixtures/land");
    let mut tree = tree(&[At::Listing(WAYS), At::Listing(CHARTERS)]);
    let frozen = frozen_root();
    for name in DIRECT {
        let path = format!("ways/{name}.toml");
        tree.file(&format!("{ROOT}/{path}"), &std::fs::read(frozen.join(path)).unwrap());
    }
    for name in ["goal", "implementer", "reviewer"] {
        let path = format!("charters/{name}.md");
        tree.file(&format!("{ROOT}/{path}"), &std::fs::read(frozen.join(path)).unwrap());
    }
    let chat = "charters/chat.md";
    tree.file(&format!("{ROOT}/{chat}"), &std::fs::read(frozen.join(chat)).unwrap());
    let offers = std::fs::read(land.join("ways.toml")).unwrap();
    let ways = read_ways_toml(&offers).expect("the expanded offer list reads");
    assert_eq!(ways.chat.executor, agent(b"chat"));
    assert_eq!(
        ways.offer.iter().map(AsRef::as_ref).collect::<Vec<_>>(),
        [b"land".as_slice(), b"hand-it-over", b"milestone"]
    );
    tree.file(OFFERS, &offers);
    tree.file(".temper/ways/land.toml", &std::fs::read(land.join("ways/land.toml")).unwrap());
    let (reading, _) = tree.read(FILE_BYTES);
    judge_ways(&reading);
    check_stock(&land, b"land");
}

fn stock_deployment() -> DeploymentCharters {
    let mut deployment = deployment();
    let mut offered = deployment.offered.into_vec();
    offered.push(CharterRoom {
        name: b"goal".as_slice().into(),
        bytes: Some(1024),
        parts: 1,
        wakes: WakeRoom::UNBOUNDED,
    });
    deployment.offered = offered.into();
    deployment
}

fn judge_ways(reading: &Reading) {
    judge_ways_with_warnings(reading, &[]);
}

fn judge_ways_with_warnings(reading: &Reading, warnings: &[Fault]) {
    let verdict = reading.judge(Home::Here, &stock_deployment(), &LANDING_BOUNDS, Some(reading));
    assert_eq!((verdict.method, verdict.ci, verdict.faults.as_ref(), verdict.more), (true, false, [].as_slice(), 0));
    assert_eq!(verdict.warnings.as_ref(), warnings);
}

fn check_stock(root: &Path, name: &[u8]) {
    let stock = stock_ways().iter().find(|stock| stock.name == name).expect("fixture names a stock way");
    let path = root.join("ways").join(format!("{}.toml", core::str::from_utf8(name).unwrap()));
    assert_eq!(std::fs::read(path).unwrap(), stock.text);
}
