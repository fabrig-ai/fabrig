//! Named limits as checked-in reference pages (temper/docs/design/protocol/documentation.md, 8).
use super::{Applies, NAMES, Unit, stock};
use skein_lib::{Decimal, Overflow, Writer};
use temper_forge_setup::limits as setup;

/// Temper's, the setup's and the box's override names at the stock's values.
pub fn reference(out: &mut Writer) -> Result<(), Overflow> {
    out.put(b"# Limits\n\nKind: reference\n\nEvery row belongs to the temper-limits setting: its name, unit, stock value, when a change applies and what it bounds.\n")?;
    let mut limits = stock();
    super::derive(&mut limits, temper_service_core::derived::STOCK).expect("stock carriers fit");
    let mut owner = "";
    for name in &NAMES {
        if name.name.starts_with("setup.") {
            continue;
        }
        row(name.name, unit(name.unit), (name.value)(&limits), name.line, name.applies, &mut owner, out)?;
    }
    let limits = setup::stock();
    for name in &setup::NAMES {
        // The shared forge client name is already rendered from the service's stock.
        if name.name.starts_with("setup.") {
            row(
                name.name,
                setup_unit(name.unit),
                (name.value)(&limits),
                name.line,
                Applies::NextStart,
                &mut owner,
                out,
            )?;
        }
    }
    let limits = setup::host();
    for name in &setup::HOST_NAMES {
        let mut shared = false;
        for plan in &setup::NAMES {
            shared |= plan.name == name.name;
        }
        if !shared {
            row(
                name.name,
                setup_unit(name.unit),
                (name.value)(&limits),
                name.line,
                Applies::NextStart,
                &mut owner,
                out,
            )?;
        }
    }
    for name in &setup::FETCH_NAMES {
        row(
            name.name,
            setup_unit(name.unit),
            (name.value)(&setup::FETCH_BYTES),
            name.line,
            Applies::NextStart,
            &mut owner,
            out,
        )?;
    }
    let limits = temper_box_machine::limits::stock();
    for name in &temper_box_machine::limits::NAMES {
        let unit = match name.unit {
            temper_box_machine::limits::Unit::Count => "count",
            temper_box_machine::limits::Unit::Bytes => "bytes",
            temper_box_machine::limits::Unit::Milliseconds => "milliseconds",
        };
        row(name.name, unit, (name.value)(&limits), name.line, Applies::NextStart, &mut owner, out)?;
    }
    Ok(())
}

/// Jig's engine and worker override names at temper's stock, including the stock-agent carriers.
pub fn engine_reference(out: &mut Writer) -> Result<(), Overflow> {
    engine_reference_with(out, b"# Engine limits\n\nKind: reference\n\nEvery limit in the limits setting: its unit, stock value and what it bounds.\n")
}
pub fn engine_reference_with(out: &mut Writer, introduction: &[u8]) -> Result<(), Overflow> {
    out.put(introduction)?;
    out.put(b"\nEvery row belongs to the limits setting. The table uses the stock, including temper's stock-agent carriers; overrides replace named values. The deployment's Limits page shows effective values.\n\nThe tree limit counts all tasks made over the requester's tree's life, including its root and ended tasks. Ending a task frees live slots, not lifetime capacity; a restart does not reset the count. A task's delegated authority may leave less room than this deployment limit.\n\nA change batch reserves one task per member and shares the descendant allowance across members within each change policy's cap. These are prospective allowances for that call, not retained reservations across calls. A task-tree refusal names available and minimum required capacity and says whether fewer changes per call can fit (temper help change).\n")?;
    out.put(b"\ntemper sizes the engine's watch rooms itself: a stream holds ")?;
    out.put(Decimal::of(u64::from(temper_engine_domain::WATCHES_PER_STREAM)).as_bytes())?;
    out.put(b" watches, and the engine holds clients.streams times that, in all and for one party. Raise clients.streams for more.\n")?;
    let mut limits = temper_service_core::derived::stock();
    temper_service_core::derived::engine(&mut limits, temper_service_core::derived::STOCK).expect("stock carriers fit");
    let mut owner = "store";
    section(owner, out)?;
    store_note(out)?;
    table(out)?;
    for name in &jig_protocol_config::names::NAMES {
        if name.name == "views.watchers" || name.name == "views.watchers_per_party" {
            continue;
        }
        let unit = match name.unit {
            jig_protocol_config::names::Unit::Count => "count",
            jig_protocol_config::names::Unit::Bytes => "bytes",
            jig_protocol_config::names::Unit::Milliseconds => "milliseconds",
        };
        row(name.name, unit, (name.value)(&limits), name.line, name.applies, &mut owner, out)?;
    }
    Ok(())
}

// The deployment store is laid out from its own base, not the runtime table's limits.
fn store_note(out: &mut Writer) -> Result<(), Overflow> {
    let (jig, own) = super::store_base(None, temper_service_core::derived::STOCK).expect("stock store base fits");
    let root = super::engine_candidate(&jig, &own);
    let limits = crate::store::layout(&root, &root.forge, &jig.store).expect("stock store layout fits");
    out.put(b"\nThe store starts a snapshot for each map when the log since its last snapshot started reaches twice the map's encoded size, with a 64 KiB minimum and a ceiling of ")?;
    figure(limits.store.snapshot_after, out)?;
    out.put(b" bytes. After a crash, replay can exceed that threshold by the triggering commit and any commits made while the snapshot was in progress. After a settled stop, there is no log to replay.\n")
}

fn unit(unit: Unit) -> &'static str {
    match unit {
        Unit::Count => "count",
        Unit::Bytes => "bytes",
        Unit::Milliseconds => "milliseconds",
        Unit::SpendUnits => "spend units",
    }
}

fn setup_unit(unit: setup::Unit) -> &'static str {
    match unit {
        setup::Unit::Count => "count",
        setup::Unit::Bytes => "bytes",
        setup::Unit::Milliseconds => "milliseconds",
    }
}

fn row(
    name: &'static str,
    unit: &str,
    value: u64,
    line: &str,
    applies: Applies,
    owner: &mut &'static str,
    out: &mut Writer,
) -> Result<(), Overflow> {
    let prefix = name.split('.').next().expect("a dotted limit has an owner");
    if prefix != *owner {
        section(prefix, out)?;
        table(out)?;
        *owner = prefix;
    }
    out.put(b"| `")?;
    out.put(name.as_bytes())?;
    out.put(b"` | ")?;
    out.put(unit.as_bytes())?;
    out.put(b" | ")?;
    figure(value, out)?;
    out.put(b" | ")?;
    out.put(match applies {
        Applies::AtOnce => b"at once",
        Applies::Live => b"live",
        Applies::NextStart => b"next start",
    })?;
    out.put(b" | ")?;
    out.put(line.as_bytes())?;
    out.put(b" |\n")
}

fn section(owner: &str, out: &mut Writer) -> Result<(), Overflow> {
    out.put(b"\n## ")?;
    out.put(owner.as_bytes())?;
    out.put(b"\n")
}

fn table(out: &mut Writer) -> Result<(), Overflow> {
    out.put(b"\n| Name | Unit | Stock | Applies | Bounds |\n|---|---|---|---|---|\n")
}

fn figure(value: u64, out: &mut Writer) -> Result<(), Overflow> {
    let digits = Decimal::of(value);
    let digits = digits.as_bytes();
    for (index, digit) in digits.iter().enumerate() {
        if index != 0 && digits.len().saturating_sub(index).is_multiple_of(3) {
            out.put(b",")?;
        }
        out.put(core::slice::from_ref(digit))?;
    }
    Ok(())
}
