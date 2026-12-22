//! Resolve selected route numbers to display token counts.

use jig_protocol_config::{Endpoint, EndpointAddress, Transport};
use temper_engine_domain::charter_fit::{ContextRoute, ContextRoutes as RouteFacts, EndpointRef};

/// The sender's display bindings for the configured stock routes.
#[derive(Debug)]
pub struct ContextRoutes {
    openai_responses: Option<Binding>,
    claude_code: Option<Binding>,
}

#[derive(Clone, Copy, Debug)]
struct Binding {
    endpoint: EndpointRef,
    cap: u32,
}

impl ContextRoutes {
    /// A similarly named custom endpoint does not inherit the public route's reference.
    #[must_use]
    pub fn configured(endpoints: &[Endpoint]) -> Self {
        let mut routes = Self { openai_responses: None, claude_code: None };
        for endpoint in endpoints {
            let identity = EndpointRef { number: endpoint.number, dialect: endpoint.dialect };
            if stock_responses(endpoint) {
                routes.openai_responses = Some(Binding { endpoint: identity, cap: 475_000 });
            }
            if endpoint.name.as_ref() == b"anthropic"
                && endpoint.provider.as_ref() == b"anthropic"
                && endpoint.program.as_deref() == Some(b"claude_code")
            {
                routes.claude_code = Some(Binding { endpoint: identity, cap: 1_000_000 });
            }
        }
        routes
    }

    pub(crate) fn facts(&self) -> RouteFacts {
        RouteFacts { openai_responses: identity(self.openai_responses), claude_code: identity(self.claude_code) }
    }

    pub(super) fn resolve(&self, route: ContextRoute, endpoint: EndpointRef, window: u32) -> Option<u32> {
        let binding = match route {
            ContextRoute::OpenAiResponses => self.openai_responses,
            ContextRoute::ClaudeCode => self.claude_code,
        }?;
        if binding.endpoint != endpoint {
            return None;
        }
        Some(window.min(binding.cap))
    }
}

fn identity(binding: Option<Binding>) -> Option<EndpointRef> {
    match binding {
        Some(binding) => Some(binding.endpoint),
        None => None,
    }
}

fn stock_responses(endpoint: &Endpoint) -> bool {
    if endpoint.name.as_ref() != b"openai"
        || endpoint.provider.as_ref() != b"openai"
        || endpoint.dialect != 3 // OpenAI Responses.
        || endpoint.program.is_some()
        || !endpoint.headers.is_empty()
    {
        return false;
    }
    let host = match &endpoint.address {
        EndpointAddress::Host { name, port: 443 } => name.as_ref() == b"api.openai.com",
        EndpointAddress::Host { .. } | EndpointAddress::Socket(_) => false,
    };
    host && match &endpoint.transport {
        Transport::Tls { server_name, .. } => server_name.as_ref() == b"api.openai.com",
        Transport::Plaintext => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::fixtures;
    use jig_domain_link::{Form, Grant, Scheme};

    #[test]
    fn estimates_use_the_assigned_route_not_the_models_name_alone() {
        const TERRA: &[u8] = b"gpt-6.1-terra";
        const SONNET: &[u8] = b"claude-sonnet-5-5";
        const ASSIGNED: u32 = 1_048_576;
        const LOWER: u32 = 200_000;
        let mut endpoints = skein_lib::List::uncapped();
        for provider in temper_engine_service_stock::providers() {
            for endpoint in provider.endpoints {
                endpoints.push(endpoint).unwrap();
            }
        }
        let openai = endpoint(endpoints.as_slice(), b"openai");
        let program = endpoint(endpoints.as_slice(), b"anthropic");
        let api = endpoint(endpoints.as_slice(), b"anthropic-api");
        let routes = ContextRoutes::configured(endpoints.as_slice());
        let sign_in = Form::Credential(Scheme::Bearer);
        let key = Form::Credential(Scheme::Key);
        let claude = Form::Program(jig_domain_link::SourceName::new(b"test-source").unwrap());
        let mut root = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
        root.run.sources = Box::new([Some(2)]);
        for (model, endpoint, dialect, form, window, expected) in [
            (TERRA, openai, 3, sign_in, ASSIGNED, Some(475_000)),
            (TERRA, openai, 3, sign_in, LOWER, Some(LOWER)),
            (TERRA, openai, 3, key, ASSIGNED, None),
            (TERRA, openai, 2, sign_in, ASSIGNED, None),
            (b"unmeasured", openai, 3, sign_in, ASSIGNED, None),
            (SONNET, program, 2, claude, ASSIGNED, Some(1_000_000)),
            (SONNET, api, 2, key, ASSIGNED, None),
        ] {
            let selected = &mut root.run.policy.model;
            selected.name = model.into();
            selected.endpoint = endpoint;
            selected.dialect = dialect;
            selected.window = window;
            let grant = Grant { form, account: 2, generation: 1, valid: skein_lib::Duration::from_secs(60) };
            let other = Grant { form: sign_in, account: 3, ..grant };
            let choice = routes.facts().select(&root.run, &[other, grant]);
            let endpoint = EndpointRef { number: endpoint, dialect };
            let resolved = match choice.main() {
                Some(route) => routes.resolve(route, endpoint, window),
                None => None,
            };
            assert_eq!(resolved, expected, "{model:?}, {form:?}");
        }
        for endpoint in endpoints.iter_mut() {
            if endpoint.number == openai {
                endpoint.transport = Transport::Plaintext;
            }
        }
        let selected = &mut root.run.policy.model;
        selected.endpoint = openai;
        selected.dialect = 3;
        selected.name = TERRA.into();
        let grant = Grant { form: sign_in, account: 2, generation: 1, valid: skein_lib::Duration::from_secs(60) };
        assert_eq!(ContextRoutes::configured(endpoints.as_slice()).facts().select(&root.run, &[grant]).main(), None);
    }

    fn endpoint(endpoints: &[Endpoint], name: &[u8]) -> u32 {
        for endpoint in endpoints {
            if endpoint.name.as_ref() == name {
                return endpoint.number;
            }
        }
        panic!("stock endpoint is missing")
    }
}
