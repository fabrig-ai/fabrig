//! The declared and whole form of `start` (domain/agent/tools-start.md, 2 and 6).
use crate::calls::{Offer, Spec, WorkTools};
use alloc::boxed::Box;
use skein_lib::bytes;
use smith_domain_run::HostEffect;

pub(crate) const START: Spec = Spec {
    name: b"start",
    description: b"Start a granted way or delegated recipe. Set wake to hear its result regardless of policy.",
    schema: br#"{"type":"object","additionalProperties":false,"properties":{"words":{"type":"string","description":"Complete brief."},"batch":{"type":"array","description":"Each start; see host-tools.","items":{"type":"object"}},"repository":{"type":"string","description":"owner/name."},"wake":{"type":"boolean"},"way":{"type":"string","description":"Way in your grant."},"into":{"type":"integer"},"ci":{"type":"boolean"},"up_to_date":{"type":"boolean"},"approvals":{"type":"array"},"priority":{"type":"integer"},"deadline":{"type":"integer"},"recipe":{"type":"string"},"advisor":{"type":"boolean","description":"Read-only leaf."},"agree":{"type":"boolean","description":"Ask first."},"name":{"type":"string","description":"Batch name."},"after":{"type":"array"},"merge":{"type":"string"},"repairs":{"type":"string"},"producer":{"type":"integer"},"llm":{"type":"object"},"questions":{"type":"string"}}}"#,
    effect: HostEffect::Write,
    whole: Some(br#"{"type":"object","additionalProperties":false,"properties":{"words":{"type":"string","description":"Complete brief. First line: a title for a person."},"batch":{"type":"array","description":"All or none, in order. Use either words or batch.","items":{"type":"object","additionalProperties":false,"properties":{"words":{"type":"string","description":"Complete brief. First line: a title for a person."},"repository":{"type":"string","description":"owner/name."},"wake":{"type":"boolean","description":"Mark to wake you; default false."},"way":{"type":"string","minLength":1,"maxLength":32,"pattern":"^[a-z][a-z0-9-]*$","description":"Way in your grant; omit for default."},"into":{"type":"integer","description":"Person only; use temper ctl work start --into.","minimum":1},"ci":{"type":"boolean","description":"Require CI for base landings."},"up_to_date":{"type":"boolean","description":"Require up-to-date base landings."},"approvals":{"type":"array","maxItems":4,"description":"Base approvals.","items":{"type":"object","additionalProperties":false,"properties":{"role":{"oneOf":[{"const":"owner"},{"type":"integer","minimum":0,"maximum":4294967295}]},"people":{"type":"integer","minimum":1,"maximum":16}},"required":["role","people"]}},"priority":{"type":"integer","description":"Lower first.","minimum":0},"deadline":{"type":"integer","description":"Seconds from this call, within your grant.","minimum":1},"recipe":{"type":"string","minLength":1,"maxLength":32,"pattern":"^[a-z][a-z0-9-]*$","description":"Delegated recipe; omit if only one."},"advisor":{"type":"boolean","description":"True: a reads-only advisor, without a recipe."},"agree":{"type":"boolean","description":"Ask your requester to agree the plan first."},"name":{"type":"string","description":"Batch name."},"after":{"type":"array","description":"IDs or names.","items":{"oneOf":[{"type":"integer","minimum":1},{"type":"string"}]}},"merge":{"type":"string","description":"Commit."},"repairs":{"type":"string","description":"Commit.","pattern":"^([0-9a-f]{40}|[0-9a-f]{64})$"},"producer":{"type":"integer","minimum":1,"description":"Charter."},"llm":{"type":"object","description":"Model choices."},"questions":{"type":"string","enum":["none","up"],"description":"none or up."}},"required":["words"]},"minItems":1},"repository":{"type":"string","description":"owner/name."},"wake":{"type":"boolean","description":"Mark to wake you; default false."},"way":{"type":"string","minLength":1,"maxLength":32,"pattern":"^[a-z][a-z0-9-]*$","description":"Way in your grant; omit for default."},"into":{"type":"integer","description":"Person only; use temper ctl work start --into.","minimum":1},"ci":{"type":"boolean","description":"Require CI for base landings."},"up_to_date":{"type":"boolean","description":"Require up-to-date base landings."},"approvals":{"type":"array","maxItems":4,"description":"Base approvals.","items":{"type":"object","additionalProperties":false,"properties":{"role":{"oneOf":[{"const":"owner"},{"type":"integer","minimum":0,"maximum":4294967295}]},"people":{"type":"integer","minimum":1,"maximum":16}},"required":["role","people"]}},"priority":{"type":"integer","description":"Lower first.","minimum":0},"deadline":{"type":"integer","description":"Seconds from this call, within your grant.","minimum":1},"recipe":{"type":"string","minLength":1,"maxLength":32,"pattern":"^[a-z][a-z0-9-]*$","description":"Delegated recipe; omit if only one."},"advisor":{"type":"boolean","description":"True: a reads-only advisor, without a recipe."},"agree":{"type":"boolean","description":"Ask your requester to agree the plan first."},"name":{"type":"string","description":"Batch name."},"after":{"type":"array","description":"IDs or names.","items":{"oneOf":[{"type":"integer","minimum":1},{"type":"string"}]}},"merge":{"type":"string","description":"Commit."},"repairs":{"type":"string","description":"Commit.","pattern":"^([0-9a-f]{40}|[0-9a-f]{64})$"},"producer":{"type":"integer","minimum":1,"description":"Charter."},"llm":{"type":"object","description":"Model choices."},"questions":{"type":"string","enum":["none","up"],"description":"none or up."}}}"#),
    offer: Offer::Work,
};

pub(crate) fn declared(work: WorkTools, plan: bool) -> Box<[u8]> {
    let schema = START.schema;
    let way = member(schema, b"\"way\":");
    let recipe = member(schema, b"\"recipe\":");
    let plan_start = member(schema, b"\"name\":");
    let (first, last) = match work {
        WorkTools::Standing => (way, recipe),
        WorkTools::Recipe => (recipe, plan_start),
        WorkTools::None => unreachable!("runs without work tools do not see start"),
    };
    let prefix = schema.get(..way).expect("start's common members");
    let caller = schema.get(first..last).expect("start's caller members");
    if plan {
        return bytes::concat(&[prefix, caller, schema.get(plan_start..).expect("start's plan members")]);
    }
    let caller = caller.strip_suffix(b",").expect("start's last caller member has a comma");
    bytes::concat(&[prefix, caller, b"}}"])
}

fn member(schema: &[u8], name: &[u8]) -> usize {
    bytes::find(schema, name).expect("start's schema groups have all of their members")
}
