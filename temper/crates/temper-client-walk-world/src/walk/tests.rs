use super::*;
use skein_ui::{Builder, Limits, View};
use temper_client_walk_lines::walk::{self, Roots};

#[test]
fn a_sample_moved_chain_joins_its_scripts_root_first() {
    let sample = skein_scratch::paths::package().join("tests/fixtures/moved");
    let roots = Roots { web: sample.join("web"), tui: sample.join("tui") };
    assert!(walk::moved(&roots.tui.join("child")).expect("read the sample header"));
    let chain = walk::read(&roots, "child").expect("read the sample chain");
    let joined = joined_scripts(&chain).expect("join the sample scripts").expect("the chain has scripts");
    let scripts: serde_json::Value = serde_json::from_slice(&joined).expect("joined scripts JSON");
    assert_eq!(
        scripts["cued"],
        serde_json::json!([
            {"cue": "Sample parent", "turns": ["First reply"]},
            {"cue": "Sample child", "turns": ["Second reply"]}
        ])
    );
}

#[test]
fn chat_files_uploads_reads_and_saves_the_older_file_without_moving_the_diff() {
    use std::fs;
    use temper_client_domain::Given;
    use temper_client_walk_lines::layout::{TUI, WEB};

    let scratch = skein_scratch::Scratch::new("chat-files-walk");
    let roots = Roots { web: scratch.path().join(WEB), tui: scratch.path().join(TUI) };
    // Run the source, not a reconstruction of its key sequence or its model.
    // There are no generated pages (or writable source paths) in the fixture.
    let checkout = skein_scratch::paths::workspace();
    for (root, directory, source) in [
        (WEB, "project-landing", "walk"),
        (TUI, chat_files::JOURNEY, "walk"),
        (TUI, chat_files::JOURNEY, "scripts.json"),
    ] {
        let path = std::path::Path::new(root).join(directory);
        fs::create_dir_all(scratch.path().join(&path)).expect("fixture directory");
        fs::copy(checkout.join(&path).join(source), scratch.path().join(path).join(source)).expect("fixture source");
    }
    let chain = walk::read(&roots, chat_files::JOURNEY).expect("chat-files chain");
    let (Marks::Tui(marks), mut page) = run(&chain).expect("walk chat files") else { panic!("terminal marks") };
    let terminal = page.tui().expect("terminal at world end");
    assert!(matches!(terminal.startup_file(b"orchard-report.txt"), Given::Whole { bytes, .. }
        if bytes.as_ref() == b"Orchard report\nTicket: violet-73\nCrates: 14\n"));
    assert!(matches!(terminal.startup_file(b"orchard-summary.txt"), Given::Unread { .. }));

    let texts = marks.iter().map(|mark| String::from_utf8_lossy(&mark.frame.text()).into_owned()).collect::<Vec<_>>();
    let [_, refused, ready, handed, top, scrolled, files, saved, returned] = texts.as_slice() else {
        panic!("expected the nine journey marks, got {}", texts.len());
    };
    assert!(refused.contains("Relative to: /chat-files") && refused.contains("Not attached: orchard note.tx"));
    assert!(ready.contains("orchard note.txt · 40 bytes") && ready.contains("Use this note for the report."));
    assert!(handed.contains("File sent: orchard note.txt") && handed.contains("Report prepared for ticket violet-73."));
    assert!(files.contains("❯ #2  orchard-summary.txt") && files.contains("#1  orchard-report.txt"), "{files}");
    assert!(
        saved.contains("❯ #1  orchard-report.txt") && saved.contains("Saved: /chat-files/orchard-report.txt"),
        "{saved}"
    );

    let before = diff_rows(scrolled);
    assert_ne!(before, diff_rows(top), "the diff was scrolled");
    assert_eq!(before.first(), Some(&"+ 13: Weigh the plum baskets"));
    // The save notice takes one row at the foot, not a row at the scroll origin.
    assert!(returned.contains("Saved: /chat-files/orchard-report.txt"), "{returned}");
    let shared = before.strip_suffix(&["+ 32: Confirm the truck tally"]).expect("scrolled diff before the notice");
    assert_eq!(diff_rows(returned), shared, "Esc returns to the same visible diff segment");
}

fn diff_rows(frame: &str) -> Vec<&str> {
    frame
        .lines()
        .filter_map(|row| row.split_once('│'))
        .map(|(_, diff)| diff.trim())
        .filter(|row| row.starts_with("+ "))
        .collect()
}

const LIMITS: Limits = Limits { nodes: 8, depth: 2, text_per_node: 32, text_bytes: 128, patches: 48, ..Limits::EMPTY };
fn tree(revealed: bool) -> View {
    let mut view = View::new(&LIMITS);
    let mut b: Builder = view.builder();
    b.open(Role::Page);
    for role in [Role::TextArea, Role::TextField, Role::Check] {
        b.open(role);
        b.name(b"Control");
        b.close();
    }
    if revealed {
        b.open(Role::Button);
        b.name(b"Revealed");
        b.close();
    }
    b.close();
    view.finish(b, 1, &mut skein_lib::Queue::with_capacity(LIMITS.patches));
    view
}
fn lines(source: &[&str]) -> Vec<Numbered> {
    source
        .iter()
        .enumerate()
        .map(|(index, line)| Numbered {
            number: u32::try_from(index + 1).expect("line number"),
            line: temper_client_walk_lines::line::Line::parse(line.as_bytes()).expect("line"),
        })
        .collect()
}
#[test]
fn tui_links_use_the_marked_event_and_only_see_lines_before_the_first_key() {
    use crate::tui::{Connection, Held};
    use skein_lib::Time;

    let mut terminal = Terminal::new(0, Held::default(), facts::tui_seed(0), Time::ZERO, facts::WALL);
    terminal.start(&mut Connection::new()).expect("start host without a world");
    terminal.frame();
    assert_eq!(terminal.event_of(&Key::Enter), Some(Event::SignIn));
    for (following, want) in [
        (vec!["tui see \"Sign in\"", "web see \"welcome\"", "tui key enter", "tui mark"], Some(Key::Enter)),
        (vec!["tui key char \"x\"", "tui key enter", "tui mark"], None),
        (vec!["tui key control \"c\"", "tui mark"], None),
        (vec!["tui approve", "tui key enter", "tui mark"], None),
        (vec!["web press button \"Try the playground\"", "tui key enter", "tui mark"], None),
        (vec!["tui stop", "tui key enter", "tui mark"], None),
        (vec!["tui key enter"], None),
        (vec!["tui mark", "tui key enter", "tui mark"], None),
        (vec!["tui key enter", "tui approve", "tui mark"], Some(Key::Enter)),
    ] {
        assert_eq!(tui_link(&terminal, &lines(&following)), want, "{following:?}");
    }
}

#[test]
fn links_use_the_marked_tree_first_act_exact_role_name_order_and_lead() {
    let marked = tree(false);
    let typed = tree(true);
    let following = lines(&[
        "web input textbox \"Control\" \"typed\"",
        "web press button \"Revealed\"",
        "web toggle checkbox \"Control\"",
        "web mark",
    ]);
    assert!(
        link(marked.tree(), &following).0.is_empty(),
        "typing's revealed control is absent at the mark; no later act is substituted"
    );
    assert_eq!(link(typed.tree(), &following).0.len(), 1, "the same find sees it after typing");
    let (nodes, lead) = link(marked.tree(), &lines(&["web submit textbox \"Control\" 1", "web mark"]));
    assert_eq!(nodes.len(), 1);
    assert_eq!(marked.tree().find(nodes[0]).expect("found node").role, Role::TextField);
    assert_eq!(lead, Lead::Submit);
    let (nodes, lead) = link(marked.tree(), &lines(&["web toggle checkbox \"Control\"", "web mark"]));
    assert_eq!(nodes.len(), 1);
    assert_eq!(lead, Lead::Toggle);
    assert!(
        link(marked.tree(), &lines(&["web submit textbox \"control\"", "web mark"])).0.is_empty(),
        "whole case-sensitive names"
    );
    assert!(
        link(marked.tree(), &lines(&["web submit textbox \"Control\""])).0.is_empty(),
        "a final mark has no next page"
    );
}
