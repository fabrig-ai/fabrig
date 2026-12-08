//! The Model step declares a program, then the person copies the box's login command.
use super::{Act, Call, ctl, here_key};

// Init's link signs in as "Owner"; the Model step's default is claude-owner.
const NAME: &str = "claude-owner";

fn program_account(call: &super::Ended) -> u64 {
    let accounts = ctl::json(call);
    let account = accounts["accounts"]["party"]
        .as_array()
        .expect("accounts")
        .iter()
        .find(|account| {
            account["sources"]
                .as_array()
                .expect("sources")
                .iter()
                .any(|source| source["name"] == NAME && source["kind"] == "program")
        })
        .expect("declared program account");
    assert_eq!(account["provider"], 2, "Claude subscription belongs to Anthropic");
    account["number"].as_u64().expect("account number")
}

pub(super) fn assert_program_usable(call: &super::Ended) {
    let accounts = ctl::json(call);
    let host = accounts["accounts"]["program_hosts"]
        .as_array()
        .expect("program hosts")
        .iter()
        .find(|host| host["name"] == "local")
        .expect("local program facts");
    assert_eq!(host["connected"], true);
    let program = host["programs"]
        .as_array()
        .expect("host programs")
        .iter()
        .find(|program| program["name"] == NAME)
        .expect("login checked on worker");
    assert_eq!(program["state"], "usable");
}

fn declare() -> Call {
    Call::new(&["account", "declare", "2", "claude_code", NAME, "--key", "walk-program"])
}

pub(super) fn steps() -> Vec<Act> {
    vec![
        Act::After(Box::new(|seen| {
            here_key::assert_adopted(seen.last().expect("setup adoption"));
            declare()
        })),
        Act::Now(Call::new(&["account", "list", "--json"])),
        Act::After(Box::new(|seen| {
            let [.., declared, accounts] = seen else { panic!("program declaration and account read") };
            assert!(
                String::from_utf8_lossy(&declared.stdout)
                    .contains("temper program-login --config CONFIG --data DATA --cache CACHE claude-owner")
            );
            program_account(accounts);
            assert_eq!(ctl::json(accounts)["accounts"]["usable"], false);
            // A read after these assertions lets the printed-command step follow the same act sequence.
            Call::new(&["forge", "list", "--json"])
        })),
        Act::ProgramLogin(NAME),
        Act::After(Box::new(|seen| {
            assert_eq!(seen.last().expect("separate program-login process").stdout, b"Signed in.\n");
            let [.., accounts, _forges, _login] = seen else { panic!("declared account before login") };
            let account = program_account(accounts).to_string();
            // client/ctl/areas.md: verify asks the host to check a newly completed terminal login.
            Call::new(&["account", "verify", &account, "--source", "program", "--json"])
        })),
        Act::Now(Call::new(&["account", "list", "--until", "usable", "--json"])),
        Act::After(Box::new(|seen| {
            assert_program_usable(seen.last().expect("usable wait completed"));
            Call::new(&["forge", "list", "--json"])
        })),
        Act::Now(Call::new(&["account", "list", "--json"])),
        Act::Mark("program ready"),
    ]
}

#[cfg(target_os = "linux")]
#[test]
fn a_fresh_box_answers_its_first_subscription_trial() {
    let walk = super::Walk::new("walk-first-subscription");
    // The NativeClient verifies the fake login and sees the newly usable source,
    // which starts the trial. No forge, repository, or other run precedes it.
    walk.run_checked(vec![Act::Now(declare()), Act::ProgramLogin(NAME)], super::sign_in::subscription_answered);
    walk.scratch.remove();
}
