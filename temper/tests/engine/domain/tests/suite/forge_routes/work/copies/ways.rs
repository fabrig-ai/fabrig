//! A chat's saved `.temper/` through a view or `read_ways` (temper/docs/design/domain/copies/ways.md, 2–5;
//! temper/docs/design/domain/agent/tools-ways.md, 3–5).
use super::*;
use jig_domain_core::reads::{Answer, Read as TaskRead, Why};
use jig_protocol_engine_clients::ToApplication;
use skein_forge::api::{Commit, Read};
use temper_client_protocol_wire::{self as client, v1 as c};
use temper_engine_domain_world::host_tool::forge_host_tool as host_tool;
use temper_engine_service_vocabulary::{family, forges::Forges};

const VIEW: Token = Token::new(0x71b);
const SHIP_FILE: &[u8] = b".temper/ways/ship.toml";
const SHIP_LINE: &[u8] = b"Ship a checked patch.";
const DOT_TEMPER: &[u8] = b".temper";
const OVERLONG_LINE: usize = 161;
const READ_WAYS: &[u8] = b"read_ways";
const READ_COPY: &[u8] = br#"{"what":"copy"}"#;
const TAKE_WAY: &[u8] = br#"{"what":"take","name":"second-opinion"}"#;
const TAKE_CHARTER: &[u8] = br#"{"what":"take","name":"implementer"}"#;
const BUILD_WORDS: &[u8] = b"Write the change.\n";
const REVIEW_WORDS: &[u8] = b"Review the change.\n";
const FIRST_CALL: u32 = 1;
const NEXT_TURN: u8 = COPY_START + 1;

fn chat(world: World) -> (World, u64, engine::Assignment) {
    let home = method_world(
        world,
        &[
            (WAY_FILE, b"offer = ['land']"),
            (EXIT_FILE, LAND_AT_ONCE),
            (b".temper/charters/chat.md", CHARTER_WORDS),
            (CHARTER, CHARTER_WORDS),
        ],
    );
    open_chat(home)
}

fn open_chat(world: World) -> (World, u64, engine::Assignment) {
    let (mut world, task) = start_watched_chat_in(world);
    let run = first_turn(&mut world, task);
    (world, task, run)
}

#[track_caller]
fn view(world: &mut World, address: &str) -> Result<c::View, Why> {
    let reply = ReplyTo::new(VIEW);
    let input = ToApplication::Read {
        reply,
        sign_in: world.signed_in.expect("view reader"),
        family: client::FORGE,
        version: client::CLIENT_VERSION,
        record: client::reading(&c::Reading {
            read: c::Read::View(c::ViewRead { project: PROJECT, address: address.as_bytes().into() }),
        }),
        scope: ApplicationScope::Project(PROJECT),
        window: core::documents::Window { rows: 0, after: None },
    };
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        input,
        &Forges::with_capacity(0),
        None,
        &family::Deployment { welcome: false, owned: true, program_login: None, push: None },
        None,
        &c::CEILINGS,
    )
    .expect("a client View read reaches the root");
    world.send(event);
    for _ in 0..BOUND {
        if let Some(index) = world.view_reads.iter().position(|(to, _)| *to == ReplyTo::new(VIEW)) {
            let (_, answer) = world.view_reads.remove(index);
            let record = family::forge_read(engine::ForgeReadAnswer::View(answer), b"", &c::CEILINGS)
                .expect("encode the View answer");
            return Ok(client::decode_view_answer(&record, &c::CEILINGS).expect("decode the View answer").view);
        }
        if let Some(index) = world.reads.iter().position(|(to, _)| *to == ReplyTo::new(VIEW)) {
            let (_, answer) = world.reads.remove(index);
            let Answer::None(why) = answer else { panic!("expected a refusal: {answer:?}") };
            return Err(why);
        }
        world.tick();
    }
    panic!("no view answer for {address}");
}

#[track_caller]
fn drawn(world: &mut World, address: &str) -> c::WayView {
    let answer = view(world, address);
    let Ok(c::View::Way(way)) = answer else { panic!("expected a drawn way for {address}: {answer:?}") };
    way
}

#[track_caller]
fn not_drawn(world: &mut World, address: &str, expected: &[u8]) {
    let answer = view(world, address);
    let Ok(c::View::NotDrawn(why)) = answer else { panic!("expected not drawn for {address}: {answer:?}") };
    assert_eq!(why.words.as_ref(), expected);
}

fn save_files(world: &mut World, run: &engine::Assignment, edits: &[(&[u8], &[u8])]) -> Commit {
    let branch = run.workspace.repositories[0].push.as_deref().expect("copy branch");
    let mut head = world.fake.branch(REPO_PATH, branch).expect("existing copy branch");
    for &(path, text) in edits {
        head = world.run_push_edit(run, branch, path, text, 1);
    }
    keep_saved(world, run, head);
    translate::commit(head)
}

fn ship_file(line: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::concat(&[b"line = '", line, b"'\n", LAND_AT_ONCE])
}

fn forge_reads(world: &World) -> &[(Token, Read)] {
    world.forge_reads.as_deref().expect("forge read recorder")
}

fn tree_reads(world: &World) -> Vec<Commit> {
    forge_reads(world)
        .iter()
        .filter_map(|(_, read)| {
            if let Read::File { head, path, .. } = read
                && path.as_ref() == DOT_TEMPER
            {
                Some(*head)
            } else {
                None
            }
        })
        .collect()
}

fn saved_chat_for_take() -> (World, engine::Assignment, Commit) {
    let mut defaults = temper_engine_domain_world::starting::stock_defaults();
    for charter in &mut defaults.charters {
        let Some(name) = charter.name.as_deref() else { continue };
        let words = match name {
            b"implementer" => BUILD_WORDS,
            b"reviewer" => REVIEW_WORDS,
            _ => continue,
        };
        charter.policy.instructions = words.into();
        charter.parts = Box::new([]);
    }
    let (mut world, task, run) = chat(unadopted_with(&defaults));
    let branch = run.workspace.repositories[0].push.as_deref().expect("copy branch");
    let head = translate::commit(saved(&mut world, &run, branch, b"Saved work"));
    let run = say(&mut world, task, NEXT_TURN);
    (world, run, head)
}

fn take_heading(run: &engine::Assignment, head: &Commit, stock: &str) -> String {
    let commit = engine::commit_text(head);
    let commit = std::str::from_utf8(&commit).expect("commit digits");
    format!("At {commit}, chat {}'s copy lacks these files of {stock}:\n", run.task)
}

#[test]
fn a_chat_takes_every_file_of_a_gallery_way_at_its_saved_head() {
    let (mut world, run, head) = saved_chat_for_take();
    world.forge_reads = Some(Vec::new());
    let mut expected = take_heading(&run, &head, "way second-opinion").into_bytes();
    let entry = temper_protocol_ways::way_copy(b"second-opinion").expect("built gallery way").entry;
    for file in entry.files {
        let path = std::str::from_utf8(file.path).expect("gallery path");
        expected.extend_from_slice(format!("--- {path}, {} bytes\n", file.text.len()).as_bytes());
        expected.extend_from_slice(file.text);
    }
    expected.extend_from_slice(b"--- .temper/charters/implementer.md, 18 bytes\nWrite the change.\n--- .temper/charters/reviewer.md, 19 bytes\nReview the change.\nend\n");
    assert_eq!(host_tool(&mut world, &run, FIRST_CALL, READ_WAYS, TAKE_WAY), (expected.into_boxed_slice(), false));
    assert_eq!(tree_reads(&world), [head]);
    world.close();
}

#[test]
fn a_chat_takes_a_deployment_charter_as_a_file() {
    let (mut world, run, head) = saved_chat_for_take();
    let expected = take_heading(&run, &head, "charter implementer")
        + "--- .temper/charters/implementer.md, 18 bytes\nWrite the change.\nend\n";
    assert_eq!(
        host_tool(&mut world, &run, FIRST_CALL, READ_WAYS, TAKE_CHARTER),
        (expected.into_bytes().into_boxed_slice(), false)
    );
    world.close();
}

#[test]
fn taking_stock_reuses_a_tree_already_read_by_the_view() {
    let (mut world, run, head) = saved_chat_for_take();
    world.forge_reads = Some(Vec::new());
    drawn(&mut world, &format!("way land t{}", run.task));
    let view_reads = forge_reads(&world).to_vec();
    let (_, error) = host_tool(&mut world, &run, FIRST_CALL, READ_WAYS, TAKE_WAY);
    assert_eq!((tree_reads(&world), forge_reads(&world), error), (vec![head], view_reads.as_slice(), false));
    world.close();
}

#[test]
fn a_saved_copy_view_draws_new_and_stock_ways_and_reuses_the_tree_until_the_next_save() {
    let (mut world, task, run) = chat(unadopted());
    let ship = ship_file(SHIP_LINE);
    let first = save_files(&mut world, &run, &[(SHIP_FILE, &ship), (WAY_FILE, b"offer = ['land', 'ship', 'change']")]);
    world.forge_reads = Some(Vec::new());

    let now = drawn(&mut world, "way land");
    assert!(now.current);
    assert_eq!(tree_reads(&world), [] as [Commit; 0]);
    let ship_address = format!("way ship t{task}");
    let added = drawn(&mut world, &ship_address);
    assert_eq!((added.name.as_ref(), added.line.as_ref(), added.current), (b"ship".as_slice(), SHIP_LINE, false));
    assert_eq!(added.path, now.path, "both ways land the handed patch on the same path");
    assert_eq!(tree_reads(&world), [first]);
    let read_count = forge_reads(&world).len();

    let stock = drawn(&mut world, &format!("way change t{task}"));
    assert_eq!(stock.name.as_ref(), b"change");
    assert!(!stock.path.stops.is_empty(), "the absent stock file was composed and drawn");
    let unchanged = drawn(&mut world, &format!("way land t{task}"));
    assert_eq!(unchanged, now, "a copy that keeps a way's path also draws it current");
    not_drawn(
        &mut world,
        &format!("way missing t{task}"),
        format!("chat {task}'s copy offers no way missing; its ways: land, ship, change").as_bytes(),
    );
    assert_eq!(forge_reads(&world).len(), read_count, "more views at the same head make no forge read");

    let run = say(&mut world, task, NEXT_TURN);
    let broken = ship_file(&[b'x'; OVERLONG_LINE]);
    let second = save_files(&mut world, &run, &[(SHIP_FILE, &broken)]);
    assert_ne!(second, first);
    not_drawn(&mut world, &ship_address, b".temper/ways/ship.toml:1: `line` is 161 bytes; at most 160");
    assert_eq!(tree_reads(&world), [first, second]);
    world.close();
}

#[test]
fn a_copy_view_uses_task_visibility_then_refuses_closed_and_live_tasks_without_copies() {
    let (mut world, task, run) = chat(unadopted());
    reply(&mut world, &run, engine::Parts::none());
    let address = format!("way land t{task}");
    let owner = world.signed_in;
    attention::sign_in_other(&mut world);
    world.forge_reads = Some(Vec::new());
    let Answer::None(why) = world.party_read(TaskRead::Task { task }) else {
        panic!("the other party cannot read this chat")
    };
    assert_eq!(view(&mut world, &address), Err(why));
    assert_eq!(forge_reads(&world), [] as [(Token, Read); 0], "a refused reader makes no forge read");

    world.signed_in = owner;
    let no_copy = ordinary_start(&mut world, 182);
    not_drawn(&mut world, &format!("way land t{no_copy}"), format!("task {no_copy} holds no copy").as_bytes());
    cancel_task(&mut world, task);
    for _ in 0..BOUND {
        if world.root.forge().copy(task).is_none() {
            break;
        }
        world.tick();
    }
    assert!(world.root.forge().copy(task).is_none(), "the chat closed and released its copy");
    let Answer::Ended(_) = world.party_read(TaskRead::Task { task }) else {
        panic!("the store retains the closed chat")
    };
    not_drawn(&mut world, &address, format!("chat {task} is closed; How work runs shows what landed").as_bytes());
    assert_eq!(tree_reads(&world), [] as [Commit; 0]);
    world.close();
}

#[test]
fn a_copy_view_ends_busy_when_the_forge_refuses_the_tree_read_busy() {
    const PENDING_READS: u32 = 2;
    let world = unadopted();
    let mut client = world.env.limits.forge.client;
    client.pending = PENDING_READS;
    client.calls = PENDING_READS;
    client.reserve = 0;
    let (mut world, task, run) = chat(world.with_forge_client(client));
    let branch = run.workspace.repositories[0].push.as_deref().expect("copy branch");
    let head = translate::commit(saved(&mut world, &run, branch, b"Saved work"));
    let completions = crate::forge_routes::reviews::occupy_read_capacity(&mut world);
    world.forge_reads = Some(Vec::new());
    let address = format!("way land t{task}");
    assert_eq!(view(&mut world, &address), Err(Why::Busy));
    assert_eq!(tree_reads(&world), [] as [Commit; 0], "forge admission refused before asking the fake");
    for event in completions {
        world.send(event);
    }
    world.advance_ticks(8);
    assert!(drawn(&mut world, &address).current, "the busy result left no kept tree");
    assert_eq!(tree_reads(&world), [head]);
    world.close();
}

#[track_caller]
fn read_copy(world: &mut World, run: &engine::Assignment) -> String {
    let (body, error) = host_tool(world, run, FIRST_CALL, READ_WAYS, READ_COPY);
    let text = String::from_utf8(body.into_vec()).expect("copy judgement is text");
    assert!(!error, "{text}");
    let closing = format!(
        "\n\nShow your person each way you add or change in a `view` block, \
         `way NAME t{}`, beside `way NAME` for how it runs now.\nend\n",
        run.task
    );
    assert!(text.ends_with(&closing), "{text}");
    text
}

fn opening(head: Commit, task: u64) -> String {
    use std::fmt::Write;
    const SHA1_BYTES: usize = 20;
    let mut commit = String::new();
    for byte in head.get(..SHA1_BYTES).expect("the fake holds a padded SHA-1") {
        write!(commit, "{byte:02x}").expect("writing to a string");
    }
    format!("Judged at {commit}, chat {task}'s copy.\n")
}

#[test]
fn read_copy_names_the_saved_head_and_draws_the_added_way() {
    let (mut world, task, run) = chat(unadopted());
    let ship = ship_file(SHIP_LINE);
    let head = save_files(&mut world, &run, &[(SHIP_FILE, &ship), (WAY_FILE, b"offer = ['ship']")]);
    let next = say(&mut world, task, NEXT_TURN);
    world.forge_reads = Some(Vec::new());

    let answer = read_copy(&mut world, &next);
    assert!(answer.starts_with(&opening(head, task)), "{answer}");
    assert!(answer.contains("\nWays offered\n`ship`: Land it\nShip a checked patch.\n- "), "{answer}");
    let row = answer.split("\n\n").nth(1).expect("offered ways part");
    assert!(row.contains(" (code)"), "{row}");
    assert!(!row.contains("has no path"), "{row}");
    assert_eq!(tree_reads(&world), [head]);
    world.close();
}

#[test]
fn read_copy_places_a_way_fault_on_its_row() {
    let (mut world, task, run) = chat(unadopted());
    let broken = ship_file(&[b'x'; OVERLONG_LINE]);
    save_files(&mut world, &run, &[(SHIP_FILE, &broken), (WAY_FILE, b"offer = ['ship']")]);
    let next = say(&mut world, task, NEXT_TURN);

    let answer = read_copy(&mut world, &next);
    let row = answer.split("\n\n").nth(1).expect("offered ways part");
    assert!(row.starts_with("Ways offered\n`ship`: Land it\n"), "{answer}");
    assert!(row.ends_with("\n- fault: .temper/ways/ship.toml:1: `line` is 161 bytes; at most 160"), "{row}");
    world.close();
}

#[test]
fn read_copy_names_the_files_it_composed_for_a_stock_way() {
    let (mut world, task, run) = chat(unadopted());
    save_files(&mut world, &run, &[(WAY_FILE, b"offer = ['change']")]);
    let next = say(&mut world, task, NEXT_TURN);

    let answer = read_copy(&mut world, &next);
    let row = answer.split("\n\n").nth(1).expect("offered ways part");
    assert!(row.starts_with("Ways offered\n`change`: Change\n"), "{answer}");
    assert!(!row.contains("has no path"), "{row}");
    assert_eq!(
        answer.rsplit("\n\n").nth(1),
        Some(concat!(
            "Composed from the stock\n",
            "- .temper/charters/implementer.md\n",
            "- .temper/charters/reviewer.md\n",
            "- .temper/ways/change.toml\n",
            "The copy must hold these before it lands; take gives each.",
        )),
        "{answer}"
    );
    world.close();
}

#[test]
fn read_copy_reuses_the_views_tree_until_the_next_save() {
    const AFTER_SECOND_SAVE: u8 = NEXT_TURN + 1;
    let (mut world, task, run) = chat(unadopted());
    let ship = ship_file(SHIP_LINE);
    let first = save_files(&mut world, &run, &[(SHIP_FILE, &ship), (WAY_FILE, b"offer = ['ship']")]);
    let next = say(&mut world, task, NEXT_TURN);
    world.forge_reads = Some(Vec::new());
    drawn(&mut world, &format!("way ship t{task}"));
    let first_read_count = forge_reads(&world).len();

    assert!(read_copy(&mut world, &next).starts_with(&opening(first, task)));
    assert_eq!(forge_reads(&world).len(), first_read_count, "the tool reuses the view's kept tree");

    let revised = ship_file(b"Ship another patch.");
    let second = save_files(&mut world, &next, &[(SHIP_FILE, &revised)]);
    let last = say(&mut world, task, AFTER_SECOND_SAVE);
    assert!(read_copy(&mut world, &last).starts_with(&opening(second, task)));
    assert_eq!(tree_reads(&world), [first, second]);
    world.close();
}

#[track_caller]
fn copy_refused(world: &mut World, run: &engine::Assignment, expected: &[u8]) {
    world.forge_reads = Some(Vec::new());
    let (answer, error) = host_tool(world, run, FIRST_CALL, READ_WAYS, READ_COPY);
    assert_eq!((String::from_utf8_lossy(&answer).as_bytes(), error), (expected, true));
    assert!(forge_reads(world).is_empty(), "the refusal made no forge read");
}

#[test]
fn read_copy_refuses_an_unread_home_in_batch_words() {
    let (mut world, task, run) = chat(unadopted());
    reply(&mut world, &run, engine::Parts::none());
    world.drain_cut();
    // Restore the copy without a last good revision and let the first home read fault.
    put_files(&mut world, &[(WAY_FILE, b"format = 99\n")]);
    world.store.seed(Box::new([]), Box::new([Key::Forge(forge_top::Key::DotTemperRevision { project: PROJECT })]));
    world.restart_same();
    world.sign_in();
    host_stock(&mut world);
    let next = say(&mut world, task, NEXT_TURN);
    copy_refused(&mut world, &next, b".temper/: the home's tree isn't read yet");
    world.close();
}

#[test]
fn read_copy_refuses_when_its_person_loses_project_access() {
    const START: u8 = COPY_START;
    const GRANT: u8 = START - 1;
    const REVOKE: u8 = START + 1;
    let mut world = world();
    let owner = world.signed_in.expect("owner's sign-in");
    attention::sign_in_other(&mut world);
    let member = world.signed_in.replace(owner).expect("member's sign-in");
    let owner = holding(&world, owner, people::Role::Owner);
    let mut held = vec![owner, holding(&world, member, people::Role::Maintainer)];
    held.sort_by_key(|holding| holding.person);
    milestone::act(&mut world, GRANT, Op::SetRoles { holdings: held.into_boxed_slice() });
    world.oracle_settle();
    let owner_session = world.signed_in.replace(member).expect("owner's sign-in");
    let (mut world, _, run) = open_chat(world);
    world.signed_in = Some(owner_session);
    milestone::act(&mut world, REVOKE, Op::SetRoles { holdings: Box::new([owner]) });
    world.oracle_settle();

    copy_refused(&mut world, &run, b"read_ways: no person this run serves can read the project's ways");
    world.close();
}

fn holding(world: &World, sign_in: u64, role: people::Role) -> people::Holding {
    let key = Key::Core(core::Key::People(people::Key::SignIn(sign_in)));
    let Some(Record::Core(core::Record::People(people::Stored::SignIn { person, .. }))) = world.store.rows.get(&key)
    else {
        panic!("a durable sign-in");
    };
    people::Holding { person: *person, role }
}

#[test]
fn read_copy_answers_busy_when_the_forge_refuses_busy() {
    const PENDING_READS: u32 = 2;
    let world = unadopted();
    let mut client = world.env.limits.forge.client;
    client.pending = PENDING_READS;
    client.calls = PENDING_READS;
    client.reserve = 0;
    let (mut world, _, run) = chat(world.with_forge_client(client));
    let completions = crate::forge_routes::reviews::occupy_read_capacity(&mut world);

    copy_refused(&mut world, &run, b"busy");
    for event in completions {
        world.send(event);
    }
    world.close();
}
