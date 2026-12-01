//! The repository step's smith design checks (tools/repository-step/design.md, 3).

use fabrig_boundary::smith;
use skein_scratch::paths::workspace;

#[test]
fn authored_guards_name_design_sections() {
    let errors = smith::authored_guard_breaches(&workspace());
    assert!(errors.is_empty(), "smith benchmark guards:\n{}", errors.join("\n"));
}
