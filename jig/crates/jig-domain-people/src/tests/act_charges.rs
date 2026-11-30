#![expect(clippy::disallowed_macros, reason = "step tests are ordinary Rust (testing-strategy.md, section 4)")]
use super::valid;
use crate::tests::LIMITS;
use crate::*;
use jig_domain_contract::{ops::Op, requests::ApplicationScope};

#[test]
fn largest_acts_are_valid() {
    // Each row makes a different act the largest.
    let name_bytes = u32::try_from(NAME_BYTES).unwrap();
    let long_reason = name_bytes * 2;
    let short_adoption = u32::try_from(size_of::<Box<[u8]>>() * 2).unwrap();
    for (words, amendment_bytes) in
        [(long_reason, short_adoption), (LIMITS.words, LIMITS.amendment_bytes), (LIMITS.words, short_adoption)]
    {
        let limits = Limits { program_hosts: 1, words, amendment_bytes, ..LIMITS };
        let adopt = (
            ApplicationScope::Project(1),
            Op::Adopt {
                adoption: Adoption {
                    resource: ResourceName {
                        connector: 1,
                        path: Box::new([
                            vec![0; usize::try_from(amendment_bytes).unwrap() - size_of::<Box<[u8]>>()].into()
                        ]),
                    },
                    role: ResourceRole::Owned,
                    options: Box::new([]),
                },
            },
        );
        let close = (
            ApplicationScope::Project(1),
            Op::Close { task: 1, grace: None, reason: vec![0; usize::try_from(words).unwrap()].into() },
        );
        let project = (
            ApplicationScope::Deployment,
            Op::MakeProject { maker: Some(1), name: "a".repeat(NAME_BYTES).into(), policy: 1 },
        );
        for (scope, op) in [adopt, close, project] {
            valid(&limits, scope, &op).unwrap();
        }
    }
}

#[test]
fn a_grant_at_the_configured_bound_fits() {
    // The fixture declares one connector's full set of acts.
    const ACT_GRANTS: u32 = 1;
    let domain = Domain::new(
        &Limits { act_grants: ACT_GRANTS, ..LIMITS },
        Box::new([]),
        1,
        Box::new([ActGrant { connector: 1, may: ActKind::ALL.into() }]),
    );
    assert_eq!(domain.grants.len(), usize::try_from(ACT_GRANTS).unwrap());
    assert_eq!(domain.grants.as_ref(), &[ActGrant { connector: 1, may: ActKind::ALL.into() }]);
}

#[test]
fn grant_count_is_bounded_by_connector_numbers() {
    const CONNECTOR_NUMBERS: u32 = 1_u32 << u16::BITS;
    for (act_grants, fits) in [(CONNECTOR_NUMBERS, true), (CONNECTOR_NUMBERS + 1, false)] {
        assert_eq!(crate::valid(&Limits { act_grants, ..LIMITS }), fits);
    }
}
