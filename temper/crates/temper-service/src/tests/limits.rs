use super::fixtures;
use crate::limits;
use skein_lib::{Duration, Token};

#[test]
fn an_override_sets_the_field_its_dotted_name_names() {
    let mut limits = temper_limits_fixtures::small();
    assert_eq!((limits.forges.log_origins, limits.forge_component.log_origins), (20, 64));
    assert_eq!(limits.forge_component.log_poll, Duration::from_secs(5));
    assert_eq!(limits.forge_component.log_catch_up, Duration::from_secs(86_400));
    assert_eq!(limits.forge_component.log_pages, 10);
    assert_eq!(limits.forge_component.delivery_bytes, 1_048_576);
    assert_eq!(limits.forge.change_policy.questions, 4);
    {
        assert_eq!(limits::stock().forge.change_policy.reruns, 1);
    }
    let rows: [(&[u8], u64); 17] = [
        (b"forge.repositories", 3),
        (b"forge.sitting_ms", 3000),
        (b"forge.change_policy.questions", 7),
        (b"forge.change_policy.reruns", 2),
        (b"forge.client.calls", 5),
        (b"forge.client.settle_ms", 2_000),
        (b"checkout.remote_timeout_ms", 7_000),
        (b"root.loads.rows", 9),
        (b"root.loads.read_bytes", 131_072),
        (b"clients.bundle_files", 2),
        (b"clients.bundle_bytes", 61),
        (b"forges.log_origins", 3),
        (b"forge_component.log_origins", 7),
        (b"forge_component.log_poll_ms", 7123),
        (b"forge_component.log_catch_up_ms", 9321),
        (b"forge_component.log_pages", 13),
        (b"forge_component.delivery_bytes", 12_345),
    ];
    for (name, value) in rows {
        assert_eq!(limits::apply(&mut limits, name, value), Ok(()), "{name:?}");
    }
    assert_eq!(limits.forge.repositories, 3);
    assert_eq!(limits.forge.sitting, Duration::from_secs(3));
    assert_eq!(limits.forge.change_policy.questions, 7);
    assert_eq!(limits.forge.change_policy.reruns, 2);
    assert_eq!((limits::find(b"forge.change_policy.reruns").expect("listed re-run bound").value)(&limits), 2);
    assert_eq!(limits.forge.client.calls, 5);
    assert_eq!(limits.forge.client.settle, Duration::from_secs(2));
    assert_eq!(limits.checkout.remote_timeout, Duration::from_millis(7_000));
    assert_eq!(limits.root.loads.rows, 9);
    assert_eq!(limits.root.loads.read_bytes, 131_072);
    assert_eq!(limits.clients, limits::Clients { bundle_files: 2, bundle_bytes: 61 });
    assert_eq!((limits.forges.log_origins, limits.forge_component.log_origins), (3, 7));
    assert_eq!(limits.forge_component.log_poll, Duration::from_nanos(7_123_000_000));
    assert_eq!(limits.forge_component.log_catch_up, Duration::from_nanos(9_321_000_000));
    assert_eq!(limits.forge_component.log_pages, 13);
    assert_eq!(limits.forge_component.delivery_bytes, 12_345);
}

#[test]
fn the_change_tasks_override_sets_its_field_and_refuses_values_outside_its_bound() {
    let mut limits = temper_limits_fixtures::small();
    assert_eq!(limits.forge.change_policy.tasks, 6);
    let name = b"forge.change_policy.tasks";
    for tasks in [8, u32::MAX] {
        assert_eq!(limits::apply(&mut limits, name, u64::from(tasks)), Ok(()));
        assert_eq!(limits.forge.change_policy.tasks, tasks);
    }
    let before = limits;
    for tasks in [0, u64::from(u32::MAX) + 1] {
        assert_eq!(limits::apply(&mut limits, name, tasks), Err(limits::Refused::Range));
        assert_eq!(limits, before);
    }
}

#[test]
fn history_limits_have_defaults_dotted_bounds_and_named_startup_refusals() {
    {
        let mut own = limits::stock();
        assert_eq!((own.forge.history_days, own.forge.history_events), (14, 131_072));
        for days in [1, 3650] {
            assert_eq!(limits::apply(&mut own, b"forge.history_days", days), Ok(()));
            assert_eq!(u64::from(own.forge.history_days), days);
        }
        for events in [1, u64::MAX] {
            assert_eq!(limits::apply(&mut own, b"forge.history_events", events), Ok(()));
            assert_eq!(own.forge.history_events, events);
        }
        assert!(temper_engine_domain_forge::valid(&own.forge));
        own.forge.history_days = 0;
        assert!(!temper_engine_domain_forge::valid(&own.forge));
        own.forge.history_days = 3651;
        assert!(!temper_engine_domain_forge::valid(&own.forge));
        own.forge.history_days = 14;
        own.forge.history_events = 0;
        assert!(!temper_engine_domain_forge::valid(&own.forge));
    }
    for (name, value) in
        [(b"forge.history_days".as_slice(), 0), (b"forge.history_days", 3651), (b"forge.history_events", 0)]
    {
        assert_eq!(limits::apply(&mut limits::stock(), name, value), Err(limits::Refused::Range));
    }
}

#[test]
fn checkout_preparations_is_a_named_override_and_zero_refuses_start() {
    {
        let mut own = limits::stock();
        assert_eq!(own.checkout.preparations, 1);
        assert_eq!(limits::apply(&mut own, b"checkout.preparations", 2), Ok(()));
        assert_eq!(crate::worker_settings::checkout(own.checkout).preparations, 2);
        let row = limits::find(b"checkout.preparations").expect("listed limit");
        assert_eq!((row.value)(&own), 2);
        assert_eq!(
            row.line,
            "Bounds workspace preparations active at once on a worker, runs' and jobs' alike; the rest wait in order of arrival."
        );
    }
    let mut input = fixtures::document();
    input.own.checkout.preparations = 0;
    let problems = fixtures::start(
        &input,
        &jig_protocol_config::Directories::working(),
        &fixtures::files(),
        &fixtures::startup_agent(),
        &fixtures::seeds(),
        None,
        fixtures::worker_runtime(),
        fixtures::forge_runtime(),
    )
    .err()
    .expect("zero preparations refuses the worker's construction");
    assert!(!problems.is_empty());
}

#[test]
fn red_limit_overrides_past_their_ranges_refuse_start_by_name() {
    for (name, value) in [(b"forge.branch_reds".as_slice(), 257_u64), (b"forge.red_key_bytes", 513)] {
        assert_eq!(limits::apply(&mut limits::stock(), name, value), Err(limits::Refused::Range));
    }
}

#[test]
fn a_zero_change_tasks_override_refuses_the_start_naming_the_limit() {
    assert_eq!(limits::apply(&mut limits::stock(), b"forge.change_policy.tasks", 0), Err(limits::Refused::Range));
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the test formats override documents and their expected diagnostics")]
fn forge_changes_past_the_tier_ceiling_refuses_both_startup_routes() {
    for changes in [769_u32, 1024] {
        let member = format!(r#"{{"profile":"standard","overrides":{{"forge.changes":{changes}}}}}"#);
        let document = fixtures::with(&fixtures::document(), b"application.limits", member.as_bytes());
        let directories = jig_protocol_config::Directories::working();
        let starting = fixtures::named(&document, &directories).unwrap_err();
        let reading =
            fixtures::document_store_limits(&document, &directories, Some(&fixtures::startup_agent().declaration()))
                .unwrap_err();
        for problems in [starting, reading] {
            assert_eq!(
                crate::startup::lines(&problems).as_ref(),
                format!("application.limits.overrides.forge.changes: {changes}, past its bound of 768, the most the store's tier rows hold (2 * forge.changes + 1 within 1537)\n").as_bytes(),
            );
        }
    }
}

#[test]
fn standard_changes_at_the_tier_bound_fit_the_stock_store() {
    // The stock map admits the tier cap with an explicit large operation carrier.
    let document = fixtures::with(
        &fixtures::document(),
        b"application.limits",
        br#"{"profile":"standard","overrides":{"forge.changes":768,"forge.client.op_bytes":262144}}"#,
    );
    let directories = jig_protocol_config::Directories::working();
    fixtures::named(&document, &directories).expect("the stock map admits the tier cap");
    fixtures::document_store_limits(&document, &directories, Some(&fixtures::startup_agent().declaration()))
        .expect("the stock reader admits the tier cap");
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the test formats override documents and their expected diagnostics")]
fn test_id_bytes_past_the_signature_bound_refuses_both_startup_routes() {
    for bytes in [513_u32, 1025] {
        let member = format!(r#"{{"profile":"standard","overrides":{{"forge.tiers.test_id_bytes":{bytes}}}}}"#);
        let document = fixtures::with(&fixtures::document(), b"application.limits", member.as_bytes());
        let directories = jig_protocol_config::Directories::working();
        let starting = fixtures::named(&document, &directories).expect_err("startup refuses past the signature");
        let reading =
            fixtures::document_store_limits(&document, &directories, Some(&fixtures::startup_agent().declaration()))
                .unwrap_err();
        for problems in [starting, reading] {
            assert_eq!(
                crate::startup::lines(&problems).as_ref(),
                format!("application.limits.overrides.forge.tiers.test_id_bytes: {bytes}, past its bound of 512, the most a finding's signature holds of a test's id\n").as_bytes(),
            );
        }
    }
}

#[test]
fn tier_failing_tests_past_the_signature_bound_refuses_both_startup_routes() {
    let document = fixtures::with(
        &fixtures::document(),
        b"application.limits",
        br#"{"profile":"standard","overrides":{"forge.tiers.failing_tests":65}}"#,
    );
    let directories = jig_protocol_config::Directories::working();
    let starting = fixtures::named(&document, &directories).unwrap_err();
    let reading =
        fixtures::document_store_limits(&document, &directories, Some(&fixtures::startup_agent().declaration()))
            .unwrap_err();
    for problems in [starting, reading] {
        assert_eq!(
            crate::startup::lines(&problems).as_ref(),
            b"application.limits.overrides.forge.tiers.failing_tests: 65, past its bound of 64, the most a finding's signature holds of a tier's failing tests\n",
        );
    }
}

#[test]
fn tier_limits_at_the_signature_bounds_pass_both_startup_routes() {
    let document = fixtures::with(
        &fixtures::document(),
        b"application.limits",
        br#"{"profile":"standard","overrides":{"forge.tiers.failing_tests":64,"forge.tiers.test_id_bytes":512}}"#,
    );
    let directories = jig_protocol_config::Directories::working();
    fixtures::named(&document, &directories).expect("the signature's tier bounds pass startup");
    let reading =
        fixtures::document_store_limits(&document, &directories, Some(&fixtures::startup_agent().declaration()))
            .expect("the signature's tier bounds pass its reader");
    assert_eq!(reading.forge.tiers.failing_tests, 64);
    assert_eq!(reading.forge.tiers.test_id_bytes, 512);
}

#[test]
fn the_stock_without_overrides_passes_both_startup_routes() {
    let document = fixtures::document();
    let document = fixtures::Start::stock(&document);
    let directories = jig_protocol_config::Directories::working();
    fixtures::named(&document, &directories).expect("the stock passes startup");
    let reading =
        fixtures::document_store_limits(&document, &directories, Some(&fixtures::startup_agent().declaration()))
            .expect("the stock passes its reader");
    assert_eq!(reading.forge.changes, 768);
    assert_eq!(reading.forge.tiers.test_id_bytes, 512);
}

#[test]
fn an_unknown_name_or_a_value_past_its_type_is_refused() {
    let mut limits = temper_limits_fixtures::small();
    let before = limits;
    let rows: [(&[u8], u64, limits::Refused); 6] = [
        (b"forge.unknown", 1, limits::Refused::Unknown),
        (b"forge.sitting_ms", u64::MAX, limits::Refused::Range),
        (b"Forge.repositories", 1, limits::Refused::Unknown),
        (b"forge.repositories", u64::from(u32::MAX) + 1, limits::Refused::Range),
        (b"root.loads.rows", u64::MAX, limits::Refused::Range),
        (b"checkout.remote_timeout_ms", u64::MAX, limits::Refused::Range),
    ];
    for (name, value, refused) in rows {
        assert_eq!(limits::apply(&mut limits, name, value), Err(refused), "{name:?}");
        assert_eq!(limits, before, "{name:?}");
    }
    for (name, maximum) in [
        (b"forge.change_policy.questions".as_slice(), u64::from(u32::MAX)),
        (b"forges.log_origins", u64::from(u32::MAX)),
        (b"forge_component.log_origins", u64::from(u32::MAX)),
        (b"forge_component.log_poll_ms", u64::MAX / 1_000_000),
        (b"forge_component.log_catch_up_ms", u64::MAX / 1_000_000),
        (b"forge_component.log_pages", u64::from(u32::MAX)),
        (b"forge_component.delivery_bytes", u64::from(u32::MAX)),
    ] {
        assert_eq!(limits::apply(&mut limits, name, maximum), Ok(()));
        let before = limits;
        assert_eq!(limits::apply(&mut limits, name, maximum + 1), Err(limits::Refused::Range));
        assert_eq!(limits, before, "{name:?}");
    }
}

// temper/docs/design/domain/worker/output.md, 7.
const HEAD_MAX: u64 = 1_073_741_824;
const TAIL_MAX: u64 = 67_108_864;
const FLUSH_MIN: u64 = 100;
const FLUSH_MAX: u64 = 60_000;

#[test]
fn engine_output_overrides_publish_both_range_endpoints() {
    for (name, value) in [
        ("output.head_bytes", 0),
        ("output.head_bytes", HEAD_MAX),
        ("output.tail_bytes", 0),
        ("output.tail_bytes", TAIL_MAX),
        ("output.flush_ms", FLUSH_MIN),
        ("output.flush_ms", FLUSH_MAX),
    ] {
        let mut own = limits::stock();
        limits::apply(&mut own, name.as_bytes(), value).unwrap();
        let mut published = None;
        for (figure, amount) in &limits::list(&own) {
            if *figure == name {
                published = Some(*amount);
            }
        }
        assert_eq!(published, Some(value), "{name}");
    }
}

#[test]
fn engine_output_overrides_refuse_values_just_outside_the_range() {
    let stock = limits::stock();
    for (name, value) in [
        ("output.head_bytes", HEAD_MAX + 1),
        ("output.tail_bytes", TAIL_MAX + 1),
        ("output.flush_ms", FLUSH_MIN - 1),
        ("output.flush_ms", FLUSH_MAX + 1),
    ] {
        let mut own = stock;
        assert_eq!(limits::apply(&mut own, name.as_bytes(), value), Err(limits::Refused::Range), "{name} {value}");
        assert_eq!(own, stock);
    }
}

#[test]
fn output_profiles_reach_the_joined_worker_as_specified() {
    // temper/docs/design/domain/worker/output.md, 7.
    const STOCK: limits::Output = limits::Output { head_bytes: 8_388_608, tail_bytes: 1_048_576, flush_ms: 1_000 };
    const SMALL: limits::Output = limits::Output { head_bytes: 16_384, tail_bytes: 4_096, flush_ms: 1_000 };
    for (own, expected) in [(limits::stock(), STOCK), (temper_limits_fixtures::small(), SMALL)] {
        assert_eq!(limits::worker(&own).output, expected);
    }
}

#[test]
fn stock_profiles_hold_a_few_hundred_conflicted_paths() {
    {
        let own = limits::stock();
        assert_eq!(own.checkout.conflicts, 512);
        assert_eq!(own.git_component.stdout_bytes, 131_072);
    }
}

#[test]
fn the_small_profile_passes_each_domains_validity() {
    let settings = fixtures::engine();
    assert!(temper_engine_domain_forge::valid(&settings.limits.forge));
    {
        let mut bounds = limits::stock().forge;
        assert_eq!(bounds.sitting, temper_engine_domain_forge::SITTING);
        bounds.sitting = Duration::ZERO;
        assert!(!temper_engine_domain_forge::valid(&bounds));
        bounds.sitting = Duration::from_millis(1);
        assert!(temper_engine_domain_forge::valid(&bounds));
    }
    assert!(temper_worker_domain_checkout::valid(&crate::worker_settings::checkout(settings.limits.checkout)));
    assert_eq!(
        temper_worker_protocol_git::check(
            &crate::worker_settings::git_component(settings.limits.git_component),
            &crate::worker_settings::checkout(settings.limits.checkout)
        ),
        Ok(())
    );
    let jig = jig_protocol_config_fixtures::small();
    let root = limits::engine(&jig, &settings.limits).expect("coherent root profile");
    assert!(temper_engine_domain::valid(&root));
    assert_eq!(root.journal.transcript_bytes, 88_256, "the changes document sets the delivery floor");
    let mut short = settings.limits;
    short.root.journal.transcript_bytes = root.forge.client.answer_bytes - 1;
    assert!(limits::engine(&jig, &short).is_none());
    short.forge.client.answer_bytes -= 1;
    assert!(limits::engine(&jig, &short).is_some(), "the forge answer still dominates the deep task row");
    assert_eq!(root.public_watermark, root.watermark / 2);
}

#[test]
fn the_stock_has_room_for_its_landing_members() {
    let limits = limits::stock();
    assert!(limits.forge.holds >= limits.forge.landings * limits.forge.landing_members);
    assert!(limits.forge.resources_per_task > limits.forge.landing_members);
    assert!(limits.forge.client.resources >= limits.forge.holds);
}

#[test]
fn the_stock_store_envelope_still_accepts_the_old_stock() {
    use temper_engine_service::startup::deployment_store;
    use temper_service_core::derived::{STOCK, Sources};

    let old_sources = Sources { turn: 18_431_842, payload: 63_740, inbox: 82, unacknowledged: 8 };
    let old = deployment_store(None, old_sources).unwrap().store;
    let new = deployment_store(None, STOCK).unwrap().store;
    // The maps replay their logs and snapshots at these bounds, before the
    // runtime settings and their codecs are installed.
    for (old, new) in [(old.store, new.store), (old.secrets, new.secrets)] {
        assert!(new.key >= old.key, "key");
        assert!(new.value >= old.value, "value");
        assert!(new.ops >= old.ops, "operations");
        assert!(new.commit >= old.commit, "commit");
        assert!(new.queued >= old.queued, "queued commits");
        assert!(new.queued_bytes >= old.queued_bytes, "queued bytes");
        assert!(new.budget >= old.budget, "map budget");
        assert!(new.segment >= old.segment, "segment");
        assert!(new.snapshot_after >= old.snapshot_after, "snapshot threshold");
        assert!(new.chunk >= old.chunk, "chunk");
        assert!(new.page.rows >= old.page.rows, "page rows");
        assert!(new.page.bytes >= old.page.bytes, "page bytes");
        assert!(new.deadline >= old.deadline, "deadline");
        assert!(new.record >= old.record, "record");
        assert!(new.log >= old.log, "log bytes");
        assert!(new.logs >= old.logs, "log count");
    }
    assert!(new.commits.in_flight >= old.commits.in_flight);
    assert!(new.commits.writes >= old.commits.writes);
    assert!(new.reads >= old.reads);
    assert!(new.queue >= old.queue);
    assert!(new.held >= old.held);
    assert!(new.joins >= old.joins);
    assert!(new.fetch >= old.fetch);
    assert!(new.files >= old.files);
    assert!(new.orphan_erases >= old.orphan_erases);
    assert!(new.checkpoints.keep >= old.checkpoints.keep);
    assert!(new.core.resume_bytes >= old.core.resume_bytes);
    assert!(new.core.tasks.message_bytes >= old.core.tasks.message_bytes);
    assert!(new.core.tasks.result_bytes >= old.core.tasks.result_bytes);
    assert!(new.core.tasks.inbox_bytes >= old.core.tasks.inbox_bytes);
}

#[test]
fn the_standard_brief_and_its_carriers_share_their_bounds() {
    // The stock host room less titles, framing and margin (stock.md, 3).
    const STANDARD_BRIEF_BYTES: u32 = 236_029;
    let own = limits::stock();
    let jig = jig_protocol_config_fixtures::small();
    let root = limits::engine(&jig, &own).expect("coherent brief carriers");
    assert!(temper_engine_domain::valid(&root));
    assert_eq!(own.root.brief.read_bytes, own.root.brief.budgets.task);
    assert_eq!(own.forge.brief_bytes, own.root.brief.read_bytes);
    assert_eq!(own.root.brief.brief_bytes, STANDARD_BRIEF_BYTES);
    assert_eq!(own.root.journal.result_bytes, own.root.brief.brief_bytes);
    let mut short = own;
    short.forge.brief_bytes -= 1;
    assert!(limits::engine(&jig, &short).is_none());
    short = own;
    short.root.journal.result_bytes -= 1;
    assert!(limits::engine(&jig, &short).is_none());
}

#[test]
fn the_standard_profile_passes_each_domains_validity() {
    use temper_service_core::derived::{LIVE_GOALS, STOCK, TOOL_PAYLOAD_FLOOR};
    let (jig, own) = limits::base(LIVE_GOALS, TOOL_PAYLOAD_FLOOR, STOCK).unwrap();
    assert!(temper_engine_domain_forge::valid(&own.forge));
    assert!(temper_worker_domain_checkout::valid(&crate::worker_settings::checkout(own.checkout)));
    assert_eq!(
        temper_worker_protocol_git::check(
            &crate::worker_settings::git_component(own.git_component),
            &crate::worker_settings::checkout(own.checkout)
        ),
        Ok(())
    );
    for jig in [jig, jig_protocol_config_fixtures::small()] {
        let root = limits::engine(&jig, &own).expect("coherent root profile");
        assert!(temper_engine_domain::valid(&root));
    }
    let root = limits::engine(&jig, &own).unwrap();
    crate::store::admit(&root, &root.forge, &jig.store, None).expect("coherent standard store profile");
    let mut short = own;
    short.forge.named_calls -= 1;
    assert!(limits::engine(&jig, &short).is_none());
    short = own;
    short.forge.client.op_bytes -= 1;
    assert!(limits::engine(&jig, &short).is_none());
    short = own;
    let row = temper_engine_domain::row_bound(&root).expect("largest wrapped row");
    short.root.journal.transcript_bytes = u32::try_from(row).unwrap() - 1;
    assert!(limits::engine(&jig, &short).is_none());
}

#[test]
fn the_wire_admits_a_moved_file_and_temper_values_stay_at_their_bound() {
    let settings = fixtures::engine();
    let moved = jig_protocol_accounts::moved::bound(&settings.jig.limits.driver.client.document);
    let value = settings.limits.records.value_bytes;
    assert!(moved > u64::from(value));
    let service = fixtures::started();
    let wire = service.engine.as_ref().unwrap().client_wire().keyed_value_some;
    assert_eq!(u64::from(wire), moved);

    // The effective ceiling remains capped by jig even for a larger moved file.
    let mut larger = settings.jig.limits;
    larger.driver.client.document.record_bytes = u32::MAX;
    assert_eq!(
        limits::client_value_bytes(&larger, &settings.limits),
        settings.jig.limits.clients.wire.keyed_value_some
    );
}

#[test]
fn a_brief_holds_a_whole_task_specification() {
    let settings = fixtures::engine();
    let brief = settings.limits.root.brief;
    let spec = settings.jig.limits.core.tasks.spec_bytes;
    // The contract and requester lines follow the words in the task section.
    assert!(brief.budgets.task >= spec + 512, "task section {} for specs of {spec}", brief.budgets.task);
    assert!(brief.read_bytes >= brief.budgets.task && brief.brief_bytes >= brief.budgets.task);
}

#[test]
fn the_root_limits_take_jigs_children_and_temper_own() {
    let mut settings = fixtures::engine();
    settings.jig.limits.core.authority.segments =
        settings.jig.limits.core.authority.segments.checked_add(1).expect("fixture segment limit can increase");
    settings.jig.limits.core.authority.roles =
        settings.jig.limits.core.authority.roles.checked_sub(1).expect("fixture role limit can decrease");
    settings.jig.limits.core.settings.proposals =
        settings.jig.limits.core.settings.proposals.checked_add(1).expect("fixture proposal limit can increase");
    settings.jig.limits.core.waits.room = Duration::from_secs(73);
    let root = limits::engine(&settings.jig.limits, &settings.limits).expect("coherent root limits");
    let jig = settings.jig.limits.core;
    assert_eq!(root.waits, jig.waits);
    assert_eq!(root.journal, settings.limits.root.journal);
    assert_eq!(root.loads, settings.limits.root.loads);
    assert_eq!(root.brief, settings.limits.root.brief);
    assert_eq!(
        root.forge,
        temper_engine_domain_forge::Limits {
            waits: jig.waits,
            authority_segments: jig.authority.segments,
            authority_segment_bytes: jig.authority.segment_bytes,
            rerun_processes: settings.limits.checkout.rerun_processes,
            roles: jig.authority.roles,
            setting_proposals: jig.settings.proposals,
            setting_history: jig.settings.history,
            ..settings.limits.forge
        }
    );
    assert_eq!(root.tasks, jig.tasks);
    assert_eq!(root.authority, jig.authority);
    assert_eq!(root.people, jig.people);
    assert_eq!(root.fleet, jig.fleet);
    assert_eq!(root.accounts, jig.accounts);
    assert_eq!(root.notes, jig.notes);
    assert_eq!(root.call_records, jig.call_records);
    let mut refused = settings.limits;
    refused.root.journal.transcript_bytes = 1;
    assert_eq!(limits::engine(&settings.jig.limits, &refused), None);
}

#[test]
fn each_git_component_limit_has_its_dotted_override() {
    let names: [(&[u8], u64, [u32; 6]); 6] = [
        (b"git_component.operations", 7, [7, 131_072, 512, 4096, 16, 4080]),
        (b"git_component.stdout_bytes", 262_144, [3, 262_144, 512, 4096, 16, 4080]),
        (b"git_component.stderr_bytes", 1024, [3, 131_072, 1024, 4096, 16, 4080]),
        (b"git_component.read_bytes", 7, [3, 131_072, 512, 7, 16, 4080]),
        (b"git_component.sweep_entries", 7, [3, 131_072, 512, 4096, 7, 4080]),
        (b"git_component.sweep_bytes", 4096, [3, 131_072, 512, 4096, 16, 4096]),
    ];
    for (name, value, expected) in names {
        let mut limits = temper_limits_fixtures::small();
        limits::apply(&mut limits, name, value).unwrap();
        let git = limits.git_component;
        assert_eq!(
            [git.operations, git.stdout_bytes, git.stderr_bytes, git.read_bytes, git.sweep_entries, git.sweep_bytes],
            expected,
            "{name:?}"
        );
        assert_eq!(
            temper_worker_protocol_git::check(
                &crate::worker_settings::git_component(git),
                &crate::worker_settings::checkout(limits.checkout)
            ),
            Ok(()),
            "{name:?}"
        );
    }
}

#[test]
fn the_small_profile_gives_settle_thirty_seconds() {
    assert_eq!(temper_limits_fixtures::small().forge.client.settle, Duration::from_secs(30));
}

#[test]
fn the_hook_limits_have_dotted_overrides() {
    type Row = (&'static [u8], u64, u64, fn(&limits::Limits) -> u64);
    let mut own = temper_limits_fixtures::small();
    let rows: [Row; 5] = [
        (b"forge_component.hooks", 3, 3, |l| u64::from(l.forge_component.hooks)),
        (b"forge_component.hook_head_bytes", 4096, 4096, |l| u64::from(l.forge_component.hook_head_bytes)),
        (b"forge_component.hook_body_bytes", 8192, 8192, |l| u64::from(l.forge_component.hook_body_bytes)),
        (b"forge_component.hook_secret_bytes", 64, 64, |l| u64::from(l.forge_component.hook_secret_bytes)),
        (b"forge_component.hook_deadline_ms", 7000, 7_000_000_000, |l| l.forge_component.hook_deadline.as_nanos()),
    ];
    for (name, input, expected, read) in rows {
        assert_eq!(limits::apply(&mut own, name, input), Ok(()), "{name:?}");
        assert_eq!(read(&own), expected, "{name:?}");
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "ordinary tests inspect diagnostic text")]
fn records_and_installations_override_and_check_both_bounds() {
    let jig = fixtures::engine().jig;
    let defaults = temper_limits_fixtures::small();
    assert_eq!(defaults.records.value_bytes, 4096);
    assert_eq!(defaults.forges.installations, 8);
    assert_eq!(defaults.forge_component.installations, 8);
    assert_eq!(defaults.forge_component.key_bytes, u32::try_from(skein_tls::RS256_KEY_BYTES).unwrap());
    assert_eq!(defaults.forge_component.renew_before, Duration::from_secs(600));
    for (name, value, other) in [
        (b"records.value_bytes".as_slice(), 0, b"forge_component.key_bytes".as_slice()),
        (
            b"records.value_bytes",
            u64::from(crate::startup::checks::secret_value_bound(&jig, &defaults).unwrap()) + 1,
            b"engine.limits.store.value",
        ),
        (b"records.value_bytes", u64::from(defaults.forge_component.key_bytes), b"forge_component.key_bytes"),
        (b"forges.installations", 512, b"records.value_bytes"),
        (b"forge_component.key_bytes", u64::from(u32::MAX), b"AppKey"),
        (b"forges.installations", u64::from(u32::MAX), b"Accepted"),
        (b"forges.installations", 0, b"forge_component.installations"),
        (b"forges.installations", 9, b"forge_component.installations"),
        (b"forge_component.installations", 7, b"forges.installations"),
    ] {
        let mut own = defaults;
        limits::apply(&mut own, name, value).unwrap();
        let mut problems = crate::startup::Problems::empty();
        crate::startup::checks::records(&jig, &own, &mut problems);
        let lines = crate::startup::lines(&problems);
        assert!(lines.windows(name.len()).any(|part| part == name), "{name:?}");
        assert!(lines.windows(other.len()).any(|part| part == other), "{other:?}");
    }
    let mut own = defaults;
    for (name, value) in [(b"forge_component.key_bytes".as_slice(), 2000), (b"forge_component.renew_before_ms", 60_000)]
    {
        limits::apply(&mut own, name, value).unwrap();
    }
    assert_eq!(own.forge_component.key_bytes, 2000);
    assert_eq!(own.forge_component.renew_before, Duration::from_secs(60));
    let mut problems = crate::startup::Problems::empty();
    crate::startup::checks::records(&jig, &own, &mut problems);
    assert!(problems.is_empty());
}
#[test]
fn encoded_setup_writes_fit_exactly_and_name_the_short_bound() {
    use crate::startup::{Problems, checks};
    use temper_protocol_records as records;
    let settings = fixtures::engine();
    let mut own = settings.limits;
    let key = skein_lib::bytes::zeroed(usize::try_from(own.forge_component.key_bytes).unwrap());
    assert_eq!(records::encode(records::Item::AppKey, &key).unwrap().len(), 1203); // DER bound plus the two-byte version, tag and four-byte length.
    let mut ids = skein_lib::List::with_capacity(150);
    for id in 1..=150 {
        ids.push(id).unwrap();
    }
    assert_eq!(
        records::encode(records::Item::Accepted, skein_forge_setup::item::accepted_item(ids.as_slice()).expose())
            .unwrap()
            .len(),
        1207
    );
    for (installations, value, expected) in [
        (8, 1203, ""),
        (
            8,
            1202,
            "application.limits.overrides.records.value_bytes: must agree with AppKey (forge_component.key_bytes)\n",
        ),
        (150, 1207, "application.limits.overrides.forge_component.installations: 150 bytes, past its bound of 64\n"),
        (
            150,
            1206,
            concat!(
                "application.limits.overrides.records.value_bytes: must agree with Accepted (forges.installations)\n",
                "application.limits.overrides.forge_component.installations: 150 bytes, past its bound of 64\n"
            ),
        ),
    ] {
        own.forges.installations = installations;
        own.forge_component.installations = installations;
        own.records.value_bytes = value;
        let mut problems = Problems::empty();
        checks::records(&settings.jig, &own, &mut problems);
        assert_eq!(crate::startup::lines(&problems).as_ref(), expected.as_bytes());
    }
}
#[test]
#[expect(clippy::disallowed_macros, clippy::disallowed_methods, reason = "tests format diagnostic text")]
fn log_limits_check_zero_capacity_and_timing_relations() {
    let jig = fixtures::engine().jig;
    let defaults = temper_limits_fixtures::small();
    for name in [
        "forges.log_origins",
        "forge_component.log_origins",
        "forge_component.log_poll_ms",
        "forge_component.log_catch_up_ms",
        "forge_component.log_pages",
        "forge_component.delivery_bytes",
    ] {
        let mut own = defaults;
        limits::apply(&mut own, name.as_bytes(), 0).unwrap();
        let mut problems = crate::startup::Problems::empty();
        crate::startup::checks::records(&jig, &own, &mut problems);
        let mut expected = format!("application.limits.overrides.{name}: must agree with {name} (above 0)\n");
        if name == "forge_component.log_origins" {
            expected +=
                "application.limits.overrides.forges.log_origins: must agree with forge_component.log_origins\n";
        }
        if name == "forge_component.log_catch_up_ms" {
            expected += "application.limits.overrides.forge_component.log_catch_up_ms: must agree with forge_component.log_poll_ms\n";
        }
        assert_eq!(crate::startup::lines(&problems).as_ref(), expected.as_bytes());
    }
    let day = 86_400_000;
    for (origins, capacity, poll, catch_up, expected) in [
        (4, 4, 5000, day, ""),
        (4, 5, 5000, day, ""),
        (20, 20, 5000, day, ""),
        (32, 32, 5000, day, ""),
        (33, 33, 5000, day, "forges.log_origins: must agree with forges.log_origins (at most 32)\n"),
        (2, 2, 5000, day, ""),
        (3, 2, 5000, day, "forges.log_origins: must agree with forge_component.log_origins\n"),
        (4, 4, day, day, ""),
        (4, 4, day, day - 1, "forge_component.log_catch_up_ms: must agree with forge_component.log_poll_ms\n"),
        (
            4,
            4,
            5000,
            day + 1,
            "forge_component.log_catch_up_ms: must agree with forge_component.log_catch_up_ms (at most 86400000 ms / 24 h)\n",
        ),
    ] {
        let mut own = defaults;
        own.forges.log_origins = origins;
        own.forge_component.log_origins = capacity;
        own.forge_component.log_poll = Duration::from_millis(poll);
        own.forge_component.log_catch_up = Duration::from_millis(catch_up);
        let mut problems = crate::startup::Problems::empty();
        crate::startup::checks::records(&jig, &own, &mut problems);
        let expected = [if expected.is_empty() { "" } else { "application.limits.overrides." }, expected].concat();
        assert_eq!(crate::startup::lines(&problems).as_ref(), expected.as_bytes());
    }
}
#[test]
fn sizes_follow_forge_forges() {
    let mut limits = fixtures::engine().limits;
    for forges in [1, 3, 12] {
        limits.forge.forges = forges;
        let inventory = crate::startup::checks::record_writes(&limits);
        assert_eq!(inventory.len(), forges + 5);
        for index in 5..inventory.len() {
            assert_eq!(*inventory.get(index).unwrap(), (Some(267), b"Origin".as_slice(), None));
        }
    }
}
#[test]
#[expect(clippy::disallowed_methods, reason = "ordinary tests inspect diagnostic text")]
fn github_component_checks_key_deadline_and_renewal() {
    for (name, value, expected) in [
        (b"forge_component.key_bytes".as_slice(), 1195, "forge_component.key_bytes"),
        (b"forge_component.deadline_ms", 271_000, "forge_component.deadline_ms"),
        (b"forge_component.renew_before_ms", 19_999, "forge_component.renew_before_ms"),
        (b"forge_component.renew_before_ms", 1_800_001, "forge_component.renew_before_ms"),
        (b"forge_component.installations", 0, "forge_component"),
    ] {
        let mut config = fixtures::configured_engine();
        config.forges[0].kind = crate::settings::Kind::GitHub;
        limits::apply(&mut config.limits, name, value).unwrap();
        let Err(found) = fixtures::checked_endpoints(&config, fixtures::forge_runtime()) else { panic!("{expected}") };
        let found = crate::startup::Problems::jig(found, &jig_protocol_config::Path::root());
        let lines = crate::startup::lines(&found);
        assert!(core::str::from_utf8(&lines).unwrap().contains(expected), "{expected}: {lines:?}");
    }
}

#[test]
fn github_component_starts_with_the_profile_deadline_and_renewal() {
    let mut config = fixtures::configured_engine();
    config.forges[0].kind = crate::settings::Kind::GitHub;
    assert_eq!(config.limits.forge_component.renew_before, Duration::from_secs(600));
    fixtures::checked_endpoints(&config, fixtures::forge_runtime()).expect("GitHub accepts the profile limits");
}

#[test]
fn installation_capacity_fits_the_client_row_at_64_and_refuses_65() {
    // client/forge/records.md: the row carries at most 64 installations.
    const ROW_INSTALLATIONS: u32 = 64;
    let jig = fixtures::engine().jig;
    for (installations, accepted) in [(ROW_INSTALLATIONS, true), (ROW_INSTALLATIONS + 1, false)] {
        let mut own = temper_limits_fixtures::small();
        own.forges.installations = installations;
        own.forge_component.installations = installations;
        let mut problems = crate::startup::Problems::empty();
        crate::startup::checks::records(&jig, &own, &mut problems);
        assert_eq!(problems.is_empty(), accepted);
    }
}

#[test]
fn picker_page_has_its_own_override_and_startup_bounds() {
    let mut settings = fixtures::engine();
    assert_eq!(settings.limits.picker.page, 30);
    for page in [0_u64, 1, 30, 100, 101] {
        let mut own = settings.limits;
        limits::apply(&mut own, b"picker.page", page).unwrap();
        assert_eq!(u64::from(own.picker.page), page);
        let mut found = crate::startup::Problems::empty();
        crate::startup::checks::records(&settings.jig, &own, &mut found);
        let lines = crate::startup::lines(&found);
        assert_eq!(skein_lib::bytes::find(&lines, b"picker.page").is_some(), page == 0 || page > 100);
    }
    assert_eq!(limits::apply(&mut settings.limits, b"picker.page", u64::MAX), Err(limits::Refused::Range));
}

#[test]
fn effective_core_limits_preserve_each_configured_policy_budget() {
    let own = temper_limits_fixtures::small();
    for configured in [16_384, 512, 4096] {
        let mut jig = jig_protocol_config_fixtures::small();
        jig.core.policy_bytes = configured;
        let root = limits::engine(&jig, &own).expect("configured policy budget fits the root");
        assert_eq!(temper_engine_domain::core_limits(&root).policy_bytes, configured);
    }
}

#[test]
fn effective_core_limits_preserve_the_configured_call_answer_budget() {
    let own = temper_limits_fixtures::small();
    let mut jig = jig_protocol_config_fixtures::small();
    // The service fixture's configured bound differs from both profile and journal.
    jig.core.call_answer_bytes = fixtures::engine().jig.limits.core.call_answer_bytes;
    let root = limits::engine(&jig, &own).expect("configured answer budget fits the root");
    assert_eq!(root.call_answer_bytes, jig.core.call_answer_bytes);
    assert_eq!(temper_engine_domain::core_limits(&root).call_answer_bytes, jig.core.call_answer_bytes);
}

#[test]
fn secrets_schema_fits_the_small_page_ceiling() {
    use temper_protocol_records::v1::{self, Record};
    // The row's u16 version, variant and u32 length precede the largest DER envelope.
    const APPLICATION_BYTES: u64 = 65_546;
    // Secrets keys are two owner bytes followed by a u64 number.
    const KEY_BYTES: u64 = 10;
    let (_, _, profile) = fixtures::store_limits();
    assert_eq!(v1::Stored::encoded_bound(&v1::CEILINGS), Some(APPLICATION_BYTES));
    assert_eq!(profile.store.page.bytes, 40_011_107);
    assert!(APPLICATION_BYTES + KEY_BYTES < u64::from(profile.store.page.bytes));
}

#[test]
fn token_rows_include_schema_framing_in_startup_admission() {
    use crate::startup::{Problems, checks};
    let settings = fixtures::engine();
    let mut own = settings.limits;
    // The worker wire's token ceiling plus seven bytes of schema framing.
    own.forge_component.token_bytes = 4096;
    for (value, expected) in [
        (4103, ""),
        (
            4102,
            "application.limits.overrides.records.value_bytes: must agree with tokens (forge_component.token_bytes and hook_secret_bytes)\n",
        ),
    ] {
        own.records.value_bytes = value;
        let mut problems = Problems::empty();
        checks::records(&settings.jig, &own, &mut problems);
        assert_eq!(crate::startup::lines(&problems).as_ref(), expected.as_bytes());
    }
}

#[test]
fn a_repair_holds_its_task_pull_and_whole_gate_remarks() {
    let limits = temper_limits_fixtures::small();
    let brief = limits.root.brief;
    assert_eq!(brief.budgets.reviews, 4608);
    assert_eq!(brief.brief_bytes, 14_592);
    assert_eq!(limits.root.journal.result_bytes, brief.brief_bytes);
    assert_eq!(brief.budgets.task + brief.budgets.pull + brief.budgets.reviews + 768, brief.brief_bytes);
    assert!(brief.read_bytes >= brief.budgets.reviews);
    assert!(limits.forge.brief_bytes >= brief.read_bytes);
}
#[test]
fn server_connections_carry_the_box_streams_and_four_calls() {
    let mut jig = jig_protocol_config_fixtures::small();
    jig.clients.streams = 8;
    jig.clients.exchanges = 12;
    jig.clients_http.streams = 8;
    jig.clients_http.calls = 12;
    assert_eq!(limits::server(&jig).connections, 12);
}

#[test]
fn the_watch_rooms_follow_the_streams() {
    let settings = fixtures::engine();
    let mut jig = settings.jig.limits;
    for streams in [2, 8] {
        let capacity = streams * temper_engine_domain::WATCHES_PER_STREAM;
        jig.clients.streams = streams;
        let root = limits::engine(&jig, &settings.limits).expect("admitted streams");
        assert_eq!(root.streams, streams);
        let views = temper_engine_domain::core_limits(&root).views;
        assert_eq!(views.watchers, capacity);
        assert_eq!(views.watchers_per_party, capacity);
    }
}

#[test]
fn a_room_past_what_the_views_hold_is_refused() {
    // Views reserve two slots per watch; this stream count overflows their slot count.
    let document = engine_overrides(br#""clients.streams":126322568"#);
    let problems = fixtures::named(&document, &jig_protocol_config::Directories::working()).unwrap_err();
    assert_eq!(crate::startup::lines(&problems).as_ref(),
        b"engine.limits.overrides.clients.streams: must agree with representable watch rooms (clients.streams times 48, with two slots per watch)\n");
    let mut settings = fixtures::engine();
    settings.jig.limits.clients.streams = u32::MAX;
    assert!(limits::engine(&settings.jig.limits, &settings.limits).is_none());
}

#[test]
fn small_holds_two_document_sections_with_their_own_budget_and_override() {
    let mut limits = temper_limits_fixtures::small();
    assert_eq!(limits.root.brief.sections, 10);
    assert_eq!(limits.root.brief.budgets.document, 4096);
    assert_eq!(limits.forge.brief_sections, limits.root.brief.briefs * limits.root.brief.sections * 2);
    assert_eq!(limits::apply(&mut limits, b"root.brief.budgets.document", 2048), Ok(()));
    assert_eq!(limits.root.brief.budgets.document, 2048);
}

// Deployment cap bounds (configuration/limit-settings.md, 2.3).
const HOOK_CEILING: &[u8] = b"forge.hook_timeout_max_ms";
const COPY_CAP: &[u8] = b"forge.live_copies_per_person";
const HOOK_CEILING_MIN: u64 = 1_000;
const HOOK_CEILING_MAX: u64 = 86_400_000;
const COPY_CAP_MIN: u64 = 1;
const COPY_CAP_MAX: u64 = 1_024;

#[test]
fn forge_caps_parse_at_both_bounds() {
    for (name, value) in [
        (HOOK_CEILING, HOOK_CEILING_MIN),
        (HOOK_CEILING, HOOK_CEILING_MAX),
        (COPY_CAP, COPY_CAP_MIN),
        (COPY_CAP, COPY_CAP_MAX),
    ] {
        let mut own = limits::stock();
        assert_eq!(limits::apply(&mut own, name, value), Ok(()));
        assert_eq!((limits::find(name).unwrap().value)(&own), value);
        assert!(temper_engine_domain_forge::valid(&own.forge));
    }
}

#[test]
fn forge_caps_refuse_both_sides_outside_the_bound() {
    let stock = limits::stock();
    for (name, value) in [
        (HOOK_CEILING, HOOK_CEILING_MIN - 1),
        (HOOK_CEILING, HOOK_CEILING_MAX + 1),
        (COPY_CAP, COPY_CAP_MIN - 1),
        (COPY_CAP, COPY_CAP_MAX + 1),
    ] {
        let mut own = stock;
        assert_eq!(limits::apply(&mut own, name, value), Err(limits::Refused::Range));
        assert_eq!(own, stock);
    }
}

#[test]
fn every_row_is_a_name_the_parser_takes() {
    let small = temper_limits_fixtures::small();
    for (index, row) in limits::NAMES.iter().enumerate() {
        let mut changed = small;
        let value = (row.value)(&small);
        // These rows start at their admitted maximum in the small fixture.
        let at_max =
            row.name == "setup.state_life_ms" || row.name == "forge.changes_landed_default" || value == u64::MAX;
        let other = if at_max { value - 1 } else { value + 1 };
        assert_eq!(limits::find(row.name.as_bytes()).unwrap().name, row.name);
        assert_eq!(limits::apply(&mut changed, row.name.as_bytes(), other), Ok(()), "{}", row.name);
        assert_eq!((row.value)(&changed), other, "{}", row.name);
        assert_eq!(limits::apply(&mut changed, row.name.as_bytes(), value), Ok(()));
        assert_eq!(changed, small);
        assert!(!row.line.is_empty() && row.line.len() <= 120, "{}", row.name);
        assert!(row.line.ends_with('.') && !row.line.contains(['\n', '\r']));
        assert_eq!(row.line.matches('.').count(), 1);
        for other in &limits::NAMES[index + 1..] {
            assert_ne!(row.name, other.name);
        }
    }
}

#[test]
fn an_unknown_name_is_refused() {
    let small = temper_limits_fixtures::small();
    for name in [b"".as_slice(), b"root.absent", b"setup.absent", b"sign_in.members.extra", b"box.restarts"] {
        let mut changed = small;
        assert!(limits::find(name).is_none());
        assert_eq!(limits::apply(&mut changed, name, 1), Err(limits::Refused::Unknown));
        assert_eq!(changed, small);
    }
}

/// Configured public indexes reach the effective core (jig/docs/design/domain/root.md, 10).
#[test]
fn configured_public_index_bounds_reach_the_core() {
    let mut config = fixtures::engine();
    let default = limits::engine(&config.jig.limits, &config.limits).expect("default engine");
    assert_eq!(temper_engine_domain::core_limits(&default).public, jig_domain_core::PublicIndexLimits::OFF);
    config.jig.limits.core.public = jig_domain_core::PublicIndexLimits { goals: 4, ended: 3, lines: 8, depth: 4 };
    let configured = limits::engine(&config.jig.limits, &config.limits).expect("configured engine");
    assert_eq!(temper_engine_domain::core_limits(&configured).public, config.jig.limits.core.public);
}

/// The deployment's public figures (temper/docs/design/protocol/sign-in.md, 8).
#[test]
#[expect(
    clippy::type_complexity,
    clippy::disallowed_methods,
    reason = "the startup table pairs deployment JSON edits with their diagnostic path and optional count"
)]
fn each_broken_public_relation_refuses_the_start() {
    const ANSWER: u64 = 67_405;
    const BYTES: u64 = ANSWER * 2 + 1;
    let mut value: serde_json::Value = serde_json::from_slice(&fixtures::document()).expect("deployment JSON");
    value["application"]["clients"]["public"] = "https://one.example".into();
    let mut configured = fixtures::document();
    configured.own.forge.judge_projects = 3;
    for (name, count) in [
        ("clients.public.reads", 4),
        ("clients_http.public_calls", 4),
        ("clients.public.rate", 8),
        ("clients.public.rate_burst", 8),
        ("clients.public.bytes", BYTES),
        ("clients.public.bytes_burst", BYTES),
        ("clients.public.answer_bytes", ANSWER),
        ("clients.public.max_age", 2),
        ("core.public.goals", 4),
        ("core.public.ended", 4),
        ("core.public.lines", 8),
        ("core.public.depth", 4),
        ("people.projects", 4),
        ("authority.projects", 3),
    ] {
        jig_protocol_config::overrides::apply(&mut configured.jig, name.as_bytes(), count).unwrap();
    }
    let cases: &[(&str, &[(&str, u64)], Option<usize>)] = &[
        ("", &[], Some(0)),
        ("clients.public.rate_burst", &[("clients.public.rate_burst", 7)], None),
        ("clients.public.bytes_burst", &[("clients.public.bytes_burst", BYTES - 1)], None),
        ("clients.public.answer_bytes", &[("clients.public.answer_bytes", BYTES + 1)], None),
        ("clients_http.public_calls", &[("clients_http.public_calls", 5)], None),
        ("clients.public.max_age", &[("clients.public.max_age", 61)], None),
        ("clients.public.answer_bytes", &[("clients.public.answer_bytes", ANSWER - 1)], None),
        ("core.public.goals", &[("core.public.goals", 0)], None),
        ("core.public.ended", &[("core.public.ended", 0)], None),
        ("core.public.lines", &[("core.public.lines", 0)], None),
        ("core.public.depth", &[("core.public.depth", 0)], None),
        ("clients.public.reads", &[("clients.public.reads", 0), ("clients_http.public_calls", 0)], None),
        (
            "core.public.lines",
            &[
                ("core.public.goals", u64::from(u16::MAX)),
                ("core.public.ended", u64::from(u16::MAX)),
                ("core.public.lines", u64::from(u16::MAX)),
            ],
            None,
        ),
        (
            "core.public.lines",
            &[
                ("core.public.goals", 256),
                ("core.public.ended", 256),
                ("core.public.lines", 256),
                ("people.projects", 4096),
                ("clients.public.answer_bytes", u64::from(u32::MAX)),
                ("clients.public.bytes", u64::from(u32::MAX)),
                ("clients.public.bytes_burst", u64::from(u32::MAX)),
            ],
            Some(1),
        ),
        ("clients.public.answer_bytes", &[("core.public.lines", 257)], None),
    ];
    configured.document = serde_json::to_vec(&value).unwrap().into();
    let given = fixtures::start_defaults();
    let agent = fixtures::startup_agent();
    let directories = jig_protocol_config::Directories::working();
    let files = fixtures::files();
    let seeds = fixtures::seeds();
    for (name, changes, count) in cases {
        let mut document = configured.clone();
        for (key, value) in *changes {
            jig_protocol_config::overrides::apply(&mut document.jig, key.as_bytes(), *value).unwrap();
        }
        let found = match fixtures::start_with(
            &document,
            &directories,
            &files,
            &agent,
            &seeds,
            None,
            fixtures::worker_runtime(),
            fixtures::forge_runtime(),
            &given,
        ) {
            Ok(_) => crate::startup::Problems::empty(),
            Err(problems) => problems,
        };
        let lines = crate::startup::lines(&found);
        let diagnostic = core::str::from_utf8(&lines).expect("diagnostic UTF-8");
        if !name.is_empty() {
            assert!(!found.is_empty(), "broken public relation started");
            assert!(diagnostic.contains(name), "{name}: {diagnostic}");
        }
        if let Some(count) = count {
            assert_eq!(diagnostic.lines().count(), *count, "{diagnostic}");
        }
    }
}

// jig/docs/design/domain/engine/briefs.md, 2: recall loads a document's whole stored row.
#[test]
#[expect(clippy::disallowed_macros, reason = "ordinary test builds note text at each configured bound")]
fn the_standard_archive_load_holds_a_whole_note_row() {
    use jig_domain_notes as notes;
    use skein_lib::{List, Queue, Wall};
    use temper_engine_domain::{self as engine, loads};
    let notes = jig_protocol_config::stock().core.notes;
    let mut segments = List::<Box<[u8]>>::with_capacity(notes.pattern_bytes);
    for _ in 0..notes.pattern_bytes {
        segments.push(Box::new([])).unwrap();
    }
    let mut references = List::with_capacity(notes.references);
    for task in 1..=notes.references {
        references.push(u64::from(task)).unwrap();
    }
    let row = engine::Record::Core(jig_domain_core::Record::Notes(notes::Record::Entry(notes::Entry {
        name: 1,
        scope: notes::Scope::Resources {
            project: 1,
            connector: 1,
            pattern: notes::Pattern {
                segments: segments.into_boxed(),
                last: notes::Last::Exact(vec![b'p'; notes.pattern_bytes.try_into().unwrap()].into()),
            },
        },
        description: vec![b't'; notes.description_bytes.try_into().unwrap()].into(),
        body: vec![b'x'; notes.body_bytes.try_into().unwrap()].into(),
        references,
        author: notes::Author::Party { party: 1 },
        revision: 1,
        changed: Wall::EPOCH,
    })));
    let page_bytes = engine::record_bytes(&row).unwrap() + u64::try_from(size_of::<engine::Record>()).unwrap();
    let mut domain = loads::Loads::new(&limits::stock().root.loads);
    let mut out = Queue::uncapped();
    let owner = loads::begin(
        &mut domain,
        Token::new(1),
        engine::Range::Core(engine::CoreRange::ApplicationNotes(notes::Range::Entry { name: 1 })),
        None,
        1,
        &mut out,
    )
    .unwrap();
    out.pop().expect("load request");
    loads::loaded(&mut domain, owner, Box::new([row]), None, &mut out);
    let result = out.pop().expect("load terminal");
    let loads::Request::Loaded { rows, cut, next, .. } = result else {
        panic!("whole note page needs {page_bytes} bytes: {result:?}");
    };
    assert_eq!(rows.len(), 1, "whole note page needs {page_bytes} bytes");
    assert!(cut.is_none());
    assert!(next.is_none());
}

#[test]
fn a_run_proof_charges_its_boxed_terminal_and_words() {
    use jig_domain_core::{CoreRecord, RunProof, TerminalRecord};
    use temper_engine_domain::{self as engine, Record};

    let mut proof = RunProof::claimed(1, 2, 1, None, jig_domain_fleet::HostKind::Worker);
    let words = b"reason";
    proof.terminal = Some(Box::new(TerminalRecord {
        task: proof.task,
        attempt: proof.attempt,
        cumulative: 0,
        end: jig_domain_tasks::End::RefusedWithReason { reason: words.as_slice().into() },
    }));
    let row = Record::Core(jig_domain_core::Record::Core(CoreRecord::RunProof(proof)));
    let terminal_bytes = u64::try_from(size_of::<TerminalRecord>() + words.len()).unwrap();
    assert_eq!(engine::record_bytes(&row), Some(terminal_bytes));
}

fn engine_overrides(extra: &[u8]) -> fixtures::Start {
    let document = fixtures::document();
    let overrides = fixtures::value(&document, b"engine.limits.overrides");
    let prefix = overrides.strip_suffix(b"}").expect("fixture override object");
    let size = prefix.len().saturating_add(extra.len()).saturating_add(b",}".len());
    let mut overrides = skein_lib::Writer::new(size);
    for part in [prefix, b",", extra, b"}"] {
        overrides.put(part).expect("override map fits its measured length");
    }
    fixtures::with(&document, b"engine.limits.overrides", &overrides.finish())
}

#[test]
fn follow_limits_have_their_profile_values_and_dotted_overrides() {
    let small = temper_limits_fixtures::small();
    let standard = limits::stock();
    for (name, tiny, normal, unit) in [
        ("forge.follows", 2, 8, limits::Unit::Count),
        ("forge.dependencies", 4, 16, limits::Unit::Count),
        ("forge.follow_paths", 8, 8, limits::Unit::Count),
        ("forge.follow_queue", 16, 64, limits::Unit::Count),
        ("forge.follow_merge", 8, 8, limits::Unit::Count),
        ("forge.follow_commits", 8, 8, limits::Unit::Count),
        ("forge.follow_files", 32, 32, limits::Unit::Count),
        ("forge.follow_message_bytes", 512, 512, limits::Unit::Bytes),
        ("forge.follow_skips", 8, 8, limits::Unit::Count),
        ("forge.follow_reason_bytes", 256, 256, limits::Unit::Bytes),
    ] {
        let field = limits::find(name.as_bytes()).expect("follow limit named");
        assert_eq!(field.unit, unit);
        assert_eq!((field.value)(&small), tiny, "{name} in small");
        assert_eq!((field.value)(&standard), normal, "{name} in standard");
        let mut changed = small;
        limits::apply(&mut changed, name.as_bytes(), tiny + 1).unwrap();
        assert_eq!((field.value)(&changed), tiny + 1, "{name} override");
        assert_eq!(limits::apply(&mut changed, name.as_bytes(), u64::from(u32::MAX) + 1), Err(limits::Refused::Range));
    }
    assert_eq!(small.forge.follows, 2);
    assert_eq!(standard.forge.follows, 8);
}

/// temper/docs/design/protocol/configuration/limits.md, 2.
#[test]
fn tree_walk_limits_have_their_profile_values_and_dotted_overrides() {
    // Both profiles size a walk alike (configuration/limits.md, 2).
    const STOCK_READS: u64 = 2_048;
    const STOCK_BYTES: u64 = 8_388_608;
    const OVERRIDE_READS: u32 = 100;
    const OVERRIDE_BYTES: u64 = 65_536;
    let small = temper_limits_fixtures::small();
    let standard = limits::stock();
    let mut changed = standard;
    for (name, unit, stock, value) in [
        ("forge.tree_reads", limits::Unit::Count, STOCK_READS, u64::from(OVERRIDE_READS)),
        ("forge.tree_bytes", limits::Unit::Bytes, STOCK_BYTES, OVERRIDE_BYTES),
    ] {
        let field = limits::find(name.as_bytes()).expect("tree walk limit named");
        assert_eq!(field.applies, limits::Applies::NextStart, "{name}");
        assert_eq!(field.unit, unit, "{name}");
        assert_eq!((field.value)(&small), stock, "{name} in small");
        assert_eq!((field.value)(&standard), stock, "{name} in standard");
        limits::apply(&mut changed, name.as_bytes(), value).unwrap();
    }
    assert_eq!((changed.forge.tree_reads, changed.forge.tree_bytes), (OVERRIDE_READS, OVERRIDE_BYTES));
    assert!(temper_engine_domain_forge::valid(&changed.forge));
}

#[test]
fn a_tree_walk_budget_requires_both_pages_and_bytes() {
    let mut forge = limits::stock().forge;
    for (reads, bytes, valid) in [(0, 1, false), (1, 0, false), (1, 1, true)] {
        forge.tree_reads = reads;
        forge.tree_bytes = bytes;
        assert_eq!(temper_engine_domain_forge::valid(&forge), valid, "{reads} pages and {bytes} bytes");
    }
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn the_engine_declares_the_close_kind_where_its_tasks_child_holds_it() {
    let mut jig = jig_protocol_config_fixtures::small();
    let bound = limits::close_bound();
    assert_eq!(bound.result, 512, "placement still accepts older workers");
    let result = limits::CLOSE_RESULT_BYTES;
    let prepare = limits::prepare_bound();
    let merge = limits::merge_bound();
    let finish = limits::finish_bound();
    let head = limits::head_bound();
    let land = limits::land_bound();
    // The warm kind's bound (4,096 and 512) fits each of these (temper/docs/design/domain/forge/warm-jobs.md, 3).
    let warm = limits::warm_bound();
    jig.core.tasks.spec_bytes = bound.spec;
    jig.core.tasks.result_bytes = result;
    assert_eq!(limits::jobs(&jig).as_ref(), [prepare, merge, bound, finish, head, land, warm]);
    jig.core.tasks.spec_bytes = bound.spec - 1;
    assert_eq!(limits::jobs(&jig).as_ref(), [merge, finish, head, warm]);
    jig.core.tasks.spec_bytes = bound.spec;
    jig.core.tasks.result_bytes = result - 1;
    assert_eq!(limits::jobs(&jig).as_ref(), [prepare, merge, head, warm]);
    jig.core.tasks.result_bytes = bound.result;
    assert_eq!(limits::jobs(&jig).as_ref(), [merge, head, warm]);
    jig.core.tasks.result_bytes = result;
    assert_eq!(limits::jobs(&jig).as_ref(), [prepare, merge, bound, finish, head, land, warm]);
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn the_engine_declares_prepares_bounds() {
    let bound = limits::prepare_bound();
    assert_eq!(bound.kind, jig_domain_link::JobKind(1));
    assert_eq!((bound.spec, bound.result), (16_384, 4_096));
    assert_eq!(bound.deadline, Duration::from_secs(86_400));
}

/// temper/docs/design/domain/worker/jobs.md.
#[test]
fn the_engine_declares_prepare_only_with_its_tasks_child_room() {
    let bound = limits::prepare_bound();
    let mut jig = jig_protocol_config_fixtures::small();
    for (spec, result, admitted) in [(16_384, 4_096, true), (16_383, 4_096, false), (16_384, 4_095, false)] {
        jig.core.tasks.spec_bytes = spec;
        jig.core.tasks.result_bytes = result;
        assert_eq!(limits::jobs(&jig).contains(&bound), admitted);
    }
}

#[test]
fn pending_landings_past_the_store_ceiling_refuse_both_startup_routes() {
    let document = fixtures::with(
        &fixtures::document(),
        b"application.limits",
        br#"{"profile":"standard","overrides":{"forge.landings_pending":241}}"#,
    );
    let directories = jig_protocol_config::Directories::working();
    for problems in [
        fixtures::named(&document, &directories).unwrap_err(),
        fixtures::document_store_limits(&document, &directories, Some(&fixtures::startup_agent().declaration()))
            .unwrap_err(),
    ] {
        assert_eq!(crate::startup::lines(&problems).as_ref(), b"application.limits.overrides.forge.landings_pending: 241, past its bound of 240, the most the store's landing log holds beside forge.landings_kept 16 (within 256)\n");
    }
}

#[test]
fn pending_landings_and_members_share_the_store_comment_ceiling() {
    let document = fixtures::with(
        &fixtures::document(),
        b"application.limits",
        br#"{"profile":"standard","overrides":{"forge.landings_pending":112,"forge.landing_members":64}}"#,
    );
    let directories = jig_protocol_config::Directories::working();
    for problems in [
        fixtures::named(&document, &directories).unwrap_err(),
        fixtures::document_store_limits(&document, &directories, Some(&fixtures::startup_agent().declaration()))
            .unwrap_err(),
    ] {
        assert_eq!(crate::startup::lines(&problems).as_ref(), b"application.limits.overrides.forge.landings_pending: 112, past its bound of 100, the most the store's tier comments hold ((forge.landings_kept + forge.landings_pending) * forge.landing_members + forge.changes within 8192)\n");
    }
}
