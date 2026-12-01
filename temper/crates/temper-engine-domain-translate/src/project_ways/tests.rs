use super::{way_row, ways};
use temper_engine_domain_forge::{CopyExitKind, CopyExitTake};
use temper_protocol_ways::{Way, gallery, read_way, stock_ways_toml};

fn fixture(name: &[u8]) -> Way {
    for entry in gallery() {
        if entry.name == name {
            let [file] = entry.files else { panic!("one way file") };
            return read_way(name, file.text).expect("the shipped way reads");
        }
    }
    panic!("missing gallery way")
}

fn inputs() -> ways::Inputs {
    ways::Inputs {
        branch: b"main".as_slice().into(),
        repository: None,
        rules: Box::default(),
        sets: Box::default(),
        start: ways::Start::Chat,
        producer: 1,
        reviewer: 2,
        by: temper_engine_domain_forge_change::Way::Turn,
        roles: Box::default(),
        agents: Box::default(),
        card_charters: ways::CardCharters::empty(),
    }
}

#[test]
fn a_way_row_describes_its_exit_and_derives_its_path() {
    use CopyExitTake::{Diff, Documents, Words};

    let defaults = stock_ways_toml();
    for (name, exit, takes) in [
        (b"land".as_slice(), Some(CopyExitKind::Landing), [Diff].as_slice()),
        (b"hand-it-over", Some(CopyExitKind::Delegate), [Words, Documents].as_slice()),
        (b"careful-newcomer", None, [].as_slice()),
    ] {
        let way = fixture(name);
        let mut inputs = inputs();
        let row = way_row(&way, &defaults, None, &[], &inputs);
        assert_eq!((row.name, row.headline, row.line), (way.name.clone(), way.headline.clone(), way.line.clone()));
        assert_eq!((row.exit, row.takes.as_ref()), (exit, takes));
        assert!(row.faults.is_empty());
        let start = ways::candidate_start(&way, &defaults, None, &[]).expect("a start that lands");
        inputs.start = ways::Start::Way(Box::new(start));
        assert_eq!(row.path, Some(ways::derive(&inputs)));
    }
}

#[test]
fn an_agent_start_without_a_landing_has_no_path() {
    let mut way = fixture(b"hand-it-over");
    // Use the stock agent recipe as the start. It produces but delegates no change.
    way.start = b"build".as_slice().into();
    way.takes = Box::default();
    let row = way_row(&way, &stock_ways_toml(), None, &[], &inputs());
    assert!(row.path.is_none());
    assert!(row.faults.is_empty());
}
