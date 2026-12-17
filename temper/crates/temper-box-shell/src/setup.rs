//! The setup owner checks its document before commands read any files.
use jig_protocol_config as config;
use temper_forge_setup::{check::Checked, problem};
use temper_service::startup::Named;

#[derive(Debug)]
pub struct Deployment {
    pub named: Named,
    pub checked: Checked,
    pub limits: temper_box_machine::limits::Limits,
    pub demo: Option<temper_fake::demo::Demo>,
}

pub fn check_with(
    bytes: &[u8],
    directories: &config::Directories,
    given: &temper_service::stock::Given,
) -> Result<Deployment, String> {
    check_over(bytes, directories, given, None)
}
pub fn check_over(
    bytes: &[u8],
    directories: &config::Directories,
    given: &temper_service::stock::Given,
    limits: Option<(&config::Limits, &temper_service::limits::Limits)>,
) -> Result<Deployment, String> {
    check_over_for(bytes, directories, given, limits, temper_fake::demo::Playground::Whiteboard)
}

/// The same checked configuration for an explicitly composed playground.
pub(crate) fn check_over_for(
    bytes: &[u8],
    directories: &config::Directories,
    given: &temper_service::stock::Given,
    limits: Option<(&config::Limits, &temper_service::limits::Limits)>,
    screenplay: temper_fake::demo::Playground,
) -> Result<Deployment, String> {
    let named = match limits {
        Some((jig, own)) => temper_service::startup::named_with_limits(bytes, directories, given, jig, own),
        None => temper_service::startup::named_with(bytes, directories, given),
    }
    .map_err(|why| String::from_utf8_lossy(&temper_service::startup::lines(&why)).into_owned())?;
    let mut listeners = match &named.clients {
        config::Address::Addr(a) => a.socket().into_iter().collect::<Vec<_>>(),
        config::Address::Host { .. } => Vec::new(),
    };
    if let Some(webhooks) = &named.webhooks
        && let config::Address::Addr(a) = &webhooks.listener
        && let Some(socket) = a.socket()
    {
        listeners.push(socket);
    }
    let setup_overrides: Vec<_> = match limits {
        Some((_jig, own)) => temper_service::limits::NAMES
            .iter()
            .filter(|row| {
                row.name.starts_with("setup.")
                    && !matches!(row.name, "setup.runs" | "setup.states" | "setup.state_life_ms")
            })
            .map(|row| (Box::from(row.name.as_bytes()), (row.value)(own)))
            .collect(),
        None => named.overrides.iter().filter(|(name, _)| name.starts_with(b"setup.")).cloned().collect(),
    };
    let (setup_limits, fetch_bytes) = temper_forge_setup::check::limits(&setup_overrides)
        .map_err(|why| String::from_utf8_lossy(&problem::lines(&why)).into_owned())?;
    let checked =
        Checked { limits: setup_limits, fetch_bytes, setup: temper_forge_setup::Setup { entries: Box::new([]) } };
    let mut problems = temper_service::startup::Problems::empty();
    let facts = temper_fake::demo::Facts { llm: &named.llm, listeners: &listeners, directories };
    let documents = match screenplay {
        temper_fake::demo::Playground::Whiteboard => {
            temper_fake::demo::Documents::Whiteboard(crate::scripted::whiteboard().map_err(|why| line(&why))?)
        }
        temper_fake::demo::Playground::Widget => temper_fake::demo::Documents::Widget,
    };
    let demo = temper_fake::demo::read_with(&facts, documents).map_err(|why| line(&why))?;
    if let Some(demo) = &demo {
        temper_service::startup::redirect_ports(
            &named.redirects,
            Some(demo.llm().listen().port()),
            temper_service::startup::Listener::Demo,
            &mut problems,
        );
    }
    if !problems.is_empty() {
        return Err(String::from_utf8_lossy(&temper_service::startup::lines(&problems)).into_owned());
    }
    let limits = box_limits(&named.overrides)?;
    Ok(Deployment { named, checked, limits, demo })
}
/// The box's playground facts, never read from a document member.
pub(crate) fn playground(demo: &temper_fake::demo::Demo) -> temper_service::settings::Demo {
    temper_service::settings::Demo {
        provider: demo.provider(),
        key_file: demo.llm().key().into(),
        story: demo.story().clone(),
        cues: demo.llm().asked().iter().map(|script| script.cue.clone()).collect(),
    }
}
pub fn check(bytes: &[u8], directories: &config::Directories) -> Result<Deployment, String> {
    let given = temper_service::stock::Given::Stock.with_providers(
        temper_service::stock::providers(),
        Box::new([temper_service::stock::scripted(crate::scripted::PREFERRED)]),
    );
    check_with(bytes, directories, &given)
}

fn line(why: &temper_fake::Refusal) -> String {
    String::from_utf8_lossy(&why.line()).into_owned()
}

fn box_limits(overrides: &[(Box<[u8]>, u64)]) -> Result<temper_box_machine::limits::Limits, String> {
    use temper_box_machine::limits::{self, Refused};
    let mut limits = limits::stock();
    let mut problems = Vec::new();
    let prefix = "application.limits.overrides.";
    for (name, value) in overrides.iter().filter(|(name, _)| name.starts_with(b"box.")) {
        if let Err(why) = limits::apply(&mut limits, name, *value) {
            let reason = match why {
                Refused::Unknown => "no limit of temper's has this name",
                Refused::Range => "outside its type",
            };
            problems.push(format!("{prefix}{}: {reason}", String::from_utf8_lossy(name)));
        }
    }
    if let Err(why) = limits::check(&limits) {
        let names = why.names();
        let name = String::from_utf8_lossy(names[0]);
        let reason = match names.get(1) {
            Some(other) => format!("must agree with {}", String::from_utf8_lossy(other)),
            None => "past its bound".into(),
        };
        problems.push(format!("{prefix}{name}: {reason}"));
    }
    if problems.is_empty() { Ok(limits) } else { Err(problems.join("\n")) }
}

/// Give the shared forge commands the engine member of this shell's checked document.
pub fn engine(
    bytes: &[u8],
    directories: &config::Directories,
) -> Result<temper_engine_shell::setup::Deployment, String> {
    let Deployment { named, checked, limits, demo } = check(bytes, directories)?;
    Ok(temper_engine_shell::setup::Deployment { named: named.into_engine(), checked, limits, demo })
}
