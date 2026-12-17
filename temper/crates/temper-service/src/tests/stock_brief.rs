//! Stock admission and measured construction (temper/docs/design/domain/agent/tools.md).
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    clippy::print_stderr,
    clippy::use_debug,
    reason = "the fixture fills embedded documents and reports counting-allocator measurements"
)]
use super::{engine, fixtures, generated};
use fixtures::parsed_agent as worker_agent;
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
use skein_world::domain::heap::Meter;
use smith_domain_run as run;

// Charter 5's measured host room counts the `read_ci` named-tests declaration,
// the coordinator's inherited-red guidance and the designer's shares and
// standing-rules bullets. The stock brief reserves
// framing for 64 section titles and keeps at least 66 bytes to spare.
const CHARTER_5_HOST_ROOM: u32 = 239_346;
const STOCK_BRIEF_BYTES: u32 = 236_029;
const FRAMING: u32 = 64 * (16 + 7);
const MARGIN: u32 = 66;
const REFERENCE_SPEC_BYTES: usize = 63_740;

fn configured() -> smith_agent_shell::config::Configuration {
    let mut configuration =
        fixtures::stock_configuration(106_464, 128_000).expect("stock agent with local fake destinations");
    // These profile measurements use inert direct endpoints, with no program process.
    configuration.service.program = None;
    configuration.service.domain.programs = Box::default();
    configuration
}

struct Assignments {
    base: temper_engine_domain::Assignment,
    defaults: jig_domain_core::settings::Defaults,
}

impl Assignments {
    fn new() -> Self {
        let engine = super::initial_engine();
        Self {
            base: fixtures::assignment_with(fixtures::repository(1, b"org", b"repo")),
            defaults: crate::stock::with_models(engine.llm.models.clone(), engine.limits.core.tasks.result_bytes),
        }
    }

    fn assignment(&self, number: u32, open: bool, body: usize) -> temper_engine_domain::Assignment {
        let engine = super::initial_engine();
        let charter = engine.charters.iter().find(|charter| charter.number == number).unwrap();
        let mut policy =
            jig_domain_core::settings::charters::resolved(charter, &engine.llm.models, &engine.limits.core)
                .unwrap()
                .policy;
        // The maximal wake selects every part; jig joins them after the shared instructions.
        let mut instructions = policy.instructions.into_vec();
        for part in &charter.parts {
            instructions.extend_from_slice(b"\n\n");
            instructions.extend_from_slice(&part.instructions);
        }
        policy.instructions = instructions.into_boxed_slice();
        let mut assignment = self.base.clone();
        assignment.charter = number;
        assignment.run.policy = policy;
        // A source per model the policy names: its model, then each alternative.
        assignment.run.sources =
            vec![None; assignment.run.policy.alternatives.len().checked_add(1).unwrap()].into_boxed_slice();
        assignment.run.budget = engine.charters.iter().find(|charter| charter.number == number).unwrap().spend;
        assignment.run.authority.tools =
            jig_domain_tasks::Tools(self.defaults.rules.ceiling.tools.0 & assignment.run.policy.tools.0);
        assert_eq!(self.defaults.rules.ceiling.tools.0, 1 | 2 | 4 | 128 | 256 | 512 | 1024 | 2048);
        assignment.run.ended_by = if (13..=16).contains(&number) {
            jig_domain_tasks::EndedBy::Standing
        } else if open {
            jig_domain_tasks::EndedBy::Requester
        } else {
            jig_domain_tasks::EndedBy::Result
        };
        if number == 17 {
            assignment.run.conversation = true;
        }
        assignment.run.contract = if open {
            jig_domain_tasks::Contract::Report { words: 32 }
        } else if number == 5 || number >= 13 {
            jig_domain_tasks::Contract::Report { words: engine.limits.core.tasks.result_bytes }
        } else if number == 10 {
            jig_domain_tasks::Contract::Report { words: 64 }
        } else if number == 9 {
            jig_domain_tasks::Contract::Report { words: 800 }
        } else if number == 4 {
            jig_domain_tasks::Contract::Verdict {
                choices: (1..=2)
                    .map(|code| jig_domain_tasks::Verdict { code, words: 1024, followups: 0, fields: Box::default() })
                    .collect(),
            }
        } else {
            jig_domain_tasks::Contract::Change { connector: 0, kind: 1, words: 1024, choices: Box::new([]) }
        };
        assignment.sections = (0..64)
            .map(|index| temper_engine_domain::BriefSection {
                kind: temper_engine_domain::BriefKind::Core(jig_domain_brief::Core::Attempts),
                body: temper_engine_domain::BriefBody::Text(
                    vec![b'x'; body.checked_div(64).unwrap().checked_add(usize::from(index < body % 64)).unwrap()]
                        .into_boxed_slice(),
                ),
            })
            .collect();
        assignment
    }
}

fn assignment(number: u32, open: bool, body: usize) -> temper_engine_domain::Assignment {
    Assignments::new().assignment(number, open, body)
}

fn brief_charter(assignment: &temper_engine_domain::Assignment) -> run::Charter {
    let charter = temper_engine_smith::charter(assignment);
    if assignment.charter == 17 {
        assert_eq!(charter.mode, run::Mode::Finite);
        assert!(charter.conversation);
    }
    charter
}

fn workspace(writable: bool) -> run::Workspace {
    run::Workspace {
        directories: Box::new([run::Directory {
            results: None,
            hooks: writable.then_some(run::HookTimes {
                deliver: Some(run::HookTime { time: Duration::from_secs(900), asked: Duration::from_secs(900) }),
                finish: None,
                ceiling: Duration::from_secs(3600),
                fault: Box::default(),
            }),
            name: b"work".as_slice().into(),
            host: b"/work".as_slice().into(),
            root: Token::new(1),
            writable,
            git: true,
            conflicts: Box::default(),
        }]),
    }
}

#[test]
fn red_is_offered_only_to_stock_delegators_with_room_for_their_briefs() {
    let limits = configured().service.limits.domain.run;
    for charter in &engine(&generated()).charters {
        let number = charter.number;
        let charter = temper_engine_smith::charter(&assignment(number, false, 0));
        assert!(run::brief_room(&charter, None, &limits).unwrap() >= 2_048, "charter {number}");
        if number == 5 {
            let room = run::brief_room(&charter, Some(&workspace(true)), &limits).unwrap();
            eprintln!("red charter 5 with workspace: room={room}");
            assert!(room >= STOCK_BRIEF_BYTES + FRAMING + MARGIN, "charter 5's pinned whole-brief margin: {room}");
        }
        assert_eq!(
            charter.grants.host_tools.iter().any(|tool| tool.name.as_ref() == b"red"),
            [5, 13, 14, 15, 16].contains(&number),
            "charter {number}"
        );
    }
}

#[test]
fn finding_is_offered_only_to_stock_delegators_with_room_for_their_briefs() {
    let limits = configured().service.limits.domain.run;
    let mut declarations = skein_lib::List::uncapped();
    for number in engine(&generated()).charters.iter().map(|charter| charter.number) {
        let charter = temper_engine_smith::charter(&assignment(number, false, 0));
        let room = run::brief_room(&charter, None, &limits).expect("stock host part fits");
        eprintln!(
            "finding host part: charter {number}: non-brief={}, room={room}, bound={}",
            limits.host_part - u64::from(room),
            limits.host_part
        );
        assert!(room >= 2_048, "charter {number}");
        declarations
            .push((number, charter.grants.host_tools.iter().any(|tool| tool.name.as_ref() == b"finding")))
            .expect("stock declarations");
    }
    for (number, offered) in declarations.into_boxed() {
        assert_eq!(offered, [5, 13, 14, 15, 16].contains(&number), "charter {number}");
    }
}

#[test]
fn every_stock_charter_admits_its_maximal_brief_with_receiving_fitting() {
    // The largest provider framing includes 32 speed-name bytes and 18
    // bytes for the service_tier key and JSON punctuation. The remaining
    // room also accounts for the text of the tool descriptions, including wait.
    const HOST_PART: u64 = 279_977;
    const OFFER_BYTES: u32 = 139_988;
    let configuration = configured();
    let limits = configuration.service.limits.domain.run;
    assert_eq!(limits.host_part, HOST_PART);
    assert_eq!(limits.room, 582_860);
    assert_eq!(limits.offer_bytes, OFFER_BYTES);
    assert_eq!(configuration.service.limits.channel.bodies.turn_body, 21_079_018);

    for (number, open) in [
        (2, false),
        (4, false),
        (5, false),
        (9, false),
        (10, false),
        (11, true),
        (13, false),
        (14, false),
        (15, false),
        (16, false),
        (17, false),
    ] {
        let assignment = assignment(number, open, 14_592);
        let mut charter = brief_charter(&assignment);
        assert_eq!(charter.brief.sections.len(), 64);
        assert_eq!(charter.brief.sections.iter().map(|section| section.text.len()).sum::<usize>(), 14_592);
        let workspace = if (9..=16).contains(&number) { None } else { Some(workspace(number != 4 && !open)) };
        let room = run::brief_room(&charter, workspace.as_ref(), &limits).expect("stock declarations fit");
        eprintln!(
            "host-part row: ({number}, {open}, {}, {room}),",
            limits.host_part.checked_sub(u64::from(room)).unwrap()
        );
        eprintln!(
            "stock charter {number} open={open}: non-brief={} rendered brief={} remaining={}",
            limits.host_part.checked_sub(u64::from(room)).unwrap(),
            run::brief_bytes(&charter.brief).unwrap(),
            i64::from(room).checked_sub(i64::try_from(run::brief_bytes(&charter.brief).unwrap()).unwrap()).unwrap()
        );
        let original = temper_engine_smith::charter(&assignment);
        let receiving = run::charter_room(workspace.as_ref(), &limits).unwrap();
        eprintln!(
            "receiving row: charter {number} open={open}: owned={} room={receiving}",
            charter.owned_bytes().unwrap()
        );
        temper_protocol_brief::fit_brief(&mut charter, workspace.as_ref(), &limits);
        if number == 5 {
            // The boxed alternatives own a cell for each optional speed
            // and display reference. Main's inline LLM isn't charged here.
            // The configured hooks path owns another 13 bytes. The `read_ci`
            // named-tests declaration owns 27 bytes, the coordinator's
            // inherited-red guidance owns 270, the designer's shares and
            // standing-rules bullets own 293, and its Opus 5.5 and Astra's
            // `xhigh` 2.
            const CHARTER_5_WITH_SMALL_BRIEF_OWNED: u64 = 59_689;
            assert_eq!(original.owned_bytes().unwrap(), CHARTER_5_WITH_SMALL_BRIEF_OWNED);

            // The `read_ci` named-tests declaration costs charter bytes, not receiving room.
            assert_eq!(receiving, 212_767, "the joint bound also owns the directory’s hook metadata");
            assert!(original.owned_bytes().unwrap() <= receiving, "the goal's smaller offer keeps its maximal brief");
        }
        if original.owned_bytes().unwrap() > receiving {
            assert_ne!(charter.brief, original.brief, "charter {number} needs receiving fitting");
        } else {
            assert_eq!(charter.brief, original.brief, "charter {number} keeps its whole maximal brief");
        }
        let sections = core::mem::take(&mut charter.brief.sections);
        assert_eq!(&charter, &without_brief(original), "fixed declarations stay whole");
        charter.brief.sections = sections;
        let fitted = run::brief_bytes(&charter.brief).unwrap();
        if number == 5 {
            // The `read_ci` named-tests declaration costs fixed bytes without cutting this brief.
            assert_eq!(fitted, 16_064, "the goal's whole brief fits the joint receiving bound");
        }
        let mut domain = run::Domain::new(&limits, true, 7);
        let mut out = Queue::uncapped();
        run::step(
            &mut domain,
            &Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            run::Event::Start {
                reply_to: ReplyTo::new(Token::new(1)),
                host_run: Token::new(1),
                activation: 1,
                identity: None,
                window: run::Window { turns: 8, bytes: 16_777_216, largest_turn: 2_097_152 },
                messages: Box::default(),
                charter,
                workspace,
                transcript: None,
                resumed: false,
                tell_parts: false,
            },
            &mut out,
        );
        let mut admitted = false;
        for request in &out {
            if let run::Request::Admitted { .. } = request {
                admitted = true;
            }
        }
        assert!(admitted, "charter {number} open={open}: {out:?}");
        eprintln!("stock fit: charter {number} open={open}: admitted brief={fitted}");
    }
}

#[test]
fn the_stock_brief_with_a_whole_spec_fits_both_receiving_bounds() {
    // Task words and contract, then the task identity and requester.
    const TASK_PARTS: u32 = 2;
    const OTHER: u32 = 768;
    let configuration = configured();
    let limits = configuration.service.limits.domain.run;
    let brief = crate::limits::stock().root.brief;
    assert!(brief.parts >= TASK_PARTS);
    let assignments = Assignments::new();
    let largest = temper_engine_smith::charter(&assignments.assignment(5, false, 0));
    let room = run::brief_room(&largest, Some(&workspace(true)), &limits).unwrap();
    assert_eq!(room, CHARTER_5_HOST_ROOM, "charter 5's maximal non-brief host part leaves this room");

    assert_eq!(brief.brief_bytes, STOCK_BRIEF_BYTES);
    let holdings = jig_protocol_config::stock().core.brief_core_budgets.holdings;
    assert_eq!(brief.budgets.holdings, holdings);
    let full = brief.budgets.task + holdings + brief.budgets.pull + brief.budgets.reviews + OTHER;
    assert_eq!(full, 395_520 + jig_domain_core::CoreBriefBudgets::HOLDINGS_BYTES);
    assert!(brief.brief_bytes <= full.min(room - FRAMING));
    let sections = whole_spec_sections(&brief, OTHER);
    for (number, open) in [
        (2, false),
        (4, false),
        (5, false),
        (9, false),
        (10, false),
        (11, true),
        (13, false),
        (14, false),
        (15, false),
        (16, false),
        (17, false),
    ] {
        let mut assignment = assignments.assignment(number, open, 0);
        // Fixed declarations do not depend on the brief's text.
        let whole = temper_engine_smith::charter(&assignment);
        assignment.sections = sections.clone();
        let mut charter = brief_charter(&assignment);
        assert_eq!(charter.brief.sections.len(), 64);
        assert_eq!(
            charter.brief.sections.iter().map(|section| section.text.len()).sum::<usize>(),
            usize::try_from(brief.brief_bytes).unwrap()
        );
        let mounted = if (9..=16).contains(&number) { None } else { Some(workspace(number != 4 && !open)) };
        let remaining = run::brief_room(&charter, mounted.as_ref(), &limits).unwrap();
        if number == 2 || number == 5 {
            eprintln!(
                "stock host-part: charter {number}, non-brief={}, room={remaining}",
                limits.host_part - u64::from(remaining)
            );
        }
        let rendered = run::brief_bytes(&charter.brief).unwrap();
        eprintln!(
            "whole brief charter {number} open={open}: host bound={} non-brief={} room={remaining} rendered={rendered}",
            limits.host_part,
            limits.host_part - u64::from(remaining)
        );
        assert!(rendered <= u64::from(brief.brief_bytes + FRAMING));
        assert!(limits.host_part - u64::from(remaining) + rendered <= limits.host_part, "charter {number} open={open}");
        assert!(u64::from(remaining) - rendered >= u64::from(MARGIN));
        temper_protocol_brief::fit_brief(&mut charter, mounted.as_ref(), &limits);
        assert!(charter.owned_bytes().unwrap() <= run::charter_room(mounted.as_ref(), &limits).unwrap());
        assert!(run::brief_bytes(&charter.brief).unwrap() <= u64::from(remaining));
        let task = &charter.brief.sections[0].text;
        let spec = task.get(..131_072).expect("receiving fitting keeps the whole spec");
        assert!(spec.iter().all(|byte| *byte == b's'));
        assert!(
            charter.brief.sections.iter().any(|section| skein_lib::bytes::find(&section.text, b"; whole: ").is_some()),
            "excess context is marked cut"
        );
        assert_eq!(
            without_brief(charter),
            without_brief(whole),
            "charter {number} open={open} keeps fixed declarations"
        );
    }
    reference_spec_receiving_rows(&assignments);
}

#[test]
fn charter_five_with_a_workspace_keeps_a_whole_spec() {
    let limits = configured().service.limits.domain.run;
    let mut assignment = assignment(5, false, 0);
    assignment.sections = task_section(REFERENCE_SPEC_BYTES);
    let charter = temper_engine_smith::charter(&assignment);
    let mounted = workspace(true);
    let mut fitted = temper_engine_smith::charter(&assignment);
    temper_protocol_brief::fit_brief(&mut fitted, Some(&mounted), &limits);
    assert!(fitted == charter, "charter 5 cut a {REFERENCE_SPEC_BYTES}-byte spec");
    assert!(fitted.owned_bytes().unwrap() <= run::charter_room(Some(&mounted), &limits).unwrap());
    assert!(
        run::brief_bytes(&fitted.brief).unwrap()
            <= u64::from(run::brief_room(&fitted, Some(&mounted), &limits).unwrap())
    );
}

fn task_section(bytes: usize) -> Box<[temper_engine_domain::BriefSection]> {
    Box::new([temper_engine_domain::BriefSection {
        kind: temper_engine_domain::BriefKind::Core(jig_domain_brief::Core::Task),
        body: temper_engine_domain::BriefBody::Text(vec![b's'; bytes].into()),
    }])
}

fn reference_spec_receiving_rows(assignments: &Assignments) {
    let configuration = fixtures::stock_configuration(63_740, 48_000).expect("reference agent");
    let limits = configuration.service.limits.domain.run;
    let mut assignment = assignments.assignment(2, false, 0);
    assignment.run.policy = crate::tests::reference_settings::charter(&assignments.defaults, 2).policy;
    assignment.sections = task_section(0);
    let empty = temper_engine_smith::charter(&assignment);
    let mounted = workspace(true);
    let owned_room = run::charter_room(Some(&mounted), &limits).unwrap();
    let rendered_room = u64::from(run::brief_room(&empty, Some(&mounted), &limits).unwrap());
    let room = owned_room
        .checked_sub(empty.owned_bytes().unwrap())
        .unwrap()
        .min(rendered_room.checked_sub(run::brief_bytes(&empty.brief).unwrap()).unwrap());
    let room = usize::try_from(room).unwrap();
    eprintln!("reference coding section room={room}");
    assert!(room >= REFERENCE_SPEC_BYTES, "the reference coding charter must hold a whole spec");
    let past_room = room.checked_add(1).unwrap();
    for (size, whole) in [(REFERENCE_SPEC_BYTES, true), (room, true), (past_room, false), (131_072, false)] {
        let mut charter = temper_engine_smith::charter(&assignment);
        charter.brief.sections[0].text = vec![b's'; size].into();
        let mut original = temper_engine_smith::charter(&assignment);
        original.brief.sections[0].text = vec![b's'; size].into();
        temper_protocol_brief::fit_brief(&mut charter, Some(&mounted), &limits);
        assert!(charter.owned_bytes().unwrap() <= owned_room);
        assert!(run::brief_bytes(&charter.brief).unwrap() <= rendered_room);
        if whole {
            assert_eq!(charter, original, "section of {size} stays whole");
        } else {
            let text = &charter.brief.sections[0].text;
            let kept = text.iter().take_while(|byte| **byte == b's').count();
            let lost = size.checked_sub(kept).unwrap();
            assert_eq!(&text[kept..], format!("\n[cut {lost} bytes; whole: the task's activity]\n").as_bytes());
            assert!(kept < size);
        }
        assert_eq!(without_brief(charter), without_brief(original));
    }
}

fn whole_spec_sections(
    brief: &temper_engine_domain::BriefLimits,
    other: u32,
) -> Box<[temper_engine_domain::BriefSection]> {
    use temper_engine_domain::{BriefBody, BriefKind, BriefSection, ForgeBriefKind};
    const OTHER_SECTIONS: u32 = 60;
    let spec = vec![b's'; 131_072];
    let mut task = spec.clone();
    task.extend_from_slice(b"\nContract: Change\n[This task: 1, in project 1]\nRequester: task 1\n");
    task.resize(usize::try_from(brief.budgets.task).unwrap(), b' ');
    assert_eq!(&task[..spec.len()], spec);
    // Keep the whole task and What you hold; share the rest between the pull and reviews.
    let room = brief
        .brief_bytes
        .checked_sub(brief.budgets.task)
        .unwrap()
        .checked_sub(brief.budgets.holdings)
        .unwrap()
        .checked_sub(other)
        .unwrap();
    let pull = (room / 2).min(brief.budgets.pull);
    let reviews = room.checked_sub(pull).unwrap();
    assert!(reviews <= brief.budgets.reviews);
    let mut sections = vec![
        BriefSection {
            kind: BriefKind::Core(jig_domain_brief::Core::Task),
            body: BriefBody::Text(task.clone().into()),
        },
        BriefSection {
            kind: BriefKind::Core(jig_domain_brief::Core::Holdings),
            body: BriefBody::Text(vec![b'h'; usize::try_from(brief.budgets.holdings).unwrap()].into()),
        },
        BriefSection {
            kind: BriefKind::Forge(ForgeBriefKind::Pull),
            body: BriefBody::Text(vec![b'p'; usize::try_from(pull).unwrap()].into()),
        },
        BriefSection {
            kind: BriefKind::Forge(ForgeBriefKind::Reviews),
            body: BriefBody::Text(vec![b'r'; usize::try_from(reviews).unwrap()].into()),
        },
    ];
    for index in 0..OTHER_SECTIONS {
        let bytes = (other / OTHER_SECTIONS).checked_add(u32::from(index < other % OTHER_SECTIONS)).unwrap();
        sections.push(BriefSection {
            kind: BriefKind::Core(jig_domain_brief::Core::Attempts),
            body: BriefBody::Text(vec![b'x'; usize::try_from(bytes).unwrap()].into()),
        });
    }
    sections.into()
}

fn without_brief(mut charter: run::Charter) -> run::Charter {
    charter.brief.sections = Box::default();
    charter
}

#[test]
fn stock_small_heap_through_construction_admission_and_first_turn() {
    let configuration = configured();
    let meter = Meter::new();
    meter.start();
    let service = smith_agent_service::Service::new(configuration.service, 7).expect("stock service");
    let measured = meter.end();
    eprintln!("heap agent Service::new held={} peak={}", measured.held(), measured.peak());
    drop(service);
    measure_worker();
    for number in [17, 2, 4] {
        measure_turn(number);
    }
}

fn measure_worker() {
    let bytes = fixtures::value(&generated(), b"workers[0]");
    let document = jig_protocol_config::document(
        &bytes,
        &jig_protocol_config::DocumentLimits { bytes: 1_048_576, tokens: 65_536, depth: 32 },
    )
    .unwrap();
    let mut jig = temper_service_core::derived::worker_document(
        &document,
        0,
        &jig_protocol_config::Directories::working(),
        temper_service_core::derived::STOCK,
    )
    .unwrap();
    jig.limits = Some(engine(&generated()).limits);
    jig.agent = Some(jig_protocol_config::Agent {
        program: Box::default(),
        arguments: Box::default(),
        configuration: b"agent.json".as_slice().into(),
    });
    let worker = crate::settings::Worker {
        jig,
        root: b"/worker".as_slice().into(),
        git: Some(b"/bin/git".as_slice().into()),
        cp: None,
    };
    let agent = worker_agent(fixtures::stock_configuration(106_464, 128_000).expect("stock agent"));
    let mut files = crate::settings::Files { entries: skein_lib::List::with_capacity(1) };
    files
        .entries
        .push((worker.jig.secret.clone(), skein_lib::Secret::new(b"worker-secret-value".as_slice().into())))
        .unwrap();
    let overrides = fixtures::value(&generated(), b"application.limits.overrides");
    let mut own = temper_limits_fixtures::small();
    let overrides = jig_protocol_config::document(
        &overrides,
        &jig_protocol_config::DocumentLimits { bytes: 16_384, tokens: 4096, depth: 4 },
    )
    .unwrap();
    for at in (1..overrides.len().checked_sub(1).unwrap()).step_by(2) {
        let name = overrides.text(overrides.token(at).unwrap()).unwrap();
        let value = jig_protocol_config::read::integer(&overrides, at.checked_add(1).unwrap(), u64::MAX).unwrap();
        crate::limits::apply(&mut own, name, value).unwrap();
    }
    let engine = engine(&generated());
    let turn = u64::from(agent.limits.bodies.turn_body);
    let resume = turn.checked_add(4).unwrap();
    let transcript = resume.checked_add(12_u64.checked_mul(resume / 4).unwrap()).unwrap();
    let loaded = turn.checked_add(u64::try_from(size_of::<temper_engine_domain::Record>()).unwrap()).unwrap();
    assert_eq!(engine.limits.hub.turn_bytes, turn);
    assert_eq!(u64::from(engine.limits.core.resume_bytes), resume);
    assert_eq!(u64::from(own.root.journal.transcript_bytes), resume);
    assert_eq!(engine.limits.hub.transcript_bytes, transcript);
    assert_eq!(engine.limits.hub.turn_queue_bytes, 8 * turn);
    assert_eq!(u64::from(own.root.loads.bytes), loaded);
    assert_eq!(u64::from(own.root.loads.reply_bytes), loaded);
    assert_eq!(own.root.loads.read_bytes, 2 * turn);
    assert_eq!(u64::from(own.root.loads.transcript_bytes), turn);
    let mut problems = crate::startup::Problems::empty();
    crate::startup::checks::turns(
        Some(&engine.limits),
        core::slice::from_ref(&worker.jig),
        &own,
        Some(&agent.declaration()),
        &mut problems,
    );
    assert!(problems.is_empty(), "{:?}", crate::startup::lines(&problems));
    let roots = crate::worker_settings::root_limits(&worker, &agent, &crate::limits::worker(&own));
    assert!(temper_worker_domain::valid(&roots), "{:?}", temper_worker_domain::unfit(&roots));
    let meter = Meter::new();
    meter.start();
    let worker = crate::Worker::new(
        &worker,
        &agent,
        &crate::limits::worker(&own),
        &files,
        crate::WorkerRuntime {
            reach: Err(b"stock fence not prepared".as_slice().into()),
            root: skein_io::kernel::Fd::new(9),
            path: b"/worker".as_slice().into(),
            agent: fixtures::pinned_agent(worker.jig.agent.as_ref().expect("checked worker agent")),
        },
        7,
        temper_worker_service_fixtures::schemas(),
    )
    .unwrap();
    let measured = meter.end();
    eprintln!("heap temper Worker::new held={} peak={}", measured.held(), measured.peak());
    drop(worker);
}

fn measure_turn(number: u32) {
    let config = configured();
    let body = usize::try_from(temper_limits_fixtures::small().root.brief.brief_bytes).unwrap();
    let assignment = assignment(number, false, body);
    let limits = config.service.limits.domain;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let meter = Meter::new();
    meter.start();
    let mut domain = smith_domain::Domain::new(&limits, config.service.domain, config.service.rg.is_some(), 7);
    let mut charter = temper_engine_smith::charter(&assignment);
    let workspace = workspace(number != 4);
    temper_protocol_brief::fit_brief(&mut charter, Some(&workspace), &limits.run);
    let mut events = Queue::uncapped();
    let mut out = Queue::uncapped();
    events.push(smith_domain::Event::Start(smith_domain::Start {
        tell_parts: false,
        parts: Box::default(),
        reply_to: ReplyTo::new(Token::new(1)),
        host_run: Token::new(1),
        activation: 1,
        identity: None,
        window: smith_domain::Window {
            turns: 8,
            bytes: smith_domain::max_turn_bytes(&limits).unwrap().checked_mul(8).unwrap(),
        },
        messages: Box::default(),
        charter,
        workspace: Some(workspace),
        transcript: None,
        answered: Box::default(),
        grants: Box::default(),
    }));
    let mut turns = 0_u32;
    let mut refused = None;
    for _ in 0_u32..1000 {
        for _ in 0..events.len() {
            smith_domain::step(&mut domain, &env, events.pop().unwrap(), &mut out);
        }
        for _ in 0_u32..1000 {
            if !domain.is_ready() {
                break;
            }
            smith_domain::resume(&mut domain, &env, &mut out);
        }
        for _ in 0..out.len() {
            let request = out.pop().unwrap();
            if let smith_domain::Request::Lower(smith_domain::Lower::Read { owner, .. }) = request {
                events.push(smith_domain::Event::Below(smith_domain::Below::Read { owner, read: run::Read::Missing }));
            } else if let smith_domain::Request::Lower(smith_domain::Lower::ProbeHooks { owner, .. }) = request {
                events.push(smith_domain::Event::Below(smith_domain::Below::HooksProbed { owner, hooks: None }));
            } else if let smith_domain::Request::Lower(smith_domain::Lower::Complete { owner, .. }) = request {
                events.push(smith_domain::Event::Below(smith_domain::Below::Completed {
                    owner,
                    completion: smith_domain::llm::Completion {
                        served: smith_domain::llm::ServedSpeed::Unreported,
                        reasoning_dropped: Box::default(),
                        display_replay: Box::default(),
                        content: Box::new([smith_domain::llm::Said::Text {
                            text: b"measured first turn".as_slice().into(),
                            replay: None,
                        }]),
                        stop: smith_domain::llm::Stop::EndTurn,
                        usage: smith_domain::llm::Usage {
                            input_tokens: Some(1),
                            output_tokens: Some(1),
                            cache_read_tokens: Some(0),
                            cache_write_tokens: Some(0),
                            reasoning_tokens: Some(0),
                        },
                    },
                }));
            } else if let smith_domain::Request::Turn { .. } = request {
                turns = turns.checked_add(1).unwrap();
            } else if let smith_domain::Request::Answer { answer: run::Answer::Refused(reason), .. } = request {
                refused = Some(reason);
            }
        }
        domain.reclaim();
        if turns > 0 || refused.is_some() {
            break;
        }
    }
    let measured = meter.end();
    eprintln!(
        "heap charter {number} body={body} turns={turns} refused={refused:?} held={} peak={}",
        measured.held(),
        measured.peak()
    );
    assert_eq!(turns, 1, "stock charter {number} reaches a first turn: {refused:?}");
}
