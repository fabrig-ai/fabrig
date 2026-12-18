//! A worker's notice that a run reached its account's limit changes the account's document: the account waits
//! for its reset. A port of the client world's `a_changing_accounts_watch_completes_the_agents_wait`; the wait
//! that completes on that change is `temper-client-tools`' `account_waits_recompute_the_same_projection_as_
//! account_reads`.
use temper_engine_kit::{Act, Ask, CHAT, Duration, Who, deploy};

#[test]
fn a_workers_limit_notice_shows_on_the_deployments_account() {
    let mut d = deploy();
    d.next(Who::Task(1), Act::Wait);
    let chat = d.work(&CHAT, Ask::words("Hello"));
    assert_eq!(chat, 1);
    d.run_until("the chat's run is out", |d| d.world().assigned.iter().any(|run| run.task == chat));
    let before = d.deployment_accounts();
    let account = before.iter().find(|account| account.deployment).expect("the deployment's account");
    assert!(!account.limited, "{before:?}");

    d.worker_limited(chat, account.sources[0].number, Some(Duration::from_secs(10)));
    let after = d.deployment_accounts();
    let limited: Vec<u32> = after.iter().filter(|account| account.limited).map(|account| account.number).collect();
    assert_eq!(limited, [account.number], "{after:?}");
}
