#[path = "tests/asks.rs"]
mod asks;
#[path = "tests/batch.rs"]
mod batch;
#[path = "tests/drift.rs"]
mod drift;
#[path = "tests/fixtures.rs"]
mod fixtures;

#[path = "tests/answers.rs"]
mod answers;
#[path = "tests/carried.rs"]
mod carried;
#[path = "tests/moves.rs"]
mod moves;

#[path = "tests/documents.rs"]
mod documents;
#[path = "tests/llm.rs"]
mod llm;
#[path = "tests/services.rs"]
mod services;

#[path = "tests/objects.rs"]
mod objects;

#[path = "tests/pages.rs"]
mod pages;
#[path = "tests/project_waits.rs"]
mod project_waits;

#[path = "tests/first_link.rs"]
mod first_link;
#[path = "tests/output.rs"]
mod output;
#[path = "tests/reads.rs"]
mod reads;
#[path = "tests/renewal.rs"]
mod renewal;

#[path = "tests/accounts.rs"]
mod accounts;
#[path = "tests/watches.rs"]
mod watches;

#[path = "tests/closing.rs"]
mod closing;

#[path = "tests/compound.rs"]
mod compound;
#[path = "tests/create.rs"]
mod create;
#[path = "tests/effects.rs"]
mod effects;
#[path = "tests/queries.rs"]
mod queries;

#[path = "tests/limits.rs"]
mod limits;

#[path = "tests/programs.rs"]
mod programs;

#[path = "tests/settings.rs"]
mod settings;
#[path = "tests/settings_restore.rs"]
mod settings_restore;

#[path = "tests/settings_change.rs"]
mod settings_change;

#[path = "tests/finishes.rs"]
mod finishes;

#[test]
fn settings_keep_one_version_and_layout_per_owner_in_order() {
    let application = crate::Served { family: Some(9), version: 2, layout: [9; 32] };
    let mut settings = fixtures::settings();
    settings.served = crate::host::served(application);
    let exchange = fixtures::Exchange::configured(fixtures::env(), settings);
    let [jig, owner] = exchange.component.settings.served.as_slice() else {
        panic!("one jig entry and one application entry")
    };
    assert_eq!(
        (jig.family, jig.version, jig.layout),
        (None, jig_client_protocol_wire::VERSION, jig_client_protocol_wire::LAYOUT)
    );
    assert_eq!(
        (owner.family, owner.version, owner.layout),
        (application.family, application.version, application.layout)
    );
}

#[test]
#[expect(clippy::disallowed_macros, reason = "ordinary test keeps the large wire-limit table on the heap")]
fn valid_refuses_each_unrepresentable_limit() {
    let limits = fixtures::env().limits;
    for (name, limits, accepted) in vec![
        ("fixture", limits, true),
        ("identity_bytes minimum", crate::Limits { identity_bytes: 7, ..limits }, false),
        ("streams minimum", crate::Limits { streams: 0, ..limits }, false),
        ("watches_per_stream minimum", crate::Limits { watches_per_stream: 0, ..limits }, false),
        ("queued_bytes minimum", crate::Limits { queued_bytes: 127, ..limits }, false),
        ("provider_codes minimum", crate::Limits { provider_codes: 0, ..limits }, false),
        ("provider_tokens minimum", crate::Limits { provider_tokens: 0, ..limits }, false),
        ("mints minimum", crate::Limits { mints: 0, ..limits }, false),
        ("message_bytes minimum", crate::Limits { message_bytes: 0, ..limits }, false),
        ("exchanges minimum", crate::Limits { exchanges: 0, ..limits }, false),
        ("reads_per_client minimum", crate::Limits { reads_per_client: 0, ..limits }, false),
        ("openings_per_client minimum", crate::Limits { openings_per_client: 0, ..limits }, false),
        ("exchanges_per_client minimum", crate::Limits { exchanges_per_client: 0, ..limits }, false),
        ("link_span minimum", crate::Limits { link_span: skein_lib::Duration::ZERO, ..limits }, false),
        ("exchange doubling", crate::Limits { exchanges: u32::MAX, ..limits }, false),
        (
            "batch reply envelope",
            crate::Limits {
                wire: jig_client_protocol_wire::Limits { batch_reply_reply_some: 0, ..limits.wire },
                ..limits
            },
            false,
        ),
        ("issuer document", crate::Limits { identity_bytes: u32::MAX, ..limits }, false),
        (
            "signed_in_token_some",
            crate::Limits {
                wire: jig_client_protocol_wire::Limits { signed_in_token_some: 39, ..limits.wire },
                ..limits
            },
            false,
        ),
        (
            "made_service_credential",
            crate::Limits {
                wire: jig_client_protocol_wire::Limits { made_service_credential: 39, ..limits.wire },
                ..limits
            },
            false,
        ),
        (
            "link_sign_in_secret",
            crate::Limits {
                wire: jig_client_protocol_wire::Limits { link_sign_in_secret: 31, ..limits.wire },
                ..limits
            },
            false,
        ),
        (
            "approval_asked_secret",
            crate::Limits {
                wire: jig_client_protocol_wire::Limits { approval_asked_secret: 31, ..limits.wire },
                ..limits
            },
            false,
        ),
        (
            "approval_sign_in_secret",
            crate::Limits {
                wire: jig_client_protocol_wire::Limits { approval_sign_in_secret: 31, ..limits.wire },
                ..limits
            },
            false,
        ),
        (
            "keyed_value_some",
            crate::Limits {
                wire: jig_client_protocol_wire::Limits { keyed_value_some: u32::MAX, ..limits.wire },
                ..limits
            },
            false,
        ),
    ] {
        assert_eq!(crate::valid(&limits), accepted, "{name}");
    }
}

#[path = "tests/jobs.rs"]
mod jobs;

#[path = "tests/public.rs"]
mod public;

#[path = "tests/model_offers.rs"]
mod model_offers;

mod provider_claims {
    use super::fixtures;
    use crate::component::provider::person;
    use jig_domain_people as people;

    #[test]
    fn empty_addresses_emit_no_email_claim() {
        let signer = people::Signer {
            kind: people::Kind::Person,
            identity: people::Identity {
                key: people::IdentityKey { provider: 1, subject: b"person@example.com".as_slice().into() },
                login: b"person".as_slice().into(),
                name: b"Person".as_slice().into(),
            },
        };
        let limits = fixtures::env().limits;
        let without = person(signer.clone(), &[], &limits).expect("person claims");
        assert!(without.email.is_none());
        let with = person(signer, &[1], &limits).expect("verified address claims");
        let email = with.email.expect("configured provider emits email");
        assert_eq!(email.address.as_ref(), b"person@example.com");
        assert!(email.verified);
    }
}

#[path = "tests/catalogue.rs"]
mod catalogue;

#[path = "tests/approval_surface.rs"]
mod approval_surface;

#[path = "tests/approval.rs"]
mod approval;

#[path = "tests/worker_pause.rs"]
mod worker_pause;

#[path = "tests/party_acts.rs"]
mod party_acts;
