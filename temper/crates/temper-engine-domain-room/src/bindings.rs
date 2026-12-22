//! Numeric model-route facts from the deployment and selections for one run.

use alloc::boxed::Box;
use jig_domain_core_vocabulary::{Model, RunCharter};
use jig_domain_link::{Form, Grant, Scheme};
use skein_lib::List;

/// The wire name's byte count for one checked endpoint and dialect.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EndpointSize {
    pub number: u32,
    pub dialect: u32,
    pub name_bytes: u32,
}

/// Name sizes and display-route facts; no names, addresses or credential values.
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

/// A configured endpoint's numeric identity, including its replay dialect.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EndpointRef {
    pub number: u32,
    pub dialect: u32,
}

/// The configured stock endpoints eligible for display references.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ContextRoutes {
    pub openai_responses: Option<EndpointRef>,
    pub claude_code: Option<EndpointRef>,
}

/// Internal route numbers, neither wire fields nor display token counts.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u32)]
pub enum ContextRoute {
    OpenAiResponses = 1,
    ClaudeCode = 2,
}

/// Display routes beside the main and carried models of an assignment.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ModelRoutes {
    main: Option<ContextRoute>,
    // Sparse, in charter order. A model without a route needs no cell.
    carried: Box<[CarriedRoute]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct CarriedRoute {
    index: u32,
    route: ContextRoute,
}

impl ModelRoutes {
    /// An assignment with no display routes.
    #[must_use]
    pub fn empty() -> Self {
        Self { main: None, carried: Box::new([]) }
    }

    #[must_use]
    pub const fn main(&self) -> Option<ContextRoute> {
        self.main
    }

    /// The route at a position in the charter, after omitted alternatives are skipped.
    #[must_use]
    pub fn carried(&self, index: usize) -> Option<ContextRoute> {
        let index = u32::try_from(index).ok()?;
        for entry in &self.carried {
            if entry.index == index {
                return Some(entry.route);
            }
            if entry.index > index {
                break;
            }
        }
        None
    }

    /// Allocation behind the sparse route list.
    #[must_use]
    pub fn owned_bytes(&self) -> u64 {
        let cells = skein_lib::len_u64(self.carried.len());
        let cell = skein_lib::len_u64(size_of::<CarriedRoute>());
        cells.checked_mul(cell).expect("owned route cells fit u64")
    }

    /// Each selected route adds at most one cell per retained policy alternative.
    #[must_use]
    pub const fn carried_count(&self) -> usize {
        self.carried.len()
    }
}

impl ContextRoutes {
    pub const NONE: Self = Self { openai_responses: None, claude_code: None };

    /// Select only the main and carried models, using each model's retained source.
    #[must_use]
    pub fn select(self, run: &RunCharter, grants: &[Grant]) -> ModelRoutes {
        if self == Self::NONE {
            return ModelRoutes::empty();
        }
        let main = self.reference(&run.policy.model, run.sources.first().copied().flatten(), grants);
        let mut carried = List::uncapped();
        let mut index = 0_u32;
        for (position, model) in run.policy.alternatives.iter().enumerate() {
            if !run.carried_models.carries(position) {
                continue;
            }
            let slot = position.checked_add(1).expect("one source slot beyond the alternative position");
            let source = run.sources.get(slot).copied().flatten();
            if let Some(route) = self.reference(model, source, grants) {
                carried.push(CarriedRoute { index, route }).expect("one route per bounded alternative");
            }
            index = index.checked_add(1).expect("bounded alternatives");
        }
        ModelRoutes { main, carried: carried.into_boxed() }
    }

    fn reference(self, model: &Model, account: Option<u32>, grants: &[Grant]) -> Option<ContextRoute> {
        let source = account?;
        let endpoint = Some(EndpointRef { number: model.endpoint, dialect: model.dialect });
        for grant in grants {
            if grant.account != source {
                continue;
            }
            match grant.form {
                Form::Credential(Scheme::Bearer)
                    if self.openai_responses == endpoint && model.name.as_ref() == b"gpt-6.1-terra" =>
                {
                    return Some(ContextRoute::OpenAiResponses);
                }
                Form::Program(_) if self.claude_code == endpoint && model.name.as_ref() == b"claude-sonnet-5-5" => {
                    return Some(ContextRoute::ClaudeCode);
                }
                Form::Credential(_) | Form::Program(_) | Form::Application => {}
            }
        }
        None
    }
}
