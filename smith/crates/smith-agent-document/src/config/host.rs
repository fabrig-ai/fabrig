//! The agent's startup environment overlays its validated configuration (smith/docs/design/protocol/agent.md, 3).
//! The overlay retains no control variables in a child environment and performs no native reads.

use smith_protocol_machine as machine;

use super::{Configuration, ConfigurationRefusal, environment_bytes, environment_refusal};

const PROGRAM_FILES: &[u8] = b"SMITH_PROGRAM_FILES";
const REACH: &[u8] = b"SMITH_REACH";
const REQUEST_DUMP: &[u8] = b"TEMPER_INTERNAL_DUMP_LLM";

/// Agent-only startup settings read from its host's environment.
pub struct HostPlaces {
    /// An existing absolute directory, checked by the shell before use.
    pub program_files: Option<Box<[u8]>>,
    /// The host set `SMITH_REACH`.
    pub reach: bool,
}

fn private(name: &[u8]) -> bool {
    name.starts_with(b"SMITH_") || name == REQUEST_DUMP
}

impl Configuration {
    /// Apply the host's spawn environment and return its agent-only settings.
    pub fn apply_host_environment(
        &mut self,
        host: impl IntoIterator<Item = machine::Variable>,
    ) -> Result<HostPlaces, ConfigurationRefusal> {
        let mut entries = Vec::new();
        for entry in self.service.environment.command_entries() {
            let equal = skein_lib::bytes::find(&entry, b"=").expect("encoded configuration entry");
            let (name, tail) = entry.split_at(equal);
            let (_, value) = tail.split_first().expect("entry separates name from value");
            if !private(name) {
                entries.push(machine::Variable { name: name.into(), value: value.into() });
            }
        }
        let mut program_files = None;
        let mut reach = false;
        for variable in host {
            match variable.name.as_ref() {
                PROGRAM_FILES => program_files = Some(variable.value),
                REACH => reach = true,
                name if !private(name) => {
                    if let Some(previous) = entries.iter_mut().find(|entry| entry.name == variable.name) {
                        previous.value = variable.value;
                    } else {
                        entries.push(variable);
                    }
                }
                _ => {}
            }
        }
        let bytes = environment_bytes(&entries)?;
        let limits = machine::Limits { env_bytes: bytes, ..self.service.limits.machine };
        self.service.environment = machine::Environment::encode(&entries, &limits).map_err(environment_refusal)?;
        self.service.limits.machine = limits;
        self.declarations.environment_bytes = bytes;
        Ok(HostPlaces { program_files, reach })
    }
}
