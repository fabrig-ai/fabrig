//! A chat's saved `.temper/` through the client's View read (temper/docs/design/domain/copies/ways.md, 4–5).
use super::*;
use jig_domain_core::reads::{Answer, Read as TaskRead, Why};
use jig_protocol_engine_clients::ToApplication;
use skein_forge::api::{Commit, Read};
use temper_client_protocol_wire::{self as client, v1 as c};
use temper_engine_service_vocabulary::{family, forges::Forges};

const VIEW: Token = Token::new(0x71b);
const SHIP_FILE: &[u8] = b".temper/ways/ship.toml";
const SHIP_LINE: &[u8] = b"Ship a checked patch.";
const DOT_TEMPER: &[u8] = b".temper";
const OVERLONG_LINE: usize = 161;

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
    let (mut world, task) = start_watched_chat_in(home);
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

#[test]
fn a_saved_copy_view_draws_new_and_stock_ways_and_reuses_the_tree_until_the_next_save() {
    let (mut world, task, run) = chat(unadopted());
    let ship = skein_lib::bytes::concat(&[b"line = '", SHIP_LINE, b"'\n", LAND_AT_ONCE]);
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

    let run = say(&mut world, task, 182);
    let broken = skein_lib::bytes::concat(&[b"line = '", &[b'x'; OVERLONG_LINE], b"'\n", LAND_AT_ONCE]);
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
