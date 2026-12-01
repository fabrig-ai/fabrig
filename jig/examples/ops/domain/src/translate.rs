//! Application vocabulary in small total functions. Copy the core/host pairs;
//! replace tool declarations (domain/root.md, 6).
use alloc::boxed::Box;
use jig_domain_contract::{Connector as ContractConnector, Declaration};
use jig_ops_domain_connectors::{Connector, number};
use jig_ops_domain_infrastructure as infrastructure;
use jig_ops_domain_observability as observability;

/// Collect the configured connectors' own declarations for the engine.
pub(crate) fn declarations(backend: infrastructure::Backend, limits: &crate::Limits) -> [Declaration; 2] {
    [
        observability::declaration(
            ContractConnector(number(Connector::Observability)),
            &limits.observability.vocabulary,
        ),
        infrastructure::declaration(
            ContractConnector(number(Connector::Infrastructure)),
            backend,
            &limits.infrastructure.vocabulary,
        ),
    ]
}

/// Decode configured envelopes before giving the typed templates to their owner.
pub(crate) fn observability(
    triage: Box<[observability::TriageTemplate]>,
    lead: Box<[observability::LeadTemplate]>,
    limits: &crate::Limits,
) -> observability::Domain {
    let policy = limits.policy;
    let mut domain = observability::Domain::with_templates(&limits.observability, triage.clone())
        .with_leads(&limits.observability, lead.clone())
        .with_contract(
            ContractConnector(number(Connector::Observability)),
            observability::Requirements {
                healthy_replica_requirement: policy.healthy_replica_requirement,
                low_load_requirement: policy.low_load_requirement,
                scale_down_load_percent: policy.scale_down_load_percent,
                scale_down_load_seconds: policy.scale_down_load_seconds,
                freshness_seconds: policy.verdict_freshness_seconds,
            },
        );
    for template in triage {
        if let Some(batch) = jig_ops_protocol_observability::lead(&template.delegate, &policy.delegate) {
            domain.prepare_triage(template.number, batch);
        }
    }
    for template in lead {
        if let Some(batch) = jig_ops_protocol_observability::lead(&template.delegate, &policy.delegate) {
            domain.prepare_lead(template.number, batch);
        }
    }
    domain
}
