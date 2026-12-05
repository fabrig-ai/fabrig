//! The shared list of a gallery way's files and the refusals to give one.
use temper_protocol_ways::{GalleryKind, NoWayCopy, charter_names, gallery, read_way, way_copy};

const CTL_HELP: &[u8] = b"temper help way-gallery";

#[test]
fn every_built_way_gives_its_files_and_only_unsupplied_charter_names_in_order() {
    for entry in gallery().iter().filter(|entry| entry.kind == GalleryKind::Way && entry.needs.is_none()) {
        let copy = way_copy(entry.name).expect("every built gallery way can be copied");
        let name = str::from_utf8(entry.name).expect("gallery names are UTF-8");
        assert_eq!(copy.entry, entry);
        let (file, supplied) = copy.entry.files.split_first().expect("the way's file comes first");
        assert_eq!(file.path, format!(".temper/ways/{name}.toml").as_bytes());

        let way = read_way(entry.name, file.text).expect("the gallery's way reads");
        let names = charter_names(&way);
        let not_supplied = names.iter().filter(|charter| {
            let name = str::from_utf8(charter).expect("charter names are UTF-8");
            let path = format!(".temper/charters/{name}.md");
            supplied.iter().all(|file| file.path != path.as_bytes())
        });
        assert!(copy.charters.iter().eq(not_supplied), "{name}: incorrect deployment charters {:?}", copy.charters);
    }
}

#[test]
fn unknown_name_lists_only_built_ways_in_gallery_order() {
    let refusal = way_copy(b"fast").expect_err("fast is not in the gallery");
    assert_eq!(refusal, NoWayCopy::Unknown);
    let names: Box<[_]> = gallery()
        .iter()
        .filter(|entry| entry.kind == GalleryKind::Way && entry.needs.is_none())
        .map(|entry| str::from_utf8(entry.name).expect("gallery names are UTF-8"))
        .collect();
    let expected = format!("the gallery has no way named fast; its ways: {}", names.join(", "));
    assert_eq!(refusal.words(b"fast", CTL_HELP).as_ref(), expected.as_bytes());
}

#[test]
fn non_ways_name_their_kind_and_use_the_callers_help() {
    let fast_lane = way_copy(b"docs-fast-lane").expect_err("the fast lane is a default");
    assert_eq!(fast_lane, NoWayCopy::NotAWay { kind: GalleryKind::Defaults });
    assert_eq!(
        fast_lane.words(b"docs-fast-lane", CTL_HELP).as_ref(),
        b"docs-fast-lane is a default of ways.toml, not a way; temper help way-gallery shows its files",
    );
    let triage = way_copy(b"standing-triage").expect_err("standing triage is a grant");
    assert_eq!(triage, NoWayCopy::NotAWay { kind: GalleryKind::Grant });
    assert_eq!(
        triage.words(b"standing-triage", b"read_docs way-gallery").as_ref(),
        b"standing-triage is a standing role's grant, not a way; read_docs way-gallery shows its files",
    );
}

#[test]
fn held_refusal_names_what_the_way_needs() {
    let refusal = NoWayCopy::Held { needs: b"NEEDS" };
    assert_eq!(refusal.words(b"hotfix", CTL_HELP).as_ref(), b"way hotfix isn't in this build: it needs NEEDS",);
}
