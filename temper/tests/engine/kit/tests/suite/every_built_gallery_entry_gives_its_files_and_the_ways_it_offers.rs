//! Each built gallery entry, copied into a home, leaves its files in main and a ways page that offers the ways it
//! promises, every one drawn and none with a fault: a single way is offered alone, an entry that brings defaults
//! keeps the stock's land, change and milestone, and any other adds the goal's way.
//!
//! A port of `forge_routes/gallery.rs`'s `every_built_gallery_entry_reads_good`. The port drops the engine's home
//! read (its commit and revision rows) and the work-ways read's `default` mark: a person sees the ways page.
use temper_engine_kit::{built_gallery, deploy};

const WAYS: &[u8] = b".temper/ways.toml";

#[test]
fn every_built_gallery_entry_gives_its_files_and_the_ways_it_offers() {
    let entries = built_gallery();
    assert!(entries.len() > 5, "the gallery's built entries: {}", entries.len());
    for entry in entries {
        let name = entry.name.as_str();
        let mut d = deploy();
        d.add_gallery(&[name]);
        for (path, text) in &entry.files {
            let shown = String::from_utf8_lossy(path);
            assert_eq!(d.file(b"main", path).as_deref(), Some(text.as_slice()), "{name}: {shown} is in main");
        }
        if entry.is_way {
            let offer = format!("offer = [{name:?}]\n");
            assert_eq!(d.file(b"main", WAYS).as_deref(), Some(offer.as_bytes()), "{name}: its own offer");
        }
        let page = d.ways();
        let offered: Vec<_> = page.offered.iter().map(|way| String::from_utf8_lossy(&way.name).into_owned()).collect();
        let expected: &[&str] = if entry.is_way {
            &[name]
        } else if entry.brings_defaults {
            &["land", "change", "milestone"]
        } else {
            &["land", "change", "goal", "milestone"]
        };
        assert_eq!(offered, expected, "{name}: the ways it offers");
        assert!(page.offered.iter().all(|way| way.drawn && way.faults.is_empty()), "{name}: {:?}", page.offered);
        assert_eq!(page.own_ways, entry.is_way || entry.brings_defaults, "{name}: whose ways the page shows");
        d.close();
    }
}
