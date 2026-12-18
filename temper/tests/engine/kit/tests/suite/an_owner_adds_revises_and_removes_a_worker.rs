//! A worker's settings are the owner's to add, revise and remove, by number (temper/docs/design/client/pages/workers.md, 2).
use temper_engine_kit::{WorkerLine, deploy_with};

const DIGEST: [u8; 32] = [0xab; 32];

fn w2(places: u32, withdrawn: bool) -> WorkerLine {
    WorkerLine { number: 2, name: "w2".into(), places, digest: Some(DIGEST), withdrawn, linked: false }
}

#[test]
fn an_owner_adds_revises_and_removes_a_worker() {
    let mut d = deploy_with(|limits| limits.workers = Some(2));
    let (first, _) = d.deployment_workers();
    let [only] = first.as_slice() else { panic!("one configured worker") };
    let only = only.clone();

    d.set_worker(2, "w2", 1, DIGEST).expect("an owner adds a worker");
    assert_eq!(d.deployment_workers().0, [only.clone(), w2(1, false)]);

    d.set_worker(2, "w2", 2, DIGEST).expect("an owner revises its places");
    assert_eq!(d.deployment_workers().0, [only.clone(), w2(2, false)]);

    d.remove_worker(2).expect("an owner removes it");
    assert_eq!(d.deployment_workers().0, [only, w2(2, true)], "it stays listed, withdrawn");

    d.set_worker(3, "", 1, DIGEST).expect_err("a worker has a name");
    d.close();
}
