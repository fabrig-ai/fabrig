//! The connector's making rows meet the setup host.
//!
//! The coordinator decides which row runs and how it ends. Here the routing reads the rows off the root, serves the
//! `Copying` mark from the row, and answers the connector's acknowledgement of it.
use alloc::boxed::Box;
use skein_forge_setup::host;
use skein_lib::{Secret, Token};
use temper_engine_domain_forge as domain;
use temper_engine_domain_forge_setup::making::{Fact, Row};

/// Some forge has a row the coordinator may have to retry, adopt or start.
pub(super) fn pending(engine: &crate::engine::Engine) -> bool {
    for forge in engine.workers.forges.iter() {
        if engine.domain.making_due(forge.number).is_some()
            || engine.domain.next_making(forge.number).is_some()
            || engine.setup.core.making_waiting(forge.number)
        {
            return true;
        }
    }
    false
}

/// What the forge's rows ask: its made row due for adoption, and its oldest waiting row with the starter its first
/// commit holds. Nothing is read while the setup host has no runtime to make with.
pub(super) fn fact(engine: &crate::engine::Engine, forge: u16) -> Option<Fact> {
    engine.setup.runtime.as_ref()?;
    let due = engine.domain.making_due(forge);
    let next = match engine.domain.next_making(forge) {
        Some(row) => Some(row_of(engine, row)),
        None => None,
    };
    if due.is_none() && next.is_none() {
        return None;
    }
    Some(Fact { due, next })
}

fn row_of(engine: &crate::engine::Engine, row: &domain::RepositoryMaking) -> Row {
    let mut record = None;
    for row_record in engine.domain.forges().rows {
        if row_record.number == row.key.forge {
            record = Some(row_record);
            break;
        }
    }
    let record = record.expect("making belongs to a kept forge");
    let label = match &record.first {
        Some(first) => first.label.as_ref(),
        None => match record.mode {
            domain::Mode::Owned | domain::Mode::Fake => b"temper-host".as_slice(),
            domain::Mode::Managed | domain::Mode::Connected => b"docker".as_slice(),
        },
    };
    let files = Box::new([host::File {
        path: temper_forge_setup::STARTER_PATH.into(),
        content: temper_forge_setup::starter_workflow(label).expect("admission checks the runner label"),
    }]);
    Row { key: row.key.clone(), from: row.from.clone(), files }
}

/// The plan of a making run is within the limits the host runs under: admission and the starter profile prove it.
pub(super) fn checked(engine: &crate::engine::Engine, run: Token, plan: &host::Plan) {
    let Some(active) = engine.setup.core.runs().get(&run) else { return };
    if active.kind != super::lifecycle::Kind::Making {
        return;
    }
    let limits = engine.setup.runtime.as_ref().expect("making runtime").making_limits();
    let string_bytes = engine.setup.env.limits.string_bytes;
    match plan {
        host::Plan::Create { .. } => assert!(
            skein_forge_setup::given::check_create(&limits, string_bytes, plan).is_ok(),
            "making admission and starter profile prove Create inputs"
        ),
        host::Plan::Copy { .. } => assert!(
            skein_forge_setup::given::check_copy(&limits, string_bytes, plan).is_ok(),
            "making admission and starter profile prove Copy inputs"
        ),
        host::Plan::Manifest { .. }
        | host::Plan::Convert { .. }
        | host::Plan::Paste { .. }
        | host::Plan::Install { .. }
        | host::Plan::Accept { .. }
        | host::Plan::Reconcile { .. }
        | host::Plan::Check { .. }
        | host::Plan::TakeOver { .. }
        | host::Plan::Adopt { .. }
        | host::Plan::Reachable { .. }
        | host::Plan::WelcomeRepository { .. } => unreachable!("a making run starts Create or Copy"),
    }
}

/// The `Copying` mark of the run's row: set once the connector has kept it.
pub(super) fn read(engine: &crate::engine::Engine, token: Token) -> Option<Secret> {
    let key = engine.setup.core.making_key(token)?;
    if engine.domain.making(key)?.copying { Some(Secret::new(Box::from([1]))) } else { None }
}

/// The host sets the mark: the coordinator tells the root.
pub(super) fn copying(engine: &mut crate::engine::Engine, token: Token) {
    super::coordinator::step_without_facts(
        engine,
        temper_engine_domain_forge_setup::setup::Event::Copying { run: token },
    );
}

/// The connector kept the row's mark: the host's write is answered, whichever run the row belongs to.
pub(crate) fn copied(engine: &mut crate::engine::Engine, key: &domain::MakingKey) {
    if let Some(token) = engine.setup.core.making_run(key) {
        engine.setup.down(host::Request::Answer { run: token, answer: host::Answer::Written });
    }
}
