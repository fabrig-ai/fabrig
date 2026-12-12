//! File-held checks without the settings carrier (temper/docs/design/protocol/ci-file.md, 5).
use super::{LIMITS, REPO};
use crate::{Follows, GateTries, Limits, RepositoryGates, Tier, Tries, ci_checks};
use skein_lib::Duration;
use temper_engine_domain_forge_landing::{Gate, GateReport};
use temper_engine_domain_forge_tiers::Format;
use temper_protocol_temper_dir::{CI_TOML, CiFile, Fault, read_ci};

pub(super) const GATE_A: &str = "[[gates]]\nname = 'alpha'\nworkflow = 'alpha.yml'\nblocking = true\n";
pub(super) const GATE_B: &str = "[[gates]]\nname = 'beta'\nworkflow = 'beta.yml'\nblocking = false\n";
const TIER_A: &str = "[[tiers]]\nname = 'alpha'\nworkflow = 'nightly.yml'\nartifact = 'tests'\nformat = 'lines'\n";
const TIER_B: &str =
    "[[tiers]]\nname = 'weekly'\nworkflow = 'weekly.yml'\nartifact = 'weekly-tests'\nformat = 'junit'\n";
const ONE: Limits = Limits { gates: 1, tiers: crate::TierLimits { tiers: 1, ..LIMITS.tiers }, ..LIMITS };

#[test]
fn ci_rows_become_ordered_repository_checks_and_try_overrides() {
    const TIER_FIRST: &str = "[[tiers]]\nname = 'nightly'\nworkflow = 'nightly.yml'\nartifact = 'tests'\nformat = 'lines'\n\
                              branch = 'goal'\nspan_ms = 60000\ntier_retries = 2\n";
    let file = parse(&[
        TIER_FIRST,
        GATE_A,
        "base = true\nignored = ['docs/generated']\nreport = { artifact = 'abcde-abcde-abcde-abcde-abcde-ab', format = 'junit', fuzzy = 'Fuzzy' }\n\
         gate_retries = 0\ngate_timeout_ms = 86400000\n",
        GATE_B,
        TIER_B,
        "branch = 'release'\ndescription = 'Extended cases'\nresults = 'all-cases'\n",
    ]);
    let gates = RepositoryGates {
        repository: REPO,
        gates: Box::new([
            Gate {
                name: b"alpha".as_slice().into(),
                workflow: b"alpha.yml".as_slice().into(),
                ignored: Box::new([b"docs/generated".as_slice().into()]),
                blocking: true,
                base: true,
                report: Some(GateReport {
                    artifact: b"abcde-abcde-abcde-abcde-abcde-ab".as_slice().into(),
                    format: Format::Junit,
                    fuzzy: Some(b"Fuzzy".as_slice().into()),
                    matched: None,
                    rest: None,
                }),
            },
            Gate {
                name: b"beta".as_slice().into(),
                workflow: b"beta.yml".as_slice().into(),
                ignored: Box::default(),
                blocking: false,
                base: false,
                report: None,
            },
        ]),
        tiers: Box::new([
            Tier {
                name: b"nightly".as_slice().into(),
                workflow: b"nightly.yml".as_slice().into(),
                ignored: Box::default(),
                artifact: b"tests".as_slice().into(),
                format: Format::Lines,
                results: None,
                follows: Follows::Goals,
                span: Some(Duration::from_millis(60_000)),
                description: Box::default(),
            },
            Tier {
                name: b"weekly".as_slice().into(),
                workflow: b"weekly.yml".as_slice().into(),
                ignored: Box::default(),
                artifact: b"weekly-tests".as_slice().into(),
                format: Format::Junit,
                results: Some(b"all-cases".as_slice().into()),
                follows: Follows::Branch(b"release".as_slice().into()),
                span: None,
                description: b"Extended cases".as_slice().into(),
            },
        ]),
    };
    let tries = Tries {
        gates: Box::new([
            GateTries { retries: Some(0), timeout_ms: Some(86_400_000) },
            GateTries { retries: None, timeout_ms: None },
        ]),
        tiers: Box::new([Some(2), None]),
    };
    assert_eq!(ci_checks(&file, REPO, &LIMITS), Ok((gates, tries)));
}

#[test]
fn ci_reuses_settings_refusals_at_the_responsible_table() {
    let rows: &[(&[&str], u32, &[u8])] = &[
        (&[GATE_A, TIER_A], 5, b"tiers.name: also names a gate"),
        (&[TIER_A, "\n\n\n\n\n\n", GATE_A], 12, b"gates.name: given twice"),
        (&[GATE_A, GATE_B], 5, b"gates: passes forge.gates"),
        (&[TIER_A, TIER_B], 6, b"tiers: passes forge.tiers.tiers"),
        (&["\n", GATE_A, "gate_timeout_ms = 1000\n"], 2, b"gate_timeout_ms: must be 60000 to 86400000"),
        (
            &[GATE_A, "report = { artifact = 'abcde-abcde-abcde-abcde-abcde-abc', format = 'lines' }\n"],
            1,
            b"artifact: must be 1 to 32 bytes without /",
        ),
        (&[TIER_B, "description = ''\n"], 1, b"description: must be 1 to 120 bytes of UTF-8 without controls"),
        (&["\n", TIER_B, "results = ''\n"], 2, b"results: must be 1 to 32 bytes without /"),
        (&[TIER_B, "results = 'archive/junit'\n"], 1, b"results: must be 1 to 32 bytes without /"),
        (&[TIER_B, "results = 'abcde-abcde-abcde-abcde-abcde-abc'\n"], 1, b"results: must be 1 to 32 bytes without /"),
    ];
    for (body, line, why) in rows {
        let file = parse(body);
        let fault = Fault { path: CI_TOML.into(), line: *line, why: (*why).into() };
        assert_eq!(ci_checks(&file, REPO, &ONE).unwrap_err().as_ref(), [fault]);
    }
}

#[expect(clippy::disallowed_methods, reason = "join text fragments in the test fixture")]
fn parse(parts: &[&str]) -> CiFile {
    read_ci(parts.concat().as_bytes()).expect("well-formed CI")
}
