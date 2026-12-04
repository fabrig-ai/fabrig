//! The application's limits and channel edges (protocol/limits.md).

use jig_test_connector as connector;
use jig_test_domain as root;
use skein_lib::Duration;

pub const SMALL: connector::Limits = connector::Limits {
    tasks: 8,
    adoptions: 16,
    subscriptions: 16,
    pools: 4,
    resources: 16,
    topics: 4,
    kinds: 8,
    requirements: 4,
    procedures: 4,
    actions_per_procedure: 8,
    facts: 16,
    judges: 4,
    values: 8,
    value_bytes: 4096,
    staged: 8,
    entries: 8,
    made: 16,
    resources_per_effect: 4,
    max_attempts: 3,
    write_lifetime: Duration::from_secs(30),
    clock_margin: Duration::from_secs(5),
    resources_per_task: 4,
    subscribers_per_topic: 8,
    lost_per_pool: 8,
    path_segments: 4,
    segment_bytes: 256,
};
pub const STANDARD: connector::Limits = connector::Limits {
    tasks: 32,
    adoptions: 64,
    subscriptions: 64,
    resources: 64,
    facts: 64,
    values: 32,
    staged: 32,
    entries: 32,
    made: 64,
    ..SMALL
};

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub root: root::Limits,
    pub store: jig_protocol_store::Limits,
    pub io: skein_io::Limits,
    pub accounts: skein_oauth_accounts::Limits,
    pub workers: jig_protocol_engine_workers::Limits,
    pub clients: jig_protocol_engine_clients::Limits,
    pub clients_http: jig_protocol_engine_clients_http::Limits,
    pub server: crate::server::Limits,
}
/// The test service's small bounds over the application's base, for tests alone.
#[must_use]
pub fn small(jig: &jig_protocol_config::Limits) -> Limits {
    over(jig, SMALL, 8)
}

/// The test service's standard bounds over the application's base.
#[must_use]
pub fn stock(jig: &jig_protocol_config::Limits) -> Limits {
    over(jig, STANDARD, 16)
}

fn over(jig: &jig_protocol_config::Limits, connector: connector::Limits, connections: u32) -> Limits {
    let accounts = jig.driver;
    let journal = root::JournalSizes {
        commits: jig.journal.commits,
        writes: jig.journal.writes,
        door: jig.journal.door,
        release: jig.journal.release,
    };
    Limits {
        root: root::Limits {
            engine: jig.core,
            connector,
            journal,
            watermark: root::default_watermark(&journal),
            public_watermark: root::default_watermark(&journal).checked_div(2).expect("half the watermark"),
            routes: jig.routes,
        },
        store: jig_protocol_store::Limits {
            core: jig.core,
            commits: jig_protocol_store::sizes::Commits { in_flight: jig.journal.commits, writes: jig.journal.writes },
            ..jig.store
        },
        io: jig.io,
        accounts,
        workers: workers(jig),
        clients: jig.clients,
        clients_http: jig.clients_http,
        server: crate::server::Limits {
            peer_end: crate::server::PeerEnd::Call,
            connections,
            http: skein_http::server::Limits {
                head: 4096,
                headers: 32,
                body: u64::from(jig.clients_http.body),
                read: jig.clients_http.read,
                response: 1024,
                send: jig.clients_http.send,
            },
            stall: Duration::from_secs(30),
        },
    }
}

fn workers(jig: &jig_protocol_config::Limits) -> jig_protocol_engine_workers::Limits {
    let core = jig.core;
    let hub = jig.hub;
    let link = jig.link;
    let ceilings = jig_protocol_worker_wire::CEILINGS;
    let sizes = jig_protocol_worker_wire::sizes::Sizes {
        output_chunk: link.output_chunk_bytes,
        output_room: jig.link_output_room().expect("job output room fits the channel bound"),
        application_ask: hub.application_ask_bytes,
        application_answer: hub.application_answer_bytes,
        program_sources: core.fleet.program_sources,
        piece: hub.piece_bytes,
        charter: u32::try_from(hub.charter_bytes).expect("channel byte bound"),
        transcript: u32::try_from(hub.transcript_bytes).expect("channel byte bound"),
        turn: u32::try_from(hub.turn_bytes).expect("channel byte bound"),
        message: core.tasks.message_bytes,
        sender: ceilings.message_sender,
        call_name: u32::try_from(core.fleet.call_name_bytes).expect("call name bound"),
        tool_name: ceilings.call_tool,
        call_input: core.call_answer_bytes,
        model_record: u32::try_from(jig_protocol_charter::model_record_bound().expect("bounded model record"))
            .expect("channel byte bound"),
        model_refusal: ceilings.model_words_words,
        answer: core.call_answer_bytes,
        result: u32::try_from(hub.outcome_bytes).expect("channel byte bound"),
        detail: hub.detail_bytes,
        grant: jig.driver.client.document.token_bytes,
        name: link.name,
        secret: link.secret,
        items: 0,
        left: 0,
        saved: 0,
        evidence: u32::try_from(hub.delivery_evidence_bytes).expect("channel byte bound"),
        resource: 0,
        slots: core.fleet.slots,
        calls: hub.run_calls,
        turns: hub.turns,
        inbox: core.tasks.run_inbox,
        answered: core.call_records,
        models: ceilings.bounds_endpoints,
        workstreams: core.fleet.workstreams,
        accounts: core.accounts.accounts,
        credentials: core.accounts.credentials,
        facts: link.facts,
    };
    jig_protocol_engine_workers::Limits {
        room: jig.io.largest_room(),
        sizes,
        names: link.names,
        workers: core.fleet.workers,
        opening: link.opening,
        chunk: link.chunk,
        handshake: link.handshake,
        hello: link.hello,
        ping: link.ping,
        silence: link.silence,
        stall: link.stall,
    }
}

pub(super) fn worker_link(worker: &jig_protocol_config::Worker) -> jig_protocol_worker_link::Limits {
    let limits = worker.limits.as_ref().expect("checked worker limits");
    let profile = limits.link;
    let mut sizes = workers(limits).sizes;
    sizes.slots = worker.slots;
    jig_protocol_worker_link::Limits {
        sizes,
        chunk: profile.chunk,
        room: limits.io.largest_room(),
        handshake: profile.handshake,
        ping: profile.ping,
        silence: profile.silence,
        stall: profile.stall,
        backoff: profile.backoff,
        ceiling: profile.ceiling,
        proved: profile.proved,
        grace: worker.graces.grace,
        busy: profile.busy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_uses_the_test_services_small_bounds() {
        let jig = jig_protocol_config_fixtures::small();
        let limits = small(&jig);
        assert_eq!(limits.server.connections, 8);
        assert_eq!(limits.root.connector.tasks, SMALL.tasks);
    }

    #[test]
    fn stock_uses_the_test_services_standard_bounds() {
        let jig = jig_protocol_config::stock();
        let limits = stock(&jig);
        assert_eq!(limits.server.connections, 16);
        assert_eq!(limits.root.connector.tasks, 32);
    }

    #[test]
    fn both_constructors_translate_the_given_base() {
        // A distinct body bound shows that the supplied base is translated.
        const BODY: u32 = 1234;
        let mut jig = jig_protocol_config::stock();
        jig.clients_http.body = BODY;
        for limits in [small(&jig), stock(&jig)] {
            assert_eq!(limits.server.http.body, u64::from(BODY));
        }
    }

    #[test]
    fn the_output_frame_fits_both_profiles_without_raising_io_output() {
        for profile in [jig_protocol_config::stock(), jig_protocol_config_fixtures::small()] {
            let limits = workers(&profile);
            let sizes = jig_protocol_worker_wire::sizes::Sizes { slots: profile.hub.slots, ..limits.sizes };
            let link = jig_protocol_worker_link::Limits {
                sizes,
                chunk: profile.link.chunk,
                room: limits.room,
                handshake: profile.link.handshake,
                ping: profile.link.ping,
                silence: profile.link.silence,
                stall: profile.link.stall,
                backoff: profile.link.backoff,
                ceiling: profile.link.ceiling,
                proved: profile.link.proved,
                grace: Duration::from_secs(30),
                busy: profile.link.busy,
            };
            assert_eq!(sizes.output_chunk, 65_536);
            assert_eq!(u64::from(sizes.output_room), profile.hub.output_room_bytes);
            assert_eq!(link.room, 1_048_576);
            assert!(jig_protocol_worker_link::valid(&link));
            assert!(jig_protocol_engine_workers::valid(&limits));
        }
    }

    #[test]
    fn each_profile_reserves_a_largest_piece_fact_and_maps_the_hubs_bound() {
        use jig_protocol_worker_wire::{Kind, sizes};
        for name in [jig_protocol_config_fixtures::small(), jig_protocol_config::stock()] {
            let profile = name;
            let sizes = workers(&profile).sizes;
            assert_eq!(sizes.piece, profile.hub.piece_bytes);
            let codec = sizes::limits(&sizes).expect("profile codec limits");
            assert_eq!(codec.piece_bytes, profile.hub.piece_bytes);
            let frame = sizes::largest_body(&sizes, Kind::Fact).expect("fact body") + 8;
            assert_eq!(frame, 4470);
            let cap = sizes::worker_cap(&sizes).expect("worker cap");
            assert!(cap.facts >= frame, "{name:?}: reserve {} must hold {frame}", cap.facts);
            assert!(cap.cap.frames >= cap.facts / 25);
        }
    }
}

#[cfg(test)]
mod public_tests {
    use super::*;

    #[test]
    fn public_admission_follows_the_effective_watermark() {
        for jig in [jig_protocol_config_fixtures::small(), jig_protocol_config::stock()] {
            let limits = small(&jig);
            assert_eq!(limits.root.public_watermark, limits.root.watermark / 2);
        }
    }
}
