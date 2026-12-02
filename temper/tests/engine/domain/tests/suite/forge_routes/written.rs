//! Admission of a written change; starting its producer is separate
//! (temper/docs/design/domain/forge/change/written.md, 2 and 4).
use super::*;
use skein_lib::List;
use temper_client_protocol_wire::v1 as w;
use temper_protocol_worker_wire::{decode_write_request, decode_written_parameter, v1::WriteRequest};

const PROJECT: u32 = 1;
const STOCK: &[u8] = b"hand-it-over";
const STOCK_PATH: &[u8] = b".temper/ways/hand-it-over.toml";
const OWN_OFFER: &[&[u8]] = &[STOCK, b"milestone"];
const OWN_DEFAULT: &[(w::Command, &[u8])] = &[(w::Command::Change, STOCK), (w::Command::Milestone, b"milestone")];
const ADD: &[u8] = b"Add .temper/ with your ways";
const EDIT: &[u8] = b"Change how work runs";

fn request(offer: &[&[u8]], defaults: &[(w::Command, &[u8])], files: &[(&[u8], &[u8])]) -> w::Requesting {
    w::Requesting {
        request: w::Request::WriteWays(w::WriteWays {
            batch: w::WaysBatchRead {
                project: PROJECT,
                offer: List::from_boxed(offer.iter().map(|name| Box::from(*name)).collect()),
                default: List::from_boxed(
                    defaults
                        .iter()
                        .map(|(command, name)| w::WaysDefault { command: command.clone(), way: (*name).into() })
                        .collect(),
                ),
                files: List::from_boxed(
                    files.iter().map(|&(path, text)| w::BatchFile { path: path.into(), text: text.into() }).collect(),
                ),
            },
        }),
    }
}

fn own_home() -> World {
    let files = ways::batch_files();
    let files = files.each_ref().map(|(path, text)| (*path, text.as_ref()));
    let mut world = work::method_world(ways::configured_world(), &files);
    world.forge_reads = Some(Vec::new());
    world
}

fn first() -> w::Requesting {
    request(&[STOCK], &[(w::Command::Change, STOCK)], &[])
}

fn apply(world: &mut World, key: u8, value: &w::Requesting) -> engine::ApplicationAnswer {
    let answers = world.work_answers.get_or_insert_with(Vec::new).len();
    let adopted = world.adopted.len();
    let tag = ways::send_application(world, key, people::ApplicationScope::Own, value);
    for _ in 0..1000 {
        if let Some((_, answer)) = world.work_answers.as_ref().expect("recording work answers")[answers..]
            .iter()
            .find(|(reply, _)| *reply == tag)
        {
            return answer.clone();
        }
        if let Some(answer) = world.adopted.get(adopted) {
            return engine::ApplicationAnswer::Adopt(answer.clone());
        }
        world.tick();
    }
    panic!("the keyed write did not answer");
}

fn open(answer: &engine::ApplicationAnswer) -> u64 {
    let engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::Opened { task }) = answer else {
        panic!("expected a change admission, got {answer:?}");
    };
    *task
}

fn payload(row: &tasks::TaskRecord, title: &[u8]) -> WriteRequest {
    let [
        tasks::Parameter::Resource { name: 1, connector: 1, resource },
        tasks::Parameter::Bytes { name: 2, value: base },
        tasks::Parameter::Bytes { name: 10, value: named },
        tasks::Parameter::Bytes { name: forge_top::routing::WRITTEN_FILES, value },
    ] = row.spec.parameters.as_ref()
    else {
        panic!("written member parameters: {:?}", row.spec.parameters)
    };
    assert_eq!(*resource, forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository));
    assert_eq!(base.as_ref(), b"main");
    assert_eq!(named.as_ref(), title);
    let request =
        decode_write_request(&decode_written_parameter(value).expect("base64 parameter")).expect("write request");
    assert_eq!(request.message.as_ref(), title);
    assert!(row.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge_top::WRITE_KIND)));
    request
}

#[test]
fn first_ways_open_one_personal_change_and_replay_its_task() {
    let mut world = ways::world();
    let person = jig_domain_core::test_access::core(world.root.test_engine())
        .people
        .sign_in_person(world.signed_in.expect("owner session"))
        .expect("owner");
    let composed = ways::compose(&world, &[STOCK], &[(engine::WorkCommand::Change, STOCK)], &[]);
    let files = composed.written();
    let commit = String::from_utf8(forge_top::commit_text(&composed.commit()).into_vec()).expect("commit text");
    let value = first();
    let before = world.root.deployment().tasks;
    let task = open(&apply(&mut world, 105, &value));
    let row = live_task(&world, task);
    assert_eq!(row.requester, tasks::Party::Person(person));
    assert_eq!(row.spec.words.as_ref(), format!("Written by temper from the ways person {person} picked, over the last good .temper/ at {commit}.\n\n- .temper/charters/implementer.md (the stock's text)\n- .temper/charters/reviewer.md (the stock's text)\n- .temper/ways.toml\n- .temper/ways/hand-it-over.toml (the stock's text)").as_bytes());
    let write = payload(row, ADD);
    assert_eq!(write.files.len(), 4);
    assert_eq!(
        write.files.as_slice().iter().map(|file| (file.path.as_ref(), file.text.as_ref())).collect::<Vec<_>>(),
        files.iter().map(|file| (file.path.as_ref(), file.bytes.as_ref())).collect::<Vec<_>>()
    );
    assert_eq!(open(&apply(&mut world, 105, &value)), task);
    assert_eq!(world.root.deployment().tasks, before + 1);
    world.close();
}

#[test]
fn own_ways_write_only_the_changed_file() {
    let mut world = own_home();
    let edited = [ways::stock_way(STOCK), b"\n# Project note\n"].concat();
    let value = request(OWN_OFFER, OWN_DEFAULT, &[(STOCK_PATH, &edited)]);
    let task = open(&apply(&mut world, 106, &value));
    let write = payload(live_task(&world, task), EDIT);
    let [file] = write.files.as_slice() else { panic!("only the edited way: {:?}", write.files) };
    assert_eq!((file.path.as_ref(), file.text.as_ref()), (STOCK_PATH, edited.as_slice()));
    world.close();
}

fn redraw(world: &mut World, after: usize) -> engine::ways::WaysDocument {
    let watcher = world.ways_documents[0].0;
    ways::until(world, "the ways watch redrawn", |world| {
        assert_eq!(world.watch_ends.as_deref(), Some([].as_slice()), "watch ended");
        let (redrawn, document) = world.ways_documents.get(after)?;
        assert_eq!(*redrawn, watcher);
        Some(document.clone())
    })
}

#[test]
fn a_written_change_marks_ways_on_admission_and_cancellation() {
    let mut world = ways::world();
    world.oracle_settle();
    let initial = ways::watch_ways(&mut world);
    assert!(!initial.own_ways);
    assert_eq!(initial.writing, None);

    let before = world.ways_documents.len();
    let task = open(&apply(&mut world, 105, &first()));
    let made = redraw(&mut world, before);
    assert_eq!(made.writing, Some(engine::ways::WaysWriting { task, title: ADD.into() }));
    assert!(!made.own_ways, "opening a change does not install its file");

    world.oracle_settle();
    let before = world.ways_documents.len();
    cancel_task(&mut world, task);
    let ended = redraw(&mut world, before);
    assert_eq!(ended.writing, None);
    assert!(!ended.own_ways);
    world.close();
}

#[test]
fn own_ways_name_only_the_newest_written_change() {
    const SOURCE: &[u8] = b"docs/x";
    let mut world = own_home();
    world.external(2, raw::Op::Git(raw::Git::Create { branch: SOURCE.into(), commit: 1 }));
    let ordinary = w::Requesting {
        request: w::Request::OpenChange(w::OpenChange {
            project: PROJECT,
            repository: None,
            branch: SOURCE.into(),
            at: None,
            into: None,
            title: b"Ordinary change".as_slice().into(),
            body: None,
            budget: w::OpenBudget::Amount(w::OpenAmount { amount: 5_000 }),
        }),
    };
    let ordinary = open(&apply(&mut world, 104, &ordinary));
    let initial = ways::watch_ways(&mut world);
    let _ordinary_live = live_task(&world, ordinary);
    assert!(initial.own_ways);
    assert_eq!(initial.writing, None, "an ordinary live change is not a written change");

    let edited = [ways::stock_way(STOCK), b"\n# Project note\n"].concat();
    let write = request(OWN_OFFER, OWN_DEFAULT, &[(STOCK_PATH, &edited)]);
    let before = world.ways_documents.len();
    let older = open(&apply(&mut world, 105, &write));
    assert_eq!(redraw(&mut world, before).writing, Some(engine::ways::WaysWriting { task: older, title: EDIT.into() }));

    let before = world.ways_documents.len();
    let newer = open(&apply(&mut world, 106, &write));
    assert!(newer > older);
    let _older_live = live_task(&world, older);
    let _newer_live = live_task(&world, newer);
    let panel = redraw(&mut world, before);
    assert!(panel.own_ways);
    assert_eq!(panel.writing, Some(engine::ways::WaysWriting { task: newer, title: EDIT.into() }));
    world.close();
}

fn fault(line: &[u8]) -> engine::ApplicationAnswer {
    engine::ApplicationAnswer::WaysRefused { faults: Box::new([line.into()]), past: 0 }
}

fn nothing(world: &mut World, key: u8, value: &w::Requesting) -> engine::ApplicationAnswer {
    let before = (world.root.deployment().tasks, world.writes.len());
    let answer = apply(world, key, value);
    assert_eq!((world.root.deployment().tasks, world.writes.len()), before);
    answer
}

#[test]
fn a_bad_batch_keeps_the_previews_fault_and_an_equal_batch_opens_nothing() {
    let mut world = own_home();
    let files = [(STOCK_PATH, b"not TOML".as_slice()), (b".temper/ci.toml".as_slice(), b"outside".as_slice())];
    let value = request(OWN_OFFER, OWN_DEFAULT, &files);
    let preview = ways::preview(&mut world, OWN_OFFER, OWN_DEFAULT, &files).expect("read batch");
    let [way_fault] = preview.ways[0].faults.as_ref() else { panic!("the offered way's fault") };
    let [batch_fault] = preview.faults.as_ref() else { panic!("the fault outside the offered way") };
    let expected =
        engine::ApplicationAnswer::WaysRefused { faults: Box::new([way_fault.clone(), batch_fault.clone()]), past: 0 };
    let kept_before = kept_rows(&world);
    assert_eq!(nothing(&mut world, 107, &value), expected);
    assert_eq!(nothing(&mut world, 107, &value), expected);
    let equal = request(OWN_OFFER, OWN_DEFAULT, &[]);
    assert_eq!(nothing(&mut world, 108, &equal), fault(b".temper/: the batch changes no file"));
    assert_eq!(kept_rows(&world), kept_before, "ways refusals do not have stored application rows");
    world.close();
}

fn kept_rows(world: &World) -> usize {
    world
        .store
        .rows
        .values()
        .filter(|row| {
            matches!(row,
                Record::Forge { row, .. } if matches!(row.as_ref(), forge_top::Stored::Application { .. })
            )
        })
        .count()
}

#[test]
fn a_batch_past_the_write_job_bound_opens_nothing() {
    use temper_protocol_worker_wire::v1::{self, Record};
    let mut world = own_home();
    let mut way = ways::stock_way(STOCK).to_vec();
    way.push(b'\n');
    for _ in 0..960 {
        way.extend_from_slice(b"# A project note weighing on the write job's byte limit.\n");
    }
    let words = vec![b'x'; 40_000];
    let build = ways::charter(b"implementer", &words);
    let review = ways::charter(b"reviewer", &words);
    let files = [
        (b".temper/charters/implementer.md".as_slice(), build.as_ref()),
        (b".temper/charters/reviewer.md".as_slice(), review.as_ref()),
        (STOCK_PATH, way.as_slice()),
    ];
    let size = WriteRequest {
        message: EDIT.into(),
        files: List::from_boxed(
            files.iter().map(|&(path, text)| v1::WriteFile { path: path.into(), text: text.into() }).collect(),
        ),
    }
    .measure(&v1::CEILINGS)
    .expect("bounded files");
    let bound = forge_top::jobs::write_request_room();
    assert!(size > bound);
    let expected = format!(".temper/: the files to write hold {size} bytes, past the {bound} one change carries");
    let value = request(OWN_OFFER, OWN_DEFAULT, &files);
    assert_eq!(nothing(&mut world, 109, &value), fault(expected.as_bytes()));
    world.close();
}

#[test]
fn a_missing_home_and_an_unread_home_are_refused_whole() {
    let mut world = ways::configured_world();
    world.sign_in();
    assert_eq!(nothing(&mut world, 110, &first()), fault(b".temper/: this project has no home repository"));
    world.refuse_tree_reads(true);
    world.adopt();
    assert_eq!(nothing(&mut world, 111, &first()), fault(b".temper/: the home's tree isn't read yet"));
    world.close();
}

#[test]
fn a_read_only_role_cannot_admit_the_change() {
    let mut world = ways::world();
    paths::sign_in_reader(&mut world);
    let answer = nothing(&mut world, 112, &first());
    assert!(
        matches!(answer, engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::CoreRefused(_))),
        "{answer:?}"
    );
    world.close();
}
