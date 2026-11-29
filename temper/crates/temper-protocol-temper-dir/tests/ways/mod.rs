use super::*;
use temper_protocol_reaches::{Class, Kind, Subject};
use temper_protocol_temper_dir::{
    AgentCharter, Approval, Command, Executor, Freshness, Landing, Questions, STOCK_LAND, read_ways_toml, stock_ways,
};

mod faults;
mod gallery;
mod models;

const WAY: &str = ".temper/ways/fast.toml";
pub(super) const BASE: &str =
    "headline = 'Fast'\nstart = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\n";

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
    skein_scratch::paths::tree().join("docs/examples/formats/ways/1")
}

#[test]
fn frozen_ways_fixture_reads_and_judges_the_project_defaults() {
    let root = frozen_root();
    let mut tree = Tree::default();
    load_fixture(&mut tree, ROOT, &root);
    let (reading, _) = tree.read(FILE_BYTES);
    judge_ways(&reading, false);
    let fixture = std::fs::read(root.join("ways.toml")).unwrap();
    let ways = read_ways_toml(&fixture).expect("the fixture reads standalone too");
    let names = [Box::from(b"hand-it-over".as_slice()), Box::from(b"milestone".as_slice())];
    assert_eq!(ways.offer.as_ref(), [&[Box::from(b"land".as_slice())], names.as_slice()].concat());
    assert_eq!(ways.chat.executor, agent(b"chat"));
    assert_eq!(ways.default.as_ref(), [(Command::Change, names[0].clone()), (Command::Milestone, names[1].clone())]);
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
    assert_eq!(ways.defaults.questions, Some(Questions::Up));
    assert_eq!(ways.defaults.reaches.unwrap().class_of(Subject::Kind(Kind::Tests)), Class::AskAway);
    let set = &ways.defaults.sets[0];
    assert_eq!(set.name.as_ref(), b"public");
    assert_eq!(set.patterns.as_ref(), [Box::from(b"src/public/**".as_slice())]);
    let rule = &ways.defaults.rules[0];
    assert_eq!(rule.sets.as_ref(), core::slice::from_ref(&set.name));
    assert_eq!((rule.ci, rule.up_to_date, &rule.approvals), (Some(true), None, &None));
    assert_eq!(rule.gates.as_deref().unwrap(), [Box::from(b"review".as_slice())]);
    assert_eq!(ways.tasks[0].executor, agent(b"reviewer"));
    for name in &ways.offer {
        check_stock(&root, name);
    }
}

#[test]
fn format_one_ways_can_add_the_stock_pair() {
    let pair = skein_scratch::paths::package().join("tests/ways/fixtures/pair");
    let mut tree = Tree::default();
    load_fixture(&mut tree, ROOT, &frozen_root());
    let offers = std::fs::read(pair.join("ways.toml")).unwrap();
    let names = read_ways_toml(&offers).expect("the expanded offer list reads").offer;
    assert_eq!(
        names.as_ref(),
        [Box::from(b"hand-it-over".as_slice()), Box::from(b"milestone".as_slice()), Box::from(b"pair".as_slice())]
    );
    tree.replace_file(OFFERS, &offers);
    tree.file(PAIR, &std::fs::read(pair.join("ways/pair.toml")).unwrap());
    tree.file(CHARTER, &std::fs::read(pair.join("charters/pair.md")).unwrap());
    let (reading, _) = tree.read(FILE_BYTES);
    judge_ways(&reading, true);
    check_stock(&pair, b"pair");
}

fn stock_deployment() -> DeploymentCharters {
    let mut deployment = deployment();
    let mut offered = deployment.offered.into_vec();
    offered.push(CharterRoom { name: b"goal".as_slice().into(), bytes: Some(1024), parts: 1 });
    deployment.offered = offered.into();
    deployment
}

fn judge_ways(reading: &Reading, pair: bool) {
    let mut deployment = stock_deployment();
    if pair {
        let mut offered = deployment.offered.into_vec();
        offered.push(CharterRoom { name: b"pair".as_slice().into(), bytes: Some(1024), parts: 1 });
        deployment.offered = offered.into();
    }
    assert_eq!(reading.judge(Home::Here, &deployment), Verdict { method: true, faults: Box::new([]), more: 0 });
}

fn check_stock(root: &Path, name: &[u8]) {
    let stock = [&STOCK_LAND]
        .into_iter()
        .chain(stock_ways())
        .find(|stock| stock.name == name)
        .expect("fixture names a stock way");
    let path = root.join("ways").join(format!("{}.toml", core::str::from_utf8(name).unwrap()));
    assert_eq!(std::fs::read(path).unwrap(), stock.text);
}
