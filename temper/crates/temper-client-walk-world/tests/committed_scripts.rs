//! Check committed journey scripts without starting a world (tools/repository-step/design.md, 3).

use skein_scratch::paths::workspace;
use std::fs;
use temper_client_walk_lines::walk::{self, Roots};
use temper_fake::llm::ScriptJoin;
use temper_playground::stories;

#[test]
fn moved_journeys_read_and_join_their_scripts_without_a_world() {
    let root = workspace();
    let document = stories::A.llm;
    let client = root.join("temper/docs/design/client");
    let roots = Roots { web: client.join("web/journeys"), tui: client.join("tui/journeys") };
    let mut checked = false;
    for root in [&roots.web, &roots.tui] {
        let mut directories = fs::read_dir(root)
            .unwrap_or_else(|why| panic!("{}: {why}", root.display()))
            .map(|entry| entry.expect("journey directory entry").path())
            .collect::<Vec<_>>();
        directories.sort();
        for directory in directories {
            if !directory.is_dir() {
                continue;
            }
            let name = directory.file_name().expect("journey name").to_str().expect("UTF-8 journey name");
            if !walk::moved(&directory).unwrap_or_else(|why| panic!("{name}: {why}")) {
                continue;
            }
            // A scriptless journey adds nothing to the join. Walk each chain through
            // its last script source, leaving scriptless walks to the walk checks.
            if !directory.join("scripts.json").try_exists().unwrap_or_else(|why| panic!("{name}: {why}")) {
                continue;
            }
            let chain = walk::read(&roots, name).unwrap_or_else(|why| panic!("{name}: {why:?}"));
            checked = true;
            let mut joined = ScriptJoin::empty();
            for journey in &chain.chain {
                if let Some(scripts) = &journey.scripts {
                    joined
                        .push(document, scripts)
                        .unwrap_or_else(|why| panic!("{name}: {} scripts.json: {why:?}", journey.name));
                }
            }
        }
    }
    assert!(checked, "there are committed script sources to check");
}
