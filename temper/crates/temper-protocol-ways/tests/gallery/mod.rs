//! The gallery's inventory, reference page and file forms (temper/docs/design/protocol/way-gallery.md, 2, 3 and 5).
extern crate alloc;

use alloc::collections::BTreeSet;
use jig_domain_contract::recipes::is_name;
use skein_lib::Writer;
use temper_protocol_temper_dir::{LANDING_TOML, read_landing_file};
use temper_protocol_ways::{
    AgentCharter, Executor, GalleryKind, gallery, gallery_reference, read_grant, read_way, read_ways_toml, stock_ways,
};

mod copy;

#[test]
fn gallery_has_ordered_unique_names_and_complete_entries() {
    use GalleryKind::{Defaults, Grant, Way};
    // The public order, availability and paths (way-gallery.md, 2).
    type Entry = (&'static str, GalleryKind, Option<&'static str>, &'static [&'static str]);
    const EXPECTED: &[Entry] = &[
        ("land", Way, None, &[".temper/ways/land.toml"]),
        ("change", Way, None, &[".temper/ways/change.toml"]),
        ("goal", Way, None, &[".temper/ways/goal.toml"]),
        ("milestone", Way, None, &[".temper/ways/milestone.toml"]),
        ("owner-approved-milestone", Way, None, &[".temper/ways/owner-approved-milestone.toml"]),
        (
            "docs-fast-lane",
            Defaults,
            None,
            &[".temper/ways.toml", ".temper/ways/change.toml", ".temper/ways/milestone.toml", ".temper/landing.toml"],
        ),
        (
            "sensitive-paths",
            Defaults,
            None,
            &[".temper/ways.toml", ".temper/ways/change.toml", ".temper/ways/milestone.toml"],
        ),
        (
            "second-opinion",
            Way,
            None,
            &[".temper/ways/second-opinion.toml", ".temper/charters/data-safety-reviewer.md"],
        ),
        ("hotfix", Way, None, &[".temper/ways/hotfix.toml"]),
        ("night-batch", Way, None, &[".temper/ways/night-batch.toml"]),
        ("careful-newcomer", Way, None, &[".temper/ways/careful-newcomer.toml"]),
        ("standing-triage", Grant, None, &["grant"]),
        ("one-landing-milestone", Way, None, &[".temper/ways/one-landing-milestone.toml"]),
    ];
    let mut names = BTreeSet::new();
    assert_eq!(gallery().len(), EXPECTED.len());
    for (entry, &(name, kind, needs, paths)) in gallery().iter().zip(EXPECTED) {
        assert!(is_name(entry.name), "gallery entry {name} has an invalid name");
        assert!(names.insert(entry.name), "duplicate gallery name {name}");
        assert_eq!(entry.name, name.as_bytes());
        assert_eq!(entry.kind, kind, "{name}");
        assert_eq!(entry.needs, needs.map(str::as_bytes), "{name}");
        assert!(entry.files.iter().map(|file| file.path).eq(paths.iter().map(|path| path.as_bytes())), "{name}: paths");
    }
}

#[test]
fn the_page_shows_every_stock_way_as_built() {
    let mut measured = Writer::measure(usize::MAX);
    gallery_reference(&mut measured).expect("measure the gallery reference");
    let mut out = Writer::new(measured.written());
    gallery_reference(&mut out).expect("the gallery reference fits its measured length");
    let bytes = out.finish();
    let page = str::from_utf8(&bytes).expect("the gallery reference is UTF-8");

    for stock in stock_ways() {
        let name = str::from_utf8(stock.name).expect("stock name is UTF-8");
        let entry = gallery().iter().find(|entry| entry.name == stock.name).expect("stock way in the gallery");
        assert_eq!(entry.kind, GalleryKind::Way, "{name}");
        assert_eq!(entry.needs, None, "{name}: stock way is held");
        let file = entry.files.first().expect("stock way file");
        assert_eq!(file.path, format!(".temper/ways/{name}.toml").as_bytes(), "{name}: stock way path");
        assert_eq!(file.text, stock.text, "{name}: stock way text");

        let (_, section) = page
            .split("\n## ")
            .skip(1)
            .filter_map(|section| section.split_once('\n'))
            .find(|(heading, _)| *heading == name)
            .expect("stock way section in the gallery reference");
        assert!(!section.contains("This build doesn't hold it"), "{name}: reference says the stock way is held");
        let copy = format!("temper ctl DIR way copy {name}");
        assert!(section.lines().any(|line| line == copy), "{name}: reference is missing the way copy line");
    }
}

#[test]
fn gallery_way_files_and_grant_read_without_faults() {
    for entry in gallery() {
        for file in entry.files {
            if let Some(name) = file.path.strip_prefix(b".temper/ways/").and_then(|path| path.strip_suffix(b".toml")) {
                let way = read_way(name, file.text).expect("gallery way reads");
                if name == b"one-landing-milestone" {
                    let charters: BTreeSet<_> = way
                        .tasks
                        .iter()
                        .filter_map(|recipe| match &recipe.executor {
                            Executor::Agent { charter: AgentCharter::Named(name), .. } => Some(name.as_ref()),
                            Executor::Agent { .. } | Executor::Change | Executor::Gathering | Executor::Person => None,
                        })
                        .collect();
                    assert_eq!(charters, BTreeSet::from([b"goal".as_slice(), b"implementer", b"reviewer"]));
                }
            } else if file.path == b".temper/ways.toml" {
                read_ways_toml(file.text).expect("gallery defaults read");
            } else if file.path == b"grant" {
                read_grant(file.text).expect("gallery grant reads").expect("grant file contains a grant");
            }
        }
    }
}

#[test]
fn gallery_landing_files_read_one_rule_without_ci() {
    for entry in gallery() {
        for file in entry.files.iter().filter(|file| file.path == LANDING_TOML) {
            let name = str::from_utf8(entry.name).expect("gallery name is UTF-8");
            let landing = read_landing_file(file.text).unwrap_or_else(|faults| panic!("{name}: {faults:?}"));
            let [rule] = landing.rules.as_ref() else { panic!("{name}: expected one landing rule") };
            assert!(!rule.rule.ci, "{name}: the floor leaves CI to the way");
            assert!(rule.rule.up_to_date, "{name}: the floor still requires updates");
        }
    }
}

#[test]
fn sensitive_paths_asks_when_away_and_requires_two_owners() {
    let entry = gallery().iter().find(|entry| entry.name == b"sensitive-paths").expect("gallery example");
    let file = entry.files.iter().find(|file| file.path == b".temper/ways.toml").expect("defaults file");
    let defaults = read_ways_toml(file.text).expect("sensitive paths defaults read").defaults;
    let [set] = defaults.sets.as_ref() else { panic!("one path set") };
    assert_eq!(set.name.as_ref(), b"auth");
    assert!(set.patterns.iter().map(AsRef::as_ref).eq([b"auth/**".as_slice(), b".temper/hooks/**"]));
    assert_eq!(set.reaches, Some(temper_protocol_reaches::Class::MustAsk));
    let [rule] = defaults.rules.as_ref() else { panic!("one path rule") };
    assert_eq!(rule.sets.len(), 1);
    assert_eq!(rule.sets[0], set.name);
    let [approval] = rule.approvals.as_deref().expect("approval required") else { panic!("one approval role") };
    assert_eq!((approval.role, approval.people), (0, 2));
}
