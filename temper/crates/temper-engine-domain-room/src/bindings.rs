//! The startup facts needed to size a charter without resolving it.

use alloc::boxed::Box;
use jig_domain_link::{Form, Grant, Scheme};

/// The wire name's byte count for one checked endpoint and dialect.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EndpointSize {
    pub number: u32,
    pub dialect: u32,
    pub name_bytes: u32,
}

/// Name sizes and display-reference eligibility; no names, addresses or credential values.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Bindings {
    pub endpoints: Box<[EndpointSize]>,
    pub context_routes: ContextRoutes,
}

impl Bindings {
    /// A binding must agree with the model's endpoint number and replay dialect.
    #[must_use]
    pub fn endpoint_bytes(&self, number: u32, dialect: u32) -> Option<u32> {
        for endpoint in &self.endpoints {
            if endpoint.number == number && endpoint.dialect == dialect {
                return Some(endpoint.name_bytes);
            }
        }
        None
    }
}

/// The configured stock endpoints eligible for display references.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ContextRoutes {
    pub openai_responses: Option<u32>,
    pub claude_code: Option<u32>,
}

/// Which display reference the protocol should fill, without its value.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ContextReference {
    OpenAiResponses,
    ClaudeCode,
}

impl ContextRoutes {
    pub const NONE: Self = Self { openai_responses: None, claude_code: None };

    /// A reference is present only for the measured model, endpoint and grant form.
    #[must_use]
    pub fn reference(
        self,
        endpoint: u32,
        model: &[u8],
        account: Option<u32>,
        grants: &[Grant],
    ) -> Option<ContextReference> {
        let source = account?;
        for grant in grants {
            if grant.account != source {
                continue;
            }
            match grant.form {
                Form::Credential(Scheme::Bearer)
                    if self.openai_responses == Some(endpoint) && model == b"gpt-6.1-terra" =>
                {
                    return Some(ContextReference::OpenAiResponses);
                }
                Form::Program(_) if self.claude_code == Some(endpoint) && model == b"claude-sonnet-5-5" => {
                    return Some(ContextReference::ClaudeCode);
                }
                Form::Credential(_) | Form::Program(_) | Form::Application => {}
            }
        }
        None
    }
}
