//! The ways preview names the model parts a start would drop, before any work starts.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary tests build named fixtures and compare texts"
)]

use super::recipe_choice::{ALT, FIRST, Fixture, catalogue};
use jig_domain_core_vocabulary::{ComposedCharter, ProjectCharter, ProjectCharters};
use temper_engine_domain_forge_vocabulary::{DotTemperFile, DotTemperRevision};
use temper_engine_domain_ways::work::WorkWaysState;
use temper_engine_domain_ways::work::offers::{Catalog, offerings};
use temper_protocol_temper_dir::read_ways_toml;

const OFFERS: &[u8] = b"offer = ['give', 'clean']
[defaults.gates]
base = ['review']
[tasks.review]
executor = { agent = 'review', model = 'alt' }
contract = 'verdict'
";
const GIVE: &[u8] = b"headline = 'Give it'
start = 'change'
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
[tasks.build]
executor = { agent = 'careful', model = 'no-such' }
contract = 'change'
[tasks.check]
executor = { agent = { instructions = ['review'] }, settings = 'builder', model = 'alt', effort = 'absurd', speed = 'warp' }
";
const CLEAN: &[u8] = b"headline = 'Get it done'
start = 'build'
[tasks.build]
executor = { agent = 'careful', model = 'alt' }
";

fn file(name: &str, bytes: &[u8]) -> DotTemperFile {
    DotTemperFile { path: format!(".temper/ways/{name}.toml").into_bytes().into(), bytes: bytes.into() }
}

fn charter(name: &str, settings: &str) -> ProjectCharter {
    ProjectCharter {
        name: name.as_bytes().into(),
        settings: settings.as_bytes().into(),
        instructions: Box::default(),
        parts: Box::default(),
        runs: None,
    }
}

#[test]
fn a_ways_preview_names_each_ways_dropped_model_parts_and_the_gates_apart() {
    // The `builder` charter offers `first` and `alt`; the `reviewer` charter offers `first` alone.
    let mut fixture = Fixture::with_catalogue(catalogue(), false, FIRST, Some(ALT));
    let mut reviewer = jig_test_profile::config(1).core.defaults.charters[0].clone();
    reviewer.number = 2;
    reviewer.name = Some(b"reviewer".as_slice().into());
    reviewer.policy.model = fixture.catalogue[usize::from(FIRST)].clone();
    reviewer.policy.alternatives = Box::default();
    fixture.charters.push(&reviewer);
    let set = ProjectCharters {
        project: 1,
        revision: 1,
        source: Box::default(),
        charters: Box::new([charter("careful", "builder"), charter("review", "reviewer")]),
        composed: Box::new([ComposedCharter {
            way: b"give".as_slice().into(),
            recipe: b"check".as_slice().into(),
            settings: b"builder".as_slice().into(),
            instructions: Box::default(),
            parts: Box::default(),
        }]),
    };
    let row = DotTemperRevision {
        project: 1,
        method: true,
        delivery_hook: false,
        number: 4,
        home: skein_forge::api::Repository { forge: 1, repository: 1 },
        commit: None,
        files: Box::new([file("give", GIVE), file("clean", CLEAN)]),
        roles: Box::default(),
        observed: 0,
        refused: None,
    };
    let ways = Box::new(read_ways_toml(OFFERS).expect("valid catalogue"));
    let catalog = Catalog::Own { ways, row: &row, source: b"org/repo at 123".as_slice().into() };
    let read = offerings(Ok(catalog), None, 1024, Some(&set), fixture.charters.view(), &fixture.catalogue);

    assert!(matches!(read.state, WorkWaysState::Own { revision: 4, .. }), "{:?}", read.state);
    let names: Vec<&[u8]> = read.offered.iter().map(|way| way.name.as_ref()).collect();
    assert_eq!(names, [b"give".as_slice(), b"clean"]);
    let lines =
        |lines: &[Box<[u8]>]| lines.iter().map(|line| String::from_utf8(line.to_vec()).unwrap()).collect::<Vec<_>>();
    assert_eq!(
        lines(&read.offered[0].ignored),
        [
            "build: model no-such: the deployment holds no such model",
            "check: effort absurd: model alt declares no such effort; speed warp: model alt declares no such speed",
        ]
    );
    assert!(read.offered[1].ignored.is_empty(), "a way whose models the charter offers drops nothing");
    assert_eq!(lines(&read.ignored), ["review: model alt: charter reviewer's settings offer no such model"]);
}
