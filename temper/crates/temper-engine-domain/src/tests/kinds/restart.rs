//! What waits for the next start (temper/docs/design/domain/landing-settings.md, 1.4).

use super::*;
use crate::{ForgeRead, ForgeReadAnswer, RestartAnswer};
use jig_domain_core::reads::{Answer, Why};
use jig_domain_people::{ApplicationScope, DEPLOYMENT, Role};

fn read_restart(domain: &mut Domain, env: &Env<RootLimits>) -> RestartAnswer {
    let reply = read_forge(domain, env, READ_SIGN_IN, ApplicationScope::Deployment, ForgeRead::Restart);
    let Delivery::ForgeRead { reply: READ_REPLY, answer: ForgeReadAnswer::Restart(answer) } = reply else {
        panic!("the deployment owner's restart read: {reply:?}");
    };
    answer
}

#[test]
fn only_the_deployment_owner_reads_restart() {
    let (mut domain, env) = reader(Some(Role::Owner));
    assert_eq!(read_restart(&mut domain, &env), RestartAnswer { rows: Box::new([]), more: 0 });
    for (role, held, sign_in, scope, why) in [
        (Role::Observer, DEPLOYMENT, READ_SIGN_IN, ApplicationScope::Deployment, Why::Unknown),
        (Role::Owner, DEPLOYMENT, READ_SIGN_IN, ApplicationScope::Project(PROJECT), Why::Unknown),
        (Role::Owner, PROJECT, READ_SIGN_IN, ApplicationScope::Project(PROJECT), Why::Unknown),
        (Role::Owner, PROJECT, READ_SIGN_IN, ApplicationScope::Deployment, Why::Unknown),
        (Role::Owner, DEPLOYMENT, READ_SIGN_IN + 1, ApplicationScope::Deployment, Why::SignedOut),
    ] {
        let (mut domain, env) = reader_in(Some(role), held);
        assert_eq!(
            read_forge(&mut domain, &env, sign_in, scope, ForgeRead::Restart),
            Delivery::Read { reply: READ_REPLY, answer: Answer::None(why) },
            "{role:?} of {held}, reading {scope:?}",
        );
    }
}
