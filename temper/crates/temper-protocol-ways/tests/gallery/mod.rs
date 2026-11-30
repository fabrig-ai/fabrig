//! The gallery's inventory and file forms (temper/docs/design/protocol/way-gallery.md, 2 and 5).
extern crate alloc;

use alloc::collections::BTreeSet;
use jig_domain_people::settings::is_name;
use settings_form::{Limits, file};
use temper_protocol_ways::{
    AgentCharter, Executor, GalleryKind, gallery, read_grant, read_way, read_ways_toml, stock_ways,
};

#[test]
fn gallery_has_ordered_unique_names_and_complete_entries() {
    use GalleryKind::{Defaults, Floor, Grant, Way};
    // The public order, availability and paths (way-gallery.md, 2).
    type Entry = (&'static str, GalleryKind, Option<&'static str>, &'static [&'static str]);
    const EXPECTED: &[Entry] = &[
        ("pair", Way, Some("a pair's own copy and its Land this"), &[]),
        ("hand-it-over", Way, None, &[".temper/ways/hand-it-over.toml"]),
        ("milestone", Way, None, &[".temper/ways/milestone.toml"]),
        ("owner-approved-milestone", Way, None, &[".temper/ways/owner-approved-milestone.toml"]),
        (
            "docs-fast-lane",
            Defaults,
            None,
            &[".temper/ways.toml", ".temper/ways/hand-it-over.toml", ".temper/ways/milestone.toml", "settings.json"],
        ),
        ("sensitive-paths", Floor, None, &["settings.json"]),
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
fn built_gallery_entries_use_the_stock_texts_for_stock_ways() {
    for stock in stock_ways() {
        let entry = gallery().iter().find(|entry| entry.name == stock.name).expect("stock way in gallery");
        if stock.name == b"pair" {
            assert!(entry.needs.is_some() && entry.files.is_empty(), "Pair is stock, not a built gallery entry");
            continue;
        }
        let file = entry.files.first().expect("stock way file");
        let name = str::from_utf8(stock.name).expect("stock name is UTF-8");
        assert_eq!(file.text, stock.text, "stock way {name}");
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
fn one_landing_milestone_file_matches_the_draft_byte_for_byte() {
    let draft = include_str!("../../../../docs/design/draft/ways-gallery.md");
    let (_, section) = draft.split_once("### 2.6 One-landing milestone\n").expect("section 2.6");
    let (_, example) = section.split_once("```toml\n").expect("the way's TOML block");
    let (text, _) = example.split_once("```").expect("the end of the block");
    let entry = gallery().iter().find(|entry| entry.name == b"one-landing-milestone").expect("gallery entry");
    assert_eq!(entry.files.first().expect("built way file").text, text.as_bytes());
}

#[test]
fn gallery_settings_files_decode_as_settings_apply_files() {
    let limits = Limits::standard();
    for entry in gallery() {
        for file in entry.files {
            if file.path == b"settings.json" {
                file::decode(file.text, &limits).unwrap_or_else(|why| {
                    let name = str::from_utf8(entry.name).expect("gallery name is UTF-8");
                    let fault = str::from_utf8(&why).expect("decoder fault is UTF-8");
                    panic!("{name}: {fault}")
                });
            }
        }
    }
}
