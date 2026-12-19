#[global_allocator]
static HEAP: skein_world::domain::heap::Counting = skein_world::domain::heap::Counting;
mod box_results;
mod chat_files;
mod checkpoints;
mod derived;
mod drift;
mod family;
mod figures;
pub(crate) mod fixtures;
mod hello_words;
mod limit_settings;
mod owner_sets;
mod scaled;
mod start_words;
mod store_route;
mod tokens;
mod tools;

#[test]
fn undeclared_connector_names_the_missing_configuration_path() {
    use crate::startup::checks::membership;
    use jig_domain_contract::{Connector, StartProblem};
    use jig_protocol_config::{Path, What};

    const CONNECTOR: u16 = 2;
    let expected = (Path::root().member(b"engine").member(b"connectors"), What::Missing);
    assert_eq!(membership(StartProblem::Undeclared { connector: Connector(CONNECTOR) }), expected);
}
