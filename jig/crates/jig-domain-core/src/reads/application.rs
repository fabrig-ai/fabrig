//! In-process reads for the application (jig/docs/design/domain/engine/peers.md, 1).
use crate::{
    Core,
    engine::application::{AccountChoice, CharterBase, Facts, Read},
    settings::{Current, Setting},
};
use alloc::boxed::Box;
use jig_domain_accounts::Holder;
use jig_domain_people::DEPLOYMENT;
use jig_domain_tasks as tasks;
use skein_lib::{List, Set};

pub(crate) fn facts(core: &Core, tree_tasks: u32, read: Read) -> Facts {
    match read {
        Read::PersonAccount { party, account, charter } => Facts::PersonAccount(choice(core, party, account, charter)),
        Read::ProjectlessTasks { charter } => {
            let mut numbers = List::with_capacity(0);
            if core.start_opened() {
                let rows = core.tasks.view_tasks();
                numbers = List::with_capacity(u32::try_from(rows.len()).expect("bounded live tasks"));
                for row in rows {
                    if row.project == DEPLOYMENT
                        && row.requester == (tasks::Party::Deployment { project: DEPLOYMENT })
                        && let Some(task) = core.tasks.task(row.number)
                        && task.executor() == (tasks::Executor::Agent { charter })
                        && !is_ended(&task.phase)
                    {
                        numbers.push(row.number).expect("one number per live task");
                    }
                }
            }
            Facts::ProjectlessTasks(numbers)
        }
        Read::DeploymentAccount { provider } => {
            let mut held = None;
            for (number, account) in core.accounts.accounts_by_number() {
                if account.holder() == Holder::Deployment
                    && account.provider() == provider
                    && core.accounts.account_state(*number).is_some()
                {
                    held = Some(*number);
                    break;
                }
            }
            Facts::DeploymentAccount(held)
        }
        Read::CreatingAuthority { project, party } => {
            let mut authority = None;
            if let Some(role) = core.people.role(party, project)
                && core.authority.role(project, role.number()).is_some()
            {
                authority = Some(Box::new(core.creating_authority(project, party, role, tree_tasks)));
            }
            Facts::CreatingAuthority(authority)
        }
        Read::TaskContext { task } => {
            let context = if core.start_opened() { core.tasks.task_context(task) } else { None };
            Facts::TaskContext(context)
        }
        Read::DeploymentCharterBases { names } => {
            Facts::DeploymentCharterBases(charter_bases(core.settings.current(), &names))
        }
    }
}

fn charter_bases(current: &Current, names: &Set<Box<[u8]>>) -> Box<[CharterBase]> {
    let mut bases = List::uncapped();
    for number in current.offered_charters() {
        let setting = Setting::Charter(number);
        let value =
            if current.overlay(setting).is_some() { current.default_value(setting) } else { current.value(setting) };
        let Some(crate::settings::Value::Charter(charter)) = value else { continue };
        let Some(name) = &charter.name else { continue };
        if names.contains(name.as_ref()) {
            bases
                .push(CharterBase {
                    name: name.clone(),
                    instructions: charter.policy.instructions.clone(),
                    parts: charter.parts.clone(),
                })
                .expect("bounded deployment charters");
        }
    }
    bases.into_boxed()
}

pub(super) fn is_ended(phase: &tasks::Phase) -> bool {
    match phase {
        tasks::Phase::Ended(_) => true,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } | tasks::Phase::Closing(_) => false,
    }
}

fn choice(core: &Core, party: u64, account: u32, charter: u32) -> AccountChoice {
    if !super::known_party(core, party) || !held_by(core, account, Holder::Party(party)) {
        return AccountChoice::NotTheirs;
    }
    let ceiling = core.authority.rules().ceiling.models;
    let models = tasks::Models::from_parts(ceiling.bits(), ceiling.is_all());
    let payer = tasks::Payer::Party(party);
    for offered in &core.offer(payer, DEPLOYMENT, models) {
        for other in &offered.accounts {
            if *other != account {
                return match core.account_llm(charter, models, payer, DEPLOYMENT, account) {
                    Some(llm) => AccountChoice::Held(llm),
                    None => AccountChoice::Unserved,
                };
            }
        }
    }
    AccountChoice::Default
}

pub(super) fn held_by(core: &Core, account: u32, holder: Holder) -> bool {
    let Some(account) = core.accounts.account(account) else { return false };
    account.holder() == holder
}
