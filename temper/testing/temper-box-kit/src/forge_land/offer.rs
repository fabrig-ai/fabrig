//! The person's acceptance of a copy chat's stock change exit (temper/docs/design/domain/copies/offers.md, 3.2).
use serde_json::Value;

pub(crate) const REQUEST: &str = "Offer this work for the `change` way so I can accept it. \
    Put the implementation request in the offer, and leave the repository unchanged in this chat.";

/// The wait can be met by any standing offer. Select the numbered change offer, not the first offer.
pub fn change_offer(wait: &Value) -> Result<u64, String> {
    if wait["met"] != true {
        return Err("the chat did not offer the change way".into());
    }
    wait["task"]["copy"]["offers"]
        .as_array()
        .and_then(|offers| offers.iter().find(|offer| offer["way"] == "change"))
        .and_then(|offer| offer["number"].as_u64())
        .filter(|number| *number > 0)
        .ok_or_else(|| "the chat did not offer the change way".into())
}

pub(crate) fn wait(chat: &str, timeout: &str) -> Vec<String> {
    ["task", "show", chat, "--until", "offered", "--timeout", timeout, "--json"].map(str::to_owned).to_vec()
}

pub(crate) fn accept(chat: &str, offer: u64) -> Vec<String> {
    let number = offer.to_string();
    let key = format!("accept-change-{chat}-{number}");
    ["task", "accept", chat, &number, "--as-allowed", "--key", &key, "--json"].map(str::to_owned).to_vec()
}

pub(crate) fn accepted_task(answer: &Value) -> Result<u64, String> {
    answer["task"].as_u64().filter(|task| *task > 0).ok_or_else(|| "accepted change task missing".into())
}

/// Read the task's executor, not the title or the chat's response to acceptance.
pub fn change_task(row: &Value) -> Result<u64, String> {
    let task = row["chip"]["task"].as_u64().ok_or("work task missing (chip.task)")?;
    let executor = &row["chip"]["executor"];
    if executor["procedure"]["connector"] == 1 && executor["procedure"]["kind"] == 2 {
        return Ok(task);
    }
    if let Some(charter) = executor["agent"]["charter"].as_u64() {
        return Err(format!("work under the chat, task {task}, is an agent on charter {charter}, not a change"));
    }
    Err(format!("work under the chat, task {task}, is not a change (executor {executor})"))
}

#[must_use]
pub fn no_offer(reason: &str, activity: &Value) -> String {
    let names = |tools: std::collections::BTreeSet<String>| tools.into_iter().collect::<Vec<_>>().join(", ");
    let succeeded = names(super::successful_tools(activity));
    let failed = names(super::failed_tools(activity));
    format!("{reason}: its committed calls succeeded [{succeeded}] and failed [{failed}]")
}
