//! The repository step's jig checks (tools/repository-step/design.md, 2).

use jig_boundary::{
    Files,
    repository::{self, Inventory},
};
use std::sync::OnceLock;

pub(super) fn files_under(directory: &str) -> Files<'static> {
    let snapshot = super::support::snapshot();
    Files::new(
        snapshot.root(),
        snapshot.under(directory),
        move |path| snapshot.bytes(path),
        move |path| snapshot.is_file(path),
    )
}

fn inventory() -> &'static Inventory<'static> {
    static INVENTORY: OnceLock<Inventory<'static>> = OnceLock::new();
    INVENTORY.get_or_init(|| Inventory::new(files_under("jig")))
}

#[test]
fn production_manifests_do_not_link_core_children() {
    repository::children::production_manifests_do_not_link_core_children(&files_under(""));
}

#[test]
fn the_kit_inherits_from_the_workspace_manifest_above_it() {
    repository::the_kit_inherits_from_the_workspace_manifest_above_it(inventory());
}

#[test]
fn production_source_does_not_read_through_engine_core() {
    repository::engine_surface::production_source_does_not_read_through_engine_core(&files_under(""));
}

#[test]
fn production_engine_exposes_only_its_constructor() {
    repository::engine_surface::production_engine_exposes_only_its_constructor(&files_under(""));
}

#[test]
fn the_store_codecs_world_is_among_the_workspace_worlds() {
    repository::the_store_codecs_world_is_among_the_workspace_worlds(inventory());
}

#[test]
fn store_schema_module_names_pass_the_source_guard() {
    repository::store_schema_module_names_pass_the_source_guard(inventory());
}

#[test]
fn client_link_depends_only_on_client_vocabulary_and_foundation() {
    repository::client_link_depends_only_on_client_vocabulary_and_foundation(inventory());
}

#[test]
fn the_test_store_links_only_its_codec_boundary_and_foundation() {
    repository::the_test_store_links_only_its_codec_boundary_and_foundation(inventory());
}

#[test]
fn engine_clients_link_only_their_boundary_wire_and_foundation() {
    repository::engine_clients_link_only_their_boundary_wire_and_foundation(inventory());
}

#[test]
fn the_store_files_kit_uses_only_the_store_and_foundation() {
    repository::the_store_files_kit_uses_only_the_store_and_foundation(inventory());
}

#[test]
fn the_native_shell_links_only_the_clients_components_and_foundation() {
    repository::the_native_shell_links_only_the_clients_components_and_foundation(inventory());
}

#[test]
fn engine_http_links_only_its_component_and_foundation() {
    repository::engine_http_links_only_its_component_and_foundation(inventory());
}

mod accounts {
    use super::inventory;
    use jig_boundary::repository::accounts;

    #[test]
    fn the_accounts_part_links_only_its_vocabulary_store_configuration_and_skein() {
        accounts::the_accounts_part_links_only_its_vocabulary_store_configuration_and_skein(inventory());
    }
}

mod tools {
    use super::inventory;
    use jig_boundary::repository::tools;

    #[test]
    fn core_tools_link_no_smith() {
        tools::core_tools_link_no_smith(inventory());
    }

    #[test]
    fn core_tools_link_no_application() {
        tools::core_tools_link_no_application(inventory());
    }
}

mod names {
    use super::inventory;
    use jig_boundary::repository::names;

    #[test]
    fn versioned_codec_names_require_a_schema() {
        names::versioned_codec_names_require_a_schema(inventory());
    }

    #[test]
    fn kept_codec_names_require_a_retained_schema() {
        names::kept_codec_names_require_a_retained_schema(inventory());
    }
}

mod attributes {
    use super::inventory;
    use jig_boundary::repository::attributes;

    #[test]
    fn kit_lint_exceptions_use_expect() {
        attributes::kit_lint_exceptions_use_expect(inventory());
    }
}

mod graph {
    use super::inventory;
    use jig_boundary::repository::graph;

    #[test]
    fn no_kit_crate_depends_on_an_application_crate_even_when_empty() {
        graph::no_kit_crate_depends_on_an_application_crate_even_when_empty(inventory());
    }

    #[test]
    fn core_and_children_use_only_the_kit_and_foundation_even_when_empty() {
        graph::core_and_children_use_only_the_kit_and_foundation_even_when_empty(inventory());
    }

    #[test]
    fn hosts_and_translation_use_only_their_core_vocabularies_even_when_empty() {
        graph::hosts_and_translation_use_only_their_core_vocabularies_even_when_empty(inventory());
    }

    #[test]
    fn host_hub_links_only_foundation_and_link_values() {
        graph::host_hub_links_only_foundation_and_link_values(inventory());
    }

    #[test]
    fn client_view_links_only_its_domain_and_foundation() {
        graph::client_view_links_only_its_domain_and_foundation(inventory());
    }

    #[test]
    fn client_domain_depends_on_foundation_alone() {
        graph::client_domain_depends_on_foundation_alone(inventory());
    }

    #[test]
    fn client_and_engine_step_crates_share_no_dependencies() {
        graph::client_and_engine_step_crates_share_no_dependencies(inventory());
    }

    #[test]
    fn client_transcript_is_the_client_only_smith_link() {
        graph::client_transcript_is_the_client_only_smith_link(inventory());
    }

    #[test]
    fn scripted_engine_links_only_client_codecs_foundation_and_the_shared_name_rule() {
        graph::scripted_engine_links_only_client_codecs_foundation_and_the_shared_name_rule(inventory());
    }

    #[test]
    fn test_client_domain_links_only_its_child_owner_vocabulary_and_foundation() {
        graph::test_client_domain_links_only_its_child_owner_vocabulary_and_foundation(inventory());
    }

    #[test]
    fn test_connector_vocabulary_and_client_value_kit_keep_their_exact_roles() {
        graph::test_connector_vocabulary_and_client_value_kit_keep_their_exact_roles(inventory());
    }

    #[test]
    fn test_client_view_links_only_client_children_and_foundation() {
        graph::test_client_view_links_only_client_children_and_foundation(inventory());
    }

    #[test]
    fn client_world_joins_only_the_client_and_test_roles() {
        graph::client_world_joins_only_the_client_and_test_roles(inventory());
    }

    #[test]
    fn ops_connector_identities_link_only_the_foundation() {
        graph::ops_connector_identities_link_only_the_foundation(inventory());
    }

    #[test]
    fn ops_client_domain_is_step_code_with_only_client_and_connector_vocabulary() {
        graph::ops_client_domain_is_step_code_with_only_client_and_connector_vocabulary(inventory());
    }

    #[test]
    fn ops_client_view_is_step_code_with_only_client_and_connector_vocabulary() {
        graph::ops_client_view_is_step_code_with_only_client_and_connector_vocabulary(inventory());
    }

    #[test]
    fn protocol_crates_link_no_application_crate_even_when_empty() {
        graph::protocol_crates_link_no_application_crate_even_when_empty(inventory());
    }

    #[test]
    fn worker_wire_links_only_the_codec_channel_and_version_vocabulary() {
        graph::worker_wire_links_only_the_codec_channel_and_version_vocabulary(inventory());
    }

    #[test]
    fn only_the_charter_transcript_store_and_worker_protocols_link_smith_even_when_empty() {
        graph::only_the_charter_transcript_store_and_worker_protocols_link_smith_even_when_empty(inventory());
    }

    #[test]
    fn test_processes_link_only_their_smith_protocols_even_when_empty() {
        graph::test_processes_link_only_their_smith_protocols_even_when_empty(inventory());
    }

    #[test]
    fn client_crates_link_no_engine_side_crate_even_when_empty() {
        graph::client_crates_link_no_engine_side_crate_even_when_empty(inventory());
    }

    #[test]
    fn configuration_links_only_its_vocabulary_and_foundation() {
        graph::configuration_links_only_its_vocabulary_and_foundation(inventory());
    }

    #[test]
    fn client_wire_links_only_its_codec_and_foundation() {
        graph::client_wire_links_only_its_codec_and_foundation(inventory());
    }

    #[test]
    fn ops_client_wire_links_only_its_codec_and_foundation() {
        graph::ops_client_wire_links_only_its_codec_and_foundation(inventory());
    }

    #[test]
    fn engine_worker_channels_link_only_their_boundary_configuration_and_foundation() {
        graph::engine_worker_channels_link_only_their_boundary_configuration_and_foundation(inventory());
    }

    #[test]
    fn worker_link_links_only_its_wire_host_and_channel_vocabulary() {
        graph::worker_link_links_only_its_wire_host_and_channel_vocabulary(inventory());
    }

    #[test]
    fn client_crates_carry_the_client_prefix() {
        graph::client_crates_carry_the_client_prefix(inventory());
    }

    #[test]
    fn client_domain_crate_links_only_the_foundation() {
        graph::client_domain_crate_links_only_the_foundation(inventory());
    }

    #[test]
    fn client_step_crates_link_no_http_but_the_mapping() {
        graph::client_step_crates_link_no_http_but_the_mapping(inventory());
    }

    #[test]
    fn client_crate_links_only_its_domain_link_and_foundation() {
        graph::client_crate_links_only_its_domain_link_and_foundation(inventory());
    }

    #[test]
    fn link_values_depend_on_skein_lib_alone() {
        graph::link_values_depend_on_skein_lib_alone(inventory());
    }

    #[test]
    fn contract_values_depend_only_on_foundation_and_link_values() {
        graph::contract_values_depend_only_on_foundation_and_link_values(inventory());
    }
}

mod kits {
    use super::inventory;
    use jig_boundary::repository::kits;

    #[test]
    fn kit_packages_depend_on_no_world_except_world_kits() {
        kits::kit_packages_depend_on_no_world_except_world_kits(inventory());
    }

    #[test]
    fn kit_packages_have_no_dev_dependency_cycles() {
        kits::kit_packages_have_no_dev_dependency_cycles(inventory());
    }

    #[test]
    fn drop_in_kits_link_no_test_application_package() {
        kits::drop_in_kits_link_no_test_application_package(inventory());
    }
}

mod vocabulary {
    use super::inventory;
    use jig_boundary::repository::vocabulary;

    #[test]
    fn kit_sources_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_02_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_02_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_03_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_03_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_04_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_04_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_05_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_05_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_06_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_06_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_07_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_07_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_08_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_08_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_09_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_09_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_10_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_10_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_11_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_11_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_12_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_12_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_13_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_13_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_14_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_14_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_15_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_15_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn kit_sources_part_16_keep_the_kit_vocabulary() {
        vocabulary::kit_sources_part_16_keep_the_kit_vocabulary(inventory());
    }

    #[test]
    fn the_workspace_share_keeps_the_kit_vocabulary() {
        vocabulary::the_workspace_share_keeps_the_kit_vocabulary(inventory());
    }

    #[test]
    fn name_fixture_reports_each_file_line_and_breach() {
        vocabulary::name_fixture_reports_each_file_line_and_breach(inventory());
    }
}
