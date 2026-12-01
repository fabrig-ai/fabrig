//! Checks of both committed journeys roots (tools/repository-step/design.md, 3).

use skein_scratch::paths::workspace;
use std::path::{Component, Path};
use temper_client_walk_lines::{
    layout::{TUI, WEB, committed},
    print::STYLESHEETS,
};

#[test]
fn the_overlay_is_empty() {
    let empty = committed::overlay_is_empty(&workspace().join(WEB)).expect("committed overlay.css");
    assert!(empty, "overlay.css holds a request: move its rules into temper.css or task-pages.css, and empty it");
}

#[test]
fn every_journey_has_its_description() {
    committed::descriptions(&workspace().join(WEB)).expect("committed journey descriptions");
}

#[test]
fn the_tui_overlay_is_empty() {
    let empty = committed::overlay_is_empty(&workspace().join(TUI)).expect("committed TUI overlay.css");
    assert!(empty, "{}", committed::TUI_OVERLAY_REQUEST);
}

#[test]
fn every_tui_journey_has_its_description() {
    committed::descriptions(&workspace().join(TUI)).expect("committed TUI journey descriptions");
}

#[test]
fn the_stylesheets_resolve_in_the_checkout() {
    let journey = workspace().join(WEB).join("example");
    for stylesheet in &STYLESHEETS[1..3] {
        // Neither the journeys root nor a journey need exist before the first print.
        let mut path = journey.clone();
        for component in Path::new(stylesheet).components() {
            if component == Component::ParentDir {
                assert!(path.pop(), "stylesheet stays in the checkout");
            } else {
                path.push(component);
            }
        }
        assert!(path.is_file(), "stylesheet exists: {}", path.display());
    }
}
