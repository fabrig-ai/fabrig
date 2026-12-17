//! Generated configuration values or JSON read once before the agent opens its channel.
//! It retains endpoint names and destinations, program paths, limits, command environment,
//! and trace settings; no credential is read here.
//! Durations in JSON are milliseconds. Contract: smith/docs/design/protocol/agent.md, sections 4 and 6.

#[cfg(unix)]
use std::path::Path;

use skein_channel::StreamMode;
use skein_lib::{Duration, List};
use smith_agent_profile as service;
use smith_domain as domain;
use smith_protocol_llm as llm;
use smith_protocol_machine as machine;

use crate::trace::{Capture, TraceConfig};
use smith_agent_profile::profile::{ENDPOINTS, Layer, LimitName, Refusal};

const CONFIG_BYTES: u64 = 1 << 20;

mod document;
mod endpoints;
mod host;
use endpoints::{PreparedEndpoints, build_endpoints, build_limits};
pub use host::HostPlaces;
mod native;
#[cfg(test)]
use document::Variable;
use document::{DeclaredOverrides, Document, Endpoint, PolicyOverrides, ProfileDocument, TraceDocument, TrustDocument};
pub use native::TRUST_BYTES;

#[cfg(all(test, unix))]
use native::trust_source;
#[cfg(unix)]
pub use native::{configured_trust, find_agent_rg, find_rg, trust};
mod profile;
mod programs;
mod refusal;
use profile::build_profile;
pub use programs::{Program, ProgramName};
mod trace;
pub use refusal::ConfigurationRefusal;

/// Parsed startup configuration and the service it can build.
pub struct Configuration {
    /// The program the configuration declares (smith/docs/design/protocol/agent.md, section 4).
    pub program: Option<Program>,
    /// The endpoints the program serves; only endpoints naming a program are present.
    pub program_endpoints: std::collections::BTreeSet<u32>,
    pub service: service::Config,
    pub memory: u64,
    pub trace: Option<TraceConfig>,
    pub profile: service::profile::Profile,
    pub declarations: service::profile::Configuration,
}

/// The most kernel operations an agent of this configuration needs, including inherited resources.
#[must_use]
pub fn kernel_operations(configuration: &Configuration) -> Option<u32> {
    service::program_operations(&configuration.service)?.checked_add(extra_operations(
        configuration,
        configuration.service.limits.domain.run.directories,
        true,
        true,
        true,
    )?)
}

/// Additional operations for the inherited resources the shell closes itself.
#[must_use]
pub fn extra_operations(
    configuration: &Configuration,
    roots: u32,
    error: bool,
    run_files: bool,
    program_root: bool,
) -> Option<u32> {
    let program = configuration.service.program.as_ref();
    // A bound program's root is included in its reservation. Without a declaration there is no program root.
    let unbound_root = program_root && program.is_some() && service::programs::bound(program).is_none();
    roots.checked_add(u32::from(error))?.checked_add(u32::from(run_files))?.checked_add(u32::from(unbound_root))
}

/// Validated configuration values awaiting endpoint resolution and trust loading.
/// Decoding retains names and trust sources; it performs no DNS or filesystem effects.
pub struct Decoded {
    program: Option<Program>,
    program_endpoints: std::collections::BTreeSet<u32>,
    profile: service::profile::Profile,
    declarations: service::profile::Configuration,
    limits: service::Limits,
    domain_programs: Box<[domain::Program]>,
    environment: machine::Environment,
    path: Option<Box<[u8]>>,
    trace: Option<TraceConfig>,
    endpoints: PreparedEndpoints,
}

#[cfg(unix)]
impl Decoded {
    /// Explicit TLS trust files and the trace destination the agent will open,
    /// for the host's per-file grants.
    pub fn file_paths(&self) -> (Vec<std::path::PathBuf>, Option<&Path>) {
        let mut trust = Vec::new();
        for endpoint in &self.endpoints.llm {
            match &endpoint.transport {
                endpoints::EndpointTransport::Plaintext => {}
                endpoints::EndpointTransport::Tls { trust_der, trust: documents, .. } => {
                    if let Some(path) = trust_der {
                        trust.push(path.into());
                    }
                    if let Some(documents) = documents {
                        trust.extend(documents.der.iter().chain(&documents.pem).map(std::path::PathBuf::from));
                    }
                }
            }
        }
        (trust, self.trace.as_ref().map(|trace| trace.path.as_path()))
    }
}

/// Read one JSON document and reject unknown keys, oversized input and
/// invalid transport settings before any channel byte is read.
#[cfg(unix)]
pub fn read_decoded(path: &Path) -> Result<Decoded, String> {
    decode(&read_bytes(path)?)
}

/// Read one bounded configuration file without decoding its bytes.
#[cfg(unix)]
pub fn read_bytes(path: &Path) -> Result<Box<[u8]>, String> {
    skein_shell::read_file(path, u32::try_from(CONFIG_BYTES).expect("configuration bound fits u32")).map_err(|why| {
        match why {
            skein_shell::Unread::Absent => format!("configuration metadata: {}: file absent", path.display()),
            skein_shell::Unread::NotAFile => format!("configuration {}: not a regular file", path.display()),
            skein_shell::Unread::TooLarge { max } => {
                format!("configuration {} is larger than {max} bytes", path.display())
            }
            skein_shell::Unread::Unsafe(reason) => format!("configuration read {}: {reason:?}", path.display()),
            skein_shell::Unread::Kernel(error) => format!("configuration read {}: {error:?}", path.display()),
        }
    })
}

/// Read and resolve one native configuration, reporting trust diagnostics to stderr.
#[cfg(unix)]
pub fn read(path: &Path) -> Result<Configuration, String> {
    read_decoded(path)?.resolve(&mut std::io::stderr()).map_err(ConfigurationRefusal::detail)
}

/// Validate generated child configuration before the local host spawns it.
pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    if skein_lib::len_u64(bytes.len()) > CONFIG_BYTES {
        return Err(format!("configuration is larger than {CONFIG_BYTES} bytes"));
    }
    let document: Document = serde_json::from_slice(bytes).map_err(|error| format!("configuration JSON: {error}"))?;
    decode_document(document).map_err(ConfigurationRefusal::detail)
}

/// Decode and resolve generated child settings with native effects and stderr diagnostics.
pub fn parse(bytes: &[u8]) -> Result<Configuration, String> {
    decode(bytes)?.resolve(&mut std::io::stderr()).map_err(ConfigurationRefusal::detail)
}

// The exact encoded count supplies machine.env_bytes before the shared encoder
// validates names. Contract: smith/docs/design/protocol/limits-derivation.md, section 1.5, and smith/docs/design/protocol/limits.md, section 4.
fn environment_size_refusal() -> ConfigurationRefusal {
    ConfigurationRefusal::Profile(Refusal::Derived { limit: LimitName::deployment(Layer::Machine, "env_bytes") })
}

fn environment_bytes(variables: &[machine::Variable]) -> Result<u32, ConfigurationRefusal> {
    variables
        .iter()
        .try_fold(0_u32, |total, entry| {
            total
                .checked_add(u32::try_from(entry.name.len()).ok()?)?
                .checked_add(u32::try_from(entry.value.len()).ok()?)?
                .checked_add(1)
        })
        .ok_or_else(environment_size_refusal)
}

fn environment_refusal(error: machine::Unencodable) -> ConfigurationRefusal {
    match error {
        machine::Unencodable::Variable { index } | machine::Unencodable::Repeated { index } => {
            ConfigurationRefusal::Profile(Refusal::Environment { index })
        }
        // This configuration's exact count derives the receiving bound; a
        // smaller bound would mean the derived field cannot hold that count.
        machine::Unencodable::TooLarge { .. } => environment_size_refusal(),
    }
}

fn event_limits(
    limits: &service::Limits,
    capture: Capture,
    header: &[smith_events::EffectiveLimit],
    write_deadline: Duration,
) -> Result<smith_protocol_events::EventLimits, ConfigurationRefusal> {
    let events = smith_agent_profile::event_limits(
        limits,
        capture,
        1,
        smith_charter::CEILINGS.llm_effort_some,
        header,
        write_deadline,
    )
    .ok_or("event ownership overflow")?;
    Ok(events)
}

/// Derive the effective limits header for the configured endpoints.
pub fn effective_header(
    profile: &service::profile::Profile,
    declarations: &service::profile::Configuration,
    limits: &service::Limits,
    names: &smith_protocol_translate::Endpoints,
    endpoints: &llm::Endpoints,
) -> Result<List<smith_events::EffectiveLimit>, ConfigurationRefusal> {
    let inventory =
        service::profile::effective(profile, declarations, limits, endpoints).ok_or("effective limits overflow")?;
    let header = service::profile::header(&inventory, names, declarations).ok_or("effective names overflow")?;
    Ok(header)
}

#[cfg(test)]
fn build(document: Document) -> Result<Configuration, String> {
    decode_document(document)
        .and_then(|decoded| decoded.resolve(&mut std::io::stderr()))
        .map_err(ConfigurationRefusal::detail)
}

/// Build the agent from generated settings values, without a JSON file or byte round trip.
pub fn from_value(value: serde_json::Value) -> Result<Configuration, ConfigurationRefusal> {
    let document = serde_json::from_value(value)
        .map_err(|why| ConfigurationRefusal::Input(format!("configuration JSON: {why}")))?;
    decode_document(document)?.resolve(&mut std::io::stderr())
}

/// Resolve profile overrides before destinations or credentials are consulted.
pub fn profile_from_value(value: serde_json::Value) -> Result<service::profile::Profile, ConfigurationRefusal> {
    let document =
        serde_json::from_value(value).map_err(|why| ConfigurationRefusal::Input(format!("profile JSON: {why}")))?;
    build_profile(&document)
}

fn decode_document(document: Document) -> Result<Decoded, ConfigurationRefusal> {
    let profile = build_profile(&document.profile)?;
    let program = programs::build(document.programs)?;
    let program_endpoints = programs::endpoints(&document.endpoints, program.as_ref())?;
    if document.endpoints.is_empty() {
        return Err(ConfigurationRefusal::Profile(Refusal::Field {
            limit: LimitName::deployment(Layer::Declared, "endpoints"),
        }));
    }
    if document.endpoints.len() > usize::try_from(ENDPOINTS).expect("endpoint count fits usize") {
        return Err("too many endpoints".into());
    }
    let trace = trace::build(document.trace)?;
    let mut environment = Vec::with_capacity(document.environment.len());
    let mut path = None;
    for variable in document.environment {
        if variable.name == "PATH" {
            path = Some(Box::from(variable.value.as_bytes()));
        }
        environment.push(machine::Variable {
            name: variable.name.into_bytes().into(),
            value: variable.value.into_bytes().into(),
        });
    }
    let mut declarations = Vec::with_capacity(document.endpoints.len());
    for endpoint in &document.endpoints {
        declarations.push(build_limits(endpoint)?);
    }
    let declarations = service::profile::Configuration {
        role_bound: None,
        environment_bytes: environment_bytes(&environment)?,
        endpoints: declarations.into_boxed_slice(),
    };
    let mut limits = service::profile::derive(&profile, &declarations).map_err(ConfigurationRefusal::Profile)?;
    let domain_programs = programs::domain(&program_endpoints, &mut limits.domain)?;
    let environment = machine::Environment::encode(&environment, &limits.machine).map_err(environment_refusal)?;
    let endpoints = build_endpoints(document.endpoints, &declarations, &limits, &profile)?;
    if let Some(trace) = &trace {
        // Choose the write deadline before deriving the link. The inventory
        // sizes the sink later, once the configured endpoints are resolved.
        limits.events = Some(event_limits(&limits, trace.capture, &[], profile.policy.write_deadline)?);
    }
    limits.resolve_link(&profile, &endpoints.limits).map_err(ConfigurationRefusal::Profile)?;
    Ok(Decoded {
        program,
        program_endpoints,
        profile,
        declarations,
        limits,
        domain_programs,
        environment,
        path,
        trace,
        endpoints,
    })
}

impl Decoded {
    #[cfg(unix)]
    /// Resolve the endpoints for a native model-list request.
    pub fn list_endpoints(self) -> Result<llm::Endpoints, String> {
        llm::Endpoints::new(
            native::endpoints(
                self.endpoints.llm,
                &self.limits.llm.connection,
                &mut std::io::sink(),
                native::RootReader::Native,
            )
            .map_err(ConfigurationRefusal::detail)?,
            ENDPOINTS,
        )
        .map_err(|error| format!("LLM endpoints: {error:?}"))
    }

    /// Resolve names and load trust after the caller blocks termination signals.
    /// Trust diagnostics go only to the supplied operator writer.
    pub fn resolve(self, errors: &mut dyn std::io::Write) -> Result<Configuration, ConfigurationRefusal> {
        #[cfg(unix)]
        let lookup = find_agent_rg;
        #[cfg(not(unix))]
        let lookup = |_: Option<&[u8]>| None;
        self.resolve_native(
            errors,
            lookup,
            #[cfg(unix)]
            native::RootReader::Native,
        )
    }

    /// Resolve using the caller's bounded root-read answers for each named trust source.
    /// Machine trust is requested with no `SSL_CERT_FILE` override; a named PEM bundle carries its path.
    /// Address and command `PATH` lookup remain native.
    #[cfg(unix)]
    pub fn resolve_with_roots(
        self,
        errors: &mut dyn std::io::Write,
        mut read_roots: impl FnMut(
            &skein_shell::Trust,
            &skein_shell::RootBounds,
        ) -> Result<skein_shell::Roots, skein_shell::RootsRefusal>,
    ) -> Result<Configuration, ConfigurationRefusal> {
        self.resolve_native(errors, find_agent_rg, native::RootReader::Given(&mut read_roots))
    }

    fn resolve_native(
        self,
        errors: &mut dyn std::io::Write,
        lookup: impl FnOnce(Option<&[u8]>) -> Option<std::path::PathBuf>,
        #[cfg(unix)] mut roots: native::RootReader<'_>,
    ) -> Result<Configuration, ConfigurationRefusal> {
        let mut loaded = native::Loaded::default();
        self.resolve_with_trust(
            native::resolve,
            |der, trust| {
                loaded.endpoint_trust(
                    der,
                    trust,
                    errors,
                    #[cfg(unix)]
                    &mut roots,
                )
            },
            lookup,
        )
    }

    /// Resolve without native lookups, using the supplied TLS configuration for every TLS endpoint.
    /// Without a TLS configuration, only plaintext endpoints can resolve.
    /// The injected lookup supplies the complete startup `rg` finding.
    pub fn resolve_with(
        self,
        address: impl Fn(&str) -> Result<std::net::SocketAddr, ConfigurationRefusal>,
        tls: Option<&skein_tls::Config>,
        lookup: impl FnOnce(Option<&[u8]>) -> Option<std::path::PathBuf>,
    ) -> Result<Configuration, ConfigurationRefusal> {
        self.resolve_with_trust(
            address,
            |_, _| tls.cloned().ok_or_else(|| "TLS endpoint requires supplied trust".into()),
            lookup,
        )
    }

    fn resolve_with_trust(
        self,
        address: impl Fn(&str) -> Result<std::net::SocketAddr, ConfigurationRefusal>,
        trust: impl FnMut(Option<&str>, Option<&TrustDocument>) -> Result<skein_tls::Config, ConfigurationRefusal>,
        lookup: impl FnOnce(Option<&[u8]>) -> Option<std::path::PathBuf>,
    ) -> Result<Configuration, ConfigurationRefusal> {
        let Self {
            program,
            program_endpoints,
            profile,
            declarations,
            mut limits,
            domain_programs,
            environment,
            path,
            trace,
            endpoints,
        } = self;
        let rg = lookup(path.as_deref()).map(|path| path.into_os_string().into_encoded_bytes().into());
        let llm_endpoints = llm::Endpoints::new(
            native::endpoints_with(endpoints.llm, &limits.llm.connection, address, trust)?,
            ENDPOINTS,
        )
        .map_err(|error| format!("LLM endpoints: {error:?}"))?;
        if let Some(trace) = &trace {
            let header = effective_header(&profile, &declarations, &limits, &endpoints.channel, &llm_endpoints)?;
            limits.events =
                Some(event_limits(&limits, trace.capture, header.as_slice(), profile.policy.write_deadline)?);
        }
        let config = service::Config {
            program: programs::backend(program.as_ref(), &program_endpoints),
            limits,
            domain: domain::Config { programs: domain_programs, endpoints: endpoints.domain, limits: endpoints.limits },
            channel_endpoints: endpoints.channel,
            llm_endpoints,
            rg,
            environment,
            stream_mode: StreamMode::Two,
        };
        check_limits(&config)?;
        Ok(Configuration {
            service: config,
            memory: profile.declared.memory,
            trace,
            profile,
            declarations,
            program,
            program_endpoints,
        })
    }
}

fn check_limits(config: &service::Config) -> Result<(), ConfigurationRefusal> {
    if !service::valid(&config.limits, &config.llm_endpoints) || !service::program_valid(config) {
        return Err(ConfigurationRefusal::Profile(Refusal::Derived {
            limit: LimitName::deployment(Layer::Service, "limits"),
        }));
    }
    Ok(())
}

fn duration(millis: u64, name: LimitName) -> Result<Duration, ConfigurationRefusal> {
    let nanos = millis.checked_mul(1_000_000).ok_or(ConfigurationRefusal::Profile(Refusal::Derived { limit: name }))?;
    Ok(Duration::from_nanos(nanos))
}

/// Render a profile refusal as operator-facing UTF-8 words.
#[must_use]
pub fn profile_refusal(error: Refusal) -> String {
    String::from_utf8(service::profile::words(&error).into_vec()).expect("refusal words are UTF-8")
}

#[cfg(test)]
mod tests;
