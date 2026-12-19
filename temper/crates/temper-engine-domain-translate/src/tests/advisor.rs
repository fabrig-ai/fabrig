use crate::advisor_authority;
use jig_domain_core::authority::Tools;
use jig_domain_core_vocabulary::tasks;

const FORGE: u16 = 1;
const READ: u16 = 1;
const WRITE: u16 = 2;

fn grant(connector: u16, kind: u16, name: &[u8]) -> tasks::Grant {
    let pattern = tasks::Pattern { segments: Box::new([name.into()]), last: tasks::Last::Open(Box::default()) };
    tasks::Grant { connector, kind, pattern }
}

#[test]
fn an_advisor_keeps_the_forge_reads_of_its_requester_and_cannot_delegate_write_or_note() {
    let context = tasks::DelegationContext {
        project: 5,
        requester: tasks::Party::Person(1),
        deciding: false,
        authority: tasks::Authority {
            tools: tasks::Tools(0b1111),
            models: tasks::Models::NONE,
            grants: Box::new([grant(FORGE, READ, b"read"), grant(FORGE, WRITE, b"write"), grant(7, READ, b"other")]),
            delegation: tasks::Delegation {
                kinds: Box::new([tasks::AuthorityExecutor::Charter(5)]),
                tasks: 3,
                depth: 2,
            },
            budget: tasks::Budget { spend: 500, deadline: None },
            notes: tasks::Scopes(3),
            note_resources: Box::new([]),
        },
        numbers: tasks::Numbers { budget: 500, spent: 0, spent_below: 0, reserved: 0 },
        tasks_left: 4,
    };
    let advisor = advisor_authority(FORGE, &context, Tools(0b0101), 40);
    assert_eq!(advisor.grants.as_ref(), [grant(FORGE, READ, b"read")], "the forge's reads alone, none of its writes");
    assert_eq!(advisor.tools, tasks::Tools(0b0101), "the read tools it is given, no more than its requester has");
    assert_eq!(
        (advisor.delegation.kinds.len(), advisor.delegation.tasks, advisor.delegation.depth),
        (0, 0, 0),
        "an advisor is a leaf"
    );
    assert_eq!((advisor.notes, advisor.note_resources.len()), (tasks::Scopes(0), 0), "it writes no notes");
    assert_eq!(advisor.budget.spend, 40, "it spends what the tool gave it");
    let narrow = advisor_authority(FORGE, &context, Tools(0b1000), 40);
    assert_eq!(narrow.tools, tasks::Tools(0b1000), "only the tools both name");
}
