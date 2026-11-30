//! The generated spawned configuration, written and closed before its launch.
//! Contract: shell/settings.md, section 1.4; protocol/events.md, section 2.
use super::{AgentKind, Refused, files::check_path, root};
use crate::command::Usage;
use crate::startup::Failure;
use skein_io::file::Expect;
use skein_lib::Duration;
use skein_shell::{Clock, Kernel, Stored, Unstored};
use std::path::{Path, PathBuf};

pub(super) struct Startup<'a> {
    pub document: Option<Box<[u8]>>,
    pub kind: &'a AgentKind,
    pub chat: &'a Path,
    pub workspace: &'a Path,
    pub trace: Option<&'a smith_agent_shell::trace::TraceConfig>,
    pub exit_grace: Duration,
    pub timeout: Duration,
    pub seed: u64,
}

impl Startup<'_> {
    pub(super) fn launch(self, kernel: &mut Kernel, clock: &Clock) -> Result<smith_local_service::Launch, Refused> {
        let path = self.chat.with_extension("agent.json");
        if let Some(document) = self.document {
            let document = generated(&document, self.trace, self.exit_grace)?;
            check_path(&path)?;
            let parent = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
            let store = skein_shell::StartupStore {
                root: root(parent)?,
                directory: skein_shell::StoreDirectory::Root,
                name: path.file_name().expect("checked file name").as_encoded_bytes(),
                bytes: document,
                expected: Expect::Any,
                timeout: self.timeout,
                seed: self.seed,
            };
            let stored = skein_shell::store_file(kernel, clock, store).map_err(|why| {
                let detail = match why {
                    Unstored::Kernel(why) => format!("generated agent configuration: {why:?}"),
                    Unstored::Unsafe(_) | Unstored::TooLarge => format!("generated agent configuration: {why:?}"),
                };
                Refused::Local(Failure::Host { detail })
            })?;
            match stored {
                Stored::Kept => {}
                Stored::Conflict => unreachable!("Expect::Any cannot conflict"),
            }
        }
        Ok(self.kind.launch(root(self.workspace)?, &path))
    }
}

/// Add only the spawned child's derived grace and separate trace destination.
fn generated(
    bytes: &[u8],
    trace: Option<&smith_agent_shell::trace::TraceConfig>,
    exit_grace: Duration,
) -> Result<Box<[u8]>, Refused> {
    let mut document: serde_json::Value = serde_json::from_slice(bytes).expect("startup generated JSON");
    document
        .get_mut("profile")
        .expect("generated profile")
        .get_mut("policy")
        .expect("generated policy")
        .as_object_mut()
        .expect("policy object")
        .insert("exit_grace".into(), serde_json::json!(exit_grace.as_millis()));
    if let Some(trace) = trace {
        let mut path = trace.path.as_os_str().to_os_string();
        path.push(".agent");
        document
            .get_mut("trace")
            .expect("generated trace")
            .as_object_mut()
            .expect("trace object")
            .insert("path".into(), serde_json::json!(PathBuf::from(path)));
    }
    let bytes = serde_json::to_vec(&document).expect("generated spawned JSON");
    if bytes.len() > 1_048_576 {
        return Err(Refused::Usage(Usage("generated agent configuration exceeds 1 MiB".into())));
    }
    Ok(bytes.into_boxed_slice())
}

#[cfg(test)]
mod tests {
    use super::{Path, generated};

    #[test]
    fn the_generated_child_uses_its_hosts_exit_grace_and_trace_suffix() {
        let source = crate::settings::Source {
            layer: crate::settings::Layer::User, path: "fixture.toml".into(),
            text: "model='openai/gpt-6-luna'\n[accounts.openai]\nprovider='openai'\nsource='env'\n[endpoints.openai]\naddress='127.0.0.1:443'\n[trace]\npath='product.jsonl'\ncapture='calls'\n".into(),
        };
        let settings =
            crate::settings::from_sources(&crate::command::Shared::default(), "/synthetic".into(), &[source]).unwrap();
        let (resolved, bytes) = crate::settings::resolve::resolve_startup(&settings).unwrap();
        let host = smith_local_service::profile::host_limits(
            &resolved.agent.profile,
            &resolved.agent.service.limits,
            &resolved.agent.service.domain.limits,
        )
        .unwrap();
        let bytes = generated(&bytes, resolved.agent.trace.as_ref(), host.exit_grace)
            .unwrap_or_else(|why| panic!("{}", why.line()));
        let child = smith_agent_shell::config::from_value(serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(child.profile.policy.exit_grace, host.exit_grace);
        let trace = child.trace.unwrap();
        assert_eq!(trace.path, Path::new("product.jsonl.agent"));
        assert_eq!(trace.capture, smith_protocol_events::sinks::Capture::Calls);
    }

    #[test]
    fn program_children_validate_with_their_hosts_derived_grace() {
        // Grace and complete memory use the same declared TLS bounds with one
        // test root; this story does not need the machine's certificate bundle.
        let scratch = skein_scratch::Scratch::new("smith-program");
        let program = crate::fixture::program(&scratch);
        let trust = crate::fixture::trust(scratch.path());
        let source = crate::settings::Source {
            layer: crate::settings::Layer::User,
            path: "program.toml".into(),
            text: format!(
                "credentials='/credentials'\nmodel='anthropic/claude-opus-5-5'\n[accounts.anthropic]\nsource='program'\n[endpoints.anthropic]\nprogram='claude_code'\ntrust.system=false\ntrust.der=['{}']\n[programs]\nclaude_code='{}'\n",
                trust.display(),
                program.display()
            ),
        };
        let settings =
            crate::settings::from_sources(&crate::command::Shared::default(), "/synthetic".into(), &[source]).unwrap();
        assert!(crate::compose::program_account(&crate::settings::resolve::select(&settings).unwrap().accounts));
        let (_, bytes) = crate::settings::resolve::resolve_startup(&settings).unwrap();
        for (close_ms, write_ms, teardown_seconds, grace_seconds) in [(5000, 30000, 40, 45), (2000, 11000, 15, 17)] {
            let mut document: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            document["profile"]["policy"]["close"] = serde_json::json!(close_ms);
            document["profile"]["policy"]["write_deadline"] = serde_json::json!(write_ms);
            let agent = smith_agent_shell::config::from_value(document.clone()).unwrap();
            assert!(agent.service.program.is_some());
            assert!(agent.service.limits.events.is_none());
            let host = crate::compose::host_limits(&agent, true).unwrap();
            assert_eq!(host.teardown, skein_lib::Duration::from_secs(teardown_seconds));
            assert_eq!(host.exit_grace, skein_lib::Duration::from_secs(grace_seconds));
            let generated = generated(&serde_json::to_vec(&document).unwrap(), None, host.exit_grace)
                .unwrap_or_else(|why| panic!("{}", why.line()));
            let child = smith_agent_shell::config::from_value(serde_json::from_slice(&generated).unwrap()).unwrap();
            assert!(child.service.program.is_some());
            assert_eq!(child.profile.policy.exit_grace, host.exit_grace);
            let teardown = child
                .profile
                .policy
                .close
                .checked_add(child.profile.policy.close)
                .unwrap()
                .checked_add(child.profile.policy.write_deadline)
                .unwrap();
            assert!(host.exit_grace > teardown);
        }
    }
}
