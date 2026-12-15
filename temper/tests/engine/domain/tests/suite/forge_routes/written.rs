//! Admission, watches, production and landing of written changes
//! (temper/docs/design/domain/forge/change/written.md, 2, 4–7).
use super::*;
use skein_lib::List;
use temper_client_protocol_wire::v1 as w;
use temper_protocol_worker_wire::{decode_write_request, decode_written_parameter, v1::WriteRequest};

const PROJECT: u32 = 1;
const STOCK: &[u8] = b"change";
const STOCK_PATH: &[u8] = b".temper/ways/change.toml";
const OWN_OFFER: &[&[u8]] = &[b"land", STOCK, b"milestone"];
const WAYS_PATH: &[u8] = b".temper/ways.toml";
const LAND_PATH: &[u8] = b".temper/ways/land.toml";
const SHIP_PATH: &[u8] = b".temper/ways/ship.toml";
const OWN_DEFAULT: Option<&[u8]> = Some(STOCK);
const ADD: &[u8] = b"Add .temper/ with your ways";
const EDIT: &[u8] = b"Change how work runs";

fn request(offer: &[&[u8]], default: Option<&[u8]>, files: &[(&[u8], &[u8])]) -> w::Requesting {
    w::Requesting {
        request: w::Request::WriteWays(w::WriteWays {
            batch: w::WaysBatchRead {
                project: PROJECT,
                offer: List::from_boxed(offer.iter().map(|name| Box::from(*name)).collect()),
                default: default.map(Box::from),
                files: List::from_boxed(
                    files.iter().map(|&(path, text)| w::BatchFile { path: path.into(), text: text.into() }).collect(),
                ),
            },
        }),
    }
}

fn own_home() -> World {
    let files = ways::batch_files();
    let installed = installed(&files);
    produce_world(&installed)
}

fn installed<'a>(files: &'a [(&'static [u8], Box<[u8]>)]) -> Vec<(&'a [u8], &'a [u8])> {
    let mut installed: Vec<_> = files.iter().map(|(path, text)| (*path, text.as_ref())).collect();
    installed.retain(|(path, _)| *path != WAYS_PATH);
    installed.extend_from_slice(&[
        (WAYS_PATH, b"offer = [\"land\", \"change\", \"milestone\"]\ndefault = \"change\"\n"),
        (LAND_PATH, ways::stock_way(b"land")),
    ]);
    installed
}

pub(crate) fn first() -> w::Requesting {
    request(&[STOCK], Some(STOCK), &[])
}

pub(crate) fn apply(world: &mut World, key: u8, value: &w::Requesting) -> engine::ApplicationAnswer {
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

pub(crate) fn open(answer: &engine::ApplicationAnswer) -> u64 {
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
        tasks::Parameter::Bytes { name: forge_top::routing::WAY_CHANGE, .. },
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
fn first_ways_open_stock_land_and_replay_its_task() {
    let mut world = produce_world(&[]);
    let person = jig_domain_core::test_access::core(world.root.test_engine())
        .people
        .sign_in_person(world.signed_in.expect("owner session"))
        .expect("owner");
    let composed = ways::compose(&mut world, &[STOCK], Some(STOCK), &[]);
    let files = composed.written();
    let commit = String::from_utf8(forge_top::commit_text(&composed.commit()).into_vec()).expect("commit text");
    let value = first();
    let before = world.root.deployment().tasks;
    let task = open(&apply(&mut world, 105, &value));
    assert_eq!(world.root.deployment().tasks, before + 1);
    assert_policy(&mut world, task, b"land", 0);
    let row = live_task(&world, task);
    assert_eq!(row.requester, tasks::Party::Person(person));
    assert_eq!(row.spec.words.as_ref(), format!("Written by temper from the ways person {person} picked, over the last good .temper/ at {commit}.\n\n- .temper/charters/implementer.md (the stock's text)\n- .temper/charters/reviewer.md (the stock's text)\n- .temper/ways.toml\n- .temper/ways/change.toml (the stock's text)").as_bytes());
    let write = payload(row, ADD);
    assert_eq!(write.files.len(), 4);
    assert_eq!(
        write.files.as_slice().iter().map(|file| (file.path.as_ref(), file.text.as_ref())).collect::<Vec<_>>(),
        files.iter().map(|file| (file.path.as_ref(), file.bytes.as_ref())).collect::<Vec<_>>()
    );
    let after = world.root.deployment().tasks;
    assert_eq!(open(&apply(&mut world, 105, &value)), task);
    assert_eq!(world.root.deployment().tasks, after);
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

fn assert_policy(world: &mut World, task: u64, way: &[u8], revision: u64) {
    let row = ways::until(world, "the written change registers its way", |world| world.store.change(task));
    let kept = jig_domain_core::test_access::core(world.root.test_engine()).work(task).expect("kept work");
    assert_eq!((kept.name.as_ref(), kept.revision), (way, revision));
    let member = live_task(world, task);
    let start = if way == b"ship" { b"publish".as_slice() } else { b"land" };
    assert_eq!((member.work, member.recipe.as_deref()), (task, Some(start)));
    assert_eq!(row.base.as_ref(), b"main");
    assert!(row.opened_source.is_none(), "files are not a taken branch");
    let policy = row.way_policy.as_ref().expect("kept change policy");
    assert_eq!(policy.way.as_deref(), Some(way));
    if way == b"ship" {
        let [gate] = policy.gates.as_ref() else { panic!("ship keeps its review gate") };
        assert_eq!(gate.name.as_ref(), b"release-check");
        assert!(row.change.gates.iter().any(|entry| entry.blocking && policy.gate(entry.number) == Some(gate)));
        assert_eq!(row.priority, 7);
    } else {
        assert!(policy.gates.is_empty());
        assert!(policy.landing.ci && policy.landing.up_to_date);
    }
}

fn held_offers(ship_first: bool) -> &'static [&'static [u8]] {
    if ship_first { &[b"ship", b"land"] } else { &[b"land", b"ship"] }
}

fn two_ways(ship_first: bool, ship: &[u8]) -> World {
    let [first, second] = held_offers(ship_first) else { panic!("two landing ways") };
    let first = str::from_utf8(first).expect("first offered way name");
    let second = str::from_utf8(second).expect("second offered way name");
    let offer = format!("offer = ['{first}', '{second}']\n");
    produce_world(&[
        (WAYS_PATH, offer.as_bytes()),
        (LAND_PATH, ways::stock_way(b"land")),
        (SHIP_PATH, ship),
        (work::CHARTER, work::CHARTER_WORDS),
    ])
}

/// Shared by the two reversed orders and the seeded mixes of held and proposed order.
pub(crate) fn assert_save_order(ship_first: bool, proposed_ship_first: bool, key: u8, assign: bool) {
    let mut world = two_ways(ship_first, work::SHIP);
    let revision = world.root.project_temper_revision(PROJECT).expect("home read").number;
    let mut note = work::SHIP.to_vec();
    note.extend_from_slice(b"\n# Proposed change\n");
    let offer = held_offers(proposed_ship_first);
    let edits = [(SHIP_PATH, note.as_slice())];
    let judged = ways::compose(&mut world, offer, None, &edits).written();
    assert!(ways::watch_ways(&mut world).writing.is_none());
    let after_watch = world.ways_documents.len();
    let value = request(offer, None, &edits);
    let answer = apply(&mut world, key, &value);
    let task = open(&answer);
    let way = held_offers(ship_first)[0];
    assert_policy(&mut world, task, way, revision);
    let expected = payload(live_task(&world, task), EDIT);
    assert_eq!(
        expected.files.iter().map(|file| (&file.path, &file.text)).collect::<Vec<_>>(),
        judged.iter().map(|file| (&file.path, &file.bytes)).collect::<Vec<_>>()
    );
    assert_eq!(redraw(&mut world, after_watch).writing, Some(engine::ways::WaysWriting { task, title: EDIT.into() }));
    if assign {
        let tip = world.main_tip();
        let job = written_job(&mut world, task, tip, true);
        assert_policy(&mut world, task, way, revision);
        assert_eq!(assigned_request(&world, task, &job), expected);
        world.renew_sign_in();
    }
    let after = world.root.deployment().tasks;
    assert_eq!(apply(&mut world, key, &value), answer);
    assert_eq!(world.root.deployment().tasks, after);
    world.close();
}

#[test]
fn a_saved_catalogue_uses_the_retained_first_diff_way_and_writer() {
    assert_save_order(true, false, 113, true);
    assert_save_order(false, true, 114, true);
}

#[test]
fn a_saved_catalogue_skips_a_delegate_exit_that_takes_diff() {
    const GOAL_PATH: &[u8] = b".temper/ways/goal.toml";
    let mut world = produce_world(&[
        (WAYS_PATH, b"offer = ['goal', 'land']\n"),
        (LAND_PATH, ways::stock_way(b"land")),
        (GOAL_PATH, work::LAND_FIRST_GOAL),
        (work::CHARTER, work::CHARTER_WORDS),
    ]);
    let revision = world.root.project_temper_revision(PROJECT).expect("home read").number;
    let mut edited = work::LAND_FIRST_GOAL.to_vec();
    edited.extend_from_slice(b"\n# Change the catalogue\n");
    let answer = apply(&mut world, 115, &request(&[b"goal", b"land"], None, &[(GOAL_PATH, &edited)]));
    assert_policy(&mut world, open(&answer), b"land", revision);
    world.close();
}

const PUBLISH_REPO: &[u8] = b"org/repo";

fn no_diff_home() -> World {
    let files = ways::batch_files();
    let mut files = files.iter().map(|(path, text)| (*path, text.as_ref())).collect::<Vec<_>>();
    files.extend_from_slice(PRESERVED);
    let mut world = produce_world(&files);
    world.work_answers = Some(Vec::new());
    world
}

fn publication_worker(world: &mut World) {
    world.send(protocol::lost(CHANNEL));
    let run_spend = jig_domain_core::test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker_with_slots(
        world,
        CHANNEL,
        0,
        run_spend,
        Box::new([temper_engine_service_vocabulary::limits::publish_ways_bound()]),
        2,
    );
}

fn save_started(world: &mut World, key: u8, value: &w::Requesting) -> Token {
    ways::send_application(world, key, people::ApplicationScope::Own, value)
}

fn publication_job(world: &mut World, tip: u64, branch: &[u8]) -> (host::JobAssignment, WriteRequest) {
    for _ in 0..STEPS {
        if !world.jobs.is_empty() {
            break;
        }
        world.tick();
    }
    assert!(
        !world.jobs.is_empty(),
        "no publication job: answers {:?}, adopted {:?}, writes {:?}, errors {:?}",
        world.work_answers,
        world.adopted,
        world.writes,
        world.call_errors
    );
    let job = world.jobs.remove(0);
    let bound = temper_engine_service_vocabulary::limits::publish_ways_bound();
    assert_eq!((job.kind, job.deadline), (bound.kind, bound.deadline));
    let workspace = world.job_workspaces.get(&job.run.raw()).expect("scoped checkout");
    let [repository] = workspace.repositories.as_ref() else { panic!("one repository") };
    assert_eq!(repository.provider, forge_world::REPO);
    assert_eq!(
        repository.start,
        engine::ForgeStart::PublishWays { base: translate::commit(tip), branch: branch.into() }
    );
    assert!(repository.prefixes.is_empty() && repository.push.is_none() && repository.save.is_none());
    assert!(repository.landing.is_none() && repository.copy.is_none() && workspace.documents.is_none());
    assert!(!repository.delivers);
    let tasks::Party::Task(task) = live_task(world, job.run.raw()).requester else {
        panic!("a forge procedure owns the job")
    };
    let procedure = live_task(world, task);
    assert_eq!(procedure.executor(), tasks::Executor::Procedure { connector: 1, code: forge_top::PUBLISH_WAYS_CODE });
    assert!(procedure.recipe.is_none());
    let request = assigned_request(world, task, &job);
    (job, request)
}

fn save_head(world: &mut World, tip: u64, request: &WriteRequest) -> u64 {
    let edits = request.files.iter().map(|file| (file.path.as_ref(), file.text.as_ref())).collect::<Vec<_>>();
    let files = world.files_with(tip, &edits);
    fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(tip), None, files, &request.message)
        .expect("judged files with the pinned tree")
}

fn publication_admit(
    world: &mut World,
    job: &host::JobAssignment,
    branch: &[u8],
    tip: u64,
    head: u64,
) -> temper_protocol_worker_wire::v1::Answer {
    use temper_protocol_worker_wire::v1::{AdmitPublication, Ask};
    let repository = forge_world::REPO;
    world
        .ask_worker(
            (CHANNEL, job.run.raw(), job.attempt.raw()),
            &Ask::AdmitPublication(AdmitPublication {
                tag: forge_top::tag(repository.forge, repository.repository),
                branch: branch.into(),
                base: translate::commit(tip),
                commit: translate::commit(head),
            }),
        )
        .expect("publication answer")
}

fn create_ways(world: &mut World, branch: &[u8], commit: u64) -> raw::Answer {
    world.external(1, raw::Op::Git(raw::Git::Create { branch: branch.into(), commit }))
}

// Upload the proposed object with the fake's absent-ref lease, not an update.
fn push_new_ways(world: &mut World, branch: &[u8], commit: u64) -> raw::Answer {
    world.external(1, raw::Op::Git(raw::Git::PushNew { branch: branch.into(), commit }))
}

fn return_publication(
    world: &mut World,
    job: &host::JobAssignment,
    outcome: temper_protocol_worker_wire::v1::Publication,
) {
    use temper_protocol_worker_wire::{encode_publish_ways_result, v1::PublishWaysResult};
    let finish = world.protocol.answer_job(
        CHANNEL,
        job.run.raw(),
        job.attempt.raw(),
        host::JobEnding::Finished {
            result: encode_publish_ways_result(&PublishWaysResult { outcome }),
            work: host::Work { left: None, saved: None },
        },
    );
    world.send(finish);
}

fn published(world: &mut World, job: &host::JobAssignment, branch: &[u8], tip: u64, head: u64) {
    use temper_protocol_worker_wire::v1 as worker;
    assert_eq!(publication_admit(world, job, branch, tip, head), worker::Answer::PublicationAdmitted);
    assert_eq!(push_new_ways(world, branch, head), raw::Answer::PushNew { existing: None });
    return_publication(world, job, worker::Publication::Pushed(worker::Commit { commit: translate::commit(head) }));
}

fn receipt(world: &mut World, tag: Token, branch: &[u8], head: u64) -> engine::ApplicationAnswer {
    let expected = forge_top::WaysPushed { branch: branch.into(), commit: translate::commit(head) };
    let answer = ways::until(world, "publication receipt", |world| {
        world
            .adopted
            .iter()
            .find(|answer| **answer == forge_top::ApplicationOutcome::WaysPushed(expected.clone()))
            .cloned()
            .map(engine::ApplicationAnswer::Adopt)
            .or_else(|| {
                world.work_answers.as_ref()?.iter().find(|(to, _)| *to == tag).map(|(_, answer)| answer.clone())
            })
    });
    assert_eq!(answer, engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::WaysPushed(expected)));
    let bytes = temper_engine_service_vocabulary::family::answer(
        Some(answer.clone()),
        &w::CEILINGS,
        &jig_client_protocol_wire::CEILINGS,
    )
    .expect("encode publication receipt");
    let wire =
        <w::Answer as w::Record>::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("client's decode");
    assert_eq!(
        wire.outcome,
        w::Outcome::WaysPushed(w::WaysPushed { branch: branch.into(), commit: translate::commit(head) })
    );
    assert_eq!(world.fake.branch(PUBLISH_REPO, branch), Some(head));
    answer
}

#[test]
fn no_diff_save_publishes_judged_files_and_replays_its_receipt_after_restart() {
    let mut world = no_diff_home();
    let tip = world.main_tip();
    for branch in [b"ways-2".as_slice(), b"ways-10", b"ways-not-a-number"] {
        assert_eq!(create_ways(&mut world, branch, tip), raw::Answer::Branch(raw::Created::Created));
    }
    let writes = world.writes.len();
    let value = request(&[b"land"], None, &[]);
    let judged = ways::compose(&mut world, &[b"land"], None, &[]).written();
    save_started(&mut world, 115, &value);
    let child = ways::until(&mut world, "the allocated publication is durable", |world| {
        world.store.rows.values().find_map(|r| {
            let Record::Forge { row, .. } = r else { return None };
            let forge_top::Stored::Application { outcome: forge_top::ApplicationOutcome::WaysWriting(write), .. } =
                row.as_ref()
            else {
                return None;
            };
            write.target.as_ref()?.job
        })
    });
    assert_eq!(world.jobs, []);
    prepared_landing::restart(&mut world);
    world.renew_sign_in();
    let tag = save_started(&mut world, 115, &value);
    publication_worker(&mut world);
    let (job, write) = publication_job(&mut world, tip, b"ways-11");
    assert_eq!(job.run.raw(), child, "same key resumes the recorded job");
    assert_eq!(
        write.files.iter().map(|file| (&file.path, &file.text)).collect::<Vec<_>>(),
        judged.iter().map(|file| (&file.path, &file.bytes)).collect::<Vec<_>>()
    );
    assert!(world.adopted.iter().all(|answer| !matches!(answer, forge_top::ApplicationOutcome::WaysPushed(_))));
    let head = save_head(&mut world, tip, &write);
    published(&mut world, &job, b"ways-11", tip, head);
    let answer = receipt(&mut world, tag, b"ways-11", head);
    assert_eq!(world.main_tip(), tip);
    let tree = &world.fake.object(head).expect("published head").tree;
    for file in &write.files {
        assert_eq!(tree.get(&file.path), Some(&file.text));
    }
    for (path, text) in PRESERVED {
        assert_eq!(tree.get(*path).map(AsRef::as_ref), Some(*text));
    }
    prepared_landing::restart(&mut world);
    world.renew_sign_in();
    assert_eq!(apply(&mut world, 115, &value), answer);
    assert_eq!(world.jobs, []);
    assert!(ways::watch_ways(&mut world).writing.is_none());
    publication_worker(&mut world);
    let tag = save_started(&mut world, 116, &value);
    let (job, write) = publication_job(&mut world, tip, b"ways-12");
    let head = save_head(&mut world, tip, &write);
    published(&mut world, &job, b"ways-12", tip, head);
    receipt(&mut world, tag, b"ways-12", head);
    assert!(
        world.store.rows.values().all(
            |row| !matches!(row, Record::Forge { row, .. } if matches!(row.as_ref(), forge_top::Stored::Change(_)))
        )
    );
    assert_eq!((world.writes.len(), world.merges), (writes, 0));
    for branch in [b"ways-2".as_slice(), b"ways-10", b"ways-not-a-number"] {
        assert_eq!(world.fake.branch(PUBLISH_REPO, branch), Some(tip));
    }
    assert_eq!(
        world.external(
            1,
            raw::Op::Git(raw::Git::Push { branch: b"main".as_slice().into(), commit: head, expected: Some(tip) })
        ),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    ways::until(&mut world, "the person's landing is judged", |world| {
        world
            .root
            .project_temper_revision(PROJECT)
            .filter(|row| row.commit == Some(translate::commit(head)) && row.refused.is_none())
            .cloned()
    });
    world.close();
}

fn assert_fault(world: &mut World, tag: Token, fault: &[u8]) {
    let answer = ways::until(world, "publication fault", |world| {
        world.work_answers.as_ref()?.iter().find(|(to, _)| *to == tag).map(|(_, answer)| answer.clone())
    });
    assert_eq!(answer, self::fault(fault));
}

#[test]
fn no_diff_save_refuses_bad_batches_denied_roles_and_incomplete_listings() {
    use skein_forge::api::{Error, Excess, Read};
    use temper_protocol_worker_wire::v1 as worker;
    let mut world = no_diff_home();
    let tip = world.main_tip();
    let malformed = request(&[b"land"], None, &[(LAND_PATH, b"not TOML")]);
    assert!(matches!(nothing(&mut world, 115, &malformed), engine::ApplicationAnswer::WaysRefused { .. }));
    let value = request(&[b"land"], None, &[]);
    let owner = world.signed_in;
    paths::sign_in_reader(&mut world);
    assert!(matches!(
        nothing(&mut world, 116, &value),
        engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::CoreRefused(_))
    ));
    world.signed_in = owner;
    world
        .scripted_forge_reads
        .push((Read::Branches { prefix: b"ways-".as_slice().into() }, Err(Error::TooLarge(Excess::unnamed()))));
    publication_worker(&mut world);
    let tag = save_started(&mut world, 117, &value);
    assert_fault(&mut world, tag, b"the forge could not list all ways branches for Save");
    world.scripted_forge_reads.clear();
    assert_eq!(world.jobs, []);
    assert_eq!(world.fake.branch(PUBLISH_REPO, b"ways-1"), None);

    let tag = save_started(&mut world, 118, &value);
    let (job, write) = publication_job(&mut world, tip, b"ways-1");
    let head = save_head(&mut world, tip, &write);
    assert!(matches!(publication_admit(&mut world, &job, b"ways-2", tip, head), worker::Answer::Unadmitted(_)));
    // Even a forged success after a denied destination has no admitted proposal.
    return_publication(
        &mut world,
        &job,
        worker::Publication::Pushed(worker::Commit { commit: translate::commit(head) }),
    );
    assert_fault(&mut world, tag, b"the Save did not publish a branch");
    assert_eq!(world.fake.branch(PUBLISH_REPO, b"ways-1"), None);
    assert_eq!(world.fake.branch(PUBLISH_REPO, b"ways-2"), None);
    world.close();
}

#[test]
fn no_diff_save_holds_a_lost_publication_reply_across_restart() {
    use temper_protocol_worker_wire::v1 as worker;
    let mut world = no_diff_home();
    let tip = world.main_tip();
    let value = request(&[b"land"], None, &[]);
    let tag = save_started(&mut world, 115, &value);
    publication_worker(&mut world);
    let (job, write) = publication_job(&mut world, tip, b"ways-1");
    let head = save_head(&mut world, tip, &write);
    assert_eq!(publication_admit(&mut world, &job, b"ways-1", tip, head), worker::Answer::PublicationAdmitted);
    assert_eq!(push_new_ways(&mut world, b"ways-1", head), raw::Answer::PushNew { existing: None });
    let failed = world.protocol.answer_job(
        CHANNEL,
        job.run.raw(),
        job.attempt.raw(),
        host::JobEnding::Failed {
            failure: host::JobFailure::Undelivered(host::DeliveryOutcome::Failed),
            detail: b"Create response lost".as_slice().into(),
            work: host::Work { left: None, saved: None },
        },
    );
    world.send(failed);
    let words =
        b"The publication reply for ways-1 was lost: its proposed head is present, but that does not confirm creation";
    assert_fault(&mut world, tag, words);
    prepared_landing::restart(&mut world);
    world.renew_sign_in();
    assert_eq!(apply(&mut world, 115, &value), fault(words));
    assert_eq!(world.jobs, []);
    assert_eq!(world.fake.branch(PUBLISH_REPO, b"ways-1"), Some(head));
    assert_eq!(world.fake.branch(PUBLISH_REPO, b"ways-2"), None);
    world.close();
}

pub(crate) fn competing_saves(same_head: bool, key: u8, gap: u64) {
    use temper_protocol_worker_wire::v1 as worker;
    let mut world = no_diff_home();
    let tip = world.main_tip();
    let value = request(&[b"land"], None, &[]);
    let other = request(&[b"land", b"change"], None, &[]);
    publication_worker(&mut world);
    let first = save_started(&mut world, key, &value);
    for _ in 0..gap {
        world.tick();
    }
    let second = save_started(&mut world, key + 1, &other);
    let (job, write) = publication_job(&mut world, tip, b"ways-1");
    let head = save_head(&mut world, tip, &write);
    for _ in 0..gap {
        world.tick();
    }
    assert!(world.jobs.is_empty(), "the other key cannot allocate yet");
    assert_eq!(publication_admit(&mut world, &job, b"ways-1", tip, head), worker::Answer::PublicationAdmitted);
    let external = if same_head { head } else { tip };
    assert_eq!(push_new_ways(&mut world, b"ways-1", external), raw::Answer::PushNew { existing: None });
    assert_eq!(push_new_ways(&mut world, b"ways-1", head), raw::Answer::PushNew { existing: Some(external) });
    return_publication(&mut world, &job, worker::Publication::Exists);
    let (job, retry) = publication_job(&mut world, tip, b"ways-2");
    assert_eq!(retry, write);
    published(&mut world, &job, b"ways-2", tip, head);
    receipt(&mut world, first, b"ways-2", head);
    let (job, write) = publication_job(&mut world, tip, b"ways-3");
    let head = save_head(&mut world, tip, &write);
    published(&mut world, &job, b"ways-3", tip, head);
    receipt(&mut world, second, b"ways-3", head);
    assert_eq!(world.fake.branch(PUBLISH_REPO, b"ways-1"), Some(external));
    world.close();
}

#[test]
fn an_unresolvable_diff_way_is_refused_not_replaced() {
    let ship = str::from_utf8(work::SHIP)
        .expect("ship TOML")
        .replace("priority = 7", "landing = { approvals = [{ role = 'owner', people = 16 }] }");
    let mut world = two_ways(true, ship.as_bytes());
    let value = request(held_offers(false), None, &[]);
    let answer = nothing(&mut world, 116, &value);
    let engine::ApplicationAnswer::WaysRefused { faults, past: 0 } = answer else { panic!("Save: {answer:?}") };
    let [why] = faults.as_ref() else { panic!("one resolution refusal: {faults:?}") };
    assert!(str::from_utf8(why).expect("refusal words").contains("requires 16 distinct known forge people"), "{why:?}");
    assert!(ways::watch_ways(&mut world).writing.is_none());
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
    let mut world = produce_world(&[]);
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
    // One stock run's allowance clears the model-priced minimum for opening a change.
    let amount = jig_domain_core::test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    let mut start = ways::start_request(amount, b"Ordinary change");
    start.from = Some(w::WorkFrom { branch: SOURCE.into(), at: None });
    let answer = super::work::start_source(&mut world, 104, start);
    let forge_top::WorkOutcome::Started { task: ordinary, way, .. } = answer else { panic!("start: {answer:?}") };
    assert_eq!(way.as_ref(), b"land");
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
    assert_eq!((world.root.deployment().tasks, world.writes.len()), before, "write-ways reply {answer:?}");
    answer
}

#[test]
fn a_bad_batch_keeps_the_previews_fault_and_an_equal_batch_opens_nothing() {
    let mut world = own_home();
    let files = [(STOCK_PATH, b"not TOML".as_slice()), (b".temper/ci.toml".as_slice(), b"outside".as_slice())];
    let value = request(OWN_OFFER, OWN_DEFAULT, &files);
    let preview = ways::preview(&mut world, OWN_OFFER, OWN_DEFAULT, &files).expect("read batch");
    let [way_fault] = preview.ways[1].faults.as_ref() else { panic!("the offered change way's fault") };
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
    // Valid ways can have files without appearing in the offer. Pad each with a TOML comment.
    let paths = [
        STOCK_PATH,
        b".temper/ways/variant-a.toml",
        b".temper/ways/variant-b.toml",
        b".temper/ways/variant-c.toml",
        b".temper/ways/variant-d.toml",
        b".temper/ways/variant-e.toml",
        b".temper/ways/variant-f.toml",
        b".temper/ways/variant-g.toml",
    ];
    let file_bytes = usize::try_from(w::CEILINGS.batch_file_text).expect("client's per-file bound");
    let mut way = ways::stock_way(STOCK).to_vec();
    way.extend_from_slice(b"\n#");
    assert!(way.len() < file_bytes);
    way.resize(file_bytes - 1, b' ');
    way.push(b'\n');
    let files = paths.map(|path| (path, way.as_slice()));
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
    world.refuse_temper_reads(true);
    world.forge_reads = Some(Vec::new());
    world.adopt();
    world.until(Until::ForgeReplies);
    let tip = translate::commit(world.main_tip());
    assert!(world.forge_reads.as_ref().expect("record reads").iter().any(|(_, read)| {
        matches!(read, skein_forge::api::Read::File { head, path, .. } if *head == tip && path.as_ref() == b".temper")
    }));
    assert!(world.root.project_temper_revision(PROJECT).is_none_or(|row| row.number == 0 && row.commit.is_none()));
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

const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 1000;
const PRESERVED: &[(&[u8], &[u8])] = &[
    (b".temper/ci.toml", b"format = 1\n"),
    (b".temper/hooks/close", b"#!/bin/sh\nexit 0\n"),
    (b".temper/areas.toml", b"[[areas]]\nname = 'core'\nwords = 'The protocol'\n"),
];

fn produce_world(files: &[(&[u8], &[u8])]) -> World {
    write_world(files, Some(16))
}

pub(crate) fn write_world(files: &[(&[u8], &[u8])], forge_branches: Option<u32>) -> World {
    let mut world = work::method_world(unadopted_write_world(forge_branches), files);
    world.forge_reads = Some(Vec::new());
    world
}

pub(super) fn unadopted_write_world(forge_branches: Option<u32>) -> World {
    let mut world = World::configured_stock_limits_with(
        &goal_branch::stock_defaults(),
        &crate::stock::box_model(),
        &temper_engine_domain_world::forge_routes::box_limits(),
        StoryLimits {
            settings_owner: Some(forge_top::user_key(1, 7)),
            write_job: true,
            publish_job: true,
            create_branches: true,
            forge_branches,
            landing_deployment: Some(Box::new([engine::LandingRule {
                sets: Box::new([]),
                connector: 0,
                kind: 4,
                enforce: true,
                pattern: authority::Pattern {
                    segments: Box::new([b"forge".as_slice().into()]),
                    last: authority::Last::Open(Box::new([])),
                },
                ci: false,
                up_to_date: false,
                pull_request: true,
                gates: Box::new([]),
                approvals: Box::new([]),
            }])),
            ..StoryLimits::default()
        },
    );
    world.fake_env.limits.limits.files = 16;
    // A first write installs the stock charter text in full.
    world.fake_env.limits.limits.content_bytes = 16_384;
    fake::grant(&mut world.fake, b"org/repo", 7, raw::Permission::Write);
    world
}

fn write_worker(world: &mut World) {
    world.send(protocol::lost(CHANNEL));
    let run_spend = jig_domain_core::test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal_closes::hello_goal_worker_with_slots(
        world,
        CHANNEL,
        0,
        run_spend,
        Box::new([temper_engine_service_vocabulary::limits::write_bound()]),
        2,
    );
}

fn job_children(world: &World, change: u64) -> Vec<u64> {
    world
        .store
        .rows
        .values()
        .filter_map(|record| {
            let Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row))) =
                record
            else {
                return None;
            };
            (row.requester == tasks::Party::Task(change)
                && row.executor() == (tasks::Executor::Job { kind: forge_top::WRITE_KIND }))
            .then_some(row.number)
        })
        .collect()
}

fn written_task(world: &World, task: u64) -> &tasks::TaskRecord {
    if let Some(row) = goal_landing::ended(world, task) {
        return row;
    }
    live_task(world, task)
}

pub(super) fn written_job(world: &mut World, task: u64, tip: u64, restart: bool) -> host::JobAssignment {
    use temper_engine_domain_forge_change::Delegate;
    for _ in 0..STEPS {
        if world.store.change(task).is_some_and(|row| row.delegate.is_some()) {
            break;
        }
        world.tick();
    }
    let row =
        world.store.change(task).unwrap_or_else(|| panic!("expected a change: {:?}", written_task(world, task).phase));
    let (child, kind) = row.delegate.unwrap_or_else(|| {
        panic!(
            "expected a producing job: {:?}, effect {:?}, writes {:?}, task {:?}, reads {:?}",
            row.change.state,
            row.effect,
            world.writes,
            written_task(world, task).phase,
            world.forge_reads.as_ref().map(|reads| &reads[reads.len().saturating_sub(5)..])
        );
    });
    assert_eq!(kind, Delegate::Produce);
    assert_eq!(job_children(world, task), [child]);
    assert_eq!((row.pull, row.change.last_head), (None, None));
    let root = jig_domain_core::test_access::core(world.root.test_engine())
        .tasks
        .run_context(task)
        .expect("the producing change has a run context")
        .root;
    assert_eq!(row.branch.as_ref(), format!("temper/{root}/c{task}").as_bytes());
    assert_eq!(world.fake.branch(b"org/repo", &row.branch), Some(tip));
    assert!(world.jobs.is_empty(), "the branch is made before a worker connects");
    if restart {
        prepared_landing::restart(world);
        assert_eq!(light_rules::change_row(world, task).delegate, Some((child, kind)));
    }
    write_worker(world);
    for _ in 0..STEPS {
        if !world.jobs.is_empty() {
            break;
        }
        world.tick();
    }
    assert!(!world.jobs.is_empty(), "write job not assigned: {:?}", written_task(world, child).phase);
    let job = world.jobs.remove(0);
    assert_eq!(job.run.raw(), child);
    let bound = temper_engine_service_vocabulary::limits::write_bound();
    assert_eq!((job.kind, job.deadline), (bound.kind, bound.deadline));
    assert!(world.assigned.is_empty(), "a written change has no producing agent");
    let workspace = world.job_workspaces.get(&child).expect("write checkout");
    let [repository] = workspace.repositories.as_ref() else { panic!("only the home is checked out") };
    assert_eq!(repository.name.as_ref(), b"repo");
    assert_eq!(repository.provider, forge_world::REPO);
    assert_eq!(repository.start, engine::ForgeStart::Commit(translate::commit(tip)));
    assert_eq!(repository.expected, Some(translate::commit(tip)));
    assert_eq!(repository.push.as_deref(), Some(row.branch.as_ref()));
    assert!(repository.prefixes.is_empty() && repository.save.is_none() && repository.landing.is_none());
    assert!(repository.copy.is_none() && !repository.delivers && workspace.documents.is_none());
    job
}

pub(super) fn assigned_request(world: &World, task: u64, job: &host::JobAssignment) -> WriteRequest {
    use temper_protocol_worker_wire::v1::{self, Record as WorkerRecord};
    let parameters = &written_task(world, task).spec.parameters;
    let encoded = forge_top::routing::written_parameter(parameters).expect("parameter 24");
    let mut reader = skein_lib::Reader::new(&job.spec);
    let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut reader).expect("write job spec");
    assert!(reader.is_empty());
    assert_eq!(spec.request, decode_written_parameter(encoded).expect("decoded parameter"));
    assert!(spec.command.is_empty() && !spec.refusal && !spec.outdated);
    decode_write_request(&spec.request).expect("write request")
}

fn push_written(world: &mut World, task: u64, tip: u64, job: &host::JobAssignment) -> (u64, WriteRequest) {
    let request = assigned_request(world, task, job);
    let mut tree: std::collections::BTreeMap<_, _> = world
        .fake
        .object(tip)
        .expect("checkout tree")
        .tree
        .iter()
        .map(|(path, text)| (path.clone(), text.clone()))
        .collect();
    for file in &request.files {
        tree.insert(file.path.clone(), file.text.clone());
    }
    let files = tree.into_iter().map(|(path, content)| raw::File { path, content }).collect();
    let head = fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(tip), None, files, &request.message)
        .expect("a commit with just the requested files over the base");
    let branch = light_rules::change_row(world, task).branch;
    world.job_push(CHANNEL, job, &branch, head, 1);
    prepared_landing::ended(world, job);
    (head, request)
}

fn wait_owner(world: &mut World, task: u64) -> forge_top::ChangeRow {
    for _ in 0..STEPS {
        let row = light_rules::change_row(world, task);
        if row.owner_ask.is_some() {
            return row;
        }
        world.tick();
    }
    let row = light_rules::change_row(world, task);
    panic!("no owner ask in {:?}: {:?}", row.change.state, written_task(world, task).phase);
}

fn land_written(world: &mut World, value: &w::Requesting, title: &[u8], restart: bool) {
    use skein_forge::api::{Read, Write};
    let tip = world.fake.branch(b"org/repo", b"main").expect("landing tip");
    let task = open(&apply(world, 109, value));
    let requester = written_task(world, task).requester;
    let brief = written_task(world, task).spec.words.clone();
    let job = written_job(world, task, tip, restart);
    let (head, request) = push_written(world, task, tip, &job);
    let commit = translate::commit(head);
    // The test forge's CI is silent. The selected stock way requires it, before sign-off.
    assert_eq!(
        world.external(
            1,
            raw::Op::Write(raw::Write::Status {
                commit: head,
                context: b"build".as_slice().into(),
                state: raw::Check::Passed,
                description: Box::new([]),
                link: Box::new([]),
            })
        ),
        raw::Answer::Done
    );
    let row = wait_owner(world, task);
    let ask = row.owner_ask.expect("owner sign-off ask");
    assert_eq!(ask.head, commit);
    assert_eq!(row.change.last_head, Some(commit));
    assert_eq!(world.merges, 0, "an unapproved write must not land");
    owner_ask::sign_off_wait(world, task, ask.task);
    let pulls: Vec<_> = world
        .writes
        .iter()
        .filter_map(|write| match write {
            Write::OpenPull { title, body, head, base } if head == &row.branch => {
                Some((title.as_ref(), body.as_ref(), base.as_ref()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(pulls, [(title, brief.as_ref(), b"main".as_slice())]);
    let raw::Answer::Comparison { files, commits, merge_base, contains_base, .. } =
        world.external(1, raw::Op::Read(raw::Read::Compare { base: tip, head, page: 1, limit: 16 }))
    else {
        panic!("compare the contents of the write with the checkout")
    };
    assert!(contains_base);
    assert_eq!((commits.as_ref(), merge_base), (&[head][..], Some(tip)));
    assert_eq!(
        files.iter().map(|file| (file.path.as_ref(), file.after.as_deref())).collect::<Vec<_>>(),
        request.files.as_slice().iter().map(|file| (file.path.as_ref(), Some(file.text.as_ref()))).collect::<Vec<_>>()
    );
    // The branch has not landed; this read is the check of the pull's own head, not a home refresh.
    assert!(world.forge_reads.as_ref().expect("recording forge reads").iter().any(|(_, read)|
        matches!(read, Read::File { head, path, .. } if *head == commit && path.as_ref() == b".temper/ways.toml")));
    owner_ask::approve(world, ask.task);
    let landed = prepared_landing::landed(world, task);
    assert_eq!(landed.pull, row.pull);
    assert_eq!(
        landed.signed.iter().map(|signed| (tasks::Party::Person(signed.person), signed.head)).collect::<Vec<_>>(),
        [(requester, commit)]
    );
    assert_eq!(world.merges, 1);
    assert_eq!(job_children(world, task), [job.run.raw()]);
    assert_eq!(
        world
            .writes
            .iter()
            .filter(|write| matches!(write, Write::OpenPull { head, .. } if head == &row.branch))
            .count(),
        1
    );
    let landing = world.fake.branch(b"org/repo", b"main").expect("landed tip");
    let tree = &world.fake.object(landing).expect("landed tree").tree;
    assert!(tree.iter().eq(world.fake.object(head).expect("judged tree").tree.iter()));
    for (path, text) in PRESERVED {
        assert_eq!(tree.get(*path).map(Box::as_ref), Some(*text));
    }
    let landed_ways = tree.get(b".temper/ways.toml".as_slice()).expect("landed ways.toml").clone();
    for _ in 0..STEPS {
        if let Some(revision) = world.root.project_temper_revision(PROJECT)
            && revision.commit == Some(translate::commit(landing))
        {
            let ways = revision.files.iter().find(|file| file.path.as_ref() == b".temper/ways.toml");
            assert!(revision.method, "the landed method becomes the home revision");
            assert_eq!(ways.expect("ways.toml in the home revision").bytes, landed_ways);
            return;
        }
        world.tick();
    }
    panic!("the landed method was not read: {:?}", world.root.project_temper_revision(PROJECT));
}

#[test]
fn a_first_write_job_survives_restart_and_lands_with_its_owners_sign_off() {
    let mut world = produce_world(PRESERVED);
    land_written(&mut world, &first(), ADD, true);
    world.close();
}

#[test]
fn a_running_projects_written_change_lands_with_its_owners_sign_off() {
    let files = ways::batch_files();
    let mut installed = installed(&files);
    installed.extend_from_slice(PRESERVED);
    let mut world = produce_world(&installed);
    let edited = [ways::stock_way(STOCK), b"\n# Project note\n"].concat();
    let value = request(OWN_OFFER, OWN_DEFAULT, &[(STOCK_PATH, &edited)]);
    land_written(&mut world, &value, EDIT, false);
    world.close();
}

#[test]
fn an_unchanged_write_job_ends_without_a_pull_request() {
    let mut world = produce_world(&[]);
    let tip = world.fake.branch(b"org/repo", b"main").unwrap();
    let task = open(&apply(&mut world, 109, &first()));
    let job = written_job(&mut world, task, tip, false);
    prepared_landing::ended(&mut world, &job);
    for _ in 0..STEPS {
        if goal_landing::ended(&world, task).is_some() {
            break;
        }
        world.tick();
    }
    let row = light_rules::change_row(&world, task);
    assert!(matches!(row.change.state, temper_engine_domain_forge_change::State::NoChange { .. }), "{row:?}");
    assert!(goal_landing::ended(&world, task).is_some());
    assert_eq!(row.pull, None);
    assert_eq!(world.fake.branch(b"org/repo", b"main"), Some(tip));
    world.close();
}

#[test]
fn a_failed_write_job_holds_its_change_without_opening_a_pull_request() {
    use temper_engine_domain_forge_change::{Cause, State};
    let mut world = produce_world(&[]);
    let tip = world.fake.branch(b"org/repo", b"main").unwrap();
    let task = open(&apply(&mut world, 109, &first()));
    let mut job = written_job(&mut world, task, tip, false);
    let child = job.run.raw();
    for retry in 0..=world.env.limits.tasks.retries.run.retries {
        if retry > 0 {
            job = prepared_landing::next_job(&mut world);
            assert_eq!(job.run.raw(), child);
        }
        let ending = world.protocol.answer_job(
            CHANNEL,
            child,
            job.attempt.raw(),
            host::JobEnding::Failed {
                failure: host::JobFailure::Failed,
                detail: b"could not write a file".as_slice().into(),
                work: host::Work { left: None, saved: None },
            },
        );
        world.send(ending);
    }
    for _ in 0..STEPS {
        if matches!(written_task(&world, task).phase, tasks::Phase::Held { .. })
            && matches!(light_rules::change_row(&world, task).change.state, State::Held { .. })
        {
            break;
        }
        world.tick();
    }
    let row = light_rules::change_row(&world, task);
    assert!(
        matches!(row.change.state, State::Held { ref hold, .. } if hold.cause == Cause::Failed),
        "{:?}",
        row.change.state
    );
    assert!(matches!(written_task(&world, task).phase, tasks::Phase::Held { .. }));
    assert_eq!(row.pull, None);
    assert_eq!(job_children(&world, task), [child]);
    world.close();
}
