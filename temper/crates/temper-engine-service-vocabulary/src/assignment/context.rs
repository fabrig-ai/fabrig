//! Display references for the routes measured side by side (temper/docs/design/client/tui/pages/chat.md, 1).

use jig_domain_link::{Form, Grant, Scheme};
use jig_protocol_config::{Endpoint, EndpointAddress, Transport};
use smith_domain_run::charter::Llm;

/// The configured endpoints to which Temper's built-in display references apply.
#[derive(Debug)]
pub struct ContextRoutes {
    openai_responses: Option<u32>,
    claude_code: Option<u32>,
}

impl ContextRoutes {
    /// A similarly named custom endpoint does not inherit the public route's reference.
    #[must_use]
    pub fn configured(endpoints: &[Endpoint]) -> Self {
        let mut routes = Self { openai_responses: None, claude_code: None };
        for endpoint in endpoints {
            if stock_responses(endpoint) {
                routes.openai_responses = Some(endpoint.number);
            }
            if endpoint.name.as_ref() == b"anthropic"
                && endpoint.provider.as_ref() == b"anthropic"
                && endpoint.program.as_deref() == Some(b"claude_code")
            {
                routes.claude_code = Some(endpoint.number);
            }
        }
        routes
    }

    pub(super) fn reference(&self, llm: &Llm, grants: &[Grant]) -> Option<u32> {
        let source = llm.account?;
        for grant in grants {
            if grant.account != source {
                continue;
            }
            match grant.form {
                Form::Credential(Scheme::Bearer)
                    if self.openai_responses == Some(llm.endpoint.0) && llm.model.as_ref() == b"gpt-6.1-terra" =>
                {
                    return Some(llm.window.min(475_000));
                }
                Form::Program(_)
                    if self.claude_code == Some(llm.endpoint.0) && llm.model.as_ref() == b"claude-sonnet-5-5" =>
                {
                    return Some(llm.window.min(1_000_000));
                }
                Form::Credential(_) | Form::Program(_) | Form::Application => {}
            }
        }
        None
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
        let root = fixtures::assignment_with(fixtures::repository(7, b"acme", b"shop"));
        let mut llm = temper_engine_smith::charter(&root).llm;
        llm.account = Some(2);
        for (model, endpoint, form, window, expected) in [
            (TERRA, openai, sign_in, ASSIGNED, Some(475_000)),
            (TERRA, openai, sign_in, LOWER, Some(LOWER)),
            (TERRA, openai, key, ASSIGNED, None),
            (b"unmeasured", openai, sign_in, ASSIGNED, None),
            (SONNET, program, claude, ASSIGNED, Some(1_000_000)),
            (SONNET, api, key, ASSIGNED, None),
        ] {
            llm.model = model.into();
            llm.endpoint.0 = endpoint;
            llm.window = window;
            let grant = Grant { form, account: 2, generation: 1, valid: skein_lib::Duration::from_secs(60) };
            let other = Grant { form: sign_in, account: 3, ..grant };
            assert_eq!(routes.reference(&llm, &[other, grant]), expected, "{model:?}, {form:?}");
        }
        for endpoint in endpoints.iter_mut() {
            if endpoint.number == openai {
                endpoint.transport = Transport::Plaintext;
            }
        }
        llm.endpoint.0 = openai;
        llm.model = TERRA.into();
        let grant = Grant { form: sign_in, account: 2, generation: 1, valid: skein_lib::Duration::from_secs(60) };
        assert_eq!(ContextRoutes::configured(endpoints.as_slice()).reference(&llm, &[grant]), None);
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
