//! The gallery and browser bundle share the same stylesheets in order
//! (tools/repository-step/design.md, 3).

use skein_scratch::paths::workspace;
use std::{fs, path::Path};

#[test]
fn print_writes_every_page_and_the_bundle() {
    let mut expected = Vec::new();
    for path in temper_client_gallery_tool::STYLESHEETS {
        expected.push(Path::new(path).file_name().expect("stylesheet basename").to_str().expect("ASCII"));
    }
    let mut actual = Vec::new();
    let bundle = fs::read_to_string(workspace().join("temper/scripts/bundle.sh")).expect("browser bundle script");
    for line in bundle.lines() {
        let line = line.trim();
        if line == "else" {
            break;
        }
        if line.starts_with("--stylesheet ") {
            let (_, path) = line.split_once("$shell/").expect("shell stylesheet");
            actual.push(path.split('"').next().expect("basename"));
        }
    }
    assert_eq!(expected, actual);
}
