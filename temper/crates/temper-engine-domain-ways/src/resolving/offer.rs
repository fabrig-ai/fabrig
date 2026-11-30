//! Capture a landing exit and its prompt (temper/docs/design/domain/copies/offers.md, 2).
use super::{ChangeResolving, Unresolved, landing};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::spend::SpendAmount;
use skein_lib::{Decimal, Writer, usize_of};
use temper_engine_domain_forge_vocabulary::OfferExit;
use temper_protocol_temper_dir::{Way, WayChange, stock_defaults, write_change};

/// Resolve only the exit's starting change, without the chat's start overrides.
///
/// # Errors
/// The change's charter cannot be resolved or its text does not fit the record.
pub fn capture_landing_exit(
    input: &ChangeResolving<'_>,
    way: &Way,
    revision: u64,
    text_bytes: u32,
) -> Result<OfferExit, Unresolved> {
    let start = temper_protocol_ways::judgement::find(&way.tasks, &way.start)
        .expect("the judged landing exit has its start recipe");
    let (stock, stock_tasks) = stock_defaults();
    let change = landing::resolve(input, way, start, &stock, &stock_tasks)?;
    let recipe = write_change(&change);
    if recipe.len() > usize_of(text_bytes) {
        return Err(Unresolved::TooLarge);
    }
    let spend = start.budget;
    Ok(OfferExit { way: way.name.clone(), revision, recipe, spend, prompt: landing_offer_prompt(&change, spend) })
}

#[must_use]
pub fn landing_offer_prompt(change: &WayChange, spend: Option<u64>) -> Box<[u8]> {
    let mut measure = Writer::measure(usize::MAX);
    write_prompt(change, spend, &mut measure);
    let mut out = Writer::new(measure.written());
    write_prompt(change, spend, &mut out);
    out.finish()
}

fn write_prompt(change: &WayChange, spend: Option<u64>, out: &mut Writer) {
    put(out, b"Land this? It lands ");
    let mut separator = b"".as_slice();
    for (required, words) in
        [(change.landing.ci, b"after CI".as_slice()), (change.landing.up_to_date, b"once up to date".as_slice())]
    {
        if required {
            put(out, separator);
            put(out, words);
            separator = b", ";
        }
    }
    let mut reviews = 0_u64;
    for gate in &change.gates {
        if !gate.path_only && !gate.advisory {
            reviews = reviews.checked_add(1).expect("bounded gates");
        }
    }
    if reviews != 0 {
        put(out, separator);
        if reviews == 1 {
            put(out, b"after its review");
        } else {
            put(out, b"after its ");
            put(out, Decimal::of(reviews).as_bytes());
            put(out, b" reviews");
        }
        separator = b", ";
    }
    for approval in &change.landing.approvals {
        put(out, separator);
        put(out, b"after ");
        put(out, Decimal::of(u64::from(approval.people)).as_bytes());
        put(out, if approval.people == 1 { b" approval" } else { b" approvals" });
        separator = b", ";
    }
    if separator.is_empty() {
        put(out, b"at once");
    }
    put(out, b".");
    if let Some(spend) = spend {
        put(out, b" It may spend up to ");
        for part in SpendAmount::of(spend).parts() {
            put(out, part);
        }
        put(out, b".");
    }
}

fn put(out: &mut Writer, text: &[u8]) {
    out.put(text).expect("measured offer prompt");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::offers::{Catalog, select_exit};
    use crate::{CharterNames, WorkValues};
    use temper_protocol_temper_dir::{
        Approval, CharterScope, Freshness, GateCharter, GateFrom, Into, Questions, ResolvedLanding, WayGate,
    };

    #[test]
    fn stock_land_prompts_for_ci_and_an_up_to_date_head() {
        let way = select_exit(&Catalog::Stock, None).expect("stock land");
        let exit = capture_landing_exit(
            &ChangeResolving {
                ways: None,
                stock: true,
                questions: Questions::None,
                values: &WorkValues::EMPTY,
                charters: CharterNames { project: &[], composed: &[], deployment: &[] },
            },
            &way,
            0,
            16_384,
        )
        .unwrap();
        assert_eq!(exit.prompt.as_ref(), b"Land this? It lands after CI, once up to date.");
    }

    fn gate(name: &[u8], path_only: bool, advisory: bool) -> WayGate {
        WayGate {
            from: GateFrom::Defaults,
            name: name.into(),
            charter: GateCharter { name: b"review".as_slice().into(), scope: CharterScope::Deployment },
            path_only,
            advisory,
            freshness: Freshness::Exact,
            lens: None,
            llm: None,
        }
    }

    #[test]
    fn landing_prompts_count_only_the_resolved_blocking_waits_and_print_the_recipe_budget() {
        type Case<'a> = (bool, bool, &'a [WayGate], &'a [Approval], Option<u64>, &'a [u8]);
        let review = gate(b"review", false, false);
        let second = gate(b"second", false, false);
        let path = gate(b"on-path", true, false);
        let advisory = gate(b"advice", false, true);
        let one = Approval { role: 2, people: 1, freshness: Freshness::Exact };
        let two = Approval { role: 3, people: 2, freshness: Freshness::Clean };
        let cases: &[Case<'_>] = &[
            (false, false, &[], &[], None, b"Land this? It lands at once."),
            (false, true, &[], &[], None, b"Land this? It lands once up to date."),
            (false, false, core::slice::from_ref(&review), &[], None, b"Land this? It lands after its review."),
            (false, false, &[review.clone(), second], &[], None, b"Land this? It lands after its 2 reviews."),
            (false, false, &[path, advisory], &[], None, b"Land this? It lands at once."),
            (false, false, &[], &[one], None, b"Land this? It lands after 1 approval."),
            (false, false, &[], &[two], None, b"Land this? It lands after 2 approvals."),
            (
                true, true, core::slice::from_ref(&review), &[one, two], Some(10_005),
                b"Land this? It lands after CI, once up to date, after its review, after 1 approval, after 2 approvals. It may spend up to 100.05.",
            ),
        ];
        for &(ci, up_to_date, gates, approvals, spend, expected) in cases {
            let change = WayChange {
                into: Into::Base,
                producer: None,
                producer_llm: None,
                handed: true,
                questions: Questions::None,
                landing: ResolvedLanding { ci, up_to_date, approvals: approvals.into() },
                gates: gates.into(),
                rules: Box::new([]),
                priority: None,
                share: None,
                catch_up: temper_protocol_temper_dir::CatchUp::WhenNeeded,
            };
            assert_eq!(landing_offer_prompt(&change, spend).as_ref(), expected);
        }
    }
}
