use super::*;
use temper_protocol_reaches::{Class, Kind, Subject};
use temper_protocol_temper_dir::{
    AgentCharter, Approval, Command, Executor, Freshness, Landing, Questions, read_ways_toml, stock_ways,
};

mod faults;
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

#[test]
fn frozen_ways_fixture_reads_and_judges_the_project_defaults() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/formats/ways/1");
    let mut tree = Tree::default();
    load_fixture(&mut tree, ROOT, &root);
    let (reading, _) = tree.read(FILE_BYTES);
    let mut deployment = deployment();
    let mut offered = deployment.offered.into_vec();
    offered.push(CharterRoom { name: b"goal".as_slice().into(), bytes: Some(1024), parts: 1 });
    offered.push(CharterRoom { name: b"pair".as_slice().into(), bytes: Some(1024), parts: 1 });
    deployment.offered = offered.into();
    assert_eq!(reading.judge(Home::Here, &deployment), Verdict { method: true, faults: Box::new([]), more: 0 });
    let fixture = std::fs::read(root.join("ways.toml")).unwrap();
    let ways = read_ways_toml(&fixture).expect("the fixture reads standalone too");
    let names =
        [Box::from(b"hand-it-over".as_slice()), Box::from(b"milestone".as_slice()), Box::from(b"pair".as_slice())];
    assert_eq!(ways.offer.as_ref(), names);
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
    for stock in stock_ways() {
        let path = root.join("ways").join(format!("{}.toml", core::str::from_utf8(stock.name).unwrap()));
        assert_eq!(std::fs::read(path).unwrap(), stock.text);
    }
}
