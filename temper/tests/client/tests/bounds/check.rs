//! Every narrowed member names its sender's bound (temper/docs/design/client/testing.md, 5).
use super::kit::{self, Profile};
use jig_client_protocol_wire as jig;
use jig_protocol_worker_wire as worker;
use temper_client_domain::forge;
use temper_client_protocol_wire::v1 as application;

#[derive(Clone, Copy)]
enum Source {
    Engine(&'static str, fn(&Profile) -> u32),
    Window(&'static str),
    Client,
}
use Source::{Client, Engine, Window};

// The member names are the generated Rust fields, not display text. A new
// narrowing without an entry fails even if the table has not been edited.
fn jig_source(member: &str) -> Option<Source> {
    Some(match member {
        // The envelope binds any inner pieces limited by document_bytes first.
        "owned_record" => Engine("wire Owned.record", |_| jig::CEILINGS.owned_record),
        "refusal_circle_tasks" | "refusal_full_tasks" => Engine("tasks.circle", |p| p.core.tasks.circle),
        "escalation_decision_reject_reason" => Engine("escalation_reason_bytes", |p| p.core.escalation_reason_bytes),
        // engine/hosts/calls.rs::identity prints the u32 CallKey.position as decimal.
        "call_identity_id" => Engine("decimal CallKey.position", |_| {
            u32::try_from(skein_lib::Decimal::of(u64::from(u32::MAX)).as_bytes().len()).expect("decimal position")
        }),
        "current_call_tool" => Engine("worker wire Call.tool", |_| worker::CEILINGS.call_tool),
        "delegation_kinds" => Engine("documents.executors", |p| p.core.documents.executors),
        "provider_offer_programs"
        | "chip_phase_waiting_dependencies"
        | "chip_details_fields_dependencies"
        | "task_dependency_facts"
        | "circle_tasks"
        | "waits_on_dependencies_pending"
        | "chip_details_fields_closing_connectors_some"
        | "result_value_owner_verdict_fields_fields"
        | "bounds_create_charters"
        | "bounds_create_procedures"
        | "document_specification_parameters"
        | "document_specification_inputs"
        | "proposed_task_dependencies"
        | "retained_amendment_dependencies_some"
        | "amendment_state_dependencies"
        | "note_tasks"
        | "revision_row_items"
        | "deployment_projects"
        | "deployment_hello_refusals"
        | "deployment_person_room_refusals"
        | "deployment_task_room_refusals"
        | "deployment_connectors"
        | "project_members"
        | "project_pools"
        | "project_configured_pools"
        | "project_policy_permissions_some"
        | "subscriptions_entries"
        | "task_lineage"
        | "task_proposals"
        | "proposal_funding" => Engine("documents.lines", |p| p.core.documents.lines),
        "spend_page_rows" | "revisions_page_rows" | "wait_page_rows" => {
            Engine("documents.rows", |p| p.core.documents.rows)
        }
        "refusal_kept_pending" | "activity_kept_pending" | "person_proposal_goal_dependencies" => {
            Engine("tasks.dependencies", |p| p.core.tasks.dependencies)
        }
        // Specification is shared with the retained PersonProposalGoal, unlike Amendment.
        "specification_parameters" => Engine("tasks.parameters", |p| p.core.tasks.parameters),
        "specification_inputs" => Engine("tasks.inputs", |p| p.core.tasks.inputs),
        "recipient_roles_roles" | "setting_policy_roles" => Engine("authority.roles", |p| p.core.authority.roles),
        "setting_policy_projections" => Engine("authority.grants", |p| p.core.authority.grants),
        "setting_policy_requirements" | "rules_requirements" => {
            Engine("authority.requirements", |p| p.core.authority.requirements)
        }
        "rules_implies" => Engine("authority.implications", |p| p.core.authority.implications),
        "settings_document_held" => Engine("settings.revisions + staged head + newest", |p| {
            p.core.settings.revisions.checked_add(2).expect("held inventory bound")
        }),
        "settings_document_pending" => Engine("settings.proposals", |p| p.core.settings.proposals),
        "tree_row_proposals" => Engine("tree: one proposal per task", |_| 1),
        "tree_folded" => Window("SubjectTree.window"),
        "part_key_path_value" | "pattern_segments" => Engine("documents.segments", |p| p.core.documents.segments),
        "wait_resource_name_path" => Engine("tasks.hold_segments", |p| p.core.tasks.hold_segments),
        "charter_document_name" => Engine("authority.segments", |p| p.core.authority.segments),
        "charter_document_name_item" => Engine("authority.segment_bytes", |p| p.core.authority.segment_bytes),
        "decision_rejected_reason"
        | "decision_left_held_reason"
        | "person_answer_choice_reason"
        | "person_answer_approved_words_some"
        | "person_answer_words_value"
        | "person_answer_cannot_reason"
        | "amendment_instructions_some"
        | "amend_reason"
        | "cancel_reason"
        | "move_reason"
        | "edit_note_description"
        | "make_service_name"
        | "read_notes_description_some"
        | "edit_note_body"
        | "message_words"
        | "stop_reason"
        | "answer_question_words"
        | "new_task_dependencies"
        | "contract_verdict_choices"
        | "amendment_dependencies_some"
        | "policy_edit_permissions_mappings"
        | "edit_note_references"
        | "set_roles_holdings"
        | "subject_chips_tasks"
        | "propose_settings_items"
        | "change_settings_items" => Client,
        _ => return None,
    })
}

fn forge_source(member: &str) -> Option<Source> {
    Some(match member {
        "adopt_owner"
        | "adopt_name"
        | "adopt_first_owner"
        | "adopt_first_name"
        | "adopt_prefix"
        | "adopt_landing"
        | "adopt_checks"
        | "first_empty_org"
        | "first_empty_repository"
        | "first_ask_org"
        | "first_ask_repository"
        | "make_repository_org"
        | "make_repository_name"
        | "dismiss_making_org"
        | "dismiss_making_name" => Client,
        // Adoption, making, register_change, and the Reachable page all admit retained names.
        "adoption_owner"
        | "adoption_name"
        | "adopted_owner"
        | "adopted_name"
        | "adopted_landing"
        | "repository_making_org"
        | "repository_making_name"
        | "reached_name"
        | "change_panel_owner"
        | "change_panel_name"
        | "change_panel_branch"
        | "change_panel_landing" => Engine("forge.name_bytes", |p| p.own.forge.name_bytes),
        "connected_login" => Engine("identity.login or forge.name_bytes + BOT_LOGIN_SUFFIX", |p| {
            let identity = temper_protocol_worker_wire::v1::CEILINGS.identity_login;
            let suffix = u32::try_from(temper_engine_domain_forge::BOT_LOGIN_SUFFIX.len()).expect("bot suffix");
            identity.max(p.own.forge.name_bytes.checked_add(suffix).expect("bot name"))
        }),
        "stopped_reason" => Engine("STOPPED_TEXT_BYTES", |_| {
            u32::try_from(temper_engine_domain_forge::STOPPED_TEXT_BYTES).expect("stopped text bound")
        }),
        "playground_answer_owner" => Engine("Demo.owner", |p| p.demo_owner),
        "playground_answer_name" => Engine("Demo.name", |p| p.demo_name),
        "core_refused_refusal" => Engine("encoded jig refusal (adoption or creation)", core_refusal),
        _ => return None,
    })
}

// family::answer embeds a Jig Refusal. Its adoption and creation paths do
// not judge a settings edit. Refusals::moved emits a category, not the old
// recursive HoldReason; refusals::ending writes one row with no reason,
// party or decision. The remaining variants are bounded by Jig's sender.
fn core_refusal(profile: &Profile) -> u32 {
    use jig::Record as _;
    let ending = jig::EndingFields::Cancelled(jig::EndingCancelledFields {
        by: jig::Actor::Party(jig::ActorParty { value: u64::MAX }),
        reason: None,
        at: Some(u64::MAX),
    });
    let row = jig::Fact::Ending(jig::EndingRow { parent: None, value: ending });
    let wire = profile.jig.clients.wire;
    let ending_rows = row.measure(&wire).expect("ending row").checked_add(4).expect("ending piece prefix");
    let limits = jig::Limits { ending_rows, hold_reason_rows: 0, refusal_judged_why: 0, ..wire };
    u32::try_from(jig::Refusal::encoded_bound(&limits).expect("refusal shape")).expect("bounded refusal")
}

fn compare(
    shell: &str,
    requested_rows: u32,
    (names, ceilings, bounds): (&[&str], &[u32], &[u32]),
    source: fn(&str) -> Option<Source>,
    profiles: &[Profile],
    failures: &mut Vec<String>,
) -> [usize; 3] {
    assert_eq!(names.len(), ceilings.len());
    assert_eq!(names.len(), bounds.len());
    let mut counts = [0; 3];
    for ((member, &ceiling), &bound) in names.iter().zip(ceilings).zip(bounds) {
        if bound >= ceiling {
            continue;
        }
        match source(member) {
            Some(Engine(name, admission)) => {
                counts[0] += 1;
                for profile in profiles {
                    let admitted = admission(profile);
                    if bound < admitted.min(ceiling) {
                        failures.push(format!(
                            "{member}: {shell} {bound} < {} {name} {admitted} (wire ceiling {ceiling})",
                            profile.name
                        ));
                    }
                }
            }
            Some(Window(field)) => {
                counts[1] += 1;
                if bound < requested_rows.min(ceiling) {
                    failures.push(format!(
                        "{member}: {shell} {bound} < requested {field} {requested_rows} (wire ceiling {ceiling})"
                    ));
                }
            }
            Some(Client) => counts[2] += 1,
            None => failures.push(format!("{member}: {shell} narrows {ceiling} to {bound} without a table entry")),
        }
    }
    counts
}

#[test]
fn every_narrowing_covers_its_sender() {
    let profiles = kit::profiles();
    let jig_ceilings = jig::CEILINGS.values();
    let forge_ceilings = application::CEILINGS.values();
    let mut failures = Vec::new();
    for (shell, preset) in kit::shells() {
        let link = kit::link(&preset);
        let wire = link.wire().values();
        let mut receiving = link.receiving().values().into_boxed();
        assert_eq!(wire.as_slice().len(), receiving.len());
        for (bound, &wire) in receiving.iter_mut().zip(wire.as_slice()) {
            *bound = (*bound).min(wire);
        }
        if shell == "tools" {
            let tools = temper_client_tools::limits::tools().settings.values();
            assert_eq!(tools.as_slice().len(), receiving.len());
            for (bound, &tools) in receiving.iter_mut().zip(tools.as_slice()) {
                *bound = (*bound).min(tools);
            }
        }
        let forge = forge::wire_limits(&preset.forge).expect("shipped forge wire limits").values();
        // Task pages fill SubjectTree.window from this preset's rows.
        let rows = link.client().rows;
        let jig = compare(
            shell,
            rows,
            (jig::LIMIT_NAMES, jig_ceilings.as_slice(), &receiving),
            jig_source,
            &profiles,
            &mut failures,
        );
        let forge = compare(
            shell,
            rows,
            (application::LIMIT_NAMES, forge_ceilings.as_slice(), forge.as_slice()),
            forge_source,
            &profiles,
            &mut failures,
        );
        println!("{shell} (engine / window / client): jig {jig:?}, forge {forge:?}");
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
