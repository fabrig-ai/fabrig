use alloc::boxed::Box;
use temper_engine_domain_ways::CharterLine;
mod change;
mod copy_holdings;

#[test]
fn the_forge_declares_that_it_follows_settings_revisions() {
    assert!(crate::configuration::forge_declaration(1, 1).settings_revisions);
}

#[test]
fn card_lines_read_the_tree_not_the_settings_charter() {
    const CAREFUL: &[u8] = b".temper/charters/careful.md";
    const BUILDER: &[u8] = b".temper/charters/builder.md";
    let files: &[(&[u8], &[u8])] = &[
        (
            CAREFUL,
            b"+++\nsettings = 'reviewer'\nline = 'Reviews changes for safety.'\n+++\nCheck inputs. Then check output.",
        ),
        (BUILDER, b"+++\nsettings = 'implementer'\n+++\nMake the change. Then prove it."),
    ];
    assert_eq!(
        crate::project_ways::read_card_lines(files),
        Box::from([
            CharterLine { name: b"careful".as_slice().into(), line: b"Reviews changes for safety.".as_slice().into() },
            CharterLine { name: b"builder".as_slice().into(), line: b"Make the change.".as_slice().into() },
        ])
    );
}

use jig_domain_tasks as tasks;
use skein_lib::Duration;
pub(crate) fn task_limits() -> tasks::Limits {
    let retry = tasks::Retry { retries: 1, base: Duration::from_millis(10), max: Duration::from_secs(1) };
    tasks::Limits {
        charter_parts: 8,
        tasks: 2,
        funders: 4,
        project_tasks: 2,
        project_goals: 2,
        grace: Duration::from_secs(5),
        tree_tasks: 2,
        depth: 1,
        delegates: 1,
        references: 2,
        subscriptions: 2,
        batch: 1,
        batch_bytes: 131_072,
        dependencies: 1,
        circle: 2,
        holdings: 2,
        hold_kinds: 2,
        placed_holds: 2,
        project_placed_holds: 2,
        party_placed_holds: 2,
        exemptions: 2,
        resource_reports: 64,
        pools: 2,
        hold_segments: 4,
        hold_bytes: 128,
        hold_waiters: 2,
        hold_wait: Duration::from_secs(10),
        inputs: 1,
        spec_bytes: 64,
        parameters: 1,
        result_bytes: 128,
        run_inbox: 4,
        inbox_messages: 4,
        inbox_bytes: 128,
        message_bytes: 64,
        person_stall: Duration::from_secs(3600),
        proposal_stall: Duration::from_millis(10),
        escalation_stall: Duration::from_secs(3600),
        saved_resources: 2,
        contract_choices: 1,
        charters: 1,
        charter_documents: 2,
        authority_grants: 1,
        authority_segments: 1,
        authority_bytes: 32,
        executor_kinds: 1,
        retries: tasks::Retries {
            transient: retry,
            permanent: retry,
            run: retry,
            agent: retry,
            lost: retry,
            invalid: retry,
            infrastructure: retry,
        },
        facts: 2,
        room_refusals: 2,
    }
}

use jig_domain_core_vocabulary::notes;
pub(crate) fn note_limits() -> notes::Limits {
    notes::Limits {
        scopes: 1,
        entries_per_scope: 1,
        party_entries: 1,
        party_bytes: 16,
        pattern_bytes: 32,
        description_bytes: 16,
        body_bytes: 128,
        references: 1,
        load_rows: 1,
        lines: 1,
        recalled: 1,
    }
}
