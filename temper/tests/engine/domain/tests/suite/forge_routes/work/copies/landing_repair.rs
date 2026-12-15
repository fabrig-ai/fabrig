//! The copy's landing-gate repair (temper/docs/design/domain/copies/offers.md, 5 and 9).
use super::*;

const REPORT: &[u8] =
    b"gate.clippy\ntest temper-service.tests room::wake_pins::stock_wakes_keep_their_paragraphs_and_room\n";
const REPORT_FILE: &[u8] = b"failures";

fn host_jobs(world: &mut World) {
    let mut hello = protocol::hello_with(CHANNEL, 0, 3, stock_bounds(), Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: declared, .. }, .. }) =
        &mut hello
    else {
        panic!("worker hello");
    };
    declared.jobs = Box::new([protocol::prepare_bound(), temper_engine_service_vocabulary::limits::finish_bound()]);
    world.send(hello);
}

fn red_landing() -> (World, u64, u64, u64, engine::Assignment) {
    use temper_engine_domain_world::{forge_routes::box_limits, starting::stock_defaults};
    let world = World::configured_stock_turn_with(
        &stock_defaults(),
        &stock::box_model(),
        &box_limits(),
        StoryLimits {
            dispatch_by_test: true,
            branch_hooks: true,
            forge_statuses: Some(12),
            dispatch_tests: Some(REPORT_FILE),
            forge_branches: Some(12),
            forge_commits: Some(32),
            ..StoryLimits::default()
        },
    );
    let mut world = adopted(world.with_finish_job());
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    host_jobs(&mut world);
    let (holder, _, _) = started(begin_chat(&mut world, 181, chat_request()), b"chat");
    let first = first_turn(&mut world, holder);
    let branch = first.workspace.repositories[0].push.clone().expect("copy ref");
    let red = world.run_push_edit(&first, &branch, REPORT_FILE, REPORT, 1);
    assert!(matches!(deliver_saved(&mut world, &first, red), wire::Landing::Landed(_)));
    super::super::super::goal_landing::status(&mut world, red, raw::Check::Passed);
    let answer = application(
        &mut world,
        182,
        182,
        Application::AcceptOffer(forge_top::AcceptOffer {
            project: PROJECT,
            task: holder,
            offer: 1,
            budget: forge_top::OpenBudget::AsAllowed,
        }),
    );
    let ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change }) = answer else {
        panic!("accept opening: {answer:?}");
    };
    world.tick_interval = skein_lib::Duration::from_secs(1);
    for _ in 0..1200 {
        if let Some(repair) =
            world.assigned.iter().find(|run| run.task == holder && run.attempt != first.attempt).cloned()
        {
            return (world, holder, change, red, repair);
        }
        advance(&mut world, holder);
    }
    failure(&world, change, "no automatic copy repair");
}

fn advance(world: &mut World, holder: u64) {
    if let Some(review) = world
        .assigned
        .iter()
        .find(|run| {
            run.task != holder && test_access::core(world.root.test_engine()).tasks.task(run.task).is_some_and(|row| {
                matches!(row.phase, tasks::Phase::Active(tasks::Active::Running { attempt }) if attempt == run.attempt)
                    && matches!(row.contract, tasks::Contract::Verdict { .. })
            })
        })
        .cloned()
    {
        let result = tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 1,
            fields: Box::new([]),
            words: b"Approved".as_slice().into(),
        };
        let answer = world.protocol.answer(
            CHANNEL,
            review.task,
            review.attempt,
            0,
            tasks::End::Finished { result, cancel_delegates: false },
            engine::Parts::none(),
        );
        world.send(answer);
    }
    world.prepare_tick();
}

fn failure(world: &World, change: u64, message: &str) -> ! {
    let row = world.store.change(change).expect("handed change");
    let landings = world
        .store
        .rows
        .values()
        .filter_map(|record| {
            let Record::Forge { row } = record else { return None };
            let forge_top::Stored::Landing(row) = row.as_ref() else { return None };
            Some((&row.landing.phase, &row.waiting, &row.landing.members, &row.gate_hold, &row.job))
        })
        .collect::<Vec<_>>();
    panic!("{message}: {:?} ({:?}); leases: {:?}; landings: {landings:?}", row.change.state, row.asks, world.jobs);
}

#[test]
fn a_landing_failure_wakes_its_chat_with_both_failures_and_the_accepted_repair_regates() {
    let (mut world, holder, change, red, repair) = red_landing();
    let row = world.store.change(change).expect("handed change");
    let head = translate::commit(red);
    let change::State::WaitingCopy { holder: owner, head: repair_head, why } = &row.change.state else {
        panic!("the copy is responsible for repairing the landing gate: {:?}", row.change.state);
    };
    assert_eq!((*owner, *repair_head), (holder, head));
    assert!(matches!(why, change::Repair::LandingAt { gate: 0, .. }));
    assert!(row.delegate.is_none());
    assert!(!matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }));
    let receipt = world
        .store
        .rows
        .values()
        .find_map(|record| {
            let Record::Forge { row } = record else { return None };
            let forge_top::Stored::Receipt { receipt, .. } = row.as_ref() else { return None };
            (!receipt.passed).then(|| receipt.clone())
        })
        .expect("attributed receipt");
    assert_ne!(receipt.candidate, head, "the landing tests a candidate, not the repair's merge base");
    let item = &repair.workspace.repositories[0];
    let branch = item.push.clone().expect("copy ref");
    assert_eq!(item.start, engine::ForgeStart::Merge { branch: branch.clone(), base: head });
    let words = std::str::from_utf8(super::super::super::ci_words(&repair)).expect("failure evidence in repair brief");
    assert!(words.contains("Gate: gate"), "{words}");
    assert!(words.contains(std::str::from_utf8(&receipt.run.url).unwrap()), "{words}");
    assert!(words.contains("Failed test: gate.clippy"), "{words}");
    assert!(
        words.contains(
            "Failed test: test temper-service.tests room::wake_pins::stock_wakes_keep_their_paragraphs_and_room"
        ),
        "{words}"
    );
    let candidate = String::from_utf8(engine::commit_text(&receipt.candidate).into_vec()).unwrap();
    let job = receipt.jobs.first().expect("failed job");
    assert!(
        words.contains(&format!(
            "read_ci what=job commit={candidate} run={} job={} attempt={}",
            receipt.run.id, job.job, job.attempt
        )),
        "{words}"
    );
    world.scripted_read_inbox(&repair);
    let repaired = world.run_push_edit(&repair, &branch, REPORT_FILE, b"", 1);
    let offer = admit_delivery(&mut world, &repair, repaired, offer_facts(wire::FinishHook::Same, Some(b"land"), None));
    let parts = offer_parts(&mut world, &repair, repaired);
    let mut event = world.protocol.answer(CHANNEL, repair.task, repair.attempt, 0, tasks::End::Parked, parts);
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        panic!("park after the read fence")
    };
    answer.turns = 1;
    answer.read = repair.messages.last().map(|word| Token::new(word.number));
    world.send(event);
    wait_offer(&mut world, holder, offer.number, translate::commit(repaired));
    let offer = copy(&world, holder).offer.as_ref().expect("repair offer");
    assert_eq!(offer.repairs, Some(forge_top::CopyRepair { change, head }));
    assert!(world.jobs.iter().all(|job| job.kind.0 != forge_top::FINISH_KIND));
    let request = forge_top::AcceptOffer {
        project: PROJECT,
        task: holder,
        offer: offer.number,
        budget: forge_top::OpenBudget::AsAllowed,
    };
    let accepted = ApplicationAnswer::Adopt(ApplicationOutcome::OfferLanding { task: change });
    assert_eq!(application(&mut world, 183, 183, Application::AcceptOffer(request)), accepted);
    read_applying_repair(&mut world, holder, change, request.offer);
    finish_repair(&mut world, red, repaired, false);
    let repaired_head = translate::commit(repaired);
    for _ in 0..BOUND {
        if copy(&world, holder).change.is_some_and(|linked| linked.commit == Some(repaired_head)) {
            break;
        }
        world.tick();
    }
    assert_eq!(copy(&world, holder).change.expect("linked change").commit, Some(repaired_head));
    super::super::super::goal_landing::status(&mut world, repaired, raw::Check::Passed);
    for _ in 0..1200 {
        if copy(&world, holder).change.expect("linked change").landed {
            break;
        }
        advance(&mut world, holder);
    }
    if !copy(&world, holder).change.expect("linked change").landed {
        failure(&world, change, "repair did not pass fresh gates");
    }
    assert_eq!(world.merges, 1);
    assert_eq!(
        world.writes.iter().filter(|write| matches!(write, skein_forge::api::Write::Dispatch { .. })).count(),
        2
    );
    world.close();
}

fn read_applying_repair(world: &mut World, holder: u64, change: u64, offer: u32) {
    let run = say(world, holder, 184);
    let answer = world.scripted_call(
        &run,
        1,
        engine::Tool::ReadTask { task: change, field: jig_domain_core::reads::TaskTextField::Specification, from: 0 },
    );
    let rendered = temper_engine_smith::answer(&answer);
    let words = std::str::from_utf8(rendered.text()).expect("UTF-8 task read");
    assert!(words.contains(&format!("Repair offer {offer} accepted; applying repair to change {change}.")), "{words}");
    reply(world, &run, engine::Parts::none());
}

#[test]
fn a_landing_failure_keeps_one_wake_across_restart_and_returns_to_temper_when_the_chat_closes() {
    let (mut world, holder, change, red, repair) = red_landing();
    world.scripted_read_inbox(&repair);
    world.drain_cut();
    let before = copy(&world, holder).repair_holding.clone().expect("waking holding");
    let saved = world.store.change(change).expect("waiting change").copy_landing_repair.expect("failure evidence");
    world.tick_interval = skein_lib::Duration::from_millis(100);
    world.restart_same();
    world.until(Until::Ready);
    assert_eq!(copy(&world, holder).repair_holding.as_ref(), Some(&before));
    assert_eq!(world.store.change(change).expect("restored change").copy_landing_repair.as_ref(), Some(&saved));
    assert!(world.assigned.iter().filter(|run| run.task == holder).all(|run| run.attempt <= repair.attempt));
    assert_eq!(world.store.change(change).expect("restored change").asks.len(), 0);
    cancel_task(&mut world, holder);
    for _ in 0..BOUND {
        if matches!(world.store.change(change).expect("open change").delegate, Some((_, change::Delegate::Repair(_)))) {
            break;
        }
        world.prepare_tick();
    }
    let row = world.store.change(change).expect("the person's change remains open");
    let Some((_, change::Delegate::Repair(change::Repair::LandingAt { candidate, .. }))) = row.delegate else {
        panic!("the attributed failure returns to normal repair: {:?}", row.change.state);
    };
    assert_ne!(candidate, translate::commit(red));
    assert_eq!(row.change.last_head, Some(translate::commit(red)));
    assert_eq!(row.change.repairs, 1);
    world.close();
}
