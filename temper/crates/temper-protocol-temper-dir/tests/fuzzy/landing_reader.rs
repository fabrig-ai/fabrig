use crate::support::LANDING_BOUNDS;
use core::fmt::Write;
use skein_lib::Rng;
use temper_engine_domain_forge_vocabulary::{
    GateLast, GatePattern, JudgeFreshness,
    settings::{Flakes, LandingRule, LandingWait, LandingWay, ProjectLanding, RepairSettings, RuleApproval, RuleGate},
};
use temper_protocol_temper_dir::{landing_file_checks, read_landing_file};

#[test]
fn any_bounded_value_reads() {
    for seed in 0..128 {
        let mut rng = Rng::new(seed);
        let rules: Box<[_]> = (0..rng.below(u64::from(LANDING_BOUNDS.landing_rules).saturating_add(1)))
            .map(|_| rule(&mut rng))
            .collect();
        let landing = landing(&mut rng);
        let text = fixture(&rules, &landing);
        let file = read_landing_file(text.as_bytes()).unwrap_or_else(|faults| panic!("seed {seed}: {faults:?}"));
        assert!(landing_file_checks(&file, &LANDING_BOUNDS).is_empty(), "seed {seed}");
        assert_eq!(file.rules.into_iter().map(|row| row.rule).collect::<Box<[_]>>(), rules, "seed {seed}");
        assert_eq!(file.landing, landing, "seed {seed}");
    }
}

// Build inputs without sharing a formatter or any reading logic with the file reader.
fn fixture(rules: &[LandingRule], landing: &ProjectLanding) -> String {
    let mut text = String::new();
    for rule in rules {
        let segments = rule.pattern.segments.iter().map(|s| quote(s)).collect::<Vec<_>>().join(", ");
        let (last, value) = match &rule.pattern.last {
            GateLast::Exact(value) => ("exact", value),
            GateLast::Open(value) => ("open", value),
        };
        writeln!(
            text,
            "[[rules]]\npattern = {{ segments = [{segments}], last = '{last}', value = {} }}",
            quote(value)
        )
        .unwrap();
        writeln!(
            text,
            "enforce = {}\nci = {}\nup_to_date = {}\npull_request = {}",
            rule.enforce, rule.ci, rule.up_to_date, rule.pull_request,
        )
        .unwrap();
        let gates = rule
            .gates
            .iter()
            .map(|gate| {
                format!(
                    "{{ number = {}, blocking = {}, freshness = '{}' }}",
                    gate.number,
                    gate.blocking,
                    freshness_word(gate.freshness)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let approvals = rule
            .approvals
            .iter()
            .map(|approval| {
                format!(
                    "{{ role = {}, people = {}, freshness = '{}' }}",
                    approval.role,
                    approval.people,
                    freshness_word(approval.freshness)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(text, "gates = [{gates}]\napprovals = [{approvals}]\n").unwrap();
    }
    let by = match landing.by {
        LandingWay::Queue => "queue",
        LandingWay::Turn => "turn",
    };
    let wait = match landing.wait {
        LandingWait::Cleared => "cleared",
        LandingWait::Landed => "landed",
    };
    writeln!(text, "[landing]\nby = '{by}'\nwait = '{wait}'\nsign_off = {}", landing.temper_dir_sign_off).unwrap();
    for (key, value) in [
        ("batch", u64::from(landing.batch)),
        ("landing_attempts", u64::from(landing.landing_attempts)),
        ("gate_retries", u64::from(landing.gate_retries)),
        ("gate_timeout_ms", landing.gate_timeout_ms),
        ("tier_retries", u64::from(landing.tier_retries)),
        ("verification_bound_ms", landing.verification_bound_ms),
        ("copy_idle_ask_seconds", u64::from(landing.copy_idle_ask_seconds)),
    ] {
        writeln!(text, "{key} = {value}").unwrap();
    }
    match landing.flakes {
        None => {}
        Some(Flakes::Never) => text.push_str("flakes = 'none'\n"),
        Some(Flakes::Rerun(n)) => writeln!(text, "flakes = {{ rerun = {n} }}").unwrap(),
    }
    if let Some(repairs) = landing.repairs {
        writeln!(
            text,
            "repairs = {{ repair_goals = {}, repair_attempts = {}, repair_deadline_ms = {} }}",
            repairs.goals, repairs.attempts, repairs.deadline_ms
        )
        .unwrap();
    }
    text
}

fn quote(value: &[u8]) -> String {
    let mut text = "\"".to_owned();
    for ch in core::str::from_utf8(value).unwrap().chars() {
        match ch {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            ch if ch.is_control() => write!(text, "\\u{:04x}", u32::from(ch)).unwrap(),
            ch => text.push(ch),
        }
    }
    text.push('"');
    text
}

const fn freshness_word(freshness: JudgeFreshness) -> &'static str {
    match freshness {
        JudgeFreshness::Exact => "exact",
        JudgeFreshness::Clean => "clean",
    }
}

fn word(rng: &mut Rng) -> Box<[u8]> {
    match rng.below(5) {
        0 => "rélease".as_bytes().into(),
        1 => b"goal/\t\n\r\0\x7f".as_slice().into(),
        2 => b"\\\"'".as_slice().into(),
        3 => Box::default(),
        _ => b"feature-123".as_slice().into(),
    }
}

fn rule(rng: &mut Rng) -> LandingRule {
    let start = if rng.chance(500) { b"branch".as_slice() } else { b"forge".as_slice() };
    let segments = core::iter::once(start.into()).chain((0..rng.below(6)).map(|_| word(rng))).collect();
    let value = word(rng);
    let last = if rng.chance(500) { GateLast::Exact(value) } else { GateLast::Open(value) };
    let enforce = rng.chance(500);
    let ci = rng.chance(500);
    let up_to_date = rng.chance(500);
    LandingRule {
        pattern: GatePattern { segments, last },
        enforce,
        ci,
        up_to_date,
        pull_request: ci || up_to_date || rng.chance(500),
        sets: Box::default(),
        gates: (0..=u32::try_from(rng.below(3)).unwrap())
            .skip(1)
            .map(|number| RuleGate { number, blocking: rng.chance(500), freshness: freshness(rng) })
            .collect(),
        approvals: (0..u32::try_from(rng.below(4)).unwrap())
            .map(|role| RuleApproval {
                role,
                people: u32::try_from(rng.below(u64::from(u32::MAX)).checked_add(1).unwrap()).unwrap(),
                freshness: freshness(rng),
            })
            .collect(),
    }
}

fn freshness(rng: &mut Rng) -> JudgeFreshness {
    if rng.chance(500) { JudgeFreshness::Clean } else { JudgeFreshness::Exact }
}

fn landing(rng: &mut Rng) -> ProjectLanding {
    let wait = if rng.chance(500) { LandingWait::Cleared } else { LandingWait::Landed };
    ProjectLanding {
        by: if rng.chance(500) { LandingWay::Queue } else { LandingWay::Turn },
        batch: u16::try_from(rng.below(4).checked_add(1).unwrap()).unwrap(),
        landing_attempts: u8::try_from(rng.below(255).checked_add(1).unwrap()).unwrap(),
        temper_dir_sign_off: rng.chance(500),
        flakes: match rng.below(3) {
            0 => None,
            1 => Some(Flakes::Never),
            _ => Some(Flakes::Rerun(u32::try_from(rng.below(3)).unwrap())),
        },
        gate_retries: u8::try_from(rng.below(256)).unwrap(),
        gate_timeout_ms: rng.below(86_340_001).checked_add(60_000).unwrap(),
        tier_retries: u8::try_from(rng.below(256)).unwrap(),
        verification_bound_ms: rng.below(9_223_372_036_854_775_808),
        copy_idle_ask_seconds: u32::try_from(rng.below(31_532_401).checked_add(3_600).unwrap()).unwrap(),
        wait,
        repairs: (wait == LandingWait::Landed && rng.chance(500)).then(|| RepairSettings {
            goals: u8::try_from(rng.below(16).checked_add(1).unwrap()).unwrap(),
            attempts: u8::try_from(rng.below(8).checked_add(1).unwrap()).unwrap(),
            deadline_ms: rng.below(601_200_001).checked_add(3_600_000).unwrap(),
        }),
    }
}
