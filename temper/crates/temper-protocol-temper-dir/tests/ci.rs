//! Format 1 of `.temper/ci.toml` (temper/docs/design/protocol/ci-file.md, 2–4, 6–7).
#![cfg(test)]
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "frozen fixture and ordinary test assertions"
)]

use temper_protocol_temper_dir::{CI_TOML, CiBranch, CiFile, CiFormat, CiGate, CiReport, CiTier, Fault, read_ci};

const FIXTURE: &[u8] = include_bytes!("../formats/ci/1/ci.toml");
const DEFAULTS: &[u8] = b"[[gates]]\nname = \"gate\"\nworkflow = \"gate.yml\"\nblocking = false\n\n\
[[tiers]]\nname = \"tier\"\nworkflow = \"tier.yml\"\nartifact = \"tests\"\nformat = \"junit\"\n";

#[test]
fn form_faults_name_the_key_and_its_line() {
    let rows: &[(&[u8], u32, &[u8])] = &[
        (b"\ngate = []\n", 2, b"unknown key `gate`"),
        (b"[[gates]]\nname = 'one'\nworkflow = 'one.yml'\nblocking = true\n\n\n\n\nretries = 1\n", 9, b"unknown key `retries`"),
        (
            b"[[gates]]\nname = 'one'\nworkflow = 'one.yml'\nblocking = true\nreport = { artifact = 'test', format = 'junit', label = 'all' }\n",
            5,
            b"unknown key `label`",
        ),
        (b"gates = true\n", 1, b"`gates`: an array of tables"),
        (b"tiers = [\n 1,\n]\n", 2, b"`tiers`: an array of tables"),
        (b"\n[[gates]]\nname = 'one'\nworkflow = 'one.yml'\n\n\nblocking = 1\n", 7, b"`blocking`: true or false"),
        (b"\n\n\n[[gates]]\nname = 'one'\nblocking = true\n", 4, b"`[[gates]]` has no `workflow`"),
        (b"\n[[tiers]]\nname = 'nightly'\nworkflow = 'ci.yml'\nformat = 'lines'\n", 2, b"`[[tiers]]` has no `artifact`"),
        (
            b"[[tiers]]\nname = 'tier'\nworkflow = 'ci.yml'\nartifact = 'tests'\nformat = 'lines'\nresults = false\n",
            6,
            b"`results`: text",
        ),
        (b"unknown = true\nformat = 0\n", 2, b"format: a whole number from 1"),
        (
            b"unknown = true\nformat = 2\n",
            2,
            b"format 2; this temper-engine reads format 1: upgrade it, or write the file at format 1",
        ),
    ];
    for (body, line, why) in rows {
        let faults: Box<[Fault]> = Box::new([Fault { path: CI_TOML.into(), line: *line, why: (*why).into() }]);
        assert_eq!(read_ci(body), Err(faults));
    }
}

#[test]
fn an_empty_file_reads_as_no_gates_or_tiers() {
    assert_eq!(read_ci(b""), Ok(CiFile { gates: Box::default(), tiers: Box::default() }));
}

#[test]
fn absent_keys_take_defaults() {
    let file = CiFile {
        gates: Box::new([CiGate {
            line: 1,
            name: b"gate".as_slice().into(),
            workflow: b"gate.yml".as_slice().into(),
            ignored: Box::default(),
            blocking: false,
            base: false,
            report: None,
            gate_retries: None,
            gate_timeout_ms: None,
        }]),
        tiers: Box::new([CiTier {
            line: 6,
            name: b"tier".as_slice().into(),
            workflow: b"tier.yml".as_slice().into(),
            ignored: Box::default(),
            artifact: b"tests".as_slice().into(),
            format: CiFormat::Junit,
            results: None,
            branch: CiBranch::Landing,
            span_ms: 0,
            description: None,
            tier_retries: None,
        }]),
    };
    assert_eq!(read_ci(DEFAULTS), Ok(file));
}

#[test]
fn tier_results_read_as_the_artifact_name() {
    let body = [DEFAULTS, b"results = \"results\"\n"].concat();
    let file = read_ci(&body).expect("CI file with tier results");
    assert_eq!(file.tiers[0].results.as_deref(), Some(b"results".as_slice()));
}

#[test]
fn frozen_format_one_reads_the_pinned_checks() {
    let file = CiFile {
        gates: Box::new([
            CiGate {
                line: 1,
                name: b"focused".as_slice().into(),
                workflow: b"gate.yml".as_slice().into(),
                blocking: true,
                ignored: Box::new([b"docs".as_slice().into(), b"examples/generated".as_slice().into()]),
                base: true,
                report: Some(CiReport {
                    artifact: b"gate-results".as_slice().into(),
                    format: CiFormat::Junit,
                    fuzzy: Some(b"Fuzzy".as_slice().into()),
                    matched: Some(b"Matched".as_slice().into()),
                    rest: Some(b"Rest".as_slice().into()),
                }),
                gate_retries: Some(0),
                gate_timeout_ms: Some(60_000),
            },
            CiGate {
                line: 11,
                name: b"audit".as_slice().into(),
                workflow: b"audit.yml".as_slice().into(),
                blocking: false,
                ignored: Box::default(),
                base: false,
                report: None,
                gate_retries: None,
                gate_timeout_ms: None,
            },
        ]),
        tiers: Box::new([
            CiTier {
                line: 16,
                name: b"fuzzy".as_slice().into(),
                workflow: b"fuzzy.yml".as_slice().into(),
                ignored: Box::default(),
                artifact: b"failed-tests".as_slice().into(),
                format: CiFormat::Lines,
                results: None,
                branch: CiBranch::Goals,
                span_ms: 0,
                description: None,
                tier_retries: None,
            },
            CiTier {
                line: 23,
                name: b"weekly".as_slice().into(),
                workflow: b"weekly.yml".as_slice().into(),
                ignored: Box::new([b"notes".as_slice().into()]),
                artifact: b"weekly-results".as_slice().into(),
                format: CiFormat::Junit,
                results: None,
                branch: CiBranch::Named(b"release".as_slice().into()),
                span_ms: 604_800_000,
                description: Some(b"Check \"weekly\" results in reports\\weekly.".as_slice().into()),
                tier_retries: Some(255),
            },
        ]),
    };
    assert_eq!(read_ci(FIXTURE), Ok(file));
}

mod fuzzy {
    use super::*;
    use skein_lib::Rng;

    const SEEDS: u64 = 128;
    const ROWS: u64 = 8;

    #[test]
    fn generated_ci_text_reads_to_its_values() {
        for seed in 0..SEEDS {
            let file = sample(seed);
            let text = temper_landing_fixtures::ci_text(&file);
            let mut read = read_ci(&text).unwrap_or_else(|faults| panic!("seed {seed}: {faults:?}"));
            for gate in &mut read.gates {
                gate.line = 0;
            }
            for tier in &mut read.tiers {
                tier.line = 0;
            }
            assert_eq!(read, file, "seed {seed}");
        }
    }

    fn sample(seed: u64) -> CiFile {
        let mut rng = Rng::new(seed);
        let gates = (0..rng.below(ROWS)).map(|index| gate(&mut rng, index)).collect();
        let tiers = (0..rng.below(ROWS)).map(|index| tier(&mut rng, index)).collect();
        CiFile { gates, tiers }
    }

    fn gate(rng: &mut Rng, index: u64) -> CiGate {
        CiGate {
            line: 0,
            name: format!("gate-{index}").into_bytes().into_boxed_slice(),
            workflow: b"gate\"file.yml".as_slice().into(),
            blocking: rng.chance(500),
            ignored: ignored(rng),
            base: rng.chance(500),
            report: rng.chance(500).then(|| CiReport {
                artifact: b"reports".as_slice().into(),
                format: format(rng),
                fuzzy: text(rng, b"fuzzy\""),
                matched: text(rng, b"matched\\"),
                rest: text(rng, b"rest"),
            }),
            gate_retries: retries(rng),
            gate_timeout_ms: rng.chance(500).then(|| {
                const MIN: u64 = 60_000;
                const RANGE: u64 = 86_400_000 - MIN + 1;
                MIN.checked_add(rng.below(RANGE)).expect("timeout within the allowed range")
            }),
        }
    }

    fn tier(rng: &mut Rng, index: u64) -> CiTier {
        CiTier {
            line: 0,
            name: format!("tier-{index}").into_bytes().into_boxed_slice(),
            workflow: b"tier.yml".as_slice().into(),
            ignored: ignored(rng),
            artifact: b"tests".as_slice().into(),
            format: format(rng),
            results: text(rng, "Résumé \"results\"".as_bytes()),
            branch: match rng.below(3) {
                0 => CiBranch::Landing,
                1 => CiBranch::Goals,
                _ => CiBranch::Named(b"release/staging".as_slice().into()),
            },
            span_ms: if rng.chance(500) { rng.below(604_800_000) } else { 0 },
            description: text(rng, "Résumé of \"tests\" in report\\test".as_bytes()),
            tier_retries: retries(rng),
        }
    }

    fn text(rng: &mut Rng, bytes: &[u8]) -> Option<Box<[u8]>> {
        rng.chance(500).then(|| bytes.into())
    }

    fn ignored(rng: &mut Rng) -> Box<[Box<[u8]>]> {
        if rng.chance(500) {
            Box::new([b"docs/notes".as_slice().into(), b"examples".as_slice().into()])
        } else {
            Box::default()
        }
    }

    fn retries(rng: &mut Rng) -> Option<u8> {
        rng.chance(500).then(|| rng.next_u64().to_le_bytes()[0])
    }

    fn format(rng: &mut Rng) -> CiFormat {
        if rng.chance(500) { CiFormat::Junit } else { CiFormat::Lines }
    }
}
