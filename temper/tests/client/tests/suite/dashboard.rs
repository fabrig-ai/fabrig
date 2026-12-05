//! Dashboard's Work tile (temper/docs/design/client/pages/home.md, 1.1, Its tiles).
use skein_ui::{Node, Role, Tree};
use temper_client_view::look;

pub(super) fn work_tile(tree: &Tree) -> &[Node] {
    let nodes = tree.nodes();
    let (at, tiles) = nodes
        .iter()
        .enumerate()
        .find(|(_, node)| node.styles.as_slice().contains(&look::HOME_TILES))
        .expect("Dashboard's tiles");
    let tiles = &nodes[at..at + usize::try_from(tiles.size).expect("tiles subtree size")];
    let (at, work) = tiles
        .iter()
        .enumerate()
        .find(|(_, node)| matches!(node.role, Role::Slot | Role::Paragraph) && node.name.as_deref() == Some(b"Work"))
        .expect("Dashboard's Work tile");
    &tiles[at..at + usize::try_from(work.size).expect("Work tile subtree size")]
}
