//! Capture a chat exit and its prompt.
use super::{ChangeResolving, RECIPE_CHANGE, Resolved, Unresolved, landing};
use alloc::boxed::Box;
use jig_domain_contract::settings::Budgets;
use jig_domain_core_vocabulary::spend::SpendAmount;
use skein_lib::{Decimal, Writer, bytes, usize_of};
use temper_engine_domain_forge_vocabulary::{OfferExit, OfferGoal, OfferLanding};
use temper_protocol_temper_dir::{Executor, Into, Recipe, Way, WayChange, read_change, stock_defaults, write_change};
use temper_protocol_ways::judgement::find;

/// Resolve only the exit's starting change, without the chat's start overrides.
///
/// # Errors
/// The change's charter cannot be resolved or its text does not fit the record.
pub fn capture_landing_exit(
    input: &ChangeResolving<'_>,
    way: &Way,
    revision: u64,
    text_bytes: u32,
    budgets: Budgets,
    wake: bool,
) -> Result<OfferExit, Unresolved> {
    let start = find(&way.tasks, &way.start).expect("the judged landing exit has its start recipe");
    let (stock, stock_tasks) = stock_defaults();
    let change = landing::resolve(input, way, start, &stock, &stock_tasks)?;
    let recipe = write_change(&change);
    if recipe.len() > usize_of(text_bytes) {
        return Err(Unresolved::TooLarge);
    }
    let spend = start.budget;
    let mut prompt = landing_offer_prompt(&change, spend, budgets);
    if wake {
        prompt = bytes::concat(&[&prompt, b" The chat wakes when it lands, or when it won't."]);
    }
    Ok(OfferExit {
        landing: None,
        goals: Box::default(),
        way: way.name.clone(),
        revision,
        recipe,
        recipe_digest: None,
        spend,
        prompt,
        offered_ways: Box::default(),
    })
}

/// Pin the resolved recipe graph, not the repository revision that located it.
///
/// # Errors
/// The resolved prompt is too large to keep.
///
/// # Panics
/// `way` and `work` must describe the same judged, resolved work. A preliminary
/// landing must carry the resolved change text written by `capture_landing_exit`.
#[expect(clippy::manual_map, reason = "step code matches the optional budget without a callback")]
pub fn capture_delegate_exit(
    way: &Way,
    work: &Resolved,
    goals: Box<[OfferGoal]>,
    landing: Option<OfferLanding>,
    budgets: Budgets,
    wake: bool,
) -> Result<OfferExit, Unresolved> {
    let start = find(&way.tasks, &way.start).expect("a judged way names a start");
    let spend = if !goals.is_empty() {
        Some(goal_spend(&goals))
    } else if let Some(budget) = start.budget {
        Some(u128::from(budget))
    } else {
        None
    };
    let first = if let Some(landing) = &landing {
        Some(read_change(&landing.recipe).expect("landing capture writes the change text"))
    } else {
        None
    };
    let mut prompt = delegate_offer_prompt(way, start, work, &goals, spend, first.as_ref(), budgets);
    if wake && first.is_some() {
        prompt = bytes::concat(&[&prompt, b" The chat wakes when what lands first lands, or when it won't."]);
    }
    let prompt_bound = if goals.is_empty() { 512 } else { 8192 };
    if prompt.len() > prompt_bound {
        return Err(Unresolved::TooLarge);
    }
    let recipes = &work.recipes;
    let recipe_digest = skein_lib::state_digest(&(&work.start, &recipes.parameters, &recipes.recipes));
    Ok(OfferExit {
        landing,
        goals,
        way: way.name.clone(),
        revision: recipes.revision,
        recipe: Box::default(),
        recipe_digest: Some(recipe_digest),
        // Individual budgets retain the exact total even beyond one account's range.
        spend: if let Some(total) = spend { u64::try_from(total).ok() } else { None },
        prompt,
        offered_ways: Box::default(),
    })
}

fn goal_spend(goals: &[OfferGoal]) -> u128 {
    let mut total = 0_u128;
    for goal in goals {
        total = total.checked_add(u128::from(goal.budget)).expect("at most 16 bounded goal budgets");
    }
    total
}

fn delegate_offer_prompt(
    way: &Way,
    start: &Recipe,
    work: &Resolved,
    goals: &[OfferGoal],
    spend: Option<u128>,
    first: Option<&WayChange>,
    budgets: Budgets,
) -> Box<[u8]> {
    let mut words = b"It lands ".as_slice();
    let mut change = base_change(work, &start.name);
    if change.is_none() {
        if let Some(goal) = &start.gathers {
            words = b"Each goal lands ";
            change = base_change(work, goal);
        } else if let Executor::Agent { .. } = start.executor {
            for edge in start.delegates.as_deref().unwrap_or_default() {
                if let Some(recipe) = find(&way.tasks, &edge.recipe)
                    && recipe.executor == Executor::Change
                    && let Some(landing) = base_change(work, &edge.recipe)
                {
                    words = b"Its changes land ";
                    change = Some(landing);
                    break;
                }
            }
        }
    }
    prompt(goals, words, change.as_ref(), spend, first, budgets)
}

fn base_change(work: &Resolved, name: &[u8]) -> Option<WayChange> {
    for recipe in &work.recipes.recipes {
        if recipe.name.as_ref() == name {
            let text = crate::work::change::change_text(&recipe.parameters, RECIPE_CHANGE)?;
            let change = read_change(text).expect("resolution writes the change text");
            return if change.into == Into::Base { Some(change) } else { None };
        }
    }
    None
}

#[must_use]
#[expect(clippy::manual_map, reason = "step code matches the optional budget without a callback")]
pub fn landing_offer_prompt(change: &WayChange, spend: Option<u64>, budgets: Budgets) -> Box<[u8]> {
    let spend = if let Some(spend) = spend { Some(u128::from(spend)) } else { None };
    prompt(&[], b"It lands ", Some(change), spend, None, budgets)
}

fn prompt(
    goals: &[OfferGoal],
    words: &[u8],
    change: Option<&WayChange>,
    spend: Option<u128>,
    first: Option<&WayChange>,
    budgets: Budgets,
) -> Box<[u8]> {
    let spend = if budgets == Budgets::On { spend } else { None };
    let mut measure = Writer::measure(usize::MAX);
    write_prompt(goals, words, change, spend, first, &mut measure);
    let mut out = Writer::new(measure.written());
    write_prompt(goals, words, change, spend, first, &mut out);
    out.finish()
}

fn write_prompt(
    goals: &[OfferGoal],
    words: &[u8],
    change: Option<&WayChange>,
    spend: Option<u128>,
    first: Option<&WayChange>,
    out: &mut Writer,
) {
    if let Some(first) = first {
        put(out, b"First this lands ");
        write_waits(first, out);
        put(out, b"; then the work starts. ");
    }
    if !goals.is_empty() {
        write_goals(goals, out);
        put(out, b" ");
    }
    if let Some(change) = change {
        put(out, words);
        write_waits(change, out);
    } else {
        put(out, b"It lands nothing by itself");
    }
    put(out, b".");
    if let Some(spend) = spend {
        put(out, b" It may spend up to ");
        write_spend(spend, !goals.is_empty(), out);
        put(out, b".");
    }
}

fn write_goals(goals: &[OfferGoal], out: &mut Writer) {
    let mut separator = b"Its goals: ".as_slice();
    for goal in goals {
        put(out, separator);
        put(out, &goal.name);
        let mut wait_separator = b", after ".as_slice();
        for name in &goal.after {
            put(out, wait_separator);
            put(out, name);
            wait_separator = b" and ";
        }
        separator = b"; ";
    }
    put(out, b".");
}

fn write_spend(spend: u128, milestone: bool, out: &mut Writer) {
    let whole = spend.checked_div(100).expect("nonzero divisor");
    let whole = u64::try_from(whole).expect("at most 16 goals, each in hundredths of a unit");
    let cents = spend.checked_rem(100).expect("nonzero divisor");
    let cents = u64::try_from(cents).expect("under 100 hundredths");
    put(out, Decimal::of(whole).as_bytes());
    if !milestone || cents != 0 {
        let amount = SpendAmount::of(cents);
        let [_, fraction] = amount.parts();
        put(out, fraction);
    }
}

fn write_waits(change: &WayChange, out: &mut Writer) {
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
    fn landing_offer_prompt_names_spend_only_with_budgets_on() {
        const BUDGET: u64 = 500;
        let mut way = select_exit(&Catalog::Stock, b"land").expect("stock land");
        let input = ChangeResolving {
            ways: None,
            stock: true,
            values: &WorkValues::EMPTY,
            charters: CharterNames { project: &[], composed: &[], deployment: &[] },
        };
        let without_spend = b"It lands after CI, once up to date.".as_slice();
        let with_wake =
            b"It lands after CI, once up to date. The chat wakes when it lands, or when it won't.".as_slice();
        for (spend, budgets, wake, expected) in [
            (None, Budgets::On, false, without_spend),
            (None, Budgets::On, true, with_wake),
            (Some(BUDGET), Budgets::On, false, b"It lands after CI, once up to date. It may spend up to 5.00."),
            (Some(BUDGET), Budgets::On, true, b"It lands after CI, once up to date. It may spend up to 5.00. The chat wakes when it lands, or when it won't."),
            (Some(BUDGET), Budgets::Off, false, without_spend),
            (Some(BUDGET), Budgets::Off, true, with_wake),
        ] {
            for task in &mut way.tasks {
                if task.name == way.start {
                    task.budget = spend;
                }
            }
            let exit = capture_landing_exit(&input, &way, 0, 16_384, budgets, wake).unwrap();
            assert_eq!((exit.prompt.as_ref(), exit.spend), (expected, spend));
        }
    }

    #[test]
    fn a_landing_exit_captures_the_resolved_recipe_and_prompt_of_its_revision() {
        let input = ChangeResolving {
            ways: None,
            stock: false,
            values: &WorkValues::EMPTY,
            charters: CharterNames { project: &[], composed: &[], deployment: &[] },
        };
        let way = |ci: bool| {
            let text = bytes::concat(&[
                b"headline = 'Land it'\nstart = 'accept'\ntakes = ['diff']\n[tasks.accept]\n\
                  executor = 'change'\nproducer = 'handed'\ninto = 'base'\nbudget = 1.05\ngates = []\n\
                  landing = { ci = ",
                if ci { b"true" } else { b"false" },
                b", up_to_date = false }\n",
            ]);
            temper_protocol_temper_dir::read_way(b"land", &text).expect("landing way")
        };
        let mut earlier: Option<WayChange> = None;
        for (revision, ci, prompt) in [(4, false, b"It lands at once.".as_slice()), (5, true, b"It lands after CI.")] {
            let exit = capture_landing_exit(&input, &way(ci), revision, 16_384, Budgets::Off, false)
                .expect("resolved landing exit");
            assert_eq!(exit.way.as_ref(), b"land");
            assert_eq!(exit.revision, revision);
            assert_eq!(exit.spend, Some(105));
            assert_eq!(exit.prompt.as_ref(), prompt);
            let recipe = read_change(&exit.recipe).expect("kept change text");
            assert_eq!(exit.recipe, write_change(&recipe));
            assert!(recipe.handed && !recipe.landing.up_to_date);
            assert_eq!(recipe.landing.ci, ci, "revision {revision}");
            if let Some(mut old) = earlier.take() {
                old.landing.ci = true;
                assert_eq!(exit.recipe, write_change(&old), "only the CI rule changed");
            }
            earlier = Some(recipe);
        }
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
            max_verdicts: None,
            llm: None,
            doing: None,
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
            (false, false, &[], &[], None, b"It lands at once."),
            (false, true, &[], &[], None, b"It lands once up to date."),
            (false, false, core::slice::from_ref(&review), &[], None, b"It lands after its review."),
            (false, false, &[review.clone(), second], &[], None, b"It lands after its 2 reviews."),
            (false, false, &[path, advisory], &[], None, b"It lands at once."),
            (false, false, &[], &[one], None, b"It lands after 1 approval."),
            (false, false, &[], &[two], None, b"It lands after 2 approvals."),
            (
                true, true, core::slice::from_ref(&review), &[one, two], Some(10_005),
                b"It lands after CI, once up to date, after its review, after 1 approval, after 2 approvals. It may spend up to 100.05.",
            ),
        ];
        for &(ci, up_to_date, gates, approvals, spend, expected) in cases {
            let change = WayChange {
                into: Into::Base,
                producer: None,
                producer_recipe: None,
                producer_llm: None,
                producer_doing: None,
                handed: true,
                questions: Questions::Up,
                landing: ResolvedLanding { ci, up_to_date, approvals: approvals.into() },
                gates: gates.into(),
                rules: Box::new([]),
                priority: None,
                share: None,
                catch_up: temper_protocol_temper_dir::CatchUp::WhenNeeded,
            };
            assert_eq!(landing_offer_prompt(&change, spend, Budgets::On).as_ref(), expected);
        }
    }
}
