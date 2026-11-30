//! Translate a production observation to settlement first, then any news (jig/docs/design/examples.md, 3.1–3.2).
use jig_ops_domain_infrastructure as infra;
use jig_ops_domain_observability as obs;

pub(crate) fn health(service: obs::Service, fact: obs::Fact) -> Vec<obs::SystemEvent> {
    vec![obs::SystemEvent::Fact { service: service.clone(), fact }, obs::SystemEvent::HealthChanged { service }]
}

pub(crate) fn service(service: infra::Service, fact: infra::ServiceFact, other_hand: bool) -> Vec<infra::SystemEvent> {
    if other_hand {
        return vec![
            infra::SystemEvent::Service { service: service.clone(), fact, other_hand },
            infra::SystemEvent::ServiceDrift { service },
        ];
    }
    vec![infra::SystemEvent::Service { service, fact, other_hand }]
}

pub(crate) fn environment(
    environment: infra::Environment,
    fact: Option<infra::EnvironmentFact>,
    other_hand: bool,
) -> Vec<infra::SystemEvent> {
    if other_hand && fact.is_none() {
        return vec![
            infra::SystemEvent::Environment { environment: environment.clone(), fact, other_hand },
            infra::SystemEvent::EnvironmentDrift { environment },
        ];
    }
    vec![infra::SystemEvent::Environment { environment, fact, other_hand }]
}
