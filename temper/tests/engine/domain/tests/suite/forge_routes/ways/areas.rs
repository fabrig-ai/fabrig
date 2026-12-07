//! The findings watch and owner news follow the saved home (domain/areas.md, 5).
use super::*;
use forge_top::{Findings, FindingsFilter, Holder, settings};
use jig_domain_core::documents::{Watched, Window};
use temper_engine_domain_world::kinds;

const PATH: &[u8] = b".temper/areas.toml";
const CORE: &[u8] = b"[[areas]]\nname = 'core'\nwords = 'The protocol'\n";
const TESTS: &[u8] = b"[[areas]]\nname = 'tests'\nwords = 'Tests and fuzzing'\n";
const WATCH: Token = Token::new(901);

fn document(world: &World) -> Option<&Findings> {
    world.oracle_documents.iter().rev().find_map(|(watcher, doc)| match doc {
        forge_top::Document::Findings(doc) if *watcher == WATCH => Some(doc),
        _ => None,
    })
}

fn watch(world: &mut World) {
    super::super::tiers::sign_in(world);
    world.watch_ends = Some(Vec::new());
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher: WATCH,
        sign_in: world.signed_in.expect("owner signed in"),
        subject: Watched::Application {
            scope: people::ApplicationScope::Project(PROJECT),
            connector: 1,
            subject: Token::new(
                forge_top::findings_subject(PROJECT, FindingsFilter::Triage { state: None, mine: false })
                    .expect("triage watch subject"),
            ),
        },
        window: Window { rows: world.env.limits.documents.rows, after: None },
    }));
    until(world, "the findings watch", |world| {
        assert_eq!(world.watch_ends.as_deref(), Some([].as_slice()), "watch ended");
        document(world).map(|_| ())
    });
    world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: WATCH }));
}

fn ownership_news(world: &World, task: u64) -> Vec<&[u8]> {
    live_task(world, task)
        .inbox
        .iter()
        .filter_map(|word| word.words.starts_with(b"Findings on project ").then_some(word.words.as_ref()))
        .collect()
}

#[test]
fn a_landed_home_area_marks_findings_and_tells_their_new_task_holder() {
    let mut world = world();
    let editor = home_editor(&mut world);
    let sign_in = world.signed_in.expect("owner signed in");
    let against = world.root.settings_revision();
    world.send(kinds::change(
        sign_in,
        against,
        170,
        Box::new([
            kinds::item(
                14,
                PROJECT,
                1,
                &settings::Value::ProjectAreas(crate::findings::area(settings::AreaOwner::Task(editor.task))),
            ),
            kinds::item(
                15,
                PROJECT,
                1,
                &settings::Value::ProjectTriager(settings::ProjectTriager { owner: settings::AreaOwner::Role(1) }),
            ),
        ]),
    ));
    until(&mut world, "the area owner and triager", |world| (world.root.settings_revision() > against).then_some(()));
    for key in [171, 172] {
        world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Project(PROJECT),
            reply_to: ReplyTo::new(Token::new(u64::from(key))),
            sign_in,
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::FileFinding(crate::findings::file(Some(b"tests"))),
        }));
        until(&mut world, "the filed finding", |world| {
            crate::findings::finding_read(&world.root, PROJECT, u32::from(key - 170))
        });
    }
    settle(&mut world);
    for held in live_task(&world, editor.task).connector_holdings() {
        assert_eq!(held.generation, 1);
    }
    assert_eq!(live_task(&world, editor.task).connector_holdings().len(), 2);
    let first = land_method(&mut world, &editor, 101, PATH, &[(PATH, CORE)]);
    watch(&mut world);
    let doc = document(&world).expect("findings delivered");
    assert_eq!(doc.areas_from.expect("file-held areas").number, first.number);
    assert_eq!(doc.areas.len(), 1);
    assert_eq!((doc.areas[0].owner.as_ref(), doc.areas[0].holder), (None, None));
    assert!(doc.rows.iter().all(|row| row.holder == Holder::Role(1)));
    assert_eq!(doc.rows.len(), 2);
    assert_eq!(ownership_news(&world, editor.task), [] as [&[u8]; 0]);
    assert_eq!(live_task(&world, editor.task).connector_holdings(), []);

    let body = [CORE, TESTS].concat();
    let second = land_method(&mut world, &editor, 102, PATH, &[(PATH, &body)]);
    assert_eq!(
        crate::findings::finding_read(&world.root, PROJECT, 1).expect("first finding").row.holder,
        Holder::Task(editor.task)
    );
    until(&mut world, "findings marked by the home save", |world| {
        assert_eq!(world.watch_ends.as_deref(), Some([].as_slice()), "watch ended");
        let source = document(world)?.areas_from?;
        (source.number == second.number).then_some(())
    });
    until(&mut world, "owner news after the save", |world| {
        (!ownership_news(world, editor.task).is_empty()).then_some(())
    });
    let doc = document(&world).expect("findings delivered");
    assert_eq!(doc.areas_from.expect("file-held areas").commit, second.commit.expect("landed commit"));
    assert!(doc.rows.iter().all(|row| row.holder == Holder::Task(editor.task)));
    assert_eq!(doc.areas[1].words.as_ref(), b"Tests and fuzzing");
    assert_eq!(doc.areas[1].owner, Some(settings::AreaOwner::Task(editor.task)));
    assert_eq!(ownership_news(&world, editor.task), [b"Findings on project 1 are yours now: 1, 2".as_slice()]);
    let [first_hold, second_hold] = live_task(&world, editor.task).connector_holdings() else {
        panic!("two holdings started again")
    };
    assert_eq!((first_hold.generation, second_hold.generation), (2, 2));

    let saved_source = doc.areas_from;
    let third_change = next_edit(&mut world, &editor, saved_source);
    let same = [body.as_slice(), b"# No change to the areas\n"].concat();
    let third = land_method_change(&mut world, third_change, PATH, &[(PATH, &same)], None);
    assert!(third.number > second.number);
    settle(&mut world);
    assert!(
        document(&world).is_none(),
        "an equivalent file does not mark findings: source {:?}; equivalent file revision {}",
        document(&world).and_then(|doc| doc.areas_from),
        third.number
    );
    assert_eq!(ownership_news(&world, editor.task).len(), 1);
    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher: WATCH }));
    world.close();
}

fn next_edit(world: &mut World, editor: &engine::Assignment, saved_source: Option<forge_top::ChecksRevision>) -> u64 {
    world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: WATCH }));
    world.oracle_documents.clear();
    let third_change = delegate_change(world, editor, 103, b"Update the repository's ways");
    assert_role_work(world, editor.task, third_change, HAND);
    // Opening the next change can deliver the previous revision again,
    // before the equivalent file is even produced. Account for that draw
    // separately, with the watch still live for the third landing.
    let redrawn = document(world).expect("the preceding source was redrawn before the file edit");
    assert_eq!(redrawn.areas_from, saved_source);
    assert_eq!(
        redrawn.rows.iter().map(|row| (row.number, row.holder)).collect::<Vec<_>>(),
        [(2, Holder::Task(editor.task)), (1, Holder::Task(editor.task))]
    );
    world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher: WATCH }));
    world.oracle_documents.clear();
    third_change
}
