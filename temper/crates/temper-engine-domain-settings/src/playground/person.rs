//! The playground's standing-role settings (temper/docs/design/protocol/setup/playground-laying.md, 3.3).
use alloc::boxed::Box;
use temper_engine_domain_boundary::KindValue;
use temper_engine_domain_forge as forge;

pub const ROLE_TEMPLATE: u32 = 7;
pub const STANDING_CHARTER: u32 = 13;

pub(super) fn triager_setting(project: u32, task: u64) -> (KindValue, Box<[u8]>) {
    use forge::settings::{AreaOwner, Kind, ProjectTriager, SizedValue, Value};
    use temper_client_protocol_wire::v1 as w;
    use w::Record;

    let row = w::ProjectTriager { owner: w::AreaOwner::Task(w::AreaTask { number: task }) };
    let raw = row.encode(&w::CEILINGS).expect("a task reference fits the setting record");
    let size = u32::try_from(raw.len()).expect("setting size fits u32");
    let value = KindValue {
        kind: Kind::ProjectTriager.number(),
        scope: project,
        number: 1,
        value: SizedValue { size, value: Value::ProjectTriager(ProjectTriager { owner: AreaOwner::Task(task) }) },
    };
    (value, raw)
}
