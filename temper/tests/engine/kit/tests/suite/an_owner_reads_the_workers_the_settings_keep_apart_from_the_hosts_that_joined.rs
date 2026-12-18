//! The deployment's document lists the configured workers and the hosts apart (temper/docs/design/client/pages/workers.md, 2).
use temper_engine_kit::deploy;

#[test]
fn an_owner_reads_the_workers_the_settings_keep_apart_from_the_hosts_that_joined() {
    let mut d = deploy();
    let (workers, hosts) = d.deployment_workers();
    let [worker] = workers.as_slice() else { panic!("one configured worker: {workers:?}") };
    assert_eq!(worker.name, "worker");
    assert!(worker.linked, "the joined host is that worker");
    let [host] = hosts.as_slice() else { panic!("one joined host: {hosts:?}") };
    assert_eq!((host.channel, host.name.as_deref(), host.connected), (7, Some("worker"), true));
    d.close();
}
