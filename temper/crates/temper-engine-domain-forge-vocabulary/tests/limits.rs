//! The deployment hook ceiling's conversion (configuration/limit-settings.md, 2.3).
#![cfg(test)]
use temper_engine_domain_forge_vocabulary::Limits;
use temper_limits_fixtures::root_resume::FORGE_LIMITS;

#[test]
fn hook_ceiling_rounds_up_to_whole_seconds() {
    // Stock, one fractional second, and both bounds.
    const CASES: [(u32, u32); 4] = [(3_600_000, 3_600), (1_500, 2), (1_000, 1), (86_400_000, 86_400)];
    for (ms, seconds) in CASES {
        let limits = Limits { hook_timeout_max_ms: ms, ..FORGE_LIMITS };
        assert_eq!(limits.hook_ceiling_seconds(), seconds);
    }
}
