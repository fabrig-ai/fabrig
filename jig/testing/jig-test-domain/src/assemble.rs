//! Assemble claimed assignments before the journal holds their starts
//! (jig/docs/design/domain/root.md, 7).

use crate::Domain;
use alloc::boxed::Box;
use jig_domain_brief::{GatherMissing, GatherPlaced};
use jig_domain_contract::parts::PartRef;
use jig_domain_core::engine::host::{Assembled, Job};
use jig_domain_core::{Claimed, ClaimedRun};
use skein_lib::Writer;

pub(crate) fn assemble(domain: &mut Domain, claimed: Claimed) -> Assembled {
    let Claimed { task, attempt, workspace, run, .. } = claimed;
    let items = take_workspace(domain, task, &workspace);
    match run {
        ClaimedRun::Agent { mut assignment, kinds, version, .. } => {
            assert!(items.is_none(), "the test agent host takes no workspace bytes");
            for section in &mut assignment.brief {
                if let GatherPlaced::Connector { connector, kind, .. } = *section {
                    // The test connector can fail a gather but retains no section bodies.
                    *section = GatherPlaced::Missing { connector, kind, why: GatherMissing::Failed };
                }
            }
            Assembled::Run { assignment, kinds, version, workstream: task }
        }
        ClaimedRun::Job { kind, spec, deadline, result, grants } => Assembled::Job(Box::new(Job {
            task,
            attempt,
            workstream: task,
            kind,
            spec,
            deadline,
            result,
            grants,
            workspace: items,
        })),
    }
}

fn take_workspace(domain: &mut Domain, task: u64, workspace: &[PartRef]) -> Option<Box<[u8]>> {
    let mut size = 0_usize;
    for part in workspace {
        size =
            size.checked_add(usize::try_from(part.size).expect("workspace size fits usize")).expect("workspace bound");
    }
    let mut items = Writer::new(size);
    for &part in workspace {
        items.put(&crate::numbered(domain, part.connector).take_workspace(task, part)).expect("counted workspace");
    }
    if size == 0 { None } else { Some(items.finish()) }
}
