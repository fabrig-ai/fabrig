//! Findings blamed on a goal, milestone or piece (domain/red-findings.md, 10 and 10.1).
use super::*;
use forge_top::{FindingState, FindingsFilter};

fn document(world: &mut World, filter: FindingsFilter) -> forge_top::Findings {
    tiers::sign_in(world);
    let watcher = Token::new(world.env.now.as_nanos());
    world.oracle_documents.retain(|(got, _)| *got != watcher);
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher,
        sign_in: world.signed_in.expect("signed in"),
        subject: jig_domain_core::documents::Watched::Application {
            scope: people::ApplicationScope::Project(1),
            connector: 0,
            subject: Token::new(forge_top::findings_subject(1, filter).expect("bounded filter")),
        },
        window: jig_domain_core::documents::Window { rows: 128, after: None },
    }));
    until(world, LANDING_TICKS, "filtered findings document", |world| {
        world.oracle_documents.iter().any(|(got, _)| *got == watcher)
    });
    let (_, forge_top::Document::Findings(document)) =
        world.oracle_documents.iter().find(|(got, _)| *got == watcher).expect("delivered findings")
    else {
        panic!("findings document")
    };
    let document = document.clone();
    world.send(engine::Event::Party(engine::PartyInput::Unwatch { watcher }));
    world.until(Until::Ready);
    document
}

fn numbers(document: &forge_top::Findings) -> Vec<u32> {
    assert!(!document.cut);
    document.rows.iter().map(|row| row.number).collect()
}

pub(super) fn judged(world: &mut World, sequence: u64) {
    until(world, RUN_TICKS * 3, "landing verdict filed", |world| {
        tier(world).record.sequence == sequence && tier(world).posting.is_none()
    });
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one landed story follows the same owned and suspected findings through triage, clearing and reads"
)]
fn filtered_findings_keep_owned_and_suspected_reds_in_every_state_and_their_detail() {
    let (mut world, triager) = world_with_findings(temper_engine_domain_forge_change::Wait::Landed, 8);
    tiers::sign_in(&mut world);
    let milestone = milestones::milestone_with_budget(&mut world, 180, b"Blamed goals", 200);
    let goal = milestones::goal_with_budget(&mut world, 181, milestone, false, b"R2 First goal", 200);
    let owned_change = tiers::produce(&mut world, &goal, 94, b"failures", b"suite.alpha\n");
    judged(&mut world, 2);
    assert_eq!(findings(&world)[0].blame.as_ref().unwrap().strength, forge_top::BlameStrength::Owned);
    let owned = findings(&world)[0].number;

    // Admit the JUnit artifact with more than sixteen cases, as the tier's many story does.
    world.fake_env.limits.limits.body_bytes = 512;
    world.fake_env.limits.limits.content_bytes = 4096;
    // The next enumerated run assigns the many finding its remaining ids as suspected.
    let mut many = b"suite.alpha\n".to_vec();
    for number in 0..17 {
        many.extend_from_slice(format!("suite.beta{number}\n").as_bytes());
    }
    let suspected_change = tiers::produce(&mut world, &goal, 95, b"failures", &many);
    judged(&mut world, 3);
    let suspected = findings(&world).last().unwrap().number;
    assert!(findings(&world).last().unwrap().signature.as_ref().unwrap().many);
    fake::advance(
        &mut world.fake,
        &world.fake_env,
        b"org/repo",
        b"main",
        b"failures",
        b"suite.alpha\nsuite.beta0\n",
        1,
    )
    .unwrap();
    judged(&mut world, 4);
    assert_eq!(findings(&world).last().unwrap().blame.as_ref().unwrap().strength, forge_top::BlameStrength::Suspected);

    goal_landing::finish_goal(&mut world, &goal);
    tiers::sign_in(&mut world);
    let other_milestone = milestones::milestone_with_budget(&mut world, 182, b"Other goals", 100);
    let other_goal = milestones::goal_with_budget(&mut world, 183, other_milestone, false, b"R2 Other goal", 100);
    tiers::produce(&mut world, &other_goal, 96, b"failures", b"suite.alpha\nsuite.beta0\nsuite.other\n");
    judged(&mut world, 5);
    let other = findings(&world).last().unwrap().number;
    let triager = world.assigned.iter().find(|run| run.task == triager).unwrap().clone();
    let filed = world.scripted_call(
        &triager,
        501,
        engine::Tool::Finding(engine::FindingCall::File {
            kind: forge_top::FindingKind::Red,
            severity: forge_top::Severity::High,
            area: None,
            title: b"No blame".as_slice().into(),
            body: b"Not an after-landing verdict".as_slice().into(),
        }),
    );
    assert!(
        matches!(filed, engine::CallAnswer::Finding(answer) if matches!(answer.as_ref(), engine::FindingToolAnswer::Write(forge_top::FindingReply { result: Ok(_), .. })))
    );
    let unblamed = findings(&world).last().unwrap().number;
    assert!(findings(&world).last().unwrap().blame.is_none());

    assert_eq!(numbers(&document(&mut world, FindingsFilter::Goal(goal.task))), [suspected, owned]);
    assert_eq!(numbers(&document(&mut world, FindingsFilter::Milestone(milestone))), [suspected, owned]);
    assert_eq!(numbers(&document(&mut world, FindingsFilter::Goal(other_goal.task))), [other]);
    assert_eq!(numbers(&document(&mut world, FindingsFilter::Milestone(other_milestone))), [other]);
    assert!(document(&mut world, FindingsFilter::Goal(u64::from(u32::MAX))).rows.is_empty());
    assert!(document(&mut world, FindingsFilter::Milestone(u64::from(u32::MAX))).rows.is_empty());

    for (call, number, act) in [
        (502, owned, forge_top::Triage::Route(other_goal.task)),
        (503, suspected, forge_top::Triage::Drop(b"Not pursuing".as_slice().into())),
    ] {
        let answer =
            world.scripted_call(&triager, call, engine::Tool::Finding(engine::FindingCall::Triage { number, act }));
        assert!(
            matches!(answer, engine::CallAnswer::Finding(answer) if matches!(answer.as_ref(), engine::FindingToolAnswer::Write(forge_top::FindingReply { result: Ok(_), .. })))
        );
    }
    for (change, number) in [(owned_change, owned), (suspected_change, suspected)] {
        let piece = document(&mut world, FindingsFilter::Piece(change));
        assert_eq!(numbers(&piece), [number]);
        assert_eq!(piece.reds_owed, 1);
        assert_eq!(piece.rows[0].tests, if change == owned_change { Some(1) } else { None });
    }
    assert!(!numbers(&document(&mut world, FindingsFilter::Piece(other_goal.task))).contains(&owned));
    let filed_many = red_page(&mut world, suspected_change, None).unwrap();
    assert_eq!(
        filed_many.events[0].kind,
        client::RedEventKind::Filed { tests: None },
        "a later count does not rewrite the filing"
    );
    let routed_and_dropped = document(&mut world, FindingsFilter::Goal(goal.task));
    assert_eq!(numbers(&routed_and_dropped), [suspected, owned]);
    assert_eq!(routed_and_dropped.rows[0].state, FindingState::Dropped);
    assert_eq!(routed_and_dropped.rows[0].reason.as_deref(), Some(b"Not pursuing".as_slice()));
    assert_eq!(routed_and_dropped.rows[1].state, FindingState::Routed);
    assert_eq!(routed_and_dropped.rows[1].goal, Some(other_goal.task));
    assert_eq!(numbers(&document(&mut world, FindingsFilter::Milestone(milestone))), [suspected, owned]);

    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"failures", b"", 1).unwrap();
    judged(&mut world, 6);
    let cleared = document(&mut world, FindingsFilter::Goal(goal.task));
    assert_eq!(numbers(&cleared), [suspected, owned]);
    for row in &cleared.rows {
        let clearing = row.cleared.as_ref().unwrap();
        assert_eq!(clearing.tier.as_ref(), b"slow");
        assert_eq!(clearing.run, 6);
        let stored = findings(&world).into_iter().find(|finding| finding.number == row.number).unwrap();
        assert_eq!(clearing.at, stored.cleared.unwrap().at);
    }
    assert_eq!(numbers(&document(&mut world, FindingsFilter::Milestone(milestone))), [suspected, owned]);
    assert_eq!(
        numbers(&document(&mut world, FindingsFilter::Triage { state: None, mine: false })),
        [unblamed, other, suspected, owned]
    );
    assert_eq!(
        numbers(&document(&mut world, FindingsFilter::Triage { state: Some(FindingState::New), mine: false })),
        [unblamed, other]
    );
    let mine = world.scripted_call(
        &triager,
        504,
        engine::Tool::Finding(engine::FindingCall::List { state: None, mine: true }),
    );
    let engine::CallAnswer::Finding(mine) = mine else { panic!("mine list") };
    let engine::FindingToolAnswer::List(mine) = mine.as_ref() else { panic!("mine rows") };
    assert_eq!(numbers(mine), [unblamed]);

    let shown = world.scripted_call(&triager, 505, engine::Tool::Finding(engine::FindingCall::Show { number: owned }));
    let engine::CallAnswer::Finding(shown) = shown else { panic!("finding read") };
    let engine::FindingToolAnswer::Show { finding: Some(shown), .. } = shown.as_ref() else { panic!("finding detail") };
    assert_eq!(shown.row, cleared.rows[1]);
    assert_eq!(shown.blame, findings(&world)[0].blame);
}

use jig_domain_core::documents as docs;
use jig_protocol_engine_clients::ToApplication;
use skein_lib::Wall;
use temper_client_domain_forge::forge::findings as client;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_service_vocabulary::{family, forges::Forges};

const WINDOW: docs::Window = docs::Window { rows: 0, after: None };
const PROJECT: u32 = 1;

fn from_client(world: &mut World, input: ToApplication) {
    let mut event = family::to_root(
        &jig_protocol_config::Directories::working(),
        input,
        &Forges::with_capacity(0),
        None,
        &family::Deployment { welcome: false, owned: true, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .expect("a project-scoped red findings request");
    // The domain world mounts its forge at connector 0; the client family number is 1.
    if let engine::Event::Party(engine::PartyInput::Watch {
        subject: docs::Watched::Application { connector, .. },
        ..
    }) = &mut event
    {
        assert_eq!(*connector, wire::FORGE);
        *connector = 0;
    }
    world.send(event);
}

fn red_page(
    world: &mut World,
    task: u64,
    cursor: Option<Box<[u8]>>,
) -> Result<client::RedHistory, client::RedHistoryRefusal> {
    const REPLY: Token = Token::new(548);
    tiers::sign_in(world);
    let reply = ReplyTo::new(REPLY);
    from_client(
        world,
        ToApplication::Read {
            reply,
            sign_in: world.signed_in.expect("reader"),
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            record: client::red_history_read(PROJECT, task, cursor).expect("encode red events read"),
            scope: people::ApplicationScope::Project(PROJECT),
            window: WINDOW,
        },
    );
    until(world, LANDING_TICKS, "red events reply", |world| {
        world.documents_reads.iter().any(|(got, _)| *got == ReplyTo::new(REPLY))
    });
    let index =
        world.documents_reads.iter().position(|(got, _)| *got == ReplyTo::new(REPLY)).expect("the red read answered");
    let (_, answer) = world.documents_reads.remove(index);
    let bytes = family::forge_read(answer, b"", &w::CEILINGS).expect("encode red events reply");
    client::decode_red_history(&bytes).expect("decode red events reply")
}

fn watch_piece(world: &mut World, watcher: u64, task: u64) {
    tiers::sign_in(world);
    let filter = w::FindingsFilter::Piece(w::FindingsPiece { task });
    let watch = client::filtered_watching(PROJECT, filter, &w::CEILINGS).expect("encode piece watch");
    let jig_client::Watchable::Family { scope, record, .. } = watch else { panic!("forge findings watch") };
    assert_eq!(scope, jig_client::contract::Scope::Project(PROJECT));
    from_client(
        world,
        ToApplication::Watch {
            watcher: Token::new(watcher),
            sign_in: world.signed_in.expect("watcher"),
            family: record.family,
            version: record.version,
            record: record.bytes,
            scope: people::ApplicationScope::Project(PROJECT),
            window: WINDOW,
        },
    );
}

fn watched_piece(world: &mut World, watcher: u64) -> w::Findings {
    let watcher = Token::new(watcher);
    until(world, LANDING_TICKS, "piece findings document", |world| {
        world.oracle_documents.iter().any(|(got, _)| *got == watcher)
    });
    let at = world.oracle_documents.iter().position(|(got, _)| *got == watcher).expect("the piece watch answered");
    let (_, document) = world.oracle_documents.remove(at);
    world.send(engine::Event::Party(engine::PartyInput::Delivered { watcher }));
    let bytes = family::document(document, &Forges::with_capacity(0), &w::CEILINGS).expect("encode piece findings");
    wire::decode_findings(&bytes, &w::CEILINGS).expect("decode piece findings")
}

#[test]
fn a_custom_pieces_reds_move_to_exact_landing_members_and_clear_after_log_eviction() {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method, host_change_owner, start_change_owner};
    let wait = temper_engine_domain_forge_change::Wait::Landed;
    let mut world = tier_runs::findings_world_with(tier_runs::Tier { wait, ..tier_runs::Tier::default() });
    world.env.limits.forge.landings_kept = 2;
    let result_bytes = world.env.limits.tasks.result_bytes;
    let world = world.with_sign_in_lifetime(Duration::from_secs(3600));
    let mut world = change_method(world, ChangeOwner::Untracked, false, result_bytes);
    host_change_owner(&mut world);
    tiers::baseline(&mut world);
    let piece =
        start_change_owner(&mut world, 171, b"Coordinate the fix", tasks::TemplateBudget::AsAllowed { cap: Some(300) });
    let change = tiers::produce(&mut world, &piece, 94, b"failures", b"suite.alpha\nsuite.delta\nsuite.gamma\n");
    until(&mut world, RUN_TICKS * 3, "custom piece filed", |world| {
        !findings(world).is_empty() && tier(world).posting.is_none()
    });
    let red = findings(&world).into_iter().next().expect("filed red").clone();
    let blame = red.blame.as_ref().unwrap();
    assert_eq!(blame.strength, forge_top::BlameStrength::Owned);
    assert_eq!(blame.landings[0].members.as_ref(), [forge_top::BlamedMember { change, piece: Some(piece.task) }]);
    assert_eq!(blame.landings[0].goals.as_ref(), [], "not a stock or tracked goal");
    watch_piece(&mut world, 541, piece.task);
    watch_piece(&mut world, 542, change);
    for (watch, task) in [(541, piece.task), (542, change)] {
        let answer = watched_piece(&mut world, watch);
        assert_eq!((answer.reds_owed, answer.rows.len(), answer.rows.get(0).unwrap().number), (1, 1, red.number));
        assert_eq!(answer.rows.get(0).unwrap().tests, Some(3));
        let page = red_page(&mut world, task, None).unwrap();
        assert_eq!(
            page.events.as_ref(),
            [client::RedEvent {
                finding: red.number,
                at: red.at,
                kind: client::RedEventKind::Filed { tests: Some(3) },
            }]
        );
    }

    let other = start_change_owner(
        &mut world,
        172,
        b"Coordinate the next fix",
        tasks::TemplateBudget::AsAllowed { cap: Some(300) },
    );
    let next_change =
        tiers::produce(&mut world, &other, 95, b"failures", b"suite.alpha\nsuite.beta\nsuite.delta\nsuite.gamma\n");
    until(&mut world, RUN_TICKS * 3, "second red filed", |world| {
        findings(world).len() == 2 && tier(world).posting.is_none()
    });
    let next_red = findings(&world)[1].number;
    enclose_logged_piece(&mut world, blame.landings[0].commit, other.task);
    for (watch, task) in [(541, piece.task), (542, change), (543, next_change), (544, other.task)] {
        watch_piece(&mut world, watch, task);
        assert_eq!(watched_piece(&mut world, watch).reds_owed, 1);
    }
    move_blame(&mut world, next_red, blame.landings[0].commit);
    for watch in [541, 542] {
        let moved_to = watched_piece(&mut world, watch);
        assert_eq!(moved_to.reds_owed, 2);
        assert_eq!(moved_to.rows.iter().map(|row| row.number).collect::<Vec<_>>(), [next_red, red.number]);
    }
    for watch in [543, 544] {
        let moved_from = watched_piece(&mut world, watch);
        assert_eq!(moved_from.reds_owed, 0);
        assert!(moved_from.rows.is_empty());
    }
    let newest = tiers::produce(&mut world, &other, 96, b"component", b"additional change");
    until(&mut world, RUN_TICKS * 3, "third landing judged", |world| {
        let commit = tier_runs::merge(world, newest);
        log(world).landings.iter().any(|entry| {
            entry.commit == commit && entry.tiers.iter().all(|tier| tier.verdict != forge_top::LoggedVerdict::Verifying)
        })
    });
    assert!(
        !log(&world).landings.iter().any(|entry| entry.commit == blame.landings[0].commit),
        "the blamed landing has aged out"
    );
    assert!(red_page(&mut world, newest, None).unwrap().events.is_empty());
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"failures", b"", 1).unwrap();
    until(&mut world, RUN_TICKS * 3, "custom piece cleared", |world| {
        findings(world).iter().all(|row| row.cleared.is_some())
    });
    for (watch, task) in [(541, piece.task), (542, change)] {
        let answer = watched_piece(&mut world, watch);
        assert_eq!(answer.reds_owed, 0);
        assert!(answer.rows.get(0).unwrap().cleared.is_some());
        assert_eq!(red_page(&mut world, task, None).unwrap().events[0].kind, client::RedEventKind::Cleared);
    }
}

// Keep the landed piece as it was, with a different enclosing task as retained log evidence.
fn enclose_logged_piece(world: &mut World, commit: skein_forge::api::Commit, enclosing: u64) {
    world.drain_cut();
    let mut retained = log(world).clone();
    let landing = retained.landings.iter_mut().find(|landing| landing.commit == commit).expect("first landing kept");
    let work = landing.changes[0].work.as_mut().expect("custom piece in the log");
    work.inside = Some(forge_top::ChangeFrom { task: enclosing, title: b"Enclosing work".as_slice().into() });
    world
        .store
        .seed(Box::new([Record::Forge { row: Box::new(forge_top::Stored::LandingLog(retained)) }]), Box::new([]));
    world.restart_same();
    world.until(Until::Ready);
}

fn move_blame(world: &mut World, number: u32, commit: skein_forge::api::Commit) {
    tiers::sign_in(world);
    world.send(engine::Event::Party(engine::PartyInput::Application {
        reply_to: ReplyTo::new(Token::new(547)),
        sign_in: world.signed_in.expect("owner"),
        scope: people::ApplicationScope::Project(PROJECT),
        key: [47; 16],
        digest: [47; 32],
        carried: None,
        request: engine::Application::TriageFinding(forge_top::TriageFinding {
            project: PROJECT,
            number,
            act: forge_top::Triage::Blame(forge_top::BlameAct {
                landing: Some(commit),
                why: b"Bisected again".as_slice().into(),
            }),
        }),
    }));
    until(world, LANDING_TICKS, "moved blame reply", |world| !world.finding_triages.is_empty());
    assert_eq!(world.finding_triages.last(), Some(&forge_top::TriageFindingAnswer::Triaged));
}

fn log(world: &World) -> &forge_top::LandingLog {
    let Some(Record::Forge { row }) =
        world.store.rows.get(&Key::Forge(forge_top::Key::LandingLog { repository: forge_world::REPO }))
    else {
        panic!("landing log")
    };
    let forge_top::Stored::LandingLog(log) = row.as_ref() else { panic!("landing log row") };
    log
}

fn some_piece_red(number: u32, piece: u64) -> forge_top::Finding {
    let mut row = repairs::finding(number);
    let member = forge_top::BlamedMember { change: 1000 + u64::from(number), piece: Some(piece) };
    let landing = forge_top::BlamedLanding { commit: [1; 32], goals: Box::new([]), members: Box::new([member]) };
    row.blame = Some(forge_top::FindingBlame {
        strength: forge_top::BlameStrength::Suspected,
        landings: Box::new([landing.clone(), forge_top::BlamedLanding { commit: [2; 32], ..landing }]),
        moved: None,
    });
    row.at = Wall::from_nanos(u64::from(number.min(128)));
    row.filed_tests = (number != 1).then_some(1);
    row.state = FindingState::Backlog;
    row
}

#[test]
fn piece_red_count_and_history_scan_past_the_row_cut_and_stale_a_changed_mark() {
    const PIECE: u64 = 400;
    const OWED: u32 = 130;
    let wait = temper_engine_domain_forge_change::Wait::Landed;
    let (mut world, _) = world_with_sessions(wait, OWED + 1, Duration::from_secs(3600));
    world.drain_cut();
    world.store.seed(
        (1..=OWED)
            .map(|number| {
                let mut row = some_piece_red(number, PIECE);
                if number == 1 {
                    row.signature.as_mut().unwrap().source = b"slow".as_slice().into();
                }
                Record::Forge { row: Box::new(forge_top::Stored::Finding(row)) }
            })
            .collect(),
        Box::new([]),
    );
    world.restart_same();
    until(&mut world, RUN_TICKS, "restore the findings before reading them", |world| world.root.ready());
    world.until(Until::Ready);
    watch_piece(&mut world, 545, PIECE);
    let listed = watched_piece(&mut world, 545);
    assert_eq!((listed.reds_owed, listed.rows.len(), listed.cut), (OWED, 128, true));
    assert_eq!(listed.rows.get(0).unwrap().number, OWED, "row order still follows filing number");
    assert_eq!(listed.rows.last().unwrap().number, 3);
    let first = red_page(&mut world, PIECE, None).unwrap();
    assert_eq!(first.events.len(), 32);
    assert_eq!(first.events[..3].iter().map(|event| event.finding).collect::<Vec<_>>(), [128, 129, 130]);
    let next = first.next.expect("more than one page");
    assert_eq!(red_page(&mut world, PIECE + 1, Some(next.clone())), Err(client::RedHistoryRefusal::Refused));
    assert_eq!(red_page(&mut world, PIECE, Some(next.clone())).unwrap().events[0].finding, 98);

    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"failures", b"", 1).unwrap();
    judged(&mut world, 2);
    let cleared = watched_piece(&mut world, 545);
    assert_eq!((cleared.reds_owed, cleared.rows.len(), cleared.cut), (OWED - 1, 128, true));
    assert_eq!(cleared.rows, listed.rows, "the clearing was beyond the findings row cut");
    assert_eq!(red_page(&mut world, PIECE, Some(next.clone())), Err(client::RedHistoryRefusal::Stale));

    let mut cursor = None;
    let mut events = Vec::new();
    for _ in 0..5 {
        let page = red_page(&mut world, PIECE, cursor.take()).unwrap();
        assert!(page.events.len() <= 32);
        events.extend(page.events);
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert!(cursor.is_none(), "all events fit five pages");
    assert_eq!(events.len(), usize::try_from(OWED).unwrap() + 1, "no duplicate events on multiple matching landings");
    assert_eq!(
        (events[0].finding, events[0].kind),
        (1, client::RedEventKind::Cleared),
        "old red cleared most recently"
    );
    assert_eq!(events.last().unwrap().kind, client::RedEventKind::Filed { tests: None });
    let filed: Vec<_> = events.iter().skip(1).map(|event| event.finding).collect();
    assert_eq!(filed, (128..=OWED).chain((1..128).rev()).collect::<Vec<_>>());
    assert_eq!(
        red_page(&mut world, PIECE, Some(next)),
        Err(client::RedHistoryRefusal::Stale),
        "a fresh page cannot revive an earlier mark"
    );
}
