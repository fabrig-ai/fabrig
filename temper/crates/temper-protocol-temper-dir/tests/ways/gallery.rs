//! Repository judgement over the shipped gallery files (temper/docs/design/protocol/way-gallery.md, 5).
use super::*;
use alloc::collections::BTreeSet;
use temper_protocol_ways::{GalleryEntry, GalleryKind, STOCK_LAND, gallery, lands_first, read_way};

fn stock_charter(name: &[u8]) -> Option<&'static [u8]> {
    match name {
        b"implementer" => Some(include_bytes!("../../formats/ways/1/charters/implementer.md")),
        b"reviewer" => Some(include_bytes!("../../formats/ways/1/charters/reviewer.md")),
        b"goal" => Some(include_bytes!("../../formats/ways/1/charters/goal.md")),
        _ => None,
    }
}

fn gallery_tree(entry: &GalleryEntry) -> Tree {
    let mut tree = Tree::default();
    if !entry.files.iter().any(|file| file.path.starts_with(b".temper/")) {
        return tree;
    }
    tree.dir(WAYS);
    tree.dir(CHARTERS);
    let mut offers = false;
    let mut needs_land = false;
    let mut stock = BTreeSet::new();
    for file in entry.files {
        let path = str::from_utf8(file.path).expect("gallery paths are UTF-8");
        if !path.starts_with(".temper/") {
            continue;
        }
        tree.file(path, file.text);
        offers |= path == OFFERS;
        if let Some(name) = path.strip_prefix(".temper/ways/").and_then(|path| path.strip_suffix(".toml")) {
            let way = read_way(name.as_bytes(), file.text).expect("gallery way supplies charter names");
            needs_land |= lands_first(&way);
            for recipe in way.tasks {
                if let Executor::Agent { charter: AgentCharter::Named(charter), .. } = recipe.executor
                    && stock_charter(&charter).is_some()
                {
                    stock.insert(charter);
                }
            }
        }
    }
    if entry.kind == GalleryKind::Way && !offers {
        let name = str::from_utf8(entry.name).expect("gallery names are UTF-8");
        // A standalone way is installed as `way copy` installs it.
        let prefix = if needs_land {
            tree.file(".temper/ways/land.toml", STOCK_LAND.text);
            "\"land\", "
        } else {
            ""
        };
        tree.file(OFFERS, format!("offer = [{prefix}\"{name}\"]\n").as_bytes());
    }
    for charter in stock {
        let name = str::from_utf8(&charter).expect("stock charter names are UTF-8");
        tree.file(&format!("{CHARTERS}/{name}.md"), stock_charter(&charter).expect("stock charter words"));
    }
    tree
}

#[test]
fn built_gallery_entries_judge_as_their_projects_tree() {
    let deployment = stock_deployment();
    for entry in gallery().iter().filter(|entry| entry.needs.is_none()) {
        let (reading, _) = gallery_tree(entry).read(FILE_BYTES);
        let verdict = reading.judge(Home::Here, &deployment, &LANDING_BOUNDS, Some(&reading));
        let own_method = matches!(entry.kind, GalleryKind::Way | GalleryKind::Defaults);
        assert_eq!(
            (verdict.method, verdict.faults.iter().map(shown).collect::<Vec<_>>(), verdict.more),
            (own_method, Vec::new(), 0),
            "{}",
            str::from_utf8(entry.name).expect("gallery names are UTF-8")
        );
    }
}
