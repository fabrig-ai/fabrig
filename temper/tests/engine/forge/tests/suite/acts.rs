//! The train's party draw is independent of its workload.
use skein_world::streams::Streams;
use temper_workload::{
    draw::{Change, Goal, Party, Workload},
    parties::{self, Act, Action},
};

pub(super) fn draw(streams: Streams, count: u64) -> Vec<Action> {
    let workload = Workload {
        goals: vec![Goal {
            name: "train".into(),
            party: Party::First,
            after: None,
            train: true,
            changes: (0..count)
                .map(|index| Change {
                    name: format!("m{index}"),
                    after: vec![],
                    files: vec![],
                    asks: false,
                    red_once: false,
                })
                .collect(),
        }],
        tier: false,
    };
    parties::draw(&streams, &workload, &[Act::CancelLanding, Act::HoldMember, Act::ReleaseMember, Act::CancelChange])
}
