//! The repository step's `codec_arrays` checks (tools/repository-step/design.md, 2).

use fabrig_boundary::codec_arrays::findings;

use crate::support::snapshot;

#[test]
fn generated_codecs_name_no_array_counts() {
    let failures = findings(snapshot());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
