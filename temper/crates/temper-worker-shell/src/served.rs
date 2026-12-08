//! The binary's service adapter (protocol/services.md, 7).
use crate::lines;
use temper_service_shell::Served;
use temper_worker_service::worker_alone as service;
pub const SERVED: Served<service::Service> = Served {
    set_local_places: Some(service::Service::set_local_places),
    with_kernel: Some(|service, kernel, file| {
        if let Some(reason) = crate::worker::check_reach(kernel, file) {
            service.restrict_failed(reason, temper_config_shell::FILE);
        }
    }),
    stages: &service::STAGES,
    iterate_stage: service::iterate_stage,
    resolve: |_| {},
    completions: service::Service::completions,
    submissions: service::Service::submissions,
    operations: service::Service::operations,
    work_pending: service::Service::work_pending,
    next_mechanism_deadline: service::Service::next_deadline,
    next_policy_deadline: service::Service::next_policy_deadline,
    is_empty: service::Service::is_empty,
    shutdown: service::Service::shutdown,
    ending: lines::worker_service_ending,
    handover: |_, _| {},
    listening: lines::worker_listening_line,
    note: lines::worker_note_line,
    link: |_| None,
    local_link: |_| None,
    box_connect: None,
    check_wait_boundary: service::Service::check_wait_boundary,
    adopt_listener: service::Service::adopt_listener,
    adopt_signals: service::Service::adopt_signals,
};
