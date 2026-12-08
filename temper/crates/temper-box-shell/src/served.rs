//! The box's service and adapter (protocol/services.md, 7).
use crate::lines::note_line;
use temper_service as service;
pub use temper_service::Service;
use temper_service_shell::{BoxConnect, Served};
use temper_shell::box_connect::Reason;

mod laying;

pub const SERVED: Served<Service> = Served {
    set_local_places: None,
    with_kernel: Some(|service, kernel, file| {
        if service.worker_domain().is_some()
            && let Some(reason) = temper_worker_shell::worker::check_reach(kernel, file)
        {
            service.restrict_failed(reason, temper_config_shell::FILE);
        }
    }),
    stages: &service::STAGES,
    iterate_stage: service::iterate_stage,
    resolve: |service| temper_engine_shell::served::resolve(service.engine_component()),
    handover: |service, directories| handover(service, directories, false),
    completions: Service::completions,
    submissions: Service::submissions,
    work_pending: Service::work_pending,
    next_mechanism_deadline: Service::next_deadline,
    next_policy_deadline: Service::next_policy_deadline,
    is_empty: Service::is_empty,
    shutdown: Service::shutdown,
    check_wait_boundary: Service::check_wait_boundary,
    adopt_listener: Service::adopt_listener,
    adopt_signals: Service::adopt_signals,
    operations: Service::operations,
    ending,
    listening,
    note: |service, binary| service.notes().pop().map(|note| note_line(binary, note)),
    link: |service| service.links().pop(),
    local_link: |service| service.local_links().pop(),
    box_connect: Some(box_connect),
};

fn box_connect(service: &Service) -> Option<BoxConnect> {
    let engine = service.supervised_engine()?;
    if engine.stopping() {
        return Some(BoxConnect::Stopping);
    }
    if !engine.domain().ready() {
        return Some(BoxConnect::Waiting);
    }
    let Some(clients) = engine.bound_clients() else { return Some(BoxConnect::Waiting) };
    Some(if clients.public_origin {
        BoxConnect::Ineligible(Reason::PublicOrigin)
    } else if !clients.address.ip().is_loopback() {
        BoxConnect::Ineligible(Reason::NonLoopback)
    } else if !clients.local_sign_in {
        BoxConnect::Ineligible(Reason::LocalSignInDisabled)
    } else {
        BoxConnect::Eligible { deployment: engine.domain().deployment().id, address: clients.address }
    })
}

pub(crate) const TIMED: Served<Service> = Served {
    iterate_stage: timed_stage,
    handover: |service, directories| handover(service, directories, true),
    ..SERVED
};

pub(crate) fn timing(environment: &[crate::EnvironmentEntry]) -> bool {
    let switch = temper_test_env::PLAYGROUND_TIMING.name.as_bytes();
    environment.iter().any(|(name, value)| name.as_ref() == switch && value.as_ref() == b"1")
}

fn timed_stage(service: &mut Service, stage: service::Stage, now: skein_lib::Time, wall: skein_lib::Wall) {
    let (open, connected) = timing_state(service);
    service::iterate_stage(service, stage, now, wall);
    let (opened, connected_now) = timing_state(service);
    if opened && !open {
        laying::mark("open");
    }
    if connected_now && !connected {
        laying::mark("connected");
    }
}

fn timing_state(service: &Service) -> (bool, bool) {
    use temper_engine_domain_forge::Connection;
    service.engine_domain().map_or((false, false), |root| {
        let connected = root
            .playground()
            .is_some_and(|row| matches!(root.forge().connection(row.forge), Connection::Connected { .. }));
        (root.ready(), connected)
    })
}

fn handover(service: &mut Service, directories: &crate::Directories, timed: bool) {
    temper_engine_shell::served::handover(service.engine_component());
    keep_settings(service);
    if let Some(lay) = service.take_lay() {
        service.lay(laying::answer(directories, lay, timed));
    }
}

fn listening(service: &mut service::Service, binary: &str) -> Option<(String, bool)> {
    let note = service.listening().pop()?;
    let clients = matches!(
        &note,
        service::Note::Engine(service::EngineNote::Listening { listener: service::Listening::Clients, .. })
    );
    Some((note_line(binary, note), clients))
}
fn ending(
    service: &service::Service,
    binary: &str,
    failed: bool,
    directories: &temper_shell::directories::Directories,
    store: &[u8],
) -> (String, u8) {
    crate::lines::ending_with_binary(binary, service.end(), failed, directories, store, service.unsettled())
}

/// The engine asks; the shell alone replaces its data-directory copy.
pub(crate) fn keep_settings(service: &mut service::Service) {
    while let Some((path, bytes)) = service.engine_component().take_agents_write() {
        if let Err(why) = write_setting(crate::path(&path), &bytes) {
            service.notes().push(service::Note::Engine(temper_engine_service::Note::StartupWarning {
                line: format!("agents.setting: {why}").into_bytes().into_boxed_slice(),
            }));
        }
    }
    while let Some((path, bytes)) = service.engine_component().take_local_write() {
        if let Err(why) = write_setting(crate::path(&path), &bytes) {
            service.notes().push(service::Note::Engine(temper_engine_service::Note::StartupWarning {
                line: format!("local.setting: {why}").into_bytes().into_boxed_slice(),
            }));
        }
    }
}
pub(crate) fn write_setting(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    write_whole(path, &path.with_extension("setting.new"), bytes)
}

fn write_whole(path: &std::path::Path, temporary: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    match std::fs::remove_file(temporary) {
        Ok(()) => {}
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
        Err(why) => return Err(why),
    }
    let result = (|| {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(temporary, path)?;
        std::fs::File::open(path.parent().expect("data directory"))?.sync_all()
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    result
}
