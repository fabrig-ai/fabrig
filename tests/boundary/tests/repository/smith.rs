//! The repository step's smith benchmark guard check (tools/repository-step/design.md, 3).

use fabrig_boundary::smith;

use super::support::snapshot;

#[test]
fn authored_guards_name_smith_packages() {
    let errors = smith::authored_guard_breaches(snapshot());
    assert!(errors.is_empty(), "smith benchmark guards:\n{}", errors.join("\n"));
}
